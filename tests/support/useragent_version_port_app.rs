//! Shared app for `UserAgent#bot?` and the `UserAgent::Version` port
//! (exercised on CRuby in `emit_and_run::useragent_version_port` and natively
//! on Spinel in `spinel_toolchain::useragent_version_port`).

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/browser_checks_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/catalog.rb", "module Catalog\nend\n")
        .write(
            "app/models/catalog/version.rb",
            "class Catalog::Version\n  def empty?\n    true\n  end\nend\n",
        )
        .write("app/models/browser_policy.rb", BROWSER_POLICY)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/browser_checks_controller.rb", CONTROLLER)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/browser_check\", to: \"browser_checks#show\"\nend\n",
        )
        .write(TEST, TEST_BODY)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
end
"##;

const BROWSER_POLICY: &str = r##"class BrowserPolicy
  VERSION_46 = ::UserAgent::Version.new("46")
  VERSION_10 = UserAgent::Version.new("10")

  def self.bot?(ua)
    UserAgent.parse(ua).bot?
  end

  def self.modern?(version)
    UserAgent::Version.new(version) >= VERSION_46
  end

  def self.in_range?(version)
    UserAgent::Version.new(version).between?(VERSION_10, VERSION_46)
  end

  def self.compare(a, b)
    UserAgent::Version.new(a) <=> UserAgent::Version.new(b)
  end

  def self.same_not_equal?(a, b)
    UserAgent::Version.new(a) != UserAgent::Version.new(b)
  end

  def self.empty_nil_and_eq_nil
    v = UserAgent::Version.new("")
    [v.nil?, v == nil]
  end

  def self.concrete_blank_pair
    v = UserAgent::Version.new("")
    [v.blank?, v.present?]
  end

  def self.nilable_blank_pair(present_flag)
    v = present_flag ? UserAgent::Version.new("") : nil
    [v.blank?, v.present?]
  end

  def self.concrete_presence_same?
    v = UserAgent::Version.new("")
    v.presence == v
  end

  def self.nilable_presence_check(present_flag)
    v = present_flag ? UserAgent::Version.new("") : nil
    present_flag ? v.presence == v : v.presence.nil?
  end

  def self.describe_concrete_nil_q(str)
    v = UserAgent::Version.new(str)
    if v.nil?
      "blank:#{v.to_str.length}:#{v.blank?}"
    else
      "set:#{v.to_str}"
    end
  end

  def self.describe_concrete_eq_nil(str)
    v = UserAgent::Version.new(str)
    if v == nil
      "blank:#{v.to_str.length}:#{v.blank?}"
    else
      "set:#{v.to_str}"
    end
  end

  def self.describe_nilable_nil_q(present_flag, str)
    v = present_flag ? UserAgent::Version.new(str) : nil
    if v.nil?
      v.is_a?(UserAgent::Version) ? "blank_ver:#{v.to_str.length}" : "actual_nil"
    else
      "set:#{v.to_str}"
    end
  end

  def self.describe_nilable_eq_nil(present_flag, str)
    v = present_flag ? UserAgent::Version.new(str) : nil
    if v == nil
      v.is_a?(UserAgent::Version) ? "blank_ver:#{v.to_str.length}" : "actual_nil"
    else
      "set:#{v.to_str}"
    end
  end

  def self.join_after_nil_branch(str)
    v = UserAgent::Version.new(str)
    if v.nil?
      # Keep original blank UserAgent::Version on the then path.
    else
      v = UserAgent::Version.new("99.0")
    end
    v.to_str
  end

  def self.catalog_version_blank?
    Catalog::Version.new.blank?
  end
end
"##;

const CONTROLLER: &str = r##"class BrowserChecksController < ApplicationController
  def show
    v = UserAgent::Version.new(params[:v])
    bot = UserAgent.parse(params[:ua].to_s).bot?
    render plain: "#{v.nil?}|#{v == nil}|#{v == 46}|#{v >= BrowserPolicy::VERSION_46}|#{v.inspect}|#{bot}"
  end
end
"##;

const TEST_BODY: &str = r##"require "test_helper"

class BrowserChecksControllerTest < ActionDispatch::IntegrationTest
  test "UserAgent#bot? and UserAgent::Version port work end-to-end" do
    assert_equal true, BrowserPolicy.bot?("Googlebot/2.1 (+http://www.google.com/bot.html)")
    assert_equal false, BrowserPolicy.bot?("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:109.0) Gecko/20100101 Firefox/114.0")

    assert_equal true, BrowserPolicy.modern?("126.0")
    assert_equal false, BrowserPolicy.modern?("45.9")
    assert_equal true, BrowserPolicy.in_range?("20.0")
    assert_equal false, BrowserPolicy.in_range?("5.0")
    assert_equal 0, BrowserPolicy.compare("4.0", "4.0.0")
    assert_equal(-1, BrowserPolicy.compare("4.0b2", "4.0"))

    assert_equal [true, true], BrowserPolicy.empty_nil_and_eq_nil
    assert_equal true, UserAgent::Version.new("").nil?
    assert_equal true, UserAgent::Version.new("") == nil
    assert_equal false, BrowserPolicy.same_not_equal?("1", "1")
    assert_equal true, BrowserPolicy.same_not_equal?("1", "2")
    assert_equal false, UserAgent::Version.new("1") != UserAgent::Version.new("1")

    assert_equal ["foo", 1, 2], UserAgent::Version.new("foo\n1.2").to_a
    assert_equal true, UserAgent::Version.new("\n1").nil?
    assert_equal [126, 0], UserAgent::Version.new("126.0").to_a
    assert_equal [4, 0, "b2"], UserAgent::Version.new("4.0b2").to_a
    assert_equal "#<UserAgent::Version 1.2>", UserAgent::Version.new("1.2").inspect

    assert_equal [false, true], BrowserPolicy.concrete_blank_pair
    assert_equal [false, true], BrowserPolicy.nilable_blank_pair(true)
    assert_equal [true, false], BrowserPolicy.nilable_blank_pair(false)
    assert_equal true, BrowserPolicy.concrete_presence_same?
    assert_equal true, BrowserPolicy.nilable_presence_check(true)
    assert_equal true, BrowserPolicy.nilable_presence_check(false)
    assert_equal true, BrowserPolicy.catalog_version_blank?

    assert_equal "blank:3:false", BrowserPolicy.describe_concrete_nil_q("   ")
    assert_equal "set:1.2", BrowserPolicy.describe_concrete_nil_q("1.2")
    assert_equal "blank:3:false", BrowserPolicy.describe_concrete_eq_nil("   ")
    assert_equal "set:1.2", BrowserPolicy.describe_concrete_eq_nil("1.2")
    assert_equal "blank_ver:2", BrowserPolicy.describe_nilable_nil_q(true, "  ")
    assert_equal "actual_nil", BrowserPolicy.describe_nilable_nil_q(false, "  ")
    assert_equal "set:1.2", BrowserPolicy.describe_nilable_nil_q(true, "1.2")
    assert_equal "blank_ver:2", BrowserPolicy.describe_nilable_eq_nil(true, "  ")
    assert_equal "actual_nil", BrowserPolicy.describe_nilable_eq_nil(false, "  ")
    assert_equal "set:1.2", BrowserPolicy.describe_nilable_eq_nil(true, "1.2")
    assert_equal "  ", BrowserPolicy.join_after_nil_branch("  ")
    assert_equal "99.0", BrowserPolicy.join_after_nil_branch("1.0")

    get "/browser_check", params: { v: "126.0", ua: "Googlebot/2.1 (+http://www.google.com/bot.html)" }
    assert_equal "false|false|false|true|#<UserAgent::Version 126.0>|true", response.body

    get "/browser_check", params: { ua: "Mozilla/5.0 (X11; Linux x86_64; rv:126.0) Gecko/20100101 Firefox/126.0" }
    assert_equal "true|true|false|false|#<UserAgent::Version >|false", response.body
  end
end
"##;
