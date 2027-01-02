//! `support/undecided_owner_argument_app.rs` on the Ruby target.

use super::undecided_owner_argument_app::{TEST, app};

#[test]
fn a_query_on_one_of_two_owners_is_passed_as_a_relation() {
    app().run_test(TEST).assert_passes();
}

/// A scope that cannot be written out beside the query leaves the argument refused.
#[test]
fn an_owner_whose_scope_cannot_be_written_out_is_refused() {
    let (_, errors) = app()
        .write(
            "app/models/reader.rb",
            "class Reader < ApplicationRecord\n  has_many :loans\n  has_many :late_loans, -> { where(\"title > ?\", \"b\".dup) }, class_name: \"Loan\"\nend\n",
        )
        .emit(roundhouse::project::BuildTarget::Spinel);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("records passed as a relation")),
        "{errors:#?}"
    );
}
