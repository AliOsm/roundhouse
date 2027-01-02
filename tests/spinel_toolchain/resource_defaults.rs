//! The native half of `emit_and_run::resource_defaults`.

use super::resource_defaults_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_resources_defaults_reach_every_route_it_draws_natively() {
    app().run_spin_test(TEST).assert_passes();
}
