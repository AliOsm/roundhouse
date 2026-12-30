//! The native half of `emit_and_run::current_page_in_helper`.

use super::current_page_in_helper_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_helper_asks_for_the_current_page_natively() {
    app().run_spin_test(TEST).assert_passes();
}
