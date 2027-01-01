//! The Spinel lane of `support/solid_queue_store_app.rs`.

use super::solid_queue_store_app::{APP_DATABASE, OWN_DATABASE, app_database, own_database};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jobs_are_kept_in_a_database_of_the_queues_own_on_spinel() {
    own_database().run_spinel_with_db(OWN_DATABASE).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jobs_are_kept_in_the_apps_database_on_spinel() {
    app_database().run_spinel_with_db(APP_DATABASE).assert_passes();
}
