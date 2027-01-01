//! The native half of `emit_and_run::core_method_gaps`.

use super::core_method_gaps_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn core_methods_answer_as_ruby_natively() {
    app().run_spin_test(TEST).assert_passes();
}
