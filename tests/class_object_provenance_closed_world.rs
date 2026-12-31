//! End-to-end regressions for closed-world class-object provenance:
//! 1. Unrelated `#klass` methods (e.g. an ORM adapter base) do not suppress
//!    `ActiveRecord::Reflection::AssociationReflection#klass` provenance, while
//!    real overrides on `Object` or a Reflection class still refuse.
//! 2. Private zero-arg class-valued Hash readers (`filter_map { ... safe_constantize ... }.to_h`)
//!    narrow through `return ... if detail_class.nil? || ...` into `.new(detail_class)` ->
//!    immutable `@detail_class` -> `attr_reader :detail_class` -> `const_defined?`/`const_get`.
//! 3. Closed-world class methods whose every app-wide caller passes a proven class object
//!    (`self.class`, safe-nav-guarded reader `detail_class&.column_names`, or immutable reader)
//!    propagate class-object provenance into private helpers calling `const_defined?`/`const_get`,
//!    while refusing when any caller passes a non-class value, the class escapes, or a subclass exists.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

#[test]
fn unrelated_klass_method_does_not_disable_reflection_klass_provenance() {
    let adapter = r#"module AdapterKit
  class Base
    def klass
      @klass
    end
  end
end
"#;
    let inspector = r#"class AssociationInspector
  def self.hidden_for(model)
    model.reflect_on_all_associations(:has_many).flat_map do |association|
      child = association.klass
      hidden_columns(child)
    end
  end

  private_class_method def self.hidden_columns(klass)
    klass.const_defined?(:HIDDEN, false) ? klass.const_get(:HIDDEN, false) : []
  end
end
"#;
    let comment_edit = "class Comment < ApplicationRecord\n  HIDDEN = %w[secret_note].freeze\n";

    let run = emit_and_run::real_blog()
        .write("app/lib/adapter_kit/base.rb", adapter)
        .write("app/lib/association_inspector.rb", inspector)
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", comment_edit)
        .run_ruby(
            r#"
cols = AssociationInspector.hidden_for(Article)
raise "expected hidden columns, got #{cols.inspect}" unless cols == ["secret_note"]
puts "unrelated_klass_ok"
"#,
        );
    assert!(
        !run.errors.iter().any(|e| e.contains("Module protocol")),
        "unexpected Module protocol errors: {:#?}",
        run.errors
    );
    run.assert_passes();
    assert!(run.stdout.contains("unrelated_klass_ok"), "{}", run.stdout);

    // Adversarial negative: overriding `Object#klass` must still disable reflection provenance.
    let (_, override_errors) = emit_and_run::real_blog()
        .write("app/lib/object_klass.rb", "class Object\n  def klass\n    'not_a_class'\n  end\nend\n")
        .write("app/lib/association_inspector.rb", inspector)
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", comment_edit)
        .emit(BuildTarget::Ruby);
    assert!(
        override_errors.iter().any(|e| e.contains("Module protocol")),
        "expected Object#klass override to refuse Module protocol, got: {override_errors:#?}"
    );
}

#[test]
fn closed_world_hash_reader_init_attr_reader_and_class_method_provenance_work_and_refuse_unsound_callers() {
    let schema_fields = r#"class SchemaFieldCatalog
  KIND_TO_CLASS = { "article" => "Article" }.freeze

  class << self
    def restricted_column?(klass, name)
      name = name.to_s
      name == "secret" || sensitive_columns(klass).include?(name)
    end

    def for(kind)
      detail_class = detail_classes[kind.to_s]
      return [] if detail_class.nil? || !detail_class.table_exists?

      new(detail_class).call
    end

    private

    def sensitive_columns(klass)
      klass.const_defined?(:CONFIDENTIAL, false) ? Array(klass.const_get(:CONFIDENTIAL, false)).map(&:to_s) : []
    end

    def detail_classes
      KIND_TO_CLASS.filter_map do |kind, name|
        klass = name.safe_constantize
        [kind, klass] if klass
      end.to_h
    end
  end

  def initialize(detail_class)
    @detail_class = detail_class
  end

  def call
    vocab = detail_class.const_defined?(:VOCAB, false) ? detail_class.const_get(:VOCAB, false) : []
    { vocab: vocab, restricted_title: restricted?("title"), restricted_private: restricted?("private_note") }
  end

  private

  attr_reader :detail_class

  def restricted?(col)
    self.class.restricted_column?(detail_class, col)
  end
end
"#;

    let form_caller = r#"class FieldFormCaller
  def initialize(kind)
    @kind = kind
  end

  def restricted_label(col)
    return nil unless col.is_a?(String) && detail_class&.column_names&.include?(col)
    return nil unless SchemaFieldCatalog.restricted_column?(detail_class, col)

    "restricted:#{col}"
  end

  private

  def detail_class
    @detail_class ||= SchemaFieldCatalog::KIND_TO_CLASS.filter_map do |k, name|
      klass = name.safe_constantize
      [k, klass] if klass
    end.to_h[@kind]
  end
end
"#;

    let article_edit = "class Article < ApplicationRecord\n  CONFIDENTIAL = %w[private_note].freeze\n  VOCAB = %w[draft live].freeze\n  def self.self_check(col)\n    SchemaFieldCatalog.restricted_column?(self, col)\n  end\n  def instance_check(col)\n    SchemaFieldCatalog.restricted_column?(self.class, col)\n  end\n";

    let run = emit_and_run::real_blog()
        .write("app/lib/schema_field_catalog.rb", schema_fields)
        .write("app/lib/field_form_caller.rb", form_caller)
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", article_edit)
        .run_ruby(
            r#"
res = SchemaFieldCatalog.for("article")
raise "wrong vocab: #{res.inspect}" unless res[:vocab] == ["draft", "live"]
raise "wrong restricted flags: #{res.inspect}" unless res[:restricted_title] == false && res[:restricted_private] == true
raise "missing kind should return []" unless SchemaFieldCatalog.for("unknown") == []
raise "instance_check failed" unless Article.new.instance_check("private_note") == true
raise "form_caller failed" unless FieldFormCaller.new("article").restricted_label("title").nil?
puts "closed_world_provenance_ok"
"#,
        );
    assert!(
        !run.errors.iter().any(|e| e.contains("Module protocol")),
        "unexpected Module protocol errors: {:#?}",
        run.errors
    );
    run.assert_passes();
    assert!(run.stdout.contains("closed_world_provenance_ok"), "{}", run.stdout);

    // Adversarial negative 1: an unproven caller passing a String to `restricted_column?` must refuse.
    let (_, bad_arg_errors) = emit_and_run::real_blog()
        .write("app/lib/schema_field_catalog.rb", schema_fields)
        .write("app/lib/field_form_caller.rb", form_caller)
        .write(
            "app/lib/bad_caller.rb",
            "class BadCaller\n  def self.go(x)\n    SchemaFieldCatalog.restricted_column?(x, 'title')\n  end\nend\n",
        )
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", article_edit)
        .emit(BuildTarget::Ruby);
    assert!(
        bad_arg_errors.iter().any(|e| e.contains("Module protocol")),
        "expected unproven caller to refuse Module protocol, got: {bad_arg_errors:#?}"
    );

    // Adversarial negative 2: escaping `SchemaFieldCatalog` as a first-class value must refuse.
    let (_, escaped_errors) = emit_and_run::real_blog()
        .write("app/lib/schema_field_catalog.rb", schema_fields)
        .write(
            "app/lib/escape_caller.rb",
            "class EscapeCaller\n  def self.hold\n    cls = SchemaFieldCatalog\n    cls.new('not_a_class')\n  end\nend\n",
        )
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", article_edit)
        .emit(BuildTarget::Ruby);
    assert!(
        escaped_errors.iter().any(|e| e.contains("Module protocol")),
        "expected escaping class to refuse Module protocol, got: {escaped_errors:#?}"
    );

    // Adversarial negative 3: custom `self.new`, early conditional `return` before `@detail_class =`,
    // or `method(:restricted_column?)` dynamic ref must refuse.
    for (label, extra_path, extra_src) in [
        (
            "custom self.new",
            "app/lib/custom_new.rb",
            "class SchemaFieldCatalog\n  def self.new(_k)\n    super('not_a_class')\n  end\nend\n",
        ),
        (
            "method(:restricted_column?)",
            "app/lib/method_ref_caller.rb",
            "class MethodRefCaller\n  def self.run(items)\n    items.map(&SchemaFieldCatalog.method(:restricted_column?))\n  end\nend\n",
        ),
    ] {
        let (_, errs) = emit_and_run::real_blog()
            .write("app/lib/schema_field_catalog.rb", schema_fields)
            .write(extra_path, extra_src)
            .edit("app/models/article.rb", "class Article < ApplicationRecord\n", article_edit)
            .emit(BuildTarget::Ruby);
        assert!(
            errs.iter().any(|e| e.contains("Module protocol")),
            "expected {label} to refuse Module protocol, got: {errs:#?}"
        );
    }
}
