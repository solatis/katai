//! The tests of the running logs. Each runs on real files in a temporary
//! data folder, with a runtime of its own, whose context the test enters
//! before it starts the running logs.

use super::*;
// The tests that take the rights of a file or a folder run on Unix alone,
// and so do the helpers and names that only they use.
#[cfg(unix)]
use crate::event::tests::{copy_fixture, work_unit_of_feed};
use crate::event::{Event, FilePath, FileRef, RepositorySeen, Sha256Hex, WorkUnitStarted};
use crate::folders::root_log_path;
#[cfg(unix)]
use crate::folders::work_units_folder;
#[cfg(unix)]
use crate::log::LogError;
#[cfg(unix)]
use crate::state::tests::a_changed_line;
use crate::state::tests::{
    CASES_ON_DISK, HALF_A_LINE, MAX_PICKS, MAX_WORK_UNITS, a_work_unit_started,
    drawn_repository_streams, drawn_work_unit_streams, interleaved, origin_of, repositories_of,
    started_ids, work_units_of, write_log,
};
use crate::state::{Repository, RootQuery, WorkUnitQuery, claim_work_unit, load_logs};
use messages::{LogWarning, Panicked, join_all_tasks, query};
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

/// Returns a repository seen of the repository `name`.
fn seen(name: &str) -> RepositorySeen {
    serde_json::from_value(serde_json::json!({ "repository": name, "checkout": "/src/a" })).unwrap()
}

/// Returns the mailbox of the projection of the running unit `u`.
fn work_unit_queries(
    logs: &RunningLogs,
    u: &WorkUnitKey,
) -> mpsc::UnboundedSender<QueryMessage<WorkUnitLog>> {
    match logs.lookup(u) {
        Ok(Some(r)) => r.queries,
        _ => panic!("unit {u:?} runs no tasks"),
    }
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

/// Returns the repository `name` as the latest of `events` names it.
fn latest_seen(events: &[RecordedEvent], name: &str) -> Option<Repository> {
    events.iter().rev().find_map(|r| match &r.event {
        Event::RepositorySeen(s) if s.repository == name => Some(Repository {
            checkout: s.checkout.clone(),
            remote: s.remote.clone(),
        }),
        _ => None,
    })
}

/// Checks that the projection of the root log, whose mailbox is `queries`,
/// answers each repository of `names` as the latest of `events` names it.
fn check_root(
    rt: &Runtime,
    queries: &mpsc::UnboundedSender<QueryMessage<RootLog>>,
    names: &[String],
    events: &[RecordedEvent],
) -> Result<(), TestCaseError> {
    for n in names {
        let answer = rt
            .block_on(query(queries, RootQuery::Repository(n.clone())))
            .unwrap();
        prop_assert_eq!(answer, latest_seen(events, n));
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
            prop_assert_eq!(answer.map(|s| s.started), Some(first.id));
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
        //    on them, and queries every projection of a log on the disk.
        // 2. It appends and awaits every event of the appended part but the
        //    last of each log, and also the first one of each unit whose
        //    log holds none yet, so that every unit's tasks run.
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
        // The list of indexes holds one at least, so it always gives a
        // next one. Each index is any from 0 to the count of the events,
        // both included, so a log with no event on the disk and a log
        // with no event to append are drawn too.
        let mut splits = splits.iter().cycle();
        let mut split = |mut stream: Vec<RecordedEvent>| {
            let at = splits.next().unwrap().index(stream.len() + 1);
            let second = stream.split_off(at);
            (stream, second)
        };
        let (on_disk, to_append) = split(interleaved(repositories.clone(), &picks));
        write_log(&root_log_path(&data), &on_disk, b"");
        let work_unit_parts: Vec<_> = work_units
            .into_iter()
            .map(|stream| {
                // A drawn unit stream holds one event at least.
                let u = stream[0].meta.work_unit.clone().unwrap();
                let (first, second) = split(stream);
                write_log(&work_unit_log_path(&data, &u), &first, b"");
                (u, first, second)
            })
            .collect();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, &data);
        let names: Vec<String> = repositories_of(&repositories).into_keys().collect();
        let root_queries = logs.root().unwrap().queries;
        check_root(&rt, &root_queries, &names, &on_disk)?;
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
            // The first event of a unit whose log holds none starts its
            // tasks, so it is awaited also where it is the last.
            let awaited = if stream.is_empty() && second.len() == 1 {
                1
            } else {
                second.len().saturating_sub(1)
            };
            for r in &second[..awaited] {
                let Event::WorkUnitStarted(k) = r.event.clone() else {
                    unreachable!("a unit's log holds only `WorkUnitStarted` events")
                };
                let recorded = rt
                    .block_on(logs.append_work_unit(&u, k, origin_of(r), Vec::new()))
                    .unwrap();
                stream.push(recorded);
            }
            last_of_work_units.extend(second.get(awaited).map(|r| (u.clone(), r.clone())));
            streams.push((u, stream));
        }

        // 3. query every projection again
        check_root(&rt, &root_queries, &names, &root_events)?;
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
        // No load truncated or damaged anything, and no truncation is
        // pending, so no task leaves a warning.
        prop_assert!(warnings.iter().all(|e| e.0.is_empty()), "{warnings:?}");
        let after = rt.block_on(logs.append_root(seen("after"), an_origin()));
        prop_assert!(matches!(after, Err(AppendError::Stopped)), "{after:?}");

        // 6. read again and compare
        // A unit holds the id of its first event. Each unit's first
        // event lies on the disk or was awaited in step 2, so `streams`
        // holds its id, and the dropped appends, whose ids the test never
        // learns, are none of the first events.
        let (again, _) = load_logs(&data).unwrap();
        prop_assert_eq!(&again.root.state, &repositories_of(&repositories));
        let known: Vec<Vec<RecordedEvent>> = streams.into_iter().map(|(_, s)| s).collect();
        prop_assert_eq!(started_ids(&again), work_units_of(&known));
    }
}

#[test]
fn a_check_reaches_the_write_with_the_state_before_it_on_disk() {
    // The test appends a repository seen of `a` and awaits it, then sends a
    // checked write that asks for `a`, and checks that its write got that
    // repository and that its event landed.
    let tmp = TempDir::new().unwrap();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, tmp.path());
    rt.block_on(logs.append_root(seen("a"), an_origin()))
        .unwrap();
    let answered = Arc::new(Mutex::new(None));
    let recorder = Arc::clone(&answered);
    let write = Write::Checked {
        query: RootQuery::Repository("a".to_owned()),
        write: Box::new(move |answer, open: OpenLog<RootLog>| {
            *recorder.lock().unwrap() = Some(answer);
            open.append(seen("a"), an_origin())
        }),
    };
    rt.block_on(append(logs.root().unwrap(), write)).unwrap();
    let a = seen("a");
    let expected = Repository {
        checkout: a.checkout,
        remote: a.remote,
    };
    assert_eq!(*answered.lock().unwrap(), Some(Some(expected)));
    rt.block_on(join_all_tasks(logs.close()));
    assert_eq!(line_count(&root_log_path(tmp.path())), 2);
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

/// Claims the first unit of the repository `feed-518cce` in `data`,
/// where no unit is known yet.
fn claim_first(data: &Path) -> WorkUnitKey {
    claim_work_unit(data, &Vec::new(), "feed-518cce").unwrap()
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
    EventFile {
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
    // 1. It claims a unit and appends a `WorkUnitStarted` event, which makes the
    //    unit's log and loads it.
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

    // 1. append and load the log
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);
    let u = claim_first(data);
    let path = work_unit_log_path(data, &u);
    let first = rt
        .block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()))
        .unwrap();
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
    assert_eq!(answer.map(|s| s.started), Some(first.id));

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
        .flat_map(|e| &e.0)
        .filter_map(|w| match w {
            LogWarning::TruncateFailed { path, synced, .. } => Some((path.clone(), *synced)),
            _ => None,
        })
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
    // The stop of the server names the offset that each load reached, which
    // no write of the server moved, once a truncation of each log fails.
    //
    // 1. It writes the log of unit 1 before the start, so the start loads
    //    it, and starts the running logs.
    // 2. It writes the log of unit 2 into its folder after the start, as
    //    a claim followed by a crash leaves it. The first event of unit 2
    //    loads that log and fails before its line, so the truncation after
    //    it finds nothing to truncate.
    // 3. For each log, it leaves half a line, lets the log only be read,
    //    and makes an append fail, so the truncation fails and stays
    //    pending.
    // 4. It closes, and checks that the stop names each log at the offset
    //    that its load reached.

    // 1. load unit 1 at the start
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let (at_start, at_event) = (work_unit_of_feed(1), work_unit_of_feed(2));
    let line_of = |u: &WorkUnitKey| a_work_unit_started(u, Vec::new());
    write_log(
        &work_unit_log_path(data, &at_start),
        &[line_of(&at_start)],
        b"",
    );
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);

    // 2. load unit 2 at its first event
    write_log(
        &work_unit_log_path(data, &at_event),
        &[line_of(&at_event)],
        b"",
    );
    let failed = rt.block_on(logs.append_work_unit(
        &at_event,
        WorkUnitStarted {},
        an_origin(),
        vec![event_file_at_existing_path(data, &at_event, 1)],
    ));
    // Only the failure matters here: it ends the first event before its
    // line, and the test of `fail_on_an_existing_path` pins its kind.
    assert!(failed.is_err(), "{failed:?}");

    // 3. make the truncation of each log fail
    let mut expected = Vec::new();
    for u in [&at_start, &at_event] {
        let path = work_unit_log_path(data, u);
        expected.push((path.clone(), fs::metadata(&path).unwrap().len()));
        append_bytes(&path, HALF_A_LINE);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        // A user whom the rights do not stop, as root in a container, can
        // truncate the log, and the test has nothing to show.
        if fs::OpenOptions::new().write(true).open(&path).is_ok() {
            return;
        }
        let failed = rt.block_on(logs.append_work_unit(
            u,
            WorkUnitStarted {},
            an_origin(),
            vec![event_file_at_existing_path(data, u, 2)],
        ));
        assert!(failed.is_err(), "{failed:?}");
    }

    // 4. close and read the offsets
    let (warnings, panics) = rt.block_on(join_all_tasks(logs.close()));
    assert!(panics.is_empty(), "{panics:?}");
    let mut truncations_failed: Vec<_> = warnings
        .iter()
        .flat_map(|e| &e.0)
        .filter_map(|w| match w {
            LogWarning::TruncateFailed { path, synced, .. } => Some((path.clone(), *synced)),
            _ => None,
        })
        .collect();
    truncations_failed.sort();
    assert_eq!(truncations_failed, expected);
}

#[cfg(unix)]
#[test]
fn an_append_whose_read_fails_returns_and_the_next_one_reads_again_on_disk() {
    // The test takes the rights of the data folder, which holds the root
    // log, so that each new read of the projection fails. Only the rights
    // make a read fail on demand. The writer keeps its file open, so its
    // writes still go through.
    use crate::state::tests::without_permissions;
    let tmp = TempDir::new().unwrap();
    let data = tmp.path().join("data");
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, &data);
    rt.block_on(logs.append_root(seen("a"), an_origin()))
        .unwrap();
    let root_queries = logs.root().unwrap().queries;
    let answer = |name: &str| {
        rt.block_on(query(&root_queries, RootQuery::Repository(name.to_owned())))
            .unwrap()
    };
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
    rt.block_on(logs.append_root(seen("d"), an_origin()))
        .unwrap();
    assert!(answer("a").is_some() && answer("b").is_some() && answer("d").is_some());
    assert!(answer("c").is_none());
    // The append of `b` failed with `Read`, and its line is on the disk
    // all the same: only its fold failed.
    assert_eq!(line_count(&root_log_path(&data)), 3);
}

/// What a refused append fails with, without what it carries.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq)]
enum AppendErrorKind {
    WorkUnitDamaged,
    Unclaimed,
    WorkUnitFolder,
}

/// Classifies the error that the refused append `r` failed with.
#[cfg(unix)]
fn classify_append_error(r: &Result<RecordedEvent, AppendError>) -> Option<AppendErrorKind> {
    match r {
        Err(AppendError::WorkUnitDamaged { .. }) => Some(AppendErrorKind::WorkUnitDamaged),
        Err(AppendError::Unclaimed { .. }) => Some(AppendErrorKind::Unclaimed),
        Err(AppendError::WorkUnitFolder { .. }) => Some(AppendErrorKind::WorkUnitFolder),
        _ => None,
    }
}

/// A warning that the tasks of the logs leave, without what it carries.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum LogWarningKind {
    TruncatedAtLoad,
    MissingAtLoad,
    DamagedAtLoad,
    TruncateFailed,
}

/// Returns the kind of each warning of `warnings`, sorted, because the tasks
/// end in an order that the scheduler decides.
fn classify_warnings(warnings: &[TaskWarnings]) -> Vec<LogWarningKind> {
    let mut kinds: Vec<_> = warnings
        .iter()
        .flat_map(|e| &e.0)
        .map(|w| match w {
            LogWarning::TruncatedAtLoad(_) => LogWarningKind::TruncatedAtLoad,
            LogWarning::MissingAtLoad(_) => LogWarningKind::MissingAtLoad,
            LogWarning::DamagedAtLoad { .. } => LogWarningKind::DamagedAtLoad,
            LogWarning::TruncateFailed { .. } => LogWarningKind::TruncateFailed,
        })
        .collect();
    kinds.sort();
    kinds
}

/// A file that an event names and that is not there.
fn a_gone_file() -> FileRef {
    FileRef {
        path: FilePath::try_from("messages/gone.md".to_owned()).unwrap(),
        size: 3,
        sha256: Sha256Hex::of(b"abc"),
    }
}

/// Puts into a data folder what a row of the table of refused appends
/// says lies there for the unit it names.
#[cfg(unix)]
type Prepare = fn(&Path, &WorkUnitKey);

/// Claims the folder of the unit `u` in `data` and writes `bytes` as its
/// log.
#[cfg(unix)]
fn claimed_with_log(data: &Path, u: &WorkUnitKey, bytes: &[u8]) {
    fs::create_dir_all(work_unit_folder(data, u)).unwrap();
    fs::write(work_unit_log_path(data, u), bytes).unwrap();
}

/// One row of the table of refused appends.
#[cfg(unix)]
struct AppendErrorRow {
    name: &'static str,
    /// What lies in the data folder before the start.
    before: Prepare,
    /// What the row writes into the data folder after the start.
    after: Prepare,
    /// The folder whose rights the appends run without, where one is
    /// named.
    without_permissions_of: Option<fn(&Path, &WorkUnitKey) -> PathBuf>,
    /// Whether the row makes the log read-only. A user whom the rights do
    /// not stop can still write it, and the row is then skipped.
    read_only: bool,
    expected: AppendErrorKind,
    /// How many tasks the close joins: the root log's two, and two more
    /// where the row's first event started the unit's tasks.
    tasks: usize,
    warnings: Vec<LogWarningKind>,
}

/// Returns the rows of the table of refused appends.
#[cfg(unix)]
fn append_error_rows() -> Vec<AppendErrorRow> {
    let nothing: Prepare = |_, _| {};
    vec![
        // The start found the unit damaged, so no tasks start for it, and
        // the start's own warning named it.
        AppendErrorRow {
            name: "a unit that the start found damaged",
            before: |data, u| {
                fs::create_dir_all(work_unit_folder(data, u)).unwrap();
                copy_fixture("unknown-kind.jsonl", &work_unit_log_path(data, u));
            },
            after: nothing,
            without_permissions_of: None,
            read_only: false,
            expected: AppendErrorKind::WorkUnitDamaged,
            tasks: 2,
            warnings: Vec::new(),
        },
        AppendErrorRow {
            name: "a key that no claim made",
            before: nothing,
            after: nothing,
            without_permissions_of: None,
            read_only: false,
            expected: AppendErrorKind::Unclaimed,
            tasks: 2,
            warnings: Vec::new(),
        },
        AppendErrorRow {
            name: "a unit in a repository folder without rights",
            before: |data, u| fs::create_dir_all(work_unit_folder(data, u)).unwrap(),
            after: nothing,
            without_permissions_of: Some(|data, u| work_units_folder(data, &u.repository)),
            read_only: false,
            expected: AppendErrorKind::WorkUnitFolder,
            tasks: 2,
            warnings: Vec::new(),
        },
        AppendErrorRow {
            name: "a first event whose log holds a line of an unknown kind",
            before: nothing,
            after: |data, u| {
                let line = a_changed_line(u, "work_unit_started", "no_such_kind");
                claimed_with_log(data, u, &line);
            },
            without_permissions_of: None,
            read_only: false,
            expected: AppendErrorKind::WorkUnitDamaged,
            tasks: 4,
            warnings: vec![LogWarningKind::DamagedAtLoad],
        },
        AppendErrorRow {
            name: "a first event whose log holds a line of a newer version",
            before: nothing,
            after: |data, u| {
                let line = a_changed_line(u, r#""v":1"#, r#""v":2"#);
                claimed_with_log(data, u, &line);
            },
            without_permissions_of: None,
            read_only: false,
            expected: AppendErrorKind::WorkUnitDamaged,
            tasks: 4,
            warnings: vec![LogWarningKind::DamagedAtLoad],
        },
        // The read finds the gone file, and the truncation of the half line
        // fails after it. A truncation that fails at a load damages the
        // unit, and `TruncateFailed` names only a truncation that a writer
        // still has pending at the stop.
        AppendErrorRow {
            name: "a first event whose log cannot be truncated",
            before: nothing,
            after: |data, u| {
                use std::os::unix::fs::PermissionsExt;
                fs::create_dir_all(work_unit_folder(data, u)).unwrap();
                let path = work_unit_log_path(data, u);
                write_log(
                    &path,
                    &[a_work_unit_started(u, vec![a_gone_file()])],
                    HALF_A_LINE,
                );
                fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
            },
            without_permissions_of: None,
            read_only: true,
            expected: AppendErrorKind::WorkUnitDamaged,
            tasks: 4,
            warnings: vec![LogWarningKind::MissingAtLoad, LogWarningKind::DamagedAtLoad],
        },
    ]
}

#[cfg(unix)]
#[test]
fn each_refused_append_fails_with_its_case_on_disk() {
    use crate::state::tests::without_permissions;
    for row in append_error_rows() {
        let name = row.name;
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let u = work_unit_of_feed(1);
        let path = work_unit_log_path(data, &u);
        (row.before)(data, &u);
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);
        (row.after)(data, &u);
        // A user whom the rights do not stop, as root in a container, can
        // truncate the log, and the row has nothing to show.
        if row.read_only && fs::OpenOptions::new().write(true).open(&path).is_ok() {
            continue;
        }
        let bytes = fs::read(&path).ok();
        // The second append shows that the refusal stays. The warnings
        // below hold one `DamagedAtLoad` at most, which shows that it
        // starts no second load.
        let refuse =
            || rt.block_on(logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()));
        let both = match row.without_permissions_of {
            None => Some((refuse(), refuse())),
            Some(folder) => {
                let mut both = None;
                without_permissions(&folder(data, &u), || both = Some((refuse(), refuse())));
                both
            }
        };
        // A user whom the rights do not stop has nothing to show either.
        let Some((first, second)) = both else {
            continue;
        };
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
        let tasks = logs.close();
        assert_eq!(tasks.len(), row.tasks, "{name}");
        let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
        assert!(panics.is_empty(), "{name}: {panics:?}");
        assert_eq!(classify_warnings(&warnings), row.warnings, "{name}");
    }
}

#[test]
fn two_first_events_load_a_log_that_is_already_there_once_on_disk() {
    // A claimed folder holds a log that the test writes after the start,
    // so the start did not load it: a line that names a gone file, and half
    // a line. Which of the two appends sends
    // first depends on the scheduler, so the test checks the set of the two
    // ids.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);
    let u = claim_first(data);
    let path = work_unit_log_path(data, &u);
    let there = a_work_unit_started(&u, vec![a_gone_file()]);
    write_log(&path, std::slice::from_ref(&there), HALF_A_LINE);
    let (one, two) = rt.block_on(async {
        tokio::join!(
            logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new()),
            logs.append_work_unit(&u, WorkUnitStarted {}, an_origin(), Vec::new())
        )
    });
    let appended: BTreeSet<_> = [one.unwrap().id, two.unwrap().id].into();
    let bytes = fs::read(&path).unwrap();
    let lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], there.to_line().unwrap().as_slice());
    let written: BTreeSet<_> = lines[1..]
        .iter()
        .map(|l| {
            RecordedEvent::from_line(l, &WorkUnitLog(u.clone()))
                .unwrap()
                .id
        })
        .collect();
    assert_eq!(written, appended);
    let answer = rt
        .block_on(query(&work_unit_queries(&logs, &u), WorkUnitQuery::Started))
        .unwrap();
    assert_eq!(answer.map(|s| s.started), Some(there.id));
    let tasks = logs.close();
    // The root log's two tasks and the unit's two.
    assert_eq!(tasks.len(), 4);
    let (warnings, panics) = rt.block_on(join_all_tasks(tasks));
    assert!(panics.is_empty(), "{panics:?}");
    assert_eq!(
        classify_warnings(&warnings),
        vec![
            LogWarningKind::TruncatedAtLoad,
            LogWarningKind::MissingAtLoad
        ]
    );
}

#[test]
fn a_task_that_panics_sends_its_notice_and_its_text_on_disk() {
    // No write of the program panics without a defect, so the test's write
    // panics in place of the log's append.
    let tmp = TempDir::new().unwrap();
    let rt = Runtime::new().unwrap();
    let (logs, mut panicked) = started(&rt, tmp.path());
    let write: Write<RootLog> = Write::Unchecked(Box::new(|_| panic!("the test's write panics")));
    let failed = rt.block_on(append(logs.root().unwrap(), write));
    // The writer's panic drops the message with its reply.
    assert!(matches!(failed, Err(AppendError::Stopped)), "{failed:?}");
    assert_eq!(rt.block_on(panicked.recv()), Some(()));
    let (_, panics) = rt.block_on(join_all_tasks(logs.close()));
    let texts: Vec<_> = panics.into_iter().map(|Panicked(p)| p).collect();
    assert_eq!(texts, vec!["the test's write panics".to_owned()]);
}
