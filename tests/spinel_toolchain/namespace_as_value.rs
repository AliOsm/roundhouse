//! The native half of `emit_and_run::namespace_as_value`.

use super::namespace_as_value_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_module_of_classes_is_read_as_a_value_natively() {
    app().run_spin_test(TEST).assert_passes();
}
