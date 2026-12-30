//! turbo-rails' helpers called bare in an `ActionView::TestCase`.

use super::view_test_calls_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_view_test_calls_the_helpers_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
