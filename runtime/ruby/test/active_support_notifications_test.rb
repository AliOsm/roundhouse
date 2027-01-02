# frozen_string_literal: true
require_relative "test_helper"
require_relative "../active_support_notifications"

# `ActiveSupport::Notifications.sql`, which `Db.record_query` calls for
# every statement: with no `sql.active_record` subscriber it publishes to
# nobody, so it builds nothing (no payload Hash, no clock reads, no
# Time); with one, the subscriber still sees each statement, also when it
# subscribed after statements nobody saw.
class ActiveSupportNotificationsSqlTest < Minitest::Test
  def test_a_statement_with_no_sql_subscriber_allocates_nothing
    ActiveSupport::Notifications.refresh_listening
    refute ActiveSupport::Notifications.sql_listening?
    ActiveSupport::Notifications.sql("SELECT 1")
    empty = allocated { 100.times { nil } }
    used = allocated { 100.times { ActiveSupport::Notifications.sql("SELECT 1") } }
    # The harness itself allocates one or two objects either way: fewer than
    # one per statement means nothing per statement.
    assert_operator used - empty, :<, 50, "100 statements allocated #{used} objects, the empty loop #{empty}"
  end

  def allocated
    before = GC.stat(:total_allocated_objects)
    yield
    GC.stat(:total_allocated_objects) - before
  end

  def test_a_sql_subscriber_still_sees_each_statement
    ActiveSupport::Notifications.refresh_listening
    refute ActiveSupport::Notifications.sql_listening?
    ActiveSupport::Notifications.sql("SELECT 1")
    seen = []
    subscriber = ActiveSupport::Notifications.subscribe("sql.active_record") { |*args| seen << args.last[:sql] }
    ActiveSupport::Notifications.sql("SELECT 2")
    ActiveSupport::Notifications.sql("SELECT 3")
    assert_equal ["SELECT 2", "SELECT 3"], seen
  ensure
    ActiveSupport::Notifications.unsubscribe(subscriber) if subscriber
  end

  # Two threads change the subscriptions at once (Rails' Fanout serializes
  # them; this runtime has no lock every target can spell): one unsubscribes
  # the last SQL subscriber and works out that nobody listens, the other
  # subscribes and stores that someone does, then the first stores its
  # answer. The new subscriber still sees each statement.
  def test_a_sql_subscriber_sees_each_statement_after_racing_subscription_changes
    notifications = ActiveSupport::Notifications
    leaving = notifications.subscribe("sql.active_record") { |*| nil }
    notifications.subscribers.delete(leaving)
    nobody = notifications.listening?("sql.active_record")
    seen = []
    joining = notifications.subscribe("sql.active_record") { |*args| seen << args.last[:sql] }
    notifications.instance_variable_set(:@sql_listening, nobody)
    notifications.sql("SELECT 4")
    assert_equal ["SELECT 4"], seen
  ensure
    notifications.unsubscribe(joining) if joining
  end

  def test_monotonic_subscribe_five_arg_receives_monotonic_floats
    seen = []
    sub = ActiveSupport::Notifications.monotonic_subscribe("demo.five") do |name, start, finish, id, payload|
      seen << [name, start, finish, id, payload]
    end
    ActiveSupport::Notifications.instrument("demo.five", { k: :v }) { "ok" }
    assert_equal 1, seen.length
    name, start, finish, id, payload = seen.first
    assert_equal "demo.five", name
    assert_kind_of Float, start
    assert_kind_of Float, finish
    assert_operator start, :<=, finish
    assert_nil id
    assert_equal({ k: :v }, payload)
  ensure
    ActiveSupport::Notifications.unsubscribe(sub) if sub
  end

  def test_monotonic_subscribe_one_arg_block_and_lambda_receive_event
    seen_block = []
    seen_lambda_block = []
    seen_lambda_cb = []
    subs = [
      ActiveSupport::Notifications.monotonic_subscribe("demo.event") { |event| seen_block << event },
      ActiveSupport::Notifications.monotonic_subscribe("demo.event", &->(event) { seen_lambda_block << event }),
      ActiveSupport::Notifications.monotonic_subscribe("demo.event", ->(event) { seen_lambda_cb << event }),
    ]
    ActiveSupport::Notifications.instrument("demo.event", { tag: "one" }) { "ok" }
    [seen_block, seen_lambda_block, seen_lambda_cb].each do |bucket|
      assert_equal 1, bucket.length
      ev = bucket.first
      assert_kind_of ActiveSupport::Notifications::Event, ev
      assert_equal "demo.event", ev.name
      assert_equal({ tag: "one" }, ev.payload)
      assert_kind_of Float, ev.duration
      assert_operator ev.duration, :>=, 0.0
    end
  ensure
    subs&.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
  end

  def test_monotonic_subscribe_extra_params_receive_five_positional_args
    seen = {}
    subs = [
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |a, *| seen[:rest] = a },
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |a, **| seen[:keyrest] = a },
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |a, k: 1| seen[:kw] = [a, k] },
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |a, &b| seen[:blk] = [a, b] },
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |a, b = 1| seen[:opt2] = [a, b] },
      ActiveSupport::Notifications.monotonic_subscribe("demo.extra") { |x = nil| seen[:opt1] = x },
    ]
    ActiveSupport::Notifications.instrument("demo.extra", { n: 1 }) { "ok" }
    assert_equal "demo.extra", seen[:rest]
    assert_equal "demo.extra", seen[:keyrest]
    assert_equal ["demo.extra", 1], seen[:kw]
    assert_equal ["demo.extra", nil], seen[:blk]
    assert_equal "demo.extra", seen[:opt2][0]
    assert_kind_of Float, seen[:opt2][1]
    assert_equal "demo.extra", seen[:opt1]
  ensure
    subs&.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
  end

  def test_monotonic_subscribe_five_arg_callable_object_without_arity
    seen = []
    callable = Object.new
    callable.define_singleton_method(:call) do |name, start, finish, id, payload|
      seen << [name, start, finish, id, payload]
    end
    refute_respond_to callable, :arity
    sub = ActiveSupport::Notifications.monotonic_subscribe("demo.callable", callable)
    ActiveSupport::Notifications.instrument("demo.callable", { ok: true }) { "ok" }
    assert_equal 1, seen.length
    name, start, finish, id, payload = seen.first
    assert_equal "demo.callable", name
    assert_kind_of Float, start
    assert_kind_of Float, finish
    assert_operator start, :<=, finish
    assert_nil id
    assert_equal({ ok: true }, payload)
  ensure
    ActiveSupport::Notifications.unsubscribe(sub) if sub
  end

  def test_subscribe_and_monotonic_subscribe_nil_and_omitted_pattern_match_all
    seen = { sub_omit: [], sub_nil: [], mono_omit: [], mono_nil: [] }
    subs = [
      ActiveSupport::Notifications.subscribe { |name, start, finish, _id, payload| seen[:sub_omit] << [name, start.is_a?(Time), finish.is_a?(Time), payload[:v]] },
      ActiveSupport::Notifications.subscribe(nil) { |event| seen[:sub_nil] << [event.name, event.payload[:v]] },
      ActiveSupport::Notifications.monotonic_subscribe { |name, start, finish, _id, payload| seen[:mono_omit] << [name, start.is_a?(Float), finish.is_a?(Float), payload[:v]] },
      ActiveSupport::Notifications.monotonic_subscribe(nil) { |event| seen[:mono_nil] << [event.name, event.payload[:v]] },
    ]
    ActiveSupport::Notifications.instrument("alpha.ev", { v: 1 }) { nil }
    ActiveSupport::Notifications.instrument("beta.ev", { v: 2 }) { nil }
    assert_equal [["alpha.ev", true, true, 1], ["beta.ev", true, true, 2]], seen[:sub_omit]
    assert_equal [["alpha.ev", 1], ["beta.ev", 2]], seen[:sub_nil]
    assert_equal [["alpha.ev", true, true, 1], ["beta.ev", true, true, 2]], seen[:mono_omit]
    assert_equal [["alpha.ev", 1], ["beta.ev", 2]], seen[:mono_nil]

    subs.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
    subs.clear
    ActiveSupport::Notifications.instrument("gamma.ev", { v: 3 }) { nil }
    assert_equal 2, seen[:sub_omit].length
    assert_equal 2, seen[:sub_nil].length
    assert_equal 2, seen[:mono_omit].length
    assert_equal 2, seen[:mono_nil].length
  ensure
    subs&.each { |s| ActiveSupport::Notifications.unsubscribe(s) }
  end
end
