//! A stream's target that the request gives, escaped.

use super::turbo_target_escape_contract as contract;

#[test]
fn a_given_target_is_escaped() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}

/// TypeScript's own `Broadcasts` writes the target as given; the Ruby family's escapes it.
#[test]
fn a_strict_target_is_given_an_escaped_one() {
    let (emitted, errors) = contract::overlay().emit(roundhouse::project::BuildTarget::Typescript);
    assert!(errors.is_empty(), "{errors:?}");
    let controller = std::fs::read_to_string(emitted.join("app/controllers/slots_controller.ts")).expect("the controller");
    assert!(controller.contains("ViewHelpers.html_escape(`slot_${"), "{controller}");
}
