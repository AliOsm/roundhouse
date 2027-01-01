//! Ignored `lib/` files explicitly required by models or autoloaded support
//! files contribute constants to `EnumConstants` while boot-reachable chains
//! remain in `boot_taint` and controller-only ignored `lib/` files are scanned
//! for unfrozen mutations and foreign rebindings without polluting unrelated
//! models.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::Symbol;
use roundhouse::dialect::{ModelBodyItem, ValidationRule};
use roundhouse::expr::Literal;
use roundhouse::ingest::{ingest_app_from_tree, survey};

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "widgets", force: :cascade do |t|
    t.string "language"
    t.string "producer"
    t.string "code"
    t.string "control"
    t.string "status"
    t.string "slug"
    t.string "kind"
  end
  create_table "posts", force: :cascade do |t|
    t.string "kind"
    t.string "control"
  end
  create_table "orders", force: :cascade do |t|
    t.string "status"
  end
  create_table "invoices", force: :cascade do |t|
    t.string "kind"
    t.string "status"
  end
end
"#;

const APP_RECORD: &str =
    "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n";
const APP_CONTROLLER: &str = "class ApplicationController < ActionController::Base\nend\n";
const EMPTY_ROUTES: &str = "Rails.application.routes.draw do\nend\n";

fn ingest_tree(files: &[(&str, &str)]) -> (roundhouse::App, Vec<String>) {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert(PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec());
    tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        APP_RECORD.as_bytes().to_vec(),
    );
    tree.insert(
        PathBuf::from("app/controllers/application_controller.rb"),
        APP_CONTROLLER.as_bytes().to_vec(),
    );
    tree.insert(PathBuf::from("config/routes.rb"), EMPTY_ROUTES.as_bytes().to_vec());
    for (path, source) in files {
        tree.insert(PathBuf::from(path), source.as_bytes().to_vec());
    }
    survey::activate();
    let app = ingest_app_from_tree(tree).expect("ingest");
    let gaps = survey::drain().into_iter().map(|g| g.to_string()).collect();
    (app, gaps)
}

fn rules<'a>(app: &'a roundhouse::App, model: &str, attr: &str) -> Vec<&'a ValidationRule> {
    let model = app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == model)
        .unwrap_or_else(|| panic!("model {model} not found"));
    model
        .body
        .iter()
        .filter_map(|item| match item {
            ModelBodyItem::Validation { validation, .. }
                if validation.attribute.as_str() == attr =>
            {
                Some(&validation.rules)
            }
            _ => None,
        })
        .flatten()
        .collect()
}

fn inclusion_values(app: &roundhouse::App, model: &str, attr: &str) -> Option<Vec<String>> {
    rules(app, model, attr).into_iter().find_map(|rule| match rule {
        ValidationRule::Inclusion { values, range: None } => values
            .iter()
            .map(|lit| match lit {
                Literal::Str { value } => Some(value.clone()),
                _ => None,
            })
            .collect(),
        _ => None,
    })
}

fn enum_labels(app: &roundhouse::App, model: &str, column: &str) -> Option<Vec<String>> {
    let model = app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == model)
        .unwrap_or_else(|| panic!("model {model} not found"));
    model
        .enums
        .get(&Symbol::from(column))
        .map(|pairs| pairs.iter().map(|(label, _)| label.clone()).collect())
}

const DOMAIN_APP_CONFIG: &str = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks domain])
  end
end
"#;

const LANGUAGES_FROZEN: &str = r#"module Domain
  module Languages
    VALUES = %w[en es fr].freeze
  end
end
"#;

const PRODUCERS_FROZEN: &str = r#"module Domain
  module Producers
    VALUES = %w[alpha beta].freeze
    CONTROL = %w[ok].freeze
  end
end
"#;

const PRODUCERS_UNFROZEN: &str = r#"module Domain
  module Producers
    VALUES = %w[alpha beta]
    CONTROL = %w[ok].freeze
  end
end
"#;

/// Scenario 1: model requiring ignored `lib/` files via `Rails.root.join` and
/// plain `require` folds both `validates inclusion:` and `enum`, while
/// unrequired ignored `lib/` files remain excluded.
#[test]
fn model_required_ignored_lib_constants_fold_and_run() {
    let widget = r#"require Rails.root.join("lib/domain/languages")
require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Languages::VALUES }
  enum :producer, Domain::Producers::VALUES.index_with(&:itself)
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/languages.rb", LANGUAGES_FROZEN),
        ("lib/domain/producers.rb", PRODUCERS_FROZEN),
        ("lib/domain/unused.rb", "module Domain\n  module Unused\n    VALUES = %w[nope].freeze\n  end\nend\n"),
        ("app/models/widget.rb", widget),
    ]);
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:#?}");
    assert_eq!(
        inclusion_values(&app, "Widget", "language"),
        Some(vec!["en".into(), "es".into(), "fr".into()])
    );
    assert_eq!(
        enum_labels(&app, "Widget", "producer"),
        Some(vec!["alpha".into(), "beta".into()])
    );

    // Negative control: an unrequired ignored lib file stays un-admitted.
    let unrequired_widget = r#"class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Unused::VALUES }
  enum :producer, Domain::Unused::VALUES.index_with(&:itself)
end
"#;
    let (unreq_app, unreq_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/unused.rb", "module Domain\n  module Unused\n    VALUES = %w[nope].freeze\n  end\nend\n"),
        ("app/models/widget.rb", unrequired_widget),
    ]);
    assert_eq!(inclusion_values(&unreq_app, "Widget", "language"), None);
    assert_eq!(enum_labels(&unreq_app, "Widget", "producer"), None);
    assert!(
        unreq_gaps.iter().any(|g| g.contains("enum :producer mapping")),
        "expected enum gap for unrequired ignored lib: {unreq_gaps:#?}"
    );

    // Emit and run to verify emitted Ruby matches Rails runtime behavior.
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", DOMAIN_APP_CONFIG)
        .write("config/routes.rb", EMPTY_ROUTES)
        .write("app/models/application_record.rb", APP_RECORD)
        .write("app/controllers/application_controller.rb", APP_CONTROLLER)
        .write("lib/domain/languages.rb", LANGUAGES_FROZEN)
        .write("lib/domain/producers.rb", PRODUCERS_FROZEN)
        .write("app/models/widget.rb", widget)
        .run_ruby(
            r#"
good = Widget.create!(language: "es", producer: "alpha")
raise "expected valid" unless good.valid?
raise "expected alpha?" unless good.alpha? && !good.beta?
raise "expected alpha scope" unless Widget.alpha.count == 1 && Widget.beta.count == 0
good.beta!
raise "expected beta!" unless good.reload.beta? && Widget.beta.count == 1
bad = Widget.new(language: "de", producer: "alpha")
raise "expected invalid language" if bad.valid?
"#,
        )
        .assert_passes();
}

/// Scenario 2: transitive `require_relative` chains starting from a
/// model-required ignored `lib/` file are also admitted into `EnumConstants`.
#[test]
fn transitive_require_relative_from_ignored_lib_folds() {
    let widget = r#"require "domain/a"

class Widget < ApplicationRecord
  validates :code, inclusion: { in: Domain::Leaf::CODES }
  enum :producer, Domain::Leaf::CODES.index_with(&:itself)
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/a.rb", "require_relative \"b\"\nmodule Domain\n  module Entry\n  end\nend\n"),
        ("lib/domain/b.rb", "module Domain\n  module Leaf\n    CODES = %w[one two].freeze\n  end\nend\n"),
        ("app/models/widget.rb", widget),
    ]);
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:#?}");
    assert_eq!(
        inclusion_values(&app, "Widget", "code"),
        Some(vec!["one".into(), "two".into()])
    );
    assert_eq!(
        enum_labels(&app, "Widget", "producer"),
        Some(vec!["one".into(), "two".into()])
    );
}

/// Scenario 3a: a controller-only ignored `lib/` file mutating an unfrozen
/// list constant taints it via `record_list_changes`, refusing stale enum
/// folding and emitting a live validation read instead of a stale array literal.
#[test]
fn controller_only_ignored_lib_unfrozen_mutation_prevents_stale_fold() {
    let widget = r#"require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Producers::VALUES }
  validates :control, inclusion: { in: Domain::Producers::CONTROL }
  enum :producer, Domain::Producers::VALUES.index_with(&:itself)
end
"#;
    let controller = r#"require "domain/producers_ext"

class WidgetsController < ApplicationController
end
"#;
    // Positive control without the mutating controller-only file: both fold.
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("app/models/widget.rb", widget),
    ]);
    assert!(clean_gaps.is_empty(), "control should fold cleanly: {clean_gaps:#?}");
    assert_eq!(
        inclusion_values(&clean_app, "Widget", "language"),
        Some(vec!["alpha".into(), "beta".into()])
    );
    assert_eq!(
        enum_labels(&clean_app, "Widget", "producer"),
        Some(vec!["alpha".into(), "beta".into()])
    );

    // With controller-only ignored lib mutating Domain::Producers::VALUES:
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("lib/domain/producers_ext.rb", "Domain::Producers::VALUES << \"gamma\"\n"),
        ("app/controllers/widgets_controller.rb", controller),
        ("app/models/widget.rb", widget),
    ]);
    assert_eq!(
        enum_labels(&app, "Widget", "producer"),
        None,
        "stale enum fold must be refused when controller-only ignored lib mutates VALUES"
    );
    assert!(
        gaps.iter().any(|g| g.contains("enum :producer mapping")),
        "expected enum mapping gap: {gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&app, "Widget", "language"),
        None,
        "unfrozen mutated list must not fold into a stale static inclusion array"
    );
    // Positive control on the untouched constant in the same module.
    assert_eq!(
        inclusion_values(&app, "Widget", "control"),
        Some(vec!["ok".into()])
    );

    // Runtime check: a validation-only model uses the live constant object so
    // a value appended by the controller-only ignored lib at runtime is accepted.
    let validation_widget = r#"require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Producers::VALUES }
end
"#;
    let producers_ext_class = r#"class ProducersExt
  def self.add_gamma
    Domain::Producers::VALUES << "gamma"
  end
end
"#;
    let overlay = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", DOMAIN_APP_CONFIG)
        .write("config/routes.rb", EMPTY_ROUTES)
        .write("app/models/application_record.rb", APP_RECORD)
        .write("app/controllers/application_controller.rb", APP_CONTROLLER)
        .write("lib/domain/producers.rb", PRODUCERS_UNFROZEN)
        .write("lib/domain/producers_ext.rb", producers_ext_class)
        .write("app/controllers/widgets_controller.rb", controller)
        .write("app/models/widget.rb", validation_widget);
    let run = overlay.run_ruby(
        r#"
raise "expected gamma invalid before mutation" if Widget.new(language: "gamma").valid?
ProducersExt.add_gamma
raise "expected gamma valid via live list" unless Widget.new(language: "gamma").valid?
raise "expected delta invalid" if Widget.new(language: "delta").valid?
"#,
    );
    let emitted_widget =
        std::fs::read_to_string(run.emitted.join("app/models/widget.rb")).expect("widget.rb");
    assert!(
        !emitted_widget.contains("[\"alpha\", \"beta\"]"),
        "emitted widget must not fold stale static list:\n{emitted_widget}"
    );
    run.assert_passes();
}

/// Scenario 3b (Opus Note 5 + Note 1 positive cases): controller-only ignored
/// `lib/` file rebinding frozen constants is caught even when the entire app
/// has ZERO unfrozen list constants (`changeable.is_empty()`).
#[test]
fn controller_only_ignored_lib_rebindings_refuse_frozen_folds_without_unfrozen_lists() {
    let widget = r#"require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Producers::VALUES }
  validates :control, inclusion: { in: Domain::Producers::CONTROL }
  enum :producer, Domain::Producers::VALUES.index_with(&:itself)
end
"#;
    let controller = r#"require "domain/rebind"

class WidgetsController < ApplicationController
end
"#;
    // Positive control without rebind.rb: all frozen constants fold cleanly.
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_FROZEN),
        ("app/models/widget.rb", widget),
    ]);
    assert!(clean_gaps.is_empty(), "control must fold cleanly: {clean_gaps:#?}");
    assert_eq!(
        inclusion_values(&clean_app, "Widget", "language"),
        Some(vec!["alpha".into(), "beta".into()])
    );
    assert_eq!(
        enum_labels(&clean_app, "Widget", "producer"),
        Some(vec!["alpha".into(), "beta".into()])
    );

    let rebinding_forms = [
        ("qualified =", "Domain::Producers::VALUES = %w[gamma].freeze\n"),
        ("rooted ||=", "::Domain::Producers::VALUES ||= %w[gamma].freeze\n"),
        ("qualified &&=", "Domain::Producers::VALUES &&= %w[gamma].freeze\n"),
        ("qualified +=", "Domain::Producers::VALUES += %w[gamma]\n"),
        ("qualified multi-target", "Domain::Producers::VALUES, OTHER_VAL = [%w[gamma].freeze, nil]\n"),
        (
            "reopened nested modules",
            "module Domain\n  module Producers\n    VALUES = %w[gamma].freeze\n  end\nend\n",
        ),
        (
            "reopened compact module",
            "module Domain::Producers\n  VALUES = %w[gamma].freeze\nend\n",
        ),
        (
            "const_set",
            "Domain::Producers.const_set(:VALUES, %w[gamma].freeze)\n",
        ),
        (
            "send remove_const",
            "Domain::Producers.send(:remove_const, :VALUES)\n",
        ),
        (
            "local namespace alias",
            "P = Domain::Producers\nP::VALUES = %w[gamma].freeze\n",
        ),
    ];

    for (label, rebind_src) in rebinding_forms {
        let (app, gaps) = ingest_tree(&[
            ("config/application.rb", DOMAIN_APP_CONFIG),
            ("lib/domain/producers.rb", PRODUCERS_FROZEN),
            ("lib/domain/rebind.rb", rebind_src),
            ("app/controllers/widgets_controller.rb", controller),
            ("app/models/widget.rb", widget),
        ]);
        assert_eq!(
            inclusion_values(&app, "Widget", "language"),
            None,
            "{label}: validation must not fold rebound constant"
        );
        assert!(
            gaps.iter().any(|g| g.contains("validates :language, inclusion:")),
            "{label}: expected validation refusal gap, got {gaps:#?}"
        );
        assert_eq!(
            enum_labels(&app, "Widget", "producer"),
            None,
            "{label}: enum must not fold rebound constant"
        );
        assert!(
            gaps.iter().any(|g| g.contains("enum :producer mapping")),
            "{label}: expected enum refusal gap, got {gaps:#?}"
        );
        assert_eq!(
            inclusion_values(&app, "Widget", "control"),
            Some(vec!["ok".into()]),
            "{label}: unrelated constant CONTROL must still fold"
        );
    }
}

/// Scenario 3c (Opus Note 1 negative cases): a controller-only ignored `lib/`
/// file defining its OWN constant — both unqualified (`module ApiClient; STATUSES = ...`)
/// AND qualified (`ApiClient::STATUSES = ...`, `::ApiClient::STATUSES ||= ...`) —
/// must NOT taint an unrelated `Order::STATUSES`!
#[test]
fn controller_only_ignored_lib_own_constants_do_not_taint_unrelated_models() {
    let app_cfg = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks clients])
  end
end
"#;
    let order = r#"class Order < ApplicationRecord
  STATUSES = %w[draft paid].freeze
  validates :status, inclusion: { in: STATUSES }
  enum :status, STATUSES.index_with(&:itself)
end
"#;
    let widget = r#"class Widget < ApplicationRecord
  validates :status, inclusion: { in: Order::STATUSES }
  enum :status, Order::STATUSES.index_with(&:itself)
end
"#;
    let controller = r#"require "clients/api_client"

class OrdersController < ApplicationController
end
"#;
    let unrelated_definitions = [
        (
            "unqualified in module",
            "module ApiClient\n  STATUSES = %w[a].freeze\nend\n",
        ),
        (
            "qualified write",
            "module ApiClient\nend\nApiClient::STATUSES = %w[a].freeze\n",
        ),
        (
            "rooted qualified or-write",
            "module ApiClient\nend\n::ApiClient::STATUSES ||= %w[a].freeze\n",
        ),
        (
            "nested qualified write",
            "module Outer\n  module ApiClient\n  end\n  ApiClient::STATUSES = %w[a].freeze\nend\n",
        ),
        (
            "compact nested class header",
            "module Clients\n  class Api::Response\n    STATUSES = %w[a].freeze\n  end\nend\n",
        ),
        (
            "const_set on unrelated owner",
            "module ApiClient\nend\nApiClient.const_set(:STATUSES, %w[a].freeze)\n",
        ),
        (
            "send remove_const on unrelated owner",
            "module ApiClient\nend\nApiClient.send(:remove_const, :STATUSES)\n",
        ),
    ];

    for (label, client_src) in unrelated_definitions {
        let (app, gaps) = ingest_tree(&[
            ("config/application.rb", app_cfg),
            ("lib/clients/api_client.rb", client_src),
            ("app/controllers/orders_controller.rb", controller),
            ("app/models/order.rb", order),
            ("app/models/widget.rb", widget),
        ]);
        assert!(gaps.is_empty(), "{label}: unexpected gaps: {gaps:#?}");
        assert_eq!(
            inclusion_values(&app, "Order", "status"),
            Some(vec!["draft".into(), "paid".into()]),
            "{label}: Order validation should keep folding"
        );
        assert_eq!(
            inclusion_values(&app, "Widget", "status"),
            Some(vec!["draft".into(), "paid".into()]),
            "{label}: cross-model Order::STATUSES validation should keep folding"
        );
        assert_eq!(
            enum_labels(&app, "Widget", "status"),
            Some(vec!["draft".into(), "paid".into()]),
            "{label}: cross-model Order::STATUSES enum should keep folding"
        );
    }
}

/// Scenario 4a & 4b & 4c & 4d & 4e: boot chains stay in `boot_taint` (even
/// when also required by a model or traversing a non-ignored autoloaded `lib/`
/// intermediate), boot initializers can taint model-required ignored lib
/// constants, and `boot_required_files` only reports survey gaps once.
#[test]
fn boot_require_chains_stay_in_boot_taint_and_boot_required_runs_once() {
    let post_def = r#"module PostKinds
  KINDS = %w[news blog]
  CONTROL = %w[ok].freeze
end
"#;
    let post_model = |extra_req: &str| {
        format!(
            r#"{extra_req}class Post < ApplicationRecord
  validates :kind, inclusion: {{ in: PostKinds::KINDS }}
  validates :control, inclusion: {{ in: PostKinds::CONTROL }}
end
"#
        )
    };

    // Positive control: without boot mutation, PostKinds::KINDS folds cleanly.
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("app/lib/post_kinds.rb", post_def),
        ("app/models/post.rb", &post_model("")),
    ]);
    assert!(clean_gaps.is_empty(), "control must fold cleanly: {clean_gaps:#?}");
    assert_eq!(
        inclusion_values(&clean_app, "Post", "kind"),
        Some(vec!["news".into(), "blog".into()])
    );

    // 4a: config/application.rb loads ignored lib/domain/boot_ext.rb via plain
    // `require` or `Rails.root.join`, AND model also requires it -> stays in
    // boot_taint, refused for validation (boot_taint blocks live list too).
    for app_req in [
        "require \"domain/boot_ext\"\n",
        "require Rails.root.join(\"lib/domain/boot_ext\")\n",
    ] {
        let app_cfg = format!("{app_req}{DOMAIN_APP_CONFIG}");
        let (app, gaps) = ingest_tree(&[
            ("config/application.rb", &app_cfg),
            ("app/lib/post_kinds.rb", post_def),
            ("lib/domain/boot_ext.rb", "PostKinds::KINDS << \"extra\"\n"),
            ("app/models/post.rb", &post_model("require \"domain/boot_ext\"\n\n")),
        ]);
        assert_eq!(inclusion_values(&app, "Post", "kind"), None, "{app_req}");
        assert!(
            gaps.iter().any(|g| g.contains("validates :kind, inclusion:")),
            "{app_req}: expected validation refusal (boot_taint blocks live list too): {gaps:#?}"
        );
        assert_eq!(
            inclusion_values(&app, "Post", "control"),
            Some(vec!["ok".into()]),
            "{app_req}: control must still fold"
        );
    }

    // 4b: Chain model -> ignored A -> ignored boot_b (boot-required via
    // require_relative from initializer through config/boot_bridge.rb, AND
    // reachable from the model via ignored A!) -> ignored boot_c (via plain
    // require) -> both boot_b and boot_c are genuinely skipped by the model
    // walk via boot_file_set and stay in boot_taint, while A's own constant
    // still folds cleanly.
    let post_4b = r#"require "domain/a"

class Post < ApplicationRecord
  validates :kind, inclusion: { in: PostKinds::KINDS }
  validates :control, inclusion: { in: Domain::Entry::TAG }
end
"#;
    let (chain_app, chain_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("app/lib/post_kinds.rb", post_def),
        ("config/initializers/load_b.rb", "require_relative \"../boot_bridge\"\n"),
        ("config/boot_bridge.rb", "require_relative \"../lib/domain/boot_b\"\n"),
        ("lib/domain/boot_b.rb", "require \"domain/boot_c\"\n"),
        ("lib/domain/boot_c.rb", "PostKinds::KINDS << \"extra\"\n"),
        (
            "lib/domain/a.rb",
            "require_relative \"boot_b\"\nmodule Domain\n  module Entry\n    TAG = %w[ok].freeze\n  end\nend\n",
        ),
        ("app/models/post.rb", post_4b),
    ]);
    assert_eq!(inclusion_values(&chain_app, "Post", "kind"), None);
    assert!(
        chain_gaps.iter().any(|g| g.contains("validates :kind, inclusion:")),
        "4b chain should land in boot_taint: {chain_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&chain_app, "Post", "control"),
        Some(vec!["ok".into()]),
        "4b non-boot ignored file A should still be admitted while boot_b/boot_c stay in boot_taint"
    );

    // 4c: Autoloaded-intermediate boot chain: initializer requires NON-ignored
    // autoloaded `lib/tools/loader.rb`, which requires IGNORED `lib/domain/ext.rb`,
    // which mutates `PostKinds::KINDS << "extra"` -> ext.rb reaches boot_taint!
    let (auto_app, auto_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("app/lib/post_kinds.rb", post_def),
        ("config/initializers/setup.rb", "require \"tools/loader\"\n"),
        ("lib/tools/loader.rb", "require \"domain/ext\"\nmodule Tools\n  module Loader\n  end\nend\n"),
        ("lib/domain/ext.rb", "PostKinds::KINDS << \"extra\"\n"),
        ("app/models/post.rb", &post_model("")),
    ]);
    assert_eq!(inclusion_values(&auto_app, "Post", "kind"), None);
    assert!(
        auto_gaps.iter().any(|g| g.contains("validates :kind, inclusion:")),
        "4c autoloaded intermediate should put ext.rb into boot_taint (blocking live list too): {auto_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&auto_app, "Post", "control"),
        Some(vec!["ok".into()])
    );

    // 4d: Boot initializer mutating a model-required ignored lib constant
    // taints it (model-required files are recorded BEFORE record_boot_files).
    let widget = r#"require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Producers::VALUES }
  validates :control, inclusion: { in: Domain::Producers::CONTROL }
  enum :producer, Domain::Producers::VALUES.index_with(&:itself)
end
"#;
    let (boot_mut_app, boot_mut_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("config/initializers/extend_producers.rb", "Domain::Producers::VALUES << \"xx\"\n"),
        ("app/models/widget.rb", widget),
    ]);
    assert_eq!(inclusion_values(&boot_mut_app, "Widget", "language"), None);
    assert_eq!(enum_labels(&boot_mut_app, "Widget", "producer"), None);
    assert!(
        boot_mut_gaps.iter().any(|g| g.contains("validates :language, inclusion:")),
        "4d boot mutation of model-required ignored lib constant must taint: {boot_mut_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&boot_mut_app, "Widget", "control"),
        Some(vec!["ok".into()])
    );

    // 4e: boot_required_files is called ONCE (no duplicate survey gap for a
    // dynamic require_relative in config/application.rb).
    let dynamic_app_cfg = format!("require_relative dynamic_path\n{DOMAIN_APP_CONFIG}");
    let (_, dyn_gaps) = ingest_tree(&[("config/application.rb", &dynamic_app_cfg)]);
    let not_followed = dyn_gaps
        .iter()
        .filter(|g| g.contains("require_relative not followed"))
        .count();
    assert_eq!(
        not_followed, 1,
        "boot_required_files must only record survey gaps once: {dyn_gaps:#?}"
    );
}

/// Scenario 5 (P1-A regression): an ignored `lib/` subdirectory re-added via
/// `config.autoload_paths` AND explicitly `require`d from a model is recorded
/// only once (`write_counts == 1`), so its constants still fold.
#[test]
fn readded_autoload_path_also_required_by_model_is_not_double_recorded() {
    let app_cfg = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks tools])
    config.autoload_paths << Rails.root.join("lib/tools")
  end
end
"#;
    let constants = "module Constants\n  VALUES = %w[a b].freeze\nend\n";
    let widget = r#"require "tools/constants"

class Widget < ApplicationRecord
  validates :code, inclusion: { in: Constants::VALUES }
  enum :producer, Constants::VALUES.index_with(&:itself)
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", app_cfg),
        ("lib/tools/constants.rb", constants),
        ("app/models/widget.rb", widget),
    ]);
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:#?}");
    assert_eq!(
        inclusion_values(&app, "Widget", "code"),
        Some(vec!["a".into(), "b".into()])
    );
    assert_eq!(
        enum_labels(&app, "Widget", "producer"),
        Some(vec!["a".into(), "b".into()])
    );
}

/// Scenario 6: a Packwerk model under a non-`app` root (`packs/billing/app`)
/// doing `require_relative "../controllers/helper"` does NOT admit that
/// controller file into `EnumConstants`, while still admitting ignored `lib/`
/// files it requires.
#[test]
fn pack_model_require_relative_does_not_admit_pack_controllers() {
    let invoice = r#"require_relative "../controllers/helper"
require "domain/languages"

class Invoice < ApplicationRecord
  validates :kind, inclusion: { in: Billing::Helper::KINDS }
  validates :status, inclusion: { in: Domain::Languages::VALUES }
end
"#;
    let helper = r#"module Billing
  module Helper
    KINDS = %w[draft sent].freeze
  end
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("packwerk.yml", "# package_paths: **/\n"),
        ("package.yml", "enforce_dependencies: true\n"),
        ("packs/billing/package.yml", "enforce_dependencies: true\n"),
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/languages.rb", LANGUAGES_FROZEN),
        ("packs/billing/app/controllers/helper.rb", helper),
        ("packs/billing/app/models/invoice.rb", invoice),
    ]);
    assert!(
        app.app_roots.iter().any(|r| r == "packs/billing/app"),
        "expected packs/billing/app root to be discovered: {:?}",
        app.app_roots
    );
    // Positive control: ignored lib file required by the pack model folds.
    assert_eq!(
        inclusion_values(&app, "Invoice", "status"),
        Some(vec!["en".into(), "es".into(), "fr".into()])
    );
    // Pack controller file must NOT be admitted as an enum input.
    assert_eq!(inclusion_values(&app, "Invoice", "kind"), None);
    assert!(
        gaps.iter().any(|g| g.contains("validates :kind, inclusion:")),
        "expected pack controller constant to stay unadmitted: {gaps:#?}"
    );
}

/// Scenario 7: route `constraints:` using a constant from a model-required
/// ignored `lib/` file folds and routes cleanly at runtime, and refuses stale
/// folding when a controller-only ignored `lib/` file rebinds that constant.
#[test]
fn route_constraints_fold_model_required_ignored_lib_and_refuse_rebinding() {
    let widget = r#"require "domain/languages"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Languages::VALUES }
end
"#;
    let locales_controller = r#"class LocalesController < ApplicationController
  def show
    render plain: "locale:#{params[:locale]}"
  end
end
"#;
    let routes = r#"Rails.application.routes.draw do
  get "/locales/:locale", to: "locales#show", constraints: { locale: Regexp.union(Domain::Languages::VALUES) }
end
"#;

    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/application.rb", DOMAIN_APP_CONFIG)
        .write("app/models/application_record.rb", APP_RECORD)
        .write("app/controllers/application_controller.rb", APP_CONTROLLER)
        .write("lib/domain/languages.rb", LANGUAGES_FROZEN)
        .write("app/models/widget.rb", widget)
        .write("app/controllers/locales_controller.rb", locales_controller)
        .write("config/routes.rb", routes)
        .run_ruby(
            r##"require "stringio"
def req(path)
  res = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  res[0] == 404 ? "404|" : "#{res[0]}|#{res[2].join}"
end
raise "en" unless req("/locales/en") == "200|locale:en"
raise "es" unless req("/locales/es") == "200|locale:es"
raise "de" unless req("/locales/de") == "404|"
"##,
        )
        .assert_passes();

    // Negative case: controller-only ignored lib rebinding Domain::Languages::VALUES
    // refuses the route constraint instead of folding a stale regex.
    let rebinding_controller = format!("require \"domain/rebind_lang\"\n\n{locales_controller}");
    let (_, gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/languages.rb", LANGUAGES_FROZEN),
        ("lib/domain/rebind_lang.rb", "Domain::Languages::VALUES = %w[de].freeze\n"),
        ("app/models/widget.rb", widget),
        ("app/controllers/locales_controller.rb", &rebinding_controller),
        ("config/routes.rb", routes),
    ]);
    assert!(
        gaps.iter().any(|g| g.contains("constraints: locale")),
        "expected route constraint refusal when controller-only ignored lib rebinds constant: {gaps:#?}"
    );
}

/// Scenario 8: `Regexp` reopen in a model-required ignored `lib/` file disables
/// `Regexp.union` folding, plus explicit tests documenting known load-order
/// limitations (app-wide `defined?` in sibling models and trailing `require`).
#[test]
fn regexp_reopen_disables_union_and_known_load_order_limitations_are_pinned() {
    let widget_union = |req: &str| {
        format!(
            r#"{req}class Widget < ApplicationRecord
  validates :slug, format: {{ with: Regexp.union(%w[a b]) }}
end
"#
        )
    };
    // Positive control without Regexp reopen: Regexp.union folds.
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("app/models/widget.rb", &widget_union("")),
    ]);
    assert!(clean_gaps.is_empty(), "{clean_gaps:#?}");
    assert!(
        matches!(rules(&clean_app, "Widget", "slug").as_slice(), [ValidationRule::Format { .. }]),
        "control Regexp.union must fold"
    );

    // With a model-required ignored lib reopening Regexp: Regexp.union refuses.
    let (reopen_app, reopen_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/regexp_reopen.rb", "class Regexp\nend\n"),
        ("app/models/widget.rb", &widget_union("require \"domain/regexp_reopen\"\n\n")),
    ]);
    assert!(
        rules(&reopen_app, "Widget", "slug").is_empty(),
        "Regexp reopen in model-required ignored lib must disable Regexp.union folding"
    );
    assert!(
        reopen_gaps.iter().any(|g| g.contains("validates :slug, format:")),
        "expected format validation refusal: {reopen_gaps:#?}"
    );

    // Known limitation 1: admitting a model-required ignored lib file makes
    // `guarded_constant` (`defined?`) answer `Some(true)` app-wide, including
    // in a sibling model that did not directly require the file.
    let trackable = "module Domain\n  module Trackable\n  end\nend\n";
    let (sibling_app, sibling_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/trackable.rb", trackable),
        ("app/models/post.rb", "require \"domain/trackable\"\nclass Post < ApplicationRecord\nend\n"),
        (
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  if defined?(Domain::Trackable)\n    include Domain::Trackable\n  end\nend\n",
        ),
    ]);
    assert!(sibling_gaps.is_empty(), "{sibling_gaps:#?}");
    let widget = sibling_app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == "Widget")
        .expect("Widget");
    assert!(
        widget.body.iter().any(|item| match item {
            ModelBodyItem::Unknown { expr, .. } => matches!(
                &*expr.node,
                roundhouse::expr::ExprNode::Send { recv: None, method, args, .. }
                    if method.as_str() == "include"
                        && args.iter().any(|arg| matches!(
                            &*arg.node,
                            roundhouse::expr::ExprNode::Const { path }
                                if path.iter().map(|s| s.as_str()).collect::<Vec<_>>() == ["Domain", "Trackable"]
                        ))
            ),
            _ => false,
        }),
        "known limitation: model-required ignored lib admission is app-wide for defined? guards: {:?}",
        widget.body
    );

    // Known limitation 2: `walk_required_files` collects top-level `require`
    // statements anywhere in `program.statements().body()`, including after
    // the class body.
    let trailing_widget = r#"class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Languages::VALUES }
end

require "domain/languages"
"#;
    let (trailing_app, trailing_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/languages.rb", LANGUAGES_FROZEN),
        ("app/models/widget.rb", trailing_widget),
    ]);
    assert!(trailing_gaps.is_empty(), "{trailing_gaps:#?}");
    assert_eq!(
        inclusion_values(&trailing_app, "Widget", "language"),
        Some(vec!["en".into(), "es".into(), "fr".into()]),
        "known limitation: top-level require after a class body is still followed"
    );
}

/// Regression (Opus review 1c + #2 + #3): unfrozen-target variant of Test 3c!
/// When `Domain::Orders::STATUSES` is an UNFROZEN list in a model-required
/// ignored `lib/` file, a controller-only ignored `lib/` file defining its OWN
/// `STATUSES` (unqualified, qualified, rooted, compact nested class header, or
/// `const_set` / `remove_const` on an unrelated owner) must NOT taint
/// `Domain::Orders::STATUSES` in either `validates` or `enum` — while a real
/// compact reopen, `const_set` on `Domain::Orders`, or mutation in the same
/// file MUST still refuse stale folds.
#[test]
fn unfrozen_ignored_lib_target_is_not_tainted_by_unrelated_controller_only_definitions() {
    let app_cfg = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks domain clients])
  end
end
"#;
    let orders_lib = r#"module Domain
  module Orders
    STATUSES = %w[draft paid]
  end
end
"#;
    let widget = r#"require "domain/orders"

class Widget < ApplicationRecord
  validates :status, inclusion: { in: Domain::Orders::STATUSES }
  enum :status, Domain::Orders::STATUSES.index_with(&:itself)
end
"#;
    let controller = r#"require "clients/api_client"

class OrdersController < ApplicationController
end
"#;

    let unrelated_definitions = [
        (
            "unqualified in module",
            "module ApiClient\n  STATUSES = %w[a].freeze\nend\n",
        ),
        (
            "qualified write",
            "module ApiClient\nend\nApiClient::STATUSES = %w[a].freeze\n",
        ),
        (
            "rooted qualified or-write",
            "module ApiClient\nend\n::ApiClient::STATUSES ||= %w[a].freeze\n",
        ),
        (
            "compact nested class header",
            "module Clients\n  class Api::Response\n    STATUSES = %w[a].freeze\n  end\nend\n",
        ),
        (
            "const_set on unrelated owner",
            "module ApiClient\nend\nApiClient.const_set(:STATUSES, %w[a].freeze)\n",
        ),
        (
            "send remove_const on unrelated owner",
            "module ApiClient\nend\nApiClient.send(:remove_const, :STATUSES)\n",
        ),
    ];

    for (label, client_src) in unrelated_definitions {
        let (app, gaps) = ingest_tree(&[
            ("config/application.rb", app_cfg),
            ("lib/domain/orders.rb", orders_lib),
            ("lib/clients/api_client.rb", client_src),
            ("app/controllers/orders_controller.rb", controller),
            ("app/models/widget.rb", widget),
        ]);
        assert!(gaps.is_empty(), "{label}: unexpected gaps: {gaps:#?}");
        assert_eq!(
            inclusion_values(&app, "Widget", "status"),
            Some(vec!["draft".into(), "paid".into()]),
            "{label}: unfrozen ignored-lib validation should keep folding"
        );
        assert_eq!(
            enum_labels(&app, "Widget", "status"),
            Some(vec!["draft".into(), "paid".into()]),
            "{label}: unfrozen ignored-lib enum should keep folding"
        );
    }

    // Positive controls: real rebindings and mutations MUST still refuse.
    for (label, src) in [
        (
            "compact nested reopen of recorded namespace",
            "module Wrapper\n  module Domain::Orders\n    STATUSES = %w[x].freeze\n  end\nend\n",
        ),
        (
            "const_set on recorded owner",
            "Domain::Orders.const_set(:STATUSES, %w[x].freeze)\n",
        ),
        (
            "own constant write alongside real mutation",
            "module ApiClient\n  STATUSES = %w[a].freeze\nend\nDomain::Orders::STATUSES << \"extra\"\n",
        ),
    ] {
        let (app, gaps) = ingest_tree(&[
            ("config/application.rb", app_cfg),
            ("lib/domain/orders.rb", orders_lib),
            ("lib/clients/api_client.rb", src),
            ("app/controllers/orders_controller.rb", controller),
            ("app/models/widget.rb", widget),
        ]);
        assert_eq!(
            inclusion_values(&app, "Widget", "status"),
            None,
            "{label}: static inclusion fold must be refused"
        );
        assert_eq!(
            enum_labels(&app, "Widget", "status"),
            None,
            "{label}: enum fold must be refused"
        );
        assert!(
            gaps.iter().any(|g| g.contains("enum :status mapping")),
            "{label}: expected enum refusal gap: {gaps:#?}"
        );
    }
}

/// Regression (Opus review 1c): a pre-existing app with NO ignored `lib/` files
/// at all — unfrozen `Order::STATUSES = %w[draft paid]`, another model's
/// `enum :status, Order::STATUSES.index_with(&:itself)`, and
/// `Admin::OrdersController` defining its own `STATUSES = %w[open closed]` and
/// reading `@statuses = Order::STATUSES` — must preserve `main`'s behavior and
/// keep folding the cross-file enum cleanly.
#[test]
fn preexisting_unfrozen_enum_keeps_folding_with_controller_const_and_ivar_read() {
    let app_cfg = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks])
  end
end
"#;
    let order = r#"class Order < ApplicationRecord
  STATUSES = %w[draft paid]
end
"#;
    let widget = r#"class Widget < ApplicationRecord
  enum :status, Order::STATUSES.index_with(&:itself)
end
"#;
    let controller = r#"module Admin
  class OrdersController < ApplicationController
    STATUSES = %w[open closed]

    def index
      @statuses = Order::STATUSES
    end
  end
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", app_cfg),
        ("app/models/order.rb", order),
        ("app/models/widget.rb", widget),
        ("app/controllers/admin/orders_controller.rb", controller),
    ]);
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:#?}");
    assert_eq!(
        enum_labels(&app, "Widget", "status"),
        Some(vec!["draft".into(), "paid".into()])
    );
}

/// Compatibility with frozen Hash constant integer subscripts (#3693):
/// a frozen Hash constant in a model-required ignored `lib/` file folds its
/// integer subscript into validations, ignores unrelated controller-only `MAX`
/// definitions, and refuses folding when a controller-only ignored `lib/` file
/// rebinds `Domain::Limits::MAX`.
#[test]
fn frozen_hash_int_subscript_in_required_ignored_lib_folds_and_respects_rebinding_taint() {
    let app_cfg = r#"module Sample
  class Application < Rails::Application
    config.autoload_lib(ignore: %w[assets tasks domain clients])
  end
end
"#;
    let limits_lib = r#"module Domain
  module Limits
    MAX = { short: 10, long: 100 }.freeze
  end
end
"#;
    let widget = r#"require "domain/limits"

class Widget < ApplicationRecord
  validates :code, length: { maximum: Domain::Limits::MAX[:short] }
end
"#;
    let (app, gaps) = ingest_tree(&[
        ("config/application.rb", app_cfg),
        ("lib/domain/limits.rb", limits_lib),
        ("app/models/widget.rb", widget),
    ]);
    assert!(gaps.is_empty(), "unexpected gaps: {gaps:#?}");
    assert!(
        matches!(
            rules(&app, "Widget", "code").as_slice(),
            [ValidationRule::Length { max: Some(10), .. }]
        ),
        "expected length max 10: {:?}",
        rules(&app, "Widget", "code")
    );

    // Unrelated controller-only ignored lib defining ApiClient::MAX must NOT
    // taint Domain::Limits::MAX[:short].
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", app_cfg),
        ("lib/domain/limits.rb", limits_lib),
        (
            "lib/clients/api_client.rb",
            "module ApiClient\nend\nApiClient::MAX = { short: 1 }.freeze\n",
        ),
        (
            "app/controllers/widgets_controller.rb",
            "require \"clients/api_client\"\nclass WidgetsController < ApplicationController\nend\n",
        ),
        ("app/models/widget.rb", widget),
    ]);
    assert!(clean_gaps.is_empty(), "unexpected gaps: {clean_gaps:#?}");
    assert!(
        matches!(
            rules(&clean_app, "Widget", "code").as_slice(),
            [ValidationRule::Length { max: Some(10), .. }]
        ),
        "unrelated ApiClient::MAX must not break Domain::Limits::MAX[:short]: {:?}",
        rules(&clean_app, "Widget", "code")
    );

    // Rebinding Domain::Limits::MAX in a controller-only ignored lib MUST
    // refuse folding the stale subscript value.
    let (rebound_app, rebound_gaps) = ingest_tree(&[
        ("config/application.rb", app_cfg),
        ("lib/domain/limits.rb", limits_lib),
        (
            "lib/domain/rebind_limits.rb",
            "Domain::Limits::MAX = { short: 5 }.freeze\n",
        ),
        (
            "app/controllers/widgets_controller.rb",
            "require \"domain/rebind_limits\"\nclass WidgetsController < ApplicationController\nend\n",
        ),
        ("app/models/widget.rb", widget),
    ]);
    assert!(
        rules(&rebound_app, "Widget", "code").is_empty(),
        "rebound Domain::Limits::MAX must not fold stale length max"
    );
    assert!(
        rebound_gaps
            .iter()
            .any(|g| g.contains("validates :code, length:")),
        "expected length validation refusal: {rebound_gaps:#?}"
    );
}

/// Regression (Opus review Round 2): an admitted ignored-lib list mutated in
/// (1) its own ignored-lib file, (2) an Input file (`app/services/mutator.rb`),
/// or (3) a controller (`app/controllers/widgets_controller.rb`) enters
/// `foreign_taint` and MUST refuse stale folding in BOTH `validates inclusion:`
/// AND `enum`, while an untouched sibling constant still folds cleanly.
#[test]
fn admitted_ignored_lib_enum_refuses_self_input_and_controller_mutations() {
    let widget = r#"require "domain/producers"

class Widget < ApplicationRecord
  validates :language, inclusion: { in: Domain::Producers::VALUES }
  validates :control, inclusion: { in: Domain::Producers::CONTROL }
  enum :producer, Domain::Producers::VALUES.index_with(&:itself)
end
"#;

    // Positive control: untouched unfrozen list folds in both validation and enum.
    let (clean_app, clean_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("app/models/widget.rb", widget),
    ]);
    assert!(clean_gaps.is_empty(), "control must fold cleanly: {clean_gaps:#?}");
    assert_eq!(
        inclusion_values(&clean_app, "Widget", "language"),
        Some(vec!["alpha".into(), "beta".into()])
    );
    assert_eq!(
        enum_labels(&clean_app, "Widget", "producer"),
        Some(vec!["alpha".into(), "beta".into()])
    );

    // 1. Self-mutation inside the admitted ignored-lib file itself.
    let self_mutated_producers = r#"module Domain
  module Producers
    VALUES = %w[alpha beta]
    VALUES << "gamma"
    CONTROL = %w[ok].freeze
  end
end
"#;
    let (self_app, self_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", self_mutated_producers),
        ("app/models/widget.rb", widget),
    ]);
    assert_eq!(
        inclusion_values(&self_app, "Widget", "language"),
        None,
        "self-mutated ignored-lib list must not fold statically"
    );
    assert_eq!(
        enum_labels(&self_app, "Widget", "producer"),
        None,
        "self-mutated ignored-lib list must not fold into a stale enum"
    );
    assert!(
        self_gaps.iter().any(|g| g.contains("enum :producer mapping")),
        "expected enum refusal gap for self-mutation: {self_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&self_app, "Widget", "control"),
        Some(vec!["ok".into()]),
        "clean sibling CONTROL must still fold"
    );

    // 2. Mutation in an autoloaded Input file (`app/services/mutator.rb`).
    let mutator_service = r#"class Mutator
  def self.add_gamma
    Domain::Producers::VALUES << "gamma"
  end
end
"#;
    let (input_app, input_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("app/services/mutator.rb", mutator_service),
        ("app/models/widget.rb", widget),
    ]);
    assert_eq!(
        inclusion_values(&input_app, "Widget", "language"),
        None,
        "service-mutated ignored-lib list must not fold statically"
    );
    assert_eq!(
        enum_labels(&input_app, "Widget", "producer"),
        None,
        "service-mutated ignored-lib list must not fold into a stale enum"
    );
    assert!(
        input_gaps.iter().any(|g| g.contains("enum :producer mapping")),
        "expected enum refusal gap for input mutation: {input_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&input_app, "Widget", "control"),
        Some(vec!["ok".into()]),
        "clean sibling CONTROL must still fold"
    );

    // 3. Direct mutation in a controller (`app/controllers/widgets_controller.rb`).
    let mutating_controller = r#"class WidgetsController < ApplicationController
  def create
    Domain::Producers::VALUES << "gamma"
  end
end
"#;
    let (ctrl_app, ctrl_gaps) = ingest_tree(&[
        ("config/application.rb", DOMAIN_APP_CONFIG),
        ("lib/domain/producers.rb", PRODUCERS_UNFROZEN),
        ("app/controllers/widgets_controller.rb", mutating_controller),
        ("app/models/widget.rb", widget),
    ]);
    assert_eq!(
        inclusion_values(&ctrl_app, "Widget", "language"),
        None,
        "controller-mutated ignored-lib list must not fold statically"
    );
    assert_eq!(
        enum_labels(&ctrl_app, "Widget", "producer"),
        None,
        "controller-mutated ignored-lib list must not fold into a stale enum"
    );
    assert!(
        ctrl_gaps.iter().any(|g| g.contains("enum :producer mapping")),
        "expected enum refusal gap for controller mutation: {ctrl_gaps:#?}"
    );
    assert_eq!(
        inclusion_values(&ctrl_app, "Widget", "control"),
        Some(vec!["ok".into()]),
        "clean sibling CONTROL must still fold"
    );
}
