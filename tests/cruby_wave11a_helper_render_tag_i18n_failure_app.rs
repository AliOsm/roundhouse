//! Regressions for CRuby runtime & overlay parity:
//! 1. App `*Helper` modules support `render` (ViewComponent `#render_in` and
//!    partials) and delegate unknown calls to `ActionView::ViewHelpers` and the
//!    live `ActionController::Current.controller` (public methods and declared
//!    `helper_method`s) with reentrancy protection.
//! 2. `ActionView::TagBuilder#attributes` renders leading-space-free html-safe
//!    attribute strings; `ActionView::Base` exposes `#render` and `#capture`;
//!    `ViewComponent::Base` mixes in standard `ActionView::Helpers` (`tag`,
//!    `content_tag`, `safe_join`, `concat`, `capture`, etc.).
//! 3. CRuby `I18n.t` / `translate_any` / `subtree_translation` lazy-load
//!    `config/locales/**/*.yml` when resolving opaque YAML Arrays and
//!    Hash-with-Array subtrees, returning deep-duped Symbol-keyed structures.
//! 4. `Main.dispatch_core_inner` updates `request_format` from Accept
//!    negotiation via `assign_request_format` even when a controller (such as
//!    `Devise::FailureApp`) defines `protected def request_format`.
//! 5. `ActiveRecord::Base.unscope_parts` forwards class-level `Model.unscope(:order)`
//!    calls to `all.unscope_parts`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn helper_render_viewcomponent_tag_i18n_metal_format_and_unscope_parts() {
    let run = emit_and_run::real_blog()
        .write(
            "config/locales/en.yml",
            r#"en:
  guide:
    how:
      - - "Step 1"
        - "Upload"
      - - "Step 2"
        - "Review"
    tips:
      - icon: read
        title: "Read carefully"
      - icon: check
        title: "Double check"
    flag_false: false
  criteria:
    ownership:
      description: "Own %{area}"
      manifesto: false
      pillars:
        - title: "P1"
          body: "Act like an owner"
  lazy_primary:
    item: "Primary leaf"
  lazy_fallback:
    item:
      - "Fallback array"
  components:
    chip:
      global_label: "Global %{name}"
      global_html: "<strong>%{name}</strong>"
  sample_chip_component:
    scoped_label: "Scoped label"
  date:
    formats:
      custom: "%d/%m"
"#,
        )
        .write(
            "app/lib/view_component/base.rb",
            r#"module ViewComponent
  module Translatable
    def translate(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end

    def t(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end
  end

  class Base
    include Translatable

    def self.config
      {}
    end

    def self.__vc_compile
      nil
    end

    def self.registered_slots
      @registered_slots ||= {}
    end

    def self.registered_slots=(v)
      @registered_slots = v
    end

    def self.__vc_provided_collection_parameter
      nil
    end

    def self.with_collection_parameter(_p)
      nil
    end

    def self.identifier
      @identifier
    end

    def self.identifier=(v)
      @identifier = v
    end

    def self.virtual_path
      @virtual_path
    end

    def self.virtual_path=(v)
      @virtual_path = v
    end

    def self.__vc_i18n_scope
      name ? ActiveSupport::Inflector.underscore(name).tr("/", ".") : nil
    end

    def self.translate(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end

    def self.t(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end

    def initialize
    end

    def render_in(view_context, &block)
      @view_context = view_context
      @__vc_original_view_context = view_context
      @output_buffer = ActionView::OutputBuffer.new
      @__vc_content = block ? view_context.capture(&block) : nil
      call
    end

    def view_context
      @view_context
    end

    def output_buffer
      @output_buffer
    end

    def content
      @__vc_content
    end

    def render(options = {}, args = {}, &block)
      if block
        @__vc_original_view_context.render(options, args) do
          out = capture(&block)
          @__vc_original_view_context.capture { out }
        end
      else
        @__vc_original_view_context.render(options, args)
      end
    end

    def capture(*args, &block)
      old = @output_buffer
      @output_buffer = view_context.output_buffer if view_context
      super
    ensure
      @output_buffer = old
    end
  end
end
"#,
        )
        .write(
            "app/lib/sample_chip_component.rb",
            r#"class SampleChipComponent < ViewComponent::Base
  def initialize(label, active = "main")
    @label = label
    @active = active
  end

  def call
    attrs = tag.attributes(
      data: { controller: "tabs", tabs_active_value: @active, skipped: nil },
      class: ["chip", "active"],
      disabled: true,
      hidden: false
    )
    inner = safe_join([content_tag(:span, @label), content].compact, " ")
    SafeString.new("<div #{ActionView::ViewHelpers.html_escape(attrs.to_s)}>#{inner}</div>")
  end
end
"#,
        )
        .write(
            "app/lib/nested_wrapper_component.rb",
            r#"class NestedWrapperComponent < ViewComponent::Base
  def initialize(label)
    @label = label
  end

  def call
    rendered = render(SampleChipComponent.new(@label, "nested")) do
      concat("extra")
    end
    tag.section(rendered, class: "wrap")
  end
end
"#,
        )
        .write(
            "app/lib/metal_failure_probe.rb",
            r##"class MetalFailureProbe < ActionController::Metal
  def self.call(env)
    @respond ||= action(:respond)
    @respond.call(env)
  end

  def respond
    if request_format == :json
      self.status = 401
      self.content_type = "application/json"
      self.response_body = "{\"error\":\"unauthorized\",\"req_format\":\"#{request.format&.ref}\"}"
    else
      redirect_to "/sign_in?fmt=#{request.format&.ref}"
    end
  end

  def request_format
    @request_format ||= request.format&.ref
  end
  protected :request_format
end
"##,
        )
        .write(
            "app/helpers/badge_render_helper.rb",
            r#"module BadgeRenderHelper
  def render_chip(label)
    (render SampleChipComponent.new(label)).html_safe
  end

  def render_card_partial(title)
    render partial: "articles/mini_card", locals: { title: title }
  end

  def render_inline_title
    render inline: "<p><%= @assigned_title %></p>"
  end

  def read_policy_scope_via_controller
    policy_scope_label
  end
end
"#,
        )
        .write(
            "app/views/articles/_mini_card.html.erb",
            r#"<aside class="mini-card"><%= title %></aside>"#,
        )
        .write(
            "app/controllers/wave11a_probes_controller.rb",
            r#"class Wave11aProbesController < ApplicationController
  helper_method :policy_scope_label, :sanitize

  def show
    render plain: "ok"
  end

  private

  def policy_scope_label
    "scoped-from-controller"
  end

  def sanitize(text)
    "ctrl-sanitized:#{text}"
  end
end
"#,
        )
        .write(
            "app/lib/unscope_probe.rb",
            r#"class UnscopeProbe
  def self.titles_unscoped
    Article.unscope(:order).where(title: "Alpha").map(&:title)
  end
end
"#,
        )
        .run_ruby(
            r##"
# 1. Helper module `render` (ViewComponent + partial) + ViewHelpers + controller helper_method delegation
ctrl = Wave11aProbesController.new
ActionController::Current.controller = ctrl
begin
  chip_html = BadgeRenderHelper.render_chip("Ready")
  raise "expected safe chip html, got #{chip_html.inspect}" unless chip_html.html_safe?
  raise "tag.attributes double-escaped or malformed: #{chip_html.inspect}" unless chip_html.include?('data-controller="tabs"') && chip_html.include?('data-tabs-active-value="main"') && chip_html.include?('class="chip active"') && chip_html.include?('disabled="disabled"') && !chip_html.include?("hidden=") && !chip_html.include?("&quot;")
  raise "expected span label in chip: #{chip_html.inspect}" unless chip_html.include?("<span>Ready</span>")

  card_html = BadgeRenderHelper.render_card_partial("Card Title")
  raise "expected partial html, got #{card_html.inspect}" unless card_html.include?('<aside class="mini-card">Card Title</aside>')

  # Helper inline ERB render sees active controller ivars
  ctrl.instance_variable_set(:@assigned_title, "Assigned title")
  inline_html = BadgeRenderHelper.render_inline_title
  raise "expected inline html with controller assign, got #{inline_html.inspect}" unless inline_html.include?("<p>Assigned title</p>")

  # ViewHelpers delegation on helper module
  input_html = BadgeRenderHelper.public_send(:hidden_field_tag, "token", "abc")
  raise "expected ViewHelpers delegation on helper, got #{input_html.inspect}" unless input_html.include?('name="token"') && input_html.include?('value="abc"')

  # Controller private helper_method delegation on helper module
  scoped = BadgeRenderHelper.read_policy_scope_via_controller
  raise "expected controller helper_method delegation, got #{scoped.inspect}" unless scoped == "scoped-from-controller"

  # Allowed controller helper_method takes precedence over ActionView::ViewHelpers
  custom_san = BadgeRenderHelper.public_send(:sanitize, "hi")
  raise "expected controller helper_method :sanitize precedence, got #{custom_san.inspect}" unless custom_san == "ctrl-sanitized:hi"

  # Unknown method on helper module must still raise NoMethodError (no infinite recursion)
  raised_missing = false
  begin
    BadgeRenderHelper.definitely_nonexistent_helper_xyz
  rescue NoMethodError
    raised_missing = true
  end
  raise "expected NoMethodError for unknown helper method" unless raised_missing
ensure
  ActionController::Current.controller = nil
end

# 2. Nested ViewComponent `render` + `capture` + `concat` + empty `tag.attributes` + `Translatable#t`
empty_attrs = ActionView::TagBuilder.new.attributes(nil)
raise "expected empty SafeString for nil attrs" unless empty_attrs == "" && empty_attrs.html_safe?
nested_html = NestedWrapperComponent.new("Inner").render_in(ActionView::Base.new).to_s
raise "expected nested wrapper html, got #{nested_html.inspect}" unless nested_html.include?('<section class="wrap">') && nested_html.include?('data-tabs-active-value="nested"') && nested_html.include?("<span>Inner</span> extra")
chip_inst = SampleChipComponent.new("T")
raise "component content_tag should be html_safe inside safe_join" unless chip_inst.safe_join([chip_inst.content_tag(:span, "Ready")]) == "<span>Ready</span>"
raise "component block content_tag failed" unless chip_inst.content_tag(:div, class: "box") { "body" } == '<div class="box">body</div>'
raise "component block content_tag with concat failed" unless chip_inst.content_tag(:div) { chip_inst.concat(chip_inst.tag.span("buf")) } == "<div><span>buf</span></div>"
sf_html = chip_inst.simple_format("hello", class: "lead")
raise "component simple_format failed: #{sf_html.inspect}" unless sf_html == '<p class="lead">hello</p>' && sf_html.html_safe?
escaped_form = chip_inst.safe_join([chip_inst.form_tag("/search", method: :get) { "<img src=x onerror=alert(1)>" }])
raise "component form_tag must escape plain block text: #{escaped_form.inspect}" unless escaped_form.include?("&lt;img src=x onerror=alert(1)&gt;") && !escaped_form.include?("<img ")
safe_form = chip_inst.safe_join([chip_inst.form_tag("/search", method: :get) { chip_inst.tag.span("ok") }])
raise "component form_tag must preserve safe markup: #{safe_form.inspect}" unless safe_form.include?("<span>ok</span>") && safe_form.include?("<form ")
mut_url = +"/before"
ordered_form = chip_inst.form_tag(mut_url, method: :get) { mut_url.replace("/after"); "body" }
raise "component form_tag must snapshot URL before yielding block: #{ordered_form.inspect}" unless ordered_form.include?('action="/before"') && ordered_form.include?("body")
# Shared ActionView::ViewHelpers.capture establishes a buffer boundary inside an outer capture
outer_cap = ActionView::Base.new.capture do
  inner_err = nil
  begin
    ActionView::ViewHelpers.capture do
      ActionView::ViewHelpers.concat("leaked")
      "tail"
    end
  rescue RuntimeError => e
    inner_err = e
  end
  raise "expected concat inside shared ViewHelpers.capture to raise instead of leaking into outer capture" unless inner_err
  SafeString.new("<div>clean</div>")
end
raise "outer capture must not see leaked concat: #{outer_cap.inspect}" unless outer_cap == "<div>clean</div>"
raise "component class_names should stay plain String" if chip_inst.class_names("a", "b").html_safe?
raise "ViewHelpers.capture non-String should return empty" unless ActionView::ViewHelpers.capture { 1 } == "" && ActionView::ViewHelpers.capture { [1, 2] } == ""
raise "component capture non-String should return empty" unless chip_inst.capture { 1 } == "" && chip_inst.capture { [1, 2] } == ""
raise "component capture buffer should win over non-String return" unless chip_inst.capture { chip_inst.concat("kept"); 1 } == "kept"
raise "component global t failed" unless chip_inst.t("components.chip.global_label", name: "Ada") == "Global Ada"
html_t = chip_inst.t("components.chip.global_html", name: "A < B & C")
raise "component _html t should escape once and be html_safe: #{html_t.inspect}" unless html_t == "<strong>A &lt; B &amp; C</strong>" && html_t.html_safe?
html_t_interp = chip_inst.t("components.chip.global_html", name: "Ada", skip_interpolation: false)
raise "component _html t with skip_interpolation: false must still interpolate: #{html_t_interp.inspect}" unless html_t_interp == "<strong>Ada</strong>" && html_t_interp.html_safe?
html_t_skip = chip_inst.t("components.chip.global_html", name: "Ada", skip_interpolation: true)
raise "component _html t with skip_interpolation: true must skip interpolation: #{html_t_skip.inspect}" unless html_t_skip == "<strong>%{name}</strong>" && html_t_skip.html_safe?
raise "component relative t failed" unless chip_inst.t(".scoped_label") == "Scoped label"
raise "component class t failed" unless SampleChipComponent.t(".scoped_label") == "Scoped label"

# 3. CRuby I18n opaque YAML Arrays & Hash-with-Array subtrees + deep dup + lazy_scope precedence
# Also verify missing optional Rails gems (`Gem::MissingSpecError < LoadError`) do not abort YAML store construction.
if defined?(Gem::Specification)
  I18n.instance_variable_set(:@__rh_cruby_i18n_yaml_store, nil)
  orig_find = Gem::Specification.method(:find_by_name)
  Gem::Specification.define_singleton_method(:find_by_name) do |name, *args|
    raise Gem::MissingSpecError.new(name, Gem::Requirement.default)
  end
  begin
    how_missing_gem = I18n.translate_runtime("guide.how", {}, "", false, false)
    raise "expected YAML store to survive Gem::MissingSpecError, got #{how_missing_gem.inspect}" unless how_missing_gem == [["Step 1", "Upload"], ["Step 2", "Review"]]
    day_names_missing_gem = I18n.translate_runtime("date.day_names", {}, "", false, false)
    raise "expected bundled date.day_names when Rails gems are missing, got #{day_names_missing_gem.inspect}" unless day_names_missing_gem.is_a?(Array) && day_names_missing_gem[0] == "Sunday"
  ensure
    Gem::Specification.define_singleton_method(:find_by_name, orig_find)
    I18n.instance_variable_set(:@__rh_cruby_i18n_yaml_store, nil)
  end
end

how = I18n.translate_runtime("guide.how", {}, "", false, false)
raise "expected array of pairs for guide.how, got #{how.inspect}" unless how == [["Step 1", "Upload"], ["Step 2", "Review"]]

tips = I18n.translate_runtime("guide.tips", {}, "", false, false)
raise "expected symbolized array of hashes for guide.tips, got #{tips.inspect}" unless tips == [{ icon: "read", title: "Read carefully" }, { icon: "check", title: "Double check" }]
tips[0][:title] << " mutated"
tips_again = I18n.translate_runtime("guide.tips", {}, "", false, false)
raise "I18n YAML cache was mutated: #{tips_again.inspect}" unless tips_again[0][:title] == "Read carefully"

crit = I18n.translate_any("criteria.ownership", { area: "Team" }, "", false, false)
raise "expected symbolized Hash with Array & bool, got #{crit.inspect}" unless crit[:description] == "Own Team" && crit[:manifesto] == false && crit[:pillars] == [{ title: "P1", body: "Act like an owner" }]

flag_false = I18n.translate_runtime("guide.flag_false", {}, "", false, false)
raise "expected false boolean, got #{flag_false.inspect}" unless flag_false == false

lazy_val = I18n.translate_runtime(".item", {}, "lazy_primary\u001clazy_fallback", false, false)
raise "primary leaf must win over fallback opaque array, got #{lazy_val.inspect}" unless lazy_val == "Primary leaf"

missing_nil = I18n.translate_runtime("guide.does_not_exist", { default: nil }, "", false, false)
raise "expected nil default for missing key, got #{missing_nil.inspect}" unless missing_nil.nil?

# App adding en.date.formats.custom must preserve bundled Rails date formats, day_names, and month_names
date_tree = I18n.translate_runtime("date", {}, "", false, false)
raise "expected bundled date.formats.default alongside app custom format: #{date_tree.inspect}" unless date_tree.is_a?(Hash) && date_tree[:formats].is_a?(Hash) && date_tree[:formats][:custom] == "%d/%m" && date_tree[:formats][:default] == "%Y-%m-%d" && date_tree[:day_names].is_a?(Array) && date_tree[:day_names][0] == "Sunday" && date_tree[:month_names].is_a?(Array) && date_tree[:month_names][1] == "January"

# 4. ActionController::Metal endpoint with protected `request_format` negotiates Accept: application/json -> 401
json_status, json_headers, json_body = MetalFailureProbe.call({
  "REQUEST_METHOD" => "PATCH",
  "PATH_INFO" => "/protected",
  "HTTP_ACCEPT" => "application/json",
  "CONTENT_TYPE" => "application/json",
})
raise "expected 401 for JSON Accept on MetalFailureProbe, got #{json_status} #{json_headers.inspect} #{json_body.inspect}" unless json_status == 401

# Accept list with unsupported first entry + json fallback aligns request.format as JSON too
fallback_status, fallback_headers, fallback_body = MetalFailureProbe.call({
  "REQUEST_METHOD" => "PATCH",
  "PATH_INFO" => "/protected",
  "HTTP_ACCEPT" => "application/x-unknown, application/json;q=0.9",
})
fallback_str = fallback_body.respond_to?(:join) ? fallback_body.join : fallback_body.to_s
raise "expected 401 + json request.format for fallback JSON Accept, got #{fallback_status} #{fallback_headers.inspect} #{fallback_str.inspect}" unless fallback_status == 401 && fallback_str.include?('"req_format":"json"')

# Explicit ?format=html query param pins format and must not be overwritten by Accept: application/json
pinned_status, pinned_headers, _pinned_body = MetalFailureProbe.call({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/protected",
  "QUERY_STRING" => "format=html",
  "HTTP_ACCEPT" => "application/x-unknown, application/json;q=0.9",
})
raise "expected 302 + html request.format for explicit ?format=html even with JSON Accept, got #{pinned_status} #{pinned_headers.inspect}" unless pinned_status == 302 && pinned_headers["location"].to_s.include?("fmt=html")

# Router-pinned path format (e.g. /protected.html -> path_params["format"] = "html") also stays pinned
path_pinned_status, path_pinned_headers, _path_pinned_body = MetalFailureProbe.call({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/protected.html",
  "roundhouse.path_params" => { "format" => "html" },
  "HTTP_ACCEPT" => "application/x-unknown, application/json;q=0.9",
})
raise "expected 302 + html request.format for router-pinned format even with JSON Accept, got #{path_pinned_status} #{path_pinned_headers.inspect}" unless path_pinned_status == 302 && path_pinned_headers["location"].to_s.include?("fmt=html")

html_status, html_headers, _html_body = MetalFailureProbe.call({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/protected",
  "HTTP_ACCEPT" => "text/html,application/xhtml+xml,*/*;q=0.8",
})
raise "expected 302 for HTML Accept on MetalFailureProbe, got #{html_status} #{html_headers.inspect}" unless html_status == 302

# 5. ActiveRecord::Base.unscope_parts class-level forwarding
Article.create!(title: "Alpha", body: "Body long enough for validation")
titles = UnscopeProbe.titles_unscoped
raise "expected ['Alpha'] from Article.unscope(:order), got #{titles.inspect}" unless titles == ["Alpha"]

puts "wave11a_all_ok"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("wave11a_all_ok"), "{}", run.stdout);
}
