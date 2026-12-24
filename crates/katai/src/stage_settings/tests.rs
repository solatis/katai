//! The tests of the stages' settings. No command reads a setting of a stage
//! yet, and the functions touch nothing outside the process, so the tests are
//! unit tests of these functions.

use std::collections::BTreeSet;

use super::*;

/// What the table "Settings" of doc/stages.md says of one setting.
struct DocumentedSetting {
    name: &'static str,
    ask_policy: AskPolicy,
    /// Texts that the setting takes. For a list of words these are all its
    /// words.
    texts: &'static [&'static str],
    /// Whether `texts` are the words of a list.
    listed: bool,
}

/// Returns a documented setting without listed words.
const fn open(
    name: &'static str,
    ask_policy: AskPolicy,
    texts: &'static [&'static str],
) -> DocumentedSetting {
    DocumentedSetting {
        name,
        ask_policy,
        texts,
        listed: false,
    }
}

/// Returns a documented setting whose values are `words`, asked at `setup`.
const fn listed(name: &'static str, words: &'static [&'static str]) -> DocumentedSetting {
    DocumentedSetting {
        name,
        ask_policy: AskPolicy::UpFront,
        texts: words,
        listed: true,
    }
}

const MODELS: &[&str] = &["session", "opus", "opus high", "session none"];
const SKILLS: &[&str] = &["none", "deploy"];
const PROSE: &[&str] = &["nobody", "one line\n\nand another"];

/// The table of the document, written out. A user's file depends on each name
/// and each word, so a change of one has to fail here.
const DOCUMENTED: &[DocumentedSetting] = &[
    open("explore_model", AskPolicy::UpFront, MODELS),
    open("trace_model", AskPolicy::UpFront, MODELS),
    open("judge_model", AskPolicy::UpFront, MODELS),
    open("developer_model", AskPolicy::UpFront, MODELS),
    open("base_branch", AskPolicy::UpFront, &["main", "release/3.x"]),
    listed(
        "merge_style",
        &["squash", "fast-forward", "merge-commit", "skill"],
    ),
    listed("ci_provider", &["github", "local", "skill", "none"]),
    open("ci_trigger_instructions", AskPolicy::OnDemand, PROSE),
    listed("ticket_tracker", &["github", "skill", "other", "none"]),
    listed("milestone_close_policy", &["always", "ask", "never"]),
    open("pull_request_reviewer", AskPolicy::UpFront, PROSE),
    open("git_naming_convention", AskPolicy::UpFront, PROSE),
    open("pull_request_body_format", AskPolicy::UpFront, PROSE),
    open("pre_commit_checks", AskPolicy::UpFront, PROSE),
    open("ticket_tracker_skill", AskPolicy::UpFront, SKILLS),
    open("pull_request_skill", AskPolicy::UpFront, SKILLS),
    open("ci_skill", AskPolicy::UpFront, SKILLS),
    open("merge_skill", AskPolicy::UpFront, SKILLS),
    open("milestone_order", AskPolicy::OnDemand, PROSE),
    open("rule_conflict_resolutions", AskPolicy::OnDemand, PROSE),
    open("public_api_consumers", AskPolicy::OnDemand, PROSE),
];

#[test]
fn the_settings_are_those_of_the_stages_document() {
    // The set of settings is small and fixed, so the test goes through all of
    // it and draws nothing.
    let names: Vec<_> = ALL_SETTINGS.iter().map(|s| s.name).collect();
    let documented: Vec<_> = DOCUMENTED.iter().map(|d| d.name).collect();
    assert_eq!(names, documented);
    // Two settings of one name in both lists would pass the comparison above.
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());

    for (s, d) in ALL_SETTINGS.iter().zip(DOCUMENTED) {
        assert_eq!(s.attributes.ask_policy, d.ask_policy, "{}", d.name);
        for text in d.texts {
            assert!((s.parse)(text).is_some(), "{} takes `{text}`", d.name);
        }
        let words = if d.listed { d.texts } else { &[] };
        assert_eq!((s.choices)(), words, "{}", d.name);
    }
}
