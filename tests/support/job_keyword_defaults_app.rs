//! A job's keyword defaults that are worked out as it runs. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/models/clock.rb", CLOCK)
        .write("app/jobs/application_job.rb", "class ApplicationJob < ActiveJob::Base\nend\n")
        .write("app/jobs/renew_job.rb", JOB)
        .write("app/jobs/stamp_job.rb", STAMP_JOB)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/renew_job_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
    t.string "due"
    t.string "note"
  end
end
"##;

const CLOCK: &str = r##"class Clock
  def self.day
    @day ||= 1
  end

  def self.pass
    @day = day + 1
  end

  def self.reset
    @day = 1
  end
end
"##;

const JOB: &str = r##"class RenewJob < ApplicationJob
  def perform(loan_id:, due: "day #{Clock.day}", kind: "plain", note: "#{kind} #{label}")
    Loan.find(loan_id).update!(due: due, note: note)
  end

  private

  def label
    "by the job"
  end
end
"##;

// Its first default sets a local of the name a wrapper would take for its own.
const STAMP_JOB: &str = r##"class StampJob < ApplicationJob
  def perform(seed = (due_left = "ink"), due: "day #{Clock.day}")
    "#{seed} #{due}"
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class RenewJobTest < ActiveJob::TestCase
  setup do
    Clock.reset
    @loan = Loan.create!(name: "a", due: "before")
  end

  def kept
    @loan.reload
    [@loan.due, @loan.note]
  end

  test "a default is worked out as the job runs" do
    RenewJob.perform_later(loan_id: @loan.id)
    assert_enqueued_jobs 1
    Clock.pass
    perform_enqueued_jobs
    assert_equal ["day 2", "plain by the job"], kept
  end

  test "one that is given is kept, nil too" do
    RenewJob.perform_later(loan_id: @loan.id, due: "Friday", kind: "long")
    perform_enqueued_jobs
    assert_equal ["Friday", "long by the job"], kept
    RenewJob.perform_later(loan_id: @loan.id, due: nil, note: "said")
    perform_enqueued_jobs
    assert_equal [nil, "said"], kept
  end

  test "at once, and later" do
    RenewJob.perform_now(loan_id: @loan.id, note: "now")
    assert_equal ["day 1", "now"], kept
    RenewJob.set(wait: 1.hour).perform_later(loan_id: @loan.id)
    Clock.pass
    perform_enqueued_jobs
    assert_equal ["day 2", "plain by the job"], kept
  end

  test "a local of another default is not taken for one left out" do
    assert_equal "ink Friday", StampJob.perform_now(due: "Friday")
    assert_equal "ink day 1", StampJob.perform_now
  end
end
"##;
