//! The native half of `emit_and_run::nested_save_retry`.

use super::nested_save_retry_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_child_whose_save_raised_is_saved_with_the_next_natively() {
    app().run_spin_test(TEST).assert_passes();
}
