//! How many broadcasts a test asks for.

use super::turbo_counts_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_test_counts_broadcasts_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
