//! The tests of what `katai step` does around its call. Each but the one on the
//! options runs on a scratch repository of the real `git`, with real settings
//! files, against a real server.

use super::*;
use crate::adapter::CodingAgent;
use crate::client::tests::{make_unit_at_step, recorded_files, serve_on, write_plan};
use crate::command_context::NoCallingSession;
use crate::event::{BriefStatus, StepInvoked, WorkItem};
use crate::event_store::messages::join_all_tasks;
use crate::event_store::tests::started;
use crate::files::{
    KataiPaths, MainWorktreePath, WorkUnitKey, repository_folder_name, resolve_folder,
    work_unit_folder,
};
use crate::programs::Git;
use crate::repository_location::NotARepository;
use crate::repository_location::tests::{add_worktree, make_repository, run_git};
use crate::server::ErrorResponse;
use crate::server::tests::{BIND_ANY_PORT, Serving, a_home};
use crate::session::CallingSession;
use crate::slug::Slug;
use crate::stage_calls::tests::{
    WORK_ITEM_A_OPTIONS, a_time, append_changed_step, commands_in, log_lines, owned_options,
};
use crate::stage_registry::StageLookupError;
use crate::steps::StageDefinition as _;
use crate::steps::step_named;
use crate::steps::test_stage::{TestStage, TestStep};
use crate::steps::tests::{not_built_text, read_command};
use crate::typed_key::TextSerializable as _;
use crate::workflow::WorkflowStage;
use proptest::prelude::*;
use proptest::sample::Index;
use std::fs;
use std::path::Path;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// The text of the owner's settings file in the katai home of a test. The model
/// of the role `judge` is a setting of the test stage that is settled at `setup`.
fn owner_settings() -> String {
    format!("{BIND_ANY_PORT}models:\n  claude-code:\n    judge: {{model: opus}}\n")
}

/// The settings of the repository that the test stage uses.
const REPOSITORY_SETTINGS: &str = "base_branch: main\nmilestone_order: by number\n";

/// Writes `text` as the settings file of the repository at `main`.
fn write_repository_settings(main: &Path, text: &str) {
    let folder = main.join(".katai");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("config.yaml"), text).unwrap();
}

/// A repository with unit 1 on a home of its own, and the server of that home.
struct Scene {
    f: KataiPaths,
    unit: WorkUnitKey,
    /// The folder of the main worktree.
    main: PathBuf,
    serving: Serving,
    // The temporary folders are kept only for their drop, which removes them.
    _home: TempDir,
    _repositories: TempDir,
}

/// Makes a scene. The unit has a run of the test stage at its first step, and the
/// work items `work_items`, each with a plan that names the branch
/// `feed-<work item>`. With a status `brief`, it has a brief too and waits for a
/// stage.
fn make_scene(work_items: &[&str], brief: Option<BriefStatus>) -> Scene {
    let (home, f) = a_home(&owner_settings());
    let repositories = TempDir::new().unwrap();
    let main = repositories.path().join("main");
    make_repository(&Git::find().unwrap(), &main);
    write_repository_settings(&main, REPOSITORY_SETTINGS);
    let c = MainWorktreePath::from_resolved(resolve_folder(&main).unwrap());
    let unit = WorkUnitKey {
        repository_folder_name: repository_folder_name(&c),
        number: 1,
    };

    // The server reads every log at its start, so the unit is made before that.
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, f.data_folder());
    let of_unit = work_items
        .iter()
        .map(|i| WorkItem {
            slug: Slug::parse(i).unwrap(),
            ticket: None,
            status: None,
        })
        .collect();
    rt.block_on(make_unit_at_step(
        &store,
        &c,
        &unit,
        "s1",
        a_time(),
        of_unit,
    ));
    // `make_unit_at_step` gives the brief no status, so the step is recorded once
    // more with it. Without a status in `brief` this changes nothing.
    rt.block_on(append_changed_step(&store, &unit, |s| StepInvoked {
        brief_status: brief,
        ..s
    }));
    rt.block_on(join_all_tasks(store.close()));
    for i in work_items {
        write_plan(f.data_folder(), &unit, i, Some(&format!("feed-{i}")));
    }

    let (serving, _) = serve_on(&f);
    Scene {
        f,
        unit,
        main,
        serving,
        _home: home,
        _repositories: repositories,
    }
}

impl Scene {
    /// Runs the call of `target` in the unit `number`, in `folder`, as the session
    /// `s1` of `coding_agent`. The one of `claude-code` started unit 1.
    fn call(
        &self,
        coding_agent: CodingAgent,
        folder: &Path,
        stage: &str,
        target: &str,
        number: Option<u32>,
        options: &[(String, String)],
    ) -> Result<StepResponse, StepCommandError> {
        let caller = CallingSession {
            agent: coding_agent,
            id: "s1".to_owned(),
        };
        let c = Call {
            stage: stage.to_owned(),
            target: target.to_owned(),
            work_unit_number: number,
            options: options.to_vec(),
        };
        let i = CommandInput {
            paths: &self.f,
            folder,
            caller: Some(caller),
        };
        run_step_command(&i, c, Timestamp::now())
    }

    /// Returns the lines of the log of unit 1 after the first `count`, each parsed.
    fn events_after(&self, count: usize) -> Vec<serde_json::Value> {
        log_lines(self.f.data_folder(), &self.unit)[count..]
            .iter()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}

/// Returns the text of the refusal that the server gave for a call.
#[track_caller]
fn refusal_of(answer: Result<StepResponse, StepCommandError>) -> String {
    match answer {
        Err(StepCommandError::Call(e)) => match e.error_response() {
            Some(ErrorResponse::Refusal(text)) => text.clone(),
            other => panic!("{other:?} is no refusal"),
        },
        other => panic!("{other:?} is no answer of the server to a call"),
    }
}

/// The folder in which a session runs its commands while it walks through a run,
/// from the first step to the last.
#[derive(Clone, Copy, Debug)]
enum SessionFolder {
    Main,
    BelowMain,
    Linked,
}

fn drawn_session_folder() -> impl Strategy<Value = SessionFolder> {
    prop_oneof![
        Just(SessionFolder::Main),
        Just(SessionFolder::BelowMain),
        Just(SessionFolder::Linked),
    ]
}

/// How many cases the walk runs. Each makes a repository and starts a server, and
/// each of its calls runs git several times.
const WALKS: u32 = 12;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(WALKS))]

    #[test]
    fn a_session_walks_a_run_by_the_printed_commands_through_a_real_server(
        work_item_count in 1..=3usize,
        is_seeded in any::<bool>(),
        session_folder in drawn_session_folder(),
        turns in prop::collection::vec(any::<Index>(), 0..=6),
    ) {
        // The session reads each command from the text that it got last. The drawn
        // turns go anywhere, and the turns after them lead to the last step.
        let work_items = &["a", "b", "c"][..work_item_count];
        let scene = make_scene(work_items, is_seeded.then_some(BriefStatus::Seeded));
        let linked = scene.main.with_file_name("linked");
        add_worktree(&Git::find().unwrap(), &scene.main, "../linked");
        let below = scene.main.join("src");
        fs::create_dir(&below).unwrap();
        let (folder, worktree) = match session_folder {
            SessionFolder::Main => (&scene.main, &scene.main),
            SessionFolder::BelowMain => (&below, &scene.main),
            SessionFolder::Linked => (&linked, &linked),
        };
        let resolved = |p: &Path| resolve_folder(p).unwrap().as_str().to_owned();
        // The repository has no remote, so katai reads no pull request itself.
        let answers = work_items
            .iter()
            .map(|i| ("pull-request".to_owned(), format!("{i}=open,pending,main")));

        let mut command =
            format!("katai step test start --work-unit 1 --work-items {}", work_items.join(","));
        let mut text = String::new();
        let mut step = String::new();
        // The last step is `Handover` in a seeded unit, which waits for a stage, and
        // else `Report`. The bound only ends a walk that never reaches it, so it is
        // no exact count. After the drawn turns a walk needs the four steps `Ask`,
        // `Work`, `Show` and `Reply` for each work item, then `Report` and `Handover`.
        // The bound has five for each work item, so that it is never too small.
        for i in 0..=turns.len() + 5 * work_item_count + 2 {
            let (target, mut options) =
                read_command(&command, Some(1), &Slug::parse("a").unwrap());
            // A start reads the repository, and so do the steps that the test stage
            // lists in `REPOSITORY_READ_STEPS`.
            let reads_pull_requests = ["start", "report", "handover"].contains(&target.as_str());
            if reads_pull_requests {
                options.extend(answers.clone());
            }
            let line_count = scene.events_after(0).len();
            let answer =
                scene.call(CodingAgent::ClaudeCode, folder, "test", &target, Some(1), &options);

            // `Inspect` is not built, so the session stays at the text that it has.
            if target == "inspect" {
                let refusal = refusal_of(answer);
                prop_assert!(refusal.contains("`inspect`"), "{}", refusal);
                prop_assert_eq!(scene.events_after(line_count).len(), 0);
            } else {
                text = answer.unwrap().text;
                // The text of a start opens with the frame, which names the folders
                // of the run.
                if i == 0 {
                    let unit_folder = work_unit_folder(scene.f.data_folder(), &scene.unit);
                    // The unit's folder is `work_units/<number>` in the folder that the
                    // data folder has for the repository.
                    let repository_folder = unit_folder.ancestors().nth(2).unwrap();
                    for named in [
                        format!("`{}`", resolved(worktree)),
                        format!("`{}`", repository_folder.join("note.md").display()),
                        format!("`{}`", unit_folder.join("artifacts").display()),
                    ] {
                        prop_assert!(text.contains(&named), "{} in {}", named, text);
                    }
                }
                step = if target == "start" { "list".to_owned() } else { target };
                let definition =
                    TestStage::step_definition(step_named::<TestStage>(&step).unwrap());
                let title = format!("# test: {}\n", definition.title);
                prop_assert!(text.contains(&title), "{} in {}", title, text);

                let events = scene.events_after(line_count);
                for e in &events {
                    prop_assert_eq!(&e["meta"]["working_folder"], &resolved(folder));
                }
                let states: Vec<_> = events
                    .iter()
                    .filter(|e| e["kind"] == "step_invoked")
                    .map(|e| e["data"]["repo_state"]["pull_requests"].as_object().map(serde_json::Map::len))
                    .collect();
                let expected = reads_pull_requests.then_some(work_item_count);
                prop_assert_eq!(states, vec![expected], "{:?}", events);
            }

            let commands = commands_in(&text);
            let next = match turns.get(i) {
                Some(t) if !commands.is_empty() => Some(t.get(&commands)),
                // The last command at `Reply` is that of an approval.
                _ if step == "reply" => commands.last(),
                _ => commands.first(),
            };
            // Only the last step of the run shows no command.
            let Some(next) = next else { break };
            command.clone_from(next);
        }

        prop_assert_eq!(&step, if is_seeded { "handover" } else { "report" });
        scene.serving.stop_cleanly();
    }
}

#[test]
fn a_call_asks_the_session_for_a_pull_request_and_records_its_answer_and_sends_what_its_agent_can_do_and_how_it_waits()
 {
    let scene = make_scene(&["a"], Some(BriefStatus::Seeded));
    // katai has no reader for this host.
    let url = "https://host.invalid/group/feed";
    let git = Git::find().unwrap();
    run_git(&git, &scene.main, &["remote", "add", "origin", url]);
    let data = scene.f.data_folder();
    let before = recorded_files(data);
    let line_count = scene.events_after(0).len();
    let call = |target, options: &[(String, String)]| {
        scene.call(
            CodingAgent::ClaudeCode,
            &scene.main,
            "test",
            target,
            Some(1),
            options,
        )
    };
    let work_items = ("work-items", "a");

    // A start prints the request to the session, and the server sees no call.
    let request = call("start", &owned_options(&[work_items])).unwrap().text;
    // An older pull request does not count, so the request names the start of the
    // unit.
    assert!(request.contains(&a_time().to_string()), "{request}");
    assert_eq!(recorded_files(data), before);

    // A malformed answer never reaches the server either.
    let malformed = owned_options(&[work_items, ("pull-request", "a=MERGED")]);
    match call("start", &malformed) {
        Err(StepCommandError::InvalidPullRequestOption { text }) => {
            assert!(text.contains("`a=MERGED`"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(recorded_files(data), before);

    // Nothing is read for a word that is no step, so the server refuses the call
    // and the session gets no request.
    let refusal = refusal_of(call("nothing", &[]));
    assert!(refusal.contains("`nothing`"), "{refusal}");
    assert_eq!(recorded_files(data), before);

    // The printed command with its places filled in prints the step.
    let [command] = commands_in(&request).try_into().unwrap();
    let place = "a=<open|closed|merged>,<none|pending|passed|failed>,<base-branch>";
    assert!(command.contains(place), "{command}");
    let words = shlex::split(&command.replace(place, "a=open,passed,main")).unwrap();
    let options = words.strip_prefix(
        ["katai", "step", "test", "start"]
            .map(str::to_owned)
            .as_slice(),
    );
    let (number, options) = parse_step_options(options.unwrap()).unwrap();
    assert_eq!(number, Some(1));
    let text = call("start", &options).unwrap().text;
    let title = TestStage::step_definition(TestStep::List).title;
    assert!(text.contains(title), "{text}");
    // The introduction names the repository by its name on the host.
    assert!(text.contains("`group/feed`"), "{text}");

    // The event of the step holds the answer and why katai's own read was not
    // enough. Its call has no option `--pull-request`.
    let events = scene.events_after(line_count);
    let step = events.last().unwrap();
    assert_eq!(step["kind"], "step_invoked", "{events:?}");
    let recorded = &step["data"]["repo_state"]["pull_requests"]["a"];
    assert_eq!(
        recorded["pull_request"],
        serde_json::json!({"state": "open", "checks": "passed", "base_branch": "main"})
    );
    let read_error = &recorded["source"]["session"]["read_error"];
    assert!(!read_error.as_str().unwrap().is_empty(), "{recorded}");
    assert_eq!(
        step["data"]["call"]["options"],
        serde_json::json!({"work-items": "a"})
    );

    // The new settings file gives the order of the milestones alone. Without the
    // base branch, a start leads to the stage `setup` of the tests, whose first
    // step prints the capabilities and the way to wait that the server got. They are
    // those of the calling session's agent. These starts name no unit, so they read
    // no pull request.
    write_repository_settings(&scene.main, "milestone_order: by number\n");
    let options = owned_options(&[work_items]);
    for (coding_agent, sent) in [
        (
            CodingAgent::ClaudeCode,
            "{Handover, BackgroundCommand, SubagentModelOverride} and waits by WakeOnEnd.",
        ),
        (
            CodingAgent::Codex,
            "{SubagentModelOverride} and waits by Tool(\"wait_agent\").",
        ),
    ] {
        let text = scene
            .call(coding_agent, &scene.main, "test", "start", None, &options)
            .unwrap()
            .text;
        assert!(text.contains(sent), "{coding_agent:?}: {text}");
    }
    scene.serving.stop_cleanly();
}

#[test]
fn each_mistake_around_a_call_gives_its_own_error_and_writes_nothing() {
    let scene = make_scene(&["a"], Some(BriefStatus::Seeded));
    let data = scene.f.data_folder();
    // Returns the error that ended a command before its call.
    let before_call = |answer: Result<StepResponse, StepCommandError>| match answer {
        Err(StepCommandError::BeforeCall(e)) => {
            assert_eq!(e.to_string().lines().count(), 1, "{e}");
            e
        }
        other => panic!("{other:?}"),
    };
    let start_in = |folder: &Path, stage: &str, number| {
        scene.call(
            CodingAgent::ClaudeCode,
            folder,
            stage,
            "start",
            number,
            &owned_options(WORK_ITEM_A_OPTIONS),
        )
    };

    // The plan gives the branch of the pull request, and this one names none.
    write_plan(data, &scene.unit, "a", None);
    let before = recorded_files(data);
    let wrong_plan = before_call(start_in(&scene.main, "test", Some(1))).to_string();
    assert!(wrong_plan.contains("a-plan.md"), "{wrong_plan}");

    // A stage that this katai lacks, and one that no katai has.
    let not_built = before_call(start_in(&scene.main, "plan", None));
    assert!(
        matches!(
            not_built.downcast_ref(),
            Some(StageLookupError::NotBuilt {
                stage: WorkflowStage::Plan
            })
        ),
        "{not_built:?}"
    );
    let unknown = before_call(start_in(&scene.main, "nothing", None));
    assert!(
        matches!(unknown.downcast_ref(), Some(StageLookupError::Unknown { name }) if name == "nothing"),
        "{unknown:?}"
    );

    // No session calls, or no repository is around the folder.
    let c = Call {
        stage: TestStage::NAME.to_owned(),
        target: "start".to_owned(),
        work_unit_number: None,
        options: Vec::new(),
    };
    let i = CommandInput {
        paths: &scene.f,
        folder: &scene.main,
        caller: None,
    };
    let without_session = before_call(run_step_command(&i, c, a_time()));
    assert!(
        without_session.is::<NoCallingSession>(),
        "{without_session:?}"
    );
    let outside = TempDir::new().unwrap();
    let no_repository = before_call(start_in(outside.path(), "test", None));
    assert!(no_repository.is::<NotARepository>(), "{no_repository:?}");

    // To read the pull requests of a unit, the command first asks the server for
    // the unit's work items. The server has no unit 7, so it gives a reason in their
    // place.
    let no_unit = before_call(start_in(&scene.main, "test", Some(7)));
    let response = no_unit.downcast_ref().and_then(ClientError::error_response);
    assert!(
        matches!(response, Some(ErrorResponse::Reason(r)) if r.contains('7')),
        "{no_unit:?}"
    );

    write_repository_settings(&scene.main, "merge_style: octopus\n");
    let wrong_setting = before_call(start_in(&scene.main, "test", None)).to_string();
    for named in ["config.yaml", "octopus"] {
        assert!(wrong_setting.contains(named), "{named} in {wrong_setting}");
    }

    // Without the base branch, a start leads to the stage `setup` of the tests,
    // whose first step is the one that the default branch names. The test stage
    // itself does not name the default branch as a property to read. So the
    // refusal of `not-built` shows that the command also read what `setup` names.
    write_repository_settings(&scene.main, "milestone_order: by number\n");
    let git = Git::find().unwrap();
    let head = "refs/remotes/origin/HEAD";
    let branch = "refs/remotes/origin/not-built";
    run_git(&git, &scene.main, &["symbolic-ref", head, branch]);
    let refusal = refusal_of(start_in(&scene.main, "test", None));
    let not_built = not_built_text("setup", "not-built");
    assert!(refusal.contains(&not_built), "{refusal}");

    assert_eq!(recorded_files(data), before);
    scene.serving.stop_cleanly();
}

/// Draws an option of a step: its name, its value, and whether the command line
/// joins the two with `=`.
fn drawn_option() -> impl Strategy<Value = ((String, String), bool)> {
    let name = "[a-z]{1,6}(-[a-z]{1,6})?".prop_filter("the command reads it itself", |n| {
        ![WORK_UNIT_OPTION, HOME_OPTION, CONFIG_OPTION].contains(&n.as_str())
    });
    // A value may look like an option, or hold the `=` at which a joined word is
    // split, and still comes back whole. The last form is any text at all.
    let value = prop_oneof![
        "--[a-z]{0,6}(=[a-z]{0,3})?",
        "[a-z]{0,3}=[a-z]{0,3}",
        any::<String>(),
    ];
    ((name, value), any::<bool>())
}

/// Returns the words of the command line for the option `name` with `value`.
fn words_of(name: &str, value: &str, is_joined: bool) -> Vec<String> {
    if is_joined {
        vec![format!("--{name}={value}")]
    } else {
        vec![format!("--{name}"), value.to_owned()]
    }
}

proptest! {
    #[test]
    fn the_options_of_a_step_come_back_as_they_were_typed(
        drawn in prop::collection::vec(drawn_option(), 0..=4),
        work_unit in prop::option::of((any::<u32>(), any::<Index>(), any::<bool>())),
    ) {
        let options: Vec<_> = drawn.iter().map(|(o, _)| o.clone()).collect();
        let words: Vec<_> = drawn
            .iter()
            .map(|((name, value), is_joined)| words_of(name, value, *is_joined))
            .collect();
        let mut with_unit = words.clone();
        if let Some((number, at, is_joined)) = &work_unit {
            let unit = words_of("work-unit", &number.to_string(), *is_joined);
            with_unit.insert(at.index(words.len() + 1), unit);
        }
        let number = work_unit.map(|(number, ..)| number);
        prop_assert_eq!(parse_step_options(&with_unit.concat()), Ok((number, options)));

        // Each row is a mistake after the drawn options, and its error.
        let text = str::to_owned;
        let rows: [(&[&str], _); 9] = [
            (&["--last"], StepArgumentError::MissingValue { option: text("last") }),
            (&["word"], StepArgumentError::NotAnOption { word: text("word") }),
            (&["-w", "1"], StepArgumentError::NotAnOption { word: text("-w") }),
            (&["--", "1"], StepArgumentError::NotAnOption { word: text("--") }),
            (&["--=1"], StepArgumentError::NotAnOption { word: text("--=1") }),
            (&["--work-unit", "-1"], StepArgumentError::InvalidWorkUnit { value: text("-1") }),
            (
                &["--work-unit", "1", "--work-unit=2"],
                StepArgumentError::DuplicateWorkUnit { value: text("2") },
            ),
            (&["--home", "x"], StepArgumentError::MisplacedPathOption { option: text("home") }),
            (&["--config=x"], StepArgumentError::MisplacedPathOption { option: text("config") }),
        ];
        for (mistake, error) in rows {
            let mut wrong = words.concat();
            wrong.extend(mistake.iter().map(|w| text(w)));
            prop_assert_eq!(parse_step_options(&wrong), Err(error));
        }
    }
}
