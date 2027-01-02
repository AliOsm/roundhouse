//! `ActiveSupport::Notifications.monotonic_subscribe` registry, subscriber
//! block typing (`Event` vs 5-arg positional), anonymous rest preservation,
//! match-all `nil`/omitted patterns, CRuby overlay parity, app reopen guard,
//! and strict-target refusal.

use roundhouse::project::BuildTarget;

use super::emit_and_run;

const BOOT_INIT: &str = r#"
ActiveSupport::Notifications.monotonic_subscribe("app.work") do |name, started, finished, _id, payload|
  ms = ((finished - started) * 1_000).round(2)
  NotificationProbe.record(:boot_work, [name.upcase, ms >= 0.0, payload.key?(:exception)])
end
"#;

const PROBE_STORE: &str = r##"class NotificationProbe
  def self.records
    @records ||= []
  end

  def self.reset!
    @records = []
    @match_all_active = false
  end

  def self.record(tag, value)
    records << [tag, value]
  end

  def self.enable_match_all!
    @match_all_active = true
  end

  def self.match_all_active?
    @match_all_active == true
  end
end
"##;

const ARTICLE_TYPED_METHODS: &str = r##"class Article < ApplicationRecord
  def self.register_typed_subscribers!
    subs = []

    %w[app.a app.b].each do |ev|
      subs << ActiveSupport::Notifications.monotonic_subscribe(ev) do |name, started, finished, _id, payload|
        ms = ((finished - started) * 1_000).round(2)
        NotificationProbe.record(:loop_mono, [name.upcase, ms >= 0.0, payload[:k]])
      end
    end

    subs << ActiveSupport::Notifications.monotonic_subscribe("app.one") do |event|
      NotificationProbe.record(:mono_one, [
        event.name.upcase,
        event.duration >= 0.0,
        event.transaction_id.nil?,
        event.cpu_time >= 0.0,
        event.gc_time >= 0.0,
        event.payload[:k],
      ])
    end

    subs << ActiveSupport::Notifications.monotonic_subscribe("app.comma") do |event,|
      NotificationProbe.record(:mono_comma, [event.name, event.duration >= 0.0])
    end

    subs << ActiveSupport::Notifications.monotonic_subscribe("app.it") do
      NotificationProbe.record(:mono_it, [it.name, it.duration >= 0.0])
    end

    subs << ActiveSupport::Notifications.monotonic_subscribe("app.stabby_one", &->(event) { NotificationProbe.record(:stabby_one, [event.name, event.duration >= 0.0]) })
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.stabby_rest", &->(name, *) { NotificationProbe.record(:stabby_rest, name.upcase) })
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.proc_rest", &proc { |name, *| NotificationProbe.record(:proc_rest, name.upcase) })
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.lambda_rest", &lambda { |name, *| NotificationProbe.record(:lambda_rest, name.upcase) })
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.block_rest") { |name, *| NotificationProbe.record(:block_rest, name.upcase) }

    subs << ActiveSupport::Notifications.monotonic_subscribe("app.opt_zero") { |x = nil| NotificationProbe.record(:opt_zero, x.upcase) }
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.six_req") do |a, b, c, d, e, f|
      NotificationProbe.record(:six_req, [a.upcase, b <= c, d.nil?, e[:k], f.nil?])
    end
    subs << ActiveSupport::Notifications.monotonic_subscribe("app.six_opt") do |a, b, c, d, e, f = :fallback|
      NotificationProbe.record(:six_opt, [a.upcase, b <= c, d.nil?, e[:k], f.to_s])
    end

    subs << ActiveSupport::Notifications.subscribe("app.wall") do |name, started, finished, _id, payload|
      NotificationProbe.record(:wall_five, [name.upcase, started.to_f > 0.0, finished.to_f >= started.to_f, payload[:k]])
    end
    subs << ActiveSupport::Notifications.subscribe("app.wall_ev") do |event|
      NotificationProbe.record(:wall_one, [event.name, event.duration >= 0.0, event.payload[:k]])
    end

    subs << ActiveSupport::Notifications.monotonic_subscribe do |name, started, finished, _id, payload|
      next unless NotificationProbe.match_all_active?
      NotificationProbe.record(:match_all_omit, [name.upcase, started <= finished, payload[:tag]])
    end
    subs << ActiveSupport::Notifications.monotonic_subscribe(nil) do |event|
      next unless NotificationProbe.match_all_active?
      NotificationProbe.record(:match_all_nil, [event.name, event.duration >= 0.0, event.payload[:tag]])
    end

    subs
  end

  def self.stabby_rest_with_index
    [[1, 2]].each_with_index.map(&->(x, *) { x })
  end
"##;

const TYPED_SCRIPT: &str = r##"
def assert_eq(label, want, got)
  raise "#{label}: expected #{want.inspect}, got #{got.inspect}" unless want == got
end

NotificationProbe.reset!
ActiveSupport::Notifications.instrument("app.work", { ok: true }) { nil }
assert_eq("boot initializer", [[:boot_work, ["APP.WORK", true, false]]], NotificationProbe.records)

NotificationProbe.reset!
subs = Article.register_typed_subscribers!
begin
  ActiveSupport::Notifications.instrument("app.a", { k: "va" }) { nil }
  ActiveSupport::Notifications.instrument("app.b", { k: "vb" }) { nil }
  ActiveSupport::Notifications.instrument("app.one", { k: "v1" }) { nil }
  ActiveSupport::Notifications.instrument("app.comma", {}) { nil }
  ActiveSupport::Notifications.instrument("app.it", {}) { nil }
  ActiveSupport::Notifications.instrument("app.stabby_one", {}) { nil }
  ActiveSupport::Notifications.instrument("app.stabby_rest", {}) { nil }
  ActiveSupport::Notifications.instrument("app.proc_rest", {}) { nil }
  ActiveSupport::Notifications.instrument("app.lambda_rest", {}) { nil }
  ActiveSupport::Notifications.instrument("app.block_rest", {}) { nil }
  ActiveSupport::Notifications.instrument("app.opt_zero", {}) { nil }
  ActiveSupport::Notifications.instrument("app.six_req", { k: "r6" }) { nil }
  ActiveSupport::Notifications.instrument("app.six_opt", { k: "o6" }) { nil }
  ActiveSupport::Notifications.instrument("app.wall", { k: "w5" }) { nil }
  ActiveSupport::Notifications.instrument("app.wall_ev", { k: "w1" }) { nil }

  NotificationProbe.enable_match_all!
  ActiveSupport::Notifications.instrument("app.any_event", { tag: "all" }) { nil }
ensure
  subs.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
end

by_tag = Hash.new { |h, k| h[k] = [] }
NotificationProbe.records.each { |tag, val| by_tag[tag] << val }

assert_eq("loop_mono", [["APP.A", true, "va"], ["APP.B", true, "vb"]], by_tag[:loop_mono])
assert_eq("mono_one", [["APP.ONE", true, true, true, true, "v1"]], by_tag[:mono_one])
assert_eq("mono_comma", [["app.comma", true]], by_tag[:mono_comma])
assert_eq("mono_it", [["app.it", true]], by_tag[:mono_it])
assert_eq("stabby_one", [["app.stabby_one", true]], by_tag[:stabby_one])
assert_eq("stabby_rest", ["APP.STABBY_REST"], by_tag[:stabby_rest])
assert_eq("proc_rest", ["APP.PROC_REST"], by_tag[:proc_rest])
assert_eq("lambda_rest", ["APP.LAMBDA_REST"], by_tag[:lambda_rest])
assert_eq("block_rest", ["APP.BLOCK_REST"], by_tag[:block_rest])
assert_eq("opt_zero", ["APP.OPT_ZERO"], by_tag[:opt_zero])
assert_eq("six_req", [["APP.SIX_REQ", true, true, "r6", true]], by_tag[:six_req])
assert_eq("six_opt", [["APP.SIX_OPT", true, true, "o6", "fallback"]], by_tag[:six_opt])
assert_eq("wall_five", [["APP.WALL", true, true, "w5"]], by_tag[:wall_five])
assert_eq("wall_one", [["app.wall_ev", true, "w1"]], by_tag[:wall_one])
assert_eq("match_all_omit", [["APP.ANY_EVENT", true, "all"]], by_tag[:match_all_omit])
assert_eq("match_all_nil", [["app.any_event", true, "all"]], by_tag[:match_all_nil])

# Unsubscribed listeners stop receiving events.
count_before = NotificationProbe.records.length
ActiveSupport::Notifications.instrument("app.any_event", { tag: "after" }) { nil }
assert_eq("unsubscribed", count_before, NotificationProbe.records.length)

# Global &->(x, *) anonymous rest preservation regression.
assert_eq("stabby_rest_with_index", [[1, 2]], Article.stabby_rest_with_index)
puts "typed notifications ok"
"##;

fn typed_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/initializers/notifications.rb", BOOT_INIT)
        .write("app/models/notification_probe.rb", PROBE_STORE)
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            ARTICLE_TYPED_METHODS,
        )
}

#[test]
fn monotonic_subscribe_and_subscribe_typed_shapes_analyze_cleanly_and_run() {
    let errors = typed_overlay().check_errors();
    assert!(errors.is_empty(), "check errors:\n{}", errors.join("\n"));

    // Not every warning of the app: real-blog's own are not this test's.
    let plain: Vec<String> = emit_and_run::real_blog()
        .analyze_warnings(BuildTarget::Ruby)
        .into_iter()
        .filter(|d| d.code() == "unresolved_type")
        .map(|d| d.message)
        .collect();
    let unresolved: Vec<_> = typed_overlay()
        .analyze_warnings(BuildTarget::Ruby)
        .into_iter()
        .filter(|d| d.code() == "unresolved_type" && !plain.contains(&d.message))
        .collect();
    assert!(
        unresolved.is_empty(),
        "unexpected unresolved_type warnings on typed subscriber shapes: {unresolved:?}"
    );

    let run = typed_overlay().run_ruby(TYPED_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("typed notifications ok"), "{}", run.stdout);
}

const CALLABLE_CLASSES: &str = r##"class OneArgNotificationCallable
  def initialize(out)
    @out = out
  end

  def call(event)
    @out << [event.is_a?(ActiveSupport::Notifications::Event), event.name, event.cpu_time, event.gc_time, event.payload[:k]]
  end
end

class FiveArgNotificationCallable
  def initialize(out)
    @out = out
  end

  def call(name, started, finished, id, payload)
    @out << [name, started.is_a?(Float), finished.is_a?(Float), started <= finished, id, payload[:k]]
  end
end
"##;

const ARTICLE_EDGE_METHODS: &str = r##"class Article < ApplicationRecord
  def self.run_notification_edges
    seen = {}
    one_out = []
    five_out = []
    subs = [
      ActiveSupport::Notifications.monotonic_subscribe("edge.keyrest_anon") { |name, **| seen[:keyrest_anon] = name },
      ActiveSupport::Notifications.monotonic_subscribe("edge.kw_opt") { |name, k: 1| seen[:kw_opt] = [name, k] },
      ActiveSupport::Notifications.monotonic_subscribe("edge.keyrest_named") { |name, **o| seen[:keyrest_named] = [name, o] },
      ActiveSupport::Notifications.monotonic_subscribe("edge.block_param") { |name, &b| seen[:block_param] = [name, b] },
      ActiveSupport::Notifications.monotonic_subscribe("edge.opt_second") { |name, b = 1| seen[:opt_second] = [name, b] },
      ActiveSupport::Notifications.monotonic_subscribe("edge.one_callable", OneArgNotificationCallable.new(one_out)),
      ActiveSupport::Notifications.monotonic_subscribe("edge.five_callable", FiveArgNotificationCallable.new(five_out)),
    ]
    begin
      ActiveSupport::Notifications.instrument("edge.keyrest_anon", {}) { nil }
      ActiveSupport::Notifications.instrument("edge.kw_opt", {}) { nil }
      ActiveSupport::Notifications.instrument("edge.keyrest_named", {}) { nil }
      ActiveSupport::Notifications.instrument("edge.block_param", {}) { nil }
      ActiveSupport::Notifications.instrument("edge.opt_second", {}) { nil }
      Thread.current[:active_support_event_cpu_ms] = 1.25
      Thread.current[:active_support_event_gc_ms] = 0.5
      begin
        ActiveSupport::Notifications.instrument("edge.one_callable", { k: "c1" }) { nil }
      ensure
        Thread.current[:active_support_event_cpu_ms] = nil
        Thread.current[:active_support_event_gc_ms] = nil
      end
      ActiveSupport::Notifications.instrument("edge.five_callable", { k: "c5" }) { nil }
    ensure
      subs.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
    end
    [seen, one_out, five_out]
  end
"##;

const EDGE_SCRIPT: &str = r##"
def assert_eq(label, want, got)
  raise "#{label}: expected #{want.inspect}, got #{got.inspect}" unless want == got
end

seen, one_out, five_out = Article.run_notification_edges
assert_eq("keyrest_anon", "edge.keyrest_anon", seen[:keyrest_anon])
assert_eq("kw_opt", ["edge.kw_opt", 1], seen[:kw_opt])
assert_eq("keyrest_named", ["edge.keyrest_named", {}], seen[:keyrest_named])
assert_eq("block_param", ["edge.block_param", nil], seen[:block_param])
assert_eq("opt_second name", "edge.opt_second", seen[:opt_second][0])
raise "opt_second ts: #{seen[:opt_second].inspect}" unless seen[:opt_second][1].is_a?(Float)
assert_eq("one_callable", [[true, "edge.one_callable", 1.25, 0.5, "c1"]], one_out)
assert_eq("five_callable", [["edge.five_callable", true, true, true, nil, "c5"]], five_out)
puts "edge notifications ok"
"##;

#[test]
fn unbound_arity_one_shapes_and_custom_callables_run_with_zero_errors() {
    let overlay = || {
        emit_and_run::real_blog()
            .write("app/models/notification_callables.rb", CALLABLE_CLASSES)
            .edit(
                "app/models/article.rb",
                "class Article < ApplicationRecord\n",
                ARTICLE_EDGE_METHODS,
            )
    };
    let errors = overlay().check_errors();
    assert!(errors.is_empty(), "check errors:\n{}", errors.join("\n"));

    let run = overlay().run_ruby(EDGE_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("edge notifications ok"), "{}", run.stdout);
}

#[test]
fn app_reopening_notifications_keeps_its_own_block_typing() {
    let errors = emit_and_run::real_blog()
        .write(
            "app/models/notifications_reopen.rb",
            r#"module ActiveSupport
  module Notifications
    def self.monotonic_subscribe(_name)
      yield 41
    end
  end
end
"#,
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            r#"class Article < ApplicationRecord
  def self.reopened_subscribe_probe
    ActiveSupport::Notifications.monotonic_subscribe("custom") { |value| value + 1 }
  end
"#,
        )
        .check_errors();
    assert!(
        errors.is_empty(),
        "app-defined monotonic_subscribe should not be forced to Event:\n{}",
        errors.join("\n")
    );
}

#[test]
fn strict_target_refuses_monotonic_subscribe_like_subscribe() {
    let (_emitted, errors) = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            r#"class Article < ApplicationRecord
  def self.watch_strict
    ActiveSupport::Notifications.monotonic_subscribe("app.work") do |name, started, finished, _id, payload|
      [name, finished - started, payload]
    end
  end
"#,
        )
        .emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains("ActiveSupport::Notifications")),
        "expected Rust target to refuse ActiveSupport::Notifications, got: {errors:?}"
    );
}

#[test]
fn unregistered_event_time_and_end_stay_honest_errors() {
    let errors = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            r#"class Article < ApplicationRecord
  def self.event_time_gap
    ActiveSupport::Notifications.monotonic_subscribe("app.gap") do |event|
      [event.time, event.end]
    end
  end
"#,
        )
        .check_errors();
    assert!(
        errors.iter().any(|e| e.contains("no known method `time` on ActiveSupport::Notifications::Event"))
            && errors.iter().any(|e| e.contains("no known method `end` on ActiveSupport::Notifications::Event")),
        "expected honest send_dispatch_failed for Event#time and Event#end, got: {errors:?}"
    );
}
