//! `support/nested_through_app.rs` on the Ruby target.

use super::nested_through_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn nested_attributes_write_a_joined_list_and_its_rows() {
    app().run_test(TEST).assert_passes();
}

/// A list whose rows are not written here, one through another join, keeps the declaration reported.
#[test]
fn a_list_rails_reads_only_is_reported() {
    let (_emitted, errors) = app()
        .edit(
            "app/models/reader.rb",
            "  has_many :books, -> { order(:id) }, through: :loans\n",
            "  has_many :books, -> { order(:id) }, through: :loans\n  has_many :other_loans, through: :books, source: :loans\n  accepts_nested_attributes_for :other_loans\n",
        )
        .emit(BuildTarget::Ruby);
    let named = |e: &String| {
        e.contains("`accepts_nested_attributes_for` in the body of `Reader` is not modelled")
    };
    assert_eq!(errors.iter().filter(|e| named(e)).count(), 1, "{errors:?}");
}
