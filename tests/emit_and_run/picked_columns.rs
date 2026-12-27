//! Columns named by a String the program holds; the Spinel twin is `tests/spinel_toolchain/picked_columns.rs`.

use super::picked_columns_app;

#[test]
fn a_picked_column_is_read_as_rails_reads_it() {
    picked_columns_app::app().run_test(picked_columns_app::TEST_PATH).assert_passes();
}
