//! `Process.wait2(pid, Process::WNOHANG)`: nil while the child runs, the pair once it has ended.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const PROBE: &str = r##"class ChildWait
  def initialize(pid)
    @pid = pid
    @lock = Mutex.new
    @polls = 0
  end

  attr_reader :polls

  def exitstatus
    until @lock.synchronize { @status ||= Process.wait2(@pid, Process::WNOHANG)&.last }
      @polls += 1
      sleep 0.02
    end
    @status.exitstatus
  end

  def self.gather(ended)
    while (pid, status = Process.wait2(-1, Process::WNOHANG))
      ended << [pid, status.exitstatus]
    end
  end
end
"##;

const ASSERTIONS: &str = r##"waiting = ChildWait.new(Process.spawn("sleep 0.3; exit 3"))
raise "exitstatus" unless waiting.exitstatus == 3
raise "it blocked" unless waiting.polls > 1

first = Process.spawn("exit 4")
second = Process.spawn("sleep 0.3; exit 5")
seen = []
polls = 0
begin
  loop do
    polls += 1
    ChildWait.gather(seen)
    sleep 0.02
  end
rescue Errno::ECHILD
  raise seen.inspect unless seen == [[first, 4], [second, 5]] && polls > 1
end
puts "wnohang passed"
"##;

#[test]
fn a_wait_that_does_not_block_answers_as_ruby_s() {
    emit_and_run::real_blog().write("app/models/child_wait.rb", PROBE).run_ruby(ASSERTIONS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_wait_that_does_not_block_answers_as_ruby_s_on_spinel() {
    emit_and_run::real_blog().write("app/models/child_wait.rb", PROBE).run_spinel(ASSERTIONS).assert_passes();
}

#[test]
fn every_target_but_the_ruby_family_refuses_it() {
    let answers = [BuildTarget::Blog, BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel];
    for &target in BuildTarget::ALL {
        let (_, errors) = emit_and_run::real_blog().write("app/models/child_wait.rb", PROBE).emit(target);
        let refused = errors.iter().any(|e| e.contains("`Process::WNOHANG`"));
        assert_eq!(refused, !answers.contains(&target), "{}: {errors:#?}", target.as_str());
    }
}

/// An app's own `Process`, below its namespace, is the one its code reads.
#[test]
fn an_app_s_own_process_keeps_its_constant() {
    let own = "module Billing\n  module Process\n    WNOHANG = \"paper\"\n  end\n\n  def self.label = Process::WNOHANG.upcase\nend\n";
    let app = || emit_and_run::real_blog().write("app/models/billing.rb", own);
    app().run_ruby("raise Billing.label unless Billing.label == \"PAPER\"\n").assert_passes();
    let (_, errors) = app().emit(BuildTarget::Typescript);
    assert!(!errors.iter().any(|e| e.contains("`Process::WNOHANG`")), "{errors:#?}");
}
