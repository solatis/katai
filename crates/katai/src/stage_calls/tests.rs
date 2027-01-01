//! The tests of the calls of a stage. Each runs `call_stage` on real logs in a
//! temporary data folder. The calls are of the test stage and of the two stages
//! of `PlainStage`.

use super::*;
use crate::adapter::{Capability, SubagentWaitMethod};
use crate::event::tests::{resolved_path_of, worktree_path_of};
use crate::event::{
    BriefStatus, Event, LessonsStatus, Sha256Hex, WorkItem, WorkItemStatus, WorkItems,
    WorkUnitArchived, WorkUnitFinished, WorkUnitLog,
};
use crate::event_store::messages::join_all_tasks;
use crate::event_store::tests::started;
use crate::files::work_unit_log_path;
use crate::log::read_events_after;
use crate::log::tests::origin_at_a_fixed_time;
use crate::read_model::LastHolderStep;
use crate::read_model::tests::CASES_ON_DISK;
use crate::repository_state::{
    BranchName, ChecksState, LookupSource, PullRequest, PullRequestLookupResult, PullRequestState,
    RepositoryState, build_repository_state,
};
use crate::slug::Slug;
use crate::stage_settings::{BASE_BRANCH, JUDGE_MODEL, LayeredSettings, SettingScope};
use crate::steps::format::{WorkUnitFrameTemplate, format_unreadable_run};
use crate::steps::test_stage::{NoWorkItemTemplate, PlainStage, PlainStep, TestStage, TestStep};
use crate::steps::tests::{milestone_order_given, next_section, read_command};
use crate::steps::{
    CallNotOfferedTemplate, RecordedValueError, StepNotBuiltTemplate, format_current_stage,
    parse_run_state, step_named,
};
use crate::typed_key::TextSerializable;
use crate::work_unit_change::WorkUnitChange;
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

type Setup = PlainStage<true>;
type Later = PlainStage<false>;

/// The options of a `start` of the test stage that gives the run the one work
/// item `a`. The test stage refuses a `start` without a work item.
pub(crate) const WORK_ITEM_A_OPTIONS: &[(&str, &str)] = &[("work-items", "a")];

pub(crate) fn owned_options(options: &[(&str, &str)]) -> Vec<(String, String)> {
    options
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect()
}

/// Returns settings that give the base branch and the model of the role `judge`
/// where the parameters say so, and no order of the milestones. The base branch
/// and the model are the settings of the test stage that are settled at `setup`.
fn settings_with(base_branch: bool, judge_model: bool) -> LayeredSettings {
    let mut settings = LayeredSettings::default();
    for (is_given, scope, key, text) in [
        (
            base_branch,
            SettingScope::Repository,
            BASE_BRANCH.untyped_key(),
            "main",
        ),
        (
            judge_model,
            SettingScope::Owner,
            JUDGE_MODEL.untyped_key(),
            "opus high",
        ),
    ] {
        if is_given {
            settings.parse_and_insert(scope, key, text).unwrap();
        }
    }
    settings
}

fn setup_settings_given() -> LayeredSettings {
    settings_with(true, true)
}

const WORKTREE: &str = "/src/a-worktree";
const FOLDER: &str = "/src/a-folder";
const REPOSITORY_DISPLAY_NAME: &str = "octocat/feed";

pub(crate) fn a_time() -> Timestamp {
    "2026-12-08T10:41:07Z".parse().unwrap()
}

/// Returns the session that the tests call `name`: `codex x` is the session `x`
/// of the agent `codex`, and a name without an agent is a session of
/// `claude-code`.
fn session_of(name: &str) -> AgentSession {
    let (agent, id) = name.split_once(' ').unwrap_or(("claude-code", name));
    AgentSession::new(agent.to_owned(), id.to_owned())
}

/// Returns a start with `options` by the session `session`, in the unit `number`
/// of the repository whose main worktree is `/src/<repository>`. Nothing was read
/// of the repository for it. Its settings are those of `setup_settings_given`,
/// so no setting that is settled at `setup` is missing. The test stage declares two
/// such settings. A start of it that lacks one of them leads to `Setup`, the
/// stage of the tests that is named `setup`, and prints its step `Only`.
pub(crate) fn a_start(
    repository: &str,
    session: &str,
    number: Option<u32>,
    options: &[(&str, &str)],
) -> StageCall {
    StageCall {
        main_worktree: worktree_path_of(&format!("/src/{repository}")),
        work_unit_number: number,
        target: "start".to_owned(),
        options: owned_options(options),
        repo_state: None,
        settings: setup_settings_given(),
        session: session_of(session),
        capabilities: BTreeSet::new(),
        subagent_wait_method: SubagentWaitMethod::WakeOnEnd,
        working_folder: resolved_path_of(FOLDER),
        worktree: resolved_path_of(WORKTREE),
        repository_display_name: REPOSITORY_DISPLAY_NAME.to_owned(),
        at: a_time(),
    }
}

/// Returns the call of `target`, a step or `start`, by the session `session` in
/// the unit `number` of `feed`, with `options`. The rest of it is as `a_start`
/// describes it.
pub(crate) fn a_step_call(
    session: &str,
    number: Option<u32>,
    target: &str,
    options: &[(&str, &str)],
) -> StageCall {
    StageCall {
        target: target.to_owned(),
        ..a_start("feed", session, number, options)
    }
}

/// Returns a repository state that has only the pull request of the work item
/// `a`, which is open and has the checks `checks`.
fn state_with_checks_of_a(checks: ChecksState) -> RepositoryState {
    let pull_request = PullRequest {
        state: PullRequestState::Open,
        checks,
        base_branch: BranchName::parse("main").unwrap(),
        merged_at: None,
        merge_commit: None,
    };
    let looked_up = PullRequestLookupResult {
        pull_request: Some(pull_request),
        source: LookupSource::Katai,
    };
    RepositoryState {
        read_at: a_time(),
        pull_requests: Some(BTreeMap::from([(Slug::parse("a").unwrap(), looked_up)])),
        default_branch: None,
    }
}

/// What a start sends beside its unit and its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    /// No capability, and no option but `work-items` for the test stage, which
    /// refuses a start without it.
    Least,
    /// One more option where the stage takes one, and a capability.
    More,
}

impl Sent {
    fn capabilities(self) -> BTreeSet<Capability> {
        match self {
            Self::Least => BTreeSet::new(),
            Self::More => [Capability::Handover].into_iter().collect(),
        }
    }

    /// Returns the values that a run of `s` has after the start, which are the
    /// options of the start.
    fn run_values(self, s: DrawnStage) -> BTreeMap<String, String> {
        // Only the test stage takes options at `start`.
        let options: &[_] = match (s, self) {
            (DrawnStage::Test, Self::Least) => WORK_ITEM_A_OPTIONS,
            (DrawnStage::Test, Self::More) => &[("work-items", "a"), ("selection", "a and b")],
            (DrawnStage::Later | DrawnStage::Setup, _) => &[],
        };
        owned_options(options).into_iter().collect()
    }
}

/// Returns the text that a start of the stage `S` prints for its step `s` in the
/// unit `u` of the data folder `data`. `stage` is the same stage as a drawn
/// value, and `sent` is what the start sends. Where `earlier_holder` is given,
/// the text says below the frame that this session held the unit before.
fn printed_step<S: StageDefinition>(
    data: &Path,
    stage: DrawnStage,
    s: S::Step,
    u: &WorkUnitKey,
    sent: Sent,
    earlier_holder: Option<&LastHolder>,
) -> String {
    // The context has no unit, because the text of a first step shows none. It
    // shows no setting either, so the settings here can differ from those that
    // the start sent.
    let cx = StepContext {
        repo_state: None,
        settings: &setup_settings_given(),
        state: &parse_run_state::<S>(&sent.run_values(stage), &BTreeMap::new()).unwrap(),
        capabilities: &sent.capabilities(),
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        work_unit: None,
        deferred_start: None,
    };
    let repository = data.join("repos").join(&u.repository_folder_name);
    let unit = repository
        .join("work_units")
        .join(format!("{:04}", u.number));
    let frame = FrameValues {
        worktree: WORKTREE,
        repository_display_name: REPOSITORY_DISPLAY_NAME,
        local_note_path: repository.join("note.md").display().to_string(),
        work_unit: Some(WorkUnitFrameTemplate {
            work_unit_number: u.number,
            artifacts_folder: unit.join("artifacts").display().to_string(),
        }),
    };
    let preamble = StepPreamble {
        frame,
        earlier_holder,
    };
    format_step(&step_content::<S>(s, &cx), Some(u.number), Some(&preamble))
}

/// Returns the answer to a call that prints `text` and changes no state of a unit.
fn answer_without_changes(text: &str) -> StepResponse {
    StepResponse {
        text: text.to_owned(),
        work_unit_changes: Vec::new(),
    }
}

/// Returns the change that a run of the stage `stage` started.
fn run_started(stage: &str) -> WorkUnitChange {
    WorkUnitChange::RunStarted {
        stage: stage.to_owned(),
    }
}

/// Returns the change that a run of the stage `stage` ended.
fn run_ended(stage: &str) -> WorkUnitChange {
    WorkUnitChange::RunEnded {
        stage: stage.to_owned(),
    }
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

    fn first_step(self) -> &'static str {
        match self {
            Self::Test => "list",
            Self::Later | Self::Setup => "only",
        }
    }

    /// Returns the text that a start of the stage prints in the unit `u` of the
    /// data folder `data`, where the start sends `sent` and takes the unit from no
    /// other session.
    fn printed(self, data: &Path, u: &WorkUnitKey, sent: Sent) -> String {
        self.printed_after(data, u, sent, None)
    }

    /// Returns the text that `printed` returns, with the notice on
    /// `earlier_holder` where that is given.
    fn printed_after(
        self,
        data: &Path,
        u: &WorkUnitKey,
        sent: Sent,
        earlier_holder: Option<&LastHolder>,
    ) -> String {
        let (list, only, h) = (TestStep::List, PlainStep::Only, earlier_holder);
        match self {
            Self::Test => printed_step::<TestStage>(data, self, list, u, sent, h),
            Self::Later => printed_step::<Later>(data, self, only, u, sent, h),
            Self::Setup => printed_step::<Setup>(data, self, only, u, sent, h),
        }
    }

    /// Starts the stage as `a_start` describes it, with the least that a call
    /// can send.
    async fn start(
        self,
        store: &Arc<EventStore>,
        repository: &str,
        session: &str,
        number: Option<u32>,
    ) -> Result<StepResponse, StageCallError> {
        self.start_sending(store, repository, session, number, Sent::Least)
            .await
    }

    /// Starts the stage as `a_start` describes it, and sends `sent`.
    async fn start_sending(
        self,
        store: &Arc<EventStore>,
        repository: &str,
        session: &str,
        number: Option<u32>,
        sent: Sent,
    ) -> Result<StepResponse, StageCallError> {
        self.serve(store, self.start_with(repository, session, number, sent))
            .await
    }

    /// Returns a start of the stage as `a_start` describes it, which sends `sent`.
    fn start_with(
        self,
        repository: &str,
        session: &str,
        number: Option<u32>,
        sent: Sent,
    ) -> StageCall {
        StageCall {
            options: sent.run_values(self).into_iter().collect(),
            capabilities: sent.capabilities(),
            ..a_start(repository, session, number, &[])
        }
    }

    /// Serves `c`, a call of the stage.
    async fn serve(
        self,
        store: &Arc<EventStore>,
        c: StageCall,
    ) -> Result<StepResponse, StageCallError> {
        match self {
            Self::Test => call_stage::<TestStage>(store, c).await,
            Self::Later => call_stage::<Later>(store, c).await,
            // The start sends no settings, although `Setup` declares one that is
            // settled at `setup`. It still has to print its own step, because a
            // start of `setup` is not checked for missing settings.
            Self::Setup => {
                let c = StageCall {
                    settings: LayeredSettings::default(),
                    ..c
                };
                call_stage::<Setup>(store, c).await
            }
        }
    }
}

/// Returns the name of the folder of the repository at `/src/<repository>`.
fn folder_name_of(repository: &str) -> String {
    repository_folder_name(&worktree_path_of(&format!("/src/{repository}")))
}

/// The repositories of the drawn starts, by the name that `a_start` takes.
const REPOSITORIES: [&str; 2] = ["feed", "site"];

/// Returns which of `REPOSITORIES` the unit `u` is in.
fn repository_of(u: &WorkUnitKey) -> &'static str {
    REPOSITORIES
        .into_iter()
        .find(|r| folder_name_of(r) == u.repository_folder_name)
        .unwrap()
}

pub(crate) fn key_of(repository: &str, number: u32) -> WorkUnitKey {
    WorkUnitKey {
        repository_folder_name: folder_name_of(repository),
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

/// Returns the event of the step that the last run of the unit `u` is at, as
/// the log of the unit holds it.
async fn last_step_event(store: &EventStore, u: &WorkUnitKey) -> StepInvoked {
    let unit = store.find_work_unit(u).await.unwrap();
    let run = unit.runs.last().unwrap().id;
    let path = work_unit_log_path(store.data_folder(), u);
    let read = read_events_after(&path, &WorkUnitLog(u.clone()), 0, 0).unwrap();
    let mut latest_first = read.events.into_iter().rev();
    let step_of_run = latest_first.find_map(|e| match e.event {
        Event::StepInvoked(i) if i.run == run => Some(i),
        _ => None,
    });
    *step_of_run.unwrap()
}

/// Records once more the step that the last run of the unit `u` is at, as
/// `change` returns it.
pub(crate) async fn append_changed_step(
    store: &EventStore,
    u: &WorkUnitKey,
    change: impl FnOnce(StepInvoked) -> StepInvoked,
) {
    let step = last_step_event(store, u).await;
    store
        .append_to_work_unit_log(u, change(step), origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();
}

/// Gives the unit `u` the statuses `g`, as a seed or a merge will. It appends the
/// event of the step that the last run is at once more, with these statuses.
async fn give_statuses(store: &EventStore, u: &WorkUnitKey, g: GivenStatuses) {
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
    append_changed_step(store, u, |s| StepInvoked {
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
    /// Where it is given, this session calls the step `ask` before the start, in
    /// one of the units that are at the first step of the test stage.
    step_before: Option<(&'static str, Index)>,
    /// Whether the test makes the start once more, where it left the unit
    /// unfinished.
    is_repeated: bool,
}

/// The sessions of the drawn starts, by the names that `session_of` takes. Two
/// share the agent and two share the id, so a comparison of only one of the two
/// takes one session for another.
const SESSIONS: [&str; 3] = ["x", "y", "codex x"];

fn drawn_start() -> impl Strategy<Value = DrawnStart> {
    (
        prop::sample::select(REPOSITORIES.to_vec()),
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
        prop::option::of((prop::sample::select(SESSIONS.to_vec()), any::<Index>())),
        any::<bool>(),
    )
        .prop_map(
            |(
                repository,
                session,
                stage,
                named,
                sent,
                edits_artifact,
                holder_of_posted,
                given,
                step_before,
                is_repeated,
            )| {
                DrawnStart {
                    repository,
                    session,
                    stage,
                    named,
                    sent,
                    edits_artifact,
                    holder_of_posted,
                    given,
                    step_before,
                    is_repeated,
                }
            },
        )
}

/// Returns `c` with a time and a working folder of its own, which come from
/// `nth`, the place of the call in its test.
fn with_own_origin(c: StageCall, nth: usize) -> StageCall {
    let seconds = i64::try_from(nth).unwrap();
    StageCall {
        at: a_time() + jiff::SignedDuration::from_secs(seconds),
        working_folder: resolved_path_of(&format!("/src/folder-{nth}")),
        ..c
    }
}

fn read_models_of(
    rt: &Runtime,
    store: &EventStore,
    keys: &[WorkUnitKey],
) -> BTreeMap<WorkUnitKey, WorkUnit> {
    rt.block_on(read_work_units(store, keys.iter().cloned()))
        .unwrap()
}

/// Makes a unit in `repository`. The session `session` holds it, and no stage
/// has run in it. A session that posts a message before it starts a stage has
/// such a unit.
pub(crate) async fn make_posted_unit(
    store: &EventStore,
    repository: &str,
    session: &str,
) -> WorkUnitKey {
    let c = worktree_path_of(&format!("/src/{repository}"));
    let (u, _) = start_work_unit_in_repository(store, &c, &origin_at_a_fixed_time())
        .await
        .unwrap();
    let acquired = WorkUnitAcquired {
        holder: session_of(session).key(),
    };
    store
        .append_to_work_unit_log(&u, acquired, origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();
    u
}

/// What the drawn test did in a unit.
struct UnitHistory {
    /// Whether the first start in the unit was of `setup`. The owner then typed
    /// `setup` by itself, and every later start in this unit is refused. An owner
    /// who types `setup` again gets a new unit (ADR-26).
    is_of_setup: bool,
    has_run: bool,
    /// The statuses that the test gave the unit.
    given: Option<GivenStatuses>,
    /// Where the starts left the unit. A start finishes it where the work is done
    /// and the step that it prints has no command. A start in another unit can
    /// archive it, and a start in this one takes it back.
    lifecycle_state: WorkUnitLifecycleState,
    /// The session that took the unit last, and its last event and last step there.
    last_holder: Option<LastHolder>,
    /// The stage of each run that has not ended, in the order in which the runs
    /// started.
    unfinished_runs: Vec<String>,
}

impl Default for UnitHistory {
    /// Returns the history of a unit in which the test did nothing yet.
    fn default() -> Self {
        Self {
            is_of_setup: false,
            has_run: false,
            given: None,
            lifecycle_state: WorkUnitLifecycleState::InFlight,
            last_holder: None,
            unfinished_runs: Vec::new(),
        }
    }
}

impl UnitHistory {
    fn is_held_by(&self, session: &AgentSessionKey) -> bool {
        self.last_holder
            .as_ref()
            .is_some_and(|h| h.session == *session && !h.is_released)
    }

    /// Says whether the unit is archived once its session leaves it. The next stage
    /// works from the brief, so a run without one leaves nothing to go on with. A
    /// brief counts by its status, and the file that `write_brief` writes gives
    /// none. A unit without a run still waits for replies.
    fn is_archived_when_left(&self) -> bool {
        self.has_run && matches!(self.given, None | Some(GivenStatuses::Nothing))
    }

    /// Notes that `make_posted_unit` gave the unit to the session `session`. The
    /// session has called no step there, so it has no last step.
    fn note_post(&mut self, session: &str) {
        self.last_holder = Some(LastHolder {
            session: session_of(session).key(),
            is_released: false,
            last_event_at: origin_at_a_fixed_time().at,
            last_step: None,
        });
    }

    /// Notes that the session of `c` got the step `step` of the stage `stage` by
    /// the start `c`, and so holds the unit.
    fn note_start(&mut self, c: &StageCall, stage: &str, step: &str) {
        self.last_holder = Some(LastHolder {
            session: c.session.key(),
            is_released: false,
            last_event_at: c.at,
            last_step: Some(last_step_of(c, stage, step)),
        });
        self.lifecycle_state = WorkUnitLifecycleState::InFlight;
        // Only a start of `setup` leaves the runs of other stages.
        if stage != Setup::NAME {
            self.unfinished_runs.retain(|r| r == stage);
        }
        if !self.unfinished_runs.iter().any(|r| r == stage) {
            self.unfinished_runs.push(stage.to_owned());
        }
    }

    /// Notes the call `c` of a step of the test stage. The call of a session that
    /// did not take the unit last changes nothing.
    fn note_step(&mut self, c: &StageCall) {
        if let Some(h) = self
            .last_holder
            .as_mut()
            .filter(|h| h.session == c.session.key())
        {
            h.last_event_at = c.at;
            h.last_step = Some(last_step_of(c, TestStage::NAME, &c.target));
        }
    }

    /// Notes that the session of `c` started a stage in another unit, which
    /// releases this one where the session holds it.
    fn note_start_elsewhere(&mut self, c: &StageCall) {
        if let Some(h) = &mut self.last_holder
            && h.session == c.session.key()
            && !h.is_released
        {
            h.is_released = true;
            h.last_event_at = c.at;
            if self.is_archived_when_left() {
                self.lifecycle_state = WorkUnitLifecycleState::Archived;
                self.unfinished_runs.clear();
            }
        }
    }
}

/// Returns the step `step` of the stage `stage`, invoked by the call `c`.
fn last_step_of(c: &StageCall, stage: &str, step: &str) -> LastHolderStep {
    LastHolderStep {
        stage: stage.to_owned(),
        step: step.to_owned(),
        working_folder: Some(c.working_folder.clone()),
    }
}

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
        (Some(n), Some(h)) if h.lifecycle_state == WorkUnitLifecycleState::Finished => {
            Some(refused_in_finished(n))
        }
        (Some(n), Some(h)) if h.is_of_setup => {
            let text = render_text(&SetupAloneTemplate {
                work_unit_number: n,
            });
            Some(format!("{text}\n"))
        }
        _ => None,
    }
}

/// Checks the unit `after` that the start `s` was served in. `before` is its
/// read model before the start, or `None` where the start made it, and
/// `artifact` is the text of its artifact on the disk, where it has one.
/// `finishes` says whether the start has to finish the unit.
fn check_called_unit(
    s: &DrawnStart,
    before: Option<&WorkUnit>,
    after: &WorkUnit,
    artifact: Option<&String>,
    finishes: bool,
) -> Result<(), TestCaseError> {
    let unfinished = |u: &WorkUnit, is_own: bool| -> Vec<RunId> {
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
    prop_assert_eq!(after.holder(), Some(&session_of(s.session).key()));

    // The start picks the unfinished run of its stage up, and starts one only
    // where there is none, so a stage never has two unfinished runs in a unit.
    // The run stays unfinished unless the start finishes the unit.
    let is_own = |r: &&Run| r.stage == s.stage.name();
    let run = after.runs.iter().rfind(is_own).unwrap();
    prop_assert_eq!(unfinished(after, true).len(), usize::from(!finishes));
    prop_assert_eq!(run.ended, finishes);
    let own_before = before.map_or_else(Vec::new, |u| unfinished(u, true));
    if let Some(id) = own_before.first() {
        prop_assert_eq!(&run.id, id);
    }
    let runs_before = before.map_or(0, |u| u.runs.len());
    prop_assert_eq!(
        after.runs.len(),
        runs_before + usize::from(own_before.is_empty())
    );
    prop_assert_eq!(run.worktree.as_str(), WORKTREE);
    // The test starts every stage itself, so no run has a deferred start. This
    // also holds for a run of `setup`.
    prop_assert_eq!(&run.deferred_start, &None);
    let step = run.current_step.as_ref().unwrap();
    prop_assert_eq!(step.step.as_str(), s.stage.first_step());
    prop_assert!(step.with_frame);
    prop_assert_eq!(&step.run_values, &s.sent.run_values(s.stage));
    let call = RecordedCall {
        target: "start".to_owned(),
        options: s.sent.run_values(s.stage),
    };
    prop_assert_eq!(&step.call, &call);

    // Only a start of `setup` leaves the unfinished runs of other stages, and
    // only where it does not finish the unit.
    let others = if s.stage == DrawnStage::Setup && !finishes {
        before.map_or_else(Vec::new, |u| unfinished(u, false))
    } else {
        Vec::new()
    };
    prop_assert_eq!(unfinished(after, false), others);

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

/// Checks that each event in `lines`, lines of a log, names the session and the
/// working folder of the call `c`.
fn check_origin(lines: &[String], c: &StageCall) -> Result<(), TestCaseError> {
    let agent = serde_json::to_value(&c.session).unwrap();
    for l in lines {
        let line: serde_json::Value = serde_json::from_str(l).unwrap();
        prop_assert_eq!(&line["meta"]["agent"], &agent, "{}", l);
        prop_assert_eq!(
            &line["meta"]["working_folder"],
            c.working_folder.as_str(),
            "{}",
            l
        );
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
pub(crate) fn log_lines(data: &Path, u: &WorkUnitKey) -> Vec<String> {
    fs::read_to_string(work_unit_log_path(data, u))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Returns the read model that the unit `u` has to have after `session` started
/// a stage in another unit. `u` is the read model from before that start, and
/// the history `h` already has the start. Only a unit that the session holds
/// changes.
fn after_leaving(u: WorkUnit, h: &UnitHistory, session: &str) -> WorkUnit {
    if u.holder() != Some(&session_of(session).key()) {
        return u;
    }
    let mut left = WorkUnit {
        last_holder: h.last_holder.clone(),
        ..u
    };
    if h.is_archived_when_left() {
        left.lifecycle_state = WorkUnitLifecycleState::Archived;
        for r in &mut left.runs {
            r.ended = true;
        }
    }
    left
}

/// Returns the changes that a start of the stage `stage` by `session` has to report
/// about the unit that it makes or takes. `h` is the history of the unit from
/// before the start, or `None` where the start makes it. `finishes` says whether
/// the start finishes the unit. The changes are in the order in which
/// `find_work_unit_changes` gives them.
fn changes_of_called_unit(
    h: Option<&UnitHistory>,
    stage: DrawnStage,
    session: &AgentSessionKey,
    finishes: bool,
) -> Vec<WorkUnitChange> {
    let unfinished = h.map_or(&[][..], |h| &h.unfinished_runs);
    let mut changes = Vec::new();
    if h.is_none() {
        changes.push(WorkUnitChange::WorkUnitStarted);
    }
    // The run that started last is named first.
    let ends = |r: &&String| finishes || (stage != DrawnStage::Setup && *r != stage.name());
    changes.extend(unfinished.iter().rev().filter(ends).map(|r| run_ended(r)));
    if !unfinished.iter().any(|r| r == stage.name()) {
        changes.push(run_started(stage.name()));
        // A start finishes the unit where the work is done and the stage has one
        // step. Its new run then ends at once.
        changes.extend(finishes.then(|| run_ended(stage.name())));
    }
    let old_value = h.map_or(WorkUnitLifecycleState::InFlight, |h| h.lifecycle_state);
    let new_value = if finishes {
        WorkUnitLifecycleState::Finished
    } else {
        WorkUnitLifecycleState::InFlight
    };
    if old_value != new_value {
        changes.push(WorkUnitChange::LifecycleState {
            old_value,
            new_value,
        });
    }
    if !h.is_some_and(|h| h.is_held_by(session)) {
        changes.push(WorkUnitChange::WorkUnitAcquired);
    }
    changes
}

/// Returns the changes that a start in another unit has to report about the unit
/// with the history `h`, which the session of that start held until then.
fn changes_of_left_unit(h: &UnitHistory) -> Vec<WorkUnitChange> {
    let mut changes = Vec::new();
    if h.is_archived_when_left() {
        changes.extend(h.unfinished_runs.iter().rev().map(|r| run_ended(r)));
        changes.push(WorkUnitChange::LifecycleState {
            old_value: WorkUnitLifecycleState::InFlight,
            new_value: WorkUnitLifecycleState::Archived,
        });
    }
    changes.push(WorkUnitChange::WorkUnitReleased);
    changes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_hands_its_unit_to_the_caller_and_leaves_the_earlier_one_on_disk(
        starts in prop::collection::vec(drawn_start(), 1..=8),
    ) {
        // The test makes the drawn starts one after the other, and holds the
        // units after each start against the units before it.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, data);
        let mut keys: Vec<WorkUnitKey> = Vec::new();
        let mut histories: BTreeMap<WorkUnitKey, UnitHistory> = BTreeMap::new();
        let mut artifacts: BTreeMap<WorkUnitKey, String> = BTreeMap::new();

        for (i, s) in starts.iter().enumerate() {
            // A round makes up to three calls: a step, the start and the start once
            // more. They have the places `3 * i`, `3 * i + 1` and `3 * i + 2`, so
            // each call of the test has a time and a folder of its own.
            //
            // A unit without a run is made, where one is drawn.
            if let Some(holder) = s.holder_of_posted {
                let u = rt.block_on(make_posted_unit(&store, s.repository, holder));
                histories.entry(u.clone()).or_default().note_post(holder);
                keys.push(u);
            }
            // A session calls the step after `list`, where that is drawn. It need
            // not hold the unit. A unit that is past `list` is left out, because
            // the call would be a repeat there, which writes no event.
            let is_at_list = |unit: &WorkUnit| {
                let run = unit.unfinished_run(TestStage::NAME);
                run.and_then(|r| r.current_step.as_ref()).is_some_and(|c| c.step == "list")
            };
            let at_list: Vec<_> = read_models_of(&rt, &store, &keys)
                .into_iter()
                .filter(|(_, unit)| is_at_list(unit))
                .map(|(u, _)| u)
                .collect();
            if let Some((session, at)) = s.step_before.filter(|_| !at_list.is_empty()) {
                let u = at.get(&at_list);
                let c = StageCall {
                    main_worktree: worktree_path_of(&format!("/src/{}", repository_of(u))),
                    ..a_step_call(session, Some(u.number), "ask", &[("work-item", "a")])
                };
                let c = with_own_origin(c, 3 * i);
                histories.get_mut(u).unwrap().note_step(&c);
                let answer = rt.block_on(DrawnStage::Test.serve(&store, c));
                prop_assert!(answer.is_ok(), "{answer:?}");
            }
            let of_repository: Vec<_> =
                keys.iter().filter(|u| u.repository_folder_name == folder_name_of(s.repository)).collect();
            let number = match s.named {
                NamedUnit::None => None,
                NamedUnit::Earlier(_) if of_repository.is_empty() => None,
                NamedUnit::Earlier(at) => Some(at.get(&of_repository).number),
                NamedUnit::Unknown => Some(999),
            };
            let named = number.map(|n| key_of(s.repository, n)).filter(|u| keys.contains(u));
            // An artifact of the named unit gets another text, where that is
            // drawn.
            if let Some(u) = named.as_ref().filter(|_| s.edits_artifact) {
                write_brief(data, u, &format!("text {i}"));
                artifacts.insert(u.clone(), format!("text {i}"));
            }
            let mut before = read_models_of(&rt, &store, &keys);
            let lines_before = named.as_ref().map_or(0, |u| log_lines(data, u).len());

            // What the test did before in the named unit says whether the start
            // gets a step. The start is built twice, because the call consumes one
            // and the checks below compare with the other.
            let build_start = || {
                let c = s.stage.start_with(s.repository, s.session, number, s.sent);
                with_own_origin(c, 3 * i + 1)
            };
            let start = build_start();
            let answer = rt.block_on(s.stage.serve(&store, build_start()));
            let history = named.as_ref().and_then(|u| histories.get(u));
            let refusal = expected_refusal(s, number, history);

            // A start without a step leaves every unit as it was.
            let is_unknown = number.is_some() && named.is_none();
            if is_unknown || refusal.is_some() {
                match (answer, refusal) {
                    (Err(StageCallError::Refused { text }), Some(expected)) => {
                        prop_assert_eq!(text, expected);
                    }
                    (Err(StageCallError::Turn(TurnError::FindWorkUnit(FindWorkUnitError::UnknownWorkUnit { work_unit }))), None) => {
                        prop_assert_eq!(work_unit, key_of(s.repository, 999));
                    }
                    (answer, _) => prop_assert!(false, "{answer:?}"),
                }
                prop_assert_eq!(read_models_of(&rt, &store, &keys), before);
                continue;
            }

            // A start with a step changes the called unit.
            let u = named.clone().unwrap_or_else(|| {
                let highest = of_repository.iter().map(|u| u.number).max().unwrap_or(0);
                key_of(s.repository, highest + 1)
            });
            // The text has a notice exactly where another session held the unit
            // last, also where that one let go of it. The notice and the reported
            // changes depend on the unit from before the start, so both are checked
            // before `histories` gets the start.
            let earlier_holder = history
                .and_then(|h| h.last_holder.as_ref())
                .filter(|h| h.session != start.session.key());
            let printed = s.stage.printed_after(data, &u, s.sent, earlier_holder);
            // Only a step without a command finishes a unit. The first step of the
            // test stage has commands, and the one step of the other two stages
            // has none.
            let is_done = history.is_some_and(|h| matches!(h.given, Some(GivenStatuses::AllDone)));
            let finishes = is_done && s.stage != DrawnStage::Test;
            // The answer names what changed about the called unit and about each
            // other unit that the session held, in the order of their keys. A start
            // by the session that holds the unit, with an unfinished run of the
            // stage, can change nothing. The unit then has no entry.
            let session = start.session.key();
            let called_changes = changes_of_called_unit(history, s.stage, &session, finishes);
            let changes: BTreeMap<_, _> = histories
                .iter()
                .filter(|(other, h)| **other != u && h.is_held_by(&session))
                .map(|(other, h)| (other.clone(), changes_of_left_unit(h)))
                .chain(std::iter::once((u.clone(), called_changes)))
                .collect();
            let expected = StepResponse {
                text: printed,
                work_unit_changes: changes
                    .into_iter()
                    .filter(|(_, changes)| !changes.is_empty())
                    .map(|(work_unit, changes)| WorkUnitChanges { work_unit, changes })
                    .collect(),
            };
            prop_assert_eq!(answer.unwrap(), expected);
            check_origin(&log_lines(data, &u)[lines_before..], &start)?;
            if named.is_none() {
                keys.push(u.clone());
            }
            let mut after = read_models_of(&rt, &store, &keys);
            let called = after.remove(&u).unwrap();
            check_called_unit(s, before.remove(&u).as_ref(), &called, artifacts.get(&u), finishes)?;
            histories.entry(u.clone()).or_default().note_start(&start, s.stage.name(), s.stage.first_step());
            prop_assert_eq!(&called.last_holder, &histories[&u].last_holder);
            // The start also changes the units that the session held before,
            // and leaves every other one as it was.
            for (_, h) in histories.iter_mut().filter(|(other, _)| **other != u) {
                h.note_start_elsewhere(&start);
            }
            let expected: BTreeMap<_, _> = before
                .into_iter()
                .map(|(u, b)| {
                    let left = after_leaving(b, &histories[&u], s.session);
                    (u, left)
                })
                .collect();
            prop_assert_eq!(after, expected);

            // The history of the unit notes what the start did in it.
            let h = histories.entry(u.clone()).or_default();
            // A unit of `setup` comes here once, because its later starts are
            // refused above. So this never takes the mark back.
            h.is_of_setup = !h.has_run && s.stage == DrawnStage::Setup;
            h.has_run = true;
            if finishes {
                h.lifecycle_state = WorkUnitLifecycleState::Finished;
                h.unfinished_runs.clear();
            }
            // Made once more, the start has no notice, because its session holds
            // the unit by now, and it changes no state. A finished unit and one of
            // `setup` refuse it.
            if s.is_repeated && !finishes && !h.is_of_setup {
                let again = s.stage.start_with(s.repository, s.session, Some(u.number), s.sent);
                let again = with_own_origin(again, 3 * i + 2);
                h.note_start(&again, s.stage.name(), s.stage.first_step());
                let answer = rt.block_on(s.stage.serve(&store, again));
                let printed = s.stage.printed(data, &u, s.sent);
                prop_assert_eq!(answer.unwrap(), answer_without_changes(&printed));
            }
            // Where a start of the test stage made the unit, the unit also gets
            // the drawn statuses. A unit of `setup` gets no statuses, because
            // they matter only to a later start.
            if named.is_none() && s.stage == DrawnStage::Test {
                rt.block_on(give_statuses(&store, &u, s.given));
                h.given = Some(s.given);
            }
        }

        // After the last start, a restart finds every unit as it was.
        let before = read_models_of(&rt, &store, &keys);
        rt.block_on(join_all_tasks(store.close()));
        let (store, _panic_notices) = started(&rt, data);
        prop_assert_eq!(read_models_of(&rt, &store, &keys), before);
        rt.block_on(join_all_tasks(store.close()));
    }
}

/// Returns the bytes of each file below `folder`, by its path.
pub(crate) fn files_below(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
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

/// Returns the lines that the log at `path` has and `before` lacks, each with
/// `path` beside it. `before` is what `files_below` returned at an earlier time.
pub(crate) fn lines_added(
    path: &Path,
    before: &BTreeMap<PathBuf, Vec<u8>>,
) -> Vec<(PathBuf, String)> {
    let log = fs::read_to_string(path).unwrap();
    log[before[path].len()..]
        .split_inclusive('\n')
        .map(|l| (path.to_owned(), l.to_owned()))
        .collect()
}

/// Returns the kind of the event of each line of `added`.
pub(crate) fn kinds_of(added: &[(PathBuf, String)]) -> Vec<String> {
    added
        .iter()
        .map(|(_, l)| {
            let line: serde_json::Value = serde_json::from_str(l).unwrap();
            line["kind"].as_str().unwrap().to_owned()
        })
        .collect()
}

/// Makes a data folder as a crash leaves it. It holds `before`, the files that the
/// data folder `data` had before a call. The lines `kept` stand at the end of their
/// logs, as the ones that the call wrote before the crash.
pub(crate) fn make_crashed_data_folder(
    data: &Path,
    before: &BTreeMap<PathBuf, Vec<u8>>,
    kept: &[(PathBuf, String)],
) -> TempDir {
    let mut files = before.clone();
    for (path, line) in kept {
        files.get_mut(path).unwrap().extend(line.as_bytes());
    }
    let cut = TempDir::new().unwrap();
    for (path, bytes) in files {
        let path = cut.path().join(path.strip_prefix(data).unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    cut
}

/// Makes three units of `feed`. Unit 1 has a seeded brief, so it waits for the
/// plan, and the session `x` holds it. Unit 2 is finished. Unit 3 waits for the
/// build until the checks of its work item pass, and for the retrospective from
/// then on, and `y` holds it.
async fn make_waiting_units(store: &Arc<EventStore>) {
    let start = async |session: &str, number| {
        DrawnStage::Test
            .start(store, "feed", session, number)
            .await
            .unwrap();
    };
    start("x", None).await;
    give_statuses(store, &key_of("feed", 1), GivenStatuses::Brief).await;
    start("x", None).await;
    store
        .append_to_work_unit_log(
            &key_of("feed", 2),
            WorkUnitFinished {},
            origin_at_a_fixed_time(),
            Vec::new(),
        )
        .await
        .unwrap();
    // The start that made unit 2 let go of unit 1, so `x` takes it again.
    start("x", Some(1)).await;
    start("y", None).await;
    give_statuses(store, &key_of("feed", 3), GivenStatuses::Reviewed).await;
}

/// Makes the units 4 to 9 of `feed`. A session of its own holds each, and every
/// call of a step there gets no step until a `start` repairs the run, where one
/// can. The run of unit 4 ended when
/// another stage started there. The one of unit 5 was cut short before its first
/// step. Unit 6 is at a step that the stage does not have, and unit 7 at one
/// with a value that does not read back. Unit 8 is finished, and its step does
/// not read back. Unit 9 is at a step whose call lacks an option that the step
/// requires.
async fn make_units_without_a_step(store: &Arc<EventStore>) {
    let start = async |s: DrawnStage, session: &str, number| {
        s.start(store, "feed", session, number).await.unwrap();
    };
    let to_a_step_of_no_stage = |s: StepInvoked| StepInvoked {
        step: "gone".to_owned(),
        ..s
    };
    start(DrawnStage::Test, "s4", None).await;
    start(DrawnStage::Later, "s4", Some(4)).await;

    let u = make_posted_unit(store, "feed", "s5").await;
    let run_started = RunStarted {
        stage: TestStage::NAME.to_owned(),
        worktree: resolved_path_of(WORKTREE),
        deferred_start: None,
    };
    store
        .append_to_work_unit_log(&u, run_started, origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();

    start(DrawnStage::Test, "s6", None).await;
    append_changed_step(store, &key_of("feed", 6), to_a_step_of_no_stage).await;
    start(DrawnStage::Test, "s7", None).await;
    // The value of `choices` is a list of pairs, as `a=first`, and `a` is none.
    append_changed_step(store, &key_of("feed", 7), |s| StepInvoked {
        run_values: BTreeMap::from([("choices".to_owned(), "a".to_owned())]),
        ..s
    })
    .await;
    start(DrawnStage::Test, "s8", None).await;
    append_changed_step(store, &key_of("feed", 8), to_a_step_of_no_stage).await;
    let u = key_of("feed", 8);
    store
        .append_to_work_unit_log(
            &u,
            WorkUnitFinished {},
            origin_at_a_fixed_time(),
            Vec::new(),
        )
        .await
        .unwrap();
    start(DrawnStage::Test, "s9", None).await;
    append_changed_step(store, &key_of("feed", 9), |s| StepInvoked {
        step: "ask".to_owned(),
        call: RecordedCall {
            target: "ask".to_owned(),
            options: BTreeMap::new(),
        },
        ..s
    })
    .await;
}

/// Makes unit 10 of `feed`, which is finished and has two runs of the test
/// stage. The start of the first one gave a selection, and that of the second
/// one gave none.
async fn make_finished_unit_with_two_runs(store: &Arc<EventStore>) {
    let start = async |s: DrawnStage, number, sent| {
        s.start_sending(store, "feed", "s10", number, sent)
            .await
            .unwrap();
    };
    // The start of another stage ends the first run, so the next start of the
    // test stage starts a second one.
    start(DrawnStage::Test, None, Sent::More).await;
    start(DrawnStage::Later, Some(10), Sent::Least).await;
    start(DrawnStage::Test, Some(10), Sent::Least).await;
    // The step that the last start prints has no command, so with the work done
    // that start finishes the unit.
    give_statuses(store, &key_of("feed", 10), GivenStatuses::AllDone).await;
    start(DrawnStage::Later, Some(10), Sent::Least).await;
}

/// Makes the unit `number` of `feed`, which is the next one, by the session
/// `session`. Its run of the test stage is at `handover`, and its work is done.
async fn make_done_unit_at_handover(store: &Arc<EventStore>, number: u32, session: &str) {
    DrawnStage::Test
        .start(store, "feed", session, None)
        .await
        .unwrap();
    let u = key_of("feed", number);
    append_changed_step(store, &u, |s| StepInvoked {
        step: "handover".to_owned(),
        call: RecordedCall {
            target: "handover".to_owned(),
            options: BTreeMap::new(),
        },
        ..s
    })
    .await;
    give_statuses(store, &u, GivenStatuses::AllDone).await;
}

/// Makes unit 11 of `feed`, which is finished and whose run of the test stage
/// ended at `handover`.
async fn make_finished_unit_after_handover(store: &Arc<EventStore>) {
    make_done_unit_at_handover(store, 11, "s11").await;
    // The start of another stage finishes the unit, because its step has no
    // command and the work is done.
    DrawnStage::Later
        .start(store, "feed", "s11", Some(11))
        .await
        .unwrap();
}

/// Makes unit 12 of `feed`, which is archived, although its work is done and its
/// run of the test stage is at `handover`. A correction leaves such a unit where
/// it completes the work of an archived one.
async fn make_archived_unit_at_handover(store: &Arc<EventStore>) {
    make_done_unit_at_handover(store, 12, "s12").await;
    store
        .append_to_work_unit_log(
            &key_of("feed", 12),
            WorkUnitArchived {},
            origin_at_a_fixed_time(),
            Vec::new(),
        )
        .await
        .unwrap();
}

/// One call of the test stage that gets no step, with its name and the text
/// that it gets.
type RefusedCall = (&'static str, StageCall, String);

/// Returns the calls of a step that are refused. One row is a `start` with a
/// wrong option instead, in a unit with an unfinished run, because its refusal
/// also lists the commands of that run. The units are those of
/// `make_waiting_units`, `make_units_without_a_step`,
/// `make_finished_unit_after_handover` and `make_archived_unit_at_handover`.
fn refused_step_calls() -> Vec<RefusedCall> {
    let no_unfinished_run = |number| {
        let text = render_text(&NoUnfinishedRunTemplate {
            stage: "test",
            work_unit_number: number,
        });
        format!("{text}\n")
    };
    // The run of unit 1 is at `List`, so an error shows its commands.
    let run_values = Sent::Least.run_values(DrawnStage::Test);
    let cx = StepContext {
        repo_state: None,
        settings: &setup_settings_given(),
        state: &parse_run_state::<TestStage>(&run_values, &BTreeMap::new()).unwrap(),
        capabilities: &BTreeSet::new(),
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        work_unit: None,
        deferred_start: None,
    };
    let next_commands = step_content::<TestStage>(TestStep::List, &cx).next_commands;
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
            "a start with an unknown option, in a unit with an unfinished run",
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
        (
            "the last call again, of a run that handed over a unit which is finished by now",
            a_step_call("s11", Some(11), "handover", &[]),
            refused_in_finished(11),
        ),
        (
            "the last call again, of a run at handover in an archived unit whose work is done",
            a_step_call("s12", Some(12), "handover", &[]),
            render_text(&NoNextStageTemplate {
                work_unit_number: 12,
            }) + "\n",
        ),
    ]
}

/// Checks the calls in the units 6, 7 and 9 of `make_units_without_a_step`, whose
/// runs are at a step that does not read back. Such a call writes nothing, and
/// after the `start` that its text names, the run goes on.
fn check_unreadable_runs(rt: &Runtime, store: &Arc<EventStore>, data: &Path) {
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
        let answer = rt.block_on(call_stage::<TestStage>(store, c));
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

        // The command in the text names only the unit. The test stage refuses a
        // start without a work item, so the start here has one.
        for (target, options) in [
            ("start", WORK_ITEM_A_OPTIONS),
            ("ask", &[("work-item", "a")]),
        ] {
            let c = a_step_call(session, Some(number), target, options);
            let answer = rt.block_on(call_stage::<TestStage>(store, c));
            assert!(answer.is_ok(), "{name}, {target}: {answer:?}");
        }
    }
}

/// Returns the text with which the test stage refuses a unit that has no work
/// item for it and waits for the stage `s`.
fn refused_waiting_for(s: WorkflowStage) -> String {
    let cx = StepContext {
        repo_state: None,
        settings: &setup_settings_given(),
        state: &RunState::default(),
        capabilities: &BTreeSet::new(),
        subagent_wait_method: &SubagentWaitMethod::WakeOnEnd,
        // The refusal names the stage and not the number.
        work_unit: Some(StepContextWorkUnit {
            number: 1,
            current_stage: Some(s),
        }),
        deferred_start: None,
    };
    let no_work_item = render_text(&NoWorkItemTemplate);
    let current_stage = format_current_stage(&cx).unwrap();
    format!("{no_work_item}\n\n{current_stage}\n")
}

/// Returns the starts that get no step. One that names a unit names a unit of
/// `make_waiting_units` or of `make_units_without_a_step`.
fn refused_starts() -> Vec<RefusedCall> {
    let not_built = render_text(&StepNotBuiltTemplate {
        stage: "setup",
        step: "not-built",
    });
    let unknown_option = CallError::UnknownOption {
        target: "start",
        option: "nothing".to_owned(),
        value: "v".to_owned(),
    };
    vec![
        (
            "a start without a work item, in a repository that katai has not seen",
            a_start("unseen", "x", None, &[]),
            // The call has no unit, so the text names no stage.
            format!("{}\n", render_text(&NoWorkItemTemplate)),
        ),
        (
            "a unit that the stage refuses",
            a_start("feed", "x", Some(1), &[]),
            refused_waiting_for(WorkflowStage::Plan),
        ),
        (
            "a unit that the stage refuses, with a check that did not pass",
            StageCall {
                repo_state: Some(state_with_checks_of_a(ChecksState::Failed)),
                ..a_start("feed", "y", Some(3), &[])
            },
            refused_waiting_for(WorkflowStage::Build),
        ),
        (
            "a unit that the stage refuses, whose checks passed",
            StageCall {
                repo_state: Some(state_with_checks_of_a(ChecksState::Passed)),
                ..a_start("feed", "y", Some(3), &[])
            },
            refused_waiting_for(WorkflowStage::Retrospective),
        ),
        (
            "a finished unit",
            a_start("feed", "x", Some(2), WORK_ITEM_A_OPTIONS),
            refused_in_finished(2),
        ),
        (
            "an option that `start` does not take",
            a_start("feed", "x", None, &[("nothing", "v")]),
            format_call_error::<TestStage>(&unknown_option, &[], None),
        ),
        // The starts below lack a setting that is settled at `setup`. The stage
        // `Setup` starts at the step whose name the default branch has.
        (
            "a setting is missing, and the first step of `setup` is not built",
            StageCall {
                settings: settings_with(false, true),
                repo_state: Some(build_repository_state("not-built")),
                ..a_start("feed", "x", Some(1), WORK_ITEM_A_OPTIONS)
            },
            format!("{not_built}\n"),
        ),
        (
            "a setting is missing, in a unit that the stage refuses and where another stage runs",
            StageCall {
                settings: settings_with(false, true),
                ..a_start("feed", "s4", Some(4), &[])
            },
            // The unit has no brief and no run of the seed, so it waits for no
            // stage that the text could name.
            format!("{}\n", render_text(&NoWorkItemTemplate)),
        ),
        (
            "a setting is missing, and `start` does not take the option",
            StageCall {
                settings: settings_with(false, true),
                ..a_start("feed", "x", None, &[("nothing", "v")])
            },
            format_call_error::<TestStage>(&unknown_option, &[], None),
        ),
    ]
}

#[test]
fn a_call_that_records_no_step_writes_nothing_on_disk() {
    // A panic, an artifact with a wrong name and a run that does not read back
    // give no text, and a repeat of a step other than `handover` in a finished
    // unit gives a step, so they follow the table. Each calling session holds a
    // unit, so a refused call that let go of it would change the data folder and
    // fail the test.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);
    rt.block_on(make_waiting_units(&store));
    rt.block_on(make_units_without_a_step(&store));
    rt.block_on(make_finished_unit_with_two_runs(&store));
    rt.block_on(make_finished_unit_after_handover(&store));
    rt.block_on(make_archived_unit_at_handover(&store));

    let before = files_below(data);
    for (name, c, expected) in refused_starts().into_iter().chain(refused_step_calls()) {
        let answer = rt.block_on(call_stage::<TestStage>(&store, c));
        let Err(StageCallError::Refused { text }) = answer else {
            panic!("{name}: {answer:?}");
        };
        assert_eq!(text, expected, "{name}");
        assert_eq!(files_below(data), before, "{name}");
    }

    // A finished unit still gives the last step of the stage's last run. Only
    // `handover` is refused there, which the table covers, because a finished unit
    // waits for no stage that its text could name. Unit 10 has two runs of the
    // test stage, and the `start` of each was answered with the step `list`. This call of
    // `list` has the options of the second `start`, which are the work item and nothing
    // else, so it repeats the second run. The first `start` had more options.
    let answer = rt.block_on(call_stage::<TestStage>(
        &store,
        a_step_call("s10", Some(10), "list", WORK_ITEM_A_OPTIONS),
    ));
    let expected = DrawnStage::Test.printed(data, &key_of("feed", 10), Sent::Least);
    let expected = answer_without_changes(&expected);
    assert_eq!(answer.unwrap(), expected, "a repeat in a finished unit");
    assert_eq!(files_below(data), before, "a repeat in a finished unit");

    // A defect of the stage panics in the caller. Here `Setup` starts at a step
    // that its list of steps lacks.
    let defective = StageCall {
        repo_state: Some(build_repository_state("unlisted")),
        ..a_start("feed", "x", None, &[])
    };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        rt.block_on(call_stage::<Setup>(&store, defective))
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
        for (target, options) in [
            ("start", WORK_ITEM_A_OPTIONS),
            ("ask", &[("work-item", "a")]),
        ] {
            let c = a_step_call("y", Some(1), target, options);
            let answer = rt.block_on(call_stage::<TestStage>(&store, c));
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
    check_unreadable_runs(&rt, &store, data);

    // A call still gets its turn after the panic and the errors.
    rt.block_on(DrawnStage::Test.start(&store, "feed", "x", None))
        .unwrap();
    rt.block_on(join_all_tasks(store.close()));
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
pub(crate) fn commands_in(text: &str) -> Vec<String> {
    next_section(text)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("- ")?.split_once(": `"))
        .map(|(_, c)| c.strip_suffix('`').unwrap().to_owned())
        .collect()
}

/// Returns the changes that a call has to report where it writes the last
/// `event_count` events of a finish. A finish writes two events: the unit is
/// finished, and then its run of the test stage has ended.
fn changes_of_finish(event_count: usize) -> Vec<WorkUnitChange> {
    let finished = WorkUnitChange::LifecycleState {
        old_value: WorkUnitLifecycleState::InFlight,
        new_value: WorkUnitLifecycleState::Finished,
    };
    // The answer names the end of the run first, although its event is written
    // last. So a call that writes only the last event reports the first of the two.
    [run_ended(TestStage::NAME), finished]
        .into_iter()
        .take(event_count)
        .collect()
}

/// A run of the test stage in unit 1 of `feed`, as the session `x` sees it.
struct WalkedRun<'a> {
    rt: &'a Runtime,
    data: &'a Path,
    store: Arc<EventStore>,
    work_items: &'a [&'a str],
    /// Whether the unit has a seeded brief before the walk, so that it waits for
    /// a stage and `Report` leads to `Handover`.
    is_seeded: bool,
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
    /// Whether a call of `Report` gave the unit its statuses.
    has_reported: bool,
}

impl WalkedRun<'_> {
    /// Sends `c`, for which nothing was read of the repository.
    fn call(&self, c: &RecordedCall) -> Result<StepResponse, StageCallError> {
        self.call_with(c, None)
    }

    fn call_with(
        &self,
        c: &RecordedCall,
        repo_state: Option<RepositoryState>,
    ) -> Result<StepResponse, StageCallError> {
        let settings = if self.has_order {
            setup_settings_given().merge(milestone_order_given())
        } else {
            setup_settings_given()
        };
        self.rt.block_on(call_stage::<TestStage>(
            &self.store,
            StageCall {
                target: c.target.clone(),
                options: c.options.clone().into_iter().collect(),
                repo_state,
                settings,
                ..a_start("feed", "x", Some(1), &[])
            },
        ))
    }

    /// Returns the step that the run is at, as its event holds it.
    fn recorded_step(&self) -> StepInvoked {
        let u = key_of("feed", 1);
        self.rt.block_on(last_step_event(&self.store, &u))
    }

    fn restart(&mut self) {
        self.rt.block_on(join_all_tasks(self.store.close()));
        self.store = started(self.rt, self.data).0;
    }

    /// Returns the changes that the first call of `Report` has to report. In a
    /// seeded unit it approves the work items and the unit goes on, and else it
    /// gives every status of finished work and so finishes the unit.
    fn changes_of_report(&self) -> Vec<WorkUnitChange> {
        let brief = WorkUnitChange::BriefStatus {
            old_value: self.is_seeded.then_some(BriefStatus::Seeded),
            new_value: BriefStatus::Planned,
        };
        let status = if self.is_seeded {
            WorkItemStatus::Approved
        } else {
            WorkItemStatus::Merged
        };
        // The `start` recorded the work items in its run alone, and `Report` gives
        // them to the unit.
        let work_items = self.work_items.iter().flat_map(|w| {
            let work_item = Slug::parse(w).unwrap();
            [
                WorkUnitChange::WorkItemAdded {
                    work_item: work_item.clone(),
                },
                WorkUnitChange::WorkItemStatus {
                    work_item,
                    old_value: None,
                    new_value: Some(status),
                },
            ]
        });
        if self.is_seeded {
            return std::iter::once(brief).chain(work_items).collect();
        }
        let lessons = WorkUnitChange::LessonsStatus {
            old_value: None,
            new_value: LessonsStatus::Recorded,
        };
        [brief, lessons]
            .into_iter()
            .chain(work_items)
            .chain(changes_of_finish(2))
            .collect()
    }

    /// Sends the printed command `c`, which leads to a step that is built, and
    /// checks the text, the reported changes and the event.
    fn take(&mut self, c: &RecordedCall) -> Result<(), TestCaseError> {
        // The event in the log and the fields of `self` say where the run was, so
        // whether the call is a repeat is worked out before the call changes them.

        // Only `Ask` has a command to itself, which it prints where the order of
        // the milestones is missing. Where the order is recorded by now, its call
        // is the call back that gets the step's own text. Else it is a repeat
        // where the call that led to `Ask` had the same options.
        let is_call_back = c.target == self.step && self.has_order;
        let is_repeat = c.target == self.step && !is_call_back && *c == self.recorded_step().call;

        // The call is sent, and the lines that it writes are counted. The call
        // back brings a repository state, although a command would read none for
        // `Ask`. Its event has to hold that state, as the event of a new step
        // does.
        let repo_state = is_call_back.then(|| state_with_checks_of_a(ChecksState::Passed));
        let u = key_of("feed", 1);
        let lines = log_lines(self.data, &u).len();
        let answer = self.call_with(c, repo_state.clone()).unwrap();
        self.text = answer.text;
        // Only the first `Report` changes a state of the unit. A later one, after
        // a new `start`, gives the same statuses again.
        let mut changes = Vec::new();
        if c.target == "report" && !self.has_reported {
            self.has_reported = true;
            changes.push(WorkUnitChanges {
                work_unit: u.clone(),
                changes: self.changes_of_report(),
            });
        }
        prop_assert_eq!(answer.work_unit_changes, changes);
        let new_lines = &log_lines(self.data, &u)[lines..];
        check_origin(new_lines, &a_start("feed", "x", Some(1), &[]))?;
        // `Report` also finishes the unit and ends the run, where the unit waits
        // for no stage.
        let expected = match (is_repeat, c.target.as_str()) {
            (true, _) => 0,
            (false, "report") if !self.is_seeded => 3,
            (false, _) => 1,
        };
        prop_assert_eq!(new_lines.len(), expected);

        // The step that the run is at after the call and the choices so far are
        // noted. A printed command already leads past the steps that the run
        // skips, so its target is the step that the run gets.
        let is_start = c.target == "start";
        if is_start {
            self.choices.clear();
        } else if let Some(choice) = c.options.get("choice") {
            let work_item = c.options["work-item"].clone();
            self.choices.insert(work_item, choice.clone());
        }
        self.step = if is_start { "list" } else { &c.target }.to_owned();

        // The text is that of the step. The frame stands above the title at a
        // `start` alone.
        let step = step_named::<TestStage>(&self.step).unwrap();
        let title = format!("# test: {}\n", TestStage::step_definition(step).title);
        prop_assert!(self.text.contains(&title), "{}", self.text);
        prop_assert_eq!(self.text.starts_with(&title), !is_start);

        // Where the call is no repeat, the event of the step is held against the
        // call and the noted choices.
        if !is_repeat {
            let recorded = self.recorded_step();
            prop_assert_eq!(&recorded.step, &self.step);
            prop_assert_eq!(&recorded.call, c);
            prop_assert_eq!(recorded.with_frame, is_start);
            prop_assert_eq!(&recorded.repo_state, &repo_state);
            // The text on the missing setting has the only command to itself, so
            // an event without one belongs to the step's own text.
            let asks_for_setting = self.step == "ask" && !self.has_order;
            prop_assert_eq!(!recorded.commands_to_itself.is_empty(), asks_for_setting);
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
            let unit = self.rt.block_on(self.store.find_work_unit(&u)).unwrap();
            check_artifacts(&unit, self.brief.as_ref())?;
        }
        Ok(())
    }

    /// Sends calls of the run's step that disagree with the call that led there,
    /// one with another work item and one without each option that the call can
    /// leave out. A changed call that the step printed as a command is left out,
    /// because the run answers it. Each other one is refused with the commands of
    /// the run.
    fn check_disagreeing_calls(&self) -> Result<(), TestCaseError> {
        let recorded = self.recorded_step();
        // Three kinds of a step have no call to change here. A `start` led to
        // the first step, and it is no call of the step itself. The call of
        // `Handover` has no option. A `Report` in a unit that waits for no stage
        // finishes the unit, and the end of the walk checks what that unit
        // answers.
        match recorded.call.target.as_str() {
            "start" | "handover" => return Ok(()),
            "report" if !self.is_seeded => return Ok(()),
            _ => {}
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

    /// Checks the end of a walk in a seeded unit, which is at `Handover`.
    fn check_handed_over(&self) -> Result<(), TestCaseError> {
        prop_assert_eq!(&self.step, "handover");
        // The unit waited for the plan until `Report` gave it its statuses, and
        // waits for the build since then.
        let start = "`katai step build start --work-unit 1`";
        prop_assert!(self.text.contains(start), "{}", self.text);
        prop_assert!(!self.text.contains("`plan`"), "{}", self.text);

        // The call run again prints the same text and writes nothing.
        let before = files_below(self.data);
        let handover = self.recorded_step().call;
        prop_assert_eq!(
            self.call(&handover).unwrap(),
            answer_without_changes(&self.text)
        );
        prop_assert_eq!(files_below(self.data), before);

        // The run stays unfinished until the next stage starts.
        let u = key_of("feed", 1);
        let unit = self.rt.block_on(self.store.find_work_unit(&u)).unwrap();
        prop_assert_eq!(unit.lifecycle_state, WorkUnitLifecycleState::InFlight);
        prop_assert_eq!(unit.unfinished_runs().count(), 1);
        self.check_statuses(&unit, WorkItemStatus::Approved, None)
    }

    /// Checks that `unit` has a planned brief, each work item of the walk with
    /// the status `status`, and `lessons` as the status of its lessons.
    fn check_statuses(
        &self,
        unit: &WorkUnit,
        status: WorkItemStatus,
        lessons: Option<LessonsStatus>,
    ) -> Result<(), TestCaseError> {
        let unit = unit.summary();
        let actual: Vec<_> = unit
            .work_items
            .iter()
            .map(|w| (w.slug.as_str(), w.status))
            .collect();
        let expected: Vec<_> = self.work_items.iter().map(|w| (*w, Some(status))).collect();
        prop_assert_eq!(actual, expected);
        prop_assert_eq!(unit.brief_status, Some(BriefStatus::Planned));
        prop_assert_eq!(unit.lessons_status, lessons);
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_run_goes_on_by_its_printed_commands_and_repeats_a_lost_answer_on_disk(
        work_item_count in 1..=3usize,
        is_seeded in any::<bool>(),
        has_order in any::<bool>(),
        turns in prop::collection::vec(drawn_turn(), 0..=10),
        cut_line_count in 0..=2usize,
    ) {
        // The session reads each command from the text that it got last. The
        // drawn turns go anywhere, and the turns after them lead to the last
        // step.
        let work_items = &["a", "b", "c"][..work_item_count];
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, data);

        // A start makes the unit, and the walk starts again in it, because the
        // calls of the walk name the unit.
        rt.block_on(DrawnStage::Test.start(&store, "feed", "x", None)).unwrap();
        if is_seeded {
            rt.block_on(give_statuses(&store, &key_of("feed", 1), GivenStatuses::Brief));
        }
        let mut run = WalkedRun {
            rt: &rt,
            data,
            store,
            work_items,
            is_seeded,
            has_order,
            text: String::new(),
            step: "list".to_owned(),
            choices: BTreeMap::new(),
            brief: None,
            has_reported: false,
        };
        let options = BTreeMap::from([("work-items".to_owned(), work_items.join(","))]);
        run.take(&RecordedCall { target: "start".to_owned(), options: options.clone() })?;
        // A call of the first step with the options of the start repeats the
        // start's text, with the frame, and writes nothing.
        let before = files_below(data);
        let list = RecordedCall { target: "list".to_owned(), options };
        prop_assert_eq!(run.call(&list).unwrap(), answer_without_changes(&run.text));
        prop_assert_eq!(files_below(data), before);

        // The last step is `Handover` in a seeded unit, which waits for a stage, and
        // else `Report`. Each work item takes at most five turns on the way to
        // `Report`, and one more turn leads to `Handover`.
        for i in 0..=turns.len() + 5 * work_item_count + 1 {
            // Each turn picks a printed command. After the drawn turns that is the
            // last one at `Reply`, where the owner approves, and the first one at
            // every other step.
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
            let c = RecordedCall { target, options: options.into_iter().collect() };
            // The step `Inspect` is not built, so a call of it is refused and
            // writes nothing.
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

            // Before the call, the brief gets another text where that is drawn.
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

            // Where the answer is lost, the same call is sent again, also after a
            // restart, and gets the same text. A `start` is not run again, because
            // it writes its step each time.
            let fate = turn.map_or(AnswerFate::Arrives, |t| t.answer);
            if fate != AnswerFate::Arrives && c.target != "start" {
                if fate == AnswerFate::LostInRestart {
                    run.restart();
                }
                let before = files_below(data);
                prop_assert_eq!(run.call(&c).unwrap(), answer_without_changes(&run.text));
                prop_assert_eq!(files_below(data), before);
            }

            run.check_disagreeing_calls()?;
        }

        if is_seeded {
            run.check_handed_over()?;
            rt.block_on(join_all_tasks(run.store.close()));
            return Ok(());
        }

        // The server is stopped, and the drawn number of lines is cut off the
        // log, as a crash after the step or after the finish leaves it.
        prop_assert_eq!(&run.step, "report");
        let u = key_of("feed", 1);
        let last_call = run.recorded_step().call;
        rt.block_on(join_all_tasks(run.store.close()));
        let lines = log_lines(data, &u);
        let kept = lines[..lines.len() - cut_line_count].join("\n");
        fs::write(work_unit_log_path(data, &u), kept + "\n").unwrap();
        // The last call run again gives the same text and writes the lines that
        // are missing. It reports only what these lines change.
        run.store = started(&rt, data).0;
        let answer = run.call(&last_call).unwrap();
        prop_assert_eq!(&answer.text, &run.text);
        let reported: Vec<_> = answer.work_unit_changes.into_iter().flat_map(|c| c.changes).collect();
        prop_assert_eq!(reported, changes_of_finish(cut_line_count));
        let kinds: Vec<_> = log_lines(data, &u)[lines.len() - 3..]
            .iter()
            .map(|l| {
                let line: serde_json::Value = serde_json::from_str(l).unwrap();
                line["kind"].as_str().unwrap().to_owned()
            })
            .collect();
        prop_assert_eq!(kinds, ["step_invoked", "work_unit_finished", "run_ended"]);
        prop_assert_eq!(log_lines(data, &u).len(), lines.len());
        let unit = rt.block_on(run.store.find_work_unit(&u)).unwrap();
        prop_assert_eq!(unit.lifecycle_state, WorkUnitLifecycleState::Finished);
        prop_assert_eq!(unit.unfinished_runs().count(), 0);
        // At `Report` the unit has every status of finished work.
        run.check_statuses(&unit, WorkItemStatus::Merged, Some(LessonsStatus::Recorded))?;

        // Every other call gets the text on the finished unit.
        let before = files_below(data);
        for (name, target, options) in [
            ("another step", "list", vec![]),
            ("an unknown option", "report", vec![("nothing", "v")]),
        ] {
            let c = a_step_call("x", Some(1),target, &options);
            let answer = rt.block_on(call_stage::<TestStage>(&run.store, c));
            prop_assert!(
                matches!(&answer, Err(StageCallError::Refused { text }) if *text == refused_in_finished(1)),
                "{}: {:?}", name, answer
            );
            prop_assert_eq!(&files_below(data), &before, "{}", name);
        }
        rt.block_on(join_all_tasks(run.store.close()));
    }
}

// The repository state of a run

/// Draws the repository state that a call brings, or `None` where it brings
/// none. The checks of `a` passed in it or failed.
fn drawn_state_of_a() -> impl Strategy<Value = Option<RepositoryState>> {
    let checks = prop::sample::select(vec![ChecksState::Passed, ChecksState::Failed]);
    prop::option::of(checks.prop_map(state_with_checks_of_a))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_step_sees_the_latest_recorded_state_and_a_repeat_prints_from_it_on_disk(
        at_start in drawn_state_of_a(),
        at_report in drawn_state_of_a(),
        at_handover in drawn_state_of_a(),
        at_repeat in drawn_state_of_a(),
    ) {
        // The unit has a reviewed work item and lessons that wait, so its checks
        // alone decide whether it waits for the build or the retrospective.
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (store, _panic_notices) = started(&rt, data);
        let u = key_of("feed", 1);
        rt.block_on(DrawnStage::Test.start(&store, "feed", "x", None)).unwrap();
        rt.block_on(give_statuses(&store, &u, GivenStatuses::Reviewed));
        let send = |store: &Arc<EventStore>, c: &RecordedCall, repo_state| {
            let c = StageCall {
                target: c.target.clone(),
                options: c.options.clone().into_iter().collect(),
                repo_state,
                settings: setup_settings_given().merge(milestone_order_given()),
                ..a_start("feed", "x", Some(1), &[])
            };
            rt.block_on(call_stage::<TestStage>(store, c)).unwrap().text
        };
        let recorded_step = |store: &Arc<EventStore>| rt.block_on(last_step_event(store, &u));

        // A command reads the properties of the stage `setup` for a `start` too,
        // because the `start` can lead there. So this one also brings the default
        // branch, which `Setup` names. The test stage does not name it, so the
        // event leaves it out.
        let mut call = RecordedCall {
            target: "start".to_owned(),
            options: owned_options(WORK_ITEM_A_OPTIONS).into_iter().collect(),
        };
        let with_branch = at_start.clone().map(|s| RepositoryState {
            default_branch: build_repository_state("main").default_branch,
            ..s
        });
        let mut text = send(&store, &call, with_branch);
        prop_assert_eq!(&recorded_step(&store).repo_state, &at_start);

        // The printed commands lead to `Handover`, by the owner's approval at
        // `Reply`. Only `Report` and `Handover` are steps for which the test stage
        // reads the repository again, so only their calls bring a state. Each
        // event holds what its own call brought, also where that is nothing.
        while call.target != "handover" {
            let commands = commands_in(&text);
            let command = if call.target == "reply" { commands.last() } else { commands.first() };
            let (target, options) =
                read_command(command.unwrap(), Some(1), &Slug::parse("a").unwrap());
            call = RecordedCall { target, options: options.into_iter().collect() };
            let sent = match call.target.as_str() {
                "report" => at_report.clone(),
                "handover" => at_handover.clone(),
                _ => None,
            };
            text = send(&store, &call, sent.clone());
            prop_assert_eq!(&recorded_step(&store).repo_state, &sent);
        }

        // `Handover` names the next stage by the latest state that was sent.
        let latest = at_handover.or(at_report).or(at_start);
        let next = if latest == Some(state_with_checks_of_a(ChecksState::Passed)) {
            "retrospective"
        } else {
            "build"
        };
        let start = format!("`katai step {next} start --work-unit 1`");
        prop_assert!(text.contains(&start), "{}", text);

        // The repeat prints the same text whatever it brings, also after a
        // restart, and writes nothing.
        let before = files_below(data);
        prop_assert_eq!(&send(&store, &call, at_repeat.clone()), &text);
        prop_assert_eq!(&files_below(data), &before);
        rt.block_on(join_all_tasks(store.close()));
        let store = started(&rt, data).0;
        prop_assert_eq!(&send(&store, &call, at_repeat), &text);
        prop_assert_eq!(&files_below(data), &before);
        rt.block_on(join_all_tasks(store.close()));
    }
}

// The starts that lead to `setup`

/// Returns the start of the test stage by the session `x` in the unit `number`
/// of `feed`, with `settings`, the work item `a` and the option `--selection`
/// where `selection` gives its value.
fn a_test_start(
    number: Option<u32>,
    settings: LayeredSettings,
    selection: Option<&str>,
) -> StageCall {
    let selection = selection.map(|s| ("selection", s));
    let options: Vec<_> = WORK_ITEM_A_OPTIONS
        .iter()
        .copied()
        .chain(selection)
        .collect();
    StageCall {
        settings,
        ..a_start("feed", "x", number, &options)
    }
}

/// Returns the call of `target`, `start` or `only`, of `Setup`, by the session
/// `x` in unit 1 of `feed`. `Setup` is the stage of the tests that is named
/// `setup`. The setting that it declares is missing.
fn a_setup_call(target: &str) -> StageCall {
    StageCall {
        target: target.to_owned(),
        settings: LayeredSettings::default(),
        ..a_start("feed", "x", Some(1), &[])
    }
}

/// Returns the text that a start of the test stage prints which leads to `setup`
/// in unit 1 of the data folder `data`. The text ends with the command that
/// starts the test stage again once the settings are recorded. `selection` is the
/// option `--selection` in that command, as a shell takes it. The command has the
/// options in the order of their names.
fn printed_setup(data: &Path, selection: &str) -> String {
    let step = DrawnStage::Setup.printed(data, &key_of("feed", 1), Sent::Least);
    format!(
        "{step}\n## Next\n\n- the settings are recorded: `katai step test start --work-unit 1{selection} --work-items a`\n"
    )
}

fn first_unit(rt: &Runtime, store: &EventStore) -> WorkUnit {
    rt.block_on(store.find_work_unit(&key_of("feed", 1)))
        .unwrap()
}

/// Returns the deferred start that the start `a_test_start` with `selection`
/// leads to.
fn deferred_test_start(selection: Option<&str>) -> DeferredStart {
    let start = a_test_start(None, LayeredSettings::default(), selection);
    DeferredStart {
        stage: "test".to_owned(),
        options: start.options.into_iter().collect(),
    }
}

/// Returns the name of the step that the run `r` is at.
fn step_of(r: &Run) -> Option<&str> {
    r.current_step.as_ref().map(|s| s.step.as_str())
}

/// The unit that a start which can lead to `setup` runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum UnitBefore {
    /// The start makes the unit.
    None,
    /// A unit without a run.
    Posted,
    /// A unit with a run of the test stage, a brief on the disk and every status
    /// of finished work. A call that prints a step without a command would finish
    /// it. Each step that this test prints has one. `List` leads to `Ask`, and the
    /// step of `Setup` leads back to the test stage.
    WorkDone,
}

impl UnitBefore {
    /// Makes the unit as unit 1 of `feed`, which the session `x` holds, and
    /// returns its number, or `None` where the start makes the unit.
    async fn make(self, store: &Arc<EventStore>, data: &Path) -> Option<u32> {
        match self {
            Self::None => return None,
            Self::Posted => {
                make_posted_unit(store, "feed", "x").await;
            }
            Self::WorkDone => {
                let u = key_of("feed", 1);
                DrawnStage::Test
                    .start(store, "feed", "x", None)
                    .await
                    .unwrap();
                give_statuses(store, &u, GivenStatuses::AllDone).await;
                write_brief(data, &u, BRIEF);
            }
        }
        Some(1)
    }
}

/// The text of the brief of `UnitBefore::WorkDone`.
const BRIEF: &str = "text";

/// Returns the value of the option `--selection` of a drawn start, and how a
/// command shows the option.
fn drawn_selection() -> impl Strategy<Value = (Option<&'static str>, &'static str)> {
    prop::sample::select(vec![
        (None, ""),
        (Some("a"), " --selection a"),
        (Some("a and b"), " --selection 'a and b'"),
        (Some("$x"), " --selection '$x'"),
    ])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES_ON_DISK))]

    #[test]
    fn a_start_runs_setup_first_where_a_setting_is_missing_and_setup_leads_back_with_the_options_on_disk(
        (has_base_branch, has_judge_model) in any::<(bool, bool)>(),
        // The order of the milestones is settled at a step, so it never leads to
        // `setup`.
        has_order in any::<bool>(),
        unit_before in prop::sample::select(vec![
            UnitBefore::None,
            UnitBefore::Posted,
            UnitBefore::WorkDone,
        ]),
        first in drawn_selection(),
        // A start that comes before `setup` is done.
        second in prop::option::of(drawn_selection()),
        restarts in any::<bool>(),
    ) {
        let tmp = TempDir::new().unwrap();
        let data = tmp.path();
        let rt = Runtime::new().unwrap();
        let (mut store, _panic_notices) = started(&rt, data);
        let number = rt.block_on(unit_before.make(&store, data));
        let settings = || {
            let order = if has_order { milestone_order_given() } else { LayeredSettings::default() };
            settings_with(has_base_branch, has_judge_model).merge(order)
        };
        let printed_first_step = DrawnStage::Test.printed(data, &key_of("feed", 1), Sent::Least);

        // The stage is started. With every setting that is settled at `setup`, it
        // goes on with its own run alone.
        let start = a_test_start(number, settings(), first.0);
        let answer = rt.block_on(call_stage::<TestStage>(&store, start)).unwrap();
        let mut text = answer.text;
        // The answer names each run that the start started. A run of the stage itself
        // starts only where the unit has none, and only the unit of `WorkDone` has
        // one. The other changes of a start do not depend on whether it leads to
        // `setup`, and the drawn test of the starts compares them.
        let leads_to_setup = !(has_base_branch && has_judge_model);
        let own_run = (unit_before != UnitBefore::WorkDone).then(|| run_started("test"));
        let expected: Vec<_> =
            own_run.into_iter().chain(leads_to_setup.then(|| run_started("setup"))).collect();
        let reported: Vec<_> = answer
            .work_unit_changes
            .into_iter()
            .flat_map(|c| c.changes)
            .filter(|c| matches!(c, WorkUnitChange::RunStarted { .. }))
            .collect();
        prop_assert_eq!(reported, expected);
        if !leads_to_setup {
            prop_assert_eq!(text, printed_first_step);
            let unit = first_unit(&rt, &store);
            let stages: Vec<_> = unit.runs.iter().map(|r| r.stage.as_str()).collect();
            prop_assert_eq!(stages, ["test"]);
            rt.block_on(join_all_tasks(store.close()));
            return Ok(());
        }

        // Else it leads to `setup`. A second start does so too, and ends the run
        // of `setup` that the first one started. It brings the properties of both
        // stages, as a command reads them.
        prop_assert_eq!(&text, &printed_setup(data, first.1));
        if let Some((selection, shown)) = second {
            let start = StageCall {
                repo_state: Some(RepositoryState {
                    pull_requests: Some(BTreeMap::new()),
                    ..build_repository_state("main")
                }),
                ..a_test_start(Some(1), settings(), selection)
            };
            text = rt.block_on(call_stage::<TestStage>(&store, start)).unwrap().text;
            prop_assert_eq!(&text, &printed_setup(data, shown));
        }

        // The log has the one run of the test stage first. The starts recorded no
        // step in it, so it has a step only where it had one before. Each other
        // run is of `setup`, and its event names the start that led to it. Only
        // the last of them is unfinished. The unit is not finished, also where
        // its work is done, and it keeps its artifact.
        let unit = first_unit(&rt, &store);
        let found: Vec<_> = unit
            .runs
            .iter()
            .map(|r| (&*r.stage, r.ended, step_of(r), r.deferred_start.clone()))
            .collect();
        let own_step = (unit_before == UnitBefore::WorkDone).then_some("list");
        let of_setup = |ended, (selection, _)| {
            ("setup", ended, Some("only"), Some(deferred_test_start(selection)))
        };
        let mut expected = vec![("test", false, own_step, None), of_setup(second.is_some(), first)];
        expected.extend(second.map(|s| of_setup(false, s)));
        prop_assert_eq!(&found, &expected);
        // Only the second start brought a repository state. `Setup` names the
        // default branch alone, so its event has no pull requests.
        let of_setup_alone = second.map(|_| build_repository_state("main"));
        prop_assert_eq!(&unit.runs.last().unwrap().repo_state, &of_setup_alone);
        prop_assert_eq!(unit.lifecycle_state, WorkUnitLifecycleState::InFlight);
        let brief = (unit_before == UnitBefore::WorkDone).then(|| BRIEF.to_owned());
        check_artifacts(&unit, brief.as_ref())?;

        // The step of `setup` called again and a `start` of `setup` that names
        // the unit print the same text, also after a restart of the server.
        if restarts {
            rt.block_on(join_all_tasks(store.close()));
            store = started(&rt, data).0;
        }
        for target in ["only", "start"] {
            let again = rt.block_on(call_stage::<Setup>(&store, a_setup_call(target))).unwrap();
            prop_assert_eq!(again, answer_without_changes(&text), "{}", target);
        }
        prop_assert_eq!(first_unit(&rt, &store).runs.len(), unit.runs.len());

        // The command back, once the settings are given, ends the run of `setup`
        // and goes on with the stage's own run. `read_command` takes a value for
        // the option `--start-at`, which this command never has. The text of the
        // first step does not show `--selection`, so it is the same for each
        // drawn value, and the event is checked for the option.
        let command = commands_in(&text).remove(0);
        let (target, options) = read_command(&command, Some(1), &Slug::parse("a").unwrap());
        let back = StageCall {
            target,
            options,
            ..a_test_start(Some(1), setup_settings_given(), None)
        };
        prop_assert_eq!(
            rt.block_on(call_stage::<TestStage>(&store, back)).unwrap().text,
            printed_first_step
        );
        let after = first_unit(&rt, &store).runs;
        let ended: Vec<_> = after.iter().map(|r| r.ended).collect();
        prop_assert_eq!(ended, [&[false][..], &vec![true; unit.runs.len() - 1]].concat());
        let step = after[0].current_step.as_ref().unwrap();
        let options = deferred_test_start(second.unwrap_or(first).0).options;
        prop_assert_eq!((step.step.as_str(), &step.call.options), ("list", &options));
        rt.block_on(join_all_tasks(store.close()));
    }
}

/// What the crash test compares of a unit. A start that ran whole and one that
/// was cut short and run again have to leave the same. The ids of the runs are
/// not in it, because each start gives a new run a new id. The ended runs of
/// `setup` are not in it either, because a start that leads to `setup` ends the
/// run of `setup` that the start before it started.
#[derive(Debug, PartialEq)]
struct Outcome {
    holder: Option<AgentSessionKey>,
    lifecycle_state: WorkUnitLifecycleState,
    /// The stage of each run, whether it ended, and its step.
    runs: Vec<(String, bool, Option<String>)>,
}

fn outcome_of(store: &EventStore, rt: &Runtime, u: &WorkUnitKey) -> Outcome {
    let unit = rt.block_on(store.find_work_unit(u)).unwrap();
    Outcome {
        holder: unit.holder().cloned(),
        lifecycle_state: unit.lifecycle_state,
        runs: unit
            .runs
            .into_iter()
            .filter(|r| r.stage != "setup" || !r.ended)
            .map(|r| (r.stage, r.ended, r.current_step.map(|s| s.step)))
            .collect(),
    }
}

/// The starts that the crash test cuts short.
#[derive(Clone, Copy, Debug, PartialEq)]
enum CutStart {
    /// A start of `Later`, which gets the first step of its own stage.
    OwnStep,
    /// A start of the test stage that leads to `setup`.
    LeadsToSetup,
}

impl CutStart {
    /// Makes the start in unit 2 of `feed` by the session `x`, and returns the
    /// text that it prints.
    async fn call(self, store: &Arc<EventStore>) -> String {
        let answer = match self {
            Self::OwnStep => DrawnStage::Later.start(store, "feed", "x", Some(2)).await,
            Self::LeadsToSetup => {
                let start = a_test_start(Some(2), LayeredSettings::default(), None);
                call_stage::<TestStage>(store, start).await
            }
        };
        answer.unwrap().text
    }
}

/// Runs the start `s` whole, then cuts it short after each number of its
/// events and runs it again, and checks that each run again leaves the same
/// outcome. The text is the same too, except that it has no notice on the
/// session `y` once the cut start had taken the unit from it. `started_runs` is
/// how many runs the start starts.
fn check_cut_start(s: CutStart, started_runs: usize) {
    // The session holds a unit with an unfinished run and no brief, and starts
    // in an archived unit with an unfinished run of another stage. So the start
    // writes every event that such a start in a named unit can write, except
    // the finish of a unit whose work is done.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let units = [key_of("feed", 1), key_of("feed", 2)];
    let start_in_second = |store: &Arc<EventStore>| {
        // Each run has a data folder of its own, and the frame names it.
        let folder = store.data_folder().display().to_string();
        let text = rt.block_on(s.call(store)).replace(&folder, "<data>");
        (text, units.each_ref().map(|u| outcome_of(store, &rt, u)))
    };

    // The two units are made, and the files from before the start are kept. For
    // a start of the test stage, the run of another stage is one of `Later`. The
    // start of `Later` here ends the run of the test stage in unit 2, so each
    // unit has one unfinished run.
    let (store, _panic_notices) = started(&rt, data);
    for session in ["x", "y"] {
        rt.block_on(DrawnStage::Test.start(&store, "feed", session, None))
            .unwrap();
    }
    if s == CutStart::LeadsToSetup {
        rt.block_on(DrawnStage::Later.start(&store, "feed", "y", Some(2)))
            .unwrap();
    }
    let archived = store.append_to_work_unit_log(
        &units[1],
        WorkUnitArchived {},
        origin_at_a_fixed_time(),
        Vec::new(),
    );
    rt.block_on(archived).unwrap();
    let before = files_below(data);

    // The start runs whole, and its outcome and the lines that it added are kept.
    let (text, outcomes) = start_in_second(&store);
    rt.block_on(join_all_tasks(store.close()));
    let added: Vec<(PathBuf, String)> = units
        .iter()
        .flat_map(|u| lines_added(&work_unit_log_path(data, u), &before))
        .collect();
    // Made once more, the start prints its text without the notice, because its
    // session holds the unit by now.
    let (store, _panic_notices) = started(&rt, data);
    let (text_without_notice, _) = start_in_second(&store);
    rt.block_on(join_all_tasks(store.close()));
    let kinds = kinds_of(&added);
    // The start writes all its events in the unit that it leaves before the first
    // one in the unit that it takes. So a cut of this list is what a crash leaves.
    // The unit that it leaves has a run and no brief, so it is archived before
    // the session releases it (ADR-26).
    let mut expected_kinds = vec![
        "run_ended",
        "work_unit_archived",
        "work_unit_released",
        "work_unit_restored",
        "run_ended",
        "work_unit_acquired",
    ];
    expected_kinds.extend(vec!["run_started"; started_runs]);
    expected_kinds.push("step_invoked");
    assert_eq!(kinds, expected_kinds, "{s:?}");

    // For each number of kept lines, from none to all, the files from before the
    // start are written with the first of those lines into a new folder, as a
    // crash leaves them.
    for kept in 0..=added.len() {
        let cut = make_crashed_data_folder(data, &before, &added[..kept]);
        // The start run again in that folder leaves the same outcome.
        let (store, _panic_notices) = started(&rt, cut.path());
        let (text_again, outcomes_again) = start_in_second(&store);
        assert_eq!(outcomes_again, outcomes, "{s:?}, {kept} lines kept");
        let has_taken = kinds[..kept].iter().any(|k| k == "work_unit_acquired");
        let expected = if has_taken {
            &text_without_notice
        } else {
            &text
        };
        assert_eq!(&text_again, expected, "{s:?}, {kept} lines kept");
        rt.block_on(join_all_tasks(store.close()));
    }
}

#[test]
fn a_start_cut_short_by_a_crash_ends_in_the_same_state_when_it_is_run_again_on_disk() {
    check_cut_start(CutStart::OwnStep, 1);
    // The start also starts the run of the test stage itself.
    check_cut_start(CutStart::LeadsToSetup, 2);
}

fn count_kind(data: &Path, u: &WorkUnitKey, kind: &str) -> usize {
    fs::read_to_string(work_unit_log_path(data, u))
        .unwrap()
        .lines()
        .filter(|l| l.contains(&format!("\"kind\":\"{kind}\"")))
        .count()
}

#[test]
fn starts_at_one_moment_start_one_run_on_disk() {
    // This test is an example, because its case is calls that overlap, and no
    // drawn value changes it.
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);

    // A unit without a run is made.
    let u = rt.block_on(make_posted_unit(&store, "feed", "x"));

    // Eight tasks start one stage in the unit at one moment, each with a session
    // of its own. Each start takes the unit from the one served before it, and
    // the first one from the session that made the unit. So the eight texts name
    // eight of the nine sessions, each once. The text that is left names the
    // session of the start that was served last.
    let mut histories: Vec<UnitHistory> = (0..=8).map(|_| UnitHistory::default()).collect();
    histories[8].note_post("x");
    for (i, h) in histories[..8].iter_mut().enumerate() {
        let c = a_start("feed", &format!("session-{i}"), Some(1), &[]);
        h.note_start(&c, Later::NAME, DrawnStage::Later.first_step());
    }
    let mut printed: BTreeSet<String> = histories
        .iter()
        .map(|h| DrawnStage::Later.printed_after(data, &u, Sent::Least, h.last_holder.as_ref()))
        .collect();
    rt.block_on(async {
        let mut set = JoinSet::new();
        for i in 0..8 {
            let store = Arc::clone(&store);
            set.spawn(async move {
                DrawnStage::Later
                    .start(&store, "feed", &format!("session-{i}"), Some(1))
                    .await
            });
        }
        // Each answer says that its session took the unit. Only the start that was
        // served first started the run, so one answer alone names it.
        let mut reports_of_run = 0;
        for answer in set.join_all().await {
            let StepResponse {
                text,
                work_unit_changes,
            } = answer.unwrap();
            assert!(printed.remove(&text), "{text}");
            let begins_run = work_unit_changes
                .iter()
                .any(|c| c.changes.contains(&run_started(Later::NAME)));
            reports_of_run += usize::from(begins_run);
            let changes = begins_run
                .then(|| run_started(Later::NAME))
                .into_iter()
                .chain([WorkUnitChange::WorkUnitAcquired])
                .collect();
            let expected = WorkUnitChanges {
                work_unit: u.clone(),
                changes,
            };
            assert_eq!(work_unit_changes, [expected]);
        }
        assert_eq!(reports_of_run, 1);
    });
    // The log then holds one run and eight steps.
    assert_eq!(count_kind(data, &u, "run_started"), 1);
    assert_eq!(count_kind(data, &u, "step_invoked"), 8);

    // One more start is polled once, so that it asks for its turn, and dropped.
    rt.block_on(async {
        tokio::select! {
            biased;
            _ = DrawnStage::Later.start(&store, "feed", "y", Some(1)) => {}
            () = std::future::ready(()) => {}
        }
        DrawnStage::Later
            .start(&store, "feed", "z", Some(1))
            .await
            .unwrap();
    });
    // The start after it returns only once the dropped one is served.
    assert_eq!(count_kind(data, &u, "run_started"), 1);
    assert_eq!(count_kind(data, &u, "step_invoked"), 10);
    rt.block_on(join_all_tasks(store.close()));
}
