//! The test of the text that starts a subagent. The test of the step engine that
//! prints every step of the test stage covers the wait.

use super::*;
use crate::event::Effort;
use crate::settings::parse_subagent_model;
use crate::stage_settings::SettingScope;
use proptest::prelude::*;

/// Draws the owner's choice for a role. The first value is true where they chose
/// the session's own model and false where they named one. The second is the
/// effort, or `None` where they chose none.
fn drawn_choice() -> impl Strategy<Value = (bool, Option<Effort>)> {
    let effort = proptest::sample::select(Effort::ALL);
    (any::<bool>(), proptest::option::of(effort))
}

proptest! {
    #[test]
    fn a_subagent_gets_its_prompt_unchanged_and_starts_on_the_model_and_effort_of_its_own_role_where_the_session_can_pass_them(
        role in proptest::sample::select(SubagentRole::ALL),
        // A template that escapes HTML would change these signs.
        lines in proptest::collection::vec("[a-z<>&\"'` ]{1,20}", 1..4),
        can_pass_model in any::<bool>(),
        choices in proptest::collection::vec(
            proptest::option::of(drawn_choice()),
            SubagentRole::ALL.len(),
        ),
    ) {
        // Each role gets a model with a name of its own, so that the model of
        // another role in the text shows.
        let model_name = |r: SubagentRole| format!("model-of-{}", r.word());
        let mut settings = LayeredSettings::default();
        // What the session reads where the owner chose nothing for the role.
        let mut expected_model = "your own model".to_owned();
        let mut expected_effort = "your own effort".to_owned();
        for (&r, choice) in SubagentRole::ALL.iter().zip(choices) {
            let Some((is_session, effort)) = choice else { continue };
            let name = if is_session { "session".to_owned() } else { model_name(r) };
            let model = parse_subagent_model(&name).expect("the name is one word");
            settings
                .insert(SettingScope::Owner, model_setting(r), RoleModel { model, effort })
                .expect("the owner may give the model of a role");
            if r == role {
                if !is_session {
                    expected_model = format!("the model `{name}`");
                }
                if let Some(e) = effort {
                    expected_effort = format!("the effort `{}`", e.word());
                }
            }
        }
        let capabilities: BTreeSet<Capability> =
            can_pass_model.then_some(Capability::SubagentModelOverride).into_iter().collect();
        let prompt = lines.join("\n");
        let spec = SubagentSpec { name: "katai-reader", role, prompt: &prompt };

        let texts = format_subagent_start(&spec, &settings, &capabilities);

        let (start, model) = texts.split_first().expect("the start has a text");
        let tagged = format!("<subagent_prompt>\n{prompt}\n</subagent_prompt>");
        prop_assert!(start.contains(&tagged), "{}", start);

        // The second text is there only for a session that can pass a model. The
        // phrase says which value is the model and which the effort, so a model of
        // another role, or a model that is called an effort, shows.
        prop_assert_eq!(model.len(), usize::from(can_pass_model));
        for text in model {
            let expected = format!("{expected_model} at {expected_effort}");
            prop_assert!(text.contains(&expected), "{}", text);
        }
    }
}
