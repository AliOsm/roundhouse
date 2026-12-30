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
