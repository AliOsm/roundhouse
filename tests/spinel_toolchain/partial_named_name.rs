//! A partial named as a module's own method, compiled natively: the build was refused.

use super::partial_named_name_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_partial_named_name_renders_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
