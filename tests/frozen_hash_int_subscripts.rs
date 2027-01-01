//! Frozen Hash constant integer subscript folding (`CONST[:key]` and
//! `CONST.fetch(:key)`) and `ConstTaint` index-write tainting (`+=`, `||=`,
//! `&&=`, multi-assign / `rescue` / `for` `IndexTargetNode`).

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::dialect::{InclusionRange, ValidationRule};
use roundhouse::expr::Literal;
use roundhouse::ingest::{ingest_app_from_tree, survey};

const SCHEMA: &str = "ActiveRecord::Schema.define do
  create_table \"widgets\", force: :cascade do |t|
    t.string \"title\"
    t.string \"body\"
    t.string \"text\"
    t.string \"name\"
    t.string \"code\"
    t.string \"kind\"
    t.string \"mode\"
    t.string \"shade\"
    t.string \"label\"
    t.string \"note\"
    t.string \"email\"
    t.string \"category\"
    t.string \"slug\"
    t.string \"description\"
    t.string \"alias_frozen\"
    t.string \"frozen_num\"
    t.string \"good_title\"
  end
  create_table \"vehicles\", force: :cascade do |t|
    t.string \"type\"
    t.string \"title\"
    t.string \"body\"
    t.string \"label\"
    t.string \"code\"
    t.string \"note\"
  end
end
";

fn ingest(files: &[(&str, &str)]) -> (roundhouse::App, Vec<String>) {
    let mut tree: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    tree.insert(PathBuf::from("db/schema.rb"), SCHEMA.as_bytes().to_vec());
    tree.insert(
        PathBuf::from("app/models/application_record.rb"),
        b"class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n".to_vec(),
    );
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
            roundhouse::dialect::ModelBodyItem::Validation { validation, .. }
                if validation.attribute.as_str() == attr =>
            {
                Some(&validation.rules)
            }
            _ => None,
        })
        .flatten()
        .collect()
}

fn length_max(app: &roundhouse::App, model: &str, attr: &str) -> Option<u32> {
    rules(app, model, attr).into_iter().find_map(|rule| match rule {
        ValidationRule::Length { max, .. } => *max,
        _ => None,
    })
}

#[test]
fn active_record_model_folds_frozen_hash_subscripts_arithmetic_ranges_lists_and_aliases() {
    let (app, gaps) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  MAX_LENGTHS = { title: 120, body: 500 }.freeze
  ALIAS_LIMITS = MAX_LENGTHS
  FROZEN_ALIAS = MAX_LENGTHS.freeze
  TITLE_MAX = MAX_LENGTHS[:title]
  SHAREABLE_FROZEN = Ractor.make_shareable({ slug: 64 }.freeze)

  validates :title, length: { maximum: MAX_LENGTHS[:title], message: "max #{MAX_LENGTHS[:title]}" }
  validates :body, length: { maximum: MAX_LENGTHS.fetch(:body) }
  validates :text, length: { maximum: MAX_LENGTHS[:title] + 1 }
  validates :name, length: { in: 1..MAX_LENGTHS[:title] }
  validates :code, length: { maximum: TITLE_MAX }
  validates :kind, inclusion: { in: [MAX_LENGTHS[:title], MAX_LENGTHS[:body]] }
  validates :mode, numericality: { less_than_or_equal_to: MAX_LENGTHS[:title], greater_than: -MAX_LENGTHS[:title] }
  validates :shade, numericality: { in: 1..MAX_LENGTHS[:title] }
  validates :label, length: { maximum: ALIAS_LIMITS[:title] }
  validates :note, length: { maximum: (MAX_LENGTHS)[:title] }
  validates :email, length: { maximum: MAX_LENGTHS.freeze[:title] }
  validates :category, length: { maximum: MAX_LENGTHS[:title].freeze }
  validates :slug, length: { maximum: SHAREABLE_FROZEN[:slug] }
  validates :alias_frozen, length: { maximum: FROZEN_ALIAS[:body] }
  validates :frozen_num, numericality: { less_than_or_equal_to: MAX_LENGTHS[:title].freeze }
end
"#,
    )]);

    assert!(
        matches!(
            rules(&app, "Widget", "title").as_slice(),
            [ValidationRule::Length { max: Some(120), message: Some(msg), .. }] if msg == "max 120"
        ),
        "title: {:?} {gaps:?}",
        rules(&app, "Widget", "title")
    );
    assert_eq!(length_max(&app, "Widget", "body"), Some(500));
    assert_eq!(length_max(&app, "Widget", "text"), Some(121));
    assert!(
        matches!(
            rules(&app, "Widget", "name").as_slice(),
            [ValidationRule::Length { min: Some(1), max: Some(120), .. }]
        ),
        "name: {:?}",
        rules(&app, "Widget", "name")
    );
    assert_eq!(length_max(&app, "Widget", "code"), Some(120));
    assert!(
        matches!(
            rules(&app, "Widget", "kind").as_slice(),
            [ValidationRule::Inclusion { values, range: None }]
                if values == &vec![Literal::Int { value: 120 }, Literal::Int { value: 500 }]
        ),
        "kind: {:?}",
        rules(&app, "Widget", "kind")
    );
    assert!(
        matches!(
            rules(&app, "Widget", "mode").as_slice(),
            [ValidationRule::Numericality {
                lte: Some(120.0),
                gt: Some(-120.0),
                ..
            }]
        ),
        "mode: {:?}",
        rules(&app, "Widget", "mode")
    );
    assert!(
        matches!(
            rules(&app, "Widget", "shade").as_slice(),
            [ValidationRule::Numericality {
                in_range: Some(InclusionRange { begin: 1.0, end: 120.0, exclusive: false }),
                ..
            }]
        ),
        "shade: {:?}",
        rules(&app, "Widget", "shade")
    );
    assert_eq!(length_max(&app, "Widget", "label"), Some(120));
    assert_eq!(length_max(&app, "Widget", "note"), Some(120));
    assert_eq!(length_max(&app, "Widget", "email"), Some(120));
    assert_eq!(length_max(&app, "Widget", "category"), Some(120));
    assert_eq!(length_max(&app, "Widget", "slug"), Some(64));
    assert_eq!(length_max(&app, "Widget", "alias_frozen"), Some(500));
    // Honest scope note: `int_expr()` does not strip `.freeze`, so `MAX[:title].freeze`
    // folds in `length:` (`scalar()`) but is not statically folded into `lte:` in `numericality:`.
    assert!(
        matches!(
            rules(&app, "Widget", "frozen_num").as_slice(),
            [ValidationRule::Numericality { lte: None, read_bounds, .. }] if !read_bounds.is_empty()
        ),
        "frozen_num must not statically fold via int_expr: {:?}",
        rules(&app, "Widget", "frozen_num")
    );
}

#[test]
fn tableless_active_model_under_app_values_folds_frozen_hash_subscripts() {
    let (app, gaps) = ingest(&[(
        "app/values/notification.rb",
        r#"class Notification
  include ActiveModel::Model

  MAX_LENGTHS = { title: 120, body: 500, path: 512 }.freeze

  attr_accessor :title, :body, :path

  validates :title, presence: true, length: { maximum: MAX_LENGTHS[:title] }
  validates :body, length: { maximum: MAX_LENGTHS.fetch(:body) }
  validates :path, length: { in: 1..MAX_LENGTHS[:path] }
end
"#,
    )]);

    assert_eq!(length_max(&app, "Notification", "title"), Some(120));
    assert_eq!(length_max(&app, "Notification", "body"), Some(500));
    assert!(
        matches!(
            rules(&app, "Notification", "path").as_slice(),
            [ValidationRule::Length { min: Some(1), max: Some(512), .. }]
        ),
        "path: {:?}",
        rules(&app, "Notification", "path")
    );
    assert!(
        !gaps.iter().any(|g| g.contains("notification.rb")),
        "expected no gaps on app/values/notification.rb: {gaps:?}"
    );
}

#[test]
fn sti_subclass_folds_own_frozen_hash_and_refuses_inherited_escaped_and_foreign() {
    let (app, _gaps) = ingest(&[
        (
            "app/models/shared_limits.rb",
            "module SharedLimits\n  MAX_LENGTHS = { note: 33 }.freeze\nend\n",
        ),
        (
            "app/models/vehicle.rb",
            "class Vehicle < ApplicationRecord\n  PARENT_LIMITS = { label: 77 }.freeze\nend\n",
        ),
        (
            "app/models/car.rb",
            r#"class Car < Vehicle
  MAX_LENGTHS = { title: 40, body: 80 }.freeze
  ESCAPED = { code: 10 }.freeze

  validates :title, length: { maximum: MAX_LENGTHS[:title] }
  validates :body, length: { maximum: MAX_LENGTHS.fetch(:body) }
  validates :label, length: { maximum: PARENT_LIMITS[:label] }
  validates :code, length: { maximum: ESCAPED[:code] }
  validates :note, length: { maximum: SharedLimits::MAX_LENGTHS[:note] }

  def read_code
    limit = ESCAPED[:code]
    limit
  end
end
"#,
        ),
    ]);

    assert_eq!(length_max(&app, "Vehicle", "title"), Some(40));
    assert_eq!(length_max(&app, "Vehicle", "body"), Some(80));
    assert!(
        rules(&app, "Vehicle", "label").is_empty(),
        "inherited parent Hash constant must not fold: {:?}",
        rules(&app, "Vehicle", "label")
    );
    assert!(
        rules(&app, "Vehicle", "code").is_empty(),
        "element-escaped constant on collect-only STI path must not fold: {:?}",
        rules(&app, "Vehicle", "code")
    );
    assert!(
        rules(&app, "Vehicle", "note").is_empty(),
        "foreign constant on collect-only STI path must not fold: {:?}",
        rules(&app, "Vehicle", "note")
    );
}

#[test]
fn concern_included_folds_own_frozen_hash_and_refuses_escaped_and_foreign() {
    let (app, _gaps) = ingest(&[
        (
            "app/models/shared_limits.rb",
            "module SharedLimits\n  MAX_LENGTHS = { note: 33 }.freeze\nend\n",
        ),
        (
            "app/models/concerns/limit_bounded.rb",
            r#"module LimitBounded
  extend ActiveSupport::Concern

  MAX_LENGTHS = { description: 150, kind: 30 }.freeze
  ESCAPED = { label: 20 }.freeze

  included do
    validates :description, length: { maximum: MAX_LENGTHS[:description] }
    validates :kind, length: { maximum: MAX_LENGTHS.fetch(:kind) }
    validates :label, length: { maximum: ESCAPED[:label] }
    validates :note, length: { maximum: SharedLimits::MAX_LENGTHS[:note] }
  end

  def read_label
    limit = ESCAPED[:label]
    limit
  end
end
"#,
        ),
        (
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  MAX_LENGTHS = { description: 99 }.freeze
  include LimitBounded
end
"#,
        ),
    ]);

    assert_eq!(
        length_max(&app, "Widget", "description"),
        Some(150),
        "concern's own 150 must win over includer's 99"
    );
    assert_eq!(length_max(&app, "Widget", "kind"), Some(30));
    assert!(
        rules(&app, "Widget", "label").is_empty(),
        "element-escaped constant on collect-only concern path must not fold: {:?}",
        rules(&app, "Widget", "label")
    );
    assert!(
        rules(&app, "Widget", "note").is_empty(),
        "foreign constant on collect-only concern path must not fold: {:?}",
        rules(&app, "Widget", "note")
    );
}

#[test]
fn same_class_element_escaped_and_cross_file_frozen_hashes_fold() {
    let (app, gaps) = ingest(&[
        (
            "app/models/shared_limits.rb",
            r#"module SharedLimits
  UNTOUCHED = { title: 120 }.freeze
  ESCAPED = { body: 500 }.freeze
  PASSED = { code: 64 }.freeze

  def self.read_body
    limit = ESCAPED[:body]
    limit
  end
end
"#,
        ),
        (
            "app/services/limit_reader.rb",
            "class LimitReader\n  def self.limits\n    h = SharedLimits::PASSED\n    h\n  end\nend\n",
        ),
        (
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  OWN_ESCAPED = { name: 88 }.freeze

  validates :name, length: { maximum: OWN_ESCAPED[:name] }
  validates :title, length: { maximum: SharedLimits::UNTOUCHED[:title] }
  validates :body, length: { maximum: SharedLimits::ESCAPED.fetch(:body) }
  validates :code, length: { maximum: SharedLimits::PASSED[:code] }

  def name_limit
    limit = OWN_ESCAPED[:name]
    limit
  end
end
"#,
        ),
    ]);

    assert_eq!(length_max(&app, "Widget", "name"), Some(88), "{gaps:?}");
    assert_eq!(length_max(&app, "Widget", "title"), Some(120), "{gaps:?}");
    assert_eq!(length_max(&app, "Widget", "body"), Some(500), "{gaps:?}");
    assert_eq!(length_max(&app, "Widget", "code"), Some(64), "{gaps:?}");
    assert!(!gaps.iter().any(|g| g.contains("widget.rb")), "{gaps:?}");
}

#[test]
fn mixed_values_key_identity_and_duplicate_keys() {
    let (app, _gaps) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  MIXED = { title: 120, label: "ok", flag: true }.freeze
  KEYS = {
    title: 120,
    "title" => 999,
    1 => 10,
    "1" => 20,
    1.0 => 30,
    true => 40,
    false => 50,
    nil => 60,
    -0.0 => 70
  }.freeze
  DUP = { a: 1, a: 2 }.freeze
  DUP_OVERWRITE = { a: 1, a: "str", b: 3 }.freeze
  DUP_FLOAT = { -0.0 => 1, 0.0 => 2 }.freeze

  validates :title, length: { maximum: MIXED[:title] }
  validates :label, length: { maximum: MIXED[:label] }
  validates :note, length: { maximum: MIXED[:flag] }

  validates :body, length: { maximum: KEYS[:title] }
  validates :text, length: { maximum: KEYS["title"] }
  validates :name, length: { maximum: KEYS[1] }
  validates :code, length: { maximum: KEYS["1"] }
  validates :kind, length: { maximum: KEYS[1.0] }
  validates :mode, length: { maximum: KEYS[true] }
  validates :shade, length: { maximum: KEYS[false] }
  validates :email, length: { maximum: KEYS[nil] }
  validates :category, length: { maximum: KEYS[0.0] }
  validates :slug, length: { maximum: KEYS[(:title)] }
  validates :description, length: { maximum: KEYS["title".freeze] }

  validates :alias_frozen, length: { maximum: DUP[:a] }
  validates :frozen_num, length: { maximum: DUP_OVERWRITE[:b] }
end
"#,
    )]);

    assert_eq!(length_max(&app, "Widget", "title"), Some(120));
    assert!(rules(&app, "Widget", "label").is_empty());
    assert!(rules(&app, "Widget", "note").is_empty());

    assert_eq!(length_max(&app, "Widget", "body"), Some(120));
    assert_eq!(length_max(&app, "Widget", "text"), Some(999));
    assert_eq!(length_max(&app, "Widget", "name"), Some(10));
    assert_eq!(length_max(&app, "Widget", "code"), Some(20));
    assert_eq!(length_max(&app, "Widget", "kind"), Some(30));
    assert_eq!(length_max(&app, "Widget", "mode"), Some(40));
    assert_eq!(length_max(&app, "Widget", "shade"), Some(50));
    assert_eq!(length_max(&app, "Widget", "email"), Some(60));
    assert_eq!(length_max(&app, "Widget", "category"), Some(70));
    assert_eq!(length_max(&app, "Widget", "slug"), Some(120));
    assert_eq!(length_max(&app, "Widget", "description"), Some(999));
    assert_eq!(length_max(&app, "Widget", "alias_frozen"), Some(2));
    assert_eq!(length_max(&app, "Widget", "frozen_num"), Some(3));

    // Duplicate key overwriting Some(i64) with None must NOT fold stale 1,
    // and duplicate `-0.0` / `0.0` keeps last (2).
    let (app2, _) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  OVERWRITE = { a: 1, a: "str", b: 3 }.freeze
  ALL_OVERWRITTEN = { a: 1, a: "str" }.freeze
  DUP_FLOAT = { -0.0 => 1, 0.0 => 2 }.freeze

  validates :title, length: { maximum: OVERWRITE[:a] }
  validates :body, length: { maximum: ALL_OVERWRITTEN[:a] }
  validates :code, length: { maximum: DUP_FLOAT[-0.0] }
end
"#,
    )]);
    assert!(rules(&app2, "Widget", "title").is_empty());
    assert!(rules(&app2, "Widget", "body").is_empty());
    assert_eq!(length_max(&app2, "Widget", "code"), Some(2));
}

#[test]
fn unfrozen_hashes_and_non_literal_constructors_do_not_fold() {
    let (app, _gaps) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  GOOD = { title: 120 }.freeze
  UNFROZEN = { title: 120 }
  LATER_FROZEN = UNFROZEN.freeze
  SHAREABLE_NO_FREEZE = Ractor.make_shareable({ title: 120 })
  HASH_NEW = Hash.new(10).freeze
  INDIFFERENT = { title: 120 }.with_indifferent_access.freeze
  MERGED = { title: 120 }.merge(body: 500).freeze

  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: UNFROZEN[:title] }
  validates :body, length: { maximum: UNFROZEN.fetch(:title) }
  validates :text, length: { maximum: LATER_FROZEN[:title] }
  validates :name, length: { maximum: SHAREABLE_NO_FREEZE[:title] }
  validates :code, length: { maximum: HASH_NEW[:title] }
  validates :kind, length: { maximum: INDIFFERENT[:title] }
  validates :mode, length: { maximum: MERGED[:title] }
end
"#,
    )]);

    assert_eq!(length_max(&app, "Widget", "good_title"), Some(120));
    for attr in ["title", "body", "text", "name", "code", "kind", "mode"] {
        assert!(
            rules(&app, "Widget", attr).is_empty(),
            "{attr} must not fold: {:?}",
            rules(&app, "Widget", attr)
        );
    }
}

#[test]
fn index_write_taint_blocks_stale_hash_folding() {
    let (app, _gaps) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  H_OP = { "a" => 1 }
  H_OR = { "a" => 1 }
  H_AND = { "a" => 1 }
  H_MULTI = { "a" => 1 }
  H_RESCUE = { "a" => 1 }
  H_FOR = { "a" => 1 }
  H_RHS = { "a" => 1 }
  OTHER = %w[x]
  H_NESTED = { "nested" => { "k" => 1 } }

  validates :title, inclusion: { in: H_OP.keys }
  validates :body, inclusion: { in: H_OR.keys }
  validates :text, inclusion: { in: H_AND.keys }
  validates :name, inclusion: { in: H_MULTI.keys }
  validates :code, inclusion: { in: H_RESCUE.keys }
  validates :kind, inclusion: { in: H_FOR.keys }
  validates :mode, inclusion: { in: H_RHS.keys }
  validates :shade, inclusion: { in: OTHER }
  validates :note, inclusion: { in: H_NESTED.keys }

  def mutate_all
    H_OP["a"] += 10
    H_OR["b"] ||= 2
    H_AND["a"] &&= 2
    H_MULTI["a"], x = 9, 1
    begin
      raise "err"
    rescue => H_RESCUE["a"]
    end
    for H_FOR["a"] in [1]
    end
    H_RHS["a"] ||= (OTHER << "y")
    H_NESTED["nested"]["k"] += 1
    x
  end
end
"#,
    )]);

    // `shade` (`OTHER`) verifies that overriding `visit_index_or_write_node`
    // still delegates to `ruby_prism::visit_index_or_write_node` so RHS
    // expressions (`OTHER << "y"`) remain traversed and tainted.
    for attr in ["title", "body", "text", "name", "code", "kind", "mode", "shade"] {
        assert!(
            !rules(&app, "Widget", attr)
                .iter()
                .any(|r| matches!(r, ValidationRule::Inclusion { .. })),
            "{attr} must not fold to a static Inclusion list when tainted by index write: {:?}",
            rules(&app, "Widget", attr)
        );
    }
    // `H_NESTED["nested"]["k"] += 1` has `reads_an_element(&recv) == true`,
    // so `H_NESTED` is placed in `element_escapes` only (keys still safe).
    assert!(
        matches!(
            rules(&app, "Widget", "note").as_slice(),
            [ValidationRule::Inclusion { values, .. }] if values == &vec![Literal::Str { value: "nested".into() }]
        ),
        "nested index-write should keep element-only key fold: {:?}",
        rules(&app, "Widget", "note")
    );
}

#[test]
fn strict_key_and_call_shape_refusals() {
    // Valid Ruby escape sequences producing invalid-UTF-8 byte strings (`"\xff"`, `"\xfe"`):
    // Prism parses the file cleanly, and `strict_hash_int_key` rejects non-ASCII bytes.
    let (app_invalid, _) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  GOOD = { title: 120 }.freeze
  BAD_BYTES = { "\xff" => 1, "\xfe" => 2, title: 120 }.freeze

  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: BAD_BYTES["\xff"] }
  validates :body, length: { maximum: BAD_BYTES[:title] }
end
"#,
    )]);
    assert_eq!(length_max(&app_invalid, "Widget", "good_title"), Some(120));
    assert!(rules(&app_invalid, "Widget", "title").is_empty());
    assert!(rules(&app_invalid, "Widget", "body").is_empty());

    // `# encoding: binary` vs UTF-8 within one file and across files, plus non-ASCII UTF-8 keys.
    let (app_enc, _) = ingest(&[
        (
            "app/models/shared_bin.rb",
            "# encoding: binary\nmodule SharedBin\n  LIMITS = { \"\\xc3\\xa9\" => 10, :\"\\xc3\\xa9\" => 20 }.freeze\nend\n",
        ),
        (
            "app/models/widget.rb",
            r#"# encoding: binary
class Widget < ApplicationRecord
  GOOD = { title: 120 }.freeze
  BIN_HASH = { "\xc3\xa9" => 1, "\u00e9" => 2 }.freeze
  BIN_SYM = { :"\xc3\xa9" => 1, :"\u00e9" => 2 }.freeze

  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: BIN_HASH["\xc3\xa9"] }
  validates :body, length: { maximum: BIN_SYM[:"\xc3\xa9"] }
  validates :code, length: { maximum: SharedBin::LIMITS["\xc3\xa9"] }
end
"#,
        ),
    ]);
    assert_eq!(length_max(&app_enc, "Widget", "good_title"), Some(120));
    for attr in ["title", "body", "code"] {
        assert!(rules(&app_enc, "Widget", attr).is_empty(), "binary key {attr} must not fold");
    }

    let (app_utf8_cross, _) = ingest(&[
        (
            "app/models/shared_bin.rb",
            "# encoding: binary\nmodule SharedBin\n  LIMITS = { \"\\xc3\\xa9\" => 10 }.freeze\nend\n",
        ),
        (
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  GOOD = { title: 120 }.freeze\n  UTF8_NON_ASCII = { \"é\" => 1, title: 120 }.freeze\n  UTF8_SYM = { :\"é\" => 1, title: 120 }.freeze\n  validates :good_title, length: { maximum: GOOD[:title] }\n  validates :title, length: { maximum: SharedBin::LIMITS[\"é\"] }\n  validates :body, length: { maximum: UTF8_NON_ASCII[:title] }\n  validates :code, length: { maximum: UTF8_SYM[:title] }\nend\n",
        ),
    ]);
    assert_eq!(length_max(&app_utf8_cross, "Widget", "good_title"), Some(120));
    for attr in ["title", "body", "code"] {
        assert!(rules(&app_utf8_cross, "Widget", attr).is_empty(), "non-ASCII key {attr} must not fold");
    }

    // Duration keys, Class/Module keys, dynamic/splat keys, missing keys, bad fetch/subscript shapes.
    let (app_shapes, _) = ingest(&[
        ("app/models/foo.rb", "class Foo\nend\n"),
        (
            "app/models/shared_cls.rb",
            "module SharedCls\n  LIMITS = { Foo => 10 }.freeze\nend\n",
        ),
        (
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  DUR_MIX = { 600 => 1, 10.minutes => 2 }.freeze
  DUR_ONLY = { 10.minutes => 3 }.freeze
  CLS_HASH = { Foo => 10 }.freeze
  DYN_KEY = { dyn_key => 1, title: 120 }.freeze
  BASE = { other: 5 }.freeze
  SPLAT_HASH = { **BASE, title: 120 }.freeze
  GOOD = { title: 120 }.freeze

  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: DUR_MIX[600] }
  validates :body, length: { maximum: DUR_ONLY[600] }
  validates :text, length: { maximum: DUR_ONLY[10.minutes] }
  validates :name, length: { maximum: CLS_HASH[Foo] }
  validates :code, length: { maximum: SharedCls::LIMITS[::Foo] }
  validates :kind, length: { maximum: DYN_KEY[:title] }
  validates :mode, length: { maximum: SPLAT_HASH[:title] }
  validates :shade, length: { maximum: GOOD[:missing] }
  validates :label, length: { maximum: GOOD.fetch(:missing) }
  validates :note, length: { maximum: GOOD.fetch(:title, 10) }
  validates :email, length: { maximum: GOOD.fetch(:title) { 10 } }
  validates :category, length: { maximum: GOOD[*args] }
  validates :slug, length: { maximum: GOOD[title: 1] }
  validates :description, length: { maximum: GOOD&.[](:title) }
  validates :alias_frozen, length: { maximum: GOOD&.fetch(:title) }
end
"#,
        ),
    ]);

    assert_eq!(length_max(&app_shapes, "Widget", "good_title"), Some(120));
    for attr in [
        "title",
        "body",
        "text",
        "name",
        "code",
        "kind",
        "mode",
        "shade",
        "label",
        "note",
        "email",
        "category",
        "slug",
        "description",
        "alias_frozen",
    ] {
        assert!(
            rules(&app_shapes, "Widget", attr).is_empty(),
            "{attr} must not fold: {:?}",
            rules(&app_shapes, "Widget", attr)
        );
    }
}

#[test]
fn rebound_const_set_and_boot_mutated_constants_do_not_fold() {
    // 1. Same-class rebound twice and conditional write.
    let (app_rebound, _) = ingest(&[(
        "app/models/widget.rb",
        r#"class Widget < ApplicationRecord
  GOOD = { title: 120 }.freeze
  REBOUND = { title: 120 }.freeze
  REBOUND = { title: 50 }.freeze
  if ENV["WIDE"]
    COND = { body: 500 }.freeze
  end

  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: REBOUND[:title] }
  validates :body, length: { maximum: COND[:body] }
end
"#,
    )]);
    assert_eq!(length_max(&app_rebound, "Widget", "good_title"), Some(120));
    assert!(rules(&app_rebound, "Widget", "title").is_empty());
    assert!(rules(&app_rebound, "Widget", "body").is_empty());

    // 2. Foreign `const_set` invalidates both untainted and element-escaped constants.
    let (app_const_set, _) = ingest(&[
        (
            "app/models/shared_limits.rb",
            "module SharedLimits\n  MAX_LENGTHS = { title: 120 }.freeze\n  ESCAPED = { body: 500 }.freeze\n  def self.read\n    x = ESCAPED[:body]\n    x\n  end\nend\n",
        ),
        (
            "app/services/patcher.rb",
            "class Patcher\n  def self.swap\n    SharedLimits.const_set(:MAX_LENGTHS, { title: 10 }.freeze)\n    SharedLimits.const_set(:ESCAPED, { body: 10 }.freeze)\n  end\nend\n",
        ),
        (
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\n  GOOD = { title: 120 }.freeze\n  validates :good_title, length: { maximum: GOOD[:title] }\n  validates :title, length: { maximum: SharedLimits::MAX_LENGTHS[:title] }\n  validates :body, length: { maximum: SharedLimits::ESCAPED[:body] }\nend\n",
        ),
    ]);
    assert_eq!(length_max(&app_const_set, "Widget", "good_title"), Some(120));
    assert!(rules(&app_const_set, "Widget", "title").is_empty());
    assert!(rules(&app_const_set, "Widget", "body").is_empty());

    // 3. Boot initializer mutation invalidates foreign and element-escaped constants.
    let (app_boot, _) = ingest(&[
        (
            "app/models/shared_limits.rb",
            "module SharedLimits\n  MAX_LENGTHS = { title: 120 }.freeze\nend\n",
        ),
        (
            "config/initializers/override_limits.rb",
            "SharedLimits::MAX_LENGTHS = { title: 10 }.freeze\nWidget::OWN_ESCAPED = { body: 10 }.freeze\n",
        ),
        (
            "app/models/widget.rb",
            r#"class Widget < ApplicationRecord
  GOOD = { title: 120 }.freeze
  OWN_ESCAPED = { body: 500 }.freeze
  validates :good_title, length: { maximum: GOOD[:title] }
  validates :title, length: { maximum: SharedLimits::MAX_LENGTHS[:title] }
  validates :body, length: { maximum: OWN_ESCAPED[:body] }
  def read_body
    x = OWN_ESCAPED[:body]
    x
  end
end
"#,
        ),
    ]);
    assert_eq!(length_max(&app_boot, "Widget", "good_title"), Some(120));
    assert!(rules(&app_boot, "Widget", "title").is_empty());
    assert!(rules(&app_boot, "Widget", "body").is_empty());
}
