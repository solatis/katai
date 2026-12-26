//! The tests of the calls of a stage. Each runs `call_stage` on real logs in a
//! temporary data folder. The starts are of the test stage and of `PlainStage`,
//! and the calls of a step are of the test stage.

use super::*;
use crate::adapter::Capability;
use crate::event::tests::checkout_path_of;
use crate::event::{
    BriefStatus, LessonsStatus, Sha256Hex, WorkItem, WorkItemStatus, WorkItems, WorkUnitFinished,
};
use crate::folders::work_unit_log_path;
use crate::running::messages::join_all_tasks;
use crate::running::tests::{an_origin, started};
use crate::stage_settings::{LayeredSettings, SettingDefinition};
use crate::state::tests::CASES_ON_DISK;
use crate::steps::format::format_unreadable_run;
use crate::steps::test_stage::{NoWorkItemTemplate, RepoState, TestStage, TestStep};
use crate::steps::tests::{milestone_order_given, next_section, read_command};
use crate::steps::{
    CallNotOfferedTemplate, Parameter, RecordedValueError, StepDefinition, StepNotBuiltTemplate,
    StepTexts, format_current_stage, step_named,
};
use crate::typed_key::{TextSerializable, UntypedKey};
use crate::workflow::WorkflowStage;
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use tokio::task::JoinSet;

/// A stage with one step and no transition. The text of the step names the
/// capabilities that the stage was given. The one named `setup` makes a unit,
/// and the one named `later` makes none, as the later stages of the workflow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlainStage<const IS_SETUP: bool>;

type Setup = PlainStage<true>;
type Later = PlainStage<false>;

/// The steps of `PlainStage`. Its list of steps lacks `Unlisted`, so a start
/// at that step finds a defect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlainStep {
    Only,
    Unlisted,
}

impl<const IS_SETUP: bool> StageDefinition for PlainStage<IS_SETUP> {
    type Step = PlainStep;
    /// The step that a run starts at.
    type RepoState = PlainStep;

    const NAME: &'static str = if IS_SETUP { "setup" } else { "later" };
    const STEPS: &'static [PlainStep] = &[PlainStep::Only];
    const STARTS_WORK_UNIT: bool = IS_SETUP;
    const START_PARAMS: &'static [Parameter] = &[];
    const STATE_KEYS: &'static [&'static UntypedKey<StateScope>] = &[];
    const SETTINGS: &'static [&'static UntypedKey<SettingDefinition>] = &[];

    fn step_definition(s: PlainStep) -> StepDefinition<Self> {
        StepDefinition {
            name: match s {
                PlainStep::Only => "only",
                PlainStep::Unlisted => "unlisted",
            },
            title: "The only step",
            params: &[],
            texts: StepTexts::Built {
                own: |cx| vec![format!("The session has {:?}.", cx.capabilities)],
                shared_rules: &[],
            },
            transitions: Vec::new(),
            guard: None,
        }
    }

    fn frame() -> String {
        "The frame of the plain stage.".to_owned()
    }

    fn initial_step(cx: &Context<Self>) -> Result<PlainStep, Refusal<Self>> {
        Ok(*cx.repo)
    }

    fn derive_state(_: CallTarget<Self>, _: &PlainStep, state: RunState) -> RunState {
        state
    }
}

/// Returns what the test stage reads of a repository whose unit has the work
/// items `work_items`.
fn repo_state(work_items: &[&str]) -> RepoState {
    RepoState {
        work_items: work_items.iter().map(|i| Slug::parse(i).unwrap()).collect(),
        selection: None,
        settings: LayeredSettings::default(),
    }
}

/// Returns the resolved path `text`. It is read as JSON, because
/// `resolve_folder` needs a folder that exists.
fn resolved_path_of(text: &str) -> ResolvedPath {
    serde_json::from_value(text.into()).unwrap()
}

const CHECKOUT: &str = "/src/a-worktree";
const FOLDER: &str = "/src/a-folder";
const FULL_NAME: &str = "octocat/feed";

fn a_time() -> Timestamp {
    "2026-12-08T10:41:07Z".parse().unwrap()
}

/// Returns the session `id` of an agent.
fn session_of(id: &str) -> AgentSession {
    AgentSession::new("claude-code".to_owned(), id.to_owned())
}

/// Returns a start of `S` by the session `session`, in the unit `number` of the
/// repository whose main checkout is `/src/<repository>`.
fn a_start<S: StageDefinition>(
    repository: &str,
    session: &str,
    number: Option<u32>,
    repo: S::RepoState,
) -> StageCall<S> {
    StageCall {
        main_checkout: checkout_path_of(&format!("/src/{repository}")),
        work_unit_number: number,
        target: "start".to_owned(),
        options: Vec::new(),
        repo,
        work_items_with_passing_checks: BTreeSet::new(),
        session: session_of(session),
        capabilities: BTreeSet::new(),
        folder: resolved_path_of(FOLDER),
        checkout: resolved_path_of(CHECKOUT),
        repository_full_name: FULL_NAME.to_owned(),
        ownership: Ownership::Own,
        at: a_time(),
    }
}

/// Returns the call of `target`, a step of the test stage or `start`, by the
/// session `session` in the unit `number` of `feed`, with `options`.
fn a_step_call(
    session: &str,
    number: Option<u32>,
    target: &str,
    options: &[(&str, &str)],
) -> StageCall<TestStage> {
    StageCall {
        target: target.to_owned(),
        options: options
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect(),
        ..a_start("feed", session, number, repo_state(&["a"]))
    }
}

/// What a start sends beside its unit and its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    /// No option and no capability, for a repository that belongs to the owner.
    Least,
    /// An option where the stage takes one, and a capability, for a repository
    /// that belongs to someone else.
    More,
}

impl Sent {
    fn capabilities(self) -> BTreeSet<Capability> {
        match self {
            Self::Least => BTreeSet::new(),
            Self::More => [Capability::Handover].into_iter().collect(),
        }
    }

    fn ownership(self) -> Ownership {
        match self {
            Self::Least => Ownership::Own,
            Self::More => Ownership::Shared,
        }
    }

    /// Returns the values that a run of `s` has after the start, which are the
    /// options of the start.
    fn run_values(self, s: DrawnStage) -> BTreeMap<String, String> {
        // Only the test stage takes an option at `start`.
        let has_option = self == Self::More && s == DrawnStage::Test;
        has_option
            .then(|| ("selection".to_owned(), "a and b".to_owned()))
            .into_iter()
            .collect()
    }

    /// Returns the start `c` with the capabilities and the ownership.
    fn put_into<S: StageDefinition>(self, c: StageCall<S>) -> StageCall<S> {
        StageCall {
            capabilities: self.capabilities(),
            ownership: self.ownership(),
            ..c
        }
    }
}

/// Returns the text that a start of `S` which sends `sent` prints for its step
/// `s` in the unit `number`.
fn printed_step<S: StageDefinition>(
    s: S::Step,
    repo: &S::RepoState,
    number: u32,
    sent: Sent,
) -> String {
    // The state and the current stage are empty, because the text of a first step
    // shows neither.
    let state = RunState::default();
    let cx = Context::<S> {
        repo,
        state: &state,
        capabilities: &sent.capabilities(),
        current_stage: None,
    };
    let frame = FrameValues {
        checkout: CHECKOUT,
        repository_full_name: FULL_NAME,
        ownership: sent.ownership(),
    };
    format_step(&step_content(s, &cx), Some(number), Some(&frame))
}

/// Which stage a drawn start is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawnStage {
    Test,
    Later,
    Setup,
}

impl DrawnStage {
    fn name(self) -> &'static str {
        match self {
            Self::Test => TestStage::NAME,
            Self::Later => Later::NAME,
            Self::Setup => Setup::NAME,
        }
    }

    /// Returns the name of the step that a run of the stage starts at.
    fn first_step(self) -> &'static str {
        match self {
            Self::Test => "list",
            Self::Later | Self::Setup => "only",
        }
    }

    /// Returns the text that a start of the stage prints in the unit `number`,
    /// where the start sends `sent`.
    fn printed(self, number: u32, sent: Sent) -> String {
        let only = PlainStep::Only;
        match self {
            Self::Test => {
                let repo = repo_state(&["a"]);
                printed_step::<TestStage>(TestStep::List, &repo, number, sent)
            }
            Self::Later => printed_step::<Later>(only, &only, number, sent),
            Self::Setup => printed_step::<Setup>(only, &only, number, sent),
        }
    }

    /// Starts the stage as `a_start` describes it, with the least that a call
    /// can send.
    async fn start(
        self,
        logs: &Arc<RunningLogs>,
        repository: &str,
        session: &str,
        number: Option<u32>,
    ) -> Result<String, StageCallError> {
        self.start_sending(logs, repository, session, number, Sent::Least)
            .await
    }

    /// Starts the stage as `a_start` describes it, and sends `sent`.
    async fn start_sending(
        self,
        logs: &Arc<RunningLogs>,
        repository: &str,
        session: &str,
        number: Option<u32>,
        sent: Sent,
    ) -> Result<String, StageCallError> {
        let only = PlainStep::Only;
        match self {
            Self::Test => {
                let c = a_start::<TestStage>(repository, session, number, repo_state(&["a"]));
                let options = sent.run_values(self).into_iter().collect();
                call_stage(
                    logs,
                    StageCall {
                        options,
                        ..sent.put_into(c)
                    },
                )
                .await
            }
            Self::Later => {
                let c = a_start::<Later>(repository, session, number, only);
                call_stage(logs, sent.put_into(c)).await
            }
            Self::Setup => {
                let c = a_start::<Setup>(repository, session, number, only);
                call_stage(logs, sent.put_into(c)).await
            }
        }
    }
}

/// Returns the name of the folder of the repository at `/src/<repository>`.
fn folder_name_of(repository: &str) -> String {
    repository_folder_name(&checkout_path_of(&format!("/src/{repository}")))
}

fn key_of(repository: &str, number: u32) -> WorkUnitKey {
    WorkUnitKey {
        repository: folder_name_of(repository),
        number,
    }
}

/// Which statuses the test gives a unit after its first start.
#[derive(Clone, Copy, Debug)]
enum GivenStatuses {
    Nothing,
    /// A seeded brief.
    Brief,
    /// A reviewed work item and lessons that wait to be recorded.
    Reviewed,
    /// Every status of finished work, except that the work item is not merged.
    Unmerged,
    /// Every status of finished work, without the event that finishes the unit.
    AllDone,
}

/// Records once more the step that the last run of the unit `u` is at, as
/// `change` returns it.
async fn append_changed_step(
    logs: &RunningLogs,
    u: &WorkUnitKey,
    change: impl FnOnce(StepInvoked) -> StepInvoked,
) {
    let unit = logs.find_work_unit(u).await.unwrap();
    let step = unit.runs.last().unwrap().current_step.clone().unwrap();
    logs.append_work_unit(u, change(step), an_origin(), Vec::new())
        .await
        .unwrap();
}

/// Gives the unit `u` the statuses `g`, as a seed or a merge will. It appends the
/// event of the step that the last run is at once more, with these statuses.
async fn give_statuses(logs: &RunningLogs, u: &WorkUnitKey, g: GivenStatuses) {
    let planned = BriefStatus::Planned;
    let (work_item, brief, lessons) = match g {
        GivenStatuses::Nothing => return,
        GivenStatuses::Brief => (None, BriefStatus::Seeded, None),
        GivenStatuses::Reviewed => (
            Some(WorkItemStatus::Reviewed),
            planned,
            Some(LessonsStatus::Waiting),
        ),
        GivenStatuses::Unmerged => (
            Some(WorkItemStatus::Reviewed),
            planned,
            Some(LessonsStatus::Recorded),
        ),
        GivenStatuses::AllDone => (
            Some(WorkItemStatus::Merged),
            planned,
            Some(LessonsStatus::Recorded),
        ),
    };
    let work_items = work_item.map(|status| {
        let work_item = WorkItem {
            slug: Slug::parse("a").unwrap(),
            ticket: None,
            status: Some(status),
        };
        WorkItems::try_from(vec![work_item]).unwrap()
    });
    append_changed_step(logs, u, |s| StepInvoked {
        work_items,
        brief_status: Some(brief),
        lessons_status: lessons,
        ..s
    })
    .await;
}

/// The unit that a drawn start names.
#[derive(Clone, Copy, Debug)]
enum NamedUnit {
    None,
    /// One of the units of the repository, or none where it has none.
    Earlier(Index),
    /// A number that no unit has.
    Unknown,
}

/// A drawn start, with what the test does around it.
#[derive(Clone, Debug)]
struct DrawnStart {
    repository: &'static str,
    session: &'static str,
    stage: DrawnStage,
    named: NamedUnit,
    sent: Sent,
    /// Whether the test changes an artifact of the named unit before the start.
    edits_artifact: bool,
    /// Where it is given, the test makes a unit without a run before the start,
    /// and this session holds it. A session that posts a message without
    /// running a stage will leave such a unit.
    holder_of_posted: Option<&'static str>,
    /// What the unit gets where this start is of the test stage and makes it.
    given: GivenStatuses,
}

const SESSIONS: [&str; 3] = ["x", "y", "z"];

fn drawn_start() -> impl Strategy<Value = DrawnStart> {
    (
        prop::sample::select(vec!["feed", "site"]),
        prop::sample::select(SESSIONS.to_vec()),
        prop::sample::select(vec![DrawnStage::Test, DrawnStage::Later, DrawnStage::Setup]),
        // Most starts name a unit, so that several fall into one unit.
        prop_oneof![
            2 => Just(NamedUnit::None),
            5 => any::<Index>().prop_map(NamedUnit::Earlier),
            1 => Just(NamedUnit::Unknown),
        ],
        prop::sample::select(vec![Sent::Least, Sent::More]),
        any::<bool>(),
        prop::option::weighted(0.2, prop::sample::select(SESSIONS.to_vec())),
        // `Reviewed` is left out, because it differs from `Brief` only in the
        // stage that a refusal names, and no start here gets that refusal.
        prop::sample::select(vec![
            GivenStatuses::Nothing,
            GivenStatuses::Brief,
            GivenStatuses::Unmerged,
            GivenStatuses::AllDone,
        ]),
    )
        .prop_map(
            |(repository, session, stage, named, sent, edits_artifact, holder_of_posted, given)| {
                DrawnStart {
                    repository,
                    session,
                    stage,
                    named,
                    sent,
                    edits_artifact,
                    holder_of_posted,
                    given,
                }
            },
        )
}

/// Returns the state of every unit of `keys`.
fn states_of(
    rt: &Runtime,
    logs: &RunningLogs,
    keys: &[WorkUnitKey],
) -> BTreeMap<WorkUnitKey, WorkUnit> {
    keys.iter()
        .map(|u| (u.clone(), rt.block_on(logs.find_work_unit(u)).unwrap()))
        .collect()
}

/// Makes a unit without a run in `repository` that `session` holds.
async fn make_posted_unit(logs: &RunningLogs, repository: &str, session: &str) -> WorkUnitKey {
    let c = checkout_path_of(&format!("/src/{repository}"));
    let (u, _) = make_work_unit(logs, &c, &an_origin()).await.unwrap();
    let acquired = WorkUnitAcquired {
        holder: session_of(session).key(),
    };
    logs.append_work_unit(&u, acquired, an_origin(), Vec::new())
        .await
        .unwrap();
    u
}

/// What the drawn test did in a unit.
#[derive(Default)]
struct UnitHistory {
    /// Whether the first start in the unit was of `setup`. The owner then typed
    /// `setup` by itself, and every later start in this unit is refused (ADR-26).
    is_of_setup: bool,
    has_run: bool,
    /// The statuses that the test gave the unit.
    given: Option<GivenStatuses>,
    /// Whether a start finished the unit, because the work was done and the step
    /// that it printed has no command.
    is_finished: bool,
}

/// Returns the text of the refusal of a call in the finished unit `number`.
fn refused_in_finished(number: u32) -> String {
    let text = render_text(&WorkUnitFinishedTemplate {
        work_unit_number: number,
    });
    format!("{text}\n")
}

/// Returns the text of the refusal or the error that the start `s` has to get,
/// or `None` where it gets a step or names an unknown unit. `number` is the
/// number that it names, and `history` that of the unit with this number.
fn expected_refusal(
    s: &DrawnStart,
    number: Option<u32>,
    history: Option<&UnitHistory>,
) -> Option<String> {
    match (number, history) {
        (None, _) if s.stage == DrawnStage::Later => {
            let error = CallError::MissingWorkUnit { stage: "later" };
            Some(format_call_error::<Later>(&error, &[], None))
        }
        (Some(n), Some(h)) if h.is_finished => Some(refused_in_finished(n)),
        (Some(n), Some(h)) if h.is_of_setup => {
            let text = render_text(&SetupWorkUnitTemplate {
                work_unit_number: n,
            });
            Some(format!("{text}\n"))
        }
        _ => None,
    }
}

/// Checks the unit `after` that the start `s` was served in. `before` is its
/// state before the start, or `None` where the start made it, and `artifact` is
/// the text of its artifact on the disk, where it has one. `finishes` says
/// whether the start has to finish the unit.
fn check_called_unit(
    s: &DrawnStart,
    before: Option<&WorkUnit>,
    after: &WorkUnit,
    artifact: Option<&String>,
    finishes: bool,
) -> Result<(), TestCaseError> {
    let open = |u: &WorkUnit, is_own: bool| -> Vec<RunId> {
        u.unfinished_runs()
            .filter(|r| (r.stage == s.stage.name()) == is_own)
            .map(|r| r.id)
            .collect()
    };
    let lifecycle_state = if finishes {
        WorkUnitLifecycleState::Finished
    } else {
        WorkUnitLifecycleState::InFlight
    };
    prop_assert_eq!(after.lifecycle_state, lifecycle_state);
    prop_assert_eq!(&after.holder, &Some(session_of(s.session).key()));

    // The start picks the open run of its stage up, and begins one only where
    // there is none, so a stage never has two open runs in a unit. The run stays
    // open unless the start finishes the unit.
    let is_own = |r: &&Run| r.stage == s.stage.name();
    let run = after.runs.iter().rfind(is_own).unwrap();
    prop_assert_eq!(open(after, true).len(), usize::from(!finishes));
    prop_assert_eq!(run.ended, finishes);
    let own_before = before.map_or_else(Vec::new, |u| open(u, true));
    if let Some(id) = own_before.first() {
        prop_assert_eq!(&run.id, id);
    }
    let runs_before = before.map_or(0, |u| u.runs.len());
    prop_assert_eq!(
        after.runs.len(),
        runs_before + usize::from(own_before.is_empty())
    );
    prop_assert_eq!(run.checkout.as_str(), CHECKOUT);
    let step = run.current_step.as_ref().unwrap();
    prop_assert_eq!(step.step.as_str(), s.stage.first_step());
    prop_assert!(step.with_frame);
    prop_assert_eq!(&step.run_values, &s.sent.run_values(s.stage));
    let call = StepCall {
        target: "start".to_owned(),
        options: s.sent.run_values(s.stage),
    };
    prop_assert_eq!(&step.call, &call);

    // Only a start of `setup` leaves the open runs of other stages, and only
    // where it does not finish the unit.
    let others = if s.stage == DrawnStage::Setup && !finishes {
        before.map_or_else(Vec::new, |u| open(u, false))
    } else {
        Vec::new()
    };
    prop_assert_eq!(open(after, false), others);

    check_artifacts(after, artifact)
}

/// Checks that the latest event of a step in the unit `unit` names the version
/// of each artifact on the disk. `artifact` is the text of the unit's one
/// artifact, where it has one.
fn check_artifacts(unit: &WorkUnit, artifact: Option<&String>) -> Result<(), TestCaseError> {
    let named: Vec<_> = unit
        .artifact_manifest
        .values()
        .map(|f| f.sha256.clone())
        .collect();
    let on_disk: Vec<_> = artifact
        .map(|t| Sha256Hex::of(t.as_bytes()))
        .into_iter()
        .collect();
    prop_assert_eq!(named, on_disk);
    Ok(())
}

/// Checks that each event in `lines`, lines of a log, names the session
/// `session` and the folder that it works in.
fn check_origin(lines: &[String], session: &str) -> Result<(), TestCaseError> {
    let agent = serde_json::to_value(session_of(session)).unwrap();
    for l in lines {
        let line: serde_json::Value = serde_json::from_str(l).unwrap();
        prop_assert_eq!(&line["meta"]["agent"], &agent, "{}", l);
        prop_assert_eq!(&line["meta"]["folder"], FOLDER, "{}", l);
    }
    Ok(())
}

/// Writes `text` as the brief of the unit `u`, one of its artifacts.
fn write_brief(data: &Path, u: &WorkUnitKey, text: &str) {
    let path = work_unit_folder(data, u).join("artifacts/brief.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
}

/// Returns the lines of the log of the unit `u`, or none where it has no log.
fn log_lines(data: &Path, u: &WorkUnitKey) -> Vec<String> {
    fs::read_to_string(work_unit_log_path(data, u))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Returns what the unit `u` with the history `h` has to be after a start of
/// `session` in another unit. Only a unit that the session holds changes.
fn after_leaving(u: WorkUnit, h: &UnitHistory, session: &str) -> WorkUnit {
    if u.holder != Some(session_of(session).key()) {
        return u;
    }
    let mut left = WorkUnit { holder: None, ..u };
    // The next stage works from the brief, so a run without one leaves nothing
    // to go on with. A unit without a run still waits for replies.
    let has_brief = !matches!(h.given, None | Some(GivenStatuses::Nothing));
    if h.has_run && !has_brief {
        left.lifecycle_state = WorkUnitLifecycleState::Archived;
        for r in &mut left.runs {
            r.ended = true;
        }
    }
    left
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_hands_its_unit_to_the_caller_and_leaves_the_earlier_one_on_disk(
        starts in prop::collection::vec(drawn_start(), 1..=8),
    ) {
        // The test makes the drawn starts one after the other, and holds the
        // units after each start against the units before it.
        //
        // 1. We make the unit without a run, where one is drawn, and give an
        //    artifact of the named unit another text, where that is drawn.
        // 2. We start the stage. What the test did before in the named unit
        //    says whether the start gets a step.
        // 3. A start without a step leaves every unit as it was.
        // 4. A start with a step changes the called unit and those that the
        //    session held before, and leaves every other one as it was.
        // 5. We note what was done in the unit. Where a start of the test stage
        //    made it, we also give it the drawn statuses.
        // 6. After the last start, a restart finds every unit as it was.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);
        let mut keys: Vec<WorkUnitKey> = Vec::new();
        let mut histories: BTreeMap<WorkUnitKey, UnitHistory> = BTreeMap::new();
        let mut artifacts: BTreeMap<WorkUnitKey, String> = BTreeMap::new();

        for (i, s) in starts.iter().enumerate() {
            // 1. make the unit and change the artifact
            if let Some(holder) = s.holder_of_posted {
                let u = rt.block_on(make_posted_unit(&logs, s.repository, holder));
                histories.insert(u.clone(), UnitHistory::default());
                keys.push(u);
            }
            let of_repository: Vec<_> =
                keys.iter().filter(|u| u.repository == folder_name_of(s.repository)).collect();
            let number = match s.named {
                NamedUnit::None => None,
                NamedUnit::Earlier(_) if of_repository.is_empty() => None,
                NamedUnit::Earlier(at) => Some(at.get(&of_repository).number),
                NamedUnit::Unknown => Some(999),
            };
            let named = number.map(|n| key_of(s.repository, n)).filter(|u| keys.contains(u));
            if let Some(u) = named.as_ref().filter(|_| s.edits_artifact) {
                write_brief(data, u, &format!("text {i}"));
                artifacts.insert(u.clone(), format!("text {i}"));
            }
            let mut before = states_of(&rt, &logs, &keys);
            let lines_before = named.as_ref().map_or(0, |u| log_lines(data, u).len());

            // 2. start
            let start = s.stage.start_sending(&logs, s.repository, s.session, number, s.sent);
            let answer = rt.block_on(start);
            let history = named.as_ref().and_then(|u| histories.get(u));
            let refusal = expected_refusal(s, number, history);

            // 3. a start without a step
            let is_unknown = number.is_some() && named.is_none();
            if is_unknown || refusal.is_some() {
                match (answer, refusal) {
                    (Err(StageCallError::Refused { text }), Some(expected)) => {
                        prop_assert_eq!(text, expected);
                    }
                    (Err(StageCallError::Append(AppendError::UnknownWorkUnit { work_unit })), None) => {
                        prop_assert_eq!(work_unit, key_of(s.repository, 999));
                    }
                    (answer, _) => prop_assert!(false, "{answer:?}"),
                }
                prop_assert_eq!(states_of(&rt, &logs, &keys), before);
                continue;
            }

            // 4. a start with a step
            let u = named.clone().unwrap_or_else(|| {
                let highest = of_repository.iter().map(|u| u.number).max().unwrap_or(0);
                key_of(s.repository, highest + 1)
            });
            prop_assert_eq!(answer.unwrap(), s.stage.printed(u.number, s.sent));
            check_origin(&log_lines(data, &u)[lines_before..], s.session)?;
            if named.is_none() {
                keys.push(u.clone());
            }
            let mut after = states_of(&rt, &logs, &keys);
            let called = after.remove(&u).unwrap();
            // Only a step without a command finishes a unit. The first step of the
            // test stage has commands, and the one step of the other two stages
            // has none.
            let is_done = history.is_some_and(|h| matches!(h.given, Some(GivenStatuses::AllDone)));
            let finishes = is_done && s.stage != DrawnStage::Test;
            check_called_unit(s, before.remove(&u).as_ref(), &called, artifacts.get(&u), finishes)?;
            let expected: BTreeMap<_, _> = before
                .into_iter()
                .map(|(u, b)| {
                    let left = after_leaving(b, &histories[&u], s.session);
                    (u, left)
                })
                .collect();
            prop_assert_eq!(after, expected);

            // 5. note what was done
            let h = histories.entry(u.clone()).or_default();
            // A unit of `setup` comes here once, because its later starts are
            // refused above. So this never takes the mark back.
            h.is_of_setup = !h.has_run && s.stage == DrawnStage::Setup;
            h.has_run = true;
            h.is_finished = finishes;
            // A unit of `setup` gets no statuses, because they matter only to a
            // later start.
            if named.is_none() && s.stage == DrawnStage::Test {
                rt.block_on(give_statuses(&logs, &u, s.given));
                h.given = Some(s.given);
            }
        }

        // 6. restart
        let before = states_of(&rt, &logs, &keys);
        rt.block_on(join_all_tasks(logs.close()));
        let (logs, _panicked) = started(&rt, data);
        prop_assert_eq!(states_of(&rt, &logs, &keys), before);
        rt.block_on(join_all_tasks(logs.close()));
    }
}

/// Returns the bytes of each file below `folder`, by its path.
fn files_below(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .flat_map(|p| {
            if p.is_dir() {
                files_below(&p)
            } else {
                BTreeMap::from([(p.clone(), fs::read(&p).unwrap())])
            }
        })
        .collect()
}

/// Makes three units of `feed`. Unit 1 has a seeded brief, so it waits for the
/// plan, and the session `x` holds it. Unit 2 is finished. Unit 3 waits for the
/// build until the checks of its work item pass, and for the retrospective from
/// then on, and `y` holds it.
async fn make_waiting_units(logs: &Arc<RunningLogs>) {
    let start = async |session: &str, number| {
        DrawnStage::Test
            .start(logs, "feed", session, number)
            .await
            .unwrap();
    };
    start("x", None).await;
    give_statuses(logs, &key_of("feed", 1), GivenStatuses::Brief).await;
    start("x", None).await;
    logs.append_work_unit(
        &key_of("feed", 2),
        WorkUnitFinished {},
        an_origin(),
        Vec::new(),
    )
    .await
    .unwrap();
    // The start that made unit 2 let go of unit 1, so `x` takes it again.
    start("x", Some(1)).await;
    start("y", None).await;
    give_statuses(logs, &key_of("feed", 3), GivenStatuses::Reviewed).await;
}

/// Makes the units 4 to 9 of `feed`. A session of its own holds each, and every
/// call of a step there gets no step until a `start` repairs the run, where one
/// can. The run of unit 4 ended when
/// another stage started there. The one of unit 5 was cut short before its first
/// step. Unit 6 is at a step that the stage does not have, and unit 7 at one
/// with a value that does not read back. Unit 8 is finished, and its step does
/// not read back. Unit 9 is at a step whose call lacks an option that the step
/// requires.
async fn make_units_without_a_step(logs: &Arc<RunningLogs>) {
    let start = async |s: DrawnStage, session: &str, number| {
        s.start(logs, "feed", session, number).await.unwrap();
    };
    let to_a_step_of_no_stage = |s: StepInvoked| StepInvoked {
        step: "gone".to_owned(),
        ..s
    };
    start(DrawnStage::Test, "s4", None).await;
    start(DrawnStage::Later, "s4", Some(4)).await;

    let u = make_posted_unit(logs, "feed", "s5").await;
    let run_started = RunStarted {
        stage: TestStage::NAME.to_owned(),
        checkout: resolved_path_of(CHECKOUT),
    };
    logs.append_work_unit(&u, run_started, an_origin(), Vec::new())
        .await
        .unwrap();

    start(DrawnStage::Test, "s6", None).await;
    append_changed_step(logs, &key_of("feed", 6), to_a_step_of_no_stage).await;
    start(DrawnStage::Test, "s7", None).await;
    // The value of `choices` is a list of pairs, as `a=first`, and `a` is none.
    append_changed_step(logs, &key_of("feed", 7), |s| StepInvoked {
        run_values: BTreeMap::from([("choices".to_owned(), "a".to_owned())]),
        ..s
    })
    .await;
    start(DrawnStage::Test, "s8", None).await;
    append_changed_step(logs, &key_of("feed", 8), to_a_step_of_no_stage).await;
    let u = key_of("feed", 8);
    logs.append_work_unit(&u, WorkUnitFinished {}, an_origin(), Vec::new())
        .await
        .unwrap();
    start(DrawnStage::Test, "s9", None).await;
    append_changed_step(logs, &key_of("feed", 9), |s| StepInvoked {
        step: "ask".to_owned(),
        call: StepCall {
            target: "ask".to_owned(),
            options: BTreeMap::new(),
        },
        ..s
    })
    .await;
}

/// Makes unit 10 of `feed`, which is finished and has two runs of the test
/// stage. The start of the first one had an option, and that of the second one
/// had none.
async fn make_finished_unit_with_two_runs(logs: &Arc<RunningLogs>) {
    let start = async |s: DrawnStage, number, sent| {
        s.start_sending(logs, "feed", "s10", number, sent)
            .await
            .unwrap();
    };
    // The start of another stage ends the first run, so the next start of the
    // test stage begins a second one.
    start(DrawnStage::Test, None, Sent::More).await;
    start(DrawnStage::Later, Some(10), Sent::Least).await;
    start(DrawnStage::Test, Some(10), Sent::Least).await;
    // The step that the last start prints has no command, so with the work done
    // that start finishes the unit.
    give_statuses(logs, &key_of("feed", 10), GivenStatuses::AllDone).await;
    start(DrawnStage::Later, Some(10), Sent::Least).await;
}

/// One call of the test stage that gets no step, with its name and the text
/// that it gets.
type RefusedCall = (&'static str, StageCall<TestStage>, String);

/// Returns the calls of a step that are refused. One row is a `start` with a
/// wrong option instead, in a unit with an open run, because its refusal also
/// lists the commands of that run. The units are those of
/// `make_waiting_units` and `make_units_without_a_step`.
fn refused_step_calls() -> Vec<RefusedCall> {
    let no_unfinished_run = |number| {
        let text = render_text(&NoUnfinishedRunTemplate {
            stage: "test",
            work_unit_number: number,
        });
        format!("{text}\n")
    };
    // The run of unit 1 is at `List`, so an error shows its commands.
    let cx = Context::<TestStage> {
        repo: &repo_state(&["a"]),
        state: &RunState::default(),
        capabilities: &BTreeSet::new(),
        current_stage: None,
    };
    let next_commands = step_content(TestStep::List, &cx).next_commands;
    let error = |e: CallError| format_call_error::<TestStage>(&e, &next_commands, Some(1));
    vec![
        (
            "a step without a unit, of a stage whose start makes one",
            a_step_call("x", None, "list", &[]),
            format_call_error::<TestStage>(
                &CallError::MissingWorkUnit { stage: "test" },
                &[],
                None,
            ),
        ),
        (
            "a step that the stage does not have",
            a_step_call("x", Some(1), "nothing", &[]),
            error(CallError::UnknownStep {
                stage: "test",
                name: "nothing".to_owned(),
            }),
        ),
        (
            "a step without an option that it requires",
            a_step_call("x", Some(1), "ask", &[]),
            error(CallError::MissingOption {
                option: "work-item",
            }),
        ),
        (
            "a start with an unknown option, in a unit with an open run",
            a_step_call("x", Some(1), "start", &[("nothing", "v")]),
            error(CallError::UnknownOption {
                target: "start",
                option: "nothing".to_owned(),
                value: "v".to_owned(),
            }),
        ),
        (
            "a command of the run in a finished unit",
            a_step_call("x", Some(2), "ask", &[("work-item", "a")]),
            refused_in_finished(2),
        ),
        (
            "a run that the start of another stage ended",
            a_step_call("s4", Some(4), "list", &[]),
            no_unfinished_run(4),
        ),
        (
            "a run that was cut short before its first step",
            a_step_call("s5", Some(5), "list", &[]),
            no_unfinished_run(5),
        ),
        (
            "a finished unit whose step does not read back",
            a_step_call("s8", Some(8), "list", &[]),
            refused_in_finished(8),
        ),
    ]
}

/// Checks the calls in the units 6, 7 and 9 of `make_units_without_a_step`, whose
/// runs are at a step that does not read back. Such a call writes nothing, and
/// after the `start` that its text names, the run goes on.
fn check_unreadable_runs(rt: &Runtime, logs: &Arc<RunningLogs>, data: &Path) {
    let cases = [
        (
            "a step that the stage does not have",
            6,
            "s6",
            RecordedStepError::UnknownStep {
                stage: "test",
                name: "gone".to_owned(),
            },
        ),
        (
            "a value that does not read back",
            7,
            "s7",
            RecordedStepError::RecordedValue(RecordedValueError::InvalidValue {
                stage: "test",
                name: "choices",
                text: "a".to_owned(),
            }),
        ),
        (
            "a call that lacks an option which the step requires",
            9,
            "s9",
            RecordedStepError::MissingOption {
                stage: "test",
                step: "ask".to_owned(),
                option: "work-item",
            },
        ),
    ];
    for (name, number, session, expected) in cases {
        let before = files_below(data);
        let c = a_step_call(session, Some(number), "ask", &[("work-item", "a")]);
        let answer = rt.block_on(call_stage(logs, c));
        let Err(StageCallError::UnreadableRun {
            stage,
            work_unit_number,
            source,
        }) = answer
        else {
            panic!("{name}: {answer:?}");
        };
        assert_eq!(source, expected, "{name}");
        assert_eq!(files_below(data), before, "{name}");
        let text = format_unreadable_run(stage, work_unit_number, &source);
        let start = format!("`katai step test start --work-unit {number}`");
        assert!(text.contains(&source.to_string()), "{name}: {text}");
        assert!(text.contains(&start), "{name}: {text}");

        for (target, options) in [("start", vec![]), ("ask", vec![("work-item", "a")])] {
            let c = a_step_call(session, Some(number), target, &options);
            let answer = rt.block_on(call_stage(logs, c));
            assert!(answer.is_ok(), "{name}, {target}: {answer:?}");
        }
    }
}

/// Returns the text with which the test stage refuses a unit that has no work
/// item for it and waits for the stage `s`.
fn refused_waiting_for(s: WorkflowStage) -> String {
    let cx = Context::<TestStage> {
        repo: &repo_state(&[]),
        state: &RunState::default(),
        capabilities: &BTreeSet::new(),
        current_stage: Some(s),
    };
    let no_work_item = render_text(&NoWorkItemTemplate);
    let current_stage = format_current_stage(&cx).unwrap();
    format!("{no_work_item}\n\n{current_stage}\n")
}

/// Returns the starts that get no step. One that names a unit names a unit of
/// `make_waiting_units`.
fn refused_starts() -> Vec<RefusedCall> {
    let unknown_option = CallError::UnknownOption {
        target: "start",
        option: "nothing".to_owned(),
        value: "v".to_owned(),
    };
    vec![
        (
            "a repository that katai has not seen, whose unit would have no work item",
            a_start("unseen", "x", None, repo_state(&[])),
            // The call has no unit, so the text names no stage.
            format!("{}\n", render_text(&NoWorkItemTemplate)),
        ),
        (
            "a unit that the stage refuses",
            a_start("feed", "x", Some(1), repo_state(&[])),
            refused_waiting_for(WorkflowStage::Plan),
        ),
        (
            "a unit that the stage refuses, with a check that did not pass",
            a_start("feed", "y", Some(3), repo_state(&[])),
            refused_waiting_for(WorkflowStage::Build),
        ),
        (
            "a unit that the stage refuses, whose checks passed",
            StageCall {
                work_items_with_passing_checks: [Slug::parse("a").unwrap()].into(),
                ..a_start("feed", "y", Some(3), repo_state(&[]))
            },
            refused_waiting_for(WorkflowStage::Retrospective),
        ),
        (
            "a finished unit",
            a_start("feed", "x", Some(2), repo_state(&["a"])),
            refused_in_finished(2),
        ),
        (
            "an option that `start` does not take",
            StageCall {
                options: vec![("nothing".to_owned(), "v".to_owned())],
                ..a_start("feed", "x", None, repo_state(&["a"]))
            },
            format_call_error::<TestStage>(&unknown_option, &[], None),
        ),
    ]
}

#[test]
fn a_call_that_records_no_step_writes_nothing_on_disk() {
    // A panic, an artifact with a wrong name and a run that does not read back
    // give no text, and a repeat in a finished unit gives a step, so they follow
    // the table. Each calling session holds a unit, so a refused call that let go
    // of it would change the data folder and fail the test.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);
    rt.block_on(make_waiting_units(&logs));
    rt.block_on(make_units_without_a_step(&logs));
    rt.block_on(make_finished_unit_with_two_runs(&logs));

    let before = files_below(data);
    for (name, c, expected) in refused_starts().into_iter().chain(refused_step_calls()) {
        let answer = rt.block_on(call_stage(&logs, c));
        let Err(StageCallError::Refused { text }) = answer else {
            panic!("{name}: {answer:?}");
        };
        assert_eq!(text, expected, "{name}");
        assert_eq!(files_below(data), before, "{name}");
    }

    // A finished unit still gives the last step of the stage's last run. The runs
    // of unit 10 began with a `start`, and a call of the first step repeats it
    // where it has the same options. Only the second `start` had none.
    let answer = rt.block_on(call_stage(&logs, a_step_call("s10", Some(10), "list", &[])));
    let expected = DrawnStage::Test.printed(10, Sent::Least);
    assert_eq!(answer.unwrap(), expected, "a repeat in a finished unit");
    assert_eq!(files_below(data), before, "a repeat in a finished unit");

    // A defect of the stage panics in the caller.
    let defective = a_start::<Setup>("feed", "x", None, PlainStep::Unlisted);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        rt.block_on(call_stage(&logs, defective))
    }));
    assert!(outcome.is_err(), "{outcome:?}");
    assert_eq!(files_below(data), before);

    // An artifact stops the start before the session lets go of its unit, so `y`
    // calls in a unit that it does not hold. Windows takes the part of a file's
    // name after a colon for a stream of the file, so only Unix has a file of
    // this name.
    #[cfg(unix)]
    {
        let artifacts = work_unit_folder(data, &key_of("feed", 1)).join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        fs::write(artifacts.join("a:b.md"), "text").unwrap();
        let before = files_below(data);
        for (target, options) in [("start", vec![]), ("ask", vec![("work-item", "a")])] {
            let c = a_step_call("y", Some(1), target, &options);
            let answer = rt.block_on(call_stage(&logs, c));
            assert!(
                matches!(
                    answer,
                    Err(StageCallError::Artifact(ArtifactError::InvalidPath { .. }))
                ),
                "{target}: {answer:?}"
            );
            assert_eq!(files_below(data), before, "{target}");
        }
    }

    // This check also repairs the runs, which writes, so it follows the others.
    check_unreadable_runs(&rt, &logs, data);

    // The queue still gives a call its turn after the panic and the errors.
    rt.block_on(DrawnStage::Test.start(&logs, "feed", "x", None))
        .unwrap();
    rt.block_on(join_all_tasks(logs.close()));
}

/// What happens to the answer of a call.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AnswerFate {
    Arrives,
    /// The answer is lost, so the session runs the call again.
    Lost,
    /// The answer is lost, and the server restarts before the call is run again.
    LostInRestart,
}

/// One drawn turn of a run: which printed command the session takes, and what
/// happens around the call.
#[derive(Clone, Debug)]
struct DrawnTurn {
    command: Index,
    /// Whether the test changes the brief before the call.
    edits_artifact: bool,
    /// Whether the order of the milestones is recorded before the call. If it is
    /// not, a call that leads from another step to `Ask` finds the order missing.
    /// The test then also drops an order that an earlier turn recorded, so that a
    /// walk often comes to the text on the missing setting. Any other call leaves
    /// the order as it is.
    records_setting: bool,
    answer: AnswerFate,
}

fn drawn_turn() -> impl Strategy<Value = DrawnTurn> {
    let answer = prop_oneof![
        Just(AnswerFate::Arrives),
        Just(AnswerFate::Lost),
        Just(AnswerFate::LostInRestart),
    ];
    (any::<Index>(), any::<bool>(), any::<bool>(), answer).prop_map(
        |(command, edits_artifact, records_setting, answer)| DrawnTurn {
            command,
            edits_artifact,
            records_setting,
            answer,
        },
    )
}

/// Returns the commands that `text` shows under "Next". No value in the texts of
/// this test holds a line feed, so each entry is one line.
fn commands_in(text: &str) -> Vec<String> {
    next_section(text)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("- ")?.split_once(": `"))
        .map(|(_, c)| c.strip_suffix('`').unwrap().to_owned())
        .collect()
}

/// A run of the test stage in unit 1 of `feed`, as the session `x` sees it.
struct WalkedRun<'a> {
    rt: &'a Runtime,
    data: &'a Path,
    logs: Arc<RunningLogs>,
    work_items: &'a [&'a str],
    /// Whether the repository gives the order of the milestones.
    has_order: bool,
    /// The text that the session read last.
    text: String,
    /// The step that the run is at.
    step: String,
    /// The choice that the calls since the last `start` gave each work item.
    choices: BTreeMap<String, String>,
    /// The text of the brief, where the test wrote one.
    brief: Option<String>,
}

impl WalkedRun<'_> {
    fn call(&self, c: &StepCall) -> Result<String, StageCallError> {
        let settings = if self.has_order {
            milestone_order_given()
        } else {
            LayeredSettings::default()
        };
        self.rt.block_on(call_stage(
            &self.logs,
            StageCall {
                target: c.target.clone(),
                options: c.options.clone().into_iter().collect(),
                repo: RepoState {
                    settings,
                    ..repo_state(self.work_items)
                },
                ..a_step_call("x", Some(1), "start", &[])
            },
        ))
    }

    /// Returns the step that the run is at, as its event holds it.
    fn recorded_step(&self) -> StepInvoked {
        let u = key_of("feed", 1);
        let unit = self.rt.block_on(self.logs.find_work_unit(&u)).unwrap();
        unit.runs.last().unwrap().current_step.clone().unwrap()
    }

    fn restart(&mut self) {
        self.rt.block_on(join_all_tasks(self.logs.close()));
        self.logs = started(self.rt, self.data).0;
    }

    /// Sends the printed command `c`, which leads to a step that is built, and
    /// checks the text and the event.
    fn take(&mut self, c: &StepCall) -> Result<(), TestCaseError> {
        // The event in the log and the fields of `self` say where the run was, so
        // what they are needed for comes before the call changes them.
        //
        // 1. We work out whether the call is a repeat.
        // 2. We send the call and count the lines that it wrote.
        // 3. We note the step that the run is at now and the choices so far.
        // 4. We check that the text is that of the step.
        // 5. Where the call is no repeat, we check the event against the call and
        //    the noted choices.

        // 1. find a repeat
        // Only `Ask` has a command to itself, which it prints where the order of
        // the milestones is missing. Its call is a repeat where the call that led
        // to `Ask` had the same options, or where the order is recorded by now.
        let is_repeat =
            c.target == self.step && (*c == self.recorded_step().call || self.has_order);

        // 2. send the call
        let u = key_of("feed", 1);
        let lines = log_lines(self.data, &u).len();
        self.text = self.call(c).unwrap();
        let new_lines = &log_lines(self.data, &u)[lines..];
        check_origin(new_lines, "x")?;
        // `Report` also finishes the unit and ends the run.
        let expected = match (is_repeat, c.target.as_str()) {
            (true, _) => 0,
            (false, "report") => 3,
            (false, _) => 1,
        };
        prop_assert_eq!(new_lines.len(), expected);

        // 3. note the step and the choices
        // A printed command already leads past the steps that the run skips, so
        // its target is the step that the run gets.
        let is_start = c.target == "start";
        if is_start {
            self.choices.clear();
        } else if let Some(choice) = c.options.get("choice") {
            let work_item = c.options["work-item"].clone();
            self.choices.insert(work_item, choice.clone());
        }
        self.step = if is_start { "list" } else { &c.target }.to_owned();

        // 4. check the text
        // The frame stands above the title at a `start` alone.
        let step = step_named::<TestStage>(&self.step).unwrap();
        let title = format!("# test: {}\n", TestStage::step_definition(step).title);
        prop_assert!(self.text.contains(&title), "{}", self.text);
        prop_assert_eq!(self.text.starts_with(&title), !is_start);

        // 5. check the event
        if !is_repeat {
            let recorded = self.recorded_step();
            prop_assert_eq!(&recorded.step, &self.step);
            prop_assert_eq!(&recorded.call, c);
            prop_assert_eq!(recorded.with_frame, is_start);
            // The run keeps the choices of the earlier calls, and no value that
            // held for one of them only.
            let choices: Vec<_> = self
                .choices
                .iter()
                .map(|(i, v)| format!("{i}={v}"))
                .collect();
            let kept = recorded.run_values.get("choices").cloned();
            prop_assert_eq!(kept.unwrap_or_default(), choices.join(","));
            let is_of_call = |name: &String| c.options.contains_key(name);
            prop_assert!(
                recorded.step_values.keys().all(is_of_call),
                "{:?}",
                recorded
            );
            let unit = self.rt.block_on(self.logs.find_work_unit(&u)).unwrap();
            check_artifacts(&unit, self.brief.as_ref())?;
        }
        Ok(())
    }

    /// Sends calls of the run's step that disagree with the call that led there,
    /// one with another work item and one without each option that the call can
    /// leave out. Each is refused with the commands of the run. Nothing is sent
    /// after a `start`, which is no call of the step, and nothing at `Report`,
    /// where the unit is finished and refuses with another text.
    fn check_disagreeing_calls(&self) -> Result<(), TestCaseError> {
        let recorded = self.recorded_step();
        if ["start", "report"].contains(&recorded.call.target.as_str()) {
            return Ok(());
        }
        let mut other_work_item = recorded.call.clone();
        other_work_item
            .options
            .insert("work-item".to_owned(), "other".to_owned());
        let shortened = ["approved", "choice"].into_iter().filter_map(|name| {
            let mut c = recorded.call.clone();
            c.options.remove(name).map(|_| c)
        });
        let before = files_below(self.data);
        for c in std::iter::once(other_work_item).chain(shortened) {
            // The step printed this call, so the run answers it.
            if recorded.commands_to_itself.contains(&c) {
                continue;
            }
            let options = c.options.iter().map(|(n, v)| format!(" --{n} {v}"));
            let shown = std::iter::once(c.target.clone()).chain(options);
            let refusal = render_text(&CallNotOfferedTemplate {
                stage: "test",
                current_step: &self.step,
                call: &shown.collect::<String>(),
            });
            let next = next_section(&self.text).unwrap_or_default();
            let answer = self.call(&c);
            let Err(StageCallError::Refused { text }) = answer else {
                return Err(TestCaseError::fail(format!("{c:?}: {answer:?}")));
            };
            prop_assert_eq!(text, format!("{refusal}\n{next}"));
            prop_assert_eq!(&files_below(self.data), &before);
        }
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_run_goes_on_by_its_printed_commands_and_repeats_a_lost_answer_on_disk(
        work_item_count in 1..=3usize,
        has_order in any::<bool>(),
        turns in prop::collection::vec(drawn_turn(), 0..=10),
        cut_line_count in 0..=2usize,
    ) {
        // The session reads each command from the text that it got last. The
        // drawn turns go anywhere, and the turns after them lead to `Report`,
        // the last step.
        //
        // 1. We make the unit by a start, and start again in it, because the calls
        //    of the walk name the unit. A call of the first step repeats the
        //    start's text, with the frame, and writes nothing.
        // 2. In each turn we pick a printed command. After the drawn turns that is
        //    the last one at `Reply`, where the owner approves, and the first one
        //    at every other step. The step `Inspect` is not built, so a call of
        //    it is refused and writes nothing.
        // 3. We send the command.
        // 4. Where the answer is lost, we send the same call again, also after a
        //    restart, and get the same text. A `start` is not run again, because
        //    it writes its step each time.
        // 5. We send calls that disagree with the run.
        // 6. At `Report` the unit has every status of finished work. We stop the
        //    server and cut the drawn number of lines off the log, as a crash
        //    after the step or after the finish leaves it. The last call run
        //    again gives the same text and writes the lines that are missing.
        // 7. Every other call gets the text on the finished unit.
        let work_items = &["a", "b", "c"][..work_item_count];
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (logs, _panicked) = started(&rt, data);

        // 1. start the run
        rt.block_on(DrawnStage::Test.start(&logs, "feed", "x", None)).unwrap();
        let mut run = WalkedRun {
            rt: &rt,
            data,
            logs,
            work_items,
            has_order,
            text: String::new(),
            step: "list".to_owned(),
            choices: BTreeMap::new(),
            brief: None,
        };
        run.take(&StepCall { target: "start".to_owned(), options: BTreeMap::new() })?;
        let before = files_below(data);
        let list = StepCall { target: "list".to_owned(), options: BTreeMap::new() };
        prop_assert_eq!(&run.call(&list).unwrap(), &run.text);
        prop_assert_eq!(files_below(data), before);

        // Each work item takes at most five turns on the way to `Report`.
        for i in 0..=turns.len() + 5 * work_item_count {
            // 2. pick a command
            let commands = commands_in(&run.text);
            let turn = turns.get(i);
            let Some(command) = (match turn {
                Some(t) if !commands.is_empty() => Some(t.command.get(&commands)),
                _ if run.step == "reply" => commands.last(),
                _ => commands.first(),
            }) else {
                break;
            };
            let (target, options) = read_command(command, Some(1), &Slug::parse("a").unwrap());
            let c = StepCall { target, options: options.into_iter().collect() };
            if c.target == "inspect" {
                let before = files_below(data);
                let answer = run.call(&c);
                let text = render_text(&StepNotBuiltTemplate { stage: "test", step: "inspect" });
                prop_assert!(
                    matches!(&answer, Err(StageCallError::Refused { text: t }) if *t == format!("{text}\n")),
                    "{:?}", answer
                );
                prop_assert_eq!(files_below(data), before);
                continue;
            }

            // 3. send the command
            if turn.is_some_and(|t| t.edits_artifact) {
                let text = format!("text {i}");
                write_brief(data, &key_of("feed", 1), &text);
                run.brief = Some(text);
            }
            // `DrawnTurn::records_setting` says when an earlier order is dropped. A
            // call from `Ask` to itself keeps it, because the session makes that
            // call after it recorded the order.
            let leads_to_ask = c.target == "ask" && run.step != "ask";
            run.has_order = turn.is_none_or(|t| t.records_setting) || (run.has_order && !leads_to_ask);
            run.take(&c)?;

            // 4. repeat a lost answer
            let fate = turn.map_or(AnswerFate::Arrives, |t| t.answer);
            if fate != AnswerFate::Arrives && c.target != "start" {
                if fate == AnswerFate::LostInRestart {
                    run.restart();
                }
                let before = files_below(data);
                prop_assert_eq!(&run.call(&c).unwrap(), &run.text);
                prop_assert_eq!(files_below(data), before);
            }

            // 5. send calls that disagree
            run.check_disagreeing_calls()?;
        }

        // 6. cut the end and repeat the last call
        prop_assert_eq!(&run.step, "report");
        let u = key_of("feed", 1);
        let last_call = run.recorded_step().call;
        rt.block_on(join_all_tasks(run.logs.close()));
        let lines = log_lines(data, &u);
        let kept = lines[..lines.len() - cut_line_count].join("\n");
        fs::write(work_unit_log_path(data, &u), kept + "\n").unwrap();
        run.logs = started(&rt, data).0;
        prop_assert_eq!(&run.call(&last_call).unwrap(), &run.text);
        let kinds: Vec<_> = log_lines(data, &u)[lines.len() - 3..]
            .iter()
            .map(|l| {
                let line: serde_json::Value = serde_json::from_str(l).unwrap();
                line["kind"].as_str().unwrap().to_owned()
            })
            .collect();
        prop_assert_eq!(kinds, ["step_invoked", "work_unit_finished", "run_ended"]);
        prop_assert_eq!(log_lines(data, &u).len(), lines.len());
        let unit = rt.block_on(run.logs.find_work_unit(&u)).unwrap();
        prop_assert_eq!(unit.lifecycle_state, WorkUnitLifecycleState::Finished);
        prop_assert_eq!(unit.unfinished_runs().count(), 0);
        let unit = unit.summary();
        let merged: Vec<_> = unit.work_items.iter().map(|w| (w.slug.as_str(), w.status)).collect();
        let expected: Vec<_> = work_items.iter().map(|w| (*w, Some(WorkItemStatus::Merged))).collect();
        prop_assert_eq!(merged, expected);
        prop_assert_eq!(unit.brief_status, Some(BriefStatus::Planned));
        prop_assert_eq!(unit.lessons_status, Some(LessonsStatus::Recorded));

        // 7. send other calls
        let before = files_below(data);
        for (name, target, options) in [
            ("another step", "list", vec![]),
            ("an unknown option", "report", vec![("nothing", "v")]),
        ] {
            let answer = rt.block_on(call_stage(&run.logs, a_step_call("x", Some(1), target, &options)));
            prop_assert!(
                matches!(&answer, Err(StageCallError::Refused { text }) if *text == refused_in_finished(1)),
                "{}: {:?}", name, answer
            );
            prop_assert_eq!(&files_below(data), &before, "{}", name);
        }
        rt.block_on(join_all_tasks(run.logs.close()));
    }
}

/// What the crash test compares of a unit. A start that ran whole and one that
/// was cut short and run again have to leave the same. The ids of the runs are
/// not in it, because each start gives a new run a new id.
#[derive(Debug, PartialEq)]
struct Outcome {
    holder: Option<AgentSessionKey>,
    lifecycle_state: WorkUnitLifecycleState,
    /// The stage of each run, whether it ended, and its step.
    runs: Vec<(String, bool, Option<String>)>,
}

fn outcome_of(logs: &RunningLogs, rt: &Runtime, u: &WorkUnitKey) -> Outcome {
    let unit = rt.block_on(logs.find_work_unit(u)).unwrap();
    Outcome {
        holder: unit.holder,
        lifecycle_state: unit.lifecycle_state,
        runs: unit
            .runs
            .into_iter()
            .map(|r| (r.stage, r.ended, r.current_step.map(|s| s.step)))
            .collect(),
    }
}

#[test]
fn a_start_cut_short_by_a_crash_ends_in_the_same_state_when_it_is_run_again_on_disk() {
    // The session holds a unit with an open run and no brief, and starts in an
    // archived unit with an open run of another stage. So the start writes every
    // event that a start in a named unit can write, except the finish of a unit
    // whose work is done.
    //
    // 1. We make the two units and keep the files as they were before the
    //    start.
    // 2. We start, and keep the outcome and the lines that the start added.
    // 3. For each number of kept lines, from none to all, we write the files
    //    from before the start with the first of those lines into a new
    //    folder, as a crash leaves them. We start again there and compare the
    //    outcome.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let units = [key_of("feed", 1), key_of("feed", 2)];
    let start_in_second = |logs: &Arc<RunningLogs>| {
        rt.block_on(DrawnStage::Later.start(logs, "feed", "x", Some(2)))
            .unwrap();
        units.each_ref().map(|u| outcome_of(logs, &rt, u))
    };

    // 1. make the units
    let (logs, _panicked) = started(&rt, data);
    for session in ["x", "y"] {
        rt.block_on(DrawnStage::Test.start(&logs, "feed", session, None))
            .unwrap();
    }
    let archived = logs.append_work_unit(&units[1], WorkUnitArchived {}, an_origin(), Vec::new());
    rt.block_on(archived).unwrap();
    let before = files_below(data);

    // 2. start
    let expected = start_in_second(&logs);
    rt.block_on(join_all_tasks(logs.close()));
    let added: Vec<(PathBuf, String)> = units
        .iter()
        .flat_map(|u| {
            let path = work_unit_log_path(data, u);
            let text = fs::read_to_string(&path).unwrap();
            let new = text[before[&path].len()..].to_owned();
            new.split_inclusive('\n')
                .map(|l| (path.clone(), l.to_owned()))
                .collect::<Vec<_>>()
        })
        .collect();
    let kinds: Vec<_> = added
        .iter()
        .map(|(_, l)| {
            let line: serde_json::Value = serde_json::from_str(l).unwrap();
            line["kind"].as_str().unwrap().to_owned()
        })
        .collect();
    // The start writes all its events in the unit that it leaves before the first
    // one in the unit that it takes. So a cut of this list is what a crash leaves.
    assert_eq!(
        kinds,
        [
            "run_ended",
            "work_unit_archived",
            "work_unit_released",
            "work_unit_restored",
            "run_ended",
            "work_unit_acquired",
            "run_started",
            "step_invoked",
        ]
    );

    // 3. cut and start again
    for kept in 0..=added.len() {
        let mut files = before.clone();
        for (path, line) in &added[..kept] {
            files.get_mut(path).unwrap().extend(line.as_bytes());
        }
        let cut = TempDir::new().unwrap();
        for (path, bytes) in files {
            let path = cut.path().join(path.strip_prefix(data).unwrap());
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let (logs, _panicked) = started(&rt, cut.path());
        assert_eq!(start_in_second(&logs), expected, "{kept} lines kept");
        rt.block_on(join_all_tasks(logs.close()));
    }
}

/// Returns how many lines of the log of the unit `u` are of the kind `kind`.
fn count_kind(data: &Path, u: &WorkUnitKey, kind: &str) -> usize {
    fs::read_to_string(work_unit_log_path(data, u))
        .unwrap()
        .lines()
        .filter(|l| l.contains(&format!("\"kind\":\"{kind}\"")))
        .count()
}

#[test]
fn starts_at_one_moment_begin_one_run_on_disk() {
    // This test is an example, because its case is calls that overlap, and no
    // drawn value changes it.
    //
    // 1. We make a unit without a run.
    // 2. Eight tasks start one stage in it at one moment, each with a session of
    //    its own. The log then holds one run and eight steps.
    // 3. We poll one more start once, so that it asks for its turn, and drop
    //    it. The start after it returns only once the dropped one was served.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (logs, _panicked) = started(&rt, data);

    // 1. make the unit
    let u = rt.block_on(make_posted_unit(&logs, "feed", "x"));

    // 2. start at one moment
    rt.block_on(async {
        let mut set = JoinSet::new();
        for i in 0..8 {
            let logs = Arc::clone(&logs);
            set.spawn(async move {
                DrawnStage::Later
                    .start(&logs, "feed", &format!("session-{i}"), Some(1))
                    .await
            });
        }
        for answer in set.join_all().await {
            assert_eq!(answer.unwrap(), DrawnStage::Later.printed(1, Sent::Least));
        }
    });
    assert_eq!(count_kind(data, &u, "run_started"), 1);
    assert_eq!(count_kind(data, &u, "step_invoked"), 8);

    // 3. drop a start
    rt.block_on(async {
        tokio::select! {
            biased;
            _ = DrawnStage::Later.start(&logs, "feed", "y", Some(1)) => {}
            () = std::future::ready(()) => {}
        }
        DrawnStage::Later
            .start(&logs, "feed", "z", Some(1))
            .await
            .unwrap();
    });
    assert_eq!(count_kind(data, &u, "run_started"), 1);
    assert_eq!(count_kind(data, &u, "step_invoked"), 10);
    rt.block_on(join_all_tasks(logs.close()));
}
