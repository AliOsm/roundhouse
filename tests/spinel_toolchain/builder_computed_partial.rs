//! The native half of `emit_and_run::builder_computed_partial`.

use super::builder_computed_partial_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_partial_named_at_run_time_is_handed_the_builder_natively() {
    app().run_spin_test(TEST).assert_passes();
}
