//! The native half of `emit_and_run::record_in_json_arm`.

use super::record_in_json_arm_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_json_arm_renders_a_record_no_writer_covers_natively() {
    app().run_spin_test(TEST).assert_passes();
}
