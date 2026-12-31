//! The native half of `emit_and_run::field_of_many_columns`.

use super::field_of_many_columns_app::app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_field_of_any_column_is_written_as_that_columns_kind_natively() {
    app()
        .run_spin_test("test/controllers/cards_controller_test.rb")
        .assert_passes();
}
