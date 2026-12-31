//! Unit, ingest, analysis, diagnostic, target-refusal, and Spinel-shape tests
//! for strict-locals `**kwrest` (`<%# locals: (..., **attrs) %>`) and
//! block-form `render` with `**` keyword-splat locals.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use roundhouse::analyze::{diagnose, Analyzer};
use roundhouse::diagnostic::Severity;
use roundhouse::emit::diagnostics::scope as emit_diags_scope;
use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::project::{target_files, BuildTarget};

fn tree(files: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    files
        .iter()
        .map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec()))
        .collect()
}

fn minimal_app(extra: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    let mut files = vec![
        (
            "db/schema.rb",
            "ActiveRecord::Schema.define(version: 1) do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n",
        ),
        ("app/models/article.rb", "class Article < ApplicationRecord\nend\n"),
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :articles, only: [:index, :show]\nend\n",
        ),
        (
            "app/controllers/articles_controller.rb",
            "class ArticlesController < ApplicationController\n  def index\n    @articles = Article.all\n  end\n  def show\n    @article = Article.find(params[:id])\n  end\nend\n",
        ),
    ];
    files.extend_from_slice(extra);
    tree(&files)
}

#[test]
fn parses_named_with_kwrest_kwrest_only_defaults_and_empty() {
    let app = ingest_app_from_tree(minimal_app(&[
        (
            "app/views/articles/_named_kwrest.html.erb",
            "<%# locals: (comment:, **attrs) -%>\n<div><%= comment %> <%= attrs[:id] %></div>\n",
        ),
        (
            "app/views/articles/_kwrest_only.html.erb",
            "<%# locals: (**attrs) -%>\n<div><%= attrs[:id] %></div>\n",
        ),
        (
            "app/views/articles/_defaults_kwrest.html.erb",
            "<%# locals: (variant: :primary, size: :md, **attrs) -%>\n<div><%= variant %> <%= size %> <%= attrs[:class] %></div>\n",
        ),
        (
            "app/views/articles/_empty.html.erb",
            "<%# locals: () -%>\n<div>empty</div>\n",
        ),
    ]))
    .expect("valid strict locals headers ingest");

    let view = |name: &str| {
        app.views
            .iter()
            .find(|v| v.name.as_str() == name)
            .unwrap_or_else(|| panic!("missing view {name}"))
    };

    let named_kw = view("articles/_named_kwrest");
    let named_params = named_kw.strict_locals.as_ref().expect("strict_locals Some");
    assert_eq!(named_params.len(), 1);
    assert_eq!(named_params[0].name.as_str(), "comment");
    assert_eq!(named_kw.strict_kwrest.as_ref().map(|s| s.as_str()), Some("attrs"));
    assert_eq!(
        named_kw.header_strict_locals.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        vec!["comment"]
    );

    let kw_only = view("articles/_kwrest_only");
    let only_params = kw_only.strict_locals.as_ref().expect("(**attrs)-only must keep strict_locals: Some([])");
    assert!(only_params.is_empty());
    assert_eq!(kw_only.strict_kwrest.as_ref().map(|s| s.as_str()), Some("attrs"));
    assert!(kw_only.header_strict_locals.is_empty());

    let def_kw = view("articles/_defaults_kwrest");
    let def_params = def_kw.strict_locals.as_ref().expect("defaults strict_locals Some");
    assert_eq!(
        def_params.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        vec!["variant", "size"]
    );
    assert!(def_params[0].default.is_some());
    assert!(def_params[1].default.is_some());
    assert_eq!(def_kw.strict_kwrest.as_ref().map(|s| s.as_str()), Some("attrs"));

    let empty = view("articles/_empty");
    assert_eq!(empty.strict_locals, None);
    assert_eq!(empty.strict_kwrest, None);
    assert!(empty.header_strict_locals.is_empty());
}

#[test]
fn refuses_unsupported_strict_locals_entries_explicitly() {
    for (label, header) in [
        ("anonymous **", "<%# locals: (a:, **) %>\n<p><%= a %></p>\n"),
        ("block &blk", "<%# locals: (a:, &blk) %>\n<p><%= a %></p>\n"),
        ("**nil", "<%# locals: (a:, **nil) %>\n<p><%= a %></p>\n"),
        ("positional", "<%# locals: (foo) %>\n<p><%= foo %></p>\n"),
        ("*rest", "<%# locals: (*rest) %>\n<p>x</p>\n"),
        ("non-trailing **", "<%# locals: (**a, b:) %>\n<p><%= b %></p>\n"),
        ("duplicate **", "<%# locals: (x:, **a, **b) %>\n<p><%= x %></p>\n"),
    ] {
        let res = ingest_app_from_tree(minimal_app(&[("app/views/articles/_bad.html.erb", header)]));
        assert!(
            res.is_err(),
            "expected explicit ingest error for {label} header `{header}`, got Ok"
        );
    }
}

#[test]
fn refuses_strict_kwrest_on_non_partial_templates() {
    for header in [
        "<%# locals: (title:, **attrs) %>\n<h1><%= title %></h1>\n",
        "<%# locals: (**attrs) %>\n<h1><%= attrs[:title] %></h1>\n",
    ] {
        let res = ingest_app_from_tree(minimal_app(&[("app/views/articles/show.html.erb", header)]));
        let err = res.expect_err("non-partial template with **kwrest must be refused");
        assert!(
            err.to_string().contains("**kwrest"),
            "expected **kwrest refusal message, got: {err}"
        );
    }
}

#[test]
fn variant_and_locale_templates_do_not_merge_differing_kwrest_headers() {
    // Request variant templates: (a:) vs (a:, **attrs) must NOT merge.
    let (res_variant, variant_diags) = roundhouse::ingest::prism::scope(|| {
        ingest_app_from_tree(minimal_app(&[
            ("app/views/articles/show.html.erb", "<%= render \"articles/card\", a: 1 %>\n"),
            ("app/views/articles/_card.html.erb", "<%# locals: (a:) %>\n<p><%= a %></p>\n"),
            (
                "app/views/articles/_card.html+phone.erb",
                "<%# locals: (a:, **attrs) %>\n<p><%= a %> <%= attrs[:id] %></p>\n",
            ),
        ]))
    });
    let mut app_variant = res_variant.expect("variant templates ingest");
    Analyzer::new(&app_variant).analyze(&mut app_variant);
    let diags = diagnose(&app_variant);
    assert!(
        variant_diags
            .iter()
            .chain(&diags)
            .any(|d| d.severity == Severity::Error && d.message.contains("locals:")),
        "expected error when variant headers differ on **kwrest, got: {variant_diags:#?} / {diags:#?}",
    );

    // Locale templates: (a:) vs (a:, **attrs) must NOT merge.
    let (res_locale, locale_diags) = roundhouse::ingest::prism::scope(|| {
        ingest_app_from_tree(minimal_app(&[
            ("config/locales/en.yml", "en:\n  hello: Hello\n"),
            ("config/locales/de.yml", "de:\n  hello: Hallo\n"),
            ("app/views/articles/show.html.erb", "<%= render \"articles/card\", a: 1 %>\n"),
            ("app/views/articles/_card.en.html.erb", "<%# locals: (a:) %>\n<p><%= a %></p>\n"),
            (
                "app/views/articles/_card.de.html.erb",
                "<%# locals: (a:, **attrs) %>\n<p><%= a %> <%= attrs[:id] %></p>\n",
            ),
        ]))
    });
    let mut app_locale = res_locale.expect("locale templates ingest");
    Analyzer::new(&app_locale).analyze(&mut app_locale);
    let diags = diagnose(&app_locale);
    assert!(
        locale_diags
            .iter()
            .chain(&diags)
            .any(|d| d.severity == Severity::Error && d.message.contains("locals:")),
        "expected error when locale headers differ on **kwrest, got: {locale_diags:#?} / {diags:#?}",
    );
}

#[test]
fn target_matrix_refuses_kwrest_off_ruby_family_and_accepts_on_ruby_and_spinel() {
    let build_app = || {
        let mut app = ingest_app_from_tree(minimal_app(&[
            (
                "app/views/articles/show.html.erb",
                "<%= render \"articles/badge\", label: @article.title, id: \"b1\" %>\n",
            ),
            (
                "app/views/articles/_badge.html.erb",
                "<%# locals: (label:, **attrs) %>\n<span id=\"<%= attrs[:id] %>\"><%= label %></span>\n",
            ),
        ]))
        .expect("ingest app");
        Analyzer::new(&app).analyze(&mut app);
        let diags = diagnose(&app);
        let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errs.is_empty(), "analyze errors: {errs:#?}");
        app
    };

    for target in [
        BuildTarget::Rust,
        BuildTarget::Go,
        BuildTarget::Typescript,
        BuildTarget::Python,
        BuildTarget::Crystal,
        BuildTarget::Roda,
    ] {
        let app = build_app();
        let (_res, diags) = emit_diags_scope(|| target_files(&app, Path::new("."), target));
        assert!(
            diags.iter().any(|d| {
                d.severity == Severity::Error
                    && d.message.contains("strict locals **kwrest")
                    && d.message.contains(target.as_str())
            }),
            "expected explicit strict locals **kwrest error for target {}, got: {diags:#?}",
            target.as_str()
        );
    }

    for target in [BuildTarget::Ruby, BuildTarget::Spinel, BuildTarget::Blog] {
        let app = build_app();
        let fixture = if target == BuildTarget::Blog {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/tiny-blog")
        } else {
            PathBuf::from(".")
        };
        let (res, diags) = emit_diags_scope(|| target_files(&app, &fixture, target));
        assert!(res.is_ok(), "emit failed for {}: {:?}", target.as_str(), res.err());
        let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(
            errs.is_empty(),
            "expected zero errors for ruby-family target {}, got: {errs:#?}",
            target.as_str()
        );
    }
}

#[test]
fn refuses_collection_renders_of_kwrest_partials() {
    // Explicit `render partial: ..., collection:` form.
    let mut app1 = ingest_app_from_tree(minimal_app(&[
        (
            "app/views/articles/index.html.erb",
            "<%= render partial: \"articles/row\", collection: @articles, as: :article %>\n",
        ),
        (
            "app/views/articles/_row.html.erb",
            "<%# locals: (article:, **attrs) %>\n<li><%= article.title %> <%= attrs[:id] %></li>\n",
        ),
    ]))
    .expect("ingest collection named");
    let diags1 = diagnose(&mut app1);
    assert!(
        diags1
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("**kwrest")),
        "expected collection render refusal for partial:+collection:, got: {diags1:#?}"
    );

    // Shorthand `render @articles` form.
    let mut app2 = ingest_app_from_tree(minimal_app(&[
        ("app/views/articles/index.html.erb", "<%= render @articles %>\n"),
        (
            "app/views/articles/_article.html.erb",
            "<%# locals: (article:, **attrs) %>\n<li><%= article.title %> <%= attrs[:id] %></li>\n",
        ),
    ]))
    .expect("ingest shorthand collection");
    let diags2 = diagnose(&mut app2);
    assert!(
        diags2
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("**kwrest")),
        "expected collection render refusal for `render @articles`, got: {diags2:#?}"
    );
}

#[test]
fn refuses_non_strict_dynamic_block_render_and_layout_unknown_keys() {
    // Dynamic locals block render into headerless (non-strict) partial must be refused.
    for call in [
        "<% opts = { title: \"T\" } %><%= render layout: \"articles/box\", locals: opts do %>hi<% end %>",
        "<% opts = { title: \"T\" } %><%= render \"articles/box\", **opts do %>hi<% end %>",
    ] {
        let mut app = ingest_app_from_tree(minimal_app(&[
            ("app/views/articles/show.html.erb", &format!("{call}\n")),
            ("app/views/articles/_box.html.erb", "<div><%= yield %></div>\n"),
        ]))
        .expect("ingest non-strict dynamic");
        let diags = diagnose(&mut app);
        assert!(
            diags
                .iter()
                .any(|d| d.severity == Severity::Error && d.message.contains("render with a block")),
            "expected refusal for non-strict dynamic block render `{call}`, got: {diags:#?}"
        );
    }

    // `render layout:` with unrecognized keys (`partial:`, `collection:`, `object:`) must be refused.
    for call in [
        "<%= render layout: \"articles/box\", partial: \"articles/other\" do %>hi<% end %>",
        "<%= render layout: \"articles/box\", collection: @articles do %>hi<% end %>",
        "<%= render layout: \"articles/box\", object: @article do %>hi<% end %>",
    ] {
        let mut app = ingest_app_from_tree(minimal_app(&[
            ("app/views/articles/show.html.erb", &format!("{call}\n")),
            ("app/views/articles/_box.html.erb", "<%# locals: (**attrs) %>\n<div><%= yield %></div>\n"),
            ("app/views/articles/_other.html.erb", "<span>other</span>\n"),
        ]))
        .expect("ingest unknown layout key");
        let diags = diagnose(&mut app);
        assert!(
            diags
                .iter()
                .any(|d| d.severity == Severity::Error && d.message.contains("render with a block")),
            "expected refusal for unrecognized key in `{call}`, got: {diags:#?}"
        );
    }
}

#[test]
fn kwrest_binds_as_hash_without_unresolved_type_and_emits_valid_ruby_and_spinel_rbs() {
    let mut app = ingest_app_from_tree(minimal_app(&[
        (
            "app/views/articles/show.html.erb",
            "<% extra = { id: \"w1\", class: \"box\" } %><% total = 0 %>\
<%= render layout: \"articles/wrapper\", locals: extra do %><% total += 1 %>body<% end %>\
<%= render \"articles/ctx_box\", title: @article.title, id: \"c1\" %>\n",
        ),
        (
            "app/views/articles/_wrapper.html.erb",
            "<%# locals: (**attrs) %>\n<div id=\"<%= attrs[:id] %>\"><%= yield %></div>\n",
        ),
        (
            "app/views/articles/_ctx_box.html.erb",
            "<%# locals: (title:, **attrs) %>\n<section data-action=\"<%= action_name %>\" id=\"<%= attrs[:id] %>\"><%= title %></section>\n",
        ),
    ]))
    .expect("ingest");

    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "expected zero errors, got: {errs:#?}");
    assert!(
        !diags.iter().any(|d| d.message.contains("attrs") && d.message.contains("unresolved")),
        "kwrest `attrs` must be typed as Hash[Symbol, untyped], not unresolved: {diags:#?}"
    );

    let (spinel_res, spinel_diags) =
        emit_diags_scope(|| target_files(&app, Path::new("."), BuildTarget::Spinel));
    let spinel_files = spinel_res.expect("emit spinel");
    let spinel_errs: Vec<_> = spinel_diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(spinel_errs.is_empty(), "spinel emit errors: {spinel_errs:#?}");

    let find_file = |suffix: &str| {
        spinel_files
            .iter()
            .find(|(p, _)| p.ends_with(suffix))
            .map(|(_, c)| c.as_str())
            .unwrap_or_else(|| {
                let paths: Vec<_> = spinel_files.iter().map(|(p, _)| p.as_str()).collect();
                panic!("missing emitted file ending with {suffix}; got: {paths:#?}")
            })
    };

    let wrapper_rb = find_file("views/articles/_wrapper.rb");
    assert!(
        wrapper_rb.contains("def self.wrapper(_rh_rec = nil, yield_body: nil, **attrs)"),
        "expected synthetic _rh_rec before yield_body and trailing **attrs:\n{wrapper_rb}"
    );

    let ctx_box_rb = find_file("views/articles/_ctx_box.rb");
    assert!(
        ctx_box_rb.contains("action_name: nil") && ctx_box_rb.contains("**attrs)"),
        "expected request-context keywords BEFORE trailing **attrs:\n{ctx_box_rb}"
    );
    let action_pos = ctx_box_rb.find("action_name: nil").unwrap();
    let kwrest_pos = ctx_box_rb.find("**attrs").unwrap();
    assert!(
        action_pos < kwrest_pos,
        "request-context keyword must precede **attrs:\n{ctx_box_rb}"
    );

    // Eager layout capture on Spinel must bind `__rh_splat_0` BEFORE `_layout_body = String.new`.
    let show_rb = find_file("views/articles/show.rb");
    let splat_pos = show_rb
        .find("__rh_splat_")
        .unwrap_or_else(|| panic!("expected __rh_splat_ in show.rb:\n{show_rb}"));
    let cap_pos = show_rb
        .find("_layout_body = String.new")
        .unwrap_or_else(|| panic!("expected _layout_body = String.new in show.rb:\n{show_rb}"));
    assert!(
        splat_pos < cap_pos,
        "__rh_splat_ must bind BEFORE eager _layout_body capture on Spinel:\n{show_rb}"
    );

    // Verify RBS sidecar carries `?untyped _rh_rec` and `**untyped attrs` and parses cleanly.
    let wrapper_rbs = find_file("views/articles/_wrapper.rbs");
    assert!(
        wrapper_rbs.contains("?untyped _rh_rec") && wrapper_rbs.contains("**untyped attrs"),
        "expected ?untyped _rh_rec and **untyped attrs in RBS:\n{wrapper_rbs}"
    );

    // Verify Ruby syntax check (`ruby -c`) on all emitted view .rb files and RBS parse on .rbs.
    for (p, content) in spinel_files.iter().filter(|(p, _)| p.contains("views/articles/")) {
        if p.ends_with(".rb") {
            let out = Command::new("ruby")
                .args(["-c", "-e", content])
                .output()
                .expect("run ruby -c");
            assert!(
                out.status.success(),
                "ruby -c failed for {p}:\n{}\n---\n{}",
                String::from_utf8_lossy(&out.stderr),
                content
            );
        } else if p.ends_with(".rbs") {
            let out = Command::new("ruby")
                .args([
                    "-r",
                    "rbs",
                    "-e",
                    "RBS::Parser.parse_signature(STDIN.read)",
                ])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write;
                    child.stdin.take().unwrap().write_all(content.as_bytes())?;
                    child.wait_with_output()
                })
                .expect("run ruby -r rbs");
            assert!(
                out.status.success(),
                "RBS parse failed for {p}:\n{}\n---\n{}",
                String::from_utf8_lossy(&out.stderr),
                content
            );
        }
    }
}

#[test]
fn warns_on_statically_visible_reserved_keys_stripped_from_kwrest() {
    let mut app = ingest_app_from_tree(minimal_app(&[
        (
            "app/views/articles/show.html.erb",
            r#"<% extra = { id: "m1" } %>
<%= render "articles/ctx_implicit", title: "A", action_name: "spoofed", id: "x" %>
<%= render "articles/ctx_implicit", title: "B", action_name: "spoofed_merge", **extra %>
<%= render "articles/ctx_declared", title: "C", action_name: "allowed", id: "y" %>
<%= render "articles/plain_kwrest", title: "D", action_name: "forwarded", id: "z" %>
<%= render "articles/cap_wrap", yield_body: "spoof", id: "w1" do %>hi<% end %>
<%= render layout: "articles/cap_wrap", locals: { yield_body: "spoof2", **extra } do %>hi2<% end %>
"#,
        ),
        (
            "app/views/articles/_ctx_implicit.html.erb",
            "<%# locals: (title:, **attrs) %>\n<p><%= title %> <%= action_name %> <%= attrs[:id] %></p>\n",
        ),
        (
            "app/views/articles/_ctx_declared.html.erb",
            "<%# locals: (title:, action_name: \"fallback\", **attrs) %>\n<p><%= title %> <%= action_name %> <%= attrs[:id] %></p>\n",
        ),
        (
            "app/views/articles/_plain_kwrest.html.erb",
            "<%# locals: (title:, **attrs) %>\n<p><%= title %> <%= attrs[:action_name] %> <%= attrs[:id] %></p>\n",
        ),
        (
            "app/views/articles/_cap_wrap.html.erb",
            "<%# locals: (**attrs) %>\n<div id=\"<%= attrs[:id] %>\"><%= yield %></div>\n",
        ),
    ]))
    .expect("ingest reserved-key warning fixture");

    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    let errs: Vec<_> = diags.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "expected zero errors, got: {errs:#?}");

    let reserved_warnings: Vec<_> = diags
        .iter()
        .filter(|d| {
            d.severity == Severity::Warning
                && d.message.contains("reserved key in **kwrest partial locals")
        })
        .collect();

    let action_name_warnings: Vec<_> = reserved_warnings
        .iter()
        .filter(|d| d.message.contains("`:action_name`"))
        .collect();
    assert_eq!(
        action_name_warnings.len(),
        2,
        "expected 2 warnings for undeclared `:action_name` on `_ctx_implicit` (literal + merge), got: {reserved_warnings:#?}"
    );
    assert!(
        action_name_warnings
            .iter()
            .all(|d| d.message.contains("articles/_ctx_implicit")),
        "action_name warnings must target `_ctx_implicit` only: {action_name_warnings:#?}"
    );

    let yield_body_warnings: Vec<_> = reserved_warnings
        .iter()
        .filter(|d| d.message.contains("`:yield_body`"))
        .collect();
    assert_eq!(
        yield_body_warnings.len(),
        2,
        "expected 2 warnings for `:yield_body` on `_cap_wrap` (literal + layout merge), got: {reserved_warnings:#?}"
    );

    assert!(
        !reserved_warnings
            .iter()
            .any(|d| d.message.contains("_ctx_declared") || d.message.contains("_plain_kwrest")),
        "must NOT warn when `action_name:` is declared in header or partial does not use request context: {reserved_warnings:#?}"
    );
}
