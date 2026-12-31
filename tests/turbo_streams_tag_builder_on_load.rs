//! Unit tests for `ActiveSupport.on_load(:turbo_streams_tag_builder)`:
//! ingest (initializers, rooted calls, Railtie `carries_all`), atomic block
//! refusals (including blockless hooks, reserved-name overrides, and included
//! module reserved-name overrides after library ingest), strict body checking
//! (hook methods, app included modules, source-gem included modules, and
//! multi-includer modules), private-call refusal, and non-Ruby target refusals.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use roundhouse::ingest::{ingest_app_from_tree, prism};
use roundhouse::project::{self, BuildTarget};
use roundhouse::App;

const SCHEMA: &str = r#"ActiveRecord::Schema.define do
  create_table :articles do |t|
    t.string :title
    t.text :body
  end
end
"#;

const ROUTES: &str = r#"Rails.application.routes.draw do
  resources :articles, only: %i[index create]
end
"#;

const ARTICLE_MODEL: &str = r#"class Article < ApplicationRecord
end
"#;

const APPLICATION_CONTROLLER: &str = r#"class ApplicationController < ActionController::Base
end
"#;

fn base_files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("db/schema.rb", SCHEMA),
        ("config/routes.rb", ROUTES),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/article.rb", ARTICLE_MODEL),
        ("app/controllers/application_controller.rb", APPLICATION_CONTROLLER),
    ]
}

fn ingest_and_analyze(extra: &[(&str, &str)]) -> (App, Vec<Diagnostic>, Vec<Diagnostic>) {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    for (p, c) in base_files().into_iter().chain(extra.iter().copied()) {
        tree.insert(PathBuf::from(p), c.as_bytes().to_vec());
    }
    let (res, ingest_diags) = prism::scope(|| ingest_app_from_tree(tree));
    let mut app = res.expect("ingest should succeed");
    let mut analysis_diags = roundhouse::session::analyze_and_lower(&mut app);
    analysis_diags.extend(roundhouse::analyze::diagnose(&app));
    (app, ingest_diags, analysis_diags)
}

fn errors_of(diags: &[Diagnostic]) -> Vec<&Diagnostic> {
    diags.iter().filter(|d| d.severity == Severity::Error).collect()
}

fn ledger_warnings_of(diags: &[Diagnostic]) -> Vec<&Diagnostic> {
    diags
        .iter()
        .filter(|d| matches!(d.kind, DiagnosticKind::UnconsumedInitializer { .. }))
        .collect()
}

#[test]
fn initializer_and_rooted_on_load_with_def_include_private_and_multiple_files() {
    let (app, ingest_diags, analysis_diags) = ingest_and_analyze(&[
        (
            "config/initializers/turbo_streams.rb",
            r#"ActiveSupport.on_load :turbo_streams_tag_builder do
  def toast(message, type:)
    @view_context.turbo_stream_action_tag(:toast, message: message, type: type)
  end

  def download(url, **attributes)
    @view_context.turbo_stream_action_tag(:download, url: url, **attributes)
  end

  def invalidate(frame_id)
    @view_context.turbo_stream_action_tag(:invalidate, target: frame_id)
  end

  def insert_in_order(target, content = nil, order_by:, **rendering, &block)
    template = render_template(target, content, **rendering, &block)
    turbo_stream_action_tag :insert_in_order, target: target, template: template, "order-by": order_by
  end

  def wrapped_notice(msg)
    internal_notice(msg)
  end

  private

  def internal_notice(msg)
    turbo_stream_action_tag(:notice, message: msg)
  end
end
"#,
        ),
        (
            "lib/custom_stream_actions.rb",
            r#"module CustomStreamActions
  def highlight(target)
    action :highlight, target
  end
end
"#,
        ),
        (
            "config/initializers/turbo_streams_extra.rb",
            r#"::ActiveSupport.on_load(:turbo_streams_tag_builder) do
  include CustomStreamActions

  def ping(target)
    turbo_stream_action_tag(:ping, target: target)
  end

  alias_method :pong, :ping
end
"#,
        ),
        (
            "app/controllers/articles_controller.rb",
            r#"class ArticlesController < ApplicationController
  def index
    render turbo_stream: [
      turbo_stream.toast("Saved", type: :success),
      turbo_stream.download("/f", "file-name": "a.txt"),
      turbo_stream.highlight("row"),
      turbo_stream.wrapped_notice("hi"),
      turbo_stream.pong("box")
    ]
  end

  def create
    @article = Article.first
  end
end
"#,
        ),
        (
            "app/views/articles/create.turbo_stream.erb",
            r#"<%= turbo_stream.invalidate("frame_1") %>
<%= turbo_stream.insert_in_order("list", "<li>item</li>", order_by: 1) %>
"#,
        ),
    ]);

    let errs = errors_of(&analysis_diags);
    assert!(errs.is_empty(), "expected zero analysis errors, got: {errs:?}");
    let ledger = ledger_warnings_of(&ingest_diags);
    assert!(
        ledger.is_empty(),
        "carried on_load(:turbo_streams_tag_builder) hooks must not appear on unconsumed ledger: {ledger:?}"
    );
    let tb_classes: Vec<_> = app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str() == "Turbo::Streams::TagBuilder")
        .collect();
    assert_eq!(tb_classes.len(), 2, "expected two TagBuilder reopens");
}

#[test]
fn railtie_initializer_carries_all_without_synthetic_on_load_error() {
    let (app, _ingest_diags, analysis_diags) = ingest_and_analyze(&[
        (
            "lib/my_plugin/actions.rb",
            r#"module MyPlugin
  module Actions
    def flash_banner(message)
      @view_context.turbo_stream_action_tag(:flash_banner, message: message)
    end
  end
end
"#,
        ),
        (
            "lib/my_plugin/railtie.rb",
            r#"module MyPlugin
  class Railtie < Rails::Railtie
    initializer "my_plugin.turbo_streams" do
      ActiveSupport.on_load(:turbo_streams_tag_builder) do
        include Actions

        def ping_plugin(target)
          turbo_stream_action_tag(:ping_plugin, target: target)
        end
      end
    end
  end
end
"#,
        ),
        (
            "app/controllers/articles_controller.rb",
            r#"class ArticlesController < ApplicationController
  def index
    render turbo_stream: [
      turbo_stream.flash_banner("Hello"),
      turbo_stream.ping_plugin("box")
    ]
  end
end
"#,
        ),
    ]);

    let errs = errors_of(&analysis_diags);
    assert!(
        errs.is_empty(),
        "Railtie on_load(:turbo_streams_tag_builder) must carry cleanly without <synthetic>:0 on_load error: {errs:?}"
    );
    assert!(
        app.library_classes.iter().any(|lc| {
            lc.name.0.as_str() == "Turbo::Streams::TagBuilder"
                && lc.includes().any(|i| i.0.as_str() == "MyPlugin::Actions")
                && lc.methods().any(|m| m.name.as_str() == "ping_plugin")
        }),
        "expected lexically resolved MyPlugin::Actions include and ping_plugin method"
    );
}

#[test]
fn marker_include_before_rooted_include_preserves_rootedness() {
    let (app, _ingest_diags, analysis_diags) = ingest_and_analyze(&[
        (
            "lib/actions.rb",
            r#"module Actions
  def from_top(target)
    turbo_stream_action_tag(:from_top, target: target)
  end
end
"#,
        ),
        (
            "lib/outer/actions.rb",
            r#"module Outer
  module Actions
    def from_outer(target)
      turbo_stream_action_tag(:from_outer, target: target)
    end
  end
end
"#,
        ),
        (
            "lib/outer/railtie.rb",
            r#"module Outer
  class Railtie < Rails::Railtie
    initializer "outer.turbo_streams" do
      ActiveSupport.on_load(:turbo_streams_tag_builder) do
        include ActionView::Helpers::TagHelper
        include ActiveSupport::Concern
        include ::Actions
      end
    end
  end
end
"#,
        ),
        (
            "app/controllers/articles_controller.rb",
            r#"class ArticlesController < ApplicationController
  def index
    render turbo_stream: turbo_stream.from_top("box")
  end
end
"#,
        ),
    ]);

    let errs = errors_of(&analysis_diags);
    assert!(
        errs.is_empty(),
        "marker include before rooted `include ::Actions` must preserve rootedness: {errs:?}"
    );
    let tb = app
        .library_classes
        .iter()
        .find(|lc| lc.name.0.as_str() == "Turbo::Streams::TagBuilder")
        .expect("expected Turbo::Streams::TagBuilder reopen");
    let includes: Vec<&str> = tb.includes().map(|i| i.0.as_str()).collect();
    assert_eq!(
        includes,
        vec!["Actions"],
        "expected rooted `::Actions` to resolve to top-level `Actions`, not `Outer::Actions`"
    );
}

#[test]
fn atomic_block_refusals_emit_errors_carry_nothing_and_no_contradictory_ledger_warning() {
    let cases: &[(&str, &str, Option<(&str, &str)>)] = &[
        (
            "blockless",
            "ActiveSupport.on_load(:turbo_streams_tag_builder)\n",
            None,
        ),
        (
            "options_yield",
            "ActiveSupport.on_load(:turbo_streams_tag_builder, yield: true) do\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "block_param",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do |tb|\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "block_arg_ref",
            "ActiveSupport.on_load(:turbo_streams_tag_builder, &handler)\n",
            None,
        ),
        (
            "constant_write",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  BAD_CONST = 1\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "reserved_def_replace",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def replace(t)\n    turbo_stream_action_tag(:replace, target: t)\n  end\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "reserved_def_turbo_stream_dom_id",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def turbo_stream_dom_id(t, p)\n    t.to_s\n  end\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "reserved_def_render_template",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def render_template(*)\n    \"\"\n  end\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "reserved_alias_method",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\n  alias_method :append, :good_action\nend\n",
            None,
        ),
        (
            "prepend_refused",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  prepend SomeMixin\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            Some(("lib/some_mixin.rb", "module SomeMixin\n  def x; turbo_stream_action_tag(:x); end\nend\n")),
        ),
        (
            "extend_refused",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  extend SomeMixin\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            Some(("lib/some_mixin.rb", "module SomeMixin\n  def x; turbo_stream_action_tag(:x); end\nend\n")),
        ),
        (
            "dynamic_statement",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  puts \"boom\"\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            None,
        ),
        (
            "included_module_overrides_replace",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  include BadOverrideMod\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            Some(("lib/bad_override_mod.rb", "module BadOverrideMod\n  def replace(t)\n    turbo_stream_action_tag(:replace, target: t)\n  end\nend\n")),
        ),
        (
            "included_module_overrides_turbo_stream_dom_id",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  include BadDomIdMod\n  def good_action\n    turbo_stream_action_tag(:good)\n  end\nend\n",
            Some(("lib/bad_dom_id_mod.rb", "module BadDomIdMod\n  def turbo_stream_dom_id(t, p)\n    t.to_s\n  end\nend\n")),
        ),
    ];

    for (label, initializer, extra_lib) in cases {
        let mut extra = vec![("config/initializers/turbo_streams.rb", *initializer)];
        if let Some(lib) = extra_lib {
            extra.push(*lib);
        }
        let (app, ingest_diags, analysis_diags) = ingest_and_analyze(&extra);
        let errs = errors_of(&analysis_diags);
        assert!(
            !errs.is_empty(),
            "case `{label}` must emit hard Error diagnostic, got: {analysis_diags:?}"
        );
        assert!(
            errs.iter().any(|d| !d.span.is_synthetic()
                && app
                    .source_path(d.span.file)
                    .is_some_and(|p| p.ends_with("config/initializers/turbo_streams.rb"))),
            "case `{label}` error must carry real initializer span, got: {errs:?}"
        );
        // Atomic all-or-nothing: neither the bad statement nor `good_action` may be carried.
        assert!(
            !app.library_classes.iter().any(|lc| lc.name.0.as_str() == "Turbo::Streams::TagBuilder"),
            "case `{label}` must carry NOTHING from the refused block"
        );
        // No contradictory unconsumed_initializer warning alongside the hard error.
        let ledger = ledger_warnings_of(&ingest_diags);
        assert!(
            ledger.is_empty(),
            "case `{label}` must not emit contradictory unconsumed_initializer warning alongside error: {ledger:?}"
        );
    }
}

#[test]
fn strict_body_checking_refuses_unmodeled_calls_in_hook_app_gem_and_multi_includer() {
    let direct_cases: &[(&str, &str)] = &[
        (
            "typo_action_tag",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad\n    turbo_stream_action_tagg(:bad)\n  end\nend\n",
        ),
        (
            "bare_tag_helper",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad\n    tag.div(\"hi\")\n  end\nend\n",
        ),
        (
            "bare_content_tag_helper",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad\n    content_tag(:div, \"hi\")\n  end\nend\n",
        ),
        (
            "convert_to_turbo_stream_dom_id",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad(t)\n    convert_to_turbo_stream_dom_id(t)\n  end\nend\n",
        ),
        (
            "turbo_stream_dom_id_not_callable",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad(t)\n    turbo_stream_dom_id(t, \"\")\n  end\nend\n",
        ),
        (
            "view_context_unmodeled_link_to",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad\n    @view_context.link_to(\"home\", \"/\")\n  end\nend\n",
        ),
        (
            "view_context_unmodeled_t",
            "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  def bad\n    @view_context.t(\".hello\")\n  end\nend\n",
        ),
    ];

    for (label, init) in direct_cases {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[("config/initializers/turbo_streams.rb", *init)]);
        let errs = errors_of(&analysis_diags);
        assert!(
            !errs.is_empty(),
            "direct hook case `{label}` must emit hard Error at check time, got: {analysis_diags:?}"
        );
    }

    // App module included into Turbo::Streams::TagBuilder
    {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[
            (
                "lib/bad_app_stream_mod.rb",
                "module BadAppStreamMod\n  def bad_link\n    @view_context.link_to(\"a\", \"/b\")\n  end\nend\n",
            ),
            (
                "config/initializers/turbo_streams.rb",
                "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  include BadAppStreamMod\nend\n",
            ),
        ]);
        let errs = errors_of(&analysis_diags);
        assert!(
            !errs.is_empty(),
            "app module included into TagBuilder must be checked strictly, got: {analysis_diags:?}"
        );
    }

    // Source-gem module included into Turbo::Streams::TagBuilder
    {
        let gem_dir = "vendor/bundle/ruby/3.4.0/gems/stream_ext-0.1.0/lib";
        let gem_lock = "GEM\n  remote: https://rubygems.org/\n  specs:\n    stream_ext (0.1.0)\n      activesupport (>= 7.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  stream_ext\n";
        let gem_entry = format!("{gem_dir}/stream_ext.rb");
        let gem_mod = format!("{gem_dir}/stream_ext/actions.rb");
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[
            ("Gemfile.lock", gem_lock),
            (".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n"),
            ("roundhouse.yml", "extensions:\n  - config/roundhouse\n"),
            ("config/roundhouse/gems.yml", "source_gems:\n  - {gem: \"stream_ext\"}\n"),
            (
                gem_entry.as_str(),
                "require \"stream_ext/actions\"\nActiveSupport.on_load(:turbo_streams_tag_builder) do\n  include StreamExt::Actions\nend\n",
            ),
            (
                gem_mod.as_str(),
                "module StreamExt\n  module Actions\n    def bad_gem_action\n      @view_context.link_to(\"x\", \"/y\")\n    end\n  end\nend\n",
            ),
        ]);
        let errs = errors_of(&analysis_diags);
        assert!(
            !errs.is_empty(),
            "source-gem module included into TagBuilder must be checked strictly, got: {analysis_diags:?}"
        );
    }

    // Multi-includer module (included into BOTH TagBuilder and another class):
    // keeps itself as lookup owner, so bare `action(...)` fails honestly.
    {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[
            (
                "lib/shared_stream_mod.rb",
                "module SharedStreamMod\n  def shared_action(target)\n    action :shared, target\n  end\nend\n",
            ),
            (
                "lib/other_host.rb",
                "class OtherHost\n  include SharedStreamMod\nend\n",
            ),
            (
                "config/initializers/turbo_streams.rb",
                "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  include SharedStreamMod\nend\n",
            ),
        ]);
        let errs = errors_of(&analysis_diags);
        assert!(
            !errs.is_empty(),
            "module included into both TagBuilder and OtherHost must fail honestly on bare `action(...)`, got: {analysis_diags:?}"
        );
    }
}

#[test]
fn private_method_calls_on_turbo_stream_are_refused() {
    // External call to runtime-private `render_template` (even without any on_load hook!)
    {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[(
            "app/controllers/articles_controller.rb",
            "class ArticlesController < ApplicationController\n  def index\n    render plain: turbo_stream.render_template(\"x\")\n  end\nend\n",
        )]);
        let errs = errors_of(&analysis_diags);
        assert!(
            errs.iter().any(|d| matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method, .. } if method.as_str() == "render_template")
                && d.message.contains("private method")),
            "expected private-method send_dispatch_failed on turbo_stream.render_template, got: {errs:?}"
        );
    }

    // External call to runtime-private `render_record`
    {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[(
            "app/controllers/articles_controller.rb",
            "class ArticlesController < ApplicationController\n  def index\n    render plain: turbo_stream.render_record(Article.first)\n  end\nend\n",
        )]);
        let errs = errors_of(&analysis_diags);
        assert!(
            errs.iter().any(|d| matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method, .. } if method.as_str() == "render_record")
                && d.message.contains("private method")),
            "expected private-method send_dispatch_failed on turbo_stream.render_record, got: {errs:?}"
        );
    }

    // External call to user-defined `private def secret_tag` in hook
    {
        let (_app, _ingest, analysis_diags) = ingest_and_analyze(&[
            (
                "config/initializers/turbo_streams.rb",
                "ActiveSupport.on_load(:turbo_streams_tag_builder) do\n  private\n  def secret_tag\n    turbo_stream_action_tag(:secret)\n  end\nend\n",
            ),
            (
                "app/controllers/articles_controller.rb",
                "class ArticlesController < ApplicationController\n  def index\n    render turbo_stream: turbo_stream.secret_tag\n  end\nend\n",
            ),
        ]);
        let errs = errors_of(&analysis_diags);
        assert!(
            errs.iter().any(|d| matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method, .. } if method.as_str() == "secret_tag")
                && d.message.contains("private method")),
            "expected private-method send_dispatch_failed on turbo_stream.secret_tag, got: {errs:?}"
        );
    }
}

#[test]
fn non_ruby_targets_refuse_reopens_and_custom_calls() {
    let (app, _ingest, analysis_diags) = ingest_and_analyze(&[
        (
            "config/initializers/turbo_streams.rb",
            r#"ActiveSupport.on_load(:turbo_streams_tag_builder) do
  def toast(message, type:)
    @view_context.turbo_stream_action_tag(:toast, message: message, type: type)
  end
end
"#,
        ),
        (
            "app/controllers/articles_controller.rb",
            r#"class ArticlesController < ApplicationController
  def index
    render turbo_stream: turbo_stream.toast("Saved", type: :success)
  end

  def create
  end
end
"#,
        ),
        (
            "app/views/articles/create.turbo_stream.erb",
            "<%= turbo_stream.toast(\"Hi\", type: :info) %>\n",
        ),
    ]);
    assert!(
        errors_of(&analysis_diags).is_empty(),
        "analysis should be clean: {analysis_diags:?}"
    );

    // TypeScript target refuses
    let (_res, ts_diags) = roundhouse::emit::diagnostics::scope(|| {
        project::target_files(&app, Path::new("."), BuildTarget::Typescript)
    });
    let ts_errs = errors_of(&ts_diags);
    assert!(
        ts_errs.iter().any(|d| d.message.contains("turbo_streams_tag_builder")),
        "TypeScript target must refuse TagBuilder reopen, got: {ts_errs:?}"
    );
    assert!(
        ts_errs.iter().any(|d| d.message.contains("turbo_stream.toast")),
        "TypeScript target must refuse custom turbo_stream.toast calls, got: {ts_errs:?}"
    );

    // Spinel target refuses
    let (_res, spinel_diags) = roundhouse::emit::diagnostics::scope(|| {
        project::target_files(&app, Path::new("."), BuildTarget::Spinel)
    });
    let spinel_errs = errors_of(&spinel_diags);
    assert!(
        spinel_errs.iter().any(|d| d.message.contains("turbo_streams_tag_builder")),
        "Spinel target must refuse TagBuilder reopen, got: {spinel_errs:?}"
    );
    assert!(
        spinel_errs.iter().any(|d| d.message.contains("turbo_stream.toast")),
        "Spinel target must refuse custom turbo_stream.toast calls, got: {spinel_errs:?}"
    );

    // CRuby target emits cleanly with zero errors
    let (ruby_res, ruby_diags) = roundhouse::emit::diagnostics::scope(|| {
        project::target_files(&app, Path::new("."), BuildTarget::Ruby)
    });
    assert!(ruby_res.is_ok(), "Ruby target emit failed: {ruby_res:?}");
    let ruby_errs = errors_of(&ruby_diags);
    assert!(
        ruby_errs.is_empty(),
        "Ruby target must emit cleanly without errors, got: {ruby_errs:?}"
    );
}
