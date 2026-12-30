use super::before_commit_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_before_commit_runs_where_rails_runs_it() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn a_form_it_does_not_read_is_reported() {
    for call in ["before_commit { |loan| loan.name }", "before_commit :settle, prepend: true", "before_commit { return if name }"] {
        let loan = format!("class Loan < ApplicationRecord\n  {call}\n\n  def settle\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/loan.rb", &loan).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("before_commit")), "{call}: {errors:?}");
    }
}
