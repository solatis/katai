//! The tests of the read of the calling session. They give the pure read
//! its values, because the environment of `cargo test` may itself be an
//! agent's session.

use super::*;
use proptest::prelude::*;

/// Each agent with its session variable and its name in an event, written
/// out here, so that a test fails where `CodingAgent` returns another value.
const AGENTS: [(&str, CodingAgent, &str); 2] = [
    (
        "CLAUDE_CODE_SESSION_ID",
        CodingAgent::ClaudeCode,
        "claude-code",
    ),
    ("CODEX_SESSION_ID", CodingAgent::Codex, "codex"),
];

/// What a drawn variable holds.
#[derive(Clone, Debug)]
enum DrawnValue {
    Unset,
    Empty,
    Id(String),
}

fn drawn_value() -> impl Strategy<Value = DrawnValue> {
    prop_oneof![
        Just(DrawnValue::Unset),
        Just(DrawnValue::Empty),
        // An id has the characters of the agents' ids, such as `01a278fa-`,
        // and at least one of them, so it never equals the empty value. 40
        // leaves room for a UUID of 36.
        "[0-9a-f-]{1,40}".prop_map(DrawnValue::Id),
    ]
}

fn env_value_of(d: &DrawnValue) -> Option<OsString> {
    match d {
        DrawnValue::Unset => None,
        DrawnValue::Empty => Some(OsString::new()),
        DrawnValue::Id(id) => Some(OsString::from(id)),
    }
}

/// Pairs each agent with the value in `values` whose variable name equals
/// the agent's session variable. Panics where no name in `values` equals
/// it, so an agent that returns another variable fails the test.
fn agents_with_values(values: &[(&str, Option<OsString>)]) -> Vec<(CodingAgent, Option<OsString>)> {
    CodingAgent::ALL
        .iter()
        .map(|&a| {
            let (_, v) = values
                .iter()
                .find(|(variable, _)| *variable == a.session_variable())
                .expect("each agent's variable has a value");
            (a, v.clone())
        })
        .collect()
}

/// Builds the expected session of `agent` with the id `id`.
fn expected_session(agent: CodingAgent, id: &str) -> CallingSession {
    CallingSession {
        agent,
        id: id.to_owned(),
    }
}

proptest! {
    #[test]
    fn the_variables_set_name_the_calling_session(kinds in (drawn_value(), drawn_value())) {
        let drawn = [kinds.0, kinds.1];
        // Each row of `AGENTS` gets the drawn kind at its index, as the
        // environment value of its variable.
        let values: Vec<(&str, Option<OsString>)> = AGENTS
            .iter()
            .zip(&drawn)
            .map(|((variable, _, _), d)| (*variable, env_value_of(d)))
            .collect();
        // The rows whose drawn kind is an id expect a session. The test reads
        // that from the kind, and does not check the environment value for an
        // empty text as `calling_session` does.
        let ids: Vec<(CodingAgent, &str, &str)> = AGENTS
            .iter()
            .zip(&drawn)
            .filter_map(|((_, agent, name), d)| match d {
                DrawnValue::Id(id) => Some((*agent, *name, id.as_str())),
                DrawnValue::Unset | DrawnValue::Empty => None,
            })
            .collect();
        // The number of ids decides the result: none gives no session, one
        // gives its session, and two are refused.
        match (ids.as_slice(), calling_session(agents_with_values(&values))) {
            ([], Ok(None)) => {}
            ([(agent, name, id)], Ok(Some(got))) => {
                prop_assert_eq!(got.agent.word(), *name);
                prop_assert_eq!(got, expected_session(*agent, id));
            }
            // Both rows hold an id, and the refusal names the agents in the
            // order of `CodingAgent::ALL`.
            ([_, _], Err(SessionError::AmbiguousSession { agents })) => {
                prop_assert_eq!(agents, vec!["claude-code", "codex"]);
            }
            (ids, got) => prop_assert!(false, "the ids {ids:?} gave {got:?}"),
        }
    }
}

#[cfg(unix)]
fn not_utf8() -> OsString {
    use std::os::unix::ffi::OsStringExt as _;
    // 0xff is no byte of any UTF-8 text.
    OsString::from_vec(vec![0xff])
}

#[cfg(windows)]
fn not_utf8() -> OsString {
    use std::os::windows::ffi::OsStringExt as _;
    // A lone surrogate, which no UTF-8 text holds.
    OsString::from_wide(&[0xd800])
}

#[test]
fn a_value_that_is_not_utf8_names_no_session() {
    let alone = calling_session(agents_with_values(&[
        ("CLAUDE_CODE_SESSION_ID", Some(not_utf8())),
        ("CODEX_SESSION_ID", None),
    ]));
    assert!(matches!(alone, Ok(None)), "{alone:?}");
    let beside = calling_session(agents_with_values(&[
        ("CLAUDE_CODE_SESSION_ID", Some(not_utf8())),
        ("CODEX_SESSION_ID", Some(OsString::from("01a278fa"))),
    ]));
    assert_eq!(
        beside.unwrap(),
        Some(expected_session(CodingAgent::Codex, "01a278fa"))
    );
}
