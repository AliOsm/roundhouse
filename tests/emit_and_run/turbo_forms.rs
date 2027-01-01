//! The forms a broadcast takes, on CRuby.

use super::turbo_forms_contract as contract;

#[test]
fn a_broadcast_is_written_each_way() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
