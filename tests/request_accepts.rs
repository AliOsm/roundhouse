//! Analysis, route-constraint typing, strict-target refusal, and Spinel emit
//! tests for `ActionDispatch::Request#accepts` and `Mime::Type.parse`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

fn collect_send_types(expr: &Expr, method_name: &str, out: &mut Vec<Option<Ty>>) {
    if let ExprNode::Send { method, .. } = &*expr.node
        && method.as_str() == method_name
    {
        out.push(expr.ty.clone());
    }
    expr.node
        .for_each_child(&mut |child| collect_send_types(child, method_name, out));
}

fn is_mime_type(ty: &Ty) -> bool {
    matches!(ty, Ty::Class { id, args } if args.is_empty() && id.0.as_str() == "Mime::Type")
}

fn is_nullable_mime_type(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Union { variants }
            if variants.len() == 2
                && variants.iter().any(|v| matches!(v, Ty::Nil))
                && variants.iter().any(is_mime_type)
    )
}

const REQUEST_ACCEPTS_APP: &[(&str, &str)] = &[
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
  get "docs", to: "docs#index",
    constraints: ->(request) { %w[text/html application/xhtml+xml */*].include?(request.accepts.first.to_s) }
  get "parsed", to: "docs#parsed"
end
"#,
    ),
    (
        "app/controllers/application_controller.rb",
        "class ApplicationController < ActionController::Base\nend\n",
    ),
    (
        "app/controllers/docs_controller.rb",
        r##"class DocsController < ApplicationController
  def index
    list = request.accepts
    first_mime = list.first
    render plain: first_mime.to_s
  end

  def parsed
    a = Mime::Type.parse("text/html, application/json;q=0.5")
    b = ::Mime::Type.parse("text/plain")
    render plain: "#{a.first.to_s}|#{b.first.to_s}"
  end
end
"##,
    ),
];

#[test]
fn route_constraint_with_request_accepts_and_mime_parse_analyze_cleanly() {
    let (app, diags) = analyze_and_lower(REQUEST_ACCEPTS_APP);
    let errs = errors(&diags);
    assert!(errs.is_empty(), "unexpected analysis/lowering errors: {errs:#?}");

    // Verify route guard class analyzed with zero errors and typed `request.accepts`.
    let guard_class = app
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == roundhouse::lower::route_guards::GUARD_CLASS)
        .expect("route guard class should be lowered");
    let mut guard_accepts_tys = Vec::new();
    for m in guard_class.methods() {
        collect_send_types(&m.body, "accepts", &mut guard_accepts_tys);
    }
    assert!(
        !guard_accepts_tys.is_empty(),
        "expected `request.accepts` inside lowered route guard"
    );
    for ty in &guard_accepts_tys {
        assert!(
            matches!(ty, Some(Ty::Array { elem }) if is_nullable_mime_type(elem)),
            "route guard request.accepts must type as Array[Mime::Type?], got {ty:?}"
        );
    }

    // Verify controller `request.accepts` -> `Array[Mime::Type?]` and
    // `Mime::Type.parse` -> `Array[Mime::Type]`.
    let (raw_app, raw_diags) = analyze_only(REQUEST_ACCEPTS_APP);
    let raw_errs = errors(&raw_diags);
    assert!(raw_errs.is_empty(), "unexpected raw analysis errors: {raw_errs:#?}");

    let ctrl = raw_app
        .controllers
        .iter()
        .find(|c| c.name.0.as_str() == "DocsController")
        .expect("DocsController");

    let index = ctrl
        .actions()
        .find(|a| a.name.as_str() == "index")
        .expect("index action");
    let mut accepts_tys = Vec::new();
    collect_send_types(&index.body, "accepts", &mut accepts_tys);
    assert_eq!(accepts_tys.len(), 1);
    assert!(
        matches!(&accepts_tys[0], Some(Ty::Array { elem }) if is_nullable_mime_type(elem)),
        "controller request.accepts must type as Array[Mime::Type?], got {:?}",
        accepts_tys[0]
    );

    let parsed = ctrl
        .actions()
        .find(|a| a.name.as_str() == "parsed")
        .expect("parsed action");
    let mut parse_tys = Vec::new();
    collect_send_types(&parsed.body, "parse", &mut parse_tys);
    assert_eq!(parse_tys.len(), 2);
    for (i, ty) in parse_tys.iter().enumerate() {
        assert!(
            matches!(ty, Some(Ty::Array { elem }) if is_mime_type(elem)),
            "Mime::Type.parse call #{i} must type as Array[Mime::Type], got {ty:?}"
        );
    }
}

#[test]
fn strict_targets_refuse_request_accepts_and_mime_type_parse() {
    let cases: &[(&str, &[(&str, &str)], &str, &str)] = &[
        (
            "controller request.accepts",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  get \"docs\", to: \"docs#index\"\nend\n",
                ),
                (
                    "app/controllers/docs_controller.rb",
                    "class DocsController < ActionController::Base\n  def index\n    render plain: request.accepts.first.to_s\n  end\nend\n",
                ),
            ],
            "ActionDispatch::Request reader",
            "only the Ruby targets implement it",
        ),
        (
            "controller Mime::Type.parse",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  get \"docs\", to: \"docs#index\"\nend\n",
                ),
                (
                    "app/controllers/docs_controller.rb",
                    "class DocsController < ActionController::Base\n  def index\n    render plain: Mime::Type.parse(\"text/html\").first.to_s\n  end\nend\n",
                ),
            ],
            "bundled_method",
            "Mime::Type.parse is only available on the ruby family and spinel",
        ),
        (
            "controller ::Mime::Type.parse",
            &[
                (
                    "config/routes.rb",
                    "Rails.application.routes.draw do\n  get \"docs\", to: \"docs#index\"\nend\n",
                ),
                (
                    "app/controllers/docs_controller.rb",
                    "class DocsController < ActionController::Base\n  def index\n    render plain: ::Mime::Type.parse(\"text/html\").first.to_s\n  end\nend\n",
                ),
            ],
            "bundled_method",
            "Mime::Type.parse is only available on the ruby family and spinel",
        ),
    ];

    for (label, entries, expected_construct, expected_msg) in cases {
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
            let matched: Vec<_> = emit_diags
                .iter()
                .filter(|d| {
                    d.severity == Severity::Error
                        && matches!(
                            &d.kind,
                            DiagnosticKind::Unsupported { construct, .. }
                                if construct.as_str() == *expected_construct
                        )
                        && d.message.contains(expected_msg)
                })
                .collect();
            assert!(
                !matched.is_empty(),
                "{label} on {target:?}: expected {expected_construct} containing `{expected_msg}`, got emit_diags={emit_diags:#?}"
            );
            for gap in &matched {
                assert!(
                    !gap.span.is_synthetic(),
                    "{label} on {target:?}: expected real source span: {gap:?}"
                );
            }
        }
    }
}

#[test]
fn spinel_target_emits_request_accepts_and_mime_parse_cleanly() {
    let (app, analysis_diags) = analyze_and_lower(REQUEST_ACCEPTS_APP);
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

    for required in [
        "runtime/mime.rb",
        "runtime/mime.rbs",
        "runtime/action_dispatch_request_reads.rb",
        "runtime/action_dispatch_request_reads.rbs",
        "config/routes.rb",
        "main.rb",
    ] {
        assert!(
            files.iter().any(|(path, _)| path == required),
            "spinel output must ship {required}"
        );
    }

    for path in [
        "runtime/mime.rb",
        "runtime/action_dispatch_request_reads.rb",
        "config/routes.rb",
        "main.rb",
        "app/controllers/docs_controller.rb",
    ] {
        let (_, source) = files
            .iter()
            .find(|(p, _)| p == path)
            .unwrap_or_else(|| panic!("expected emitted file {path}"));
        let mut child = Command::new("ruby")
            .args(["-c", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ruby -c");
        {
            use std::io::Write;
            child
                .stdin
                .as_mut()
                .expect("stdin")
                .write_all(source.as_bytes())
                .expect("write source");
        }
        let out = child.wait_with_output().expect("wait ruby -c");
        assert!(
            out.status.success(),
            "ruby -c failed on emitted {path}:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
