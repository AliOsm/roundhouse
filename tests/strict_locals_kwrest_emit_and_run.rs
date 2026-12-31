//! End-to-end CRuby (and Spinel) emit-and-run verification for strict-locals
//! `**kwrest` (`<%# locals: (..., **attrs) %>`) and block-form `render` with
//! `**` keyword-splat locals.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::process::Command;

use roundhouse::project::BuildTarget;

const RUBY_PAGE: &str = r#"
require "stringio"
def get_page(path, accept = "text/html")
  env = { "REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "HTTP_ACCEPT" => accept }
  r = Main.dispatch_core(env, StringIO.new(""))
  raise "status #{r[0]} for #{path}" unless r[0] == 200
  r[1].is_a?(Array) ? r[1].join : r[1].to_s
end
"#;

/// Run a script under `ruby -w` in an emitted Ruby tree and assert zero Ruby
/// warnings (specifically zero duplicate-key warnings) in emitted app files.
fn assert_runs_clean_with_ruby_warnings(overlay: emit_and_run::Overlay, script: &str) {
    let (emitted, errors) = overlay.emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "emit errors: {errors:#?}");
    let full_script = format!(
        "# encoding: utf-8\nrequire File.expand_path(\"main\", Dir.pwd)\nMain.configure_default_adapter!\n{script}\nputs \"RUBY_W_OK\"\n"
    );
    let out = Command::new("ruby")
        .arg("-w")
        .arg("-e")
        .arg(&full_script)
        .current_dir(&*emitted)
        .env("BLOG_DB", ":memory:")
        .env("RAILS_ENV", "test")
        .output()
        .expect("spawn ruby -w");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("RUBY_W_OK"),
        "ruby -w failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let dup_warnings: Vec<&str> = stderr
        .lines()
        .filter(|l| {
            l.contains("is duplicated")
                || l.contains("duplicate key")
                || (l.contains("/views/")
                    && l.contains("warning:")
                    && !l.contains("assigned but unused variable"))
        })
        .collect();
    assert!(
        dup_warnings.is_empty(),
        "expected zero duplicate-key warnings under ruby -w, got:\n{}",
        dup_warnings.join("\n")
    );
}

/// 1. Real `form_with(model: @article)` 3-level chain (`_form_field` -> `_field`
///    dual if/else yield with `**attrs` -> `_input` `form.text_field` /
///    `form.check_box` with `**attributes`), PLUS `_button` called inside
///    `form_with` (getting injected `__form_object`) AND `_icon_button` calling
///    `_button` with a block OUTSIDE `form_with` (proving injected `__form_object`
///    reads via `[]` and NEVER raises `KeyError`), PLUS an unbound runtime-`form:`
///    caller and a non-`strict_kwrest` `.merge(override)` check for Opus's
///    "keep `form` unrenamed" guard.
fn form_with_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/helpers/ui_helper.rb",
            r#"module UiHelper
  def component_attributes(defaults, extra)
    defaults.merge(extra)
  end
end
"#,
        )
        .write(
            "app/models/plain_form_builder.rb",
            r##"class PlainFormBuilder
  attr_reader :scope

  def initialize(scope)
    @scope = scope
  end

  def label(field, text = nil)
    "<label for=\"#{@scope}_#{field}\">#{text || field.to_s.capitalize}</label>".html_safe
  end

  def text_field(field, **attrs)
    id = attrs[:id] || "#{@scope}_#{field}"
    "<input type=\"text\" name=\"#{@scope}[#{field}]\" id=\"#{id}\" />".html_safe
  end
end
"##,
        )
        .write(
            "app/views/shared/_form_field.html.erb",
            r#"<%# locals: (form:, field:, label: nil, type: :text, input_html: {}, **attrs) %>
<%= render layout: "shared/field", locals: { form:, field:, label:, **attrs } do %>
  <%= render "shared/input", form:, field:, type:, **input_html %>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_field.html.erb",
            r#"<%# locals: (form:, field:, label: nil, **attrs) %>
<div class="field-wrap" id="<%= attrs[:id] %>" data-role="<%= attrs[:role] %>">
  <% if label %>
    <%= form.label field, label %>
    <%= yield %>
  <% else %>
    <%= form.label field %>
    <%= yield %>
  <% end %>
</div>
"#,
        )
        .write(
            "app/views/shared/_input.html.erb",
            r#"<%# locals: (form:, field:, type: :text, **attributes) %>
<% if type == :checkbox %>
  <%= form.check_box field, **attributes %>
<% else %>
  <%= form.text_field field, **attributes %>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_button.html.erb",
            r#"<%# locals: (label: nil, variant: :primary, size: :md, form: nil, **attrs) %>
<% if defined?(form) && form %>
  <%= form.submit label, id: attrs[:id] %>
<% else %>
  <button class="btn-<%= variant %>-<%= size %>" title="<%= attrs[:title] %>" data-k="<%= attrs[:k] %>"><%= label %><%= yield %></button>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_icon_button.html.erb",
            r#"<%# locals: (icon:, label:, variant: :ghost, **attrs) %>
<%= render "shared/button", size: :icon, variant:, **component_attributes({ title: label }, attrs) do %>
  <i class="ic-<%= icon %>"></i>
<% end %>
"#,
        )
        // Unbound runtime-`form:` caller chain + override check.
        .write(
            "app/views/shared/_plain_field.html.erb",
            r#"<%# locals: (form:, field:, **attrs) %>
<fieldset data-scope="<%= form.scope %>" id="<%= attrs[:id] %>"><%= form.label field %><%= yield %></fieldset>
"#,
        )
        .write(
            "app/views/shared/_plain_input.html.erb",
            r#"<%# locals: (form:, field:, **attributes) %>
<%= form.text_field field, **attributes %>
"#,
        )
        .write(
            "app/views/shared/_plain_override_wrapper.html.erb",
            r#"<%# locals: (form:, field:, override:, **attrs) %>
<%= render layout: "shared/plain_field", locals: { form:, field:, **override } do %>
  <span class="lexical-scope"><%= form.scope %></span>
  <%= render "shared/plain_input", form:, field:, **attrs %>
<% end %>
"#,
        )
        .edit(
            "app/views/articles/edit.html.erb",
            "<%= render \"form\", article: @article %>",
            r#"<% extra = { role: "title-box" } %>
<%= form_with model: @article do |f| %>
  <%= render "shared/form_field", form: f, field: :title, label: "Article Title", id: "t1", input_html: { id: "inp-title" }, **extra %>
  <%= render "shared/form_field", form: f, field: :body, type: :text, id: "t2" %>
  <%= render "shared/form_field", form: f, field: :published, type: :checkbox, id: "t3", input_html: { id: "chk-pub" } %>
  <%= render "shared/button", form: f, label: "Save Now", id: "btn-save" %>
<% end %>
<%= render "shared/icon_button", icon: "star", label: "Favorite", k: "fav" %>
<% outer_fb = PlainFormBuilder.new("outer") %>
<% inner_fb = PlainFormBuilder.new("inner") %>
<%= render "shared/plain_override_wrapper", form: outer_fb, field: :title, override: { form: inner_fb, id: "ov1" }, id: "plain-inp" %>"#,
        )
}

#[test]
fn form_with_fixpoint_icon_button_and_unbound_runtime_form_e2e() {
    let script = format!(
        r#"{RUBY_PAGE}
a = Article.create!(title: "Hello", body: "World body text here")
body = get_page("/articles/#{{a.id}}/edit")
raise "missing field wrap:\n#{{body}}" unless body.include?('id="t1" data-role="title-box"')
raise "missing explicit label:\n#{{body}}" unless body.include?('Article Title')
raise "missing bound text_field for article[title]:\n#{{body}}" unless body.include?('name="article[title]"') && body.include?('id="inp-title"') && body.include?('value="Hello"')
raise "missing else-branch label:\n#{{body}}" unless body.include?('id="t2"') && body.include?('name="article[body]"')
raise "missing bound check_box with **attributes:\n#{{body}}" unless body.include?('type="checkbox"') && body.include?('name="article[published]"') && body.include?('id="chk-pub"')
raise "missing form submit button:\n#{{body}}" unless body.include?('value="Save Now"') && body.include?('id="btn-save"')
raise "missing icon_button rendered outside form_with:\n#{{body}}" unless body.include?('class="btn-ghost-icon" title="Favorite" data-k="fav"') && body.include?('<i class="ic-star"></i>')
raise "override form should affect callee scope:\n#{{body}}" unless body.include?('<fieldset data-scope="inner" id="ov1"><label for="inner_title">Title</label>')
raise "lexical form inside block must stay outer:\n#{{body}}" unless body.include?('<span class="lexical-scope">outer</span>')
raise "unbound runtime input must use outer builder:\n#{{body}}" unless body.include?('<input type="text" name="outer[title]" id="plain-inp" />')
puts "form_with_e2e_ok"
"#
    );
    let run = form_with_overlay().run_ruby(&script);
    run.assert_passes();
    assert!(run.stdout.contains("form_with_e2e_ok"), "{}", run.stdout);
}

/// 2. 2-level nested block render with `**attrs` & shadowed names, PLUS
/// 3. Shorthand block render + non-mutation + `h` user-local hygiene!
fn nested_and_hygiene_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/helpers/badge_helper.rb",
            r#"module BadgeHelper
  def merge_card_attrs(defaults, extra)
    defaults.merge(extra)
  end
end
"#,
        )
        .write(
            "app/views/shared/_collection_item.html.erb",
            r#"<%# locals: (highlight: false, **attrs) %>
<% if highlight %>
  <li class="hi" data-idx="<%= attrs[:idx] %>"><%= yield %></li>
<% else %>
  <li class="lo" data-idx="<%= attrs[:idx] %>"><%= yield %></li>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_collection_batch.html.erb",
            r#"<%# locals: (items:, next_url: nil, **attrs) %>
<ul id="<%= attrs[:id] %>" data-next="<%= next_url %>">
<% items.each_with_index do |item, index| %>
  <%= render layout: "shared/collection_item", locals: { highlight: index == 0, idx: index } do %>
    <%= yield item %>
  <% end %>
<% end %>
</ul>
"#,
        )
        .write(
            "app/views/articles/_items_batch.html.erb",
            r#"<%# locals: (items:, prefix:, item: "outer-shadow", next_url: nil, **attrs) %>
<%= render layout: "shared/collection_batch", locals: { items:, next_url:, **attrs } do |entry| %>
  <%= prefix %>:<%= entry.title %>:<%= item %>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_mutating_btn.html.erb",
            r#"<%# locals: (size: :md, variant: :primary, **attrs) %>
<% cls = attrs.delete(:class) %>
<button class="<%= cls %> <%= variant %>-<%= size %>" title="<%= attrs[:title] %>"><%= yield %></button>
"#,
        )
        .write(
            "app/views/shared/_hygiene_caller.html.erb",
            r#"<%# locals: (icon:, label:, variant: :ghost, **attrs) %>
<% h = "keep" %>
<%= render "shared/mutating_btn", size: :icon, variant:, **merge_card_attrs({ title: label }, attrs) do %><%= icon %><% end %>
<span class="h-check"><%= h %>|<%= attrs[:class] %></span>
"#,
        )
        .edit(
            "app/views/articles/index.html.erb",
            "<%= turbo_stream_from \"articles\" %>",
            "<%= turbo_stream_from \"articles\" %>\n\
<%= render \"articles/items_batch\", items: @articles, prefix: \"P\", next_url: \"/p2\", id: \"batch1\" %>\n\
<%= render \"shared/hygiene_caller\", icon: \"ok\", label: \"Go\", class: \"orig-cls\" %>",
        )
}

#[test]
fn nested_two_level_block_render_and_non_mutation_hygiene() {
    let script = format!(
        r#"{RUBY_PAGE}
Article.create!(title: "First", body: "Body 1 text here")
Article.create!(title: "Second", body: "Body 2 text here")
body = get_page("/articles")
raise "missing batch ul:\n#{{body}}" unless body.include?('<ul id="batch1" data-next="/p2">')
raise "missing highlighted first item:\n#{{body}}" unless body.include?('<li class="hi" data-idx="0">') && body.include?('P:Second:outer-shadow')
raise "missing normal second item:\n#{{body}}" unless body.include?('<li class="lo" data-idx="1">') && body.include?('P:First:outer-shadow')
raise "missing mutating_btn output:\n#{{body}}" unless body.include?('<button class="orig-cls ghost-icon" title="Go">ok</button>')
raise "user local `h` or caller attrs mutated:\n#{{body}}" unless body.include?('<span class="h-check">keep|orig-cls</span>')
puts "nested_hygiene_ok"
"#
    );
    let run = nested_and_hygiene_overlay().run_ruby(&script);
    run.assert_passes();
    assert!(run.stdout.contains("nested_hygiene_ok"), "{}", run.stdout);
}

/// 4. `(**attrs)`-only partial across Named, DynamicNamed, Record (`render @card, id: "x"`),
///    `.turbo_stream.erb`, yielding block render (both specialized and fallback-captured),
///    AND controller `PartialCallContract`, PLUS controller-rendered `**kwrest` partial!
fn kwrest_only_and_controller_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  root "articles#index"
  resources :articles do
    resources :comments, only: [:create, :destroy]
  end
  get "panels/show", to: "panels#show"
  get "panels/controller_partial", to: "panels#controller_partial"
  get "panels/toggle", to: "panels#toggle"
  get "panels/stream", to: "panels#stream"
end
"#,
        )
        .write(
            "app/models/card.rb",
            r#"class Card
  attr_reader :title

  def initialize(title)
    @title = title
  end
end
"#,
        )
        .write(
            "app/controllers/panels_controller.rb",
            r#"class PanelsController < ApplicationController
  def show
    @card = Card.new("Solo")
    @dyn = { partial: "shared/loading_indicator", locals: { id: "dyn-1", role: "status" } }
  end

  def controller_partial
    render partial: "shared/loading_indicator", locals: { id: "ctrl-1", tone: "ok" }
  end

  def toggle
    render partial: "shared/toggle_widget", locals: { active: true, id: "tog-1", label: "Fav" }
  end

  def stream
    respond_to do |format|
      format.turbo_stream
    end
  end
end
"#,
        )
        .write(
            "app/views/shared/_loading_indicator.html.erb",
            r#"<%# locals: (**attrs) %>
<div class="loader" id="<%= attrs[:id] %>" data-role="<%= attrs[:role] %>" data-tone="<%= attrs[:tone] %>">loading</div>
"#,
        )
        .write(
            "app/views/shared/_empty_state.html.erb",
            r#"<%# locals: (**attrs) %>
<p class="empty" id="<%= attrs[:id] %>">nothing here</p>
"#,
        )
        .write(
            "app/views/shared/_kwrest_wrapper.html.erb",
            r#"<%# locals: (**attrs) %>
<section class="wrap" id="<%= attrs[:id] %>" data-keys="<%= attrs.keys.map(&:to_s).sort.join(",") %>"><%= yield %></section>
"#,
        )
        .write(
            "app/views/shared/_toggle_widget.html.erb",
            r#"<%# locals: (active:, **attrs) %>
<span class="toggle" data-active="<%= active %>" id="<%= attrs[:id] %>" data-label="<%= attrs[:label] %>"></span>
"#,
        )
        .write(
            "app/views/cards/_card.html.erb",
            r#"<%# locals: (**attrs) %>
<article id="<%= attrs[:id] %>"><%= attrs[:card].title %></article>
"#,
        )
        .write(
            "app/views/panels/show.html.erb",
            r#"<%= render "shared/loading_indicator", id: "named-1", role: "busy" %>
<%= render "shared/loading_indicator" %>
<%= render @dyn if @dyn %>
<%= render @card, id: "rec-1" %>
<%= render "shared/kwrest_wrapper", id: "w-spec" do %>SPEC<% end %>
<% total = 0 %>
<% dyn_w = { id: "w-cap" } %>
<%= render layout: "shared/kwrest_wrapper", locals: dyn_w do %><% total += 1 %>CAP<% end %>
<em class="tot"><%= total %></em>
"#,
        )
        .write(
            "app/views/panels/stream.turbo_stream.erb",
            r#"<%= turbo_stream.replace "empty-slot", partial: "shared/empty_state", locals: { id: "ts-1" } %>
<%= turbo_stream.append "extra-slot" do %>
  <%= render "shared/empty_state", id: "ts-2" %>
<% end %>
"#,
        )
}

#[test]
fn kwrest_only_across_all_call_sites_and_controller_contract() {
    let script = format!(
        r#"{RUBY_PAGE}
body = get_page("/panels/show")
raise "named kwrest-only:\n#{{body}}" unless body.include?('<div class="loader" id="named-1" data-role="busy" data-tone="">loading</div>')
raise "empty kwrest-only:\n#{{body}}" unless body.include?('<div class="loader" id="" data-role="" data-tone="">loading</div>')
raise "dynamic_named kwrest-only:\n#{{body}}" unless body.include?('<div class="loader" id="dyn-1" data-role="status" data-tone="">loading</div>')
raise "record render kwrest-only:\n#{{body}}" unless body.include?('<article id="rec-1">Solo</article>')
# Note: stripping internal `yield_body` from `**attrs` is a ledgered Roundhouse
# divergence from Rails (Rails forwards every extra key into `**attrs`).
raise "specialized yielding kwrest-only:\n#{{body}}" unless body.include?('<section class="wrap" id="w-spec" data-keys="id">SPEC</section>')
raise "captured yielding kwrest-only:\n#{{body}}" unless body.include?('<section class="wrap" id="w-cap" data-keys="id">CAP</section>') && body.include?('<em class="tot">1</em>')

ctrl = get_page("/panels/controller_partial")
raise "controller kwrest-only:\n#{{ctrl}}" unless ctrl.include?('<div class="loader" id="ctrl-1" data-role="" data-tone="ok">loading</div>')

tog = get_page("/panels/toggle")
raise "controller named+kwrest:\n#{{tog}}" unless tog.include?('<span class="toggle" data-active="true" id="tog-1" data-label="Fav"></span>')

ts = get_page("/panels/stream", "text/vnd.turbo-stream.html")
raise "turbo_stream partial kwrest-only:\n#{{ts}}" unless ts.include?('<p class="empty" id="ts-1">nothing here</p>') && ts.include?('<p class="empty" id="ts-2">nothing here</p>')
puts "kwrest_only_all_ok"
"#
    );
    assert_runs_clean_with_ruby_warnings(kwrest_only_and_controller_overlay(), &script);
}

/// 5. Request-context `**kwrest` partials (both implicit non-declared and
///    user-declared `action_name:`), callee-scope optional defaults, String-keyed
///    `**` hashes, missing required local raising `KeyError`, `**nil` / `locals: nil`,
///    fallback captured block with `ruby -w` zero duplicate-key warnings, and
///    strict-locals `caller_locals` isolation!
fn semantics_and_edge_cases_overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  root "articles#index"
  resources :articles do
    resources :comments, only: [:create, :destroy]
  end
  get "probes/all", to: "probes#all"
  get "probes/missing_req", to: "probes#missing_req"
end
"#,
        )
        .write(
            "app/helpers/probes_helper.rb",
            r#"module ProbesHelper
  def default_badge_label
    "CALLEE_DEFAULT"
  end

  def helper_tag_word
    "FROM_HELPER"
  end
end
"#,
        )
        .write(
            "app/controllers/probes_controller.rb",
            r#"class ProbesController < ApplicationController
  def all
  end

  def missing_req
  end
end
"#,
        )
        // Request context NOT user-declared: receives controller/action context, never leaks into attrs.
        .write(
            "app/views/shared/_ctx_implicit.html.erb",
            r#"<%# locals: (title:, **attrs) %>
<p class="ctx-imp"><%= title %>|<%= controller_name %>#<%= action_name %>|keys=<%= attrs.keys.map(&:to_s).sort.join(",") %></p>
"#,
        )
        // Request context user-declared `action_name:`: receives caller's `action_name:` on splat calls!
        .write(
            "app/views/shared/_ctx_declared.html.erb",
            r#"<%# locals: (title:, action_name: "fallback", **attrs) %>
<p class="ctx-dec"><%= title %>|<%= action_name %>|keys=<%= attrs.keys.map(&:to_s).sort.join(",") %></p>
"#,
        )
        // Callee-scope optional default + String-keyed ** hash + required key.
        .write(
            "app/views/shared/_callee_default.html.erb",
            r#"<%# locals: (req_a:, req_b:, computed: default_badge_label, **attrs) %>
<p class="cal-def"><%= req_a %>|<%= req_b %>|<%= computed %>|str=<%= attrs["data-x"] %>|sym=<%= attrs[:id] %></p>
"#,
        )
        // Fallback captured block (`total += 1`) with `**attrs` (both layout: and shorthand).
        .write(
            "app/views/shared/_cap_box.html.erb",
            r#"<%# locals: (title: "DefTitle", **attrs) %>
<div class="cap-box" id="<%= attrs[:id] %>" data-keys="<%= attrs.keys.map(&:to_s).sort.join(",") %>"><%= title %>:<%= yield %></div>
"#,
        )
        // Strict-locals caller_locals isolation + block assigning `attrs = ...`.
        .write(
            "app/views/shared/_iso_inner.html.erb",
            r#"<%# locals: (name:, **attrs) %>
<span class="iso"><%= name %>:<%= yield %>:<%= attrs[:k] %></span>
"#,
        )
        .write(
            "app/views/shared/_iso_outer.html.erb",
            r#"<%# locals: (title:, **attrs) %>
<%= render "shared/iso_inner", name: title, **attrs do %><%= helper_tag_word %><% end %>
<% reassigned = nil %>
<%= render "shared/iso_inner", name: "mut" do %><% attrs = { k: "new" }; reassigned = attrs[:k] %>M<% end %>
<span class="reassigned"><%= reassigned %>|<%= attrs[:k] %></span>
"#,
        )
        .write(
            "app/views/probes/all.html.erb",
            r#"<% default_badge_label = "WRONG_CALLER_LOCAL" %>
<span class="caller-local"><%= default_badge_label %></span>
<% ctx_h = { title: "Imp", action_name: "spoofed", id: "i1" } %>
<%= render "shared/ctx_implicit", **ctx_h %>
<% dec_h = { title: "Dec", action_name: "custom_act", id: "d1" } %>
<%= render "shared/ctx_declared", **dec_h %>
<% str_h = { req_a: "A", req_b: "B", "data-x" => "99", id: "s1" } %>
<%= render "shared/callee_default", **str_h %>
<% nil_h = nil %>
<%= render "shared/cap_box", **nil_h do %>NIL_SPLAT<% end %>
<%= render layout: "shared/cap_box", locals: nil do %>NIL_LOCALS<% end %>
<% total = 0 %>
<% cap_h = { id: "cb1", yield_body: "spoof" } %>
<%= render layout: "shared/cap_box", locals: { title: "L", **cap_h } do %><% total += 1 %>BODY1<% end %>
<%= render "shared/cap_box", title: "S", **cap_h do %><% total += 1 %>BODY2<% end %>
<em class="cap-total"><%= total %></em>
<%= render "shared/iso_outer", title: "Iso", helper_tag_word: "NOT_LOCAL", k: "orig" %>
"#,
        )
        .write(
            "app/views/probes/missing_req.html.erb",
            r#"<% incomplete = { req_a: "A" } %>
<%= render "shared/callee_default", **incomplete %>
"#,
        )
}

#[test]
fn request_context_callee_defaults_string_keys_nil_splat_key_error_and_ruby_w() {
    let script = format!(
        r#"{RUBY_PAGE}
body = get_page("/probes/all")
# Note: stripping undeclared request-context keys (`action_name`, etc.) and
# internal `yield_body` from `**attrs` is a ledgered Roundhouse divergence from
# Rails (Rails forwards every extra key into `**attrs`; Roundhouse warns on
# statically visible reserved keys at render call sites).
raise "ctx implicit:\n#{{body}}" unless body.include?('<p class="ctx-imp">Imp|probes#all|keys=id</p>')
raise "ctx declared:\n#{{body}}" unless body.include?('<p class="ctx-dec">Dec|custom_act|keys=id</p>')
raise "callee default & string keys:\n#{{body}}" unless body.include?('<p class="cal-def">A|B|CALLEE_DEFAULT|str=99|sym=s1</p>')
raise "**nil splat:\n#{{body}}" unless body.include?('<div class="cap-box" id="" data-keys="">DefTitle:NIL_SPLAT</div>')
raise "locals: nil:\n#{{body}}" unless body.include?('<div class="cap-box" id="" data-keys="">DefTitle:NIL_LOCALS</div>')
# Ledgered divergence: `yield_body` is stripped from `**attrs` rather than forwarded.
raise "captured layout & shorthand:\n#{{body}}" unless body.include?('<div class="cap-box" id="cb1" data-keys="id">L:BODY1</div>') && body.include?('<div class="cap-box" id="cb1" data-keys="id">S:BODY2</div>') && body.include?('<em class="cap-total">2</em>')
raise "caller_locals isolation:\n#{{body}}" unless body.include?('<span class="iso">Iso:FROM_HELPER:orig</span>')
raise "attrs reassignment inside block:\n#{{body}}" unless body.include?('<span class="reassigned">new|new</span>')

# Missing required strict local on **kwrest splat must raise KeyError.
raised = false
begin
  get_page("/probes/missing_req")
rescue KeyError
  raised = true
end
raise "expected KeyError when required strict local is missing from **splat" unless raised
puts "semantics_all_ok"
"#
    );
    assert_runs_clean_with_ruby_warnings(semantics_and_edge_cases_overlay(), &script);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn kwrest_and_block_render_on_spinel() {
    let script = r#"
a = Article.create!(title: "Hello", body: "World body text here")
controller = ArticlesController.new
controller.request_method = "GET"
controller.params = { "id" => a.id.to_s }
controller.process_action(:edit)
body = controller.body
raise body unless body.include?('id="t1" data-role="title-box"') && body.include?('class="btn-ghost-icon" title="Favorite" data-k="fav"')
puts "spinel_ok"
"#;
    let run = form_with_overlay().run_spinel_with_db(script);
    run.assert_passes();
    assert!(run.stdout.contains("spinel_ok"), "{}", run.stdout);
}

/// 6. Callee-side shadowing in `keep_unrenamed`: when a callee rebinds `form`
///    inside `form.fields_for ... do |form|`, the yielded block's `form` must
///    still bind to the outer builder (`article[title]` / `outer[title]`),
///    never the callee's inner `fields_for` builder! Tests both compile-time
///    `form_with` (falling back to caller-scope capture) and runtime
///    `PlainFormBuilder` (falling back to `__yield{k}_form` renaming on a
///    multi-branch yielding partial).
#[test]
fn callee_side_form_shadowing_in_fields_for_preserves_outer_builder() {
    let overlay = emit_and_run::real_blog()
        .write(
            "app/models/plain_form_builder.rb",
            r##"class PlainFormBuilder
  attr_reader :scope

  def initialize(scope)
    @scope = scope
  end

  def text_field(field, **attrs)
    id = attrs[:id] || "#{@scope}_#{field}"
    "<input type=\"text\" name=\"#{@scope}[#{field}]\" id=\"#{id}\" />".html_safe
  end

  def fields_for(assoc)
    yield PlainFormBuilder.new("#{@scope}[#{assoc}_attributes]")
  end
end
"##,
        )
        .write(
            "app/views/shared/_nested_fields.html.erb",
            r#"<%# locals: (form:, **attrs) %>
<%= form.fields_for :settings do |form| %>
  <%= form.text_field :theme %>
  <div class="nested" id="<%= attrs[:id] %>"><%= yield %></div>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_nested_wrapper.html.erb",
            r#"<%# locals: (form:, **attrs) %>
<%= render layout: "shared/nested_fields", locals: { form:, **attrs } do %>
  <%= form.text_field :title %>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_plain_nested.html.erb",
            r#"<%# locals: (form:, assoc:, **attrs) %>
<% form.fields_for assoc do |form| %>
  <% if attrs[:wrap] %>
    <section class="plain-nested" id="<%= attrs[:id] %>"><%= raw(form.text_field(:name)) %><%= yield %></section>
  <% else %>
    <div class="plain-nested" id="<%= attrs[:id] %>"><%= raw(form.text_field(:name)) %><%= yield %></div>
  <% end %>
<% end %>
"#,
        )
        .write(
            "app/views/shared/_plain_nested_wrapper.html.erb",
            r#"<%# locals: (form:, **attrs) %>
<%= render layout: "shared/plain_nested", locals: { form:, assoc: :author, **attrs } do %>
  <%= form.text_field :title %>
<% end %>
"#,
        )
        .edit(
            "app/views/articles/edit.html.erb",
            "<%= render \"form\", article: @article %>",
            r#"<%= form_with model: @article do |f| %>
  <%= render "shared/nested_wrapper", form: f, id: "nest-1" %>
<% end %>
<% outer_fb = PlainFormBuilder.new("outer") %>
<%= render "shared/plain_nested_wrapper", form: outer_fb, id: "pn-1", wrap: true %>"#,
        );

    let script = format!(
        r#"{RUBY_PAGE}
a = Article.create!(title: "Hello", body: "World body text here")
body = get_page("/articles/#{{a.id}}/edit")
raise "missing inner fields_for input:\n#{{body}}" unless body.include?('name="article[settings][theme]"')
raise "missing nested div:\n#{{body}}" unless body.include?('<div class="nested" id="nest-1">')
raise "yielded form_with input must bind to outer article[title]:\n#{{body}}" unless body.include?('name="article[title]"') && body.include?('value="Hello"')
raise "yielded form_with input was captured by inner fields_for builder:\n#{{body}}" if body.include?('name="article[settings][title]"')
raise "missing inner plain fields_for input:\n#{{body}}" unless body.include?('name="outer[author_attributes][name]"')
raise "yielded plain input must bind to outer[title]:\n#{{body}}" unless body.include?('name="outer[title]"')
raise "yielded plain input was captured by inner plain fields_for:\n#{{body}}" if body.include?('name="outer[author_attributes][title]"')
puts "callee_shadowing_ok"
"#
    );
    assert_runs_clean_with_ruby_warnings(overlay, &script);
}

/// 7. Record renders (`render @item`) and `object:` renders (both with and
///    without `as:` and `locals:`) targeting `**kwrest` partials (`(**attrs)`,
///    `(item:, **attrs)`, and `(label:/title: "def", **attrs)`).
#[test]
fn record_and_object_renders_into_kwrest_partials_e2e() {
    let overlay = emit_and_run::real_blog()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  root "articles#index"
  resources :articles do
    resources :comments, only: [:create, :destroy]
  end
  get "cards/demo", to: "cards#demo"
end
"#,
        )
        .write(
            "app/models/item.rb",
            r#"class Item
  attr_reader :title

  def initialize(title)
    @title = title
  end
end
"#,
        )
        .write(
            "app/controllers/cards_controller.rb",
            r#"class CardsController < ApplicationController
  def demo
    @item = Item.new("Widget")
  end
end
"#,
        )
        .write(
            "app/views/items/_item.html.erb",
            r#"<%# locals: (label: "def", **attrs) %>
<div class="item-rec" data-label="<%= label %>" data-tone="<%= attrs[:tone] %>"><%= attrs[:item].title %></div>
"#,
        )
        .write(
            "app/views/shared/_card.html.erb",
            r#"<%# locals: (**attrs) %>
<% obj = attrs[:badge] || attrs[:card] %>
<div class="obj-kw" id="<%= attrs[:id] %>" data-keys="<%= attrs.keys.map(&:to_s).sort.join(",") %>"><%= obj.title %></div>
"#,
        )
        .write(
            "app/views/shared/_titled_card.html.erb",
            r#"<%# locals: (title: "def", **attrs) %>
<% obj = attrs[:badge] || attrs[:titled_card] %>
<div class="obj-titled" data-title="<%= title %>" id="<%= attrs[:id] %>" data-keys="<%= attrs.keys.map(&:to_s).sort.join(",") %>"><%= obj.title %></div>
"#,
        )
        .write(
            "app/views/shared/_item_card.html.erb",
            r#"<%# locals: (item:, **attrs) %>
<div class="obj-as-item" data-extra="<%= attrs[:extra] %>" data-keys="<%= attrs.keys.map(&:to_s).sort.join(",") %>"><%= item.title %></div>
"#,
        )
        .write(
            "app/views/cards/demo.html.erb",
            r#"<%= render @item %>
<%= render @item, label: "custom", tone: "warm" %>
<%= render partial: "shared/card", object: @item %>
<%= render partial: "shared/card", object: @item, locals: { id: "c1" } %>
<%= render partial: "shared/card", object: @item, as: :badge %>
<%= render partial: "shared/titled_card", object: @item %>
<%= render partial: "shared/titled_card", object: @item, locals: { title: "custom", id: "tc1" } %>
<%= render partial: "shared/titled_card", object: @item, as: :badge, locals: { title: "custom" } %>
<%= render partial: "shared/titled_card", object: @item, as: "badge" %>
<%= render partial: "shared/item_card", object: @item, as: :item %>
<%= render partial: "shared/item_card", object: @item, as: :item, locals: { extra: "ok" } %>
"#,
        );

    let script = format!(
        r#"{RUBY_PAGE}
body = get_page("/cards/demo")
raise "record default label:\n#{{body}}" unless body.include?('<div class="item-rec" data-label="def" data-tone="">Widget</div>')
raise "record custom label:\n#{{body}}" unless body.include?('<div class="item-rec" data-label="custom" data-tone="warm">Widget</div>')
raise "object kwrest-only bare:\n#{{body}}" unless body.include?('<div class="obj-kw" id="" data-keys="card">Widget</div>')
raise "object kwrest-only with locals:\n#{{body}}" unless body.include?('<div class="obj-kw" id="c1" data-keys="card,id">Widget</div>')
raise "object kwrest-only with as: :badge:\n#{{body}}" unless body.include?('<div class="obj-kw" id="" data-keys="badge">Widget</div>')
raise "object titled default:\n#{{body}}" unless body.include?('<div class="obj-titled" data-title="def" id="" data-keys="titled_card">Widget</div>')
raise "object titled with locals:\n#{{body}}" unless body.include?('<div class="obj-titled" data-title="custom" id="tc1" data-keys="id,titled_card">Widget</div>')
raise "object titled with as: :badge + locals:\n#{{body}}" unless body.include?('<div class="obj-titled" data-title="custom" id="" data-keys="badge">Widget</div>')
raise "object titled with as: string bare:\n#{{body}}" unless body.include?('<div class="obj-titled" data-title="def" id="" data-keys="badge">Widget</div>')
raise "object as: :item matching required slot 0 bare:\n#{{body}}" unless body.include?('<div class="obj-as-item" data-extra="" data-keys="">Widget</div>')
raise "object as: :item matching required slot 0 with locals:\n#{{body}}" unless body.include?('<div class="obj-as-item" data-extra="ok" data-keys="extra">Widget</div>')
puts "record_object_kwrest_ok"
"#
    );
    assert_runs_clean_with_ruby_warnings(overlay, &script);
}
