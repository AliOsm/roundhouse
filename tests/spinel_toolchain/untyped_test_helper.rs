//! The native half of `emit_and_run::untyped_test_helper`: declared `-> nil`, a helper answered nil there.

use super::untyped_test_helper_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_tests_helper_answers_what_its_body_does_natively() {
    app().run_spin_test(TEST).assert_passes();
}
