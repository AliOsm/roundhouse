//! Regressions for CRuby/Ruby-family runtime & lowering fixes:
//! 1. Spliced test `inner_classes` compute `SOURCE_FILE_PATH` / `__dir__` relative to the
//!    enclosing test file's directory (`test/models/`, `test/controllers/`), not `test/`.
//! 2. Untyped `Date - x` stays on native Ruby `Date#-` so `Date - Date` returns a `Rational`
//!    instead of lowering to `ActiveSupport.date_days_ago` (`undefined method '-@' for Date`).
//! 3. `ActiveRecord::Relation#where` / `find_by` / `where.not` unpack single Array SQL
//!    conditions (`["LOWER(title) = ?", val]`, `["LOWER(title) = :t", { t: val }]`, `[]`).
//! 4. `ActiveModel::Type::{Value, String, Integer, Float, Decimal, Date, DateTime}`,
//!    `ActiveRecord::Type::{Float, Decimal, Date}`, and `ActiveSupport::TimeWithZone`
//!    work on Ruby/JRuby and are reported as `ruby_family_runtime_constant` on Spinel.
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
    "#{helpers.current_viewer_name}|#{helpers.current_policy_tag(@label)}|#{method_tag}|#{helpers.params["q"]}|#{helpers.controller_name}"
  end
end
"##,
        )
        .write(
            "app/lib/date_math_probe.rb",
            r#"class DateMathProbe
  def self.diff_days(a, b)
    a - b
  end

  def self.cast_all(raw_date, raw_dt, raw_dec, raw_float, ts)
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
      kind
    ]
  end
end
"#,
        )
        .edit(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base",
            "class ApplicationController < ActionController::Base\n  include PolicyAuth",
        )
        .write(
            "app/controllers/probes_controller.rb",
            r#"class ProbesController < ApplicationController
  def show
    @comp = GreetingComponent.new(label: "card")
    @ctl_tag = helpers.current_policy_tag("ctl")
    render :show
  end
end
"#,
        )
        .write(
            "app/views/probes/show.html.erb",
            "<%= current_policy_tag(\"view\") %>::<%= @ctl_tag %>::<%= @comp.render_card %>\n",
        )
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  get \"/probe\", to: \"probes#show\"",
        )
        .run_ruby(
            r##"
# 1. Untyped Date - Date returns Rational day difference (not Date#date_days_ago crash).
diff = DateMathProbe.diff_days(Date.new(2026, 5, 10), Date.new(2026, 5, 3))
raise "Date - Date failed: #{diff.inspect}" unless diff == 7
shifted = DateMathProbe.diff_days(Date.new(2026, 5, 10), 2)
raise "Date - Integer failed: #{shifted.inspect}" unless shifted == Date.new(2026, 5, 8)

# 2. ActiveModel::Type::* and ActiveSupport::TimeWithZone value constant.
d, dt, dec, flt, str, i, raw, looked, ar_d, kind = DateMathProbe.cast_all("2026-05-01", "2026-05-01T12:00:00Z", "12.5", "3.25", Time.utc(2026, 5, 1))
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

# 3. ActiveRecord::Relation#where / find_by / where.not with Array SQL conditions.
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

# 4. Controller-included lib concern helper_method in view AND ViewComponent helpers.<m> / helpers.request / helpers.params.
status, _headers, body = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/probe",
  "QUERY_STRING" => "q=hello",
  "rack.input" => StringIO.new("")
})
html = body.each.to_a.join
raise "probe status=#{status} body=#{html.inspect}" unless status == 200 && html.include?("allowed:view::allowed:ctl::Ada|allowed:card|GET|hello|probes")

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
fn spinel_reports_overlay_only_types_and_time_with_zone() {
    let (_, errors) = emit_and_run::real_blog()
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
        errors.iter().any(|e| e.contains("ActiveSupport::TimeWithZone")),
        "expected Spinel to report ActiveSupport::TimeWithZone unsupported, got: {errors:#?}"
    );
    assert!(
        errors.iter().any(|e| e.contains("ActiveModel::Type::Date")),
        "expected Spinel to report ActiveModel::Type::Date unsupported, got: {errors:#?}"
    );
}
