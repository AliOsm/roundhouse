//! Tests for `ActiveSupport::Duration.parse` and
//! `ActiveSupport::Duration::ISO8601Parser::ParsingError`: live Rails 8.1.4.1
//! byte-for-byte parity on emitted CRuby and Spinel runtimes, RBS parsing,
//! analyzer typing and contract refusals across models/controllers/services,
//! `ISO8601Parser` misuse refusal and app-defined exemption, standalone
//! require-graph anchoring, and strict-target gating.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use roundhouse::analyze::{diagnose, Analyzer};
use roundhouse::diagnostic::{DiagnosticKind, Severity};
use roundhouse::project::{target_files, BuildTarget};
use roundhouse::ty::Ty;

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

const SHARED_PARITY_SCRIPT: &str = r##"
valid = [
  "PT1H30M45S", "P1Y2M3DT4H5M6S", "P2W", "P1WT1H", "-P1DT2H", "+PT10S",
  "P-1DT-2H", "-P-1DT2H", "PT1.5S", "PT1,5S", "P1.5Y", "PT1.5H0S",
  "PT1.0H2S", "PT1H2H", "PT1.5H2H30M", "P0D", "P0Y0M", "P0Y1D", "PT1H0M",
  "P1DT-24H", "P1D2Y", "PT0.0S", "-PT0.0S", "P0W", "PT1.0H", "PT1H"
]
valid.each do |s|
  d = ActiveSupport::Duration.parse(s)
  parts_pairs = d.respond_to?(:parts) ? [d.parts.keys, d.parts.values] : [d.units, d.counts]
  puts [s, d.value.class.name, d.value, d.to_i, d.inspect, parts_pairs].inspect
end

invalid = [
  "", "+", "-", "P", "PT", "P1DT", "P1WT", "P1Y1W", "P1W0D", "P1DT2HT3S",
  " PT1H", "PT1H ", "PT1H\n", "PT1Hfoo", "P1D\0", "PT1.5H2M", "PT1.5H1.5S",
  "P1.5Y1.0M", "P1.-5D", "PT.5S", "PT5.S", "PT+1S", "++PT1S", "--PT1S",
  "P1D\xFF".b, "P1D\xFF".b.dup.force_encoding("UTF-8"), nil, true, false, 123, :PT1H
]
invalid.each do |s|
  begin
    ActiveSupport::Duration.parse(s)
    puts ["UNEXPECTED_OK", s].inspect
  rescue Exception => e
    puts [s, e.class.name, e.message].inspect
  end
end
"##;

const CRUBY_ONLY_PARITY_SCRIPT: &str = r##"
class LikeStr
  def to_str
    "PT2M"
  end
end

[
  LikeStr.new,
  "PT1S".encode("UTF-16LE"),
  "".encode("UTF-16LE"),
  "\x00".dup.force_encoding(Encoding::UTF_16LE)
].each do |v|
  begin
    d = ActiveSupport::Duration.parse(v)
    puts ["OK", d.value.class.name, d.value, d.to_i, d.inspect, d.parts.keys, d.parts.values].inspect
  rescue Exception => e
    puts ["ERR", e.class.name, e.message].inspect
  end
end
"##;

#[test]
fn duration_parse_matches_rails_byte_for_byte_on_emitted_ruby_and_spinel_runtimes() {
    let rails = Command::new("ruby")
        .args(["-ractive_support/all", "-e", SHARED_PARITY_SCRIPT])
        .output()
        .expect("run Rails Duration.parse parity script");
    assert!(
        rails.status.success(),
        "Rails parity script failed:\n{}",
        String::from_utf8_lossy(&rails.stderr)
    );

    let minimal = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
            .write(
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\nend\n",
            )
    };

    let (ruby_tree, ruby_errors) = minimal().emit(BuildTarget::Ruby);
    assert!(ruby_errors.is_empty(), "Ruby emit errors: {ruby_errors:?}");
    let ruby_out = Command::new("ruby")
        .args([
            "-I.",
            "-rruntime/active_support_ext",
            "-rruntime/active_support_duration_iso8601",
            "-e",
            SHARED_PARITY_SCRIPT,
        ])
        .current_dir(&ruby_tree)
        .output()
        .expect("run emitted CRuby runtime parity script");
    assert!(
        ruby_out.status.success(),
        "emitted CRuby runtime failed:\n{}",
        String::from_utf8_lossy(&ruby_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&ruby_out.stdout),
        String::from_utf8_lossy(&rails.stdout),
        "emitted BuildTarget::Ruby Duration.parse diverged from Rails"
    );

    let (spinel_tree, spinel_errors) = minimal().emit(BuildTarget::Spinel);
    assert!(spinel_errors.is_empty(), "Spinel emit errors: {spinel_errors:?}");
    let spinel_out = Command::new("ruby")
        .args([
            "-I.",
            "-rruntime/active_support_duration_iso8601",
            "-e",
            SHARED_PARITY_SCRIPT,
        ])
        .current_dir(&spinel_tree)
        .output()
        .expect("run emitted Spinel runtime parity script");
    assert!(
        spinel_out.status.success(),
        "emitted Spinel runtime failed:\n{}",
        String::from_utf8_lossy(&spinel_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&spinel_out.stdout),
        String::from_utf8_lossy(&rails.stdout),
        "emitted BuildTarget::Spinel Duration.parse diverged from Rails"
    );

    // CRuby-only parity checks: #to_str coercion and non-ASCII-compatible
    // encoding order/message (`UTF-16LE` empty vs invalid vs valid).
    let rails_cruby = Command::new("ruby")
        .args(["-ractive_support/all", "-e", CRUBY_ONLY_PARITY_SCRIPT])
        .output()
        .expect("run Rails CRuby-only parity script");
    assert!(
        rails_cruby.status.success(),
        "Rails CRuby-only script failed:\n{}",
        String::from_utf8_lossy(&rails_cruby.stderr)
    );
    let overlay_cruby = Command::new("ruby")
        .args([
            "-I.",
            "-rruntime/active_support_ext",
            "-rruntime/active_support_duration_iso8601",
            "-e",
            CRUBY_ONLY_PARITY_SCRIPT,
        ])
        .current_dir(&ruby_tree)
        .output()
        .expect("run emitted CRuby-only parity script");
    assert!(
        overlay_cruby.status.success(),
        "emitted CRuby-only runtime failed:\n{}",
        String::from_utf8_lossy(&overlay_cruby.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&overlay_cruby.stdout),
        String::from_utf8_lossy(&rails_cruby.stdout),
        "emitted BuildTarget::Ruby CRuby-only Duration.parse diverged from Rails"
    );
}

#[test]
fn duration_and_iso8601_rbs_files_parse_cleanly() {
    for path in [
        "runtime/spinel/active_support_duration.rbs",
        "runtime/spinel/active_support_duration_iso8601.rbs",
    ] {
        let rbs = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        ruby_rbs::node::parse(&rbs).unwrap_or_else(|e| panic!("{path} must parse as valid RBS: {e:?}"));
    }
}

#[test]
fn duration_parse_and_parsing_error_analyze_with_expected_types() {
    let app = app_from_files(&[
        (
            "config/routes.rb",
            "Rails.application.routes.draw { get '/ttl', to: 'ttls#show' }\n",
        ),
        (
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        ),
        (
            "app/services/duration_probe.rb",
            r#"
class DurationProbe
  def self.to_seconds(s)
    ActiveSupport::Duration.parse(s).to_i
  end

  def self.exact_seconds(s)
    ActiveSupport::Duration.parse(s).in_seconds
  end

  def self.rescue_message(s)
    ActiveSupport::Duration.parse(s).inspect
  rescue ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    e.message
  end

  def self.is_arg_error(s)
    ActiveSupport::Duration.parse(s)
    false
  rescue ::ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    e.is_a?(ArgumentError)
  end

  def self.next_month
    Time.utc(2020, 1, 31) + ActiveSupport::Duration.parse("P1M")
  end

  def self.parser_metadata(value)
    [
      ActiveSupport::Duration::ISO8601Parser.name,
      ActiveSupport::Duration::ISO8601Parser.to_s,
      ActiveSupport::Duration::ISO8601Parser == ActiveSupport::Duration::ISO8601Parser,
      ActiveSupport::Duration::ISO8601Parser === value,
    ]
  end
end
"#,
        ),
        (
            "app/controllers/ttls_controller.rb",
            r#"
class TtlsController < ApplicationController
  def show
    _a = DurationProbe.to_seconds("PT1H")
    _b = DurationProbe.exact_seconds("PT1.5S")
    _c = DurationProbe.rescue_message("bad")
    _d = DurationProbe.is_arg_error("bad")
    _e = DurationProbe.next_month
    _f = DurationProbe.parser_metadata(nil)
    _g = ActiveSupport::Duration.parse(params[:ttl]).to_i
    head :ok
  end
end
"#,
        ),
    ]);

    assert_eq!(error_messages(&app), Vec::<String>::new());

    let probe = app
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "DurationProbe")
        .expect("DurationProbe library class");
    let method_ty = |name: &str| {
        probe
            .methods()
            .find(|m| m.name.as_str() == name)
            .and_then(|m| m.body.ty.clone())
            .unwrap_or_else(|| panic!("missing body ty for {name}"))
    };

    assert_eq!(method_ty("to_seconds"), Ty::Int);
    assert_eq!(
        method_ty("exact_seconds"),
        Ty::Union {
            variants: vec![Ty::Int, Ty::Float].into(),
        }
    );
    assert_eq!(method_ty("rescue_message"), Ty::Str);
    assert_eq!(method_ty("is_arg_error"), Ty::Bool);
    assert_eq!(method_ty("next_month"), Ty::Time);
}

#[test]
fn invalid_duration_parse_calls_are_refused_in_models_controllers_and_services() {
    let bad_calls = [
        ("zero args", "ActiveSupport::Duration.parse()", "ActiveSupport::Duration.parse"),
        (
            "extra arg",
            r#"ActiveSupport::Duration.parse("PT1H", "extra")"#,
            "ActiveSupport::Duration.parse",
        ),
        ("integer arg", "ActiveSupport::Duration.parse(123)", "ActiveSupport::Duration.parse"),
        (
            "keyword arg",
            r#"ActiveSupport::Duration.parse(iso8601: "PT1H")"#,
            "ActiveSupport::Duration.parse",
        ),
        (
            "instance receiver (numeric builder)",
            r#"1.hour.parse("PT1H")"#,
            "ActiveSupport::Duration#parse",
        ),
        (
            "instance receiver (typed duration)",
            r#"ActiveSupport::Duration.parse("PT1H").parse("PT2H")"#,
            "ActiveSupport::Duration#parse",
        ),
    ];

    let schema = "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"items\" do |t|\n  end\nend\n";
    let app_record = "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";
    let app_ctrl = "class ApplicationController < ActionController::Base\nend\n";

    for (label, call_expr, expected_needle) in bad_calls {
        // Model body
        let model_app = app_from_files(&[
            ("db/schema.rb", schema),
            ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
            ("app/models/application_record.rb", app_record),
            (
                "app/models/item.rb",
                &format!("class Item < ApplicationRecord\n  def check\n    {call_expr}\n  end\nend\n"),
            ),
        ]);
        let model_errors = error_messages(&model_app);
        assert!(
            model_errors.iter().any(|e| e.contains(expected_needle)),
            "model/{label}: expected diagnostic containing `{expected_needle}`, got {model_errors:?}"
        );

        // Controller body
        let ctrl_app = app_from_files(&[
            ("config/routes.rb", "Rails.application.routes.draw { get '/bad', to: 'bad#show' }\n"),
            ("app/controllers/application_controller.rb", app_ctrl),
            (
                "app/controllers/bad_controller.rb",
                &format!("class BadController < ApplicationController\n  def show\n    {call_expr}\n    head :ok\n  end\nend\n"),
            ),
        ]);
        let ctrl_errors = error_messages(&ctrl_app);
        assert!(
            ctrl_errors.iter().any(|e| e.contains(expected_needle)),
            "controller/{label}: expected diagnostic containing `{expected_needle}`, got {ctrl_errors:?}"
        );

        // Library / service class body
        let service_app = app_from_files(&[
            ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
            (
                "app/services/bad_service.rb",
                &format!("class BadService\n  def self.call\n    {call_expr}\n  end\nend\n"),
            ),
        ]);
        let service_errors = error_messages(&service_app);
        assert!(
            service_errors.iter().any(|e| e.contains(expected_needle)),
            "service/{label}: expected diagnostic containing `{expected_needle}`, got {service_errors:?}"
        );
    }
}

#[test]
fn iso8601_parser_construction_methods_and_subclassing_are_refused() {
    let cases = [
        (
            "direct new",
            "class BadNew\n  def self.call\n    ActiveSupport::Duration::ISO8601Parser.new(\"PT1H\")\n  end\nend\n",
        ),
        (
            "direct new and parse!",
            "class BadParseBang\n  def self.call\n    ActiveSupport::Duration::ISO8601Parser.new(\"PT1H\").parse!\n  end\nend\n",
        ),
        (
            "aliased new",
            "class BadAliasedNew\n  def self.call\n    k = ActiveSupport::Duration::ISO8601Parser\n    k.new(\"PT1H\")\n  end\nend\n",
        ),
        (
            "constant alias new",
            "class BadConstAliasNew\n  P = ActiveSupport::Duration::ISO8601Parser\n  def self.call\n    P.new(\"PT1H\")\n  end\nend\n",
        ),
        (
            "subclass",
            "class Custom < ActiveSupport::Duration::ISO8601Parser\n  def parse!\n    {}\n  end\nend\n",
        ),
    ];

    for (label, source) in cases {
        let app = app_from_files(&[
            ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
            ("app/services/bad.rb", source),
        ]);
        let errors = error_messages(&app);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("ActiveSupport::Duration::ISO8601Parser")),
            "{label}: expected refusal mentioning ActiveSupport::Duration::ISO8601Parser, got {errors:?}"
        );
    }

    // Controller aliased `.new` refusal (exercises both `send.rs` and `diagnostics.rs`).
    let ctrl_app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw { get '/bad', to: 'bad#show' }\n"),
        (
            "app/controllers/bad_controller.rb",
            "class BadController < ActionController::Base\n  def show\n    k = ActiveSupport::Duration::ISO8601Parser\n    k.new(\"PT1H\")\n  end\nend\n",
        ),
    ]);
    let ctrl_errors = error_messages(&ctrl_app);
    assert!(
        ctrl_errors
            .iter()
            .any(|e| e.contains("ActiveSupport::Duration::ISO8601Parser")),
        "expected controller aliased ISO8601Parser.new refusal, got {ctrl_errors:?}"
    );
}

#[test]
fn app_defined_iso8601_parser_is_exempt_from_refusals() {
    let app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw { get '/ok', to: 'ok#show' }\n"),
        (
            "app/services/custom_iso8601_parser.rb",
            r#"
class ActiveSupport::Duration::ISO8601Parser
  def self.custom
    1
  end
end
"#,
        ),
        (
            "app/services/touch_parser.rb",
            r#"
class TouchParser
  def self.call
    ActiveSupport::Duration::ISO8601Parser.custom
  end
end
"#,
        ),
        (
            "app/controllers/ok_controller.rb",
            r#"
class OkController < ActionController::Base
  def show
    _n = ActiveSupport::Duration::ISO8601Parser.custom
    _inst = ActiveSupport::Duration::ISO8601Parser.new
    _t = TouchParser.call
    head :ok
  end
end
"#,
        ),
    ]);

    assert_eq!(
        error_messages(&app),
        Vec::<String>::new(),
        "app-defined ActiveSupport::Duration::ISO8601Parser must not be refused by diagnostics.rs or send.rs"
    );
}

#[test]
fn standalone_parsing_error_reference_emits_iso8601_require_relative() {
    let mut app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        (
            "app/services/rescue_only.rb",
            r#"
class RescueOnly
  def self.call(value)
    value
  rescue ActiveSupport::Duration::ISO8601Parser::ParsingError => e
    e.message
  end
end
"#,
        ),
    ]);
    assert_eq!(error_messages(&app), Vec::<String>::new());
    roundhouse::session::analyze_and_lower(&mut app);

    let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
        target_files(&app, Path::new("."), BuildTarget::Ruby)
    });
    let files = files.expect("emit Ruby target");
    assert!(
        !diags.iter().any(|d| d.severity == Severity::Error),
        "unexpected Ruby emit errors: {diags:#?}"
    );
    let emitted = files
        .iter()
        .find(|(p, _)| p == "app/models/rescue_only.rb")
        .map(|(_, body)| body.as_str())
        .expect("emitted app/models/rescue_only.rb");
    assert!(
        emitted.contains("require_relative \"../../runtime/active_support_duration_iso8601\""),
        "expected standalone ParsingError file to require runtime/active_support_duration_iso8601, got:\n{emitted}"
    );
}

#[test]
fn duration_parse_and_iso8601_constants_are_gated_by_target() {
    let mut app = app_from_files(&[
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        (
            "app/controllers/probes_controller.rb",
            r#"
class ProbesController < ActionController::Base
  def index
    _d = ActiveSupport::Duration.parse("PT1H")
    [
      ActiveSupport::Duration::ISO8601Parser,
      ActiveSupport::Duration::ISO8601Parser::ParsingError,
    ]
  end
end
"#,
        ),
    ]);
    assert_eq!(error_messages(&app), Vec::<String>::new());
    roundhouse::session::analyze_and_lower(&mut app);

    for target in [BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        let files = files.expect("target files");
        let errors: Vec<_> = diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert!(
            errors.is_empty(),
            "{target:?}: expected zero emit errors, got {errors:#?}"
        );
        if target == BuildTarget::Ruby {
            let ctrl = files
                .iter()
                .find(|(p, _)| p == "app/controllers/probes_controller.rb")
                .map(|(_, content)| content.as_str())
                .expect("emitted probes_controller.rb");
            let check = Command::new("ruby")
                .args(["-c", "-e", ctrl])
                .output()
                .expect("ruby -c on emitted controller");
            assert!(
                check.status.success(),
                "ruby -c failed on emitted controller:\n{}\n{ctrl}",
                String::from_utf8_lossy(&check.stderr)
            );
        }
    }

    for target in [BuildTarget::Rust, BuildTarget::Go] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("."), target)
        });
        files.expect("target files");
        let has_duration_refusal = diags.iter().any(|d| {
            d.severity == Severity::Error
                && matches!(
                    &d.kind,
                    DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "duration"
                )
        });
        assert!(
            has_duration_refusal,
            "{target:?}: expected `duration` refusal for ActiveSupport::Duration.parse, got {diags:#?}"
        );
        for name in [
            "ActiveSupport::Duration::ISO8601Parser",
            "ActiveSupport::Duration::ISO8601Parser::ParsingError",
        ] {
            let has_const_refusal = diags.iter().any(|d| {
                d.severity == Severity::Error
                    && matches!(
                        &d.kind,
                        DiagnosticKind::Unsupported { construct, .. }
                            if construct.as_str() == "ruby_family_runtime_constant"
                    )
                    && d.message.contains(name)
            });
            assert!(
                has_const_refusal,
                "{target:?}: expected ruby_family_runtime_constant refusal for {name}, got {diags:#?}"
            );
        }
    }
}
