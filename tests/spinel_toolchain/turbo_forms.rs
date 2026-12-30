//! The forms a broadcast takes, compiled natively. The CRuby twin is `emit_and_run/turbo_forms.rs`.

use super::turbo_forms_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_broadcast_is_written_each_way_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
