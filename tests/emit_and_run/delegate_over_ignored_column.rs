use super::delegate_over_ignored_column_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_delegate_answers_for_an_ignored_column() {
    app().run_test(TEST).assert_passes();
}

/// One that is not ignored keeps its reader for `self[:pages]`, which is not modeled beside a delegate of its name.
#[test]
fn a_delegate_over_a_column_still_read_is_reported() {
    let loan = "class Loan < ApplicationRecord\n  has_one :card\n  delegate :pages, to: :card, allow_nil: true\nend\n";
    let (_emitted, errors) = app().write("app/models/loan.rb", loan).emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("delegate")), "{errors:?}");
}

/// A subclass on the same table that ignores the column says nothing of its parent, whichever is looked at first.
#[test]
fn a_subclass_that_ignores_a_column_leaves_it_to_its_parent() {
    for old in ["ACard", "ZCard"] {
        let loan = format!(
            "class Loan < ApplicationRecord\n  self.ignored_columns += %w[pages]\n\n  has_one :old, class_name: \"{old}\"\n  has_one :card\n  delegate :pages, to: :card, allow_nil: true\nend\n"
        );
        let (_emitted, errors) = app()
            .write("app/models/loan.rb", &loan)
            .write(&format!("app/models/{}_card.rb", &old[..1].to_lowercase()), &format!("class {old} < Card\n  self.ignored_columns += %w[pages]\nend\n"))
            .emit(BuildTarget::Ruby);
        assert!(!errors.iter().any(|e| e.contains("delegate")), "{old}: {errors:?}");
    }
}
