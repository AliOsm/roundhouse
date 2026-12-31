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
    loc = cfg.locale
    enforce = cfg.enforce_available_locales
    [loc, enforce, cfg.default_locale]
  end
end
"#,
        )
        .run_ruby(
            r#"
# 1. Rails.env=
prod, staging, restored = RuntimeParityProbe.check_env
raise "Rails.env= failed: #{[prod, staging, restored].inspect}" unless prod && staging && restored

# 2. I18n::Config#locale, #enforce_available_locales, #backend
loc, enforce, def_loc = RuntimeParityProbe.check_i18n_config
raise "I18n::Config failed: #{[loc, enforce, def_loc].inspect}" unless loc == :en && enforce == true && def_loc == :en
translated = I18n.config.backend.translate(:en, "probes.hello", { name: "Ada" })
raise "I18n.config.backend.translate failed: #{translated.inspect}" unless translated == "Hello Ada"
raise "I18n.config.available_locales_set failed" unless I18n.config.available_locales_set.include?(:en)

# 3. ActionDispatch::Request#format path extension fallback
png_req = ActionDispatch::Request.for({ "PATH_INFO" => "/assets/sample.png" }, {})
raise "expected :png, got #{png_req.format.ref.inspect}" unless png_req.format.ref == :png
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
    render_inline(SampleBadge.new(label: "Ready", dot: true))
    assert_selector "span.badge.dot", text: "Ready"
    assert_no_selector "span.missing"
    assert_text "Ready"
    assert_no_text "Absent"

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
