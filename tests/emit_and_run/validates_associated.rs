use super::validates_associated_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_record_is_as_valid_as_the_ones_it_names() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn what_it_does_not_run_is_reported() {
    let desk = |call: &str| format!("class Desk < ApplicationRecord\n  belongs_to :shelf, optional: true\n\n  {call}\nend\n");
    for (call, target) in [
        ("validates_associated :shelf", BuildTarget::Typescript),
        ("validates_associated :drawer", BuildTarget::Ruby),
        ("validates_associated :shelf, strict: true", BuildTarget::Ruby),
    ] {
        let (_emitted, errors) = app().write("app/models/desk.rb", &desk(call)).emit(target);
        assert!(errors.iter().any(|e| e.contains("validates_associated") && e.contains("Desk")), "{call}: {errors:?}");
    }
}
