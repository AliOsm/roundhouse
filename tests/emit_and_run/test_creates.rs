//! A test's own `create` of an Array of rows, or with a block.

use super::test_creates_contract as contract;

#[test]
fn a_test_creates_rows_and_runs_a_block() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
