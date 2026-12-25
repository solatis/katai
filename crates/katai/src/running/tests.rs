//! The tests of the running logs. Each runs on real files in a temporary
//! data folder, with a runtime of its own, whose context the test enters
//! before it starts the running logs.

use super::*;
use crate::artifacts::collect_artifact_versions;
use crate::checkout::read_checkout;
use crate::checkout::tests::{add_worktree, make_repository, run_git};
// The tests that take the rights of a file or a folder run on Unix alone,
// and so do the helpers and the names marked `cfg(unix)`, which only they
// use.
#[cfg(unix)]
use crate::event::FilePath;
use crate::event::tests::{
    a_recorded, a_resolved_path, checkout_path_of, copy_fixture, drawn_step_invoked,
    work_unit_of_feed,
};
use crate::event::{Event, FileRef, RunId, RunStarted, Sha256Hex, StepInvoked, WorkUnitStarted};
use crate::folders::{root_log_path, work_unit_folder, work_units_folder};
use crate::programs::Git;
#[cfg(unix)]
use crate::state::tests::HALF_A_LINE;
use crate::state::tests::{
    CASES_ON_DISK, MAX_PICKS, MAX_WORK_UNITS, a_changed_line, a_spelling_of, a_work_unit_started,
    drawn_paths, drawn_repository_streams, drawn_runs, drawn_work_unit_streams, first_seen,
    interleaved, origin_of, repositories_of, sorted_by_path, started_ids, work_units_of, write_log,
};
use crate::state::{StateError, UnfinishedRun, WorkUnit, WorkUnitQuery, load_logs};
use jiff::{SignedDuration, Timestamp};
use messages::{Panicked, join_all_tasks};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeSet;
use std::fs;
#[cfg(unix)]
use std::io::Write as _;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// Loads the logs of `data` and starts the running logs on them, in the
/// context of `rt`, which spawns their tasks.
fn started(rt: &Runtime, data: &Path) -> (Arc<RunningLogs>, mpsc::UnboundedReceiver<()>) {
    let (loaded, _) = load_logs(data).unwrap();
    let _entered = rt.enter();
    start_running(loaded, data.to_path_buf())
}

/// Returns what the caller of an append knows of an event in these tests:
/// a fixed time, and no session, folder or cause.
fn an_origin() -> Origin {
    Origin {
        at: "2026-12-08T10:41:07Z".parse().unwrap(),
        agent: None,
        folder: None,
        cause: None,
    }
}

/// Returns the path of a main checkout whose folder is named `name`.
fn path_of(name: &str) -> MainCheckoutPath {
    checkout_path_of(&format!("/src/{name}"))
}

/// Returns the event that records the repository `name`, whose main checkout
/// is at `path_of(name)`.
fn seen(name: &str) -> RepositorySeen {
    RepositorySeen {
        repository: name.to_owned(),
        checkout: path_of(name),
    }
}

/// Returns the mailbox of the projection of the running unit `u`.
fn work_unit_queries(
    logs: &RunningLogs,
    u: &WorkUnitKey,
) -> mpsc::UnboundedSender<QueryMessage<WorkUnitLog>> {
    logs.work_unit(u).unwrap().queries
}

/// Returns how many lines the log at `path` holds, each with its line
/// feed.
fn line_count(path: &Path) -> usize {
    fs::read(path)
        .unwrap()
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
        .count()
}

/// Asks the root log's projection, through its mailbox `queries`, for the
/// repository of each of `streams`, the drawn events of one main checkout
/// each. The answer has to be the repository that
/// the stream's first event names, or none where that event is not yet among
/// `events`, the events that the log holds.
fn check_root(
    rt: &Runtime,
    queries: &mpsc::UnboundedSender<QueryMessage<RootLog>>,
    streams: &[Vec<RecordedEvent>],
    events: &[RecordedEvent],
) -> Result<(), TestCaseError> {
    for (stream, named) in streams.iter().map(|s| (s, first_seen(s))) {
        let answer = rt
            .block_on(query(
                queries,
                RootQuery::RepositoryAt(named.checkout.clone()),
            ))
            .unwrap();
        // The log gets the events of a stream in their order, so it holds
        // none of them where it does not hold the first.
        let is_recorded = events.iter().any(|r| r.id == stream[0].id);
        prop_assert_eq!(answer, is_recorded.then_some(named));
    }
    Ok(())
}

/// Checks that the projection of each unit of `streams` answers the id of
/// the stream's first event.
fn check_work_units(
    rt: &Runtime,
    logs: &RunningLogs,
    streams: &[(WorkUnitKey, Vec<RecordedEvent>)],
) -> Result<(), TestCaseError> {
    for (u, stream) in streams {
        if let Some(first) = stream.first() {
            let answer = rt
                .block_on(query(&work_unit_queries(logs, u), WorkUnitQuery::Started))
                .unwrap();
            prop_assert_eq!(answer.map(|s| s.start_event_id), Some(first.id));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn appends_land_in_their_logs_state_and_a_close_handles_every_message_on_disk(
        repositories in drawn_repository_streams(),
        // Each unit's log has up to two `WorkUnitStarted` events. The fold keeps
        // the first, so the second changes nothing, and it lands on the
        // disk before the start or through an append, as the split draws.
        work_units in drawn_work_unit_streams(2),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
        // One index for the root log and one for each unit, at most.
        splits in prop::collection::vec(any::<Index>(), 1..=MAX_WORK_UNITS + 1),
    ) {
        // The drawn events of each log are split into the part on the disk
        // and the part that is appended through the running logs.
        //
        // 1. It writes the first part of each log, starts the running logs
        //    on them, and queries every projection.
        // 2. It appends and awaits every event of the appended part but the
        //    last of each log.
        // 3. It queries every projection again.
        // 4. It sends the last event of each log that has one left, polls
        //    each append once so that its message is sent, drops it, and
        //    closes at once.
        // 5. It joins every task, and an append after the close fails.
        // 6. It reads the logs again from the disk, which shows that the
        //    messages of the dropped appends, which waited in the mailboxes
        //    at the close, landed too.

        // 1. start on the first part and query
        let tmp = TempDir::new().unwrap();
        let data = tmp.path().join("data");
        // The root log may have no event on the disk. A unit's log has its
        // first event there, because an append reaches only a unit that
        // the server runs, and the start runs a unit that an event started.
        let (least_of_root, least_of_work_unit) = (0, 1);
        // The list of indexes holds one at least, so it always gives a
        // next one. Each index is any from `least` to the count of the
        // events, both included, so a log with no event to append is drawn
        // too.
        let mut splits = splits.iter().cycle();
        let mut split = |mut stream: Vec<RecordedEvent>, least: usize| {
            let at = least + splits.next().unwrap().index(stream.len() + 1 - least);
            let second = stream.split_off(at);
            (stream, second)
        };
        let (on_disk, to_append) = split(interleaved(repositories.clone(), &picks), least_of_root);
        write_log(&root_log_path(&data), &on_disk, b"");
        let work_unit_parts: Vec<_> = work_units
            .into_iter()
            .map(|stream| {
                // A drawn unit stream holds one event at least.
                let u = stream[0].meta.work_unit.clone().unwrap();
                let (first, second) = split(stream, least_of_work_unit);
                write_log(&work_unit_log_path(&data, &u), &first, b"");
                (u, first, second)
            })
            .collect();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, &data);
        let root_queries = logs.root_log().unwrap().queries;
        check_root(&rt, &root_queries, &repositories, &on_disk)?;
        let on_disk_streams: Vec<_> =
            work_unit_parts.iter().map(|(u, first, _)| (u.clone(), first.clone())).collect();
        check_work_units(&rt, &logs, &on_disk_streams)?;

        // 2. append and await
        let mut root_events = on_disk;
        let (root_awaited, root_last) = to_append.split_at(to_append.len().saturating_sub(1));
        for r in root_awaited {
            let Event::RepositorySeen(k) = r.event.clone() else {
                unreachable!("the root log holds only repositories seen")
            };
            rt.block_on(logs.append_root(k, origin_of(r))).unwrap();
            // The root log's answers depend on what each event says of its
            // repository and not on its id, so the drawn event stands for
            // the appended one.
            root_events.push(r.clone());
        }
        let mut streams = Vec::new();
        let mut last_of_work_units = Vec::new();
        for (u, mut stream, second) in work_unit_parts {
            let (awaited, last) = second.split_at(second.len().saturating_sub(1));
            for r in awaited {
                let Event::WorkUnitStarted(k) = r.event.clone() else {
                    unreachable!("a unit's log holds only `WorkUnitStarted` events")
                };
                let recorded = rt
                    .block_on(logs.append_work_unit(&u, k, origin_of(r), Vec::new()))
                    .unwrap();
                stream.push(recorded);
            }
            last_of_work_units.extend(last.first().map(|r| (u.clone(), r.clone())));
            streams.push((u, stream));
        }

        // 3. query every projection again
        check_root(&rt, &root_queries, &repositories, &root_events)?;
        check_work_units(&rt, &logs, &streams)?;

        // 4. send the last, drop and close
        // The append's first poll sends its message and then waits for the
        // reply, so the ready branch wins and drops the append.
        rt.block_on(async {
            for r in root_last {
                let Event::RepositorySeen(k) = r.event.clone() else {
                    unreachable!("the root log holds only repositories seen")
                };
                tokio::select! {
                    biased;
                    _ = logs.append_root(k, origin_of(r)) => {}
                    () = std::future::ready(()) => {}
                }
            }
            for (u, r) in &last_of_work_units {
                let Event::WorkUnitStarted(k) = r.event.clone() else {
                    unreachable!("a unit's log holds only `WorkUnitStarted` events")
                };
                tokio::select! {
                    biased;
                    _ = logs.append_work_unit(u, k, origin_of(r), Vec::new()) => {}
                    () = std::future::ready(()) => {}
                }
            }
        });
        // A projection ends only once every handle of its mailbox is gone,
        // the test's own included.
        drop(root_queries);
        let tasks = logs.close();

        // 5. join and append after the close
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        prop_assert!(panics.is_empty(), "{panics:?}");
        // No truncation is pending, so no writer leaves a warning.
        prop_assert!(warnings.is_empty(), "{warnings:?}");
        let after = rt.block_on(logs.append_root(seen("after"), an_origin()));
        prop_assert!(matches!(after, Err(AppendError::Stopped)), "{after:?}");

        // 6. read again and compare
        // A unit holds the id of its first event. Each unit's first
        // event lies on the disk, so `streams` holds its id, and the
        // dropped appends, whose ids the test never learns, are none of
        // the first events.
        let (again, _) = load_logs(&data).unwrap();
        prop_assert_eq!(sorted_by_path(again.root_log.state.clone()), repositories_of(&repositories));
        let known: Vec<Vec<RecordedEvent>> = streams.into_iter().map(|(_, s)| s).collect();
        prop_assert_eq!(started_ids(&again), work_units_of(&known));
    }
}

/// How many main checkouts
/// `a_checkout_is_one_repository_from_its_first_call_on_disk` draws at most,
/// and how many calls of `find_or_record_repository` for each. The numbers
/// are picked and not measured.
const MAX_CHECKOUTS: usize = 3;
const MAX_CALLS: usize = 4;

/// Draws a few main checkouts, each as the paths of the calls for it. The
/// paths of one checkout differ only in case.
fn drawn_calls_per_checkout() -> impl Strategy<Value = Vec<Vec<MainCheckoutPath>>> {
    drawn_paths(1..=MAX_CHECKOUTS).prop_flat_map(|paths| {
        paths
            .into_iter()
            .map(|p| prop::collection::vec(a_spelling_of(p), 1..=MAX_CALLS))
            .collect::<Vec<_>>()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_checkout_is_one_repository_from_its_first_call_on_disk(
        calls in drawn_calls_per_checkout(),
    ) {
        // The test asks for each drawn checkout several times at one moment,
        // once more later, and again after a restart.
        //
        // 1. We look every checkout up. Each lookup gives none, and the root
        //    log stays without a line.
        // 2. We send every call at one moment, each as a task of its own.
        //    The calls for one checkout return one repository, whose path is
        //    one of the paths sent and whose name comes from that path. Two
        //    checkouts have two names.
        // 3. We count the lines. Two calls at one moment may both write one,
        //    so there is at least one per checkout and at most one per call.
        // 4. We call and look up each checkout again, in upper case, before
        //    and after a restart. Each gives the repository of step 2 and
        //    adds no line.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let root_log = root_log_path(data);
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);

        // 1. look up before any call
        for paths in &calls {
            prop_assert_eq!(rt.block_on(logs.find_repository(&paths[0])).unwrap(), None);
        }
        prop_assert_eq!(line_count(&root_log), 0);

        // 2. send every call at one moment
        let returned = rt.block_on(async {
            let mut set = JoinSet::new();
            for (i, paths) in calls.iter().enumerate() {
                for p in paths {
                    let (logs, p) = (Arc::clone(&logs), p.clone());
                    set.spawn(async move {
                        (i, logs.find_or_record_repository(&p, an_origin()).await)
                    });
                }
            }
            set.join_all().await
        });
        let mut found: BTreeMap<usize, Repository> = BTreeMap::new();
        for (i, r) in returned {
            let r = r.unwrap();
            prop_assert!(calls[i].contains(&r.checkout), "{:?}", r);
            prop_assert_eq!(&r.folder_name, &repository_folder_name(&r.checkout));
            let first = found.entry(i).or_insert_with(|| r.clone());
            prop_assert_eq!(&*first, &r);
        }
        let names: BTreeSet<&String> = found.values().map(|r| &r.folder_name).collect();
        prop_assert_eq!(names.len(), calls.len());

        // 3. count the lines
        let lines = line_count(&root_log);
        let sent = calls.iter().map(Vec::len).sum();
        prop_assert!((calls.len()..=sent).contains(&lines), "{} lines", lines);

        // 4. ask again, before and after a restart
        let ask_again = |logs: &RunningLogs| {
            for (i, r) in &found {
                let path = calls[*i][0].as_path().to_str().unwrap().to_uppercase();
                let c = checkout_path_of(&path);
                let looked_up = rt.block_on(logs.find_repository(&c)).unwrap();
                prop_assert_eq!(looked_up.as_ref(), Some(r));
                let called = rt.block_on(logs.find_or_record_repository(&c, an_origin())).unwrap();
                prop_assert_eq!(&called, r);
            }
            prop_assert_eq!(line_count(&root_log), lines);
            Ok(())
        };
        ask_again(&logs)?;
        rt.block_on(join_all_tasks(logs.close()));
        let (logs, _panicked) = started(&rt, data);
        ask_again(&logs)?;
        rt.block_on(join_all_tasks(logs.close()));
    }
}

#[test]
fn a_worktree_shares_its_repository_and_a_clone_or_a_moved_checkout_has_its_own_on_disk() {
    // This test is an example, because the layouts of a repository are few
    // and each takes several runs of git. Every main checkout here is a
    // folder `feed`, so a lookup by the folder's name alone would take them
    // for one repository.
    //
    // 1. We make a repository, a linked worktree of it and a clone. The
    //    worktree gives the repository of its main checkout, and the clone
    //    gives another one.
    // 2. We start a unit in the first repository and move its main checkout.
    //    The moved checkout gives a new repository, whose first unit has the
    //    number 1. The unit of the old one is still on the disk.

    // 1. a worktree and a clone
    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let data = at("data");
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, &data);
    let repository_of = |folder: &str| {
        let c = read_checkout(&git, &at(folder)).unwrap().unwrap();
        rt.block_on(logs.find_or_record_repository(&c.main_checkout, an_origin()))
            .unwrap()
    };
    fs::create_dir(at("first")).unwrap();
    make_repository(&git, &at("first/feed"));
    add_worktree(&git, &at("first/feed"), "../linked");
    run_git(
        &git,
        tmp.path(),
        &["clone", "-q", "first/feed", "second/feed"],
    );
    let first = repository_of("first/feed");
    assert_eq!(repository_of("first/linked"), first);
    let clone = repository_of("second/feed");
    assert_ne!(clone.folder_name, first.folder_name);

    // 2. move the main checkout
    let start_unit = |r: &Repository| {
        let started = rt
            .block_on(logs.start_work_unit(&r.folder_name, an_origin()))
            .unwrap();
        started.meta.work_unit.unwrap()
    };
    let old_unit = start_unit(&first);
    fs::create_dir(at("third")).unwrap();
    fs::rename(at("first/feed"), at("third/feed")).unwrap();
    let moved = repository_of("third/feed");
    assert!(moved.folder_name != first.folder_name && moved.folder_name != clone.folder_name);
    assert_eq!(start_unit(&moved).number, 1);
    assert_eq!(line_count(&work_unit_log_path(&data, &old_unit)), 1);
    rt.block_on(join_all_tasks(logs.close()));
}

/// Appends to the unit `u` of `logs` an event whose file goes to a path
/// where a file already lies, `messages/taken-<n>.md`, which
/// `event_file_at_existing_path` puts there, and checks that the append fails there with `FileExists`, before its
/// line. Each call takes its own `n`, so that no step depends on a file
/// that an earlier step left.
#[cfg(unix)]
fn fail_on_an_existing_path(
    rt: &Runtime,
    logs: &RunningLogs,
    data: &Path,
    u: &WorkUnitKey,
    n: u32,
) {
    let failed = rt.block_on(logs.append_work_unit(
        u,
        WorkUnitStarted {},
        an_origin(),
        vec![event_file_at_existing_path(data, u, n)],
    ));
    assert!(
        matches!(
            failed,
            Err(AppendError::Append(LogError::FileExists { .. }))
        ),
        "{failed:?}"
    );
}

/// Appends `bytes` to the file at `path`, as a failed write leaves them.
#[cfg(unix)]
fn append_bytes(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

/// Puts a file at `messages/taken-<n>.md` of the folder of the unit `u`
/// in `data`, and returns a file that an event brings to that path, so
/// that the event's write fails before its line.
#[cfg(unix)]
fn event_file_at_existing_path(data: &Path, u: &WorkUnitKey, n: u32) -> EventFile {
    let relative_path = format!("messages/taken-{n}.md");
    let disk_path = work_unit_folder(data, u).join(&relative_path);
    fs::create_dir_all(disk_path.parent().unwrap()).unwrap();
    fs::write(&disk_path, b"taken").unwrap();
    EventFile::New {
        path: FilePath::try_from(relative_path).unwrap(),
        bytes: b"new".to_vec(),
    }
}

#[cfg(unix)]
#[test]
fn an_append_that_fails_truncates_the_log_and_a_failed_truncation_is_retried_and_named_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // The test cannot make the disk fail, so the bytes that it writes after
    // the synced offset, the end of the last line that the writer synced,
    // stand for what a failed write leaves (ADR-5). The rights of the log
    // make the truncation fail, as in the start's test
    // `a_log_that_cannot_be_truncated_damages_its_work_unit_and_reports_its_missing_files_on_disk`.
    //
    // 1. It starts a unit, which makes the unit's log and appends its
    //    `WorkUnitStarted` event.
    // 2. It writes a whole line and half a line after the synced offset,
    //    makes an append fail on an existing path, and checks that the log
    //    holds only the line of step 1 again.
    // 3. It appends, and checks that the new line follows the line of
    //    step 1 and that the unit holds the id of step 1.
    // 4. It writes half a line after the synced offset, lets the log only
    //    be read, and makes an append fail on an existing path, so the
    //    truncation fails.
    // 5. It appends again while the log may only be read, and the append
    //    fails at the truncation that the failed append of step 4 left
    //    pending.
    // 6. It gives the log its rights back, appends, and checks that the new
    //    line follows the line of step 3.
    // 7. It leaves bytes again and makes the truncation fail, closes, and
    //    checks that the writer names the log and the synced offset.

    // 1. start a unit
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);
    let first = rt
        .block_on(logs.start_work_unit("feed-518cce", an_origin()))
        .unwrap();
    let u = first.meta.work_unit.clone().unwrap();
    let path = work_unit_log_path(data, &u);
    let after_first = fs::read(&path).unwrap();

    // 2. leave bytes, fail and check the truncation
    let whole_line = a_work_unit_started(&u, Vec::new()).to_line().unwrap();
    append_bytes(&path, &[whole_line.as_slice(), HALF_A_LINE].concat());
    fail_on_an_existing_path(&rt, &logs, data, &u, 1);
    assert_eq!(fs::read(&path).unwrap(), after_first);

    // 3. append and compare
    let second = rt
        .block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()))
        .unwrap();
    let after_second = fs::read(&path).unwrap();
    assert_eq!(
        after_second,
        [after_first, second.to_line().unwrap()].concat()
    );
    let answer = rt
        .block_on(query(&work_unit_queries(&logs, &u), WorkUnitQuery::Started))
        .unwrap();
    // The writer truncated the whole line of step 2 before the projection
    // could read it, so the unit holds the id of step 1.
    assert_eq!(answer.map(|s| s.start_event_id), Some(first.id));

    // 4. make the truncation fail
    let read_only = |path: &Path| {
        fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
    };
    append_bytes(&path, HALF_A_LINE);
    read_only(&path);
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    fail_on_an_existing_path(&rt, &logs, data, &u, 2);

    // 5. append while the truncation still fails
    let still = rt.block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()));
    assert!(
        matches!(
            still,
            Err(AppendError::Append(LogError::NotTruncated { .. }))
        ),
        "{still:?}"
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        [after_second.as_slice(), HALF_A_LINE].concat()
    );

    // 6. give the rights back and append
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let third = rt
        .block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()))
        .unwrap();
    let after_third = fs::read(&path).unwrap();
    assert_eq!(
        after_third,
        [after_second, third.to_line().unwrap()].concat()
    );

    // 7. fail again, close and read the end
    append_bytes(&path, HALF_A_LINE);
    read_only(&path);
    fail_on_an_existing_path(&rt, &logs, data, &u, 3);
    let (warnings, panics) = rt.block_on(join_all_tasks(logs.close()));
    assert!(panics.is_empty(), "{panics:?}");
    let truncations_failed: Vec<_> = warnings
        .iter()
        .map(|w| (w.path.clone(), w.synced_offset))
        .collect();
    assert_eq!(
        truncations_failed,
        vec![(path.clone(), after_third.len() as u64)]
    );
}

#[cfg(unix)]
#[test]
fn a_failed_truncation_names_the_offset_that_a_load_reached_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // Where a truncation fails and stays pending until the stop, the
    // writer's warning names the offset that the server's start loaded the
    // log to, because no write moved that offset.
    //
    // 1. The test writes the log of a unit before the start, so the start loads
    //    it, and starts the running logs.
    // 2. It leaves half a line, lets the log only be read, and makes an
    //    append fail, so the truncation fails and stays pending.
    // 3. It closes, and checks that the stop names the log at the offset
    //    that its load reached.

    // 1. load the unit at the start
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let u = work_unit_of_feed(1);
    let path = work_unit_log_path(data, &u);
    write_log(&path, &[a_work_unit_started(&u, Vec::new())], b"");
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);

    // 2. make the truncation fail
    let loaded_to = fs::metadata(&path).unwrap().len();
    append_bytes(&path, HALF_A_LINE);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    fail_on_an_existing_path(&rt, &logs, data, &u, 1);

    // 3. close and read the offset
    let (warnings, panics) = rt.block_on(join_all_tasks(logs.close()));
    assert!(panics.is_empty(), "{panics:?}");
    let truncations_failed: Vec<_> = warnings
        .iter()
        .map(|w| (w.path.clone(), w.synced_offset))
        .collect();
    assert_eq!(truncations_failed, vec![(path, loaded_to)]);
    // `open_log` truncates the log and then opens it to append. The error
    // shows that the truncation of the half line is the step that failed.
    assert!(
        matches!(warnings[0].error, LogError::NotTruncated { .. }),
        "{warnings:?}"
    );
}

#[cfg(unix)]
#[test]
fn an_append_whose_read_fails_returns_and_the_next_one_reads_again_on_disk() {
    // The test takes the rights of the data folder, which holds the root
    // log, so that each new read of the projection fails. Only the rights
    // make a read fail on demand. The writer keeps its file open, so its
    // writes still go through.
    //
    // 1. It appends `a`, which the projection folds.
    // 2. It takes the rights and appends `b`, whose line lands and whose
    //    read fails, and then `c`, which writes nothing.
    // 3. It gives the rights back and appends `d`. The projection reads
    //    again and folds `b` and `d`.
    use crate::state::tests::without_permissions;

    // 1. append a line that is read
    let tmp = TempDir::new().unwrap();
    let data = tmp.path().join("data");
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, &data);
    rt.block_on(logs.append_root(seen("a"), an_origin()))
        .unwrap();
    let root_queries = logs.root_log().unwrap().queries;
    let answer = |name: &str| {
        rt.block_on(query(&root_queries, RootQuery::RepositoryAt(path_of(name))))
            .unwrap()
    };

    // 2. append while no read succeeds
    let mut ran = false;
    without_permissions(&data, || {
        ran = true;
        let failed = rt.block_on(logs.append_root(seen("b"), an_origin()));
        assert!(matches!(failed, Err(AppendError::Read(_))), "{failed:?}");
        // The projection keeps the event that it folded before the read
        // failed.
        assert!(answer("a").is_some() && answer("b").is_none());
        // Before its write, the writer waits for the projection, meets the
        // failure, makes the projection read again, and writes nothing
        // where that read fails too.
        let again = rt.block_on(logs.append_root(seen("c"), an_origin()));
        assert!(matches!(again, Err(AppendError::Read(_))), "{again:?}");
    });
    // A user whom the rights do not stop, as root in a container, reads the
    // log, and the test has nothing to show.
    if !ran {
        return;
    }

    // 3. append with the rights back
    rt.block_on(logs.append_root(seen("d"), an_origin()))
        .unwrap();
    assert!(answer("a").is_some() && answer("b").is_some() && answer("d").is_some());
    assert!(answer("c").is_none());
    // The append of `b` failed with `Read`, and its line is on the disk
    // all the same: only its fold failed.
    assert_eq!(line_count(&root_log_path(&data)), 3);
}

/// What a refused append fails with, without what it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AppendErrorKind {
    WorkUnitDamaged,
    UnknownWorkUnit,
}

/// Classifies the error that the refused append `r` failed with.
fn classify_append_error(r: &Result<RecordedEvent, AppendError>) -> Option<AppendErrorKind> {
    match r {
        Err(AppendError::WorkUnitDamaged { .. }) => Some(AppendErrorKind::WorkUnitDamaged),
        Err(AppendError::UnknownWorkUnit { .. }) => Some(AppendErrorKind::UnknownWorkUnit),
        _ => None,
    }
}

/// One row of the table of refused appends.
struct AppendErrorRow {
    name: &'static str,
    /// Writes the files of the row's unit into the data folder, before the
    /// server starts.
    before: fn(&Path, &WorkUnitKey),
    expected: AppendErrorKind,
}

/// Returns the rows of the table of refused appends.
fn append_error_rows() -> Vec<AppendErrorRow> {
    vec![
        // The server's start cannot read this log, so it starts no tasks
        // for the unit and marks it damaged.
        AppendErrorRow {
            name: "a unit that the start found damaged",
            before: |data, u| {
                fs::create_dir_all(work_unit_folder(data, u)).unwrap();
                copy_fixture("unknown-kind.jsonl", &work_unit_log_path(data, u));
            },
            expected: AppendErrorKind::WorkUnitDamaged,
        },
        AppendErrorRow {
            name: "a key that no claim made",
            before: |_, _| {},
            expected: AppendErrorKind::UnknownWorkUnit,
        },
        AppendErrorRow {
            name: "a folder that a claim left without a log",
            before: |data, u| fs::create_dir_all(work_unit_folder(data, u)).unwrap(),
            expected: AppendErrorKind::UnknownWorkUnit,
        },
        AppendErrorRow {
            name: "a folder whose log holds no event",
            before: |data, u| write_log(&work_unit_log_path(data, u), &[], b""),
            expected: AppendErrorKind::UnknownWorkUnit,
        },
    ]
}

#[test]
fn each_refused_append_fails_with_its_case_on_disk() {
    for row in append_error_rows() {
        let name = row.name;
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let u = work_unit_of_feed(1);
        let path = work_unit_log_path(data, &u);
        (row.before)(data, &u);
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);
        let bytes = fs::read(&path).ok();
        // The second append shows that the refusal stays.
        let refuse =
            || rt.block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()));
        let (first, second) = (refuse(), refuse());
        assert_eq!(
            classify_append_error(&first),
            Some(row.expected),
            "{name}: {first:?}"
        );
        assert_eq!(
            classify_append_error(&second),
            Some(row.expected),
            "{name}: {second:?}"
        );
        assert_eq!(fs::read(&path).ok(), bytes, "{name}");
        // The close gives the root log's two tasks, the unit starter, which is
        // the task that starts new units, and the index of the units, and no
        // more. So no refused append started a task.
        let tasks = logs.close();
        assert_eq!(tasks.len(), 4, "{name}");
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        assert!(panics.is_empty(), "{name}: {panics:?}");
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
    }
}

/// What the log of a unit holds on the disk before the server starts, in
/// the property of the started units.
#[derive(Clone, Copy, Debug)]
enum LogOnDisk {
    /// A `WorkUnitStarted` event, so the start loads the unit.
    Started,
    /// A line of an unknown kind, so the start finds the unit damaged.
    Damaged,
}

/// What the property of the started units draws for one repository.
#[derive(Clone, Debug)]
struct DrawnStarts {
    /// The name of the repository's folder.
    repository: String,
    /// The number and the log of the unit that the disk holds before the
    /// server starts, where the repository has one.
    on_disk: Option<(u32, LogOnDisk)>,
    /// How many units the test starts at one moment.
    count: u32,
}

/// Draws the starts of one to three repositories. Each has no unit on the
/// disk, or one with a number from 1 to 5 that is started or damaged, and
/// gets one to four units to start.
fn drawn_starts_per_repository() -> impl Strategy<Value = Vec<DrawnStarts>> {
    let names = vec!["feed-518cce", "mill-0a1b2c", "quay-ffee00"];
    let logs = prop::sample::select(vec![LogOnDisk::Started, LogOnDisk::Damaged]);
    let on_disk = prop::option::of((1..=5u32, logs));
    prop::sample::subsequence(names, 1..=3).prop_flat_map(move |names| {
        names
            .into_iter()
            .map(|name| {
                (on_disk.clone(), 1..=4u32).prop_map(move |(on_disk, count)| DrawnStarts {
                    repository: name.to_owned(),
                    on_disk,
                    count,
                })
            })
            .collect::<Vec<_>>()
    })
}

/// Asks for the list of each repository that `expected` names, and checks that
/// it holds the units that `expected` has in that repository and no other.
/// `of_listed` turns what a list holds of a unit into the value that is
/// compared with the one in `expected`.
fn check_lists<T: Clone + PartialEq + std::fmt::Debug>(
    rt: &Runtime,
    logs: &RunningLogs,
    expected: &BTreeMap<WorkUnitKey, T>,
    of_listed: fn(Result<WorkUnitSummary, Arc<LogError>>) -> T,
) -> Result<(), TestCaseError> {
    let repositories: BTreeSet<&String> = expected.keys().map(|u| &u.repository).collect();
    for name in repositories {
        let listed: BTreeMap<WorkUnitKey, T> = rt
            .block_on(logs.list_work_units(name))
            .unwrap()
            .into_iter()
            .map(|(u, summary)| (u, of_listed(summary)))
            .collect();
        let expected_of_repository: BTreeMap<WorkUnitKey, T> = expected
            .iter()
            .filter(|(u, _)| u.repository == *name)
            .map(|(u, t)| (u.clone(), t.clone()))
            .collect();
        prop_assert_eq!(listed, expected_of_repository);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn started_work_units_get_unique_numbers_and_are_listed_after_a_restart_on_disk(
        starts in drawn_starts_per_repository(),
        // A drawn event. The starts of step 5 pass its time, session,
        // folder and cause as their origin.
        described in a_recorded(
            &WorkUnitLog(work_unit_of_feed(1)),
            Just(Event::WorkUnitStarted(WorkUnitStarted {})),
        ),
    ) {
        // The test knows each repository's numbers from what it drew. In
        // whatever order the unit starter serves them, n starts after a
        // unit `h` take h + 1 to h + n, and 1 to n where the repository has
        // no unit.
        //
        // 1. We write the log of each unit that the disk already holds,
        //    start the server, and start every drawn unit at one moment,
        //    each start as a task of its own. Each event names its unit,
        //    the numbers of a repository are the expected ones, and the
        //    unit's projection answers the id of that event. The list of
        //    each repository holds its units, with the damaged one as
        //    damaged.
        // 2. In the first repository, we poll one more start once, which
        //    sends its message, and drop it, and then await another start.
        //    The unit starter serves its mailbox in order, so the awaited
        //    start returns after the dropped one ended, and it gets the
        //    number after the dropped one's.
        // 3. We append a second event to each unit whose event we hold.
        //    Appends to a damaged unit and to the keys of no unit are
        //    refused, each time with the same error and with no byte
        //    written. We close, and start once more. We join the tasks
        //    that the close gives, and none panicked or left a warning.
        //    The start and the list after the close fail with `Stopped`.
        // 4. We read the logs again from the disk. The read finds every
        //    unit, the dropped start's too, each with the id of its first
        //    event where the test holds it, and reports no folder without
        //    a unit but the two that step 3 made, so the start after the
        //    close made none.
        // 5. We start the server again on the same files, and its lists hold
        //    every unit of step 4. We start one more unit in each
        //    repository, which gets the next number. Its event holds what
        //    the caller of the start knew of it.

        // 1. write the logs, start the units
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let key = |repository: &str, number: u32| WorkUnitKey {
            repository: repository.to_owned(),
            number,
        };
        // `expected` holds the id that a read of the disk gives for each
        // unit, and `None` for a damaged one, as `started_ids` returns
        // them.
        let mut expected = BTreeMap::new();
        for s in &starts {
            if let Some((number, log)) = s.on_disk {
                let u = key(&s.repository, number);
                let path = work_unit_log_path(data, &u);
                match log {
                    LogOnDisk::Started => {
                        let r = a_work_unit_started(&u, Vec::new());
                        write_log(&path, std::slice::from_ref(&r), b"");
                        expected.insert(u, Some(r.id));
                    }
                    LogOnDisk::Damaged => {
                        let line = a_changed_line(&u, "work_unit_started", "no_such_kind");
                        write_log(&path, &[], &line);
                        expected.insert(u, None);
                    }
                }
            }
        }
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);
        // tokio joins several futures of a list only as the tasks of a
        // `JoinSet`, and katai does not depend on the `futures` crate. So
        // each start is a task that holds a clone of the running logs.
        let events: Vec<RecordedEvent> = rt
            .block_on(async {
                let mut set = JoinSet::new();
                for s in &starts {
                    for _ in 0..s.count {
                        let (logs, name) = (Arc::clone(&logs), s.repository.clone());
                        set.spawn(async move { logs.start_work_unit(&name, an_origin()).await });
                    }
                }
                set.join_all().await
            })
            .into_iter()
            .collect::<Result<_, _>>()
            .unwrap();
        // The damaged unit counts too, so the numbers follow it.
        let highest = |s: &DrawnStarts| s.on_disk.map_or(0, |(number, _)| number);
        for s in &starts {
            let numbers: BTreeSet<u32> = events
                .iter()
                .filter_map(|r| r.meta.work_unit.as_ref())
                .filter(|u| u.repository == s.repository)
                .map(|u| u.number)
                .collect();
            // Two starts with one number would leave the set a number
            // short.
            let h = highest(s);
            prop_assert_eq!(numbers, (h + 1..=h + s.count).collect::<BTreeSet<_>>());
        }
        let mut streams: Vec<(WorkUnitKey, Vec<RecordedEvent>)> = events
            .into_iter()
            .map(|r| (r.meta.work_unit.clone().unwrap(), vec![r]))
            .collect();
        check_work_units(&rt, &logs, &streams)?;
        let mut usable_by_key: BTreeMap<WorkUnitKey, bool> =
            expected.iter().map(|(u, id)| (u.clone(), id.is_some())).collect();
        usable_by_key.extend(streams.iter().map(|(u, _)| (u.clone(), true)));
        check_lists(&rt, &logs, &usable_by_key, |summary| summary.is_ok())?;

        // 2. drop one start and await the next
        let first = &starts[0];
        // The start's first poll sends its message and then waits for the
        // reply, so the ready branch wins and drops the start.
        let after_dropped = rt
            .block_on(async {
                tokio::select! {
                    biased;
                    _ = logs.start_work_unit(&first.repository, an_origin()) => {}
                    () = std::future::ready(()) => {}
                }
                logs.start_work_unit(&first.repository, an_origin()).await
            })
            .unwrap();
        let dropped = key(&first.repository, highest(first) + first.count + 1);
        let awaited = key(&first.repository, dropped.number + 1);
        prop_assert_eq!(after_dropped.meta.work_unit.as_ref(), Some(&awaited));
        usable_by_key.extend([(dropped.clone(), true), (awaited.clone(), true)]);
        streams.push((awaited, vec![after_dropped]));

        // 3. append, close, join and start again
        for (u, _) in &streams {
            rt.block_on(logs.append_work_unit(u, WorkUnitStarted {}, an_origin(), Vec::new()))
                .unwrap();
        }
        // No key below is one of a unit, whatever its folder holds. The
        // first has no folder. The log of the second holds no event, as
        // after a crash at its first one. The third has a folder without a
        // log, as a claim leaves it. The last is in a repository of which
        // the server runs no unit.
        let unknown = [
            key(&first.repository, dropped.number + 2),
            key(&first.repository, dropped.number + 3),
            key(&first.repository, dropped.number + 4),
            key("none-000000", 1),
        ];
        write_log(&work_unit_log_path(data, &unknown[1]), &[], b"");
        fs::create_dir_all(work_unit_folder(data, &unknown[2])).unwrap();
        let damaged = usable_by_key.iter().filter(|(_, usable)| !**usable).map(|(u, _)| u);
        for u in damaged.chain(&unknown) {
            let bytes = || fs::read(work_unit_log_path(data, u)).ok();
            let before = bytes();
            // The second append shows that the refusal stays.
            for _ in 0..2 {
                let refused = rt
                    .block_on(logs.append_work_unit(u, WorkUnitStarted {}, an_origin(), Vec::new()));
                let is_expected = match refused {
                    Err(AppendError::UnknownWorkUnit { .. }) => unknown.contains(u),
                    Err(AppendError::WorkUnitDamaged { .. }) => !unknown.contains(u),
                    _ => false,
                };
                prop_assert!(is_expected, "{u:?}: {refused:?}");
            }
            prop_assert_eq!(bytes(), before);
        }
        let tasks = logs.close();
        let loaded_at_start = starts
            .iter()
            .filter(|s| matches!(s.on_disk, Some((_, LogOnDisk::Started))))
            .count();
        // `streams` holds every unit that the test started, except the
        // dropped start's. The close gives two tasks for the root log, the
        // unit starter, the index of the units, and two for each usable unit,
        // the dropped start's too. So each append ran on the tasks that the
        // unit's start made, and a refused one started none.
        let usable = loaded_at_start + streams.len() + 1;
        prop_assert_eq!(tasks.len(), 4 + 2 * usable);
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        prop_assert!(panics.is_empty(), "{panics:?}");
        prop_assert!(warnings.is_empty(), "{warnings:?}");
        let stopped = rt.block_on(logs.start_work_unit(&first.repository, an_origin()));
        prop_assert!(matches!(stopped, Err(AppendError::Stopped)), "{stopped:?}");
        let unlisted = rt.block_on(logs.list_work_units(&first.repository));
        prop_assert!(matches!(unlisted, Err(AppendError::Stopped)), "{unlisted:?}");

        // 4. read the logs again
        let (loaded, report) = load_logs(data).unwrap();
        let mut found = started_ids(&loaded);
        // The test never learned the id of the dropped start's event.
        prop_assert!(matches!(found.remove(&dropped), Some(Some(_))));
        expected.extend(streams.iter().map(|(u, stream)| (u.clone(), Some(stream[0].id))));
        prop_assert_eq!(found, expected);
        prop_assert_eq!(&report.folders_without_work_unit[..], &unknown[1..3]);
        // The server below opens the logs itself.
        drop(loaded);

        // 5. start again, and one more unit per repository
        let (logs, _panicked) = started(&rt, data);
        check_lists(&rt, &logs, &usable_by_key, |summary| summary.is_ok())?;
        for (i, s) in starts.iter().enumerate() {
            let next = rt
                .block_on(logs.start_work_unit(&s.repository, origin_of(&described)))
                .unwrap();
            // The first repository got two more units in step 2.
            let since = if i == 0 { 2 } else { 0 };
            let number = highest(s) + s.count + since + 1;
            prop_assert_eq!(&next.meta.work_unit, &Some(key(&s.repository, number)));
            prop_assert_eq!(next.at, described.at);
            prop_assert_eq!(
                (&next.meta.agent, &next.meta.folder, &next.meta.cause),
                (&described.meta.agent, &described.meta.folder, &described.meta.cause)
            );
        }
        // Step 3 checked what a close leaves. This join only ends the tasks
        // before the temporary folder goes.
        rt.block_on(join_all_tasks(logs.close()));
    }
}

/// Appends `e`, an event of a run, to the unit `u` of `logs`, and returns
/// the recorded event.
async fn append_run_event(logs: &RunningLogs, u: &WorkUnitKey, e: Event) -> RecordedEvent {
    // The append takes a kind and no `Event`, so each kind of a run is
    // appended as its own type.
    let appended = match e {
        Event::RunStarted(k) => logs.append_work_unit(u, k, an_origin(), Vec::new()).await,
        Event::StepInvoked(k) => logs.append_work_unit(u, k, an_origin(), Vec::new()).await,
        Event::RunEnded(k) => logs.append_work_unit(u, k, an_origin(), Vec::new()).await,
        Event::RepositorySeen(_) | Event::WorkUnitStarted(_) => {
            unreachable!("a drawn run holds only events of a run")
        }
    };
    appended.unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_run_is_restored_from_its_units_log_after_a_restart_on_disk(
        runs in drawn_runs(),
    ) {
        // The test records drawn runs in the log of one unit and compares
        // what the unit's projection answers before and after a restart.
        // The log makes the id of each event, so the test learns a run's id
        // from the recorded event of its start and names it in the events
        // that follow.
        //
        // 1. We start a unit, whose event names its key, and append each
        //    run's start, its steps and, where the run ends, its end and
        //    the steps that the test drew after it.
        // 2. We ask the unit's projection for the unit. Each run is at the
        //    step that the test appended last for it.
        // 3. We stop the server and start it again on the same files. The
        //    projection of the loaded unit gives the same answer.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);

        // 1. start the unit and append its runs
        let first = rt
            .block_on(logs.start_work_unit("feed-518cce", an_origin()))
            .unwrap();
        let u = first.meta.work_unit.clone().unwrap();
        let mut expected = Vec::new();
        for r in &runs {
            let started = rt.block_on(append_run_event(&logs, &u, r.started.clone().into()));
            let id = RunId::started_by(&started).expect("the event starts a run");
            for e in r.events_after_start(id) {
                rt.block_on(append_run_event(&logs, &u, e));
            }
            expected.push(r.run(id));
        }

        // 2. ask the projection
        let before = rt
            .block_on(query(&work_unit_queries(&logs, &u), WorkUnitQuery::Started))
            .unwrap()
            .expect("the start of the unit recorded its first event");
        prop_assert_eq!(before.start_event_id, first.id);
        prop_assert_eq!(&before.runs, &expected);

        // 3. stop and start again
        rt.block_on(join_all_tasks(logs.close()));
        let (logs, _panicked) = started(&rt, data);
        let after = rt
            .block_on(query(&work_unit_queries(&logs, &u), WorkUnitQuery::Started))
            .unwrap();
        prop_assert_eq!(after, Some(before));
        rt.block_on(join_all_tasks(logs.close()));
    }
}

/// The repository of each unit of the property of the lists. Two units share
/// one, so that a list holds several units, and one is in another, so that a
/// list leaves a unit out.
const LISTED_REPOSITORIES: [&str; 3] = ["feed-518cce", "feed-518cce", "mill-0a1b2c"];
/// How many steps the run of a listed unit has at most. The number is picked
/// and not measured.
const MAX_LISTED_STEPS: usize = 3;

/// Returns the summary `before` after the step `s` of the unit's one run.
fn summary_after_step(before: &WorkUnitSummary, s: &StepInvoked) -> WorkUnitSummary {
    WorkUnitSummary {
        // A step without a list or a status leaves the earlier one.
        work_items: s
            .work_items
            .as_ref()
            .map_or_else(|| before.work_items.clone(), |i| i.as_slice().to_vec()),
        brief_status: s.brief_status.or(before.brief_status),
        lessons_status: s.lessons_status.or(before.lessons_status),
        unfinished_run: Some(UnfinishedRun {
            stage: s.stage.clone(),
            current_step: Some(s.step.clone()),
        }),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn work_unit_list_shows_each_append_and_survives_a_restart_on_disk(
        steps_by_unit in prop::collection::vec(
            prop::collection::vec(drawn_step_invoked(), 0..=MAX_LISTED_STEPS),
            LISTED_REPOSITORIES.len(),
        ),
        // One step for each unit after the restart.
        later_steps in prop::collection::vec(drawn_step_invoked(), LISTED_REPOSITORIES.len()),
        checkout in a_resolved_path(),
    ) {
        // The test keeps the expected summary of each unit from what it
        // drew, and asks for the lists after each event that it records.
        //
        // 1. We start a unit for each entry of `LISTED_REPOSITORIES`, start a
        //    run in it and append its drawn steps. The drawn steps name a run
        //    that does not exist and any stage, so each gets the id and the
        //    stage of the unit's run.
        // 2. We stop the server and start it again on the same files. The
        //    lists are the same.
        // 3. We append one more step to each unit, which the start loaded,
        //    and the lists show it.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);

        // 1. start the units and append their steps
        let mut expected = BTreeMap::new();
        let mut run_ids = Vec::new();
        for (name, steps) in LISTED_REPOSITORIES.into_iter().zip(steps_by_unit) {
            let first = rt.block_on(logs.start_work_unit(name, an_origin())).unwrap();
            let u = first.meta.work_unit.unwrap();
            let mut summary = WorkUnitSummary {
                work_items: Vec::new(),
                brief_status: None,
                lessons_status: None,
                unfinished_run: None,
            };
            expected.insert(u.clone(), summary.clone());
            check_lists(&rt, &logs, &expected, Result::unwrap)?;

            let run = RunStarted { stage: "plan".to_owned(), checkout: checkout.clone() };
            let run_started = rt.block_on(append_run_event(&logs, &u, run.into()));
            let id = RunId::started_by(&run_started).expect("the event starts a run");
            run_ids.push((u.clone(), id));
            summary.unfinished_run = Some(UnfinishedRun {
                stage: "plan".to_owned(),
                current_step: None,
            });
            expected.insert(u.clone(), summary.clone());
            check_lists(&rt, &logs, &expected, Result::unwrap)?;

            for s in steps {
                let s = StepInvoked { run: id, stage: "plan".to_owned(), ..s };
                summary = summary_after_step(&summary, &s);
                rt.block_on(append_run_event(&logs, &u, s.into()));
                expected.insert(u.clone(), summary.clone());
                check_lists(&rt, &logs, &expected, Result::unwrap)?;
            }
        }

        // 2. stop and start again
        rt.block_on(join_all_tasks(logs.close()));
        let (logs, _panicked) = started(&rt, data);
        check_lists(&rt, &logs, &expected, Result::unwrap)?;

        // 3. append to the loaded units
        for ((u, id), s) in run_ids.into_iter().zip(later_steps) {
            let s = StepInvoked { run: id, stage: "plan".to_owned(), ..s };
            let summary = summary_after_step(&expected[&u], &s);
            rt.block_on(append_run_event(&logs, &u, s.into()));
            expected.insert(u, summary);
            check_lists(&rt, &logs, &expected, Result::unwrap)?;
        }
        rt.block_on(join_all_tasks(logs.close()));
    }
}

/// Runs a projection on the log at `path` of the unit `u` until it read the
/// log once. Returns the calls of `on_fold`, each as whether the state held
/// the unit and as the offset that was published at that moment, and the
/// status that the projection published last.
fn run_projection_once(path: PathBuf, u: WorkUnitKey) -> (Vec<(bool, u64)>, ProjectionStatus) {
    let end = fs::metadata(&path).unwrap().len();
    let (synced_offset, synced_offset_followed) = watch::channel(0);
    let (projection_status, projection_status_followed) = watch::channel(ProjectionStatus {
        offset: 0,
        error: None,
    });
    // The projection ends only once its mailbox is closed too, so the sender
    // of the queries goes at once.
    let (_, queries_received) = mpsc::unbounded_channel();
    let (panicked, _notices) = mpsc::unbounded_channel();
    let (calls, calls_received) = std::sync::mpsc::channel();
    let published = projection_status_followed.clone();
    let channels = ProjectionChannels {
        synced_offset: synced_offset_followed,
        queries: queries_received,
        projection_status,
        on_fold: Box::new(move |state: &Option<WorkUnit>| {
            calls
                .send((state.is_some(), published.borrow().offset))
                .unwrap();
        }),
        guard: PanicGuard(panicked),
    };
    // The projection ends after the read for this offset, because the sender
    // goes.
    synced_offset.send_replace(end);
    drop(synced_offset);
    let cursor = LogCursor::new(path, WorkUnitLog(u));
    Runtime::new()
        .unwrap()
        .block_on(run_projection(cursor, None, channels));
    let status = projection_status_followed.borrow().clone();
    (calls_received.iter().collect(), status)
}

#[test]
fn projection_calls_on_fold_before_it_publishes_the_offset_on_disk() {
    // The test runs the projection alone, because a test through a list would
    // mostly pass with the wrong order too. The list misses an append only
    // when it reaches the index before the summary does, and a test cannot
    // force that.
    let u = work_unit_of_feed(1);
    let line = a_work_unit_started(&u, Vec::new()).to_line().unwrap();
    let end = line.len() as u64;
    let unknown_kind = a_changed_line(&u, "work_unit_started", "no_such_kind");
    // Each case ends with the published offset and whether an error stands.
    let cases = [
        ("a read that succeeds", line, vec![(true, 0)], (end, false)),
        // The state stays as it was, so there is no call.
        ("a read that fails", unknown_kind, vec![], (0, true)),
    ];
    for (name, log, expected_calls, expected_status) in cases {
        let tmp = TempDir::new().unwrap();
        let path = work_unit_log_path(tmp.path(), &u);
        write_log(&path, &[], &log);
        let (calls, status) = run_projection_once(path, u.clone());
        assert_eq!(calls, expected_calls, "{name}");
        assert_eq!(
            (status.offset, status.error.is_some()),
            expected_status,
            "{name}: {status:?}"
        );
    }
}

/// The paths of the drawn artifacts, each with the extension that its kept
/// copies below `versions/` have, in the order in which an event names them.
/// One lies two folders deep and has a folder and a name that start with a
/// dot, one has a dot only in its folder's name, and one lies in a folder
/// with the name of a folder of katai.
const ARTIFACT_PATHS: [(&str, &str); 5] = [
    (".hidden/deep/.notes", ""),
    ("brief.md", ".md"),
    ("checks/a-read.md", ".md"),
    ("v1.2/notes", ""),
    ("versions/b.json", ".json"),
];
/// The texts of the drawn artifacts. They are few, so that an artifact is
/// often left as it was or goes back to an earlier text, and two of them
/// have the same length.
const ARTIFACT_TEXTS: [&str; 3] = ["one", "two", "three"];
/// How many steps a drawn unit has at most. The number is picked and not
/// measured.
const MAX_ARTIFACT_STEPS: usize = 5;

/// What the artifacts of a unit are at one step, and what happens before
/// the step.
#[derive(Clone, Debug)]
struct DrawnArtifactStep {
    /// The text of the artifact at each position of `ARTIFACT_PATHS`, or
    /// `None` where it is not there.
    texts: Vec<Option<&'static str>>,
    /// Whether the server restarts before the step.
    restarts: bool,
    /// Which of the unit's two runs the step belongs to.
    run: Index,
    /// The position in `ARTIFACT_PATHS` of an artifact beside whose copies
    /// the test puts a file that no event names, as a crash leaves one.
    leftover: Option<Index>,
}

impl DrawnArtifactStep {
    /// Returns the path, the extension and the text of each artifact that is
    /// there at the step, in the order of `ARTIFACT_PATHS`.
    fn artifacts(&self) -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
        ARTIFACT_PATHS
            .into_iter()
            .zip(&self.texts)
            .filter_map(|((path, extension), text)| Some((path, extension, (*text)?)))
    }

    /// Writes the artifacts of the step into the folder `artifacts` of the
    /// unit whose folder is `folder`, and deletes the others. The first
    /// artifact makes the folder.
    fn write(&self, folder: &Path) {
        for ((path, _), text) in ARTIFACT_PATHS.iter().zip(&self.texts) {
            let path = folder.join("artifacts").join(path);
            if let Some(text) = text {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, text).unwrap();
            } else if path.exists() {
                fs::remove_file(&path).unwrap();
            }
        }
        // A link in the folder is no artifact, so no event may name it.
        #[cfg(unix)]
        if folder.join("artifacts").is_dir() && !folder.join("artifacts/link.md").exists() {
            std::os::unix::fs::symlink("../messages/m.md", folder.join("artifacts/link.md"))
                .unwrap();
        }
    }

    /// Puts the file of `leftover` into the folder `folder` of the unit, and
    /// returns its path in that folder. Its name is the digest of the
    /// artifact's text. If katai named a copy by its bytes, the new copy
    /// would meet the leftover at its path, and the append would fail.
    fn write_leftover(&self, folder: &Path) -> Option<String> {
        let at = self.leftover?.index(ARTIFACT_PATHS.len());
        let (path, extension) = ARTIFACT_PATHS[at];
        let text = self.texts[at]?;
        let digest = String::from(Sha256Hex::of(text.as_bytes()));
        let leftover = format!("versions/{path}/{digest}{extension}");
        fs::create_dir_all(folder.join("versions").join(path)).unwrap();
        fs::write(folder.join(&leftover), text).unwrap();
        Some(leftover)
    }
}

fn drawn_artifact_step() -> impl Strategy<Value = DrawnArtifactStep> {
    let text = prop::option::of(prop::sample::select(ARTIFACT_TEXTS.to_vec()));
    (
        prop::collection::vec(text, ARTIFACT_PATHS.len()),
        any::<bool>(),
        any::<Index>(),
        any::<Option<Index>>(),
    )
        .prop_map(|(texts, restarts, run, leftover)| DrawnArtifactStep {
            texts,
            restarts,
            run,
            leftover,
        })
}

/// Collects the versions of the artifacts of the unit `u`, whose folder is
/// `folder`, and appends an event of a step of `run` that names them, both
/// with the time `at`. Returns the files that the event names.
async fn append_step_with_artifacts(
    logs: &RunningLogs,
    u: &WorkUnitKey,
    folder: &Path,
    run: RunId,
    at: Timestamp,
) -> Vec<FileRef> {
    let unit = query(&work_unit_queries(logs, u), WorkUnitQuery::Started)
        .await
        .unwrap()
        .expect("the test started the unit");
    let files = collect_artifact_versions(folder, &unit.artifact_manifest, at).unwrap();
    let step = StepInvoked {
        run,
        // The state finds the run by its id and takes the stage from the
        // run's start, so one stage serves the steps of both runs.
        stage: "build".to_owned(),
        step: "show".to_owned(),
        run_values: BTreeMap::new(),
        step_values: BTreeMap::new(),
        with_frame: false,
        work_items: None,
        brief_status: None,
        lessons_status: None,
    };
    let origin = Origin { at, ..an_origin() };
    let recorded = logs.append_work_unit(u, step, origin, files).await.unwrap();
    recorded.files
}

/// What the events of the steps so far named, from which the test knows
/// what the next event has to name.
#[derive(Default)]
struct NamedCopies {
    /// The text and the copy of each artifact at the latest step.
    latest: BTreeMap<&'static str, (&'static str, String)>,
    /// The copies of each artifact, in the order of the steps that made
    /// them.
    of_artifact: BTreeMap<&'static str, Vec<String>>,
    /// The text of every copy.
    texts: BTreeMap<String, &'static str>,
}

impl NamedCopies {
    /// Checks the files `named`, which the event of `step` names, against
    /// the artifacts of the step, and adds them.
    fn check_and_add(
        &mut self,
        step: &DrawnArtifactStep,
        named: &[FileRef],
        leftovers: &BTreeSet<String>,
    ) -> Result<(), TestCaseError> {
        // The event names one file per artifact and in the order of the
        // artifacts, so an equal count leaves none for a link, a message or
        // a draft.
        prop_assert_eq!(named.len(), step.artifacts().count(), "{:?}", named);
        let mut latest = BTreeMap::new();
        for ((artifact, extension, text), file) in step.artifacts().zip(named) {
            let copy = String::from(file.path.clone());
            // The id of a copy is a UUID, which has 36 characters and no
            // dot, so the name has no extension beside the artifact's.
            let id = copy
                .strip_prefix(&format!("versions/{artifact}/"))
                .and_then(|name| name.strip_suffix(extension));
            prop_assert!(
                id.is_some_and(|i| i.len() == 36 && !i.contains('.')),
                "{} is no copy of {}",
                copy,
                artifact
            );
            prop_assert_eq!(file.size, text.len() as u64);
            prop_assert_eq!(&file.sha256, &Sha256Hex::of(text.as_bytes()));

            match self.latest.get(artifact) {
                Some((earlier, kept)) if *earlier == text => prop_assert_eq!(&copy, kept),
                // The artifact is new, came back or has another text than at
                // the step before, so its copy is one that no event named
                // and no crash left.
                _ => {
                    prop_assert!(!self.texts.contains_key(&copy) && !leftovers.contains(&copy));
                    self.of_artifact
                        .entry(artifact)
                        .or_default()
                        .push(copy.clone());
                    self.texts.insert(copy.clone(), text);
                }
            }
            latest.insert(artifact, (text, copy));
        }
        self.latest = latest;
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_step_keeps_each_changed_artifact_and_names_every_artifact_on_disk(
        steps in prop::collection::vec(drawn_artifact_step(), 1..=MAX_ARTIFACT_STEPS),
    ) {
        // The test changes the artifacts of one unit before each step, and
        // compares what the step's event names with the artifacts that it
        // wrote and with the copies that the earlier events named.
        //
        // 1. We start a unit with two runs, and put a message and a draft
        //    into its folder, which are no artifacts.
        // 2. For each step we restart the server where the step says so,
        //    write the artifacts and the leftover of a crash, and append the
        //    step with the versions of its artifacts.
        // 3. We check that the names of each artifact's copies sort in the
        //    order of the steps that made them, and that every copy still
        //    has its text.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (mut logs, mut _panicked) = started(&rt, data);

        // 1. start a unit with two runs
        let first = rt
            .block_on(logs.start_work_unit("feed-518cce", an_origin()))
            .unwrap();
        let u = first.meta.work_unit.clone().unwrap();
        let folder = work_unit_folder(data, &u);
        let runs = ["plan", "build"].map(|stage| {
            let start = RunStarted {
                stage: stage.to_owned(),
                checkout: serde_json::from_value("/src/a".into()).unwrap(),
            };
            let started = rt.block_on(append_run_event(&logs, &u, start.into()));
            RunId::started_by(&started).expect("the event starts a run")
        });
        for path in ["messages/m.md", "drafts/d.md"] {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), "one").unwrap();
        }

        // 2. write the artifacts and append each step
        let mut copies = NamedCopies::default();
        let mut leftovers = BTreeSet::new();
        let mut at = an_origin().at;
        for s in &steps {
            if s.restarts {
                rt.block_on(join_all_tasks(logs.close()));
                (logs, _panicked) = started(&rt, data);
            }
            s.write(&folder);
            leftovers.extend(s.write_leftover(&folder));
            // The ids of two copies sort by time only where their events lie
            // in different milliseconds, and step 3 compares that order.
            at += SignedDuration::from_secs(1);
            let run = *s.run.get(&runs);
            let named = rt.block_on(append_step_with_artifacts(&logs, &u, &folder, run, at));
            copies.check_and_add(s, &named, &leftovers)?;
        }

        // 3. check the names and the texts of the copies
        for of_artifact in copies.of_artifact.values() {
            prop_assert!(of_artifact.is_sorted(), "{:?}", of_artifact);
        }
        for (copy, text) in &copies.texts {
            prop_assert_eq!(&fs::read_to_string(folder.join(copy)).unwrap(), text);
        }
        rt.block_on(join_all_tasks(logs.close()));
    }
}

#[test]
fn a_start_whose_claim_fails_names_the_claim_and_starts_no_tasks_on_disk() {
    // This test is an example, because no generator draws a disk that
    // refuses a folder.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);
    let units = work_units_folder(data, "feed-518cce");
    // The test makes the repository's folder, because the server's start
    // on an empty data folder makes none.
    fs::create_dir_all(units.parent().unwrap()).unwrap();
    // The file lies where the folder of the repository's units would be
    // made. A start of a unit claims the unit's number by making its
    // folder there, and no system makes a folder below a file. The file
    // comes after the server's start, which could not list the units of
    // such a repository.
    fs::write(&units, b"").unwrap();
    let failed = rt.block_on(logs.start_work_unit("feed-518cce", an_origin()));
    assert!(
        matches!(failed, Err(AppendError::Claim(StateError::Folders(_)))),
        "{failed:?}"
    );
    // The close gives the root log's two tasks, the unit starter and the index
    // of the units alone, so the failed claim started none.
    assert_eq!(logs.close().len(), 4);
}

#[test]
fn a_close_in_the_middle_of_a_start_stops_it_and_leaves_its_folder_on_disk() {
    // This test is an example, because the case is one fixed order of steps.
    // The test calls `serve_work_unit_start` itself and not through the unit
    // starter, because it could not know whether the unit starter has taken
    // the message when it closes.
    //
    // 1. We hold the runtime's one blocking thread with a call that waits
    //    on a channel of the test.
    // 2. We poll the start once. Its step 1 copies the keys, and its
    //    blocking call waits behind the held thread.
    // 3. We close the running logs, and only then let the held thread go.
    // 4. We await the start, which claims its folder and then finds the
    //    server closed. It fails with `Stopped`, and the close gave no task
    //    of the unit.
    // 5. We serve one more start, as the unit starter does for a message
    //    that waited in its mailbox at the close. It fails with `Stopped`
    //    before it claims a folder, so a read of the data folder reports
    //    unit 1 alone as a folder without a unit.

    // 1. hold the blocking thread
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (logs, _panicked) = started(&rt, data);
    let (release, held) = std::sync::mpsc::channel::<()>();
    rt.spawn_blocking(move || held.recv().ok());

    let (failed, tasks) = rt.block_on(async {
        // 2. poll the start once
        let mut start =
            std::pin::pin!(logs.serve_work_unit_start("feed-518cce".to_owned(), an_origin()));
        tokio::select! {
            biased;
            r = &mut start => unreachable!("the start ended behind the held thread: {r:?}"),
            () = std::future::ready(()) => {}
        }

        // 3. close, then let the thread go
        let tasks = logs.close();
        release.send(()).unwrap();

        // 4. await the start
        (start.await, tasks)
    });
    assert!(matches!(failed, Err(AppendError::Stopped)), "{failed:?}");
    // The close gives the root log's two tasks, the unit starter and the index
    // of the units, so the start made no task.
    assert_eq!(tasks.len(), 4);
    rt.block_on(join_all_tasks(tasks));

    // 5. serve a start after the close
    let after = rt.block_on(logs.serve_work_unit_start("feed-518cce".to_owned(), an_origin()));
    assert!(matches!(after, Err(AppendError::Stopped)), "{after:?}");
    let (_, report) = load_logs(data).unwrap();
    assert_eq!(report.folders_without_work_unit, vec![work_unit_of_feed(1)]);
}

#[test]
fn a_task_that_panics_sends_its_notice_and_its_text_on_disk() {
    // No write of the program panics without a defect, so the test's write
    // panics in place of the log's append.
    let tmp = TempDir::new().unwrap();
    let rt = Runtime::new().unwrap();
    let (logs, mut panicked) = started(&rt, tmp.path());
    let write: WriteFn<RootLog> = Box::new(|_| panic!("the test's write panics"));
    let failed = rt.block_on(append(logs.root_log().unwrap(), write));
    // The writer's panic drops the message with its reply.
    assert!(matches!(failed, Err(AppendError::Stopped)), "{failed:?}");
    assert_eq!(rt.block_on(panicked.recv()), Some(()));
    let (_, panics) = rt.block_on(join_all_tasks(logs.close()));
    let texts: Vec<_> = panics.into_iter().map(|Panicked(p)| p).collect();
    assert_eq!(texts, vec!["the test's write panics".to_owned()]);
}
