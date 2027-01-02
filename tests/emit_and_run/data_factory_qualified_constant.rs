//! `Selection::LEVELS = %w[…].freeze` below the module's own
//! `Selection = Data.define(…) do … end` is a constant of that class. It
//! read as a second opening of the class, and the factory was refused
//! ("no class reopening or subclassing"). A Ruby gem's `ModelSelection`
//! did this.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const KIT: &str = r#"module Kit
  Selection = Data.define(:model, :level) do
    def initialize(model:, level: "off")
      super
    end

    def known? = Selection::LEVELS.include?(level)
  end

  Selection::LEVELS = %w[off low high].freeze
  Selection::LIMIT = 3
end
"#;

const ASSERTIONS: &str = r#"got = [Kit::Selection.new(model: "a").known?, Kit::Selection.new(model: "a", level: "x").known?, Kit::Selection::LEVELS, Kit::Selection::LIMIT]
raise got.inspect unless got == [true, false, ["off", "low", "high"], 3]
raise "thawed" unless Kit::Selection::LEVELS.frozen?
raise "on the owner" if Kit.const_defined?(:LEVELS, false)
puts "qualified constant passed"
"#;

#[test]
fn a_qualified_constant_below_a_data_factory_is_the_factory_s() {
    emit_and_run::real_blog().write("app/lib/kit.rb", KIT).run_ruby(ASSERTIONS).assert_passes();
}

/// A computed value may run code between the two writes, and a name
/// written twice is a redefinition: both stay reported.
#[test]
fn other_qualified_writes_stay_reported() {
    for write in ["Selection::NONE = Selection.new(model: 1)", "Selection::N = 1\n  Selection::N = 2", "BEFORE = Selection.const_defined?(:N, false)\n  Selection::N = 1"] {
        let source = format!("module Kit\n  Selection = Data.define(:model) do\n    def shown = model.to_s\n  end\n  {write}\nend\n");
        let (_, errors) = emit_and_run::real_blog().write("app/lib/kit.rb", &source).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("Data.define")), "{write}: {errors:#?}");
    }
}

/// Code between the two writes may look for the constant, wherever the file
/// has it: the write is not moved above it.
#[test]
fn a_write_below_code_that_could_look_for_it_stays_reported() {
    for between in [
        "@before = Selection.const_defined?(:N, false)",
        "class Other\n    BEFORE = Selection.const_defined?(:N, false)\n  end",
        "class Other\n    @before = Selection.const_defined?(:N, false)\n  end",
    ] {
        let source = format!("module Kit\n  Selection = Data.define(:a) do\n    def shown = a\n  end\n  {between}\n  Selection::N = 1\n  def self.before = @before\nend\n");
        let (_, errors) = emit_and_run::real_blog().write("app/lib/kit.rb", &source).emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("Data.define")), "{between}: {errors:#?}");
    }
    let source = "module Kit\n  Selection = Data.define(:a) do\n    def shown = a\n  end\n  @label = \"kit\"\n  Selection::N = 1\n  def self.label = @label\nend\n";
    emit_and_run::real_blog().write("app/lib/kit.rb", source)
        .run_ruby("raise unless Kit::Selection::N == 1 && Kit.label == \"kit\"\nputs \"PASS\"\n").assert_passes();
}

const FACTORY: &str = "Selection = Data.define(:a) do\n    def shown = a\n  end\n";

/// `Selection` in `Outer::Inner` names the inner class: the outer one,
/// which the same path could name, gets nothing.
#[test]
fn a_qualified_write_goes_to_the_innermost_factory_alone() {
    let source = format!("module Outer\n  {FACTORY}  module Inner\n  {FACTORY}  Selection::LIMIT = 3\n  end\nend\n");
    emit_and_run::real_blog().write("app/lib/outer.rb", &source)
        .run_ruby("raise unless Outer::Inner::Selection::LIMIT == 3\nraise \"on the outer\" if Outer::Selection.const_defined?(:LIMIT, false)\nputs \"PASS\"\n")
        .assert_passes();
}

/// With no `Selection` of its own, `Outer::Inner` names the outer factory.
#[test]
fn a_write_from_an_inner_namespace_reaches_the_outer_factory() {
    let source = format!("module Outer\n  {FACTORY}  module Inner\n    Selection::LIMIT = 3\n    def self.limit = Selection::LIMIT\n  end\nend\n");
    emit_and_run::real_blog().write("app/lib/outer.rb", &source)
        .run_ruby("raise unless Outer::Selection::LIMIT == 3 && Outer::Inner.limit == 3 && Outer::Selection.new(a: 1).shown == 1\nputs \"PASS\"\n")
        .assert_passes();
}

/// Unless another file gives `Outer::Inner` one: the outer factory must not
/// take the constant then.
#[test]
fn an_inner_class_from_another_file_keeps_the_write_from_the_outer_factory() {
    let source = format!("module Outer\n  {FACTORY}  module Inner\n    Selection::LIMIT = 3\n  end\nend\n");
    let (emitted, errors) = emit_and_run::real_blog()
        .write("app/lib/outer.rb", &source)
        .write("app/lib/outer/inner/selection.rb", "module Outer\n  module Inner\n    class Selection\n      def label = \"inner\"\n    end\n  end\nend\n")
        .emit(BuildTarget::Ruby);
    let outer = std::fs::read_to_string(emitted.join("app/models/outer.rb")).expect("outer.rb");
    assert!(!outer.contains("  Selection::LIMIT"), "{errors:#?}\n{outer}");
}

#[test]
fn a_qualified_regex_constant_below_a_data_factory_is_the_factory_s() {
    let cruby_extra = r#"raise "on owner" if Storage.const_defined?(:ID_PATTERN, false)
raise "MANIFEST thawed" unless Storage::Config::MANIFEST.frozen?
raise "PATTERNS thawed" unless Storage::Config::PATTERNS.frozen?
raise "RULES thawed" unless Storage::Config::RULES.frozen?
raise "URL_PATTERN source" unless Storage::Config::URL_PATTERN.source == "\\Ahttps?://example\\.com/[a-z0-9_-]+\\z"
"#;
    let script = format!("{}{cruby_extra}", super::data_factory_qualified_regex_app::SCRIPT);
    super::data_factory_qualified_regex_app::app()
        .run_ruby(&script)
        .assert_passes();

    // Verify Spinel emission succeeds with zero errors and emits valid RBS sidecars.
    let (tree, errors) = super::data_factory_qualified_regex_app::app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "Spinel emit errors: {errors:#?}");
    let emitted = std::fs::read_to_string(tree.join("app/models/storage.rb")).expect("storage.rb");
    assert!(emitted.contains("Config::ID_PATTERN ="), "{emitted}");
    assert!(emitted.contains("Config::MANIFEST ="), "{emitted}");
}

#[test]
fn a_file_level_data_factory_accepts_a_qualified_regex_constant() {
    let source = r#"Point = Data.define(:re)
Point::PATTERN = /\A[a-z]+\z/i
Point::DEFAULT = Point.new(re: Point::PATTERN)
"#;
    let assertions = r#"raise "case-insensitive match" unless Point::PATTERN.match?("Abc")
raise "unexpected digit match" if Point::PATTERN.match?("123")
raise "source mismatch" unless Point::PATTERN.source == "\\A[a-z]+\\z"
raise "default re match" unless Point::DEFAULT.re.match?("Hello")
raise "default re miss" if Point::DEFAULT.re.match?("99")
raise "custom re match" unless Point.new(re: /\A\d+\z/).re.match?("42")
puts "file-level regex constant passed"
"#;
    emit_and_run::real_blog()
        .write("app/lib/point.rb", source)
        .run_ruby(assertions)
        .assert_passes();
}

#[test]
fn non_literal_and_invalid_qualified_regex_writes_stay_reported() {
    for write in [
        r#"Config::DYN = /\A#{PREFIX}\z/"#,
        r#"Config::DYN_O = /\A#{PREFIX}\z/o"#,
        r#"Config::BUILT = Regexp.new("a")"#,
        "Config::ID_PATTERN = /\\Aa\\z/\n  Config::ID_PATTERN = /\\Ab\\z/",
        "BEFORE = Config.const_defined?(:ID_PATTERN, false)\n  Config::ID_PATTERN = /\\A[a-z]+\\z/",
        "OTHER = /\\A#{PREFIX}\\z/\n  Config::ID_PATTERN = /\\A[a-z]+\\z/",
    ] {
        let source = format!(
            "module Storage\n  PREFIX = \"a\"\n  Config = Data.define(:bucket) do\n    def shown = bucket.to_s\n  end\n  {write}\nend\n"
        );
        let (_, errors) = emit_and_run::real_blog()
            .write("app/lib/storage.rb", &source)
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("Data.define")),
            "{write}: {errors:#?}"
        );
    }
}

#[test]
fn a_data_define_block_accepts_regex_containers_and_frozen_regexes_and_refuses_interpolated_regexes() {
    let source = r#"module Kit
  Spec = Data.define(:path) do
    PATTERNS = [/\A[a-z]+\z/, /\A\d+\z/].freeze
    RE = /\A\w+\z/.freeze
    RULES = { tag: /\A[a-z]+_\d+\z/i }.freeze

    def self.matches_any?(raw)
      PATTERNS.any? { |pattern| pattern.match?(raw) }
    end

    def valid_path?
      RE.match?(path)
    end

    def tag_match?
      RULES[:tag].match?(path)
    end
  end
end
"#;
    let assertions = r#"raise "alpha" unless Kit::Spec.matches_any?("abc")
raise "digits" unless Kit::Spec.matches_any?("123")
raise "mixed" if Kit::Spec.matches_any?("a1")
raise "RE valid" unless Kit::Spec.new(path: "ok_1").valid_path?
raise "RE invalid" if Kit::Spec.new(path: "bad path").valid_path?
raise "RULES hit" unless Kit::Spec.new(path: "TAG_7").tag_match?
raise "RULES miss" if Kit::Spec.new(path: "7").tag_match?
raise "PATTERNS thawed" unless Kit::PATTERNS.frozen?
raise "RE source" unless Kit::RE.source == "\\A\\w+\\z"
raise "scoped on factory" if Kit::Spec.const_defined?(:PATTERNS, false) || Kit::Spec.const_defined?(:RE, false)
puts "data block regex constants passed"
"#;
    emit_and_run::real_blog()
        .write("app/lib/kit.rb", source)
        .run_ruby(assertions)
        .assert_passes();

    for (constant, expr) in [
        ("DYN", r#"/\A#{PREFIX}\z/"#),
        ("DYN_O", r#"/\A#{PREFIX}\z/o"#),
        ("BUILT", r#"Regexp.new("a")"#),
        ("WRAPPED", r#"[/\A#{PREFIX}\z/].freeze"#),
    ] {
        let source = format!(
            "module Kit\n  PREFIX = \"a\"\n  Spec = Data.define(:a) do\n    {constant} = {expr}\n    def shown = a\n  end\nend\n"
        );
        let error = roundhouse::ingest::ingest_library_classes(source.as_bytes(), "kit.rb").unwrap_err();
        let expected = format!("constant `{constant}` in a Data.define block is not a literal");
        assert!(
            format!("{error:?}").contains(&expected),
            "{source}\n{error:?}"
        );
    }
}
