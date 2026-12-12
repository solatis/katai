//! The tests of the state.

use super::*;
use crate::event::tests::{a_recorded, a_thread_key, drawn_root_event, drawn_thread_event};
use crate::event::{RootLog, ThreadLog};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::VecDeque;

/// How many repositories a drawn state has at most.
const MAX_REPOSITORIES: usize = 4;
/// How many events of a repository seen a drawn repository has at most, of
/// which the last one counts.
const MAX_SEEN: usize = 3;
/// How many threads a drawn state has at most.
const MAX_THREADS: usize = 6;
/// How many places the drawn order of the events has at most. An order
/// with fewer places than events is used again from its start.
const MAX_PICKS: usize = 32;

/// Draws a repository seen of the repository `name`, as a recorded event of
/// the log without a thread.
fn a_repository_seen_of(name: String) -> impl Strategy<Value = Recorded> {
    a_recorded(&RootLog, drawn_root_event()).prop_map(move |mut r| {
        // `drawn_root_event` draws the repository's name too, and the
        // events of one stream have to name one repository.
        match &mut r.event {
            Event::RepositorySeen(seen) => seen.repository.clone_from(&name),
            Event::ThreadStarted(_) => unreachable!("a root event is no thread started"),
        }
        r
    })
}

/// Draws the events of a few repositories, one stream per repository in
/// the order of its events.
fn drawn_repository_streams() -> impl Strategy<Value = Vec<Vec<Recorded>>> {
    prop::collection::btree_set("[a-z]{1,6}-[0-9a-f]{6}", 0..=MAX_REPOSITORIES).prop_flat_map(
        |names| {
            names
                .into_iter()
                .map(|n| prop::collection::vec(a_repository_seen_of(n), 1..=MAX_SEEN))
                .collect::<Vec<_>>()
        },
    )
}

/// Draws the events of a few threads, one stream per thread: a thread
/// started, and for some threads a second one after it.
fn drawn_thread_streams() -> impl Strategy<Value = Vec<Vec<Recorded>>> {
    prop::collection::btree_set(a_thread_key(), 0..=MAX_THREADS).prop_flat_map(|keys| {
        keys.into_iter()
            .map(|k| prop::collection::vec(a_recorded(&ThreadLog(k), drawn_thread_event()), 1..=2))
            .collect::<Vec<_>>()
    })
}

/// Merges the streams into one list. The picks say which stream gives the
/// next event, so the order of the events inside each stream stays.
fn interleaved(streams: Vec<Vec<Recorded>>, picks: &[Index]) -> Vec<Recorded> {
    let mut streams: Vec<VecDeque<Recorded>> = streams.into_iter().map(VecDeque::from).collect();
    let mut picks = picks.iter().cycle();
    let mut merged = Vec::new();
    while !streams.is_empty() {
        let i = picks.next().map_or(0, |p| p.index(streams.len()));
        merged.extend(streams[i].pop_front());
        if streams[i].is_empty() {
            streams.swap_remove(i);
        }
    }
    merged
}

/// Returns of each thread of the state the id of the event that started
/// it, or `None` for a damaged thread, whose error has no equality.
fn started_ids(s: &State) -> BTreeMap<ThreadKey, Option<EventId>> {
    s.threads
        .iter()
        .map(|(key, t)| match t {
            ThreadState::Standing(t) => (key.clone(), Some(t.started)),
            ThreadState::Damaged(_) => (key.clone(), None),
        })
        .collect()
}

proptest! {
    #[test]
    fn apply_holds_what_the_events_say(
        repositories in drawn_repository_streams(),
        threads in drawn_thread_streams(),
        picks in prop::collection::vec(any::<Index>(), 1..=MAX_PICKS),
    ) {
        // The test knows the state from the streams that it drew: the last
        // event of a repository's stream counts, and the first event of a
        // thread's stream.
        let expected_repositories: BTreeMap<String, Repository> = repositories
            .iter()
            .filter_map(|stream| match &stream.last()?.event {
                Event::RepositorySeen(r) => Some((
                    r.repository.clone(),
                    Repository { checkout: r.checkout.clone(), remote: r.remote.clone() },
                )),
                Event::ThreadStarted(_) => None,
            })
            .collect();
        let expected_threads: BTreeMap<ThreadKey, Option<EventId>> = threads
            .iter()
            .filter_map(|stream| {
                let first = stream.first()?;
                Some((first.meta.thread.clone()?, Some(first.id)))
            })
            .collect();

        let streams = repositories.into_iter().chain(threads).collect();
        let s = interleaved(streams, &picks).iter().fold(State::default(), apply);

        prop_assert_eq!(&s.repositories, &expected_repositories);
        prop_assert_eq!(started_ids(&s), expected_threads);
    }
}
