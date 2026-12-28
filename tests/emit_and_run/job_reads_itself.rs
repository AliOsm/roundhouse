//! What a queued job reads of itself in `perform`: its arguments, queue, id, attempt and time. The lines are Rails 8.1.4's.

use super::emit_and_run;

const JOB: &str = "class SelfReadingJob < ApplicationJob
  queue_as :low

  def perform(n, note: \"d\")
    SelfTrail.add([n, arguments.first, queue_name, job_id.to_s.length, executions, scheduled_at.nil?, note].inspect)
  end
end
";

const TRAIL: &str = "class SelfTrail
  LINES = []
  def self.add(line)
    LINES << line
    nil
  end

  def self.lines = LINES
end
";

const KICK: &str = "class SelfKick
  def self.go
    SelfReadingJob.perform_later(1)
    SelfReadingJob.set(queue: :high).perform_later(2, note: \"x\")
    SelfReadingJob.set(wait_until: Time.now - 5).perform_later(3)
  end
end
";

const SCRIPT: &str = r##"
ActiveJob.register_drain
SelfKick.go
ActiveJob.drain
got = SelfTrail.lines
raise got.inspect unless got == ["[1, 1, \"low\", 36, 1, true, \"d\"]", "[2, 2, \"high\", 36, 1, true, \"x\"]", "[3, 3, \"low\", 36, 1, false, \"d\"]"]
"##;

fn app(kick: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/jobs/self_reading_job.rb", JOB)
        .write("app/models/self_trail.rb", TRAIL)
        .write("app/models/self_kick.rb", kick)
}

#[test]
fn a_queued_job_reads_its_own_payload() {
    app(KICK).run_ruby(SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_queued_job_reads_its_own_payload_on_spinel() {
    app(KICK).run_spinel_with_db(SCRIPT).assert_passes();
}
