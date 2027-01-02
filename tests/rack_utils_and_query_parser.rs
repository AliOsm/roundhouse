//! Tests for `Rack::Utils` registry/port (`status_code`, `escape`, `unescape`,
//! `parse_query`, `parse_nested_query`, `build_query`, `secure_compare`) and
//! `Rack::QueryParser` error hierarchy, explicit refusals, and target gating.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/rack_utils_port.rs"]
mod rack_utils_port;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use roundhouse::analyze::{diagnose, Analyzer};
use roundhouse::diagnostic::{DiagnosticKind, Severity};
use roundhouse::project::{target_files, BuildTarget};

fn app_from_files(files: &[(&str, &str)]) -> roundhouse::App {
    let tree: HashMap<PathBuf, Vec<u8>> = files
        .iter()
        .map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec()))
        .collect();
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest tree");
    Analyzer::new(&app).analyze(&mut app);
    app
}

fn error_messages(app: &roundhouse::App) -> Vec<String> {
    let mut msgs: Vec<String> = app
        .routes
        .diagnostics
        .iter()
        .chain(diagnose(app).iter())
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message.clone())
        .collect();
    msgs.sort();
    msgs
}

#[test]
fn rack_utils_methods_and_query_parser_errors_analyze_with_zero_errors() {
    let app = app_from_files(&[
        (
            "config/routes.rb",
            "Rails.application.routes.draw { get '/probe', to: 'probe#show' }\n",
        ),
        (
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        ),
        (
            "app/services/rack_probe.rb",
            r#"
class RackProbe
  def self.all_methods(header, qs, a, b)
    code = Rack::Utils.status_code(:not_found) + Rack::Utils.status_code("200")
    qvs = Rack::Utils.q_values(header)
    enc = Rack::Utils.select_best_encoding(%w[gzip identity], qvs)
    path = Rack::Utils.unescape_path("/a%20b")
    html = Rack::Utils.escape_html("<b>")
    esc = Rack::Utils.escape("a b")
    unesc = Rack::Utils.unescape(esc)
    flat = Rack::Utils.parse_query(qs)
    nested = Rack::Utils.parse_nested_query(qs)
    built = Rack::Utils.build_query({ "a" => "1" })
    eq = Rack::Utils.secure_compare(a, b)
    [code, enc, path, html, esc, unesc, flat, nested, built, eq]
  end

  def self.rescue_all(qs)
    begin
      Rack::Utils.parse_nested_query(qs)
    rescue Rack::QueryParser::ParameterTypeError => e
      e.message
    rescue Rack::QueryParser::InvalidParameterError => e
      e.message
    rescue Rack::QueryParser::QueryLimitError => e
      e.message
    rescue Rack::QueryParser::ParamsTooDeepError => e
      e.message
    rescue Rack::Utils::ParameterTypeError => e
      e.message
    rescue Rack::Utils::InvalidParameterError => e
      e.message
    rescue Rack::Utils::ParamsTooDeepError => e
      e.message
    rescue Rack::BadRequest => e
      if e.is_a?(Rack::Utils::InvalidParameterError)
        e.message
      elsif e.is_a?(Rack::QueryParser::ParameterTypeError)
        e.message
      else
        e.message
      end
    end
  end

  def self.metadata(value)
    [
      Rack::QueryParser.name,
      Rack::QueryParser.to_s,
      Rack::QueryParser == Rack::QueryParser,
      Rack::QueryParser === value,
    ]
  end
end
"#,
        ),
        (
            "app/controllers/probe_controller.rb",
            r#"
class ProbeController < ApplicationController
  def show
    _a = RackProbe.all_methods("gzip", "a=1", "x", "x")
    _b = RackProbe.rescue_all("a=1")
    _c = RackProbe.metadata(nil)
    head :ok
  end
end
"#,
        ),
    ]);

    assert_eq!(
        error_messages(&app),
        Vec::<String>::new(),
        "expected Rack::Utils calls, Rack::QueryParser::* / Rack::Utils::* rescues, and is_a? narrowing to analyze with zero errors"
    );
}

#[test]
fn rack_query_parser_construction_methods_and_subclassing_are_refused() {
    let cases = [
        (
            "direct new",
            "class BadNew\n  def self.call\n    Rack::QueryParser.new(Hash, 32)\n  end\nend\n",
        ),
        (
            "direct make_default",
            "class BadMakeDefault\n  def self.call\n    Rack::QueryParser.make_default(32)\n  end\nend\n",
        ),
        (
            "aliased new",
            "class BadAliasedNew\n  def self.call\n    k = Rack::QueryParser\n    k.new(Hash, 32)\n  end\nend\n",
        ),
        (
            "constant alias new",
            "class BadConstAliasNew\n  QP = Rack::QueryParser\n  def self.call\n    QP.new(Hash, 32)\n  end\nend\n",
        ),
        (
            "subclass",
            "class CustomParser < Rack::QueryParser\n  def parse_query(qs)\n    {}\n  end\nend\n",
        ),
    ];

    for (label, source) in cases {
        let app = app_from_files(&[
            ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
            ("app/services/bad.rb", source),
        ]);
        let errors = error_messages(&app);
        assert!(
            errors.iter().any(|e| e.contains("Rack::QueryParser")),
            "{label}: expected analyze-time refusal mentioning Rack::QueryParser, got {errors:?}"
        );
    }

    // Also verify aliased `.new` fails in a controller action (exercises `send.rs` too).
    let ctrl_app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw { get '/bad', to: 'bad#show' }\n"),
        (
            "app/controllers/bad_controller.rb",
            "class BadController < ActionController::Base\n  def show\n    k = Rack::QueryParser\n    k.new(Hash, 32)\n  end\nend\n",
        ),
    ]);
    let ctrl_errors = error_messages(&ctrl_app);
    assert!(
        ctrl_errors.iter().any(|e| e.contains("Rack::QueryParser")),
        "expected controller aliased Rack::QueryParser.new refusal mentioning Rack::QueryParser, got {ctrl_errors:?}"
    );
}

#[test]
fn rack_query_parser_and_utils_errors_are_gated_by_target() {
    let mut app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        (
            "app/controllers/probes_controller.rb",
            r#"
class ProbesController < ActionController::Base
  def index
    [
      Rack::QueryParser,
      Rack::QueryParser::ParameterTypeError,
      Rack::QueryParser::InvalidParameterError,
      Rack::QueryParser::QueryLimitError,
      Rack::QueryParser::ParamsTooDeepError,
      Rack::Utils::ParameterTypeError,
      Rack::Utils::InvalidParameterError,
      Rack::Utils::ParamsTooDeepError,
    ]
  end
end
"#,
        ),
    ]);
    assert_eq!(error_messages(&app), Vec::<String>::new());
    roundhouse::session::analyze_and_lower(&mut app);

    let expected_constants = [
        "Rack::QueryParser",
        "Rack::QueryParser::ParameterTypeError",
        "Rack::QueryParser::InvalidParameterError",
        "Rack::QueryParser::QueryLimitError",
        "Rack::QueryParser::ParamsTooDeepError",
        "Rack::Utils::ParameterTypeError",
        "Rack::Utils::InvalidParameterError",
        "Rack::Utils::ParamsTooDeepError",
    ];

    for target in [BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        files.expect("target files");
        let gaps: Vec<_> = diags
            .iter()
            .filter(|d| {
                matches!(
                    &d.kind,
                    DiagnosticKind::Unsupported { construct, .. }
                        if construct.as_str() == "bundled_constant"
                )
            })
            .collect();
        assert!(
            gaps.is_empty(),
            "{target:?}: did not expect bundled_constant refusals, got {gaps:#?}"
        );
    }

    for target in [BuildTarget::Go, BuildTarget::Rust] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        files.expect("target files");
        let gaps: Vec<_> = diags
            .iter()
            .filter(|d| {
                d.severity == Severity::Error
                    && matches!(
                        &d.kind,
                        DiagnosticKind::Unsupported { construct, .. }
                            if construct.as_str() == "bundled_constant"
                    )
            })
            .collect();
        assert_eq!(
            gaps.len(),
            expected_constants.len(),
            "{target:?}: expected {} bundled_constant errors, got {gaps:#?}",
            expected_constants.len()
        );
        for name in expected_constants {
            assert!(
                gaps.iter().any(|d| d.message.contains(&format!("{name} is not available"))),
                "{target:?}: missing bundled_constant refusal for {name}: {gaps:#?}"
            );
        }
    }
}

#[test]
fn rack_utils_rbs_parses_cleanly() {
    let rbs = std::fs::read_to_string("runtime/ruby/rack_utils.rbs").expect("read rack_utils.rbs");
    ruby_rbs::node::parse(&rbs).expect("rack_utils.rbs must parse as valid RBS");
}

#[test]
fn emitted_spinel_tree_executes_rack_utils_port_cleanly() {
    let ov = emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/models/rack_utils_probe.rb", rack_utils_port::PROBE_SOURCE);

    let (emitted, errors) = ov.emit(BuildTarget::Spinel);
    assert!(
        errors.is_empty(),
        "expected Spinel emit of RackUtilsProbe with zero errors, got:\n{}",
        errors.join("\n")
    );

    let rack_utils = std::fs::read_to_string(emitted.join("runtime/rack_utils.rb"))
        .expect("read emitted Spinel runtime/rack_utils.rb");
    assert!(
        rack_utils.contains("class QueryParser"),
        "expected Spinel runtime/rack_utils.rb to carry the shared port, not a gem require"
    );
    assert!(
        !rack_utils.lines().any(|line| line.trim() == "require \"rack/utils\""),
        "Spinel runtime/rack_utils.rb must not require the rack gem"
    );

    // Execute the emitted Spinel port + probe under CRuby with ActionController::Base loaded
    // (C2: verifies the emitted Spinel runtime closure and binary-vs-UTF-8 checks locally).
    let script = format!(
        "require_relative \"runtime/action_controller/base\"\n\
         require_relative \"app/models/rack_utils_probe\"\n\
         {}\n\
         puts \"SPINEL_PORT_OK\"\n",
        rack_utils_port::ASSERTIONS
    );
    let output = Command::new("ruby")
        .arg("-e")
        .arg(&script)
        .current_dir(&emitted)
        .output()
        .expect("run emitted Spinel port under CRuby");
    assert!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("SPINEL_PORT_OK"),
        "emitted Spinel Rack::Utils port failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
