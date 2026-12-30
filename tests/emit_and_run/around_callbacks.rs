use super::around_callbacks_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_around_callback_runs_where_rails_runs_it() {
    app().run_test(TEST).assert_passes();
}

/// A save inside a `rescue`, one that may not happen, and one whose answer is read.
#[test]
fn a_yield_that_does_not_split_the_method_is_reported() {
    for body in ["begin\n      yield\n    rescue ArgumentError\n      nil\n    end", "return if name.nil?\n    yield", "yield if name", "saved = yield\n    saved"] {
        let loan = format!("class Loan < ApplicationRecord\n  around_save :wrap\n\n  def wrap\n    {body}\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/loan.rb", &loan).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("around_save")), "{body}: {errors:?}");
    }
}
