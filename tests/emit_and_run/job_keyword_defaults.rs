use super::job_keyword_defaults_app::{TEST, app};

#[test]
fn a_job_works_its_defaults_out_as_it_runs() {
    app().run_test(TEST).assert_passes();
}

/// The queue of a store is drained from its rows, which a Proc never reaches.
#[test]
fn a_job_with_such_a_default_is_reported_where_its_queue_is_a_store() {
    let (_tree, errors) = app()
        .write("config/environments/production.rb", "Rails.application.configure do\n  config.active_job.queue_adapter = :sidekiq\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    RenewJob.perform_later(loan_id: 1)\n    render plain: \"loans\"\n  end\nend\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("RenewJob") && e.contains("a closure cannot be stored")), "{errors:#?}");
}
