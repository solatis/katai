//! The tests of the table of steps, on the table of test steps. No caller
//! of the table exists yet, and the table is the logic of a state machine,
//! so the tests are unit tests of its functions.

use super::test_stage::TestStage;
use super::{Stage, Target, Visibility, parse_target, step_named};

#[test]
fn names_round_trip() {
    for s in TestStage::STEPS {
        let row = TestStage::row(*s);
        assert_eq!(step_named::<TestStage>(row.name), Some(*s), "{}", row.name);
        if row.visibility == Visibility::Public {
            assert_eq!(
                parse_target::<TestStage>(row.name),
                Ok(Target::Step(*s)),
                "{}",
                row.name
            );
        }
    }
    assert_eq!(parse_target::<TestStage>("open"), Ok(Target::Open));
}
