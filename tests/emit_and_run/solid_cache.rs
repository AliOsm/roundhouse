//! The Ruby lane of `support/solid_cache_app.rs`.

use super::solid_cache_app::{TEST, app, own_database};

#[test]
fn rails_cache_keeps_its_rows_in_the_apps_database() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn rails_cache_keeps_its_rows_in_a_database_of_its_own() {
    own_database().run_test(TEST).assert_passes();
}
