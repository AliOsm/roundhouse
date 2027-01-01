//! The Spinel lane of `support/solid_cache_app.rs`.

use super::solid_cache_app::{TEST, app, own_database};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rails_cache_keeps_its_rows_in_the_apps_database_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn rails_cache_keeps_its_rows_in_a_database_of_its_own_on_spinel() {
    own_database().run_spin_test(TEST).assert_passes();
}
