//! `suppressing_turbo_broadcasts`, on CRuby.

use super::turbo_suppress_contract as contract;

#[test]
fn a_class_is_kept_quiet_and_no_other() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
