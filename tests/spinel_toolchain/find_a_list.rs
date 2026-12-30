//! The native half of `emit_and_run::find_a_list`.

use super::find_a_list_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_model_finds_by_a_list_natively() {
    app().run_spin_test(TEST).assert_passes();
}
