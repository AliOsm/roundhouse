//! `Concurrent::SingleThreadExecutor`: the gem's on the ruby family, `runtime/spinel/concurrent.rb`'s on spinel.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const RETRY_LINE: &str = r##"class RetryLine
  WORKER = Concurrent::SingleThreadExecutor.new

  def initialize(log)
    @log = log
  end

  def post(name)
    WORKER.post { @log.push(name) }
  end
end
"##;

const POSTS: &str = r##"names = Queue.new
retries = RetryLine.new(names)
raise "post" unless retries.post("one") && retries.post("two")
raise "order" unless [names.pop, names.pop] == ["one", "two"]
"##;

fn retry_line() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/retry_line.rb", RETRY_LINE)
}

fn single_thread_script() -> String {
    format!("{POSTS}{}", include_str!("../support/concurrent_single_thread_executor.rb"))
}

fn assert_strict_targets_refuse(app: fn() -> emit_and_run::Overlay, name: &str) {
    let answers = [BuildTarget::Blog, BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel];
    for &target in BuildTarget::ALL {
        let (_, errors) = app().emit(target);
        let refused = errors.iter().any(|e| e.contains(name));
        assert_eq!(refused, !answers.contains(&target), "{}: {errors:#?}", target.as_str());
    }
}

#[test]
fn a_single_thread_executor_answers_as_the_gem_s() {
    retry_line().run_ruby(&single_thread_script()).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_single_thread_executor_answers_as_the_gem_s_on_spinel() {
    retry_line().run_spinel(&single_thread_script()).assert_passes();
}

#[test]
fn every_target_but_the_ruby_family_refuses_a_single_thread_executor() {
    assert_strict_targets_refuse(retry_line, "Concurrent::SingleThreadExecutor");
}
