//! The native half of `emit_and_run::bigdecimal_methods`.

use super::bigdecimal_methods_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_bigdecimal_answers_as_ruby_does_natively() {
    app().run_spin_test(TEST).assert_passes();
}
