//! The Ruby lane of `support/solid_queue_store_app.rs`.

use super::emit_and_run;
use super::solid_queue_store_app::{APP_DATABASE, LIMITS, OWN_DATABASE, app_database, limited, own_database};

#[test]
fn jobs_are_kept_in_a_database_of_the_queues_own() {
    let run = own_database().run_ruby(OWN_DATABASE);
    run.assert_passes();
    assert!(run.stdout.contains("the queue's rows passed"), "{}", run.stdout);
}

#[test]
fn jobs_are_kept_in_the_apps_database() {
    let run = app_database().run_ruby(APP_DATABASE);
    run.assert_passes();
    assert!(run.stdout.contains("the queue's rows passed"), "{}", run.stdout);
}

#[test]
fn a_jobs_limit_blocks_or_discards_what_is_past_it() {
    let run = limited().run_ruby(LIMITS);
    run.assert_passes();
    assert!(run.stdout.contains("the limits passed"), "{}", run.stdout);
}

#[test]
fn a_queue_that_cannot_be_read_is_said_to_stay_in_the_process() {
    const JOB: &str = "class HelloJob < ApplicationJob\n  def perform\n  end\nend\n";
    let warned = |app: emit_and_run::Overlay| app.ingest_diagnostics().iter().any(|d| d.to_string().contains("a restart loses them"));
    let blog = || emit_and_run::real_blog().write("app/jobs/hello_job.rb", JOB);
    let connects = "config.solid_queue.connects_to = { database: { writing: :queue } }";
    assert!(!warned(blog()));
    assert!(warned(blog().edit("config/environments/production.rb", connects, "config.solid_queue.connects_to = { database: { writing: :nowhere } }")));
    assert!(warned(blog().edit("config/environments/production.rb", connects, "")));
    assert!(!warned(blog().edit("config/environments/production.rb", connects, "").write("app/jobs/hello_job.rb", &JOB.replace("  def perform\n", "  self.queue_adapter = :inline\n\n  def perform\n"))));
    // An ApplicationJob on solid_queue is on it in every environment, and the test one keeps no such database.
    const BASE: &str = "class ApplicationJob < ActiveJob::Base\n  self.queue_adapter = :solid_queue\nend\n";
    assert!(warned(blog().write("app/jobs/application_job.rb", BASE)));
}
