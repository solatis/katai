//! The tests of the seed. They call it through `call_stage`, on real logs in a
//! temporary data folder.

use super::*;
use crate::event::tests::resolved_path_of;
use crate::event::{RecordedCall, RunId, RunStarted, StepInvoked};
use crate::event_store::EventStore;
use crate::event_store::messages::join_all_tasks;
use crate::event_store::tests::started;
use crate::files::{WorkUnitKey, work_unit_log_path};
use crate::log::tests::origin_at_a_fixed_time;
use crate::stage_calls::tests::{a_start, a_step_call, files_below, key_of, make_posted_unit};
use crate::stage_calls::{StageCallError, call_stage};
use crate::steps::format::{format_refusal, format_step};
use crate::steps::tests::not_built_text;
use crate::steps::{AskingRulesTemplate, NextCommand, OwnerMessageRulesTemplate, StepContent};
use crate::word_enum::WordEnum;
use crate::workflow::WorkflowStage;
use std::collections::BTreeMap;
use std::fs;
use tempfile::TempDir;
use tokio::runtime::Runtime;

/// Appends the start of a run of the seed and its step `breakdown` to the log of
/// the unit `u`. No call brings a run to `breakdown`, because the step is not
/// built. The events name the stage by the word of `WorkflowStage::Seed`. If
/// `SeedStage` had another name, its calls would find no run in the unit.
async fn put_run_at_breakdown(store: &EventStore, u: &WorkUnitKey) {
    let stage = WorkflowStage::Seed.word().to_owned();
    let run_started = RunStarted {
        stage: stage.clone(),
        worktree: resolved_path_of("/src/a-worktree"),
        deferred_start: None,
    };
    let recorded = store
        .append_to_work_unit_log(u, run_started, origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();
    let step_invoked = StepInvoked {
        run: RunId::started_by(&recorded).expect("the event starts a run"),
        stage,
        step: "breakdown".to_owned(),
        call: RecordedCall {
            target: "breakdown".to_owned(),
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
    store
        .append_to_work_unit_log(u, step_invoked, origin_at_a_fixed_time(), Vec::new())
        .await
        .unwrap();
}

/// Returns the command labeled `label` to the step `to`, without an option.
fn command_to(label: &'static str, to: SeedStep) -> NextCommand<SeedStage> {
    NextCommand {
        label,
        target: CallTarget::Step(to),
        options: Vec::new(),
    }
}

/// Returns the text of the refusal of `step`, which is not built, with
/// `next_commands` below it.
fn not_built_refusal(
    step: &str,
    next_commands: Vec<NextCommand<SeedStage>>,
    work_unit_number: Option<u32>,
) -> String {
    let refusal = Refusal {
        text: not_built_text("seed", step),
        next_commands,
    };
    format_refusal(&refusal, work_unit_number)
}

#[test]
fn a_seed_run_at_breakdown_gets_to_clarify_and_a_start_of_the_seed_is_refused_on_disk() {
    let tmp = TempDir::new().unwrap();
    let data = tmp.path();
    let rt = Runtime::new().unwrap();
    let (store, _panic_notices) = started(&rt, data);
    let u = rt.block_on(make_posted_unit(&store, "feed", "x"));
    assert_eq!(u, key_of("feed", 1));
    rt.block_on(put_run_at_breakdown(&store, &u));

    // The refused calls come first. They write nothing, so the run is still at
    // `breakdown` when the call of `clarify` follows.
    let before = files_below(data);
    for (name, c, expected) in [
        (
            "a start without a unit",
            a_start("feed", "x", None, &[]),
            not_built_refusal("intake", Vec::new(), None),
        ),
        (
            "the step that the run is at",
            a_step_call("x", Some(1), "breakdown", &[]),
            not_built_refusal(
                "breakdown",
                vec![command_to("cut", SeedStep::Clarify)],
                Some(1),
            ),
        ),
    ] {
        let answer = rt.block_on(call_stage::<SeedStage>(&store, c));
        let Err(StageCallError::Refused { text }) = answer else {
            panic!("{name}: {answer:?}");
        };
        assert_eq!(text, expected, "{name}");
        assert_eq!(files_below(data), before, "{name}");
    }

    let count_lines = || {
        let log = fs::read_to_string(work_unit_log_path(data, &u)).unwrap();
        log.lines().count()
    };
    let lines_before = count_lines();
    let c = a_step_call("x", Some(1), "clarify", &[]);
    let expected = StepContent {
        title: SeedStage::step_definition(SeedStep::Clarify).title,
        texts: vec![
            render_text(&ClarifyTemplate),
            render_text(&AskingRulesTemplate),
            render_text(&OwnerMessageRulesTemplate),
        ],
        next_commands: vec![
            command_to("a new direction", SeedStep::Breakdown),
            command_to("settled", SeedStep::Brief),
        ],
        deferred_start_command: None,
    };
    // The run started before this call, so the text has no introduction to it.
    let printed = rt
        .block_on(call_stage::<SeedStage>(&store, c))
        .unwrap()
        .text;
    assert_eq!(printed, format_step(&expected, Some(1), None));
    // The expected text takes the name of `brief` from the stage's definition, so
    // the name stands here once more as a word.
    assert!(
        printed.ends_with("`katai step seed brief --work-unit 1`\n"),
        "{printed}"
    );
    assert_eq!(count_lines(), lines_before + 1);
    let unit = rt.block_on(store.find_work_unit(&u)).unwrap();
    let [run] = unit.runs.as_slice() else {
        panic!("the unit has one run: {:?}", unit.runs);
    };
    assert_eq!(run.current_step.as_ref().unwrap().step, "clarify");
    rt.block_on(join_all_tasks(store.close()));
}
