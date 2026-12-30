//! `render turbo_stream:` with each form of the builder.

use super::controller_turbo_streams_contract as contract;

#[test]
fn a_controller_renders_each_stream() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}
