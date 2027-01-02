//! `sql.active_record` and the render events on the Spinel tree: the
//! SQLite shim times each statement and publishes it when done, a
//! query-cache hit as `cached: true`, and a lowered partial publishes
//! render_partial with its `app/views/…` identifier. Needs a Spinel
//! compiler, so `#[ignore]`d like its sibling suites (CI's
//! `spinel-framework` job runs it, `scripts/ci-plan.py`'s `SPINEL_TESTS`).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCRIPT: &str = r##"
sqls = [""]
sqls.pop
cached = [false]
cached.pop
spans = [0.0]
spans.pop
ActiveSupport::Notifications.monotonic_subscribe("sql.active_record") do |_name, start, finish, _id, payload|
  sqls << payload[:sql].to_s
  spans << (finish - start)
  cached << (payload[:cached] == true)
end
rendered = [""]
rendered.pop
ActiveSupport::Notifications.monotonic_subscribe("render_partial.action_view") do |name, _start, _finish, _id, payload|
  rendered << name + " " + payload[:identifier].to_s
end
article = Article.new(title: "Hello", body: "A body that is long enough")
article.save!
Db.with_connection do
  Article.all.to_a
  Article.all.to_a
  Views::Articles.article(article)
end
raise "no select: #{sqls}" unless sqls.any? { |s| s.include?("FROM articles") || s.include?("FROM \"articles\"") }
raise "no cache hit: #{cached}" unless cached.include?(true)
raise "a negative span: #{spans}" if spans.any? { |s| s < 0.0 }
raise "every span is zero: #{spans}" unless spans.any? { |s| s > 0.0 }
raise "partial: #{rendered}" unless rendered.include?("render_partial.action_view app/views/articles/_article.html.erb")
puts "ok"
"##;

#[test]
#[ignore = "requires the Spinel toolchain"]
fn statements_and_partials_publish_on_spinel() {
    let run = emit_and_run::real_blog().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("ok"), "{}", run.stdout);
}

const MONO_SPINEL_PROBE: &str = r##"class MonotonicSpinelProbe
  def self.exercise
    five_names = [""]
    five_names.pop
    five_spans = [0.0]
    five_spans.pop
    one_names = [""]
    one_names.pop
    one_durations = [0.0]
    one_durations.pop
    rest_names = [""]
    rest_names.pop
    nil_names = [""]
    nil_names.pop
    omit_names = [""]
    omit_names.pop

    subs = [
      ActiveSupport::Notifications.monotonic_subscribe("spinel.five") do |name, start, finish, _id, _payload|
        five_names << name
        five_spans << (finish - start)
      end,
      ActiveSupport::Notifications.monotonic_subscribe("spinel.one") do |event|
        one_names << event.name
        one_durations << event.duration
      end,
      ActiveSupport::Notifications.monotonic_subscribe("spinel.rest") do |name, *|
        rest_names << name.upcase
      end,
      ActiveSupport::Notifications.monotonic_subscribe(nil) do |event|
        nil_names << event.name
      end,
      ActiveSupport::Notifications.monotonic_subscribe do |name, _start, _finish, _id, _payload|
        omit_names << name
      end,
    ]
    begin
      ActiveSupport::Notifications.instrument("spinel.five", { k: 1 }) { nil }
      ActiveSupport::Notifications.instrument("spinel.one", { k: 2 }) { nil }
      ActiveSupport::Notifications.instrument("spinel.rest", { k: 3 }) { nil }
    ensure
      subs.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
    end

    raise "five_names: #{five_names}" unless five_names == ["spinel.five"]
    raise "five_spans: #{five_spans}" unless five_spans.length == 1 && five_spans[0] >= 0.0
    raise "one_names: #{one_names}" unless one_names == ["spinel.one"]
    raise "one_durations: #{one_durations}" unless one_durations.length == 1 && one_durations[0] >= 0.0
    raise "rest_names: #{rest_names}" unless rest_names == ["SPINEL.REST"]
    raise "nil_names: #{nil_names}" unless nil_names == ["spinel.five", "spinel.one", "spinel.rest"]
    raise "omit_names: #{omit_names}" unless omit_names == ["spinel.five", "spinel.one", "spinel.rest"]
    "spinel monotonic ok"
  end
end
"##;

#[test]
fn monotonic_subscribe_spinel_probe_emits_and_runs_on_ruby() {
    let overlay = || {
        emit_and_run::real_blog()
            .write("app/models/monotonic_spinel_probe.rb", MONO_SPINEL_PROBE)
    };
    let (emitted, errors) = overlay().emit(roundhouse::project::BuildTarget::Spinel);
    assert!(errors.is_empty(), "Spinel emit errors:\n{}", errors.join("\n"));
    let probe_rb = std::fs::read_to_string(emitted.join("app/models/monotonic_spinel_probe.rb"))
        .expect("emitted monotonic_spinel_probe.rb");
    assert!(
        probe_rb.contains("*__rest"),
        "expected anonymous rest preserved on Spinel emit:\n{probe_rb}"
    );
    let run = overlay().run_ruby("puts MonotonicSpinelProbe.exercise");
    run.assert_passes();
    assert!(run.stdout.contains("spinel monotonic ok"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn monotonic_subscribe_arity_and_match_all_on_spinel() {
    let run = emit_and_run::real_blog()
        .write("app/models/monotonic_spinel_probe.rb", MONO_SPINEL_PROBE)
        .run_spinel("puts MonotonicSpinelProbe.exercise");
    run.assert_passes();
    assert!(run.stdout.contains("spinel monotonic ok"), "{}", run.stdout);
}
