use super::date_from_parts_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_date_is_made_of_a_list_of_parts() {
    app().run_test(TEST).assert_passes();
}

/// Ruby raises for each: a part that is no number, and more than a Date takes.
#[test]
fn parts_a_date_does_not_take_are_reported() {
    for body in [
        "Date.new(*[\"2026\", \"2\"])",
        "Date.new(2026, *[\"2\"])",
        "Date.new(1, 2, 3, 4, *[5])",
    ] {
        let (_emitted, errors) = app()
            .write("app/controllers/loans_controller.rb", &format!("class LoansController < ApplicationController\n  def index\n    render plain: {body}.iso8601\n  end\nend\n"))
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("`new` on Date")),
            "{body}: {errors:?}"
        );
    }
}
