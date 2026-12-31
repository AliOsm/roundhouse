//! turbo-rails' helpers in a view, each way they are written.

use super::turbo_view_helpers_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_views_turbo_helpers_answer_as_rails_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
