//! Regressions for CRuby/Ruby-family runtime & lowering fixes:
//! 1. Spliced test `inner_classes` compute `SOURCE_FILE_PATH` / `__dir__` relative to the
//!    enclosing test file's directory (`test/models/`, `test/controllers/`), not `test/`.
//! 2. Untyped `Date - x` stays on native Ruby `Date#-` so `Date - Date` returns a `Rational`
//!    instead of lowering to `ActiveSupport.date_days_ago` (`undefined method '-@' for Date`).
//! 3. `ActiveRecord::Relation#where` / `find_by` / `where.not` unpack single Array SQL
//!    conditions (`["LOWER(title) = ?", val]`, `["LOWER(title) = :t", { t: val }]`, `[]`).
//! 4. `ActiveModel::Type::{Value, String, Integer, Float, Decimal, Date, DateTime}` and
//!    `ActiveRecord::Type::{Float, Decimal, Date}` work on Ruby/JRuby and are reported as
//!    `ruby_family_runtime_constant` on Spinel; `when ActiveSupport::TimeWithZone, Time`
//!    folds the redundant `TimeWithZone` pattern into the shared `Time` arm while standalone
//!    uses (`is_a?`, separate `when` arm) keep reporting the unresolved constant.
//! 5. `helper_method` declared in a `lib/` concern included into a controller (transitively)
//!    exposes view-visible controller methods in views and ViewComponent `helpers.<m>`, and
//!    ViewComponent `helpers.request` / `helpers.params` / `helpers.<helper_method>` route
//!    through `ActionController::Current` instead of `ActionView::ViewHelpers`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[test]
fn wave10a_helpers_types_dates_where_and_test_inner_paths() {
    let run = emit_and_run::real_blog()
        .write(
            "app/lib/policy_auth.rb",
            r#"module PolicyAuth
  extend ActiveSupport::Concern

  included do
    if respond_to?(:helper_method)
      helper_method :current_policy_tag, :current_viewer_name
    end
  end

  def current_policy_tag(label)
    "allowed:#{label}"
  end

  def current_viewer_name
    "Ada"
  end
end
"#,
        )
        .write(
            "app/lib/unused_gem_mixin.rb",
            r#"module UnusedGemMixin
  extend ActiveSupport::Concern

  included do
    helper_method :should_not_leak
  end

  def should_not_leak
    "leaked"
  end
end
"#,
        )
        .write(
            "app/lib/sibling_concerns.rb",
            r#"module UnusedHelperSibling
  extend ActiveSupport::Concern

  included do
    helper_method :leaked_sibling_helper
  end

  def leaked_sibling_helper
    "leaked_sibling"
  end
end

module UsedSiblingConcern
  def sibling_label
    "sibling_ok"
  end
end
"#,
        )
        .write(
            "app/lib/prepended_chain.rb",
            r#"module InnerPrependedHelper
  extend ActiveSupport::Concern

  included do
    helper_method :prepended_tag
  end

  def prepended_tag
    "prep_ok"
  end
end

module OuterPrepender
  prepend InnerPrependedHelper

  def outer_tag
    "outer_ok"
  end
end
"#,
        )
        .write(
            "app/lib/card_base.rb",
            r#"class CardBase
  def helpers
    @helpers
  end
end
"#,
        )
        .write(
            "app/components/greeting_component.rb",
            r##"class GreetingComponent < CardBase
  def initialize(label:)
    @label = label
  end

  def render_card
    method_tag = helpers.request.get? ? "GET" : "OTHER"
    "#{helpers.current_viewer_name}|#{helpers.current_policy_tag(@label)}|#{helpers.prepended_tag}|#{method_tag}|#{helpers.params["q"]}|#{helpers.params[:q]}|#{helpers.controller_name}|#{helpers.sanitize("<b>ok</b>")}"
  end
end
"##,
        )
        .write(
            "app/lib/date_math_probe.rb",
            r##"class CustomSuffixType < ActiveModel::Type::Value
  def cast(value)
    "#{value}!"
  end
end

class DateMathProbe
  def self.diff_days(a, b)
    a - b
  end

  def self.typed_date_sub(other)
    Date.new(2026, 5, 10) - other
  end

  def self.cast_all(raw_date, raw_dt, raw_dec, raw_float, ts, custom_num)
    kind = case ts
           when ActiveSupport::TimeWithZone, Time
             "time"
           when Date
             "date"
           else
             "other"
           end
    [
      ActiveModel::Type::Date.new.cast(raw_date),
      ActiveModel::Type::DateTime.new.cast(raw_dt),
      ActiveModel::Type::Decimal.new.cast(raw_dec),
      ActiveModel::Type::Float.new.cast(raw_float),
      ActiveModel::Type::String.new.cast(42),
      ActiveModel::Type::Integer.new.cast("7"),
      ActiveModel::Type::Value.new.cast(:raw),
      ActiveModel::Type.lookup(:date).cast(raw_date),
      ActiveRecord::Type::Date.new.cast(raw_date),
      kind,
      CustomSuffixType.new.deserialize("hi"),
      ActiveModel::Type::Decimal.new(scale: 2).cast("12.345"),
      ActiveModel::Type.lookup(:decimal, scale: 2).cast("12.345"),
      ActiveModel::Type::Integer.new.cast(custom_num),
      ActiveModel::Type::Float.new.cast(custom_num),
      ActiveModel::Type::Date.new.cast(42) - 1,
      ActiveModel::Type::Date.new.cast(raw_date) - 1
    ]
  end
end
"##,
        )
        .edit(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base",
            "class ApplicationController < ActionController::Base\n  include PolicyAuth\n  include UsedSiblingConcern",
        )
        .write(
            "config/initializers/prepender.rb",
            "OuterPrepender.prepend(InnerPrependedHelper)\nApplicationController.prepend(OuterPrepender)\n",
        )
        .write(
            "app/controllers/probes_controller.rb",
            r##"class ProbesController < ApplicationController
  helper_method :sanitize

  def show
    @san_prefix = "ctl_san"
    @comp = GreetingComponent.new(label: "card")
    @ctl_tag = helpers.current_policy_tag("ctl")
    render :show
  end

  private

  def sanitize(text)
    "#{@san_prefix}:#{text}"
  end
end
"##,
        )
        .write(
            "app/controllers/other_probes_controller.rb",
            r#"class OtherProbesController < ApplicationController
  def show
    @comp = GreetingComponent.new(label: "other")
    render :show
  end
end
"#,
        )
        .write(
            "app/views/probes/show.html.erb",
            "<%= current_policy_tag(\"view\") %>::<%= prepended_tag %>::<%= @ctl_tag %>::<%= @comp.render_card %>\n",
        )
        .write(
            "app/views/other_probes/show.html.erb",
            "<%= @comp.render_card %>\n",
        )
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  get \"/probe\", to: \"probes#show\"\n  get \"/other_probe\", to: \"other_probes#show\"",
        )
        .run_ruby(
            r##"
# 1. Untyped & statically typed Date - Date returns Rational day difference (not Date#date_days_ago crash).
diff = DateMathProbe.diff_days(Date.new(2026, 5, 10), Date.new(2026, 5, 3))
raise "Date - Date failed: #{diff.inspect}" unless diff == 7
shifted = DateMathProbe.diff_days(Date.new(2026, 5, 10), 2)
raise "Date - Integer failed: #{shifted.inspect}" unless shifted == Date.new(2026, 5, 8)
typed_diff = DateMathProbe.typed_date_sub(Date.new(2026, 5, 3))
raise "typed Date - Date failed: #{typed_diff.inspect}" unless typed_diff == 7
typed_shifted = DateMathProbe.typed_date_sub(2)
raise "typed Date - Integer failed: #{typed_shifted.inspect}" unless typed_shifted == Date.new(2026, 5, 8)

# 2. ActiveModel::Type::* (including Value#deserialize subclass dispatch, Decimal scale,
#    custom to_i/to_f objects, and pass-through Date cast arithmetic) and ActiveSupport::TimeWithZone.
custom_num = Struct.new(:n) { def to_i; n; end; def to_f; n + 0.5; end }.new(17)
d, dt, dec, flt, str, i, raw, looked, ar_d, kind, custom_deser, scaled_dec, looked_scaled, custom_i, custom_f, date_int_sub, date_str_sub = DateMathProbe.cast_all("2026-05-01", "2026-05-01T12:00:00Z", "12.5", "3.25", Time.utc(2026, 5, 1), custom_num)
raise "Date cast failed: #{d.inspect}" unless d == Date.new(2026, 5, 1)
raise "DateTime cast failed: #{dt.inspect}" unless dt.is_a?(Time)
raise "Decimal cast failed: #{dec.inspect}" unless dec == 12.5
raise "Float cast failed: #{flt.inspect}" unless flt == 3.25
raise "String cast failed: #{str.inspect}" unless str == "42"
raise "Integer cast failed: #{i.inspect}" unless i == 7
raise "Value cast failed: #{raw.inspect}" unless raw == :raw
raise "lookup(:date) failed: #{looked.inspect}" unless looked == Date.new(2026, 5, 1)
raise "ActiveRecord::Type::Date cast failed: #{ar_d.inspect}" unless ar_d == Date.new(2026, 5, 1)
raise "TimeWithZone case failed: #{kind.inspect}" unless kind == "time"
raise "Value#deserialize override failed: #{custom_deser.inspect}" unless custom_deser == "hi!"
raise "Decimal(scale: 2) failed: #{scaled_dec.inspect}" unless scaled_dec == BigDecimal("12.35")
raise "lookup(:decimal, scale: 2) failed: #{looked_scaled.inspect}" unless looked_scaled == BigDecimal("12.35")
raise "custom to_i failed: #{custom_i.inspect}" unless custom_i == 17
raise "custom to_f failed: #{custom_f.inspect}" unless custom_f == 17.5
raise "blank Integer cast failed" unless ActiveModel::Type::Integer.new.cast(" ").nil?
raise "blank Float cast failed" unless ActiveModel::Type::Float.new.cast(" ").nil?
raise "Date cast(42) - 1 failed: #{date_int_sub.inspect}" unless date_int_sub == 41
raise "Date cast(str) - 1 failed: #{date_str_sub.inspect}" unless date_str_sub == Date.new(2026, 4, 30)

# 3. ActiveRecord::Relation#where / find_by / find_sole_by / where.not with Array SQL conditions.
Article.create!(title: "Alpha", body: "first article body")
Article.create!(title: "Beta", body: "second article body")
found_pos = Article.where(["LOWER(title) = ?", "alpha"]).to_a
raise "where([sql, bind]) failed: #{found_pos.map(&:title).inspect}" unless found_pos.map(&:title) == ["Alpha"]
found_by = Article.find_by(["LOWER(title) = ?", "beta"])
raise "find_by([sql, bind]) failed: #{found_by.inspect}" unless found_by && found_by.title == "Beta"
found_named = Article.where(["LOWER(title) = :t", { t: "alpha" }]).to_a
raise "where([sql, hash]) failed: #{found_named.map(&:title).inspect}" unless found_named.map(&:title) == ["Alpha"]
found_not = Article.where.not(["LOWER(title) = ?", "alpha"]).to_a
raise "where.not([sql, bind]) failed: #{found_not.map(&:title).inspect}" unless found_not.map(&:title) == ["Beta"]
found_empty = Article.where([]).to_a
raise "where([]) failed: #{found_empty.size}" unless found_empty.size == 2
sole_empty = Article.where(title: "Alpha").find_sole_by([])
raise "find_sole_by([]) failed: #{sole_empty.inspect}" unless sole_empty && sole_empty.title == "Alpha"

# 4. Controller-included lib concern helper_method (including transitive prepend), sibling non-leakage,
#    helpers.params[:q] Symbol key, and controller-scoped helper_method :sanitize dispatch vs fallback.
raise "unused sibling helper leaked" if ActionController::Base.rh_controller_helper_methods.key?("leaked_sibling_helper")
raise "unused gem helper leaked" if ActionController::Base.rh_controller_helper_methods.key?("should_not_leak")

status, _headers, body = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/probe",
  "QUERY_STRING" => "q=hello",
  "rack.input" => StringIO.new("")
})
html = body.each.to_a.join
raise "probe status=#{status} body=#{html.inspect}" unless status == 200 && html.include?("allowed:view::prep_ok::allowed:ctl::Ada|allowed:card|prep_ok|GET|hello|hello|probes|ctl_san:")

status2, _headers2, body2 = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/other_probe",
  "QUERY_STRING" => "q=world",
  "rack.input" => StringIO.new("")
})
html2 = body2.each.to_a.join
raise "other_probe status=#{status2} body=#{html2.inspect}" unless status2 == 200 && html2.include?("Ada|allowed:other|prep_ok|GET|world|world|other_probes|&lt;b&gt;ok&lt;/b&gt;") && !html2.include?("ctl_san:")

puts "wave10a_ok"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("wave10a_ok"), "{}", run.stdout);
}

#[test]
fn test_inner_class_source_file_path_matches_enclosing_test_directory() {
    let (emitted, _errors) = emit_and_run::real_blog()
        .write("test/support/budget.yml", "max: 10\n")
        .write(
            "test/support/budget_helper.rb",
            r#"module BudgetHelper
  PATH = File.expand_path("budget.yml", __dir__)
end
"#,
        )
        .write(
            "test/models/budget_probe_test.rb",
            r#"require "test_helper"
require_relative "../support/budget_helper"

class BudgetProbeTest < ActiveSupport::TestCase
  include BudgetHelper

  test "resolves budget path from test/models" do
    assert File.exist?(BudgetHelper::PATH), "missing #{BudgetHelper::PATH}"
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);

    let test_file = emitted.join("test/models/budget_probe_test.rb");
    assert!(test_file.exists(), "expected emitted test/models/budget_probe_test.rb");
    let content = std::fs::read_to_string(&test_file).unwrap();
    assert!(
        !content.contains("\"../test/support\""),
        "spliced inner helper in test/models/ must not expand relative to test/:\n{content}"
    );
    let out = std::process::Command::new("ruby")
        .current_dir(&*emitted)
        .args(["-Itest", "-I.", "test/models/budget_probe_test.rb"])
        .output()
        .expect("run emitted test");
    assert!(
        out.status.success(),
        "emitted test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn time_with_zone_errors_outside_shared_time_when_arm() {
    let (_, is_a_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/twz_is_a_probe.rb",
            r#"class TwzIsAProbe
  def self.zoned?
    Time.current.is_a?(ActiveSupport::TimeWithZone)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        is_a_errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
        "expected is_a?(ActiveSupport::TimeWithZone) to report an error, got: {is_a_errors:#?}"
    );

    let (_, split_arm_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/twz_split_arm_probe.rb",
            r#"class TwzSplitArmProbe
  def self.label
    case Time.current
    when ActiveSupport::TimeWithZone then "zoned"
    when Time then "time"
    end
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        split_arm_errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
        "expected separate `when ActiveSupport::TimeWithZone` arm to report an error, got: {split_arm_errors:#?}"
    );

    let (_, spinel_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/type_probe.rb",
            r#"class TypeProbe
  def self.check(x)
    case x
    when ActiveSupport::TimeWithZone
      ActiveModel::Type::Date.new.cast("2026-05-01")
    end
  end
end
"#,
        )
        .emit(BuildTarget::Spinel);
    assert!(
        spinel_errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
        "expected Spinel to report standalone ActiveSupport::TimeWithZone, got: {spinel_errors:#?}"
    );
    assert!(
        spinel_errors.iter().any(|e| e.contains("ActiveModel::Type::Date")),
        "expected Spinel to report ActiveModel::Type::Date unsupported, got: {spinel_errors:#?}"
    );

    // Separate empty `when` clauses must keep the unresolved constant error.
    let (_, empty_split_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/twz_empty_split_probe.rb",
            r#"class TwzEmptySplitProbe
  def self.check(x)
    case x
    when ActiveSupport::TimeWithZone
    when Time
    end
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        empty_split_errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
        "expected separate empty `when ActiveSupport::TimeWithZone` clause to report an error, got: {empty_split_errors:#?}"
    );

    // A user-defined lexical `ActiveSupport::TimeWithZone` (class OR value constant) must not be folded away.
    let run = emit_and_run::real_blog()
        .write(
            "app/lib/custom_twz_probe.rb",
            r#"module CustomTwzSpace
  module ActiveSupport
    class TimeWithZone
    end
  end

  class Matcher
    def self.classify(val)
      case val
      when ActiveSupport::TimeWithZone, Time
        "matched"
      else
        "other"
      end
    end
  end
end

module ValueTwzSpace
  module ActiveSupport
    TimeWithZone = 7
  end

  class Matcher
    def self.classify(val)
      case val
      when ActiveSupport::TimeWithZone, Time
        "matched"
      else
        "other"
      end
    end
  end
end
"#,
        )
        .run_ruby(
            r#"
raise "custom class lost" unless CustomTwzSpace::Matcher.classify(CustomTwzSpace::ActiveSupport::TimeWithZone.new) == "matched"
raise "Time lost" unless CustomTwzSpace::Matcher.classify(Time.utc(2026, 5, 1)) == "matched"
raise "other failed" unless CustomTwzSpace::Matcher.classify("nope") == "other"
raise "value constant lost" unless ValueTwzSpace::Matcher.classify(7) == "matched"
raise "value other failed" unless ValueTwzSpace::Matcher.classify(8) == "other"
puts "custom_twz_ok"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("custom_twz_ok"), "{}", run.stdout);
}

fn disjunctive_twz_positive_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/lib/twz_or_probe.rb",
            r#"class TwzOrProbe
  def initialize(ts)
    @ts = ts
  end

  def self.guard_omit(value)
    return :omit unless value.is_a?(Time) || value.is_a?(DateTime) || value.is_a?(ActiveSupport::TimeWithZone)
    :keep
  end

  def self.direct_bool(value)
    value.is_a?(Time) || value.is_a?(DateTime) || value.is_a?(ActiveSupport::TimeWithZone)
  end

  def self.reversed_pair(value)
    value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(Time)
  end

  def self.reversed_with_datetime(value)
    value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(DateTime) || value.is_a?(Time)
  end

  def self.right_paren(value)
    value.is_a?(Time) || (value.is_a?(DateTime) || value.is_a?(ActiveSupport::TimeWithZone))
  end

  def self.reversed_right_paren(value)
    value.is_a?(ActiveSupport::TimeWithZone) || (value.is_a?(DateTime) || value.is_a?(Time))
  end

  def self.word_or(value)
    value.is_a?(ActiveSupport::TimeWithZone) or value.is_a?(Time)
  end

  def self.kind_of_pair(value)
    value.kind_of?(ActiveSupport::TimeWithZone) || value.kind_of?(Time)
  end

  def self.mixed_kind_of(value)
    value.is_a?(Time) || value.kind_of?(ActiveSupport::TimeWithZone)
  end

  def self.duplicate_twz(value)
    value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(Time)
  end

  def self.duplicate_twz_around_datetime(value)
    value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(DateTime) || value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(Time)
  end

  def self.rooted_pair(value)
    value.is_a?(::ActiveSupport::TimeWithZone) || value.is_a?(::Time)
  end

  def ivar_temporal?
    @ts.is_a?(ActiveSupport::TimeWithZone) || @ts.is_a?(Time)
  end

  def self_temporal?
    is_a?(ActiveSupport::TimeWithZone) || self.is_a?(Time)
  end
end

module CustomTwzSpace
  module ActiveSupport
    class TimeWithZone
    end
  end

  class RootedFoldProbe
    def self.rooted_temporal?(value)
      value.is_a?(::ActiveSupport::TimeWithZone) || value.is_a?(Time)
    end

    def self.lexical_temporal?(value)
      value.is_a?(ActiveSupport::TimeWithZone) || value.is_a?(Time)
    end
  end
end
"#,
        )
}

const DISJUNCTIVE_TWZ_POSITIVE_SCRIPT: &str = r#"
t = Time.utc(2026, 5, 1, 12, 0, 0)
dt = DateTime.new(2026, 5, 1, 12, 0, 0)
d = Date.new(2026, 5, 1)

raise "guard_omit(Time)" unless TwzOrProbe.guard_omit(t) == :keep
raise "guard_omit(DateTime)" unless TwzOrProbe.guard_omit(dt) == :keep
raise "guard_omit(Date)" unless TwzOrProbe.guard_omit(d) == :omit
raise "guard_omit(String)" unless TwzOrProbe.guard_omit("nope") == :omit
raise "guard_omit(nil)" unless TwzOrProbe.guard_omit(nil) == :omit

raise "direct_bool(Time)" unless TwzOrProbe.direct_bool(t) == true
raise "direct_bool(DateTime)" unless TwzOrProbe.direct_bool(dt) == true
raise "direct_bool(Date)" unless TwzOrProbe.direct_bool(d) == false
raise "direct_bool(String)" unless TwzOrProbe.direct_bool("nope") == false
raise "direct_bool(nil)" unless TwzOrProbe.direct_bool(nil) == false

raise "reversed_pair(Time)" unless TwzOrProbe.reversed_pair(t) == true
raise "reversed_pair(String)" unless TwzOrProbe.reversed_pair("nope") == false
raise "reversed_with_datetime(Time)" unless TwzOrProbe.reversed_with_datetime(t) == true
raise "reversed_with_datetime(DateTime)" unless TwzOrProbe.reversed_with_datetime(dt) == true
raise "reversed_with_datetime(Date)" unless TwzOrProbe.reversed_with_datetime(d) == false

raise "right_paren(Time)" unless TwzOrProbe.right_paren(t) == true
raise "right_paren(DateTime)" unless TwzOrProbe.right_paren(dt) == true
raise "right_paren(String)" unless TwzOrProbe.right_paren("nope") == false
raise "reversed_right_paren(Time)" unless TwzOrProbe.reversed_right_paren(t) == true
raise "reversed_right_paren(DateTime)" unless TwzOrProbe.reversed_right_paren(dt) == true
raise "reversed_right_paren(String)" unless TwzOrProbe.reversed_right_paren("nope") == false

raise "word_or(Time)" unless TwzOrProbe.word_or(t) == true
raise "word_or(String)" unless TwzOrProbe.word_or("nope") == false
raise "kind_of_pair(Time)" unless TwzOrProbe.kind_of_pair(t) == true
raise "kind_of_pair(String)" unless TwzOrProbe.kind_of_pair("nope") == false
raise "mixed_kind_of(Time)" unless TwzOrProbe.mixed_kind_of(t) == true
raise "mixed_kind_of(String)" unless TwzOrProbe.mixed_kind_of("nope") == false

raise "duplicate_twz(Time)" unless TwzOrProbe.duplicate_twz(t) == true
raise "duplicate_twz(String)" unless TwzOrProbe.duplicate_twz("nope") == false
raise "duplicate_twz_around_datetime(Time)" unless TwzOrProbe.duplicate_twz_around_datetime(t) == true
raise "duplicate_twz_around_datetime(DateTime)" unless TwzOrProbe.duplicate_twz_around_datetime(dt) == true
raise "duplicate_twz_around_datetime(String)" unless TwzOrProbe.duplicate_twz_around_datetime("nope") == false

raise "rooted_pair(Time)" unless TwzOrProbe.rooted_pair(t) == true
raise "rooted_pair(String)" unless TwzOrProbe.rooted_pair("nope") == false

raise "ivar_temporal?(Time)" unless TwzOrProbe.new(t).ivar_temporal? == true
raise "ivar_temporal?(String)" unless TwzOrProbe.new("nope").ivar_temporal? == false
raise "self_temporal?" unless TwzOrProbe.new(t).self_temporal? == false

custom_twz = CustomTwzSpace::ActiveSupport::TimeWithZone.new
raise "rooted_temporal?(Time)" unless CustomTwzSpace::RootedFoldProbe.rooted_temporal?(t) == true
raise "rooted_temporal?(custom_twz)" unless CustomTwzSpace::RootedFoldProbe.rooted_temporal?(custom_twz) == false
raise "lexical_temporal?(custom_twz)" unless CustomTwzSpace::RootedFoldProbe.lexical_temporal?(custom_twz) == true
raise "lexical_temporal?(Time)" unless CustomTwzSpace::RootedFoldProbe.lexical_temporal?(t) == true
raise "lexical_temporal?(String)" unless CustomTwzSpace::RootedFoldProbe.lexical_temporal?("nope") == false

puts "disjunctive_twz_ok"
"#;

#[test]
fn disjunctive_time_with_zone_folds_with_sibling_time_cruby() {
    // Include a `Time` subclass exercising implicit/explicit `self` on CRuby only
    // (kept out of the Spinel variant).
    let run = disjunctive_twz_positive_overlay()
        .write(
            "app/lib/custom_time_subclass.rb",
            r#"class CustomTime < Time
  def temporal?
    is_a?(Time) || is_a?(ActiveSupport::TimeWithZone)
  end

  def temporal_mixed_self?
    is_a?(ActiveSupport::TimeWithZone) || self.is_a?(Time)
  end
end
"#,
        )
        .run_ruby(&format!(
            "{DISJUNCTIVE_TWZ_POSITIVE_SCRIPT}\nct = CustomTime.utc(2026, 5, 1, 12, 0, 0)\nraise \"CustomTime#temporal?\" unless ct.temporal? == true\nraise \"CustomTime#temporal_mixed_self?\" unless ct.temporal_mixed_self? == true\nputs \"custom_time_self_ok\"\n"
        ));
    run.assert_passes();
    assert!(run.stdout.contains("disjunctive_twz_ok"), "{}", run.stdout);
    assert!(run.stdout.contains("custom_time_self_ok"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn disjunctive_time_with_zone_folds_with_sibling_time_spinel() {
    let run = disjunctive_twz_positive_overlay().run_spinel(DISJUNCTIVE_TWZ_POSITIVE_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("disjunctive_twz_ok"), "{}", run.stdout);
}

#[test]
fn disjunctive_time_with_zone_refuses_unsafe_shapes() {
    let cases: &[(&str, &str)] = &[
        (
            "instance_of_pair",
            r#"class TwzNegProbe
  def self.check(x)
    x.instance_of?(Time) || x.instance_of?(ActiveSupport::TimeWithZone)
  end
end
"#,
        ),
        (
            "different_receivers",
            r#"class TwzNegProbe
  def self.check(a, b)
    a.is_a?(Time) || b.is_a?(ActiveSupport::TimeWithZone)
  end
end
"#,
        ),
        (
            "different_receiver_in_between",
            r#"class TwzNegProbe
  def self.check(x, y)
    x.is_a?(ActiveSupport::TimeWithZone) || y.is_a?(Date) || x.is_a?(Time)
  end
end
"#,
        ),
        (
            "scalar_value_const_in_between",
            r#"class TwzNegProbe
  NUM = 7

  def self.check(x)
    x.is_a?(ActiveSupport::TimeWithZone) || x.is_a?(NUM) || x.is_a?(Time)
  end
end
"#,
        ),
        (
            "class_typed_instance_value_const_in_between",
            r#"class TwzFoo
end

class TwzNegProbe
  DEFAULT_FOO = TwzFoo.new

  def self.check(x)
    x.is_a?(ActiveSupport::TimeWithZone) || x.is_a?(DEFAULT_FOO) || x.is_a?(Time)
  end
end
"#,
        ),
        (
            "no_time_sibling",
            r#"class TwzNegProbe
  def self.check(x)
    x.is_a?(DateTime) || x.is_a?(ActiveSupport::TimeWithZone)
  end
end
"#,
        ),
        (
            "impure_defined_method_receiver",
            r#"class TwzNegProbe
  def self.fetch
    Time.utc(2026, 5, 1)
  end

  def self.check
    fetch.is_a?(Time) || fetch.is_a?(ActiveSupport::TimeWithZone)
  end
end
"#,
        ),
        (
            "impure_side_effect_in_between",
            r#"class TwzNegProbe
  def self.side_effect
    false
  end

  def self.check(x)
    x.is_a?(ActiveSupport::TimeWithZone) || side_effect || x.is_a?(Time)
  end
end
"#,
        ),
        (
            "nil_literal_in_between",
            r#"class TwzNegProbe
  def self.check(x)
    x.is_a?(ActiveSupport::TimeWithZone) || nil || x.is_a?(Time)
  end
end
"#,
        ),
        (
            "lexically_shadowed_time_class",
            r#"module ShadowTimeClass
  class Time
  end

  class Probe
    def self.check(x)
      x.is_a?(Time) || x.is_a?(ActiveSupport::TimeWithZone)
    end
  end
end
"#,
        ),
        (
            "lexically_shadowed_time_value",
            r#"module ShadowTimeValue
  Time = 7

  class Probe
    def self.check(x)
      x.is_a?(Time) || x.is_a?(ActiveSupport::TimeWithZone)
    end
  end
end
"#,
        ),
    ];

    for (label, source) in cases {
        let (_, errors) = emit_and_run::real_blog()
            .write("app/lib/twz_neg_probe.rb", source)
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
            "case `{label}` must NOT fold and must report ActiveSupport::TimeWithZone error; got: {errors:#?}"
        );
    }
}

#[test]
fn time_with_zone_preserves_user_defined_value_constants_in_ruby_and_erb() {
    // Finding 1: top-level dynamic value constant `ActiveSupport::TimeWithZone = Helper.target_class`
    // (untyped in pass 1 and unindexed in ERB views) must NOT be folded away in either `||` or
    // `case`/`when`, on Ruby target (not Spinel due to active_support_core_ext.rb).
    let run = emit_and_run::real_blog()
        .write(
            "app/lib/twz_dynamic_value.rb",
            r#"class DynamicTwzTarget
end

class DynamicTwzHelper
  def self.target_class
    DynamicTwzTarget
  end
end

module ActiveSupport
  TimeWithZone = DynamicTwzHelper.target_class
end

class DynamicTwzProbe
  def self.or_check(val)
    val.is_a?(ActiveSupport::TimeWithZone) || val.is_a?(Time)
  end

  def self.case_check(val)
    case val
    when ActiveSupport::TimeWithZone, Time
      "matched"
    else
      "other"
    end
  end
end

module LexicalValueTwzSpace
  class Target
  end

  def self.target
    Target
  end

  module ActiveSupport
    TimeWithZone = LexicalValueTwzSpace.target
  end

  class Matcher
    def self.or_check(val)
      val.is_a?(ActiveSupport::TimeWithZone) || val.is_a?(Time)
    end
  end
end
"#,
        )
        .write(
            "app/controllers/twz_probes_controller.rb",
            r#"class TwzProbesController < ApplicationController
  def show
    @val = params["kind"] == "target" ? DynamicTwzTarget.new : (params["kind"] == "time" ? Time.utc(2026, 5, 1) : "nope")
    render :show
  end
end
"#,
        )
        .write(
            "app/views/twz_probes/show.html.erb",
            "<%= (@val.is_a?(ActiveSupport::TimeWithZone) || @val.is_a?(Time)) ? 'or:yes' : 'or:no' %>|<%= case @val when ActiveSupport::TimeWithZone, Time then 'case:yes' else 'case:no' end %>\n",
        )
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  get \"/twz_probe\", to: \"twz_probes#show\"",
        )
        .run_ruby(
            r#"
target = DynamicTwzTarget.new
t = Time.utc(2026, 5, 1)

raise "top-level or_check(target)" unless DynamicTwzProbe.or_check(target) == true
raise "top-level or_check(Time)" unless DynamicTwzProbe.or_check(t) == true
raise "top-level or_check(nope)" unless DynamicTwzProbe.or_check("nope") == false

raise "top-level case_check(target)" unless DynamicTwzProbe.case_check(target) == "matched"
raise "top-level case_check(Time)" unless DynamicTwzProbe.case_check(t) == "matched"
raise "top-level case_check(nope)" unless DynamicTwzProbe.case_check("nope") == "other"

lex_target = LexicalValueTwzSpace::Target.new
raise "lexical or_check(target)" unless LexicalValueTwzSpace::Matcher.or_check(lex_target) == true
raise "lexical or_check(Time)" unless LexicalValueTwzSpace::Matcher.or_check(t) == true
raise "lexical or_check(nope)" unless LexicalValueTwzSpace::Matcher.or_check("nope") == false

status_t, _h1, body_t = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/twz_probe",
  "QUERY_STRING" => "kind=target",
  "rack.input" => StringIO.new("")
})
html_t = body_t.each.to_a.join
raise "view target failed: status=#{status_t} body=#{html_t.inspect}" unless status_t == 200 && html_t.include?("or:yes|case:yes")

status_n, _h2, body_n = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/twz_probe",
  "QUERY_STRING" => "kind=nope",
  "rack.input" => StringIO.new("")
})
html_n = body_n.each.to_a.join
raise "view nope failed: status=#{status_n} body=#{html_n.inspect}" unless status_n == 200 && html_n.include?("or:no|case:no")

puts "dynamic_twz_preserved_ok"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("dynamic_twz_preserved_ok"), "{}", run.stdout);

    // Verify emitted Ruby files (both the library class and the view) still contain
    // both the `||` and `case`/`when` references to `ActiveSupport::TimeWithZone`.
    let mut probe_src = None;
    let mut view_src = None;
    let mut stack = vec![run.emitted.join("app")];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if let Ok(src) = std::fs::read_to_string(&path) {
                    if src.contains("class DynamicTwzProbe") {
                        probe_src = Some((path.clone(), src.clone()));
                    }
                    if src.contains("or:yes") && src.contains("case:yes") {
                        view_src = Some((path, src));
                    }
                }
            }
        }
    }
    let (probe_path, probe_src) =
        probe_src.expect("expected emitted file defining DynamicTwzProbe");
    assert!(
        probe_src.matches("ActiveSupport::TimeWithZone").count() >= 2,
        "expected emitted {} to keep ActiveSupport::TimeWithZone in both || and case/when:\n{probe_src}",
        probe_path.display()
    );
    let (view_path, view_src) =
        view_src.expect("expected emitted view file rendering twz_probes/show");
    assert!(
        view_src.matches("ActiveSupport::TimeWithZone").count() >= 2,
        "expected emitted view {} to keep ActiveSupport::TimeWithZone in both || and case/when:\n{view_src}",
        view_path.display()
    );
}

#[test]
fn disjunctive_time_with_zone_folds_in_erb_view_cruby() {
    // Positive ERB view test: views are not indexed by the constant resolver (no per-span
    // answer), yet `||` with sibling `Time` on the same pure receiver must still fold cleanly.
    let run = emit_and_run::real_blog()
        .write(
            "app/controllers/twz_erb_fold_controller.rb",
            r#"class TwzErbFoldController < ApplicationController
  def show
    @val = case params["kind"]
           when "time" then Time.utc(2026, 5, 1, 12, 0, 0)
           when "datetime" then DateTime.new(2026, 5, 1, 12, 0, 0)
           else "nope"
           end
    render :show
  end
end
"#,
        )
        .write(
            "app/views/twz_erb_fold/show.html.erb",
            "<% v = @val %><%= (@val.is_a?(ActiveSupport::TimeWithZone) || @val.is_a?(Time)) ? 'ivar:yes' : 'ivar:no' %>|<%= (v.is_a?(Time) || v.is_a?(DateTime) || v.is_a?(ActiveSupport::TimeWithZone)) ? 'local:yes' : 'local:no' %>\n",
        )
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  get \"/twz_erb_fold\", to: \"twz_erb_fold#show\"",
        )
        .run_ruby(
            r#"
fetch = ->(kind) do
  status, _h, body = Main.run_rack({
    "REQUEST_METHOD" => "GET",
    "PATH_INFO" => "/twz_erb_fold",
    "QUERY_STRING" => "kind=#{kind}",
    "rack.input" => StringIO.new("")
  })
  [status, body.each.to_a.join]
end

st_t, html_t = fetch.call("time")
raise "time view failed: #{st_t} #{html_t.inspect}" unless st_t == 200 && html_t.include?("ivar:yes|local:yes")

st_dt, html_dt = fetch.call("datetime")
raise "datetime view failed: #{st_dt} #{html_dt.inspect}" unless st_dt == 200 && html_dt.include?("ivar:no|local:yes")

st_n, html_n = fetch.call("nope")
raise "nope view failed: #{st_n} #{html_n.inspect}" unless st_n == 200 && html_n.include?("ivar:no|local:no")

puts "erb_twz_fold_ok"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("erb_twz_fold_ok"), "{}", run.stdout);

    // Confirm the emitted view folded away both `ActiveSupport::TimeWithZone` checks.
    let mut view_src = None;
    let mut stack = vec![run.emitted.join("app")];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if let Ok(src) = std::fs::read_to_string(&path)
                    && src.contains("ivar:yes")
                    && src.contains("local:yes")
                {
                    view_src = Some((path, src));
                }
            }
        }
    }
    let (view_path, view_src) =
        view_src.expect("expected emitted view file rendering twz_erb_fold/show");
    assert!(
        !view_src.contains("ActiveSupport::TimeWithZone"),
        "expected emitted view {} to fold away ActiveSupport::TimeWithZone:\n{view_src}",
        view_path.display()
    );
}

#[test]
fn disjunctive_time_with_zone_skips_fold_when_app_overrides_is_a_or_kind_of() {
    // Finding 3: each custom override lives in its OWN isolated real_blog() overlay so it
    // does not contaminate other tests, and must cause the `||` fold to be skipped.
    let overrides: &[(&str, &str, &str)] = &[
        (
            "def_is_a",
            "app/lib/custom_proxy.rb",
            r#"class CustomProxy
  def is_a?(_klass)
    false
  end
end
"#,
        ),
        (
            "define_method_is_a",
            "app/lib/custom_proxy.rb",
            r#"class CustomDefineProxy
  define_method(:is_a?) { |_klass| false }
end
"#,
        ),
        (
            "alias_method_kind_of",
            "app/lib/custom_proxy.rb",
            r#"class CustomAliasProxy
  def fake_kind?(_klass)
    false
  end

  alias_method :kind_of?, :fake_kind?
end
"#,
        ),
        (
            "model_keyword_alias_is_a",
            "app/models/custom_alias_model.rb",
            r#"class CustomAliasModel < ApplicationRecord
  self.table_name = "articles"

  def matches_kind?(_k) = false
  alias is_a? matches_kind?
end
"#,
        ),
    ];

    for (label, path, proxy_src) in overrides {
        let (_, errors) = emit_and_run::real_blog()
            .write(path, proxy_src)
            .write(
                "app/lib/twz_guard_probe.rb",
                r#"class TwzGuardProbe
  def self.temporal?(x)
    x.is_a?(Time) || x.is_a?(ActiveSupport::TimeWithZone)
  end
end
"#,
            )
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
            "override `{label}` must disable the || fold and report ActiveSupport::TimeWithZone error; got: {errors:#?}"
        );
    }
}
