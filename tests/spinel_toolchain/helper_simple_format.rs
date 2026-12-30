//! The native half of `emit_and_run::helper_simple_format`.

use super::helper_simple_format_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_helper_formats_a_text_natively() {
    app().run_spin_test(TEST).assert_passes();
}
