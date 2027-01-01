//! Regressions for CRuby/Ruby-family runtime & test harness fixes:
//! 1. Integration `as: :json` populates default `HTTP_ACCEPT` and `CONTENT_TYPE`
//!    (`application/json`) before middleware dispatch so Rack middleware and
//!    `ActionDispatch::Request#format` negotiate `:json` (matching Rails'
//!    `ActionDispatch::RequestEncoder::JsonEncoder`).
//! 2. `ActionDispatch::Request#format` falls back to registered MIME path
//!    extensions (e.g. `.png`) when `params["format"]` is empty (such as inside
//!    pre-routing Rack middleware), while ignoring unregistered dotted segments.
//! 3. `Rails.env=` updates `Rails.env` across String, Symbol, Rails::Env, and nil.
//! 4. `I18n::Config#locale`, `#locale=`, `#enforce_available_locales`, and CRuby
//!    `#backend` / `#available_locales_set` interoperate with callers reading
//!    `I18n.config` directly.
//! 5. `ActionView::TestCase` answers unset helper-read controller ivars with
//!    `nil` (and honors ivars assigned on the test case) without swallowing typos.
//! 6. `ViewComponent::TestCase` provides `render_inline`, `rendered_content`,
//!    `page`, `assert_selector`, `assert_no_selector`, `assert_text`, and
//!    `assert_no_text` on CRuby.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[test]
fn rails_env_setter_and_i18n_config_and_request_format_extension() {
    let run = emit_and_run::real_blog()
        .write(
            "config/locales/en.yml",
            "en:\n  probes:\n    hello: \"Hello %{name}\"\n",
        )
        .write(
            "app/lib/runtime_parity_probe.rb",
            r#"class RuntimeParityProbe
  def self.check_env
    original = Rails.env
    Rails.env = "production"
    was_prod = Rails.env.production?
    Rails.env = :staging
    was_staging = Rails.env.staging?
    Rails.env = original
    [was_prod, was_staging, Rails.env.to_s == original.to_s]
  end

  def self.check_i18n_config
    cfg = I18n.config
    [cfg.default_locale, cfg.available_locales]
  end
end
"#,
        )
        .run_ruby(
            r#"
# 1. Rails.env=
prod, staging, restored = RuntimeParityProbe.check_env
raise "Rails.env= failed: #{[prod, staging, restored].inspect}" unless prod && staging && restored

# 2. I18n::Config#locale, #locale=, #enforce_available_locales, #backend persistence, flat interpolation_patterns
def_loc, avail = RuntimeParityProbe.check_i18n_config
raise "I18n::Config default_locale failed: #{[def_loc, avail].inspect}" unless def_loc == :en && avail.include?(:en)
cfg = I18n.config
raise "I18n::Config#locale failed: #{cfg.locale.inspect}" unless cfg.locale == :en
raise "I18n::Config#enforce_available_locales failed" unless cfg.enforce_available_locales == true
cfg.locale = :en
raise "I18n::Config#locale= failed: #{I18n.locale.inspect}" unless I18n.locale == :en
prev_enforce = I18n.enforce_available_locales
I18n.enforce_available_locales = false
begin
  retained = I18n.config
  I18n.locale = :fr
  raise "retained active I18n.config did not reflect I18n.locale=: #{retained.locale.inspect}" unless retained.locale == :fr
  inactive = I18n::Config.new
  inactive.locale = :de
  raise "inactive config locale= mutated active I18n.locale: #{I18n.locale.inspect}" unless I18n.locale == :fr
  raise "inactive config did not retain its own locale: #{inactive.locale.inspect}" unless inactive.locale == :de
  inactive.locale = nil
  raise "inactive config locale= nil mutated active I18n.locale: #{I18n.locale.inspect}" unless I18n.locale == :fr
  I18n.config = I18n::Config.new
  I18n.locale = :es
  raise "saved config should preserve :fr: #{retained.locale.inspect}" unless retained.locale == :fr
  I18n.config = retained
  raise "restoring saved config should restore :fr: #{I18n.locale.inspect}" unless I18n.locale == :fr
  I18n.locale = :en
ensure
  I18n.enforce_available_locales = prev_enforce
end
translated = I18n.config.backend.translate(:en, "probes.hello", { name: "Ada" })
raise "I18n.config.backend.translate failed: #{translated.inspect}" unless translated == "Hello Ada"
raise "I18n.config.available_locales_set failed" unless I18n.config.available_locales_set.include?(:en)
orig_backend = I18n.config.backend
custom_backend = Object.new
I18n.config.backend = custom_backend
raise "I18n.config.backend= did not persist across I18n.config reads" unless I18n.config.backend.equal?(custom_backend)
I18n.config.backend = orig_backend
raise "interpolation_patterns must be flat Regexp array" unless I18n.config.interpolation_patterns.all? { |p| p.is_a?(Regexp) }

# 3. ActionDispatch::Request#format path extension fallback (anchored + below valid Accept)
png_req = ActionDispatch::Request.for({ "PATH_INFO" => "/assets/sample.png" }, {})
raise "expected :png, got #{png_req.format.ref.inspect}" unless png_req.format.ref == :png
trailing_slash_req = ActionDispatch::Request.for({ "PATH_INFO" => "/assets/sample.png/" }, {})
raise "expected :html for trailing slash, got #{trailing_slash_req.format.ref.inspect}" unless trailing_slash_req.format.ref == :html
trailing_dot_req = ActionDispatch::Request.for({ "PATH_INFO" => "/assets/sample.png." }, {})
raise "expected :html for trailing dot, got #{trailing_dot_req.format.ref.inspect}" unless trailing_dot_req.format.ref == :html
accept_over_ext_req = ActionDispatch::Request.for({ "PATH_INFO" => "/assets/sample.png", "HTTP_ACCEPT" => "application/json" }, {})
raise "expected Accept :json over .png ext, got #{accept_over_ext_req.format.ref.inspect}" unless accept_over_ext_req.format.ref == :json
dotted_req = ActionDispatch::Request.for({ "PATH_INFO" => "/users/jane.doe" }, {})
raise "expected :html for unknown ext, got #{dotted_req.format.ref.inspect}" unless dotted_req.format.ref == :html
json_req = ActionDispatch::Request.for({ "PATH_INFO" => "/api/items", "HTTP_ACCEPT" => "application/json" }, {})
raise "expected :json, got #{json_req.format.ref.inspect}" unless json_req.format.ref == :json

puts "wave10b1_runtime_ok"
"#,
        );
    run.assert_passes();
    assert!(run.stdout.contains("wave10b1_runtime_ok"), "{}", run.stdout);
}

#[test]
fn integration_as_json_helper_ivars_and_view_component_test_case() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write(
            "app/helpers/badge_notice_helper.rb",
            r#"module BadgeNoticeHelper
  def current_banner_label
    @banner_notice || "default-banner"
  end
end
"#,
        )
        .write(
            "app/controllers/format_probes_controller.rb",
            r#"class FormatProbesController < ApplicationController
  def create
    render json: {
      accept: request.headers["Accept"],
      content_type: request.content_type,
      format: request.format.ref.to_s
    }
  end
end
"#,
        )
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  post \"/format_probes\", to: \"format_probes#create\"",
        )
        .write(
            "app/lib/sample_badge.rb",
            r##"class SampleBadge
  def initialize(label:, dot: false)
    @label = label
    @dot = dot
  end

  def render_in(_view_context, &block)
    body = block ? yield(self).to_s : @label
    dot_cls = @dot ? " dot" : ""
    "<span class=\"badge#{dot_cls}\">#{body}</span>"
  end
end
"##,
        )
        .write(
            "test/controllers/format_probes_controller_test.rb",
            r#"require "test_helper"

class FormatProbesControllerTest < ActionDispatch::IntegrationTest
  test "as json sets accept and content type" do
    post "/format_probes", params: { ok: true }, as: :json
    assert_response :success
    payload = JSON.parse(response.body)
    assert_equal "application/json", payload["accept"]
    assert_equal "application/json", payload["content_type"]
    assert_equal "json", payload["format"]
  end
end
"#,
        )
        .write(
            "test/helpers/badge_notice_helper_test.rb",
            r#"require "test_helper"

class BadgeNoticeHelperTest < ActionView::TestCase
  test "unset helper ivar reads as nil and set ivar is visible" do
    assert_equal "default-banner", current_banner_label
    @banner_notice = "custom-banner"
    assert_equal "custom-banner", current_banner_label
    assert_equal false, ActionController::Current.controller.respond_to?(:missing?)
    assert_equal true, ActionController::Current.controller.respond_to?(:banner_notice=)
    assert_equal false, ActionController::Current.controller.respond_to?(:unknown_writer=)
    assert_raises(NoMethodError) { ActionController::Current.controller.nonexistent_typo_method }
  end
end
"#,
        )
        .write(
            "test/models/sample_badge_test.rb",
            r#"require "test_helper"

class SampleBadgeTest < ViewComponent::TestCase
  test "render_inline and selector assertions" do
    doc = render_inline(SampleBadge.new(label: "Ready", dot: true))
    assert_equal "Ready", doc.at_css("span.badge.dot").text
    assert_selector "span.badge.dot", text: "Ready"
    assert_selector "span.badge.dot", visible: false
    assert_equal true, page.has_selector?("span.badge.dot", count: 1)
    assert_equal false, page.has_selector?("span.badge.dot", count: 2)
    assert_equal false, page.has_selector?("span.badge.dot") { false }
    assert_equal true, page.has_no_selector?("span.badge.dot") { false }
    assert_no_selector "span.badge.dot", count: 2
    assert_no_selector("span.badge.dot") { false }
    assert_selector("span.badge.dot") { assert_no_selector(".missing") }
    assert_selector("span.badge.dot") { assert_text("Ready") }
    assert_selector("span.badge.dot") { assert_no_text("Absent") }
    nested_ran = false
    err = assert_raises(Minitest::Assertion) do
      assert_no_selector("span.badge.dot") do
        nested_ran = true
        assert_no_selector(".missing")
      end
    end
    assert nested_ran
    assert_includes err.message, "expected no element matching \"span.badge.dot\""

    nested_ran = false
    err = assert_raises(Minitest::Assertion) do
      assert_no_selector("span.badge.dot") do
        nested_ran = true
        assert_text("Ready")
      end
    end
    assert nested_ran
    assert_includes err.message, "expected no element matching \"span.badge.dot\""

    render_inline("<div class=\"target\">Inside</div><p>Outside</p>")
    assert_selector(".target") { assert_text("Inside") }
    assert_selector(".target") { assert_no_text("Outside") }
    scoped_err = assert_raises(Minitest::Assertion) { assert_selector(".target") { assert_text("Outside") } }
    assert_includes scoped_err.message, "expected text \"Outside\""

    render_inline(SampleBadge.new(label: "Ready", dot: true))
    assert_raises(Minitest::Assertion) { assert_selector("span.badge.dot") { false } }
    assert_raises(Minitest::Assertion) { assert_selector "span.missing" }
    assert_raises(Minitest::Assertion) { assert_no_selector "span.badge.dot", count: 1 }
    assert_raises(Minitest::Assertion) { assert_text "Absent" }
    assert_no_selector "span.missing"
    assert_text "Ready"
    assert_no_text "Absent"

    render_inline("<div hidden><span class=\"nested-hidden\">Secret</span></div>")
    assert_no_selector "span.nested-hidden"
    assert_selector "span.nested-hidden", visible: :hidden
    assert_selector "span.nested-hidden", visible: false

    render_inline(SampleBadge.new(label: "Unused")) { "From block" }
    assert_selector "span.badge", text: "From block"
    assert_no_selector "span.badge.dot"
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);

    assert!(errors.is_empty(), "emit errors: {errors:#?}");

    for rel in [
        "test/controllers/format_probes_controller_test.rb",
        "test/helpers/badge_notice_helper_test.rb",
        "test/models/sample_badge_test.rb",
    ] {
        let out = std::process::Command::new("ruby")
            .current_dir(&*emitted)
            .args(["-Itest", "-I.", rel])
            .output()
            .expect("run emitted test");
        assert!(
            out.status.success(),
            "{rel} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
