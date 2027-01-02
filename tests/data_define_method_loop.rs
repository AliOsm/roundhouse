//! `CONST.each { |x| define_method(:"#{x}?") { … } }` in a `Data.define`
//! block: Ruby runs the block on the new class, so the loop defines the
//! class's methods, one per element of the enclosing body's literal constant.

use std::collections::HashMap;
use std::path::PathBuf;

const NESTED: &str = r##"class Preparation
  STATES = %w[done running failed pending].freeze

  Step = Data.define(:name, :state) do
    STATES.each { |state| define_method(:"#{state}?") { self.state == state } }

    def to_h
      { "name" => name, "state" => state }
    end
  end
end
"##;

fn ingest(source: &str, path: &str) -> roundhouse::App {
    let tree = HashMap::from([(PathBuf::from(path), source.as_bytes().to_vec())]);
    roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest")
}

#[test]
fn a_constant_loop_in_a_nested_data_block_defines_one_method_per_element() {
    for path in ["app/models/preparation.rb", "lib/preparation.rb"] {
        let app = ingest(NESTED, path);
        let step = app.library_classes.iter().find(|c| c.name.0.as_str() == "Preparation::Step")
            .unwrap_or_else(|| panic!("{path}: no Preparation::Step"));
        let names: Vec<_> = step.methods().map(|m| m.name.as_str().to_string()).collect();
        for name in ["done?", "running?", "failed?", "pending?", "to_h"] {
            assert!(names.iter().any(|n| n == name), "{path}: {names:?}");
        }
    }
}

fn errors(app: &mut roundhouse::App) -> Vec<roundhouse::diagnostic::Diagnostic> {
    roundhouse::session::analyze_and_lower(app);
    roundhouse::analyze::diagnose(app)
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == roundhouse::diagnostic::Severity::Error)
        .collect()
}

#[test]
fn the_unrolled_predicates_analyze_without_errors_and_emit_as_defs() {
    for path in ["app/models/preparation.rb", "lib/preparation.rb"] {
        let mut app = ingest(NESTED, path);
        let diagnostics = errors(&mut app);
        assert!(diagnostics.is_empty(), "{path}: {diagnostics:?}");
        let files = roundhouse::emit::ruby::emit_library(&app);
        let ruby = &files.iter().find(|f| f.path.to_string_lossy().ends_with("preparation.rb")).unwrap().content;
        for state in ["done", "running", "failed", "pending"] {
            assert!(ruby.contains(&format!("def {state}?")), "{path}: {ruby}");
        }
        assert!(!ruby.contains("define_method"), "{path}: {ruby}");
        assert_eq!(ruby.matches("Data.define").count(), 1, "{path}: {ruby}");
    }
}

fn refusal(source: &str) -> String {
    let tree = HashMap::from([(PathBuf::from("app/models/preparation.rb"), source.as_bytes().to_vec())]);
    match roundhouse::ingest::ingest_app_from_tree(tree) {
        Err(err) => err.to_string(),
        Ok(mut app) => format!("{:?}", errors(&mut app)),
    }
}

/// What the unroll cannot prove stays the refusal it was: a constant whose
/// value is not a literal, and a loop a bare `private` would reach into.
#[test]
fn loops_the_unroll_cannot_prove_stay_refused() {
    for source in [
        NESTED.replace("%w[done running failed pending].freeze", "Kinds.all"),
        NESTED.replace("  Step = Data.define(:name, :state) do\n", "  Step = Data.define(:name, :state) do\n    private\n"),
    ] {
        let message = refusal(&source);
        assert!(message.contains("Data.define blocks support only"), "{source}: {message}");
    }
}

#[test]
fn data_define_block_in_singleton_class_is_refused() {
    let source = r##"class Holder
  class << self
    STATES = %w[ready].freeze
    Item = Data.define(:name) do
      STATES.each { |s| define_method(:"#{s}?") { name == s } }
    end
  end
end
"##;
    let message = refusal(source);
    assert!(
        message.contains("class << self"),
        "expected singleton Data.define refusal, got: {message}"
    );
}

#[test]
fn implicit_private_hooks_keep_private_visibility_when_unrolled() {
    let source = r##"class Hooks
  NAMES = %i[initialize_copy initialize_dup].freeze

  Item = Data.define(:name) do
    NAMES.each { |hook| define_method(hook) { |_other| nil } }
  end
end
"##;
    let mut app = ingest(source, "app/models/hooks.rb");
    let diagnostics = errors(&mut app);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let item = app
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "Hooks::Item")
        .expect("Hooks::Item");
    for hook in ["initialize_copy", "initialize_dup"] {
        let m = item
            .methods()
            .find(|m| m.name.as_str() == hook)
            .unwrap_or_else(|| panic!("missing {hook}"));
        assert_eq!(m.visibility, roundhouse::dialect::MethodVisibility::Private, "{hook}");
    }
    let files = roundhouse::emit::ruby::emit_library(&app);
    let ruby = &files.iter().find(|f| f.path.to_string_lossy().ends_with("hooks.rb")).unwrap().content;
    assert!(!ruby.contains("public :initialize_copy"), "{ruby}");
    assert!(ruby.contains("private :initialize_copy"), "{ruby}");
}

fn ingest_tree(files: &[(&str, &str)]) -> Result<roundhouse::App, roundhouse::ingest::IngestError> {
    let tree: HashMap<PathBuf, Vec<u8>> = files
        .iter()
        .map(|(path, source)| (PathBuf::from(path), source.as_bytes().to_vec()))
        .collect();
    roundhouse::ingest::ingest_app_from_tree(tree)
}

fn refusal_tree(files: &[(&str, &str)]) -> String {
    match ingest_tree(files) {
        Err(err) => err.to_string(),
        Ok(mut app) => format!("{:?}", errors(&mut app)),
    }
}

fn method_names(app: &roundhouse::App, class_name: &str) -> Vec<String> {
    app.library_classes
        .iter()
        .find(|c| c.name.0.as_str() == class_name)
        .map(|c| c.methods().map(|m| m.name.as_str().to_string()).collect())
        .unwrap_or_default()
}

const LEXICAL_QUALIFIED_DATA: &str = r##"module Sync
  class Ownership
    STATES = %i[scheduled queued running].freeze

    Result = Data.define(:state_counts) do
      Ownership::STATES.each do |candidate|
        define_method("#{candidate}_count") { state_counts.fetch(candidate) }
      end
    end
  end
end
"##;

#[test]
fn lexically_nested_qualified_constant_in_data_define_unrolls_and_emits_cleanly() {
    for path in ["app/models/sync/ownership.rb", "lib/sync/ownership.rb"] {
        let mut app = ingest(LEXICAL_QUALIFIED_DATA, path);
        let diagnostics = errors(&mut app);
        assert!(diagnostics.is_empty(), "{path}: {diagnostics:?}");
        let names = method_names(&app, "Sync::Ownership::Result");
        for expected in ["scheduled_count", "queued_count", "running_count"] {
            assert!(names.iter().any(|n| n == expected), "{path}: {names:?}");
        }
        let files = roundhouse::emit::ruby::emit_library(&app);
        let ruby = &files
            .iter()
            .find(|f| f.path.to_string_lossy().ends_with("ownership.rb"))
            .unwrap()
            .content;
        for expected in ["def scheduled_count", "def queued_count", "def running_count"] {
            assert!(ruby.contains(expected), "{path}: {ruby}");
        }
        assert!(!ruby.contains("define_method"), "{path}: {ruby}");
    }
}

#[test]
fn sibling_class_in_shared_namespace_unrolls_relative_qualified_loop() {
    let files = [
        (
            "app/models/nested/status_list.rb",
            "module Nested\n  class StatusList\n    STATUSES = %i[ready done].freeze\n  end\nend\n",
        ),
        (
            "app/models/nested/proxy.rb",
            "module Nested\n  class Proxy\n    attr_accessor :status\n\n    StatusList::STATUSES.each do |s|\n      define_method(\"#{s}?\") { status == s }\n    end\n  end\nend\n",
        ),
    ];
    let mut app = ingest_tree(&files).expect("ingest");
    let diagnostics = errors(&mut app);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let names = method_names(&app, "Nested::Proxy");
    for expected in ["ready?", "done?"] {
        assert!(names.iter().any(|n| n == expected), "{names:?}");
    }
}

#[test]
fn class_hoisted_from_singleton_does_not_resolve_relative_qualified_loop() {
    // Library class hoisted out of `class << self` with singleton-local `Kinds = Other::Kinds`.
    let lib_files = [
        (
            "app/models/sync/kinds.rb",
            "module Sync\n  class Kinds\n    STATES = %i[outer_a outer_b].freeze\n  end\nend\n",
        ),
        (
            "app/models/other/kinds.rb",
            "module Other\n  class Kinds\n    STATES = %i[other_a].freeze\n  end\nend\n",
        ),
        (
            "app/models/sync/thing.rb",
            "module Sync\n  class Thing\n    class << self\n      Kinds = Other::Kinds\n      class Helper\n        Kinds::STATES.each do |s|\n          define_method(\"#{s}?\") { true }\n        end\n      end\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&lib_files).expect("ingest");
    let names = method_names(&app, "Sync::Thing::Helper");
    assert!(
        !names.iter().any(|n| n == "outer_a?" || n == "outer_b?"),
        "hoisted singleton class must stay refused: {names:?}"
    );

    // Model class hoisted out of `class << self`, even when another loop evaluates the same head levels.
    let model_files = [
        (
            "db/schema.rb",
            "ActiveRecord::Schema[8.0].define do\n  create_table \"helpers\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n",
        ),
        (
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        ),
        (
            "app/models/sync/kinds.rb",
            "module Sync\n  class Kinds\n    STATES = %i[outer_a outer_b].freeze\n  end\nend\n",
        ),
        (
            "app/models/other/kinds.rb",
            "module Other\n  class Kinds\n    STATES = %i[other_a].freeze\n  end\nend\n",
        ),
        (
            "app/models/sync/helper_probe.rb",
            "module Sync\n  class Helper\n    def self.probe\n      Kinds::STATES.each { |s| define_method(\"#{s}?\") { true } }\n    end\n  end\nend\n",
        ),
        (
            "app/models/sync/helper.rb",
            "module Sync\n  class << self\n    Kinds = Other::Kinds\n    class Helper < ApplicationRecord\n      self.table_name = \"helpers\"\n      Kinds::STATES.each do |s|\n        define_method(\"#{s}?\") { true }\n      end\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&model_files).expect("ingest");
    let model = app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == "Sync::Helper")
        .expect("Sync::Helper model");
    let model_methods: Vec<String> = model
        .body
        .iter()
        .filter_map(|item| match item {
            roundhouse::dialect::ModelBodyItem::Method { method, .. } => Some(method.name.as_str().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !model_methods.iter().any(|n| n == "outer_a?" || n == "outer_b?"),
        "hoisted singleton model must stay refused: {model_methods:?}"
    );
}

#[test]
fn validates_only_model_skipped_by_prefilter_stays_refused_with_inner_shadow() {
    let files = [
        (
            "db/schema.rb",
            "ActiveRecord::Schema[8.0].define do\n  create_table \"audits\", force: :cascade do |t|\n    t.string \"ready_flag\"\n    t.string \"done_flag\"\n  end\nend\n",
        ),
        (
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        ),
        (
            "app/models/sync/ownership.rb",
            "module Sync\n  class Ownership\n    STATES = %i[ready done].freeze\n  end\nend\n",
        ),
        (
            "app/models/sync/thing.rb",
            "module Sync\n  class Thing\n    Ownership::STATES.each do |s|\n      define_method(\"#{s}?\") { true }\n    end\n  end\nend\n",
        ),
        (
            "app/models/sync/audit.rb",
            "module Sync\n  class Audit < ApplicationRecord\n    self.table_name = \"audits\"\n    module Ownership\n    end\n\n    Ownership::STATES.each do |s|\n      validates :\"#{s}_flag\", presence: true\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&files).expect("ingest");
    let thing_methods = method_names(&app, "Sync::Thing");
    assert!(thing_methods.iter().any(|n| n == "ready?"), "{thing_methods:?}");
    let audit = app
        .models
        .iter()
        .find(|m| m.name.0.as_str() == "Sync::Audit")
        .expect("Sync::Audit model");
    let has_validation = audit
        .body
        .iter()
        .any(|item| matches!(item, roundhouse::dialect::ModelBodyItem::Validation { .. }));
    assert!(
        !has_validation,
        "validates-only file with unevaluated inner shadow must stay refused: {:?}",
        audit.body
    );
}

#[test]
fn compact_nesting_and_shadowing_or_reassignment_stay_refused() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "compact class Sync::Ownership",
            &[(
                "app/models/sync/ownership.rb",
                "class Sync::Ownership\n  STATES = %i[scheduled queued].freeze\n\n  Result = Data.define(:state_counts) do\n    Ownership::STATES.each do |c|\n      define_method(\"#{c}_count\") { state_counts.fetch(c) }\n    end\n  end\nend\n",
            )],
        ),
        (
            "post-loop inner module Ownership",
            &[(
                "app/models/sync/ownership.rb",
                "module Sync\n  class Ownership\n    STATES = %i[scheduled queued].freeze\n\n    Result = Data.define(:state_counts) do\n      Ownership::STATES.each do |c|\n        define_method(\"#{c}_count\") { state_counts.fetch(c) }\n      end\n    end\n\n    module Ownership\n      STATES = %i[inner].freeze\n    end\n  end\nend\n",
            )],
        ),
        (
            "pre-loop inner module Ownership in same file",
            &[(
                "app/models/sync/ownership.rb",
                "module Sync\n  class Ownership\n    STATES = %i[scheduled queued].freeze\n    module Ownership\n    end\n\n    Result = Data.define(:state_counts) do\n      Ownership::STATES.each do |c|\n        define_method(\"#{c}_count\") { state_counts.fetch(c) }\n      end\n    end\n  end\nend\n",
            )],
        ),
        (
            "inner module Ownership in separate file without mentioning STATES",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                (
                    "app/models/sync/ownership/ownership.rb",
                    "module Sync\n  class Ownership\n    module Ownership\n    end\n  end\nend\n",
                ),
            ],
        ),
        (
            "top-level file-root Ownership constant write",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/ownership_alias.rb", "Ownership = Object\n"),
            ],
        ),
        (
            "cross-file relative mutation",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/sync/mutate.rb", "module Sync\n  Ownership::STATES << :extra\nend\n"),
            ],
        ),
        (
            "cross-file ConstantPathWriteNode reassignment",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/sync/reassign.rb", "Sync::Ownership::STATES = %i[other].freeze\n"),
            ],
        ),
        (
            "conditional first-segment reassignment",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                (
                    "lib/sync/rebind.rb",
                    "module Sync\n  Ownership = Legacy::Ownership if defined?(Legacy)\nend\n",
                ),
            ],
        ),
        (
            "direct first-segment constant write",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/sync/direct_rebind.rb", "module Sync\n  Ownership = Legacy::Ownership\nend\n"),
            ],
        ),
        (
            "const_set reassignment",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/sync/set_states.rb", "module Sync\n  Ownership.const_set(:STATES, %i[other])\nend\n"),
            ],
        ),
        (
            "remove_const on constant",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/sync/remove_states.rb", "module Sync\n  Ownership.send(:remove_const, :STATES)\nend\n"),
            ],
        ),
        (
            "Object.const_set top-level head shadow",
            &[
                ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
                ("lib/object_const_set.rb", "Object.const_set(:Ownership, Object)\n"),
            ],
        ),
        (
            "private_constant :STATES",
            &[(
                "app/models/sync/ownership.rb",
                "module Sync\n  class Ownership\n    STATES = %i[scheduled queued].freeze\n    private_constant :STATES\n\n    Result = Data.define(:state_counts) do\n      Ownership::STATES.each do |c|\n        define_method(\"#{c}_count\") { state_counts.fetch(c) }\n      end\n    end\n  end\nend\n",
            )],
        ),
    ];

    for (label, files) in cases {
        let message = refusal_tree(files);
        assert!(
            message.contains("Data.define blocks support only"),
            "{label}: expected Data.define refusal, got: {message}"
        );
    }
}

#[test]
fn two_level_ambiguity_and_non_lexical_scopes_stay_refused() {
    // Two-level ambiguity: both `::StatusList` and `Nested::StatusList` declared.
    let two_level = [
        (
            "app/models/status_list.rb",
            "class StatusList\n  STATUSES = %i[top].freeze\nend\n",
        ),
        (
            "app/models/nested/status_list.rb",
            "module Nested\n  class StatusList\n    STATUSES = %i[inner].freeze\n  end\nend\n",
        ),
        (
            "app/models/nested/proxy.rb",
            "module Nested\n  class Proxy\n    StatusList::STATUSES.each do |s|\n      define_method(\"#{s}?\") { true }\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&two_level).expect("ingest");
    let names = method_names(&app, "Nested::Proxy");
    assert!(
        !names.iter().any(|n| n == "top?" || n == "inner?"),
        "two-level ambiguity must stay refused: {names:?}"
    );

    // Regression guard for the `nesting = None` default on `ConstTable::of`:
    // library `class << self` must not opt into enclosing lexical nesting.
    let singleton_lib = [
        (
            "app/models/sync/kinds.rb",
            "module Sync\n  class Kinds\n    STATES = %i[a b].freeze\n  end\nend\n",
        ),
        (
            "app/models/sync/holder.rb",
            "module Sync\n  class Holder\n    class << self\n      Kinds = Other::Kinds\n      Kinds::STATES.each do |s|\n        define_method(\"#{s}?\") { true }\n      end\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&singleton_lib).expect("ingest");
    let names = method_names(&app, "Sync::Holder");
    assert!(
        !names.iter().any(|n| n == "a?" || n == "b?"),
        "library class << self must stay refused: {names:?}"
    );

    // Regression guard for the `nesting = None` default on `ConstTable::of`:
    // `module ClassMethods` must not opt into enclosing lexical nesting.
    let class_methods_mod = [
        (
            "app/models/sync/kinds.rb",
            "module Sync\n  class Kinds\n    STATES = %i[a b].freeze\n  end\nend\n",
        ),
        (
            "app/models/sync/feature.rb",
            "module Sync\n  module Feature\n    extend ActiveSupport::Concern\n    module ClassMethods\n      Kinds = Other::Kinds\n      Kinds::STATES.each do |s|\n        define_method(\"#{s}?\") { true }\n      end\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&class_methods_mod).expect("ingest");
    let names = method_names(&app, "Sync::Feature");
    assert!(
        !names.iter().any(|n| n == "a?" || n == "b?"),
        "module ClassMethods must stay refused: {names:?}"
    );

    // Regression guard for the `nesting = None` default on `ConstTable::of`:
    // `Class.new` and `Struct.new` block walks must not treat the built class as a lexical scope.
    let block_walks = [
        (
            "app/models/sync/built_inner.rb",
            "module Sync\n  class Built\n    class Inner\n      STATES = %i[a b].freeze\n    end\n  end\n  class Box\n    class Inner\n      STATES = %i[a b].freeze\n    end\n  end\nend\n",
        ),
        (
            "app/models/sync/factories.rb",
            "module Sync\n  class Base; end\n  Built = Class.new(Base) do\n    Inner::STATES.each do |s|\n      define_method(\"#{s}?\") { true }\n    end\n  end\n  Box = Struct.new(:x) do\n    Inner::STATES.each do |s|\n      define_method(\"#{s}?\") { true }\n    end\n  end\nend\n",
        ),
    ];
    let app = ingest_tree(&block_walks).expect("ingest");
    for class_name in ["Sync::Built", "Sync::Box"] {
        let names = method_names(&app, class_name);
        assert!(
            !names.iter().any(|n| n == "a?" || n == "b?"),
            "{class_name} block walk must not treat built class as lexical scope: {names:?}"
        );
    }
}

#[test]
fn sequential_multi_app_ingest_does_not_leak_prepared_state() {
    // App 1 populates QUALIFIED / EVALUATED_HEADS / DECLARED with Sync::Ownership::STATES.
    let app1 = ingest(LEXICAL_QUALIFIED_DATA, "app/models/sync/ownership.rb");
    assert!(
        method_names(&app1, "Sync::Ownership::Result")
            .iter()
            .any(|n| n == "scheduled_count")
    );

    // App 2 on the same thread has no Sync::Ownership at all: Consumer aliases
    // Sync::Ownership::STATES and Reader loops over Sync::Consumer::LOCAL.
    // Without clear_prepared() and ConstTable::of_literals_only inside prepare(),
    // prepare() would resolve Sync::Consumer::LOCAL from App 1's stale QUALIFIED
    // and Reader would unroll `scheduled?`.
    let app2_files = [
        (
            "app/models/sync/consumer.rb",
            "module Sync\n  class Consumer\n    LOCAL = Sync::Ownership::STATES\n  end\nend\n",
        ),
        (
            "app/models/reader.rb",
            "class Reader\n  Sync::Consumer::LOCAL.each do |s|\n    define_method(\"#{s}?\") { true }\n  end\nend\n",
        ),
    ];
    let app2 = ingest_tree(&app2_files).expect("ingest app2");
    let names = method_names(&app2, "Reader");
    assert!(
        !names.iter().any(|n| n == "scheduled?"),
        "stale QUALIFIED state leaked across sequential ingests: {names:?}"
    );

    // App 3 taints "Sync" via a non-plain constant write, refusing Sync::Ownership::Result.
    let app3_files = [
        ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
        ("lib/rebind_sync.rb", "Sync = Alternate if true\n"),
    ];
    let app3_msg = refusal_tree(&app3_files);
    assert!(
        app3_msg.contains("Data.define blocks support only"),
        "expected Sync rebinding refusal in app3, got: {app3_msg}"
    );

    // App 4 on the same thread has no Sync rebinding: clear_prepared() must
    // clear TAINTED so Sync::Ownership::Result unrolls cleanly again.
    let mut app4 = ingest(LEXICAL_QUALIFIED_DATA, "app/models/sync/ownership.rb");
    let diagnostics = errors(&mut app4);
    assert!(diagnostics.is_empty(), "stale TAINTED leaked into app4: {diagnostics:?}");
    assert!(
        method_names(&app4, "Sync::Ownership::Result")
            .iter()
            .any(|n| n == "scheduled_count")
    );
}

#[test]
fn non_plain_constant_writes_and_eval_strings_refuse_qualified_loop() {
    let cases: &[(&str, &str)] = &[
        // Non-plain writes, sets, removals, and visibility changes:
        (
            "class_eval const_set",
            "module Sync\n  Ownership.class_eval { const_set(:STATES, [:new]) }\nend\n",
        ),
        (
            "dynamic parent klass::STATES =",
            "def patch(klass)\n  klass::STATES = [:new]\nend\n",
        ),
        (
            "dynamic receiver klass.private_constant",
            "def patch(klass)\n  klass.private_constant(:STATES)\nend\n",
        ),
        (
            "Other.class_eval bare write",
            "module Sync\n  Other.class_eval { STATES = [:new] }\nend\n",
        ),
        (
            "included self::STATES ||=",
            "module PatchConcern\n  extend ActiveSupport::Concern\n  included do\n    self::STATES ||= [:new]\n  end\nend\n",
        ),
        (
            "class << Ownership define_method remove_const",
            "module Sync\n  class << Ownership\n    define_method(:r) { remove_const(:STATES) }\n  end\nend\n",
        ),
        (
            "Other.send(:remove_const, :STATES)",
            "Other.send(:remove_const, :STATES)\n",
        ),
        (
            "enclosing namespace rebinding in separate file",
            "Sync = Alternate if true\n",
        ),
        // Eval strings naming wanted segments:
        (
            "class_eval string",
            "module Sync\n  Ownership.class_eval(\"STATES = [:new]\")\nend\n",
        ),
        (
            "multi-line class_eval heredoc",
            "module Sync\n  Ownership.class_eval <<~RUBY\n    STATES = %i[new]\n    def helper; 1; end\n  RUBY\nend\n",
        ),
        (
            "bare eval string",
            "eval(\"Sync::Ownership::STATES.clear\")\n",
        ),
        (
            "interpolated module_eval string",
            "def patch(base, v)\n  base.module_eval(\"#{v}; STATES << :x\")\nend\n",
        ),
        (
            "Kernel.send(:eval, ...)",
            "Kernel.send(:eval, \"Ownership = nil\")\n",
        ),
    ];

    for (label, patch) in cases {
        let files = [
            ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
            ("lib/patch.rb", patch),
        ];
        let message = refusal_tree(&files);
        assert!(
            message.contains("Data.define blocks support only"),
            "{label}: expected refusal, got: {message}"
        );
    }
}

#[test]
fn enclosing_namespace_rebinding_refuses_top_level_fallback_loop() {
    for (label, patch) in [
        ("outer Sync = Alternate if true", "Sync = Alternate if true\n"),
        ("qualified Sync::Reader = Alt if true", "Sync::Reader = Alt if true\n"),
        ("direct module Sync; Reader = Alt; end", "module Sync\n  Reader = Alt\nend\n"),
    ] {
        let files = [
            (
                "app/models/ownership.rb",
                "class Ownership\n  STATES = %i[old].freeze\nend\n",
            ),
            (
                "app/models/alternate.rb",
                "module Alternate\n  class NewOwnership\n    STATES = %i[new].freeze\n  end\n  Ownership = NewOwnership\nend\n",
            ),
            (
                "app/models/sync/reader.rb",
                "module Sync\n  class Reader\n    Ownership::STATES.each do |s|\n      define_method(\"#{s}?\") { true }\n    end\n  end\nend\n",
            ),
            ("lib/rebind.rb", patch),
        ];
        let app = ingest_tree(&files).expect("ingest");
        let names = method_names(&app, "Sync::Reader");
        assert!(
            !names.iter().any(|n| n == "old?"),
            "{label}: expected top-level fallback refusal, got: {names:?}"
        );
    }
}

#[test]
fn qualified_alias_constant_respects_tainted_segments() {
    let clean = [
        (
            "app/models/kinds.rb",
            "class Kinds\n  KINDS = %i[a b].freeze\nend\n",
        ),
        (
            "app/models/holder.rb",
            "class Holder\n  LOCAL = Kinds::KINDS\n  LOCAL.each do |k|\n    define_method(\"#{k}?\") { true }\n  end\nend\n",
        ),
    ];
    let mut app = ingest_tree(&clean).expect("ingest clean alias");
    let diagnostics = errors(&mut app);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(
        method_names(&app, "Holder").iter().any(|n| n == "a?"),
        "clean qualified alias should unroll"
    );

    let tainted = [
        clean[0],
        clean[1],
        ("lib/patch_kinds.rb", "Kinds.const_set(:KINDS, %i[c])\n"),
    ];
    let app = ingest_tree(&tainted).expect("ingest tainted alias");
    assert!(
        !method_names(&app, "Holder").iter().any(|n| n == "a?"),
        "tainted qualified alias must stay refused"
    );
}

#[test]
fn plain_definitions_and_unrelated_eval_strings_still_unroll() {
    for (label, extra) in [
        (
            "plain same-name definition in unrelated class",
            "module Other\n  class Thing\n    STATES = %i[x].freeze\n  end\nend\n",
        ),
        (
            "reopened module Sync helper",
            "module Sync\n  def self.helper = 1\nend\n",
        ),
        (
            "eval string naming no wanted constant",
            "Other.class_eval(\"def helper; 1; end\")\n",
        ),
    ] {
        let files = [
            ("app/models/sync/ownership.rb", LEXICAL_QUALIFIED_DATA),
            ("lib/extra.rb", extra),
        ];
        let mut app = ingest_tree(&files).expect("ingest control");
        let diagnostics = errors(&mut app);
        assert!(diagnostics.is_empty(), "{label}: {diagnostics:?}");
        assert!(
            method_names(&app, "Sync::Ownership::Result")
                .iter()
                .any(|n| n == "scheduled_count"),
            "{label}: control must still unroll"
        );
    }
}
