//! Native Spinel half of `emit_and_run::useragent_version_port`.

use super::useragent_version_port_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn useragent_bot_and_version_port_run_natively_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
