//! The tests of the read of the calling session. They give the pure read
//! its values, because the environment of `cargo test` may itself be an
//! agent's session.

use super::*;
use proptest::prelude::*;

/// Each agent's session variable and its name in an event, written out
/// here, so that a test fails where an adapter returns another value.
const AGENTS: [(&str, &str); 2] = [
    ("CLAUDE_CODE_SESSION_ID", "claude-code"),
    ("CODEX_SESSION_ID", "codex"),
];

/// What a drawn variable holds.
#[derive(Clone, Debug)]
enum Drawn {
    Unset,
    Empty,
    Id(String),
}

fn any_kind() -> impl Strategy<Value = Drawn> {
    prop_oneof![
        Just(Drawn::Unset),
        Just(Drawn::Empty),
        // An id has the characters of the agents' ids, such as `01a278fa-`,
        // and at least one of them, so it never equals the empty value. 40
        // leaves room for a UUID of 36.
        "[0-9a-f-]{1,40}".prop_map(Drawn::Id),
    ]
}

fn raw(d: &Drawn) -> Option<OsString> {
    match d {
        Drawn::Unset => None,
        Drawn::Empty => Some(OsString::new()),
        Drawn::Id(id) => Some(OsString::from(id)),
    }
}

/// Pairs each adapter with the value in `values` whose variable name equals
/// the adapter's session variable. Panics where no name in `values` equals
/// it, so an adapter that returns another variable fails the test.
fn given(values: &[(&str, Option<OsString>)]) -> Vec<(&'static dyn Adapter, Option<OsString>)> {
    ADAPTERS
        .into_iter()
        .map(|a| {
            let (_, v) = values
                .iter()
                .find(|(variable, _)| *variable == a.session_variable())
                .expect("each adapter's variable has a value");
            (a, v.clone())
        })
        .collect()
}

/// Builds the expected session of the agent named `name` with the id `id`,
/// with no version, model or effort. The test writes it out, so that the
/// expected value does not come from `session_of`, which the test checks.
fn session(name: &str, id: &str) -> Agent {
    Agent {
        name: name.to_owned(),
        session: id.to_owned(),
        version: None,
        model: None,
        effort: None,
    }
}

proptest! {
    #[test]
    fn the_variables_set_name_the_calling_session(kinds in (any_kind(), any_kind())) {
        let drawn = [kinds.0, kinds.1];
        // Each row of `AGENTS` gets the drawn kind at its place, as the raw
        // value of its variable.
        let values: Vec<(&str, Option<OsString>)> = AGENTS
            .iter()
            .zip(&drawn)
            .map(|((variable, _), d)| (*variable, raw(d)))
            .collect();
        // The rows whose drawn kind is an id expect a session. The test reads
        // that from the kind, and does not check the raw value for an empty
        // text as `calling_session` does.
        let ids: Vec<(&str, &str)> = AGENTS
            .iter()
            .zip(&drawn)
            .filter_map(|((_, name), d)| match d {
                Drawn::Id(id) => Some((*name, id.as_str())),
                Drawn::Unset | Drawn::Empty => None,
            })
            .collect();
        // The number of ids decides the result: none gives no session, one
        // gives its session, and two are refused.
        match (ids.as_slice(), calling_session(given(&values))) {
            ([], Ok(None)) => {}
            ([(name, id)], Ok(Some(got))) => prop_assert_eq!(got, session(name, id)),
            // Both rows hold an id, and the refusal names the agents in the
            // order of `ADAPTERS`.
            ([_, _], Err(SessionError::SeveralAgents { agents })) => {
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
    let alone = calling_session(given(&[
        ("CLAUDE_CODE_SESSION_ID", Some(not_utf8())),
        ("CODEX_SESSION_ID", None),
    ]));
    assert!(matches!(alone, Ok(None)), "{alone:?}");
    let beside = calling_session(given(&[
        ("CLAUDE_CODE_SESSION_ID", Some(not_utf8())),
        ("CODEX_SESSION_ID", Some(OsString::from("01a278fa"))),
    ]));
    assert_eq!(beside.unwrap(), Some(session("codex", "01a278fa")));
}
