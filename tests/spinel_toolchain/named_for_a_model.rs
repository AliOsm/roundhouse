//! The native half of `emit_and_run::named_for_a_model`.

use super::named_for_a_model_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_hash_named_for_a_model_is_read_as_the_hash_it_is_natively() {
    app().run_spin_test(TEST).assert_passes();
}
