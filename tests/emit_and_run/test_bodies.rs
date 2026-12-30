//! ActiveSupport's and Active Record's calls written in a test.

use super::test_bodies_contract as contract;

#[test]
fn a_tests_own_calls_answer_as_an_apps() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
