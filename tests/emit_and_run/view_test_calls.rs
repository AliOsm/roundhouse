//! turbo-rails' helpers called bare in an `ActionView::TestCase`.

use super::view_test_calls_contract as contract;

#[test]
fn a_view_test_calls_the_helpers() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
