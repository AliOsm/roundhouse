//! The native half of `emit_and_run::turbo_frame_splat`.

use super::turbo_frame_splat_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_frame_takes_splatted_attributes_natively() {
    app().run_spin_test(TEST).assert_passes();
}
