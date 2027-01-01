//! `field_of_many_columns_app` on CRuby.

use super::field_of_many_columns_app::app;

#[test]
fn a_field_of_any_column_is_written_as_that_columns_kind() {
    app()
        .run_test("test/controllers/cards_controller_test.rb")
        .assert_passes();
}
