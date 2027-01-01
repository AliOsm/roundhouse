//! Analysis, shadowing, strict-target refusal, and Spinel emit tests for
//! `Mime.[]` (`Mime[:json]`, `Mime[type]`) and `Mime::ALL` (`Mime::AllType`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::analyze::{diagnose, Analyzer};
use roundhouse::diagnostic::{Diagnostic, DiagnosticKind, Severity};
use roundhouse::expr::{Expr, ExprNode};
use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::project::{target_files, BuildTarget};
use roundhouse::ty::Ty;
use roundhouse::App;

fn make_tree(entries: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    entries
        .iter()
        .map(|(path, text)| (PathBuf::from(path), text.as_bytes().to_vec()))
        .collect()
}

fn analyze_only(entries: &[(&str, &str)]) -> (App, Vec<Diagnostic>) {
    let mut app = ingest_app_from_tree(make_tree(entries)).expect("ingest");
    Analyzer::new(&app).analyze(&mut app);
    let diags = diagnose(&app);
    (app, diags)
}

fn analyze_and_lower(entries: &[(&str, &str)]) -> (App, Vec<Diagnostic>) {
    let mut app = ingest_app_from_tree(make_tree(entries)).expect("ingest");
    let mut diags = roundhouse::session::analyze_and_lower(&mut app);
    diags.extend(diagnose(&app));
    (app, diags)
}

fn errors(diags: &[Diagnostic]) -> Vec<&Diagnostic> {
    diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

fn collect_const_types(expr: &Expr, leaf: &str, out: &mut Vec<Option<Ty>>) {
    if let ExprNode::Const { path } = &*expr.node
        && path.last().is_some_and(|s| s.as_str() == leaf)
    {
        out.push(expr.ty.clone());
    }
    expr.node
        .for_each_child(&mut |child| collect_const_types(child, leaf, out));
}

fn collect_mime_index_types(expr: &Expr, out: &mut Vec<Option<Ty>>) {
    if let ExprNode::Send {
        recv: Some(recv),
        method,
        ..
    } = &*expr.node
        && method.as_str() == "[]"
        && matches!(
            &*recv.node,
            ExprNode::Const { path }
                if path.iter().filter(|s| !s.as_str().is_empty()).map(|s| s.as_str()).eq(["Mime"])
        )
    {
        out.push(expr.ty.clone());
    }
    expr.node
        .for_each_child(&mut |child| collect_mime_index_types(child, out));
}

fn assert_all_type(tys: &[Option<Ty>], context: &str, min_count: usize) {
    assert!(
        tys.len() >= min_count,
        "{context}: expected at least {min_count} Mime::ALL const refs, got {}",
        tys.len()
    );
    for (i, ty) in tys.iter().enumerate() {
        match ty {
            Some(Ty::Class { id, args }) if args.is_empty() && id.0.as_str() == "Mime::AllType" => {}
            other => panic!(
                "{context}: Mime::ALL ref #{i} must type as Class(\"Mime::AllType\"), got {other:?}"
            ),
        }
    }
}

fn assert_nullable_mime_type(tys: &[Option<Ty>], context: &str, min_count: usize) {
    assert!(
        tys.len() >= min_count,
        "{context}: expected at least {min_count} Mime[...] sends, got {}",
        tys.len()
    );
    for (i, ty) in tys.iter().enumerate() {
        let ok = matches!(
            ty,
            Some(Ty::Union { variants })
                if variants.len() == 2
                    && variants.iter().any(|v| matches!(v, Ty::Nil))
                    && variants.iter().any(|v| matches!(v, Ty::Class { id, args } if args.is_empty() && id.0.as_str() == "Mime::Type"))
        );
        assert!(
            ok,
            "{context}: Mime[...] send #{i} must type as Mime::Type?, got {ty:?}"
        );
    }
}

const FIVE_CONTEXTS_APP: &[(&str, &str)] = &[
    (
        "db/schema.rb",
        r#"ActiveRecord::Schema.define do
  create_table "articles", force: :cascade do |t|
    t.string "title", null: false
  end
end
"#,
    ),
    (
        "config/routes.rb",
        r#"Rails.application.routes.draw do
  resources :probes, only: [:index]
  direct :mime_probe do |ext|
    "/#{Mime[ext]}?all=#{Mime::ALL.to_s}&root=#{::Mime::ALL.html?}"
  end
end
"#,
    ),
    (
        "app/models/article.rb",
        r#"class Article < ApplicationRecord
  def self.mime_checks
    a = Mime[:json]
    b = Mime["json"]
    c = ::Mime[:json]
    d = Mime[:unknown]
    e = Mime[nil]
    f = Mime[a]
    g = Mime[Mime::ALL]
    [
      a, b, c, d, e, f, g,
      Mime::ALL.html?,
      Mime::ALL.all?,
      Mime::ALL.json?,
      Mime::ALL.to_s,
      Mime::ALL.to_str,
      Mime::ALL.symbol,
      Mime::ALL.to_sym,
      Mime::ALL.ref,
      ::Mime::ALL.all?,
      Mime::ALL == "*/*",
      Mime[:html]&.all?,
      Mime::Type.lookup("*/*").all?,
    ]
  end
end
"#,
    ),
    (
        "app/helpers/probes_helper.rb",
        r##"module ProbesHelper
  def probe_mime_summary
    "#{Mime[:json].to_s}|#{Mime::ALL.to_s}|#{::Mime::ALL.html?}|#{Mime[Mime::ALL].to_s}"
  end
end
"##,
    ),
    (
        "app/controllers/application_controller.rb",
        "class ApplicationController < ActionController::Base\nend\n",
    ),
    (
        "app/controllers/probes_controller.rb",
        r#"class ProbesController < ApplicationController
  def index
    @allowed = request.get? && (request.format.html? || request.format == Mime::ALL)
    @same = Mime::ALL == request.format
    @root = ::Mime::ALL.all?
    @ct = Mime[:json].to_s
    @pass = Mime[Mime::ALL]
    if params[:raw] == "1"
      render plain: "ok", content_type: Mime[:json].to_s
    end
  end
end
"#,
    ),
    (
        "app/views/probes/index.html.erb",
        "<%= Mime::ALL.html? %> <%= ::Mime::ALL.all? %> <%= request.format == Mime::ALL %> <%= Mime[:json].to_s %> <%= ::Mime[:html]&.all? %>\n",
    ),
];

#[test]
fn mime_index_and_all_type_cleanly_across_all_five_contexts() {
    let (app, diags) = analyze_only(FIVE_CONTEXTS_APP);
    let errs = errors(&diags);
    assert!(errs.is_empty(), "unexpected analysis errors: {errs:#?}");

    // 1. Controller
    let ctrl = app
        .controllers
        .iter()
        .find(|c| c.name.0.as_str() == "ProbesController")
        .expect("ProbesController");
    let index = ctrl
        .actions()
        .find(|a| a.name.as_str() == "index")
        .expect("index action");
    let mut all_tys = Vec::new();
    let mut idx_tys = Vec::new();
    collect_const_types(&index.body, "ALL", &mut all_tys);
    collect_mime_index_types(&index.body, &mut idx_tys);
    assert_all_type(&all_tys, "controller", 4);
    assert_nullable_mime_type(&idx_tys, "controller", 3);

    // 2. Model
    let model = app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == "Article")
        .expect("Article");
    let mime_checks = model
        .methods()
        .find(|m| m.name.as_str() == "mime_checks")
        .expect("mime_checks");
    all_tys.clear();
    idx_tys.clear();
    collect_const_types(&mime_checks.body, "ALL", &mut all_tys);
    collect_mime_index_types(&mime_checks.body, &mut idx_tys);
    assert_all_type(&all_tys, "model", 10);
    assert_nullable_mime_type(&idx_tys, "model", 8);

    // 3. Helper
    let helper = app
        .library_classes
        .iter()
        .find(|h| h.name.0.as_str() == "ProbesHelper")
        .expect("ProbesHelper");
    let summary = helper
        .methods()
        .find(|m| m.name.as_str() == "probe_mime_summary")
        .expect("probe_mime_summary");
    all_tys.clear();
    idx_tys.clear();
    collect_const_types(&summary.body, "ALL", &mut all_tys);
    collect_mime_index_types(&summary.body, &mut idx_tys);
    assert_all_type(&all_tys, "helper", 3);
    assert_nullable_mime_type(&idx_tys, "helper", 2);

    // 4. `direct` route helper
    let direct = app
        .routes
        .direct_helpers
        .iter()
        .find(|d| d.name.as_str() == "mime_probe")
        .expect("mime_probe direct helper");
    all_tys.clear();
    idx_tys.clear();
    collect_const_types(&direct.body, "ALL", &mut all_tys);
    collect_mime_index_types(&direct.body, &mut idx_tys);
    assert_all_type(&all_tys, "direct route helper", 2);
    assert_nullable_mime_type(&idx_tys, "direct route helper", 1);

    // 5. `.erb` view
    let view = app
        .views
        .iter()
        .find(|v| v.name.as_str() == "probes/index")
        .expect("probes/index view");
    all_tys.clear();
    idx_tys.clear();
    collect_const_types(&view.body, "ALL", &mut all_tys);
    collect_mime_index_types(&view.body, &mut idx_tys);
    assert_all_type(&all_tys, "erb view", 3);
    assert_nullable_mime_type(&idx_tys, "erb view", 2);
}

#[test]
fn unmodeled_mime_methods_and_constants_remain_honest_errors() {
    for (label, expr, expected_code, expected_needle) in [
        ("Mime.fetch", "Mime.fetch(:json)", "send_dispatch_failed", "fetch"),
        (
            "Mime::AllType.instance",
            "Mime::AllType.instance",
            "send_dispatch_failed",
            "instance",
        ),
        ("Mime::SET", "Mime::SET", "unsupported", "Mime::SET"),
    ] {
        let controller = format!(
            "class ProbesController < ActionController::Base\n  def index\n    {expr}\n  end\nend\n"
        );
        let (_, diags) = analyze_only(&[
            ("config/routes.rb", "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n"),
            ("app/controllers/probes_controller.rb", &controller),
        ]);
        let errs = errors(&diags);
        assert!(
            errs.iter()
                .any(|d| d.code() == expected_code && d.message.contains(expected_needle)),
            "{label}: expected error `{expected_code}` containing `{expected_needle}`, got: {errs:#?}"
        );
    }
}

#[test]
fn app_defined_mime_all_shadows_runtime_constant_in_ruby_and_erb() {
    let entries = &[
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
        ),
        (
            "app/models/mime.rb",
            "module Mime\n  ALL = \"custom\"\nend\n",
        ),
        (
            "app/controllers/probes_controller.rb",
            "class ProbesController < ActionController::Base\n  def index\n    @label = Mime::ALL.upcase\n  end\nend\n",
        ),
        (
            "app/views/probes/index.html.erb",
            "<%= Mime::ALL.upcase %>\n",
        ),
    ];

    let (app, diags) = analyze_only(entries);
    let errs = errors(&diags);
    assert!(errs.is_empty(), "app-defined Mime::ALL should not error: {errs:#?}");

    let ctrl = app
        .controllers
        .iter()
        .find(|c| c.name.0.as_str() == "ProbesController")
        .expect("ProbesController");
    let index = ctrl
        .actions()
        .find(|a| a.name.as_str() == "index")
        .expect("index action");
    let mut rb_tys = Vec::new();
    collect_const_types(&index.body, "ALL", &mut rb_tys);
    assert_eq!(rb_tys, vec![Some(Ty::Str)], "controller Mime::ALL must resolve to app's String");

    let view = app
        .views
        .iter()
        .find(|v| v.name.as_str() == "probes/index")
        .expect("probes/index view");
    let mut erb_tys = Vec::new();
    collect_const_types(&view.body, "ALL", &mut erb_tys);
    assert_eq!(erb_tys, vec![Some(Ty::Str)], "erb Mime::ALL must resolve to app's String");

    // Re-typing a lowered view (second pass without `typed_constants`) must
    // preserve the app's `Ty::Str` rather than overwriting it with `Mime::AllType`.
    let (lowered_app, lowered_diags) = analyze_and_lower(entries);
    let lowered_errs = errors(&lowered_diags);
    assert!(
        lowered_errs.is_empty(),
        "lowered app-defined Mime::ALL should not error: {lowered_errs:#?}"
    );
    let lowered_view = lowered_app
        .views
        .iter()
        .find(|v| v.name.as_str() == "probes/index")
        .expect("lowered probes/index view");
    let mut lowered_erb_tys = Vec::new();
    collect_const_types(&lowered_view.body, "ALL", &mut lowered_erb_tys);
    assert_eq!(
        lowered_erb_tys,
        vec![Some(Ty::Str)],
        "lowered view body Mime::ALL must stay app's String"
    );
    let lowered_view_class =
        roundhouse::lower::view_to_library::lower_view_to_library_class(lowered_view, &lowered_app);
    let lowered_index = lowered_view_class
        .methods()
        .find(|m| m.name.as_str() == "index")
        .expect("lowered Views::Probes.index");
    let mut retyped_tys = Vec::new();
    collect_const_types(&lowered_index.body, "ALL", &mut retyped_tys);
    assert_eq!(
        retyped_tys,
        vec![Some(Ty::Str)],
        "second-pass view_to_library Mime::ALL must keep app's String"
    );
}

#[test]
fn strict_targets_refuse_mime_index_and_all_in_controllers_and_erb_views() {
    let cases: &[(&str, &[(&str, &str)], &str)] = &[
        (
            "controller Mime[:json]",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
                ),
                (
                    "app/controllers/probes_controller.rb",
                    "class ProbesController < ActionController::Base\n  def index\n    render plain: \"ok\", content_type: Mime[:json].to_s\n  end\nend\n",
                ),
            ],
            "Mime is not available",
        ),
        (
            "controller Mime::ALL",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
                ),
                (
                    "app/controllers/probes_controller.rb",
                    "class ProbesController < ActionController::Base\n  def index\n    render plain: (request.format == Mime::ALL).to_s\n  end\nend\n",
                ),
            ],
            "Mime::AllType is not available",
        ),
        (
            "erb view <%= Mime::ALL.html? %>",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
                ),
                (
                    "app/controllers/probes_controller.rb",
                    "class ProbesController < ActionController::Base\n  def index\n  end\nend\n",
                ),
                (
                    "app/views/probes/index.html.erb",
                    "<%= Mime::ALL.html? %>\n",
                ),
            ],
            "Mime::AllType is not available",
        ),
        (
            "erb view <%= request.format == Mime::ALL %>",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
                ),
                (
                    "app/controllers/probes_controller.rb",
                    "class ProbesController < ActionController::Base\n  def index\n  end\nend\n",
                ),
                (
                    "app/views/probes/index.html.erb",
                    "<%= request.format == Mime::ALL %>\n",
                ),
            ],
            "Mime::AllType is not available",
        ),
        (
            "erb view <%= Mime[:json].to_s %>",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  resources :probes, only: [:index]\nend\n",
                ),
                (
                    "app/controllers/probes_controller.rb",
                    "class ProbesController < ActionController::Base\n  def index\n  end\nend\n",
                ),
                (
                    "app/views/probes/index.html.erb",
                    "<%= Mime[:json].to_s %>\n",
                ),
            ],
            "Mime is not available",
        ),
        (
            "direct route helper Mime::ALL",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  direct :mime_all do\n    \"/#{Mime::ALL.to_s}\"\n  end\nend\n",
                ),
            ],
            "Mime::AllType is not available",
        ),
    ];

    for (label, entries, expected_msg) in cases {
        let (app, analysis_diags) = analyze_and_lower(entries);
        let analysis_errs = errors(&analysis_diags);
        assert!(
            analysis_errs.is_empty(),
            "{label}: unexpected analysis errors: {analysis_errs:#?}"
        );
        for target in [BuildTarget::Go, BuildTarget::Rust] {
            let (_, emit_diags) = roundhouse::emit::diagnostics::scope(|| {
                target_files(&app, Path::new("."), target)
            });
            let bundled: Vec<_> = emit_diags
                .iter()
                .filter(|d| {
                    d.severity == Severity::Error
                        && matches!(
                            &d.kind,
                            DiagnosticKind::Unsupported { construct, .. }
                                if construct.as_str() == "bundled_constant"
                        )
                        && d.message.contains(expected_msg)
                })
                .collect();
            assert!(
                !bundled.is_empty(),
                "{label} on {target:?}: expected bundled_constant containing `{expected_msg}`, got emit_diags={emit_diags:#?}"
            );
            for gap in &bundled {
                assert!(
                    !gap.span.is_synthetic(),
                    "{label} on {target:?}: bundled_constant gap should carry a real source span: {gap:?}"
                );
            }
        }
    }
}

#[test]
fn spinel_target_emits_mime_index_and_all_cleanly() {
    let (app, analysis_diags) = analyze_and_lower(FIVE_CONTEXTS_APP);
    let analysis_errs = errors(&analysis_diags);
    assert!(
        analysis_errs.is_empty(),
        "unexpected analysis errors: {analysis_errs:#?}"
    );
    let (files, emit_diags) = roundhouse::emit::diagnostics::scope(|| {
        target_files(&app, Path::new("."), BuildTarget::Spinel)
    });
    let files = files.expect("spinel target_files");
    let emit_errs = errors(&emit_diags);
    assert!(emit_errs.is_empty(), "unexpected spinel emit errors: {emit_errs:#?}");
    assert!(
        files
            .iter()
            .any(|(path, _)| path.ends_with("runtime/mime.rb")),
        "spinel output must ship runtime/mime.rb"
    );
}
