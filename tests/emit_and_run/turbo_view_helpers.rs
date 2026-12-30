//! turbo-rails' helpers in a view, each way they are written.

use super::turbo_view_helpers_contract as contract;

#[test]
fn a_views_turbo_helpers_answer_as_rails() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
