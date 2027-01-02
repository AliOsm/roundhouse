//! `Error = Class.new(StandardError)` in a class body defines a class, as
//! `class Error < StandardError; end` does (maybe and discourse write
//! their error classes this way); a bare parent naming an earlier one of
//! the same owner is that one. At file level it defines the top-level
//! class, read from other files, and a block of `def`s gives the class
//! those methods.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use roundhouse::analyze::Analyzer;
use roundhouse::ident::{ClassId, Symbol};
use roundhouse::project::BuildTarget;

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/error.rb", "class Error < StandardError\nend\n")
        .write(
            "app/models/importer.rb",
            "class Importer\n  Error = Class.new(StandardError)\n  TooBig = Class.new(Error)\n  Rooted = Class.new(::Error)\n\n  def self.run(size)\n    raise TooBig, \"too big: #{size}\" if size > 10\n    raise Error, \"empty\" if size.zero?\n    \"ok\"\n  rescue TooBig => e\n    \"too big caught: #{e.message}\"\n  rescue Error => e\n    \"error caught: #{e.message}\"\n  end\n\n  def self.lineage\n    [TooBig.superclass.name, Error.superclass.name, Rooted.superclass.name]\n  end\nend\n",
        )
}

const ASSERTIONS: &str = r##"got = [Importer.run(5), Importer.run(11), Importer.run(0), Importer.lineage]
raise got.inspect unless got == ["ok", "too big caught: too big: 11", "error caught: empty", ["Importer::Error", "StandardError", "Error"]]
puts "class new passed"
"##;

#[test]
fn a_class_new_constant_is_a_class() {
    app().run_ruby(ASSERTIONS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_class_new_constant_is_a_class_on_spinel() {
    app().run_spinel(ASSERTIONS).assert_passes();
}

fn file_level_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/limit_errors.rb", LIMIT_ERRORS)
        .write("app/models/limiter.rb", LIMITER)
}

const LIMIT_ERRORS: &str = r##"BaseError = Class.new(StandardError)
LimitError = Class.new(BaseError) do
  attr_reader :size

  def initialize(size)
    @size = size
    super("too many: #{size}")
  end

  def code = status

  private

  def status = 429
end
"##;

const LIMITER: &str = r##"TIMEOUT = 5
DeniedError = Class.new(BaseError)

class Limiter
  Nested = Class.new(StandardError) do
    attr_reader :code

    def initialize(message, code = 7)
      @code = code
      super(message)
    end
  end

  def self.check(size)
    raise LimitError.new(size) if size > 3
    raise DeniedError, "denied" if size.zero?
    raise Nested, "nested" if size == 1
    "ok"
  rescue LimitError => e
    "#{e.code} #{e.message} #{e.size}"
  rescue Nested => e
    "#{e.code} #{e.message}"
  rescue BaseError => e
    "base #{e.message}"
  end

  def self.lineage
    [LimitError.superclass.name, DeniedError.superclass.name, Nested.name, TIMEOUT, LimitError.private_method_defined?(:status)]
  end
end
"##;

const FILE_LEVEL_ASSERTIONS: &str = r##"got = [Limiter.check(2), Limiter.check(5), Limiter.check(0), Limiter.check(1), Limiter.lineage]
raise got.inspect unless got == ["ok", "429 too many: 5 5", "base denied", "7 nested", ["BaseError", "BaseError", "Limiter::Nested", 5, true]]
puts "file-level class new passed"
"##;

#[test]
fn a_file_level_class_new_constant_is_a_top_level_class() {
    file_level_app().run_ruby(FILE_LEVEL_ASSERTIONS).assert_passes();
}

fn same_file_parent_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/models/errors.rb",
            "class AppError < StandardError; end\nNotFound = Class.new(AppError)\n",
        )
        .write(
            "app/models/owner.rb",
            "class Owner\n  class Parent; end\n  Child = Class.new(Parent)\n  def self.lineage = [NotFound.superclass.name, Child.superclass.name]\nend\n",
        )
}

const SAME_FILE_PARENT_ASSERTIONS: &str = r##"got = Owner.lineage
raise got.inspect unless got == ["AppError", "Owner::Parent"]
puts "same-file class new parents passed"
"##;

#[test]
fn a_factory_subclassing_an_in_file_class_loads() {
    same_file_parent_app()
        .run_ruby(SAME_FILE_PARENT_ASSERTIONS)
        .assert_passes();
}

#[test]
fn a_class_new_only_file_keeps_sibling_constants() {
    emit_and_run::real_blog()
        .write(
            "app/models/limit_errors.rb",
            "TIMEOUT = 5\nBaseError = Class.new(StandardError)\nLimitError = Class.new(BaseError) do\n  def self.code = TIMEOUT\nend\n",
        )
        .run_ruby(
            r##"got = LimitError.code
raise got.inspect unless got == 5
puts "class-new-only sibling constants passed"
"##,
        )
        .assert_passes();
}

const MODEL_BASE_APP_RECORD: &str = r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##;

const MODEL_SCHEMA: &str = r##"ActiveRecord::Schema.define do
  create_table "orders", force: :cascade do |t|
    t.string "code"
  end
  create_table "invoices", force: :cascade do |t|
    t.string "number"
  end
  create_table "shipments", force: :cascade do |t|
    t.string "tracking"
  end
  create_table "memos", force: :cascade do |t|
    t.string "body"
  end
end
"##;

fn empty_model_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", MODEL_SCHEMA)
        .write("app/models/application_record.rb", MODEL_BASE_APP_RECORD)
}

fn analyzed_registry(files: &[(&str, &str)]) -> Analyzer {
    let mut tree: HashMap<PathBuf, Vec<u8>> = [
        (PathBuf::from("db/schema.rb"), MODEL_SCHEMA.as_bytes().to_vec()),
        (
            PathBuf::from("app/models/application_record.rb"),
            MODEL_BASE_APP_RECORD.as_bytes().to_vec(),
        ),
    ]
    .into_iter()
    .collect();
    for (path, content) in files {
        tree.insert(PathBuf::from(path), content.as_bytes().to_vec());
    }
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest");
    let mut analyzer = Analyzer::new(&app);
    analyzer.analyze(&mut app);
    analyzer
}

fn has_class(analyzer: &Analyzer, name: &str) -> bool {
    analyzer.class_registry().contains_key(&ClassId(Symbol::from(name)))
}

fn collect_emitted_ruby(root: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|ext| ext == "rb") {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((rel, text));
            }
        }
    }
    let mut out = Vec::new();
    let app_dir = root.join("app");
    walk(root, &app_dir, &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn model_class_new_app() -> emit_and_run::Overlay {
    empty_model_app()
        .write("app/models/error.rb", "class Error < StandardError\nend\n")
        .write(
            "app/models/order.rb",
            r##"class Order < ApplicationRecord
  RETENTION = 7

  class CustomBase < StandardError
  end

  FromNested = Class.new(CustomBase)
  Error = Class.new(StandardError)
  Conflict = Class.new(Error)
  Rooted = Class.new(::Error)
  Detailed = Class.new(StandardError) do
    attr_reader :code

    def initialize(msg, code = RETENTION)
      @code = code
      super(msg)
    end
  end

  RETRYABLE = [Conflict, Detailed].freeze

  def verify!(kind)
    raise Conflict, "mismatch" if kind == "conflict"
    raise Detailed.new("stale") if kind == "detailed"
    raise Detailed.new("custom", 42) if kind == "custom"
    raise FromNested, "nested" if kind == "nested"
    raise Rooted, "rooted" if kind == "rooted"
    "ok"
  end

  def check_internally(kind)
    verify!(kind)
  rescue Conflict => e
    "internal-conflict:#{e.message}"
  rescue Detailed => e
    "internal-detailed:#{e.code}:#{e.message}"
  rescue FromNested => e
    "internal-nested:#{e.message}"
  rescue Rooted => e
    "internal-rooted:#{e.message}"
  end
end
"##,
        )
        .write(
            "app/services/order_auditor.rb",
            r##"class OrderAuditor
  def self.audit(order, kind)
    order.verify!(kind)
  rescue Order::Conflict => e
    "external-conflict:#{e.message}"
  rescue Order::Detailed => e
    "external-detailed:#{e.code}:#{e.message}"
  rescue Order::FromNested => e
    "external-nested:#{e.message}"
  rescue Order::Rooted => e
    "external-rooted:#{e.message}"
  end

  def self.summary
    [
      Order::Conflict.superclass.name,
      Order::Error.superclass.name,
      Order::FromNested.superclass.name,
      Order::Rooted.superclass.name,
      Order::RETRYABLE.map(&:name),
    ]
  end
end
"##,
        )
}

const MODEL_CLASS_NEW_ASSERTIONS: &str = r##"order = Order.create!(code: "A1")
internal = [
  order.check_internally("ok"),
  order.check_internally("conflict"),
  order.check_internally("detailed"),
  order.check_internally("custom"),
  order.check_internally("nested"),
  order.check_internally("rooted"),
]
raise internal.inspect unless internal == [
  "ok",
  "internal-conflict:mismatch",
  "internal-detailed:7:stale",
  "internal-detailed:42:custom",
  "internal-nested:nested",
  "internal-rooted:rooted",
]

external = [
  OrderAuditor.audit(order, "conflict"),
  OrderAuditor.audit(order, "detailed"),
  OrderAuditor.audit(order, "custom"),
  OrderAuditor.audit(order, "nested"),
  OrderAuditor.audit(order, "rooted"),
]
raise external.inspect unless external == [
  "external-conflict:mismatch",
  "external-detailed:7:stale",
  "external-detailed:42:custom",
  "external-nested:nested",
  "external-rooted:rooted",
]

summary = OrderAuditor.summary
raise summary.inspect unless summary == [
  "Order::Error",
  "StandardError",
  "Order::CustomBase",
  "Error",
  ["Order::Conflict", "Order::Detailed"],
]
puts "model class new passed"
"##;

#[test]
fn a_model_class_new_constant_is_a_class() {
    let errors = model_class_new_app().check_errors();
    assert!(errors.is_empty(), "{errors:?}");
    let run = model_class_new_app().run_ruby(MODEL_CLASS_NEW_ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("model class new passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_model_class_new_constant_is_a_class_on_spinel() {
    let run = model_class_new_app().run_spinel_with_db(MODEL_CLASS_NEW_ASSERTIONS);
    run.assert_passes();
    assert!(run.stdout.contains("model class new passed"), "{}", run.stdout);
}

#[test]
fn a_module_nested_model_class_new_constant_is_emitted_once() {
    let invoice_src = r##"module Admin
  class Invoice < ApplicationRecord
    Conflict = Class.new(StandardError)

    def verify!
      raise Conflict, "duplicate"
    end

    def self.probe
      new(number: "INV-1").verify!
    rescue Conflict => e
      "caught:#{e.message}:#{Conflict.superclass.name}"
    end
  end
end
"##;
    let analyzer = analyzed_registry(&[("app/models/admin/invoice.rb", invoice_src)]);
    assert!(has_class(&analyzer, "Admin::Invoice::Conflict"));

    let overlay = || empty_model_app().write("app/models/admin/invoice.rb", invoice_src);
    let (emitted, errors) = overlay().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let files = collect_emitted_ruby(&emitted);
    let class_defs: usize = files
        .iter()
        .map(|(_, content)| {
            content
                .lines()
                .filter(|line| line.trim_start().starts_with("class Conflict"))
                .count()
        })
        .sum();
    let const_writes: usize = files
        .iter()
        .map(|(_, content)| {
            content
                .lines()
                .filter(|line| line.trim_start().starts_with("Conflict = Class.new"))
                .count()
        })
        .sum();
    assert_eq!(class_defs, 1, "expected exactly one `class Conflict` definition:\n{files:#?}");
    assert_eq!(const_writes, 0, "expected no duplicate `Conflict = Class.new` constant write:\n{files:#?}");

    let run = overlay().run_ruby(
        r##"got = [Admin::Invoice.probe, Admin::Invoice::Conflict.name]
raise got.inspect unless got == ["caught:duplicate:StandardError", "Admin::Invoice::Conflict"]
"##,
    );
    run.assert_passes();
}

#[test]
fn self_subclassing_class_new_constant_subclasses_outer_constant() {
    let error_src = "class Error < StandardError\nend\n";
    let client_src = r##"class Client
  Error = Class.new(Error)

  def self.lineage
    [Error.name, Error.superclass.name]
  end
end
"##;
    let shipment_src = r##"class Shipment < ApplicationRecord
  Error = Class.new(Error)
  Conflict = Class.new(Error)

  def self.lineage
    [Error.name, Error.superclass.name, Conflict.superclass.name]
  end
end
"##;
    let analyzer = analyzed_registry(&[
        ("app/models/error.rb", error_src),
        ("app/services/client.rb", client_src),
        ("app/models/shipment.rb", shipment_src),
    ]);
    assert!(has_class(&analyzer, "Client::Error"));
    assert!(has_class(&analyzer, "Shipment::Error"));
    assert!(has_class(&analyzer, "Shipment::Conflict"));

    empty_model_app()
        .write("app/models/error.rb", error_src)
        .write("app/services/client.rb", client_src)
        .write("app/models/shipment.rb", shipment_src)
        .run_ruby(
            r##"raise Client.lineage.inspect unless Client.lineage == ["Client::Error", "Error"]
raise Shipment.lineage.inspect unless Shipment.lineage == ["Shipment::Error", "Error", "Shipment::Error"]
"##,
        )
        .assert_passes();
}

#[test]
fn rebound_class_new_constants_are_not_promoted() {
    // 1. Rebound constant in an ActiveRecord model.
    let model_src = r##"class Order < ApplicationRecord
  Conflict = Class.new(StandardError)
  Conflict = "reassigned"
end
"##;
    let analyzer = analyzed_registry(&[("app/models/order.rb", model_src)]);
    assert!(!has_class(&analyzer, "Order::Conflict"));

    let model_overlay = || empty_model_app().write("app/models/order.rb", model_src);
    let (emitted, errors) = model_overlay().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Conflict")),
        "rebound model constant should not emit `class Conflict`:\n{files:#?}"
    );
    model_overlay()
        .run_ruby(
            r##"raise Order::Conflict.upcase.inspect unless Order::Conflict.upcase == "REASSIGNED"
"##,
        )
        .assert_passes();

    // 2. Rebound constant in a library class.
    let lib_src = r##"class Service
  Conflict = Class.new(StandardError)
  Conflict = "reassigned"
end
"##;
    let analyzer = analyzed_registry(&[("app/services/service.rb", lib_src)]);
    assert!(!has_class(&analyzer, "Service::Conflict"));

    let lib_overlay = || empty_model_app().write("app/services/service.rb", lib_src);
    let (emitted, errors) = lib_overlay().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Conflict")),
        "rebound library constant should not emit `class Conflict`:\n{files:#?}"
    );
    lib_overlay()
        .run_ruby(
            r##"raise Service::Conflict.upcase.inspect unless Service::Conflict.upcase == "REASSIGNED"
"##,
        )
        .assert_passes();

    // 3. Rebound constant at top-level file scope (falls back to file_level_constants).
    let file_src = r##"Conflict = Class.new(StandardError)
Conflict = "reassigned"
"##;
    let file_app = roundhouse::ingest::ingest_app_from_tree(
        [
            (PathBuf::from("db/schema.rb"), MODEL_SCHEMA.as_bytes().to_vec()),
            (
                PathBuf::from("app/models/application_record.rb"),
                MODEL_BASE_APP_RECORD.as_bytes().to_vec(),
            ),
            (PathBuf::from("app/services/conflict.rb"), file_src.as_bytes().to_vec()),
        ]
        .into_iter()
        .collect(),
    )
    .expect("ingest");
    assert!(
        file_app
            .library_classes
            .iter()
            .any(|lc| lc.is_file_constants() && lc.constants().any(|(n, _)| n.as_str() == "Conflict")),
        "refused file-level factory should fall back to file_level_constants"
    );
    assert!(
        file_app
            .library_classes
            .iter()
            .all(|lc| lc.is_file_constants() || lc.name.0.as_str() != "Conflict"),
        "rebound file-level constant must not be promoted to a LibraryClass"
    );
    assert!(
        Analyzer::new(&file_app)
            .class_registry()
            .get(&ClassId(Symbol::from("Conflict")))
            .is_none_or(|c| c.parent.is_none()),
        "rebound file-level constant must not register as a StandardError subclass"
    );

    // When another constant precedes it, the FileConstants holder takes that name
    // and `Conflict` is absent from `Analyzer::new(&app).class_registry()` altogether.
    let prefixed_file_src = "MARKER = 1\nConflict = Class.new(StandardError)\nConflict = \"reassigned\"\n";
    let prefixed_analyzer = analyzed_registry(&[("app/services/rebound_constants.rb", prefixed_file_src)]);
    assert!(!has_class(&prefixed_analyzer, "Conflict"));

    let file_overlay = || empty_model_app().write("app/services/conflict.rb", file_src);
    let (emitted, errors) = file_overlay().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:?}");
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Conflict")),
        "rebound file-level constant should not emit `class Conflict`:\n{files:#?}"
    );
    file_overlay()
        .run_ruby(
            r##"raise Conflict.upcase.inspect unless Conflict.upcase == "REASSIGNED"
"##,
        )
        .assert_passes();
}

#[test]
fn transitive_same_body_bare_parent_rebind_refuses_downstream_factories() {
    let outer_error = "class Error < StandardError\nend\n";
    let model_src = r##"class Order < ApplicationRecord
  Error = Class.new(StandardError)
  Conflict = Class.new(Error)
  Deep = Class.new(Conflict)
  Rooted = Class.new(::Error)
  Error = "rebound"
end
"##;
    let lib_src = r##"class Service
  Error = Class.new(StandardError)
  Conflict = Class.new(Error)
  Deep = Class.new(Conflict)
  Rooted = Class.new(::Error)
  Error = "rebound"
end
"##;
    let analyzer = analyzed_registry(&[
        ("app/models/error.rb", outer_error),
        ("app/models/order.rb", model_src),
        ("app/services/service.rb", lib_src),
    ]);
    for name in [
        "Order::Error",
        "Order::Conflict",
        "Order::Deep",
        "Service::Error",
        "Service::Conflict",
        "Service::Deep",
    ] {
        assert!(!has_class(&analyzer, name), "{name} must not be promoted when Error is rebound");
    }
    assert!(has_class(&analyzer, "Order::Rooted"));
    assert!(has_class(&analyzer, "Service::Rooted"));

    let overlay = || {
        empty_model_app()
            .write("app/models/error.rb", outer_error)
            .write("app/models/order.rb", model_src)
            .write("app/services/service.rb", lib_src)
    };
    let (emitted, errors) = overlay().emit(BuildTarget::Ruby);
    let files = collect_emitted_ruby(&emitted);
    for forbidden in ["class Conflict < Error", "class Deep < Conflict", "class Error < StandardError"] {
        // `app/models/error.rb` itself declares the outer `class Error < StandardError`.
        assert!(
            files
                .iter()
                .filter(|(rel, _)| rel != "app/models/error.rb")
                .all(|(_, text)| !text.contains(forbidden)),
            "emitted Ruby must not contain `{forbidden}` outside app/models/error.rb:\n{files:#?}"
        );
    }
    assert!(
        errors.iter().any(|e| e.contains("constant not supported")),
        "expected honest constant-not-supported refusal for rebound bare parents, got: {errors:#?}"
    );
}

#[test]
fn nested_inner_constant_isolation_matches_ruby_scoping() {
    let isolated_src = r##"class Order < ApplicationRecord
  Conflict = Class.new(StandardError)

  class Inner
    Conflict = "inner"
  end

  def self.check
    [Conflict.superclass.name, Inner::Conflict]
  end
end
"##;
    let analyzer = analyzed_registry(&[("app/models/order.rb", isolated_src)]);
    assert!(has_class(&analyzer, "Order::Conflict"));
    empty_model_app()
        .write("app/models/order.rb", isolated_src)
        .run_ruby(r##"raise Order.check.inspect unless Order.check == ["StandardError", "inner"]"##)
        .assert_passes();

    let rebound_from_inner_src = r##"class Order < ApplicationRecord
  Conflict = Class.new(StandardError)

  class Inner
    Order::Conflict = "reassigned"
  end
end
"##;
    let analyzer = analyzed_registry(&[("app/models/order.rb", rebound_from_inner_src)]);
    assert!(!has_class(&analyzer, "Order::Conflict"));
    let (emitted, _) = empty_model_app()
        .write("app/models/order.rb", rebound_from_inner_src)
        .emit(BuildTarget::Ruby);
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Conflict")),
        "qualified inner rebinding must block promotion:\n{files:#?}"
    );
}

#[test]
fn shadowed_class_constant_blocks_bare_class_new_promotion() {
    let model_src = r##"class Order < ApplicationRecord
  Class = Object
  Failure = Class.new(StandardError)
  Rooted = ::Class.new(StandardError)
end
"##;
    let lib_src = r##"class Service
  class Class
  end
  Failure = Class.new(StandardError)
  Rooted = ::Class.new(StandardError)
end
"##;
    let analyzer = analyzed_registry(&[
        ("app/models/order.rb", model_src),
        ("app/services/service.rb", lib_src),
    ]);
    assert!(!has_class(&analyzer, "Order::Failure"));
    assert!(has_class(&analyzer, "Order::Rooted"));
    assert!(!has_class(&analyzer, "Service::Failure"));
    assert!(has_class(&analyzer, "Service::Rooted"));

    let (emitted, _) = empty_model_app()
        .write("app/models/order.rb", model_src)
        .write("app/services/service.rb", lib_src)
        .emit(BuildTarget::Ruby);
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Failure")),
        "shadowed `Class` must prevent `Failure` promotion:\n{files:#?}"
    );
}

#[test]
fn def_on_other_receiver_inside_class_new_block_is_not_promoted() {
    let other_src = "module Other\nend\n";
    let model_src = r##"class Order < ApplicationRecord
  Bad = Class.new(StandardError) do
    def Other.x = 1
  end
  BadPrivate = Class.new(StandardError) do
    private
    def Other.y = 2
  end
end
"##;
    let lib_src = r##"class Service
  Bad = Class.new(StandardError) do
    def Other.x = 1
  end
end
"##;
    let analyzer = analyzed_registry(&[
        ("app/services/other.rb", other_src),
        ("app/models/order.rb", model_src),
        ("app/services/service.rb", lib_src),
    ]);
    assert!(!has_class(&analyzer, "Order::Bad"));
    assert!(!has_class(&analyzer, "Order::BadPrivate"));
    assert!(!has_class(&analyzer, "Service::Bad"));

    let (emitted, _) = empty_model_app()
        .write("app/services/other.rb", other_src)
        .write("app/models/order.rb", model_src)
        .write("app/services/service.rb", lib_src)
        .emit(BuildTarget::Ruby);
    let files = collect_emitted_ruby(&emitted);
    assert!(
        files.iter().all(|(_, text)| !text.contains("class Bad")),
        "factory block with `def Other.x` must not promote:\n{files:#?}"
    );
}

#[test]
fn model_class_new_constant_named_json_records_lexical_shadow() {
    let memo_src = r##"class Memo < ApplicationRecord
  JSON = Class.new(StandardError)

  def self.check
    raise JSON, "bad json"
  rescue JSON => e
    "caught:#{e.message}:#{JSON.name}"
  end
end
"##;
    let analyzer = analyzed_registry(&[("app/models/memo.rb", memo_src)]);
    assert!(has_class(&analyzer, "Memo::JSON"));

    empty_model_app()
        .write("app/models/memo.rb", memo_src)
        .run_ruby(
            r##"got = Memo.check
raise got.inspect unless got == "caught:bad json:Memo::JSON"
"##,
        )
        .assert_passes();
}
