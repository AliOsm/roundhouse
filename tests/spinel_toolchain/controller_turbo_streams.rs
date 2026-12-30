//! `render turbo_stream:` with each form of the builder.

use super::controller_turbo_streams_contract as contract;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_controller_renders_each_stream_natively() {
    contract::overlay().run_spin_test(contract::TEST).assert_passes();
}
