//! Shared app for `ActiveSupport::Duration.parse` and
//! `ActiveSupport::Duration::ISO8601Parser::ParsingError` (exercised on CRuby
//! in `emit_and_run::duration_parse` and natively on Spinel in
//! `spinel_toolchain::duration_parse`).

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/durations_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/duration_probe.rb", PROBE)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/durations_controller.rb", CONTROLLER)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/durations\", to: \"durations#show\"\nend\n",
        )
        .write(TEST, TEST_BODY)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
end
"##;

const PROBE: &str = r##"class DurationProbe
  def self.parse_summary(iso)
    d = ActiveSupport::Duration.parse(iso)
    "#{d.value.class}|#{d.value}|#{d.to_i}|#{d.inspect}"
  end

  def self.parse_compare(a, b)
    da = ActiveSupport::Duration.parse(a)
    db = ActiveSupport::Duration.parse(b)
    "#{da == db}|#{da <=> db}"
  end

  def self.add_one_month_from_jan31
    t = Time.utc(2020, 1, 31, 3, 4, 5) + ActiveSupport::Duration.parse("P1M")
    t == Time.utc(2020, 2, 29, 3, 4, 5)
  end

  def self.rescue_kind(iso)
    ActiveSupport::Duration.parse(iso)
    "ok"
  rescue ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    "parsing:#{e.is_a?(ArgumentError)}:#{e.message}"
  rescue ArgumentError => e
    "arg:#{e.is_a?(ActiveSupport::Duration::ISO8601Parser::ParsingError)}:#{e.message}"
  end

  def self.rescue_class_only(iso)
    ActiveSupport::Duration.parse(iso)
    "ok"
  rescue ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    "parsing:#{e.is_a?(ArgumentError)}"
  rescue ArgumentError => e
    "arg:#{e.is_a?(ActiveSupport::Duration::ISO8601Parser::ParsingError)}"
  end

  def self.parse_any(raw)
    "ok:#{ActiveSupport::Duration.parse(raw).to_i}"
  rescue TypeError => e
    "type:#{e.message}"
  end
end
"##;

const CONTROLLER: &str = r##"class DurationsController < ApplicationController
  def show
    d = ActiveSupport::Duration.parse(params[:iso])
    render plain: "#{d.to_i}|#{d.inspect}"
  rescue ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    render plain: "error:#{e.message}", status: :unprocessable_entity
  end
end
"##;

const TEST_BODY: &str = r##"require "test_helper"

class DurationsControllerTest < ActionDispatch::IntegrationTest
  test "ActiveSupport::Duration.parse parses valid ISO 8601 durations and calendar math" do
    assert_equal "Integer|5445|5445|1 hour, 30 minutes, and 45 seconds", DurationProbe.parse_summary("PT1H30M45S")
    assert_equal "Integer|1209600|1209600|2 weeks", DurationProbe.parse_summary("P2W")
    assert_equal "Integer|-93600|-93600|-1 days and -2 hours", DurationProbe.parse_summary("-P1DT2H")
    assert_equal "Float|1.5|1|1.5 seconds", DurationProbe.parse_summary("PT1.5S")
    assert_equal "Float|1.5|1|1.5 seconds", DurationProbe.parse_summary("PT1,5S")
    assert_equal "Float|3602.0|3602|1.0 hour and 2 seconds", DurationProbe.parse_summary("PT1.0H2S")
    assert_equal "Integer|7200|7200|2 hours", DurationProbe.parse_summary("PT1H2H")
    assert_equal "Integer|3600|3600|1 hour", DurationProbe.parse_summary("PT1H0M")
    assert_equal "Integer|0|0|0 days", DurationProbe.parse_summary("P0D")

    assert_equal "true|0", DurationProbe.parse_compare("PT1H", "PT60M")
    assert_equal "false|-1", DurationProbe.parse_compare("PT1H", "PT2H")
    assert_equal "false|1", DurationProbe.parse_compare("PT2H", "PT1H")

    assert_equal true, DurationProbe.add_one_month_from_jan31
  end

  test "ActiveSupport::Duration.parse raises ParsingError, ArgumentError, and TypeError" do
    assert_equal "parsing:true:Invalid ISO 8601 duration: \"\" is empty duration", DurationProbe.rescue_kind("")
    assert_equal "parsing:true:Invalid ISO 8601 duration: \"P1W0D\" mixing weeks with other date parts not allowed", DurationProbe.rescue_kind("P1W0D")
    assert_equal "parsing:true:Invalid ISO 8601 duration: \"P1DT\" time part marker is present but time part is empty", DurationProbe.rescue_kind("P1DT")
    assert_equal "parsing:true:Invalid ISO 8601 duration: \"PT1.5H2M\" (only last part can be fractional)", DurationProbe.rescue_kind("PT1.5H2M")
    assert_equal "parsing:true:Invalid ISO 8601 duration: \"PT1Hfoo\"", DurationProbe.rescue_kind("PT1Hfoo")

    # Assert ParsingError class only on NUL/non-ASCII inputs for Spinel inspect safety.
    assert_equal "parsing:true", DurationProbe.rescue_class_only("P1D\0")
    assert_equal "parsing:true", DurationProbe.rescue_class_only("P1D\xFF".b)

    # Invalid UTF-8 raises plain ArgumentError, not ParsingError.
    bad_utf8 = "P1D\xFF".b.dup.force_encoding("UTF-8")
    assert_equal "arg:false:invalid byte sequence in UTF-8", DurationProbe.rescue_kind(bad_utf8)

    # Non-String inputs raise TypeError with Rails messages.
    assert_equal "ok:1", DurationProbe.parse_any("PT1S")
    assert_equal "type:no implicit conversion of nil into String", DurationProbe.parse_any(nil)
    assert_equal "type:no implicit conversion of true into String", DurationProbe.parse_any(true)
    assert_equal "type:no implicit conversion of false into String", DurationProbe.parse_any(false)
    assert_equal "type:no implicit conversion of Integer into String", DurationProbe.parse_any(123)
  end

  test "controller rescues ISO8601Parser::ParsingError on invalid params" do
    get "/durations", params: { iso: "PT1H30M" }
    assert_response :success
    assert_equal "5400|1 hour and 30 minutes", response.body

    get "/durations", params: { iso: "bad" }
    assert_response :unprocessable_entity
    assert_equal "error:Invalid ISO 8601 duration: \"bad\"", response.body
  end
end
"##;
