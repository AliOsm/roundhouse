//! `broadcasts` and `broadcasts_to` with what they render.

use super::broadcasts_declared_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_models_broadcasts_render_what_they_name_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
