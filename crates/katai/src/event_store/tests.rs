//! The tests of the event store. Each runs on real files in a temporary
//! data folder, with a runtime of its own, whose context the test enters
//! before it starts the event store.

use super::*;
use crate::artifacts::collect_artifact_versions;
use crate::repository_location::read_repository_location;
use crate::repository_location::tests::{add_worktree, make_repository, run_git};
// The tests that take the rights of a file or a folder run on Unix alone,
// and so do the helpers and the names marked `cfg(unix)`, which only they
// use.
#[cfg(unix)]
use crate::event::EventFilePath;
use crate::event::tests::{
    a_recorded, a_resolved_path, an_agent, drawn_lifecycle_event, drawn_step_invoked,
    resolved_path_of, work_unit_of_feed, worktree_path_of,
};
use crate::event::{
    Event, FileRef, RecordedCall, RunId, RunStarted, Sha256Hex, StepInvoked, WorkUnitAcquired,
    WorkUnitReleased, WorkUnitStarted,
};
use crate::files::{root_log_path, work_unit_folder};
use crate::log::tests::origin_at_a_fixed_time;
use crate::programs::Git;
#[cfg(unix)]
use crate::read_model::tests::HALF_A_LINE;
use crate::read_model::tests::{
    CASES_ON_DISK, MAX_PICKS, MAX_WORK_UNITS, a_changed_line, a_spelling_of, a_work_unit_started,
    drawn_paths, drawn_repository_streams, drawn_runs, drawn_work_unit_streams, first_seen,
    interleaved, lifecycle_state_of, origin_of, repositories_of, sorted_by_path, started_ids,
    work_units_of, write_log,
};
use crate::read_model::{
    UnfinishedRun, WorkUnit, WorkUnitLifecycleState, WorkUnitQuery, load_logs,
};
use jiff::{SignedDuration, Timestamp};
use messages::{TaskPanic, join_all_tasks};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeSet;
use std::fs;
#[cfg(unix)]
use std::io::Write as _;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// Loads the logs of `data` and starts the event store on them, in the
/// context of `rt`, which spawns the store's tasks. Returns the event store
/// with the receiver of the notice that a task panicked, which a test keeps
/// so that the channel stays open.
pub(crate) fn started(rt: &Runtime, data: &Path) -> (Arc<EventStore>, mpsc::UnboundedReceiver<()>) {
    let (loaded, _) = load_logs(data).unwrap();
    let _entered = rt.enter();
    start_event_store(loaded, data.to_path_buf())
}

/// Returns the path of a main worktree whose folder is named `name`.
fn path_of(name: &str) -> MainWorktreePath {
    worktree_path_of(&format!("/src/{name}"))
}

/// Returns the event that records the repository `name`, whose main worktree
/// is at `path_of(name)`.
fn seen(name: &str) -> RepositorySeen {
    RepositorySeen {
        folder_name: name.to_owned(),
        main_worktree: path_of(name),
    }
}

/// Returns the mailbox of the projection of the running unit `u`.
fn work_unit_queries(
    store: &EventStore,
    u: &WorkUnitKey,
) -> mpsc::UnboundedSender<QueryMessage<WorkUnitLog>> {
    store.work_unit_log(u).unwrap().queries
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

/// Checks that the root log's projection answers, for the main worktree of
/// each of `streams`, the repository that the stream's first event names,
/// or none while `events`, the events that the log holds, lack that event.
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
                RootQuery::RepositoryByMainWorktree(named.main_worktree.clone()),
            ))
            .unwrap();
        // The log gets the events of a stream in their order, so it holds
        // none of them where it does not hold the first.
        let is_recorded = events.iter().any(|r| r.id == stream[0].id);
        let expected: Vec<Repository> = is_recorded.then_some(named).into_iter().collect();
        prop_assert_eq!(answer, expected);
    }
    Ok(())
}

/// Checks that the projection of each unit of `streams` answers the id of
/// the stream's first event.
fn check_work_units(
    rt: &Runtime,
    store: &EventStore,
    streams: &[(WorkUnitKey, Vec<RecordedEvent>)],
) -> Result<(), TestCaseError> {
    for (u, stream) in streams {
        if let Some(first) = stream.first() {
            let answer = rt
                .block_on(query(
                    &work_unit_queries(store, u),
                    WorkUnitQuery::WholeWorkUnit,
                ))
                .unwrap();
            prop_assert_eq!(answer.map(|s| s.start_event_id), Some(first.id));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn appends_land_in_their_logs_read_model_and_a_close_handles_every_message_on_disk(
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
        // and the part that is appended through the event store.

        // The first part of each log lies on the disk when the event store
        // starts, and every projection answers what that part holds.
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
        let (store, _panic_notices) = started(&rt, &data);
        let root_queries = store.root_log().unwrap().queries;
        check_root(&rt, &root_queries, &repositories, &on_disk)?;
        let on_disk_streams: Vec<_> =
            work_unit_parts.iter().map(|(u, first, _)| (u.clone(), first.clone())).collect();
        check_work_units(&rt, &store, &on_disk_streams)?;

        // Every event of the appended part but the last of each log is
        // appended and awaited.
        let mut root_events = on_disk;
        let (root_awaited, root_last) = to_append.split_at(to_append.len().saturating_sub(1));
        for r in root_awaited {
            let Event::RepositorySeen(k) = r.event.clone() else {
                unreachable!("the root log holds only repositories seen")
            };
            rt.block_on(store.append_to_root_log(k, origin_of(r))).unwrap();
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
                    .block_on(store.append_to_work_unit_log(&u, k, origin_of(r), Vec::new()))
                    .unwrap();
                stream.push(recorded);
            }
            last_of_work_units.extend(last.first().map(|r| (u.clone(), r.clone())));
            streams.push((u, stream));
        }

        // Every projection is queried again, and answers what the part on
        // the disk and the awaited appends hold.
        check_root(&rt, &root_queries, &repositories, &root_events)?;
        check_work_units(&rt, &store, &streams)?;

        // The last event of each log that has one left is sent, and the
        // close follows at once. The append's first poll sends its message
        // and then waits for the reply, so the ready branch wins and drops
        // the append.
        rt.block_on(async {
            for r in root_last {
                let Event::RepositorySeen(k) = r.event.clone() else {
                    unreachable!("the root log holds only repositories seen")
                };
                tokio::select! {
                    biased;
                    _ = store.append_to_root_log(k, origin_of(r)) => {}
                    () = std::future::ready(()) => {}
                }
            }
            for (u, r) in &last_of_work_units {
                let Event::WorkUnitStarted(k) = r.event.clone() else {
                    unreachable!("a unit's log holds only `WorkUnitStarted` events")
                };
                tokio::select! {
                    biased;
                    _ = store.append_to_work_unit_log(u, k, origin_of(r), Vec::new()) => {}
                    () = std::future::ready(()) => {}
                }
            }
        });
        // A projection ends only once every handle of its mailbox is gone,
        // the test's own included.
        drop(root_queries);
        let tasks = store.close();

        // Every task is joined, and an append after the close fails.
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        prop_assert!(panics.is_empty(), "{panics:?}");
        // No truncation is pending, so no writer leaves a warning.
        prop_assert!(warnings.is_empty(), "{warnings:?}");
        let after = rt.block_on(store.append_to_root_log(seen("after"), origin_at_a_fixed_time()));
        prop_assert!(matches!(after, Err(AppendError::Stopped)), "{after:?}");

        // The message of a dropped append to the root log may still wait in
        // the mailbox at the close. Where its event is the first of its
        // worktree, a read of the logs from the disk shows that it landed
        // too: the read model holds every drawn repository.
        let (again, _) = load_logs(&data).unwrap();
        prop_assert_eq!(sorted_by_path(again.root_log.read_model.clone()), repositories_of(&repositories));
        // A unit holds the id of its first event. Each unit's first event
        // lies on the disk, so `streams` holds its id, and the dropped
        // appends to the units, whose ids the test never learns, are none of
        // the first events. So this comparison does not show whether those
        // appends landed.
        let known: Vec<Vec<RecordedEvent>> = streams.into_iter().map(|(_, s)| s).collect();
        prop_assert_eq!(started_ids(&again), work_units_of(&known));
    }
}

/// How many main worktrees
/// `a_worktree_is_one_repository_from_its_first_call_on_disk` draws at most,
/// and how many calls of `find_or_record_repository` for each. The numbers
/// are picked and not measured.
const MAX_WORKTREES: usize = 3;
const MAX_CALLS: usize = 4;

/// Draws a few main worktrees, each as the paths of the calls for it. The
/// paths of one worktree differ only in case. One worktree's path is that
/// of another with a letter more, so that a lookup by the start of a path
/// finds the wrong repository.
fn drawn_calls_per_worktree() -> impl Strategy<Value = Vec<Vec<MainWorktreePath>>> {
    drawn_paths(1..MAX_WORKTREES).prop_flat_map(|mut paths| {
        let longer = paths.first().map(|p| format!("{p}x"));
        paths.extend(longer);
        paths
            .into_iter()
            .map(|p| prop::collection::vec(a_spelling_of(p), 1..=MAX_CALLS))
            .collect::<Vec<_>>()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_worktree_is_one_repository_from_its_first_call_on_disk(
        calls in drawn_calls_per_worktree(),
    ) {
        // The test asks for each drawn worktree several times at one moment,
        // once more later, and again after a restart.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let root_log = root_log_path(data);
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, data);

        // Before any call, a lookup of each worktree gives none, and the
        // root log stays without a line.
        for paths in &calls {
            prop_assert_eq!(rt.block_on(store.find_repository(&paths[0])).unwrap(), None);
        }
        prop_assert_eq!(line_count(&root_log), 0);

        // Every call is sent at one moment, each as a task of its own.
        let returned = rt.block_on(async {
            let mut set = JoinSet::new();
            for (i, paths) in calls.iter().enumerate() {
                for p in paths {
                    let (store, p) = (Arc::clone(&store), p.clone());
                    set.spawn(async move {
                        (i, store.find_or_record_repository(&p, origin_at_a_fixed_time()).await)
                    });
                }
            }
            set.join_all().await
        });
        // The calls for one worktree return one repository, whose path is
        // one of the paths sent and whose name comes from that path.
        let mut found: BTreeMap<usize, Repository> = BTreeMap::new();
        for (i, r) in returned {
            let r = r.unwrap();
            prop_assert!(calls[i].contains(&r.main_worktree), "{:?}", r);
            prop_assert_eq!(&r.folder_name, &repository_folder_name(&r.main_worktree));
            let first = found.entry(i).or_insert_with(|| r.clone());
            prop_assert_eq!(&*first, &r);
        }
        // Two worktrees have two names.
        let names: BTreeSet<&String> = found.values().map(|r| &r.folder_name).collect();
        prop_assert_eq!(names.len(), calls.len());

        // Two calls at one moment may both write a line, so the root log has
        // at least one per worktree and at most one per call.
        let lines = line_count(&root_log);
        let sent = calls.iter().map(Vec::len).sum();
        prop_assert!((calls.len()..=sent).contains(&lines), "{} lines", lines);

        // Each worktree is called and looked up again, in upper case, before
        // and after a restart. Each time it gives the repository that the
        // calls at one moment returned, and adds no line.
        let ask_again = |store: &EventStore| {
            for (i, r) in &found {
                let path = calls[*i][0].as_path().to_str().unwrap().to_uppercase();
                let c = worktree_path_of(&path);
                let looked_up = rt.block_on(store.find_repository(&c)).unwrap();
                prop_assert_eq!(looked_up.as_ref(), Some(r));
                let called = rt.block_on(store.find_or_record_repository(&c, origin_at_a_fixed_time())).unwrap();
                prop_assert_eq!(&called, r);
            }
            prop_assert_eq!(line_count(&root_log), lines);
            Ok(())
        };
        ask_again(&store)?;
        rt.block_on(join_all_tasks(store.close()));
        let (store, _panic_notices) = started(&rt, data);
        ask_again(&store)?;
        rt.block_on(join_all_tasks(store.close()));
    }
}

#[test]
fn a_linked_worktree_shares_its_repository_and_a_clone_or_a_moved_main_worktree_has_its_own() {
    // This test is an example, because the layouts of a repository are few
    // and each takes several runs of git. Every main worktree here is a
    // folder `feed`, so a lookup by the folder's name alone would take them
    // for one repository.

    // A repository gets a linked worktree and a clone. The worktree gives
    // the repository of its main worktree, and the clone gives another one.
    let git = Git::find().unwrap();
    let tmp = TempDir::new().unwrap();
    let at = |name: &str| tmp.path().join(name);
    let data = at("data");
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, &data);
    let repository_of = |folder: &str| {
        let c = read_repository_location(&git, &at(folder))
            .unwrap()
            .unwrap();
        rt.block_on(store.find_or_record_repository(&c.main_worktree, origin_at_a_fixed_time()))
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

    // The first repository gets a unit, and then its main worktree is moved.
    // The moved worktree gives a new repository, whose first unit has the
    // number 1. The unit of the old one is still on the disk.
    let start_unit = |r: &Repository| {
        let (u, _first_event) = rt
            .block_on(store.start_work_unit(&r.folder_name, origin_at_a_fixed_time()))
            .unwrap();
        u
    };
    let old_unit = start_unit(&first);
    fs::create_dir(at("third")).unwrap();
    fs::rename(at("first/feed"), at("third/feed")).unwrap();
    let moved = repository_of("third/feed");
    assert!(moved.folder_name != first.folder_name && moved.folder_name != clone.folder_name);
    assert_eq!(start_unit(&moved).number, 1);
    assert_eq!(line_count(&work_unit_log_path(&data, &old_unit)), 1);
    rt.block_on(join_all_tasks(store.close()));
}

/// Puts a file below the folder of the unit `u` in `data`, appends to
/// that unit of `store` an event whose file goes to the same path, and
/// checks that the append fails there with `FileExists`, before its line.
/// The path holds `n`, and each call takes its own, so that no step
/// depends on a file that an earlier step left.
#[cfg(unix)]
fn fail_on_an_existing_path(
    rt: &Runtime,
    store: &EventStore,
    data: &Path,
    u: &WorkUnitKey,
    n: u32,
) {
    let failed = rt.block_on(store.append_to_work_unit_log(
        u,
        WorkUnitStarted {},
        origin_at_a_fixed_time(),
        vec![event_file_at_existing_path(data, u, n)],
    ));
    assert!(
        matches!(failed, Err(AppendError::Write(LogError::FileExists { .. }))),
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
        path: EventFilePath::try_from(relative_path).unwrap(),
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
    // make the truncation fail.

    // The start loads the log, so the synced offset is the one that the load
    // reached.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let u = work_unit_of_feed(1);
    let path = work_unit_log_path(data, &u);
    write_log(&path, &[a_work_unit_started(&u, Vec::new())], b"");
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);
    let loaded = fs::read(&path).unwrap();
    let append = || {
        rt.block_on(store.append_to_work_unit_log(
            &u,
            WorkUnitStarted {},
            origin_at_a_fixed_time(),
            Vec::new(),
        ))
    };

    // A failed append truncates the log to the synced offset, also where a
    // whole line follows it, and the next append writes there.
    let whole_line = a_work_unit_started(&u, Vec::new()).to_line();
    append_bytes(&path, &[whole_line.as_slice(), HALF_A_LINE].concat());
    fail_on_an_existing_path(&rt, &store, data, &u, 1);
    assert_eq!(fs::read(&path).unwrap(), loaded);
    let second = append().unwrap().to_line();
    let after_second = [loaded, second].concat();
    assert_eq!(fs::read(&path).unwrap(), after_second);
    // The same holds at the offset that this append moved.
    append_bytes(&path, &[whole_line.as_slice(), HALF_A_LINE].concat());
    fail_on_an_existing_path(&rt, &store, data, &u, 4);
    assert_eq!(fs::read(&path).unwrap(), after_second);

    // Where the truncation fails too, each append tries it again and fails
    // with its error, until one succeeds and writes its line.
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
    fail_on_an_existing_path(&rt, &store, data, &u, 2);
    let still = append();
    assert!(
        matches!(
            still,
            Err(AppendError::Write(LogError::NotTruncated { .. }))
        ),
        "{still:?}"
    );
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let third = append().unwrap().to_line();
    let after_third = [after_second, third].concat();
    assert_eq!(fs::read(&path).unwrap(), after_third);

    // Where the truncation still fails at the stop, the writer's warning
    // names the log and the synced offset.
    append_bytes(&path, HALF_A_LINE);
    read_only(&path);
    fail_on_an_existing_path(&rt, &store, data, &u, 3);
    let (warnings, panics) = rt.block_on(join_all_tasks(store.close()));
    assert!(panics.is_empty(), "{panics:?}");
    let truncations_failed: Vec<_> = warnings
        .iter()
        .map(|w| (w.path.clone(), w.synced_offset))
        .collect();
    assert_eq!(truncations_failed, vec![(path, after_third.len() as u64)]);
    // `open_log` truncates the log and then opens it to append. The error
    // shows that the truncation of the half line is the step that failed.
    assert!(
        matches!(warnings[0].error, LogError::NotTruncated { .. }),
        "{warnings:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_failed_truncation_names_the_offset_that_a_load_reached_on_disk() {
    use std::os::unix::fs::PermissionsExt;
    // Where a truncation fails and stays pending until the stop, the
    // writer's warning names the offset that the server's start loaded the
    // log to, because no write moved that offset.

    // The log of a unit is written before the start, so the start loads it.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let u = work_unit_of_feed(1);
    let path = work_unit_log_path(data, &u);
    write_log(&path, &[a_work_unit_started(&u, Vec::new())], b"");
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);

    // The test leaves half a line, lets the log only be read, and makes an
    // append fail, so the truncation fails and stays pending.
    let loaded_to = fs::metadata(&path).unwrap().len();
    append_bytes(&path, HALF_A_LINE);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // A user whom the rights do not stop, as root in a container, can
    // truncate the log, and the test has nothing to show.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    fail_on_an_existing_path(&rt, &store, data, &u, 1);

    // The stop names the log at the offset that its load reached.
    let (warnings, panics) = rt.block_on(join_all_tasks(store.close()));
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
    // make a read fail on demand.
    use crate::read_model::tests::without_permissions;

    // The first event, `a`, is appended, and the projection folds it.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path().join("data");
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, &data);
    rt.block_on(store.append_to_root_log(seen("a"), origin_at_a_fixed_time()))
        .unwrap();
    let root_queries = store.root_log().unwrap().queries;
    let answer = |name: &str| {
        rt.block_on(query(
            &root_queries,
            RootQuery::RepositoryByMainWorktree(path_of(name)),
        ))
        .unwrap()
        .into_iter()
        .next()
    };

    // The writer keeps its file open, so its writes still go through while
    // the rights are taken: the line of `b` lands, and its read fails.
    let mut ran = false;
    without_permissions(&data, || {
        ran = true;
        let failed = rt.block_on(store.append_to_root_log(seen("b"), origin_at_a_fixed_time()));
        assert!(matches!(failed, Err(AppendError::Read(_))), "{failed:?}");
        // The projection keeps the event that it folded before the read
        // failed.
        assert!(answer("a").is_some() && answer("b").is_none());
        // Before its write, the writer waits for the projection, meets the
        // failure, makes the projection read again, and writes nothing
        // where that read fails too.
        let again = rt.block_on(store.append_to_root_log(seen("c"), origin_at_a_fixed_time()));
        assert!(matches!(again, Err(AppendError::Read(_))), "{again:?}");
    });
    // A user whom the rights do not stop, as root in a container, reads the
    // log, and the test has nothing to show.
    if !ran {
        return;
    }

    // With the rights back, `d` is appended. The projection reads again and
    // folds `b` and `d`.
    rt.block_on(store.append_to_root_log(seen("d"), origin_at_a_fixed_time()))
        .unwrap();
    assert!(answer("a").is_some() && answer("b").is_some() && answer("d").is_some());
    assert!(answer("c").is_none());
    // The append of `b` failed with `Read`, and its line is on the disk
    // all the same: only its fold failed.
    assert_eq!(line_count(&root_log_path(&data)), 3);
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

/// Draws the starts of a few repositories. Each has no unit on the disk, or
/// one that is started or damaged, and gets a few units to start.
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
    store: &EventStore,
    expected: &BTreeMap<WorkUnitKey, T>,
    of_listed: fn(Result<WorkUnitSummary, Arc<LogError>>) -> T,
) -> Result<(), TestCaseError> {
    let repositories: BTreeSet<&String> =
        expected.keys().map(|u| &u.repository_folder_name).collect();
    for name in repositories {
        let listed: BTreeMap<WorkUnitKey, T> = rt
            .block_on(store.list_work_units(name))
            .unwrap()
            .into_iter()
            .map(|(u, summary)| (u, of_listed(summary)))
            .collect();
        let expected_of_repository: BTreeMap<WorkUnitKey, T> = expected
            .iter()
            .filter(|(u, _)| u.repository_folder_name == *name)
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
        // A drawn event. The starts after the restart pass its time,
        // session, working folder and cause as their origin.
        described in a_recorded(
            &WorkUnitLog(work_unit_of_feed(1)),
            Just(Event::WorkUnitStarted(WorkUnitStarted {})),
        ),
    ) {
        // The test knows each repository's numbers from what it drew. In
        // whatever order the unit starter serves them, n starts after a
        // unit `h` take h + 1 to h + n, and 1 to n where the repository has
        // no unit.

        // The test first writes the log of each unit that the disk holds
        // before the server starts.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let key = |repository: &str, number: u32| WorkUnitKey {
            repository_folder_name: repository.to_owned(),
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
        let (store, _panic_notices) = started(&rt, data);
        // Every drawn unit is started at one moment. tokio joins several
        // futures of a list only as the tasks of a `JoinSet`, and katai does
        // not depend on the `futures` crate. So each start is a task that
        // holds a clone of the event store.
        let started_units: Vec<(WorkUnitKey, RecordedEvent)> = rt
            .block_on(async {
                let mut set = JoinSet::new();
                for s in &starts {
                    for _ in 0..s.count {
                        let (store, name) = (Arc::clone(&store), s.repository.clone());
                        set.spawn(async move { store.start_work_unit(&name, origin_at_a_fixed_time()).await });
                    }
                }
                set.join_all().await
            })
            .into_iter()
            .collect::<Result<_, _>>()
            .unwrap();
        // Each event names the unit that its start returned, and the numbers
        // of a repository are the expected ones. The damaged unit counts too,
        // so the numbers follow it.
        for (u, first_event) in &started_units {
            prop_assert_eq!(first_event.meta.work_unit.as_ref(), Some(u));
        }
        let highest = |s: &DrawnStarts| s.on_disk.map_or(0, |(number, _)| number);
        for s in &starts {
            let numbers: BTreeSet<u32> = started_units
                .iter()
                .map(|(u, _)| u)
                .filter(|u| u.repository_folder_name == s.repository)
                .map(|u| u.number)
                .collect();
            // Two starts with one number would leave the set a number
            // short.
            let h = highest(s);
            prop_assert_eq!(numbers, (h + 1..=h + s.count).collect::<BTreeSet<_>>());
        }
        // The projection of each started unit answers the id of the event
        // that its start returned.
        let mut streams: Vec<(WorkUnitKey, Vec<RecordedEvent>)> = started_units
            .into_iter()
            .map(|(u, first_event)| (u, vec![first_event]))
            .collect();
        check_work_units(&rt, &store, &streams)?;
        // The list of each repository holds its units, with the damaged one
        // as damaged.
        let mut usable_by_key: BTreeMap<WorkUnitKey, bool> =
            expected.iter().map(|(u, id)| (u.clone(), id.is_some())).collect();
        usable_by_key.extend(streams.iter().map(|(u, _)| (u.clone(), true)));
        check_lists(&rt, &store, &usable_by_key, |summary| summary.is_ok())?;

        // In the first repository, one more start is dropped and another is
        // awaited. The start's first poll sends its message and then waits
        // for the reply, so the ready branch wins and drops the start.
        let first = &starts[0];
        let (after_dropped_unit, after_dropped) = rt
            .block_on(async {
                tokio::select! {
                    biased;
                    _ = store.start_work_unit(&first.repository, origin_at_a_fixed_time()) => {}
                    () = std::future::ready(()) => {}
                }
                store.start_work_unit(&first.repository, origin_at_a_fixed_time()).await
            })
            .unwrap();
        // The unit starter serves its mailbox in order, so the awaited start
        // returns after the dropped one ended, and it gets the number after
        // the dropped one's.
        let dropped = key(&first.repository, highest(first) + first.count + 1);
        let awaited = key(&first.repository, dropped.number + 1);
        prop_assert_eq!(&after_dropped_unit, &awaited);
        usable_by_key.extend([(dropped.clone(), true), (awaited.clone(), true)]);
        streams.push((awaited, vec![after_dropped]));

        // Each unit whose event the test holds gets a second event.
        for (u, _) in &streams {
            rt.block_on(store.append_to_work_unit_log(
                u,
                WorkUnitStarted {},
                origin_at_a_fixed_time(),
                Vec::new(),
            ))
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
        // Appends to a damaged unit and to the keys of no unit are refused,
        // each time with the same error and with no byte written.
        let damaged = usable_by_key.iter().filter(|(_, usable)| !**usable).map(|(u, _)| u);
        for u in damaged.chain(&unknown) {
            let bytes = || fs::read(work_unit_log_path(data, u)).ok();
            let before = bytes();
            // The second append shows that the refusal stays.
            for _ in 0..2 {
                let refused = rt
                    .block_on(store.append_to_work_unit_log(
                        u,
                        WorkUnitStarted {},
                        origin_at_a_fixed_time(),
                        Vec::new(),
                    ));
                let is_expected = match refused {
                    Err(AppendError::UnknownWorkUnit { .. }) => unknown.contains(u),
                    Err(AppendError::WorkUnitDamaged { .. }) => !unknown.contains(u),
                    _ => false,
                };
                prop_assert!(is_expected, "{u:?}: {refused:?}");
            }
            prop_assert_eq!(bytes(), before);
        }
        let tasks = store.close();
        let loaded_at_start = starts
            .iter()
            .filter(|s| matches!(s.on_disk, Some((_, LogOnDisk::Started))))
            .count();
        // `streams` holds every unit that the test started, except the
        // dropped start's. The close gives two tasks for the root log, the
        // unit starter, the index of the units, the turn queue, and two for
        // each usable unit, the dropped start's too. So each append ran on the
        // tasks that the unit's start made, and a refused one started none.
        let usable = loaded_at_start + streams.len() + 1;
        prop_assert_eq!(tasks.len(), 5 + 2 * usable);
        // None of the tasks that the close gives panics or leaves a warning.
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        prop_assert!(panics.is_empty(), "{panics:?}");
        prop_assert!(warnings.is_empty(), "{warnings:?}");
        // A start and a list after the close fail with `Stopped`.
        let stopped = rt.block_on(store.start_work_unit(&first.repository, origin_at_a_fixed_time()));
        prop_assert!(matches!(stopped, Err(AppendError::Stopped)), "{stopped:?}");
        let unlisted = rt.block_on(store.list_work_units(&first.repository));
        prop_assert!(matches!(unlisted, Err(Stopped)), "{unlisted:?}");

        // A read of the logs from the disk finds every unit, the dropped
        // start's too, each with the id of its first event where the test
        // holds it.
        let (loaded, report) = load_logs(data).unwrap();
        let mut found = started_ids(&loaded);
        // The test never learned the id of the dropped start's event.
        prop_assert!(matches!(found.remove(&dropped), Some(Some(_))));
        expected.extend(streams.iter().map(|(u, stream)| (u.clone(), Some(stream[0].id))));
        prop_assert_eq!(found, expected);
        // The read reports no folder without a unit but the two that the
        // test made for keys of no unit, so the start after the close made
        // none.
        prop_assert_eq!(&report.folders_without_work_unit[..], &unknown[1..3]);
        // The server below opens the logs itself.
        drop(loaded);

        // The server starts again on the same files, and its lists hold
        // every unit that the read found.
        let (store, _panic_notices) = started(&rt, data);
        check_lists(&rt, &store, &usable_by_key, |summary| summary.is_ok())?;
        // One more unit in each repository gets the next number.
        for (i, s) in starts.iter().enumerate() {
            let (next_unit, next) = rt
                .block_on(store.start_work_unit(&s.repository, origin_of(&described)))
                .unwrap();
            // The first repository got two more units, of the dropped start
            // and of the awaited one.
            let since = if i == 0 { 2 } else { 0 };
            let number = highest(s) + s.count + since + 1;
            prop_assert_eq!(&next_unit, &key(&s.repository, number));
            prop_assert_eq!(next.meta.work_unit.as_ref(), Some(&next_unit));
            // The event holds what the caller of the start knew of it.
            prop_assert_eq!(next.at, described.at);
            prop_assert_eq!(
                (&next.meta.agent, &next.meta.working_folder, &next.meta.cause),
                (&described.meta.agent, &described.meta.working_folder, &described.meta.cause)
            );
        }
        // What a close leaves is checked at the first close. This join only
        // ends the tasks before the temporary folder goes.
        rt.block_on(join_all_tasks(store.close()));
    }
}

/// Appends `e` to the unit `u` of `store`, and returns the recorded event. `e`
/// is any event of a unit's log but the one that starts the unit.
async fn append_event(store: &EventStore, u: &WorkUnitKey, e: Event) -> RecordedEvent {
    // The append takes a kind and no `Event`, so each kind is appended as its
    // own type.
    let appended = match e {
        Event::RunStarted(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::StepInvoked(k) => {
            store
                .append_to_work_unit_log(u, *k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::RunEnded(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkUnitAcquired(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkUnitReleased(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkUnitArchived(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkUnitRestored(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkUnitFinished(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::WorkItemActivityRecorded(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::StatusCorrected(k) => {
            store
                .append_to_work_unit_log(u, k, origin_at_a_fixed_time(), Vec::new())
                .await
        }
        Event::RepositorySeen(_) | Event::WorkUnitStarted(_) => {
            unreachable!("no test appends a repository or a second start of a unit here")
        }
    };
    appended.unwrap()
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
        latest_unfinished_run: Some(UnfinishedRun {
            stage: s.stage.clone(),
            current_step: Some(s.step.clone()),
        }),
        // A step changes neither the holder nor the lifecycle state.
        ..before.clone()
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
        // For each unit the session that takes it, the lifecycle event that
        // follows, and whether the session then lets go of the unit.
        unit_changes in prop::collection::vec(
            (an_agent(), drawn_lifecycle_event(), any::<bool>()),
            LISTED_REPOSITORIES.len(),
        ),
        // One step for each unit after the restart.
        later_steps in prop::collection::vec(drawn_step_invoked(), LISTED_REPOSITORIES.len()),
        worktree in a_resolved_path(),
    ) {
        // The test keeps the expected summary of each unit from what it
        // drew, and asks for the lists after each event that it records.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, data);

        // Each entry of `LISTED_REPOSITORIES` gets a unit, a run in it and
        // the drawn steps of that run.
        let mut expected = BTreeMap::new();
        let mut run_ids = Vec::new();
        let drawn = steps_by_unit.into_iter().zip(unit_changes);
        for (name, (steps, changes)) in LISTED_REPOSITORIES.into_iter().zip(drawn) {
            let (u, _first_event) =
                rt.block_on(store.start_work_unit(name, origin_at_a_fixed_time())).unwrap();
            let mut summary = WorkUnitSummary {
                holder: None,
                lifecycle_state: WorkUnitLifecycleState::InFlight,
                work_items: Vec::new(),
                latest_activity: BTreeMap::new(),
                brief_status: None,
                lessons_status: None,
                latest_unfinished_run: None,
            };
            expected.insert(u.clone(), summary.clone());
            check_lists(&rt, &store, &expected, Result::unwrap)?;

            let run = RunStarted {
                stage: "plan".to_owned(),
                worktree: worktree.clone(),
                deferred_start: None,
            };
            let run_started = rt.block_on(append_event(&store, &u, run.into()));
            let id = RunId::started_by(&run_started).expect("the event starts a run");
            run_ids.push((u.clone(), id));
            summary.latest_unfinished_run = Some(UnfinishedRun {
                stage: "plan".to_owned(),
                current_step: None,
            });
            expected.insert(u.clone(), summary.clone());
            check_lists(&rt, &store, &expected, Result::unwrap)?;

            for s in steps {
                // The drawn steps name a run that does not exist and any
                // stage, so each gets the id and the stage of the unit's run.
                let s = StepInvoked { run: id, stage: "plan".to_owned(), ..s };
                summary = summary_after_step(&summary, &s);
                rt.block_on(append_event(&store, &u, s.into()));
                expected.insert(u.clone(), summary.clone());
                check_lists(&rt, &store, &expected, Result::unwrap)?;
            }

            // A session then takes the unit, a lifecycle event follows, and
            // some sessions let go again. So the lists also show a unit that
            // has a holder and is not in flight.
            let (agent, lifecycle_event, releases) = changes;
            let holder = agent.key();
            let held = WorkUnitSummary { holder: Some(holder.clone()), ..summary };
            let moved = WorkUnitSummary {
                lifecycle_state: lifecycle_state_of(&lifecycle_event).unwrap(),
                ..held.clone()
            };
            let let_go = WorkUnitSummary { holder: None, ..moved.clone() };
            // Each event comes with the summary that the lists show after it.
            let mut changes = vec![
                (WorkUnitAcquired { holder: holder.clone() }.into(), held),
                (lifecycle_event, moved),
            ];
            if releases {
                changes.push((WorkUnitReleased { holder }.into(), let_go));
            }
            for (e, summary) in changes {
                rt.block_on(append_event(&store, &u, e));
                expected.insert(u.clone(), summary);
                check_lists(&rt, &store, &expected, Result::unwrap)?;
            }
        }

        // After a stop and a start on the same files, the lists are the same.
        rt.block_on(join_all_tasks(store.close()));
        let (store, _panic_notices) = started(&rt, data);
        check_lists(&rt, &store, &expected, Result::unwrap)?;

        // Each unit, which the start loaded, gets one more step, and the
        // lists show it.
        for ((u, id), s) in run_ids.into_iter().zip(later_steps) {
            let s = StepInvoked { run: id, stage: "plan".to_owned(), ..s };
            let summary = summary_after_step(&expected[&u], &s);
            rt.block_on(append_event(&store, &u, s.into()));
            expected.insert(u, summary);
            check_lists(&rt, &store, &expected, Result::unwrap)?;
        }
        rt.block_on(join_all_tasks(store.close()));
    }
}

/// Runs a projection on the log at `path` of the unit `u` until it read the
/// log once. Returns the calls of `on_fold`, each as whether the read model
/// held the unit and as the offset that was published at that moment, and the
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
    let (calls, calls_received) = std::sync::mpsc::channel();
    let published = projection_status_followed.clone();
    let channels = ProjectionChannels {
        synced_offset: synced_offset_followed,
        queries: queries_received,
        projection_status,
        on_fold: Box::new(move |read_model: &Option<WorkUnit>| {
            calls
                .send((read_model.is_some(), published.borrow().offset))
                .unwrap();
        }),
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
    let line = a_work_unit_started(&u, Vec::new()).to_line();
    let end = line.len() as u64;
    let unknown_kind = a_changed_line(&u, "work_unit_started", "no_such_kind");
    // Each case ends with the published offset and whether an error stands.
    let cases = [
        ("a read that succeeds", line, vec![(true, 0)], (end, false)),
        // The read model stays as it was, so there is no call.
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
/// dot, one has the name of a lock file and locks nothing, one has a dot only
/// in its folder's name, and one lies in a folder with the name of a folder of
/// katai.
const ARTIFACT_PATHS: [(&str, &str); 6] = [
    (".hidden/deep/.notes", ""),
    ("Cargo.lock", ".lock"),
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
    /// unit whose folder is `folder`, and deletes the others. It also writes lock
    /// files, which are no artifacts: one for an answer of a check, and one beside the
    /// brief where the step has a brief.
    fn write(&self, folder: &Path) {
        let write_or_remove = |path: &str, text: Option<&str>| {
            let path = folder.join("artifacts").join(path);
            if let Some(text) = text {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, text).unwrap();
            } else if path.exists() {
                fs::remove_file(&path).unwrap();
            }
        };
        for ((path, _), &text) in ARTIFACT_PATHS.into_iter().zip(&self.texts) {
            write_or_remove(path, text);
            // Outside `checks/` a lock file counts as one only beside the file
            // that it locks.
            if path == "brief.md" {
                write_or_remove("brief.md.lock", text.map(|_| ""));
            }
        }
        // The lock of an answer is there before the answer, so it may lie alone.
        write_or_remove("checks/a-read.md.lock", Some(""));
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
    store: &EventStore,
    u: &WorkUnitKey,
    folder: &Path,
    run: RunId,
    at: Timestamp,
) -> Vec<FileRef> {
    let unit = query(&work_unit_queries(store, u), WorkUnitQuery::WholeWorkUnit)
        .await
        .unwrap()
        .expect("the test started the unit");
    let files = collect_artifact_versions(folder, &unit.artifact_manifest, at).unwrap();
    let step = StepInvoked {
        run,
        // The read model finds the run by its id and takes the stage from the
        // run's start, so one stage serves the steps of both runs.
        stage: "build".to_owned(),
        step: "show".to_owned(),
        call: RecordedCall {
            target: "show".to_owned(),
            options: BTreeMap::new(),
        },
        commands_to_itself: Vec::new(),
        run_values: BTreeMap::new(),
        step_values: BTreeMap::new(),
        repo_state: None,
        with_frame: false,
        work_items: None,
        brief_status: None,
        lessons_status: None,
        review_change: None,
    };
    let origin = EventOrigin {
        at,
        ..origin_at_a_fixed_time()
    };
    let recorded = store
        .append_to_work_unit_log(u, step, origin, files)
        .await
        .unwrap();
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
        earlier_runs in drawn_runs(),
        steps in prop::collection::vec(drawn_artifact_step(), 1..=MAX_ARTIFACT_STEPS),
    ) {
        // The test changes the artifacts of one unit before each step, and
        // compares what the step's event names with the artifacts that it
        // wrote and with the copies that the earlier events named.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (mut store, mut _panic_notices) = started(&rt, data);

        // A new unit gets the drawn runs, of which some end, and holds them.
        let (u, first) = rt
            .block_on(store.start_work_unit("feed-518cce", origin_at_a_fixed_time()))
            .unwrap();
        let folder = work_unit_folder(data, &u);
        let unit = |store: &EventStore| {
            rt.block_on(query(&work_unit_queries(store, &u), WorkUnitQuery::WholeWorkUnit))
                .unwrap()
                .expect("the test started the unit")
        };
        let mut expected = Vec::new();
        for r in &earlier_runs {
            let started = rt.block_on(append_event(&store, &u, r.started.clone().into()));
            let id = RunId::started_by(&started).expect("the event starts a run");
            for e in r.events_after_start(id) {
                rt.block_on(append_event(&store, &u, e));
            }
            expected.push(r.run(id));
        }
        let held = unit(&store);
        prop_assert_eq!(held.start_event_id, first.id);
        prop_assert_eq!(&held.runs, &expected);
        // A restart leaves the unit as it was, also where its last run
        // ended, or all of them, as between two stages.
        rt.block_on(join_all_tasks(store.close()));
        (store, _panic_notices) = started(&rt, data);
        prop_assert_eq!(unit(&store), held);
        let runs = ["plan", "build"].map(|stage| {
            let start = RunStarted {
                stage: stage.to_owned(),
                worktree: resolved_path_of("/src/a"),
                deferred_start: None,
            };
            let started = rt.block_on(append_event(&store, &u, start.into()));
            RunId::started_by(&started).expect("the event starts a run")
        });
        // The unit's folder also gets a message and a draft, which are no
        // artifacts.
        for path in ["messages/m.md", "drafts/d.md"] {
            fs::create_dir_all(folder.join(path).parent().unwrap()).unwrap();
            fs::write(folder.join(path), "one").unwrap();
        }

        // Before each step, the test writes the artifacts and the leftover
        // of a crash, and it appends the step with the versions of its
        // artifacts.
        let mut copies = NamedCopies::default();
        let mut leftovers = BTreeSet::new();
        let mut at = origin_at_a_fixed_time().at;
        for s in &steps {
            // Where the step says so, the server restarts first, which
            // leaves the unit as it was.
            if s.restarts {
                let before = unit(&store);
                rt.block_on(join_all_tasks(store.close()));
                (store, _panic_notices) = started(&rt, data);
                prop_assert_eq!(unit(&store), before);
            }
            s.write(&folder);
            leftovers.extend(s.write_leftover(&folder));
            // The ids of two copies sort by time only where their events lie
            // in different milliseconds, and the check after the last step
            // compares that order.
            at += SignedDuration::from_secs(1);
            let run = *s.run.get(&runs);
            let named = rt.block_on(append_step_with_artifacts(&store, &u, &folder, run, at));
            copies.check_and_add(s, &named, &leftovers)?;
        }

        // The names of each artifact's copies sort in the order of the steps
        // that made them, and every copy still has its text.
        for of_artifact in copies.of_artifact.values() {
            prop_assert!(of_artifact.is_sorted(), "{:?}", of_artifact);
        }
        for (copy, text) in &copies.texts {
            prop_assert_eq!(&fs::read_to_string(folder.join(copy)).unwrap(), text);
        }
        rt.block_on(join_all_tasks(store.close()));
    }
}

#[test]
fn a_close_in_the_middle_of_a_start_stops_it_and_leaves_its_folder_on_disk() {
    // This test is an example, because the case is one fixed order of steps.
    // The test calls `serve_work_unit_start` itself and not through the unit
    // starter, because it could not know whether the unit starter has taken
    // the message when it closes.

    // A call that waits on a channel of the test holds the runtime's one
    // blocking thread.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    let (store, _panic_notices) = started(&rt, data);
    let (release, held) = std::sync::mpsc::channel::<()>();
    rt.spawn_blocking(move || held.recv().ok());

    let (failed, tasks) = rt.block_on(async {
        // The start is polled once. It copies the keys of the units that the
        // server knows, and its blocking call waits behind the held thread.
        let mut start = std::pin::pin!(
            store.serve_work_unit_start("feed-518cce".to_owned(), origin_at_a_fixed_time())
        );
        tokio::select! {
            biased;
            r = &mut start => unreachable!("the start ended behind the held thread: {r:?}"),
            () = std::future::ready(()) => {}
        }

        // The event store is closed, and only then the held thread is let
        // go.
        let tasks = store.close();
        release.send(()).unwrap();

        // The awaited start claims its folder and then finds the server
        // closed, so it fails with `Stopped`.
        (start.await, tasks)
    });
    assert!(matches!(failed, Err(AppendError::Stopped)), "{failed:?}");
    // The close gives the root log's two tasks, the unit starter, the index of
    // the units and the turn queue, so the start made no task.
    assert_eq!(tasks.len(), 5);
    rt.block_on(join_all_tasks(tasks));

    // One more start is served, as the unit starter does for a message that
    // waited in its mailbox at the close. It fails with `Stopped` before it
    // claims a folder, so a read of the data folder reports unit 1 alone as
    // a folder without a unit.
    let after = rt
        .block_on(store.serve_work_unit_start("feed-518cce".to_owned(), origin_at_a_fixed_time()));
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
    let (store, mut panic_notices) = started(&rt, tmp.path());
    let write: WriteFn<RootLog> = Box::new(|_| panic!("the test's write panics"));
    let failed = rt.block_on(append(store.root_log().unwrap(), write));
    // The writer's panic drops the message with its reply.
    assert!(matches!(failed, Err(AppendError::Stopped)), "{failed:?}");
    assert_eq!(rt.block_on(panic_notices.recv()), Some(()));
    let (_, panics) = rt.block_on(join_all_tasks(store.close()));
    let texts: Vec<_> = panics.into_iter().map(|TaskPanic(p)| p).collect();
    assert_eq!(texts, vec!["the test's write panics".to_owned()]);
}
