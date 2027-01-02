//! Literal `Data.define` constants declared in controller bodies.
//! The Spinel twin is `tests/spinel_toolchain/controller_data_factory.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::analyze::Analyzer;
use roundhouse::diagnostic::{DiagnosticKind, Severity};
use roundhouse::dialect::ControllerBodyItem;
use roundhouse::expr::{ExprNode, LValue, RESOLVED_DATA_FACTORY};
use roundhouse::ident::{ClassId, Symbol};
use roundhouse::project::{BuildTarget, target_files};
use roundhouse::ty::Ty;

use super::controller_data_factory_contract as contract;

fn contract_app() -> roundhouse::App {
    let tree: HashMap<PathBuf, Vec<u8>> = [
        ("db/schema.rb", contract::SCHEMA),
        ("config/routes.rb", contract::ROUTES),
        ("app/controllers/application_controller.rb", contract::APPLICATION_CONTROLLER),
        ("app/controllers/search/filters_controller.rb", contract::FILTERS_CONTROLLER),
        ("app/views/search/filters/show.html.erb", contract::FILTERS_SHOW_VIEW),
        ("app/controllers/search/child_filters_controller.rb", contract::CHILD_FILTERS_CONTROLLER),
        ("app/services/filter_option_reader.rb", contract::READER_SERVICE),
    ]
    .into_iter()
    .map(|(path, source)| (PathBuf::from(path), source.as_bytes().to_vec()))
    .collect();
    roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest contract app")
}

fn single_controller_app(controller: &str, extra_files: &[(&str, &str)]) -> roundhouse::App {
    let mut tree: HashMap<PathBuf, Vec<u8>> = [
        ("db/schema.rb", contract::SCHEMA),
        ("config/routes.rb", "Rails.application.routes.draw do\n  namespace :search do\n    get \"filters\", to: \"filters#show\"\n  end\nend\n"),
        ("app/controllers/application_controller.rb", contract::APPLICATION_CONTROLLER),
        ("app/controllers/search/filters_controller.rb", controller),
    ]
    .into_iter()
    .map(|(path, source)| (PathBuf::from(path), source.as_bytes().to_vec()))
    .collect();
    for &(path, source) in extra_files {
        tree.insert(PathBuf::from(path), source.as_bytes().to_vec());
    }
    roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest controller app")
}

const RUBY_ONLY_ASSERTIONS: &str = r#"
ruby_opt = Search::FiltersController.build_option("open", "OPEN")
raise "record is mutable" unless ruby_opt.frozen? && !ruby_opt.respond_to?(:name=) && !ruby_opt.respond_to?(:id=)
raise "instance members mismatch" unless ruby_opt.members == [:id, :name]
begin
  ruby_opt.name = "mutated"
  raise "writer unexpectedly succeeded"
rescue NoMethodError
end
ruby_tag = Search::FiltersController.tag("v1")
raise "singleton Tag class mismatch" unless ruby_tag.class == Search::FiltersController.singleton_class::Tag
begin
  Search::FiltersController::Tag
  raise "singleton Tag leaked onto controller class"
rescue NameError
end
"#;

#[test]
fn controller_body_factory_registers_nested_constructor_and_readers() {
    let mut app = contract_app();
    let analyzer = Analyzer::new(&app);

    let enum_id = ClassId(Symbol::from("Search::FiltersController::EnumOption"));
    let enum_class = &analyzer.class_registry()[&enum_id];
    assert_eq!(
        enum_class.class_methods.get(&Symbol::from("new")),
        Some(&Ty::Class { id: enum_id, args: vec![].into() })
    );
    assert!(enum_class.class_methods.contains_key(&Symbol::from("members")));
    assert!(enum_class.instance_methods.contains_key(&Symbol::from("members")));
    assert!(enum_class.instance_methods.contains_key(&Symbol::from("to_h")));
    assert!(enum_class.instance_methods.contains_key(&Symbol::from("with")));
    for member in ["id", "name"] {
        assert_eq!(enum_class.instance_methods.get(&Symbol::from(member)), Some(&Ty::Untyped));
        assert!(!enum_class.instance_methods.contains_key(&Symbol::from(format!("{member}="))));
    }

    for (nested, member) in [
        ("Search::FiltersController::First", "a"),
        ("Search::FiltersController::Second", "b"),
        ("Search::FiltersController::Tag", "code"),
    ] {
        let id = ClassId(Symbol::from(nested));
        let class = &analyzer.class_registry()[&id];
        assert_eq!(
            class.class_methods.get(&Symbol::from("new")),
            Some(&Ty::Class { id, args: vec![].into() })
        );
        assert_eq!(class.instance_methods.get(&Symbol::from(member)), Some(&Ty::Untyped));
        assert!(!class.instance_methods.contains_key(&Symbol::from(format!("{member}="))));
    }

    roundhouse::session::analyze_and_lower(&mut app);
    let errors: Vec<_> = roundhouse::analyze::diagnose(&app)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn controller_body_factory_executes_after_ruby_emission() {
    let script = format!("{}\n{}", contract::ASSERTIONS, RUBY_ONLY_ASSERTIONS);
    let run = contract::overlay().run_ruby(&script);
    run.assert_passes();
    assert!(run.stdout.contains("controller Data factory contract passed"), "{}", run.stdout);
}

#[test]
fn controller_body_factory_rejects_unknown_methods() {
    let source = r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id, :name)

    def show
      EnumOption.new(id: "a", name: "b").missing_field
    end
  end
end
"#;
    let mut app = single_controller_app(source, &[]);
    roundhouse::session::analyze_and_lower(&mut app);
    let diagnostics = roundhouse::analyze::diagnose(&app);
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Error
                && matches!(&d.kind, DiagnosticKind::SendDispatchFailed { method, .. } if method.as_str() == "missing_field")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn controller_body_factory_sidecars_declare_the_same_nested_classes() {
    let mut app = contract_app();
    roundhouse::session::analyze_and_lower(&mut app);
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (files, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("not-a-fixture"), target)
        });
        assert!(
            !diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{target:?}: {diagnostics:?}"
        );
        let files = files.expect("supported target");
        let path = if target == BuildTarget::Ruby {
            "sig/app/controllers/search/filters_controller.rbs"
        } else {
            "app/controllers/search/filters_controller.rbs"
        };
        let sidecar = &files
            .iter()
            .find(|(name, _)| name == path)
            .unwrap_or_else(|| panic!("missing sidecar {path} for {target:?}"))
            .1;
        let signatures = roundhouse::rbs::parse_app_signatures(sidecar).expect("RBS parses");

        let enum_methods = &signatures[&ClassId(Symbol::from("Search::FiltersController::EnumOption"))];
        for member in ["new", "id", "name"] {
            assert!(enum_methods.contains_key(&Symbol::from(member)), "{target:?}: {sidecar}");
        }
        assert!(!enum_methods.contains_key(&Symbol::from("id=")), "{target:?}: {sidecar}");
        assert!(!enum_methods.contains_key(&Symbol::from("name=")), "{target:?}: {sidecar}");

        for (nested, member) in [
            ("Search::FiltersController::First", "a"),
            ("Search::FiltersController::Second", "b"),
            ("Search::FiltersController::Tag", "code"),
        ] {
            let methods = &signatures[&ClassId(Symbol::from(nested))];
            assert!(methods.contains_key(&Symbol::from("new")), "{target:?} {nested}: {sidecar}");
            assert!(methods.contains_key(&Symbol::from(member)), "{target:?} {nested}: {sidecar}");
        }
    }
}

#[test]
fn controller_body_factory_keeps_the_existing_target_refusal() {
    let mut app = contract_app();
    roundhouse::session::analyze_and_lower(&mut app);
    for &target in BuildTarget::TRANSPILE {
        if matches!(target, BuildTarget::Ruby | BuildTarget::Spinel | BuildTarget::Futamura) {
            continue;
        }
        let (result, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, Path::new("not-a-fixture"), target)
        });
        assert!(result.is_err(), "{target:?} emitted a controller Data factory");
        assert!(
            diagnostics.iter().any(|d| {
                d.severity == Severity::Error
                    && !d.span.is_synthetic()
                    && matches!(
                        &d.kind,
                        DiagnosticKind::Unsupported { construct, target: Some(_), .. }
                            if construct.as_str() == "Data.define"
                    )
            }),
            "{target:?}: {diagnostics:?}"
        );
    }
}

#[test]
fn controller_body_factories_refuse_invalid_shadowed_and_qualified_forms() {
    let cases: &[(&str, &str, &[(&str, &str)], &str)] = &[
        (
            "dynamic member",
            r#"module Search
  class FiltersController < ApplicationController
    MEMBER = :id
    EnumOption = Data.define(MEMBER)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[],
            "Search::FiltersController::EnumOption",
        ),
        (
            "duplicate member",
            r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id, :id)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[],
            "Search::FiltersController::EnumOption",
        ),
        (
            "invalid reader name",
            r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id=)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[],
            "Search::FiltersController::EnumOption",
        ),
        (
            "constant-shadowed Data in controller",
            r#"module Search
  class FiltersController < ApplicationController
    Data = String
    EnumOption = Data.define(:id)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[],
            "Search::FiltersController::EnumOption",
        ),
        (
            "namespace-shadowed Data",
            r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[(
                "app/services/search/data.rb",
                "module Search\n  class Data\n    def self.define(*)\n      Object\n    end\n  end\nend\n",
            )],
            "Search::FiltersController::EnumOption",
        ),
        (
            "top-level shadowed Data",
            r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id)

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[(
                "app/services/data.rb",
                "class Data\n  def self.define(*)\n    Object\n  end\nend\n",
            )],
            "Search::FiltersController::EnumOption",
        ),
        (
            "qualified write to another owner",
            r#"module Search
  class FiltersController < ApplicationController
    Other::EnumOption = Data.define(:id)

    def show
      @opt = Other::EnumOption.new(id: 1).id
    end
  end
end
"#,
            &[("app/services/other.rb", "module Other\nend\n")],
            "Other::EnumOption",
        ),
        (
            "self-qualified write",
            r#"module Search
  class FiltersController < ApplicationController
    Search::FiltersController::Qualified = Data.define(:id)

    def show
      @opt = Search::FiltersController::Qualified.new(id: 1).id
    end
  end
end
"#,
            &[],
            "Search::FiltersController::Qualified",
        ),
    ];

    for &(label, controller, extra, rejected_class) in cases {
        let mut app = single_controller_app(controller, extra);
        assert!(
            !Analyzer::new(&app)
                .class_registry()
                .contains_key(&ClassId(Symbol::from(rejected_class))),
            "{label}: {rejected_class} was unexpectedly registered"
        );
        roundhouse::session::analyze_and_lower(&mut app);
        let diagnostics = roundhouse::analyze::diagnose(&app);
        assert!(
            diagnostics.iter().any(|d| d.severity == Severity::Error),
            "{label}: expected Severity::Error, got {diagnostics:?}"
        );
    }
}

#[test]
fn controller_body_factory_refuses_block_form() {
    let controller = r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id) do
      def label = id
    end

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#;
    let mut app = single_controller_app(controller, &[]);
    let analyzer = Analyzer::new(&app);
    let id = ClassId(Symbol::from("Search::FiltersController::EnumOption"));
    if let Some(nested) = analyzer.class_registry().get(&id) {
        assert!(!nested.instance_methods.contains_key(&Symbol::from("id")));
        assert!(!nested.instance_methods.contains_key(&Symbol::from("with")));
        assert!(!nested.instance_methods.contains_key(&Symbol::from("members")));
        assert!(!nested.instance_methods.contains_key(&Symbol::from("to_h")));
        assert!(!nested.declares_constructor);
    }

    roundhouse::session::analyze_and_lower(&mut app);

    let filters = app
        .controllers
        .iter()
        .find(|c| c.name.0.as_str() == "Search::FiltersController")
        .expect("controller");
    for item in &filters.body {
        if let ControllerBodyItem::Unknown { expr, .. } = item
            && let ExprNode::Assign { target: LValue::Const { path }, value } = &*expr.node
            && matches!(path.as_slice(), [name] if name.as_str() == "EnumOption")
        {
            assert_eq!(
                value.decisions & RESOLVED_DATA_FACTORY,
                0,
                "block-form Data.define in controller must not stamp RESOLVED_DATA_FACTORY"
            );
        }
    }

    let diagnostics = roundhouse::analyze::diagnose(&app);
    assert!(
        diagnostics.iter().any(|d| {
            d.severity == Severity::Error
                && matches!(
                    &d.kind,
                    DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "Data.define"
                )
        }),
        "expected Data.define Unsupported error for block-form controller factory: {diagnostics:?}"
    );

    let (files, _) = roundhouse::emit::diagnostics::scope(|| {
        target_files(&app, Path::new("not-a-fixture"), BuildTarget::Ruby)
    });
    if let Ok(files) = files
        && let Some((_, sidecar)) = files
            .iter()
            .find(|(name, _)| name == "sig/app/controllers/search/filters_controller.rbs")
    {
        assert!(
            !sidecar.contains("class EnumOption < ::Data"),
            "block-form controller factory must not emit Data RBS: {sidecar}"
        );
    }
}

#[test]
fn controller_body_factory_refuses_reopened_nested_class() {
    let controller = r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id)

    class EnumOption
      def label = id
    end

    def show
      @opt = EnumOption.new(id: 1).id
    end
  end
end
"#;
    let mut app = single_controller_app(controller, &[]);
    let analyzer = Analyzer::new(&app);
    let id = ClassId(Symbol::from("Search::FiltersController::EnumOption"));
    let nested = analyzer
        .class_registry()
        .get(&id)
        .expect("nested class itself is declared");
    assert!(!nested.instance_methods.contains_key(&Symbol::from("id")));
    assert!(!nested.instance_methods.contains_key(&Symbol::from("with")));
    assert!(!nested.instance_methods.contains_key(&Symbol::from("members")));
    assert!(!nested.instance_methods.contains_key(&Symbol::from("to_h")));
    assert!(!nested.declares_constructor);

    roundhouse::session::analyze_and_lower(&mut app);

    let filters = app
        .controllers
        .iter()
        .find(|c| c.name.0.as_str() == "Search::FiltersController")
        .expect("controller");
    for item in &filters.body {
        if let ControllerBodyItem::Unknown { expr, .. } = item
            && let ExprNode::Assign { target: LValue::Const { path }, value } = &*expr.node
            && matches!(path.as_slice(), [name] if name.as_str() == "EnumOption")
        {
            assert_eq!(
                value.decisions & RESOLVED_DATA_FACTORY,
                0,
                "reopened nested class must not stamp RESOLVED_DATA_FACTORY"
            );
        }
    }

    let diagnostics = roundhouse::analyze::diagnose(&app);
    assert!(
        diagnostics.iter().any(|d| d.severity == Severity::Error),
        "expected Severity::Error for reopened controller Data factory: {diagnostics:?}"
    );

    let (files, _) = roundhouse::emit::diagnostics::scope(|| {
        target_files(&app, Path::new("not-a-fixture"), BuildTarget::Ruby)
    });
    if let Ok(files) = files
        && let Some((_, sidecar)) = files
            .iter()
            .find(|(name, _)| name == "sig/app/controllers/search/filters_controller.rbs")
    {
        assert!(
            !sidecar.contains("class EnumOption < ::Data"),
            "reopened controller class must not emit Data RBS: {sidecar}"
        );
    }
}
