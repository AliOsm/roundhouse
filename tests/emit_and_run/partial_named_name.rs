//! A partial named as a module's own method, on CRuby.

use super::partial_named_name_contract as contract;

#[test]
fn a_partial_named_name_renders() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
