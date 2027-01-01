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
