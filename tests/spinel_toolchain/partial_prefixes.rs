//! The native half of `emit_and_run::partial_prefixes`.

use super::partial_prefixes_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_name_without_a_directory_is_looked_up_for_the_controller_natively() {
    app().run_spin_test(TEST).assert_passes();
}
