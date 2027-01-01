use super::before_commit_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_before_commit_runs_where_rails_runs_it() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn a_form_it_does_not_read_is_reported() {
    for call in ["before_commit { |loan| loan.name }", "before_commit :settle, prepend: true", "before_commit { return if name }", "before_commit { next if name }", "before_commit { word = name }", "before_commit :settle, if: -> { next true if name }", "before_commit :settle, :settle", "before_commit { begin; name.upcase; rescue NoMethodError => error; nil; end }"] {
        let loan = format!("class Loan < ApplicationRecord\n  {call}\n\n  def settle\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/loan.rb", &loan).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("before_commit")), "{call}: {errors:?}");
    }
}

#[test]
fn a_target_without_the_runtime_for_it_reports_it() {
    let around = "class Card < ApplicationRecord\n  around_save :noted\n\n  def noted\n    yield\n  end\nend\n";
    for target in [BuildTarget::Typescript, BuildTarget::Rust] {
        let (_emitted, errors) = app().write("app/models/card.rb", around).emit(target);
        for what in ["before_commit in the body of `Loan`", "around callbacks in the body of `Card`"] {
            assert!(errors.iter().any(|e| e.contains(what)), "{what}: {errors:?}");
        }
    }
}
