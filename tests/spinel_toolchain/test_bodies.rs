//! ActiveSupport's and Active Record's calls written in a test.

use super::test_bodies_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_tests_own_calls_answer_as_an_apps_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
