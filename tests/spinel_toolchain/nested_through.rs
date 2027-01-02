//! The native half of `emit_and_run::nested_through`.

use super::nested_through_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn nested_attributes_write_a_joined_list_and_its_rows_natively() {
    app().run_spin_test(TEST).assert_passes();
}
