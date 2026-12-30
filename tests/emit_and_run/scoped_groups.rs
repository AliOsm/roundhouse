use super::scoped_groups_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_scope_keeps_the_groups_and_a_record_tells_its_changes() {
    app().run_test(TEST).assert_passes();
}

fn asked(target: BuildTarget, call: &str) -> Vec<String> {
    let model =
        format!("class Loan < ApplicationRecord\n  def self.asked\n    {call}\n  end\nend\n");
    app()
        .write("app/models/loan.rb", &model)
        .write(TEST, "")
        .emit(target)
        .1
}

#[test]
fn strict_targets_report_the_new_id() {
    let errors = asked(BuildTarget::Rust, "Loan.new.saved_change_to_id");
    assert!(
        errors.iter().any(|e| e.contains("saved_change_to_id")),
        "{errors:?}"
    );
}
