//! The native half of `emit_and_run::attr_readonly`.

use super::attr_readonly_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_read_only_column_is_written_once_natively() {
    app().run_spin_test(TEST).assert_passes();
}
