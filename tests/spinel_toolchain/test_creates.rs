//! A test's own `create` of an Array of rows, or with a block.

use super::test_creates_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_test_creates_rows_and_runs_a_block_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
