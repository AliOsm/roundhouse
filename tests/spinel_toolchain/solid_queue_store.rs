//! The Spinel lane of `support/solid_queue_store_app.rs`.

use super::solid_queue_store_app::{APP_DATABASE, LIMITS, OWN_DATABASE, app_database, limited, own_database};

// Not `run_spinel_with_db`: each connection to ":memory:" is a database of its own, and a job runs on another than the script's.
fn over_a_file(name: &str, script: &str) -> String {
    format!(
        "FileUtils.mkdir_p(\"storage\")\nDb.configure(\"storage/{name}.sqlite3\")\nSchema.statements.each {{ |sql| Db.exec(sql) }}\nActiveRecord.adapter = SqliteAdapter\n{script}"
    )
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jobs_are_kept_in_a_database_of_the_queues_own_on_spinel() {
    own_database().run_spinel(&over_a_file("own_queue_app", OWN_DATABASE)).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn jobs_are_kept_in_the_apps_database_on_spinel() {
    app_database().run_spinel(&over_a_file("shared_queue_app", APP_DATABASE)).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_jobs_limit_blocks_or_discards_what_is_past_it_on_spinel() {
    limited().run_spinel(&over_a_file("limited_queue_app", LIMITS)).assert_passes();
}
