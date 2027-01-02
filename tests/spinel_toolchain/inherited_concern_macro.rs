//! The native half of `emit_and_run::inherited_concern_macro`.

use super::inherited_concern_macro_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_macro_of_the_base_models_concern_declares_on_the_model_that_calls_it_natively() {
    app().run_spin_test(TEST).assert_passes();
}
