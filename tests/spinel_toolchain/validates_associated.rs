//! The native half of `emit_and_run::validates_associated`.

use super::validates_associated_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_record_is_as_valid_as_the_ones_it_names_natively() {
    app().run_spin_test(TEST).assert_passes();
}
