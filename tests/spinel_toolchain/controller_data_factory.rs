//! The Spinel twin of `tests/emit_and_run/controller_data_factory.rs`.

use super::controller_data_factory_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn controller_body_factory_executes_natively_with_its_sidecar() {
    let run = contract::overlay().run_spinel_with_rbs(contract::ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("controller Data factory contract passed"), "{}", run.stdout);
}
