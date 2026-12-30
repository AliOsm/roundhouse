//! A job's `rescue_from` and `after_discard`. The expected lines are Active
//! Job 8.1.4's for the same jobs.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const TRAIL: &str = r##"class Trail
  LOG = [""]
  def self.add(s)
    LOG << s
    nil
  end
  def self.take
    got = LOG.dup
    LOG.clear
    got.reject(&:empty?)
  end
end
"##;

const BASE: &str = r##"class ApplicationJob < ActiveJob::Base
  rescue_from(Exception) do |exception|
    Trail.add("base #{exception.class}")
    raise exception
  end
end
"##;

const NOTED: &str = r##"module Noted
  extend ActiveSupport::Concern
  included do
    rescue_from(KeyError) { |e| Trail.add("noted #{e.message} #{note}") }
  end
  def note = "n"
end
"##;

const PLAIN: &str = r##"class PlainJob < ApplicationJob
  def perform = raise("p")
end
"##;

const PICK: &str = r##"class PickJob < ApplicationJob
  rescue_from(StandardError) { |e| Trail.add("std #{e.message}") }
  include Noted
  rescue_from ArgumentError, TypeError, with: :handle
  rescue_from("ZeroDivisionError") { Trail.add("zero") }
  def perform(kind)
    case kind
    when "arg" then raise ArgumentError, "a"
    when "type" then raise TypeError, "t"
    when "key" then raise KeyError, "k"
    when "zero" then 1 / 0
    when "ok" then Trail.add("ok")
    else raise "other"
    end
  end

  private

  def handle(error)
    Trail.add("handle #{error.class} #{arguments.first}")
  end
end
"##;

const CAUSE: &str = r##"class CauseJob < ActiveJob::Base
  module Errors; end
  rescue_from("Errors::Inner") { |e| Trail.add("cause #{e.message}") }
  def perform
    raise ::Errors::Inner, "inner"
  rescue ::Errors::Inner
    raise ArgumentError, "outer"
  end
end
"##;

const ERRORS: &str = r##"module Errors
  class Inner < StandardError; end
end
"##;

const DROP: &str = r##"class DropJob < ActiveJob::Base
  after_discard { |job, e| Trail.add("one #{job.class} #{e.message}") }
  after_discard { |_job, e| Trail.add("two #{e.message}") }
  discard_on(KeyError) { |_job, e| Trail.add("drop #{e.message}") }
  retry_on ArgumentError, wait: 0, attempts: 2
  rescue_from(TypeError) { |e| Trail.add("rescued #{e.message}") }
  def perform(kind)
    Trail.add("run")
    raise KeyError, "k" if kind == "key"
    raise ArgumentError, "a" if kind == "arg"
    raise TypeError, "t" if kind == "type"
    raise "u"
  end
end
"##;

const AGAIN: &str = r##"class AgainJob < ActiveJob::Base
  class Error < StandardError; end
  queue_as :low
  rescue_from("Error") { |e| executions < 3 ? retry_job(wait: 5, queue: :slow) : Trail.add("over #{queue_name} #{e.message}") }
  def perform(n)
    Trail.add("try #{executions} #{n}")
    raise Error, "e"
  end
end
"##;

const TEST: &str = r##"require "test_helper"

class JobRescueTest < ActiveJob::TestCase
  setup { Trail.take }

  test "a handler that raises the error again" do
    assert_raises(RuntimeError) { PlainJob.perform_now }
    assert_equal ["base RuntimeError"], Trail.take
  end

  test "the handler declared last of those that match" do
    assert_equal ArgumentError, PickJob.perform_now("arg").class
    PickJob.perform_now("type")
    PickJob.perform_now("key")
    PickJob.perform_now("zero")
    PickJob.perform_now("other")
    PickJob.perform_now("ok")
    assert_equal ["handle ArgumentError arg", "handle TypeError type", "noted k n", "zero", "std other", "ok"], Trail.take
  end

  test "a queued job" do
    perform_enqueued_jobs { PickJob.perform_later("arg") }
    assert_equal ["handle ArgumentError arg"], Trail.take
  end

  test "a handler that queues the job again" do
    perform_enqueued_jobs { AgainJob.perform_later(7) }
    assert_equal ["try 1 7", "try 2 7", "try 3 7", "over slow e"], Trail.take
  end

  test "the error behind the one raised" do
    assert_equal "inner", CauseJob.perform_now.message
    assert_equal ["cause inner"], Trail.take
  end

  test "after a discard, whichever way it came" do
    DropJob.perform_now("key")
    assert_equal ["run", "drop k", "one DropJob k", "two k"], Trail.take
    assert_raises(RuntimeError) { DropJob.perform_now("none") }
    assert_equal ["run", "one DropJob u", "two u"], Trail.take
    DropJob.perform_now("type")
    assert_equal ["run", "rescued t"], Trail.take
    raised = ""
    begin
      perform_enqueued_jobs { DropJob.perform_later("arg") }
    rescue Exception => e
      raised = "#{e.class} #{e.message}"
    end
    assert_includes raised, "ArgumentError"
    assert_equal ["run", "run", "one DropJob a", "two a"], Trail.take
  end
end
"##;

#[test]
fn a_job_rescues_what_its_handlers_name() {
    emit_and_run::real_blog()
        .write("app/models/trail.rb", TRAIL)
        .write("app/jobs/application_job.rb", BASE)
        .write("app/jobs/concerns/noted.rb", NOTED)
        .write("app/jobs/plain_job.rb", PLAIN)
        .write("app/jobs/pick_job.rb", PICK)
        .write("app/models/errors.rb", ERRORS)
        .write("app/jobs/cause_job.rb", CAUSE)
        .write("app/jobs/drop_job.rb", DROP)
        .write("app/jobs/again_job.rb", AGAIN)
        .write("test/models/job_rescue_test.rb", TEST)
        .run_test("test/models/job_rescue_test.rb")
        .assert_passes();
}

#[test]
fn sidekiq_refuses_what_it_does_not_push() {
    let app = emit_and_run::real_blog()
        .write("app/models/trail.rb", TRAIL)
        .write("app/jobs/application_job.rb", "class ApplicationJob < ActiveJob::Base\nend\n")
        .write(
            "app/jobs/plain_job.rb",
            "class PlainJob < ApplicationJob\n  rescue_from(KeyError) { Trail.add(\"k\") }\n  def perform\n    retry_job(wait: 60) if executions < 2\n  end\nend\n",
        )
        .write("app/models/kick.rb", "class Kick\n  def self.go = PlainJob.perform_later\nend\n")
        .edit("config/environments/production.rb", "  config.active_job.queue_adapter = :solid_queue\n", "  config.active_job.queue_adapter = :sidekiq\n");
    let refused: Vec<String> = app
        .emit_with_app(BuildTarget::Ruby)
        .2
        .into_iter()
        .filter(|d| format!("{:?}", d.severity) == "Error")
        .map(|d| d.message)
        .collect();
    for name in ["`rescue_from` isn't supported", "`retry_job` does not"] {
        assert!(refused.iter().any(|m| m.contains(name)), "{name}: {refused:?}");
    }
}
