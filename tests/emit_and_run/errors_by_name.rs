use super::errors_by_name_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn errors_are_asked_by_a_computed_name() {
    app().run_test(TEST).assert_passes();
}

/// The helper is in a file no strict target loads; a field written out is still grounded there.
#[test]
fn strict_targets_report_the_computed_name() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains(
            "ActiveSupport.errors_where is only available on the ruby family and spinel"
        )),
        "{errors:?}"
    );
}

/// Rails compares a String with the Symbol the error holds, so it never matches.
#[test]
fn an_error_matched_by_a_string_is_reported() {
    let loan = "class Loan < ApplicationRecord\n  def told = errors.map { |error| error.match?(\"shelf\") }\nend\n";
    let (_emitted, errors) = app()
        .write("app/models/loan.rb", loan)
        .write(TEST, "")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("match?")), "{errors:?}");
}
