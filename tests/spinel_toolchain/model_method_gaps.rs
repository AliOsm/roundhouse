//! The native half of `emit_and_run::model_method_gaps`.

use super::model_method_gaps_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_model_answers_what_rails_gives_it_natively() {
    app().run_spin_test(TEST).assert_passes();
}
