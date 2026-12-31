use super::*;
use proptest::prelude::*;
use proptest::sample::select;

/// The agent that the property installs, and its counterpart, which may read the
/// same files.
const AGENT: CodingAgent = CodingAgent::ClaudeCode;
const OTHER_AGENT: CodingAgent = CodingAgent::Codex;

/// The bytes that the binary holds for a path.
const WANTED: &[u8] = b"wanted";
/// The bytes that an earlier install wrote.
const OLD: &[u8] = b"old";
/// Bytes that only the owner can have written.
const EDITED: &[u8] = b"edited";

/// What an install has to do at a path.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    NoChange,
    Write,
    Release,
    Conflict,
}

/// What an install finds for one path.
#[derive(Clone, Debug)]
struct PathState {
    is_wanted: bool,
    /// The bytes whose hash the manifest has, and the agents that it names.
    recorded: Option<(&'static [u8], Vec<CodingAgent>)>,
    on_disk: DiskEntry,
}

/// Returns every state of a path that leads to `outcome` with or without
/// `force`.
fn states_with_outcome(outcome: Outcome, force: bool) -> Vec<PathState> {
    let file = |bytes: &[u8]| DiskEntry::File(bytes.to_vec());
    let state = |is_wanted, recorded, on_disk| PathState {
        is_wanted,
        recorded,
        on_disk,
    };
    let any_agents = || [vec![AGENT], vec![OTHER_AGENT], vec![AGENT, OTHER_AGENT]];
    let with_agent = || [vec![AGENT], vec![AGENT, OTHER_AGENT]];

    // Two kinds of files are the owner's: one that nobody recorded, also where it
    // has the wanted bytes, and one that was edited since. The first list has the
    // paths at which the agent gets a file, and the second those of files that it
    // gets no more.
    let owners_wanted = [WANTED, EDITED]
        .into_iter()
        .map(|b| state(true, None, file(b)))
        .chain(any_agents().map(|a| state(true, Some((OLD, a)), file(EDITED))));
    let owners_unwanted = with_agent().map(|a| state(false, Some((OLD, a)), file(EDITED)));

    match outcome {
        Outcome::NoChange => any_agents()
            .into_iter()
            .flat_map(|a| {
                [WANTED, OLD].map(|hashed| state(true, Some((hashed, a.clone())), file(WANTED)))
            })
            // A file of the other agent alone is no concern of this install.
            .chain([state(false, Some((OLD, vec![OTHER_AGENT])), file(EDITED))])
            .collect(),
        Outcome::Write => any_agents()
            .into_iter()
            .flat_map(|a| {
                [DiskEntry::Missing, file(OLD)].map(|d| state(true, Some((OLD, a.clone())), d))
            })
            .chain([state(true, None, DiskEntry::Missing)])
            .chain(owners_wanted.filter(|_| force))
            .collect(),
        Outcome::Release => with_agent()
            .into_iter()
            .flat_map(|a| {
                [DiskEntry::Missing, file(OLD)].map(|d| state(false, Some((OLD, a.clone())), d))
            })
            .chain(owners_unwanted.into_iter().filter(|_| force))
            .collect(),
        Outcome::Conflict => [state(true, None, DiskEntry::Other)]
            .into_iter()
            .chain(any_agents().map(|a| state(true, Some((OLD, a)), DiskEntry::Other)))
            .chain(with_agent().map(|a| state(false, Some((OLD, a)), DiskEntry::Other)))
            .chain(owners_wanted.chain(owners_unwanted).filter(|_| !force))
            .collect(),
    }
}

/// Draws an outcome first and then a state that leads to it, so that each
/// outcome comes up as often as the others.
fn a_path(force: bool) -> impl Strategy<Value = (Outcome, PathState)> {
    select(vec![
        Outcome::NoChange,
        Outcome::Write,
        Outcome::Release,
        Outcome::Conflict,
    ])
    .prop_flat_map(move |outcome| (Just(outcome), select(states_with_outcome(outcome, force))))
}

proptest! {
    #[test]
    fn a_file_is_changed_only_where_it_is_katais_or_the_owner_forces_it(
        (force, paths) in any::<bool>()
            .prop_flat_map(|force| (Just(force), prop::collection::vec(a_path(force), 1..5))),
    ) {
        let mut wanted = BTreeMap::new();
        let mut recorded = BTreeMap::new();
        let mut on_disk = BTreeMap::new();
        let mut changes = BTreeMap::new();
        let mut conflicts = Vec::new();
        for (i, (outcome, state)) in paths.into_iter().enumerate() {
            let path = format!("/home/skills/{i}");
            if state.is_wanted {
                wanted.insert(path.clone(), WANTED.to_vec());
            }
            if let Some((bytes, agents)) = state.recorded {
                let f = InstalledFile {
                    sha256: Sha256Hex::of(bytes),
                    agents: agents.into_iter().collect(),
                };
                recorded.insert(path.clone(), f);
            }
            on_disk.insert(path.clone(), state.on_disk);
            match outcome {
                Outcome::NoChange => {}
                Outcome::Write => {
                    changes.insert(path, FileChange::Write(WANTED.to_vec()));
                }
                Outcome::Release => {
                    changes.insert(path, FileChange::Release);
                }
                Outcome::Conflict => conflicts.push(path),
            }
        }

        let decided = decide_file_changes(AGENT, wanted, &recorded, &on_disk, force);

        // One path in conflict stops the whole agent, and only such paths are
        // named.
        let expected = if conflicts.is_empty() { Ok(changes) } else { Err(conflicts) };
        prop_assert_eq!(decided, expected);
    }
}
