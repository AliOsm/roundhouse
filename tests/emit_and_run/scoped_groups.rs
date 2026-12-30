use super::scoped_groups_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_scope_keeps_the_groups_and_a_record_tells_its_changes() {
    app().run_test(TEST).assert_passes();
}

fn asked(target: BuildTarget, call: &str) -> Vec<String> {
    let model = format!(
        "class Loan < ApplicationRecord\n  enum :day, {{ first: \"a\", second: \"b\" }}\n  scope :charged, -> {{ where.not(fee: nil) }}\n  scope :daily, -> {{ group(:day) }}\n\n  def self.asked\n    {call}\n  end\nend\n"
    );
    app()
        .write("app/models/loan.rb", &model)
        .write(TEST, "")
        .emit(target)
        .1
}

/// The runtime's Hash is keyed by the stored value there, where Rails' is by the label.
#[test]
fn spinel_reports_a_scope_that_groups_by_an_enum() {
    for call in [
        "daily.sum(:fee)",
        "charged.daily.count",
        "group(:day).charged.count",
    ] {
        let errors = asked(BuildTarget::Spinel, call);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("labels of the enum `day`")),
            "{call}: {errors:?}"
        );
    }
}

#[test]
fn strict_targets_report_the_new_id() {
    let errors = asked(BuildTarget::Rust, "new.saved_change_to_id");
    assert!(
        errors.iter().any(|e| e.contains("saved_change_to_id")),
        "{errors:?}"
    );
}
