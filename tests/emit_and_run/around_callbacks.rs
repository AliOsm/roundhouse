use super::around_callbacks_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn an_around_callback_runs_where_rails_runs_it() {
    app().run_test(TEST).assert_passes();
}

/// A save inside a `rescue`, one that may not happen, and one whose answer is read.
#[test]
fn a_yield_that_does_not_split_the_method_is_reported() {
    for body in ["begin\n      yield\n    rescue ArgumentError\n      nil\n    end", "return if name.nil?\n    yield", "yield if name", "saved = yield\n    saved", "begin\n      name.upcase\n    rescue => error\n      nil\n    end\n    yield\n    error",
        "count = 0\n    bump = -> { count += 1 }\n    yield\n    bump.call\n    count", "count = 0\n    bump = proc { count += 1 }\n    yield\n    bump.call", "raise ArgumentError unless block_given?\n    yield"] {
        let loan = format!("class Loan < ApplicationRecord\n  around_save :wrap\n\n  def wrap\n    {body}\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/loan.rb", &loan).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("around_save")), "{body}: {errors:?}");
    }
}

#[test]
fn a_condition_that_needs_its_own_scope_is_reported() {
    for condition in ["-> { next true if name }", "-> { word = name; word }"] {
        let loan = format!("class Loan < ApplicationRecord\n  around_save :wrap, if: {condition}\n\n  def wrap\n    yield\n  end\nend\n");
        let (_emitted, errors) = app().write("app/models/loan.rb", &loan).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("around_save")), "{condition}: {errors:?}");
    }
}

/// Rails calls a subclass's own `wrap`, and runs a parent's `after_save` once the child's around is left.
#[test]
fn one_beside_a_relatives_callbacks_is_reported() {
    let wrap = "  def wrap\n    yield\n  end\n";
    for (loan, child) in [
        (format!("class Loan < ApplicationRecord\n  around_save :wrap\n\n{wrap}end\n"), format!("class LongLoan < Loan\n{wrap}end\n")),
        ("class Loan < ApplicationRecord\n  after_save { name }\nend\n".to_string(), format!("class LongLoan < Loan\n  around_save :wrap\n\n{wrap}end\n")),
        (
            "class Loan < ApplicationRecord\n  around_create :born\n\n  def born\n    yield\n  end\nend\n".to_string(),
            format!("class LongLoan < Loan\n  around_save :wrap\n\n{wrap}end\n"),
        ),
    ] {
        let (_emitted, errors) = app()
            .edit("db/schema.rb", "create_table \"loans\" do |t|\n", "create_table \"loans\" do |t|\n    t.string \"type\"\n")
            .write("app/models/loan.rb", &loan)
            .write("app/models/long_loan.rb", &child)
            .emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("around_save")), "{loan}{child}: {errors:?}");
    }
}
