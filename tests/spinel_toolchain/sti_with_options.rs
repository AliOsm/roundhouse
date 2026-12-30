//! The native half of `emit_and_run::sti_with_options`.

use super::sti_with_options_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_subclass_keeps_the_validations_under_with_options_natively() {
    app().run_spin_test(TEST).assert_passes();
}
