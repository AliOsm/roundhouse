//! A stream's target that the request gives, escaped.

use super::turbo_target_escape_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_given_target_is_escaped_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
