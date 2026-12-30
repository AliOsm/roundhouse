//! `suppressing_turbo_broadcasts`, compiled natively. The CRuby twin is `emit_and_run/turbo_suppress.rs`.

use super::turbo_suppress_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_class_is_kept_quiet_and_no_other_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
