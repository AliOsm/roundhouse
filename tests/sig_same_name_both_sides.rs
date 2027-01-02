//! A class can define `def self.to_entity(record, lookup: nil)` beside
//! `def to_entity(lookup: nil)`. The signature table has one entry per
//! (class, name) and both sides read it, so the last signature read
//! typed both bodies: the class method's `record` came out as the
//! instance method's keyword `lookup` (`Hash?`), and every call on it
//! was a dispatch on that.
//!
//! A signature that would apply to the wrong side is dropped instead;
//! the method is inferred as before.

use roundhouse::ident::{ClassId, Symbol};
use roundhouse::ingest::sorbet_sig::ingest_sorbet_signatures;

fn declared(source: &str, class: &str) -> Vec<String> {
    let mut names: Vec<String> = ingest_sorbet_signatures(source.as_bytes())
        .remove(&ClassId(Symbol::new(class)))
        .unwrap_or_default()
        .keys()
        .map(|k| k.as_str().to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn a_name_defined_on_both_sides_keeps_neither_signature() {
    let source = r#"class Entity
  class << self
    #: (Record, ?lookup: Hash[Integer, Integer]?) -> Integer
    def to_entity(record, lookup: nil); 1; end

    #: (Record) -> Integer
    def only_class(record); 1; end
  end

  #: (?lookup: Hash[Integer, Integer]?) -> Integer
  def to_entity(lookup: nil); 1; end

  #: (Record) -> Integer
  def only_instance(record); 1; end
end
"#;
    assert_eq!(declared(source, "Entity"), vec!["only_class", "only_instance"]);
}

#[test]
fn a_sorbet_sig_and_a_self_def_of_the_same_name_are_ambiguous_too() {
    let source = r#"class Entity
  sig { params(record: Record).returns(Integer) }
  def self.build(record); 1; end

  sig { params(lookup: T.nilable(Integer)).returns(Integer) }
  def build(lookup = nil); 1; end
end
"#;
    assert_eq!(declared(source, "Entity"), Vec::<String>::new());
}

/// A `sig` in a branch of a class-body `if` annotates the `def` after it.
/// Only one branch runs, so a name is typed only when every branch that
/// defines it gives the same signature: `prefix` here, not `label`
/// (two signatures), nor `suffix` (one branch has none).
#[test]
fn a_load_time_branch_types_a_name_its_branches_agree_on() {
    let source = r#"class Banner
  if Rails.env.development?
    sig { returns(String) }
    def prefix; "dev "; end

    sig { returns(String) }
    def label; "x"; end

    sig { returns(String) }
    def suffix; "!"; end
  else
    sig do
      returns(String)
    end
    def prefix; ""; end

    sig { returns(Integer) }
    def label; 1; end

    def suffix; "."; end
  end
end
"#;
    assert_eq!(declared(source, "Banner"), vec!["prefix"]);
}

/// The agreement covers everything a branch defines, however it does:
/// `twice` is defined twice with one signature and stays typed; `nested`
/// is defined without a `sig` in an inner branch, `held` by `private`
/// without one, and `Banner::Part#name` with two signatures, so none of
/// them is typed. `Banner::Only` exists in one branch and keeps its
/// signature. A `defined?(Rails::Console)` branch annotates nothing, so
/// the class body's `shown` keeps its own.
#[test]
fn a_load_time_branch_agrees_over_everything_its_branches_define() {
    let source = r#"class Banner
  sig { returns(String) }
  def shown; "x"; end

  if defined?(Rails::Console)
    sig { returns(Integer) }
    def shown; 1; end
  end

  if Rails.env.development?
    sig { returns(String) }
    def twice; "a"; end

    sig { returns(String) }
    def twice; "b"; end

    sig { returns(String) }
    def nested; "a"; end

    sig { returns(String) }
    def held; "a"; end

    class Part
      sig { returns(String) }
      def name; "a"; end
    end

    class Only
      sig { returns(String) }
      def name; "a"; end
    end
  else
    sig { returns(String) }
    def twice; "c"; end

    if ENV["QUIET"]
      def nested; 1; end
    else
      def nested; 2; end
    end

    private def held; 1; end

    class Part
      sig { returns(Integer) }
      def name; 1; end
    end
  end
end
"#;
    assert_eq!(declared(source, "Banner"), vec!["shown", "twice"]);
    assert_eq!(declared(source, "Banner::Part"), Vec::<String>::new());
    assert_eq!(declared(source, "Banner::Only"), vec!["name"]);
}

/// What a branch cannot settle stays inferred: `replaced`, whose signed
/// definition a later unsigned one replaces in its branch; `token`, whose
/// branches spell the class differently (`::Token`, `Token`), so they can
/// name different classes; `accessed`, an accessor named by a String in
/// one branch; `later`, which the first `if` leaves unsettled and a later
/// `if` without `else` cannot settle; and `first`, defined without a
/// signature before such an `if`. `kept` agrees and stays typed. An
/// abstract `sig` in a branch, which keeps the branch refused, declares
/// nothing abstract.
#[test]
fn a_load_time_branch_types_only_what_every_path_settles() {
    let source = r#"class Outer
  class Token; end

  def first; 1; end

  if Rails.env.development?
    sig { returns(String) }
    def replaced; "a"; end
    def replaced; 1; end

    sig { returns(::Token) }
    def token; ::Token.new; end

    sig { returns(String) }
    def accessed; "a"; end

    sig { returns(String) }
    def kept; "a"; end
  else
    sig { returns(String) }
    def replaced; "b"; end

    sig { returns(Token) }
    def token; Token.new; end

    attr_reader "accessed"

    sig { returns(String) }
    def kept; "b"; end
  end

  if ENV["A"]
    sig { returns(String) }
    def later; "a"; end
  else
    def later; 1; end
  end

  if ENV["B"]
    sig { returns(String) }
    def later; "b"; end

    sig { returns(Integer) }
    def first; 2; end
  end
end
"#;
    assert_eq!(declared(source, "Outer"), vec!["kept"]);
    let stubbed = "module Stubbed\n  if ENV[\"A\"]\n    sig { abstract.returns(String) }\n    def stub; end\n  end\nend\n";
    let (_, abstracts) = roundhouse::ingest::sorbet_sig::ingest_sorbet_declarations(stubbed.as_bytes());
    assert!(abstracts.values().all(|names| names.is_empty()), "{abstracts:?}");
}

/// What one opening of a class leaves unsettled stays so in a later
/// opening in the same file: `value`, defined without a signature first,
/// is not typed by a branch without `else` further down; `fresh`, which
/// nothing defined before, is.
#[test]
fn a_later_opening_does_not_settle_what_an_earlier_one_left_open() {
    let source = r#"class Part
  def value; "old"; end
end

class Part
  if ENV["A"]
    sig { returns(Integer) }
    def value; 1; end

    sig { returns(Integer) }
    def fresh; 1; end
  end
end
"#;
    assert_eq!(declared(source, "Part"), vec!["fresh"]);
}

/// A branch types a name over an earlier definition only where it is sure
/// to replace it, and only with what that definition declared:
/// `value`, defined without a signature, is replaced in the first branch
/// only when an inner `if` without `else` runs, so it stays inferred,
/// while `whole`, replaced on both paths of an inner `if`/`else`, is
/// typed. `token` repeats its earlier type in a branch without `else`
/// but spells the class differently (`::Token`, then `Token`), so it is
/// inferred; `same` spells it the same way and stays typed. A branch
/// with a `sig` that does more than annotate (`sig(register!)`) is
/// refused when the file is read and types nothing: `registered`, not
/// even where nothing came before, and so is one with a statement that
/// is not a definition, as a bare `private` (`hidden`). `sig(:final)`
/// still annotates.
#[test]
fn a_load_time_branch_types_only_what_it_surely_replaces() {
    let source = r#"class Outer
  class Token; end

  def value; 1; end
  def whole; 1; end

  sig { returns(::Token) }
  def token; ::Token.new; end

  sig { returns(::Token) }
  def same; ::Token.new; end

  if ENV["A"]
    if ENV["B"]
      sig { returns(String) }
      def value; "b"; end
    end

    if ENV["B"]
      sig { returns(String) }
      def whole; "b"; end
    else
      sig { returns(String) }
      def whole; "c"; end
    end
  else
    sig { returns(String) }
    def value; "c"; end

    sig { returns(String) }
    def whole; "d"; end
  end

  if ENV["C"]
    sig { returns(Token) }
    def token; Token.new; end

    sig { returns(::Token) }
    def same; ::Token.new; end

    sig(:final) { returns(String) }
    def final; "f"; end
  end

  if ENV["D"]
    sig(register!) { returns(String) }
    def registered; "r"; end
  end

  if ENV["E"]
    private

    sig { returns(String) }
    def hidden; "h"; end
  end
end
"#;
    assert_eq!(declared(source, "Outer"), vec!["final", "same", "whole"]);
}

/// A branch's `sig` annotates only where the class reader admits the
/// branch as a conditional definition: a library class does, so
/// `Banner#label` is typed; a model refuses it (survey mode records the
/// refusal and goes on), so `Report#label` is left to inference.
#[test]
fn a_branch_signature_holds_only_where_its_class_admits_the_branch() {
    use roundhouse::ingest::{ingest_app_from_tree, survey, IngestError};
    let branch = "  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n  else\n    sig { returns(String) }\n    def label; \"b\"; end\n  end\n";
    let report = format!("class Report < ApplicationRecord\n  def label; 1; end\n\n{branch}end\n");
    let banner = format!("class Banner\n{branch}end\n");
    let files = [
        ("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"reports\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n"),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
        ("app/models/report.rb", report.as_str()),
        ("lib/banner.rb", banner.as_str()),
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
    ];
    survey::activate();
    let result = ingest_app_from_tree(
        files.iter().map(|(path, text)| (std::path::PathBuf::from(path), text.as_bytes().to_vec())).collect(),
    );
    let refused: Vec<String> = survey::drain()
        .iter()
        .filter_map(|gap| match gap {
            IngestError::Unsupported { file, message } => Some(format!("{file}: {message}")),
            _ => None,
        })
        .collect();
    assert!(refused.iter().any(|gap| gap.contains("report.rb") && gap.contains("conditional")), "{refused:?}");
    let app = result.expect("survey ingest recovers");
    let label = |class: &str| {
        app.rbs_signatures.get(&ClassId(Symbol::new(class))).and_then(|methods| methods.get(&Symbol::new("label"))).cloned()
    };
    assert!(label("Banner").is_some(), "Banner#label keeps its signature");
    assert_eq!(label("Report"), None);
}

/// What a later definition, a written spelling or the method's side
/// leaves unsettled stays inferred:
/// - `replaced`, typed by a branch and then defined again without a `sig`;
/// - `unread`, defined again in one branch under a `sig` the reader
///   cannot read for it (a parameter the method lacks);
/// - `pair`, whose branches write `[::Token, Token]` and `[Token, ::Token]`;
/// - `boxed` (`::Box[Integer]`, `Box[Integer]`) and `klass`
///   (`T.class_of(::Token)`, `T.class_of(Token)`), written differently;
/// - `value`, an `attr_reader` on the instance side, whose branches sign
///   `def self.value`.
///
/// `hidden`, signed before `private def` in both branches, keeps its type.
#[test]
fn a_load_time_branch_types_nothing_a_later_definition_or_spelling_unsettles() {
    let source = r#"class Outer
  class Token; end
  class Box; end

  attr_reader :value

  if ENV["A"]
    sig { returns(String) }
    def replaced; "a"; end

    sig { returns(String) }
    def unread; "a"; end

    sig { params(x: Integer).returns(Integer) }
    def unread; 1; end

    sig { returns([::Token, Token]) }
    def pair; end

    sig { returns(::Box[Integer]) }
    def boxed; end

    sig { returns(T.class_of(::Token)) }
    def klass; end

    sig { returns(String) }
    def self.value; "a"; end

    sig { returns(String) }
    private def hidden; "a"; end
  else
    sig { returns(String) }
    def replaced; "b"; end

    sig { returns(String) }
    def unread; "b"; end

    sig { returns([Token, ::Token]) }
    def pair; end

    sig { returns(Box[Integer]) }
    def boxed; end

    sig { returns(T.class_of(Token)) }
    def klass; end

    sig { returns(String) }
    def self.value; "b"; end

    sig { returns(String) }
    private def hidden; "b"; end
  end

  def replaced; 1; end
end
"#;
    assert_eq!(declared(source, "Outer"), vec!["hidden"]);
}

/// A relative name means what the lexical nesting makes it: `Token` in
/// `class Outer; class Part` and in `class Outer::Part` may be two
/// classes, so a branch without `else` in the second does not settle a
/// `value` the first signed.
#[test]
fn a_relative_name_from_another_nesting_does_not_settle_a_method() {
    let source = r#"class Outer
  class Part
    sig { returns(Token) }
    def value; Token.new; end
  end
end

class Outer::Part
  if ENV["A"]
    sig { returns(Token) }
    def value; Token.new; end
  end
end
"#;
    assert_eq!(declared(source, "Outer::Part"), Vec::<String>::new());
}

/// An absolute name reads the same from any nesting: `::Token` in both
/// openings is one class, so the branch's signature agrees and settles
/// the method.
#[test]
fn an_absolute_name_from_another_nesting_settles_a_method() {
    let source = r#"class Outer
  class Part
    sig { returns(::Token) }
    def value; ::Token.new; end
  end
end

class Outer::Part
  if ENV["A"]
    sig { returns(::Token) }
    def value; ::Token.new; end
  end
end
"#;
    assert_eq!(declared(source, "Outer::Part"), vec!["value".to_string()]);
}

/// Across files: a branch's signature holds only where the file holding
/// it is read (`b.rb` is refused for its bare `private`, though `a.rb`
/// opens `Banner` with an admitted branch), and only while no other file
/// defines the method (`Widget#label`, defined in `a.rb` too);
/// `Widget#fresh`, which only the branch defines, keeps it.
#[test]
fn a_branch_signature_holds_only_for_its_own_file_and_definition() {
    use roundhouse::ingest::{ingest_app_from_tree, survey};
    let files = [
        ("db/schema.rb", "ActiveRecord::Schema.define do\nend\n"),
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        (
            "lib/a.rb",
            "class Banner\n  def label; 1; end\n\n  if ENV[\"A\"]\n    def other; 1; end\n  end\nend\n\nclass Widget\n  def label; 1; end\nend\n",
        ),
        (
            "lib/b.rb",
            "class Banner\n  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n  else\n    sig { returns(String) }\n    def label; \"b\"; end\n  end\n\n  if ENV[\"B\"]\n    private\n\n    def bad; 1; end\n  end\nend\n",
        ),
        (
            "lib/c.rb",
            "class Widget\n  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n\n    sig { returns(String) }\n    def fresh; \"f\"; end\n  end\nend\n",
        ),
    ];
    survey::activate();
    let result = ingest_app_from_tree(
        files.iter().map(|(path, text)| (std::path::PathBuf::from(path), text.as_bytes().to_vec())).collect(),
    );
    survey::drain();
    let app = result.expect("survey ingest recovers");
    let signature = |class: &str, method: &str| {
        app.rbs_signatures.get(&ClassId(Symbol::new(class))).and_then(|methods| methods.get(&Symbol::new(method))).cloned()
    };
    assert_eq!(signature("Banner", "label"), None);
    assert_eq!(signature("Widget", "label"), None);
    assert!(signature("Widget", "fresh").is_some(), "Widget#fresh keeps its signature");
}

/// Branches agree on absolute names however each one nests the class:
/// one arm opens `Wrapper::Outer::Part` as `module Outer; class Part`,
/// the other as `class Outer::Part`. With `::Token` in both, `value`
/// keeps its signature; with a relative `Token`, which each nesting may
/// read as another class, `label` stays inferred.
#[test]
fn branches_agree_on_an_absolute_name_across_nestings() {
    let source = r#"module Wrapper
  if ENV["A"]
    module Outer
      class Part
        sig { returns(::Token) }
        def value; ::Token.new; end

        sig { returns(Token) }
        def label; Token.new; end
      end
    end
  else
    class Outer::Part
      sig { returns(::Token) }
      def value; ::Token.new; end

      sig { returns(Token) }
      def label; Token.new; end
    end
  end
end
"#;
    assert_eq!(declared(source, "Wrapper::Outer::Part"), vec!["value".to_string()]);
}

/// A type alias keeps no record of how its classes are written, so
/// branches that name a type through aliases do not agree: `Root` is
/// `::Token` and `Near` is `Token`, which may be two classes.
#[test]
fn branches_that_name_a_type_through_aliases_do_not_agree() {
    let source = r#"class Part
  Root = T.type_alias { ::Token }
  Near = T.type_alias { Token }

  if ENV["A"]
    sig { returns(Root) }
    def value; ::Token.new; end
  else
    sig { returns(Near) }
    def value; Token.new; end
  end
end
"#;
    assert_eq!(declared(source, "Part"), Vec::<String>::new());
}

fn surveyed(files: &[(&str, &str)]) -> roundhouse::App {
    use roundhouse::ingest::{ingest_app_from_tree, survey};
    let mut tree: Vec<(&str, &str)> = vec![
        ("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"reports\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n"),
        ("config/routes.rb", "Rails.application.routes.draw do\nend\n"),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n"),
    ];
    tree.extend_from_slice(files);
    survey::activate();
    let result = ingest_app_from_tree(
        tree.iter().map(|(path, text)| (std::path::PathBuf::from(path), text.as_bytes().to_vec())).collect(),
    );
    survey::drain();
    result.expect("survey ingest recovers")
}

fn signature(app: &roundhouse::App, class: &str, method: &str) -> Option<roundhouse::ty::Ty> {
    app.rbs_signatures.get(&ClassId(Symbol::new(class))).and_then(|methods| methods.get(&Symbol::new(method))).cloned()
}

/// A branch signature holds only for a class its file was read for: a
/// library file that opens `Report` with an admitted branch does not
/// admit the branch in the model's own body, which the model reader
/// refuses. `Report#label` stays inferred. (Today a survey leaves out the
/// whole model file, `ReportFormat` too; the gate pairs file and class
/// so it does not rest on that.)
#[test]
fn a_branch_signature_holds_only_for_the_opening_that_was_read() {
    let branch = "  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n  else\n    sig { returns(String) }\n    def label; \"b\"; end\n  end\n";
    let report = format!("class Report < ApplicationRecord\n  def label; 1; end\n\n{branch}end\n\nclass ReportFormat\n  def name; \"plain\"; end\nend\n");
    let app = surveyed(&[
        ("app/models/report.rb", report.as_str()),
        ("lib/report_extras.rb", "class Report\n  if ENV[\"B\"]\n    def extra; 1; end\n  end\nend\n"),
    ]);
    assert_eq!(signature(&app, "Report", "label"), None);
}

/// A branch signature dropped for its file leaves the spelling of the
/// signature it would have replaced: `Outer#value` keeps `::Token` from
/// `a.rb`, though `b.rb` (refused for its bare `private`) writes it too.
#[test]
fn a_dropped_branch_signature_leaves_the_earlier_spelling() {
    let app = surveyed(&[
        ("lib/a.rb", "class Token; end\n\nclass Outer\n  class Token; end\n\n  sig { returns(::Token) }\n  def value; ::Token.new; end\nend\n"),
        ("lib/b.rb", "class Outer\n  if ENV[\"A\"]\n    sig { returns(::Token) }\n    def value; ::Token.new; end\n  else\n    sig { returns(::Token) }\n    def value; ::Token.new; end\n  end\n\n  if ENV[\"B\"]\n    private\n\n    def bad; 1; end\n  end\nend\n"),
    ]);
    let spelled = app.rbs_spellings.get(&ClassId(Symbol::new("Outer"))).and_then(|methods| methods.get(&Symbol::new("value")));
    assert_eq!(spelled.and_then(|s| s.get("Token")).map(|(written, _)| written.as_str()), Some("::Token"), "{spelled:?}");
}

/// The table keys a signature by name, read by both sides: a branch that
/// signs `def self.label` does not type `Widget#label`, an instance
/// method another file defines without a signature.
#[test]
fn a_branch_signature_for_one_side_does_not_type_the_other_sides_method_elsewhere() {
    let app = surveyed(&[
        ("lib/a.rb", "class Widget\n  if ENV[\"A\"]\n    sig { returns(String) }\n    def self.label; \"a\"; end\n  else\n    sig { returns(String) }\n    def self.label; \"b\"; end\n  end\nend\n"),
        ("lib/b.rb", "class Widget\n  def label; 1; end\nend\n"),
    ]);
    assert_eq!(signature(&app, "Widget", "label"), None);
}

/// A `T::Struct` property defines its reader on the instance side, signed.
/// Branches that sign `def self.value` then define `value` on both sides,
/// which keeps neither signature: the singleton's `String` must not type
/// the property's reader.
#[test]
fn a_struct_property_counts_on_the_instance_side() {
    let source = r#"class Point < T::Struct
  prop :value, Integer

  if ENV["A"]
    sig { returns(String) }
    def self.value; "a"; end
  else
    sig { returns(String) }
    def self.value; "b"; end
  end
end
"#;
    assert_eq!(declared(source, "Point"), vec!["value=".to_string()]);
}

/// A branch is read as the class reader admits it: a reload guard around
/// its own declaration is the declaration, so the unsigned `Part#value`
/// in the `else` counts and the branches do not agree.
#[test]
fn a_reload_guarded_declaration_in_a_branch_counts() {
    let source = r#"class Outer
  if ENV["A"]
    class Part
      sig { returns(String) }
      def value; "a"; end
    end
  else
    class Part
      def value; 1; end
    end unless defined?(Part)
  end
end
"#;
    assert_eq!(declared(source, "Outer::Part"), Vec::<String>::new());
}

/// A relative name agrees only where the lexical scopes around the two
/// definitions are the same. `class A::B; class C` and `module A; class
/// B::C` open one class, but `Token` may be `Wrapper::A::B::Token` in one
/// and `Wrapper::A::Token` in the other, so `value` stays inferred. Arms
/// that open the class alike agree on a relative `String`.
#[test]
fn a_relative_name_agrees_only_within_the_same_lexical_scopes() {
    let apart = r#"module Wrapper
  if ENV["A"]
    class A::B
      class C
        sig { returns(Token) }
        def value; Token.new; end
      end
    end
  else
    module A
      class B::C
        sig { returns(Token) }
        def value; Token.new; end
      end
    end
  end
end
"#;
    assert_eq!(declared(apart, "Wrapper::A::B::C"), Vec::<String>::new());
    let alike = r#"module Wrapper
  if ENV["A"]
    class A::B
      class C
        sig { returns(String) }
        def label; "a"; end
      end
    end
  else
    class A::B
      class C
        sig { returns(String) }
        def label; "b"; end
      end
    end
  end
end
"#;
    assert_eq!(declared(alike, "Wrapper::A::B::C"), vec!["label".to_string()]);
}

/// Which of two files' definitions of a method holds depends on load
/// order, so a branch's signature does not type a method another file
/// defines too, even where every path through the branch defines it.
#[test]
fn a_branch_signature_does_not_hold_where_another_file_defines_the_method() {
    let app = surveyed(&[
        ("lib/a.rb", "class Widget\n  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n  else\n    sig { returns(String) }\n    def label; \"b\"; end\n  end\nend\n"),
        ("lib/b.rb", "class Widget\n  def label; 1; end\nend\n"),
    ]);
    assert_eq!(signature(&app, "Widget", "label"), None);
}

/// A reload-guarded declaration in a file of its own defines its methods
/// as the class reader admits it: `a.rb`'s `Widget#label` counts, so the
/// branch in `b.rb`, which not every path takes, does not type it.
#[test]
fn a_reload_guarded_declaration_counts_for_its_file() {
    let app = surveyed(&[
        ("lib/a.rb", "class Widget\n  def label; 1; end\nend unless defined?(Widget)\n"),
        ("lib/b.rb", "class Widget\n  if ENV[\"A\"]\n    sig { returns(String) }\n    def label; \"a\"; end\n  end\nend\n"),
    ]);
    assert_eq!(signature(&app, "Widget", "label"), None);
}

/// A `T::Enum` defines `serialize` on its instances. Branches that sign
/// `self.serialize` then define it on both sides, which keeps neither
/// signature, so the class method's `Integer` does not type the
/// instance's `serialize`.
#[test]
fn an_enum_s_generated_methods_count_on_their_sides() {
    let source = r#"class Kind < T::Enum
  enums do
    Plain = new("plain")
  end

  if ENV["A"]
    #: () -> Integer
    def self.serialize; 1; end
  else
    #: () -> Integer
    def self.serialize; 2; end
  end
end
"#;
    assert!(!declared(source, "Kind").contains(&"serialize".to_string()), "{:?}", declared(source, "Kind"));
}

/// A property's type is spelled as written, so branches whose properties
/// write `::Token` and `Token`, two classes inside `Outer`, do not agree.
#[test]
fn branches_compare_how_their_properties_spell_a_type() {
    let source = r#"class Token; end

class Outer
  class Token; end

  if ENV["A"]
    class Point < T::Struct
      prop :value, ::Token
    end
  else
    class Point < T::Struct
      prop :value, Token
    end
  end
end
"#;
    assert_eq!(declared(source, "Outer::Point"), Vec::<String>::new());
}

/// A reload-guarded declaration in a branch may not run (the class may be
/// there already), so it is no sure replacement: the earlier
/// `Part#value` (`Integer`) still counts, and the branches' `String`
/// does not type it.
#[test]
fn a_reload_guarded_declaration_in_a_branch_is_no_sure_replacement() {
    let source = r#"class Outer
  class Part
    sig { returns(Integer) }
    def value; 1; end
  end

  if ENV["A"]
    class Part
      sig { returns(String) }
      def value; "a"; end
    end unless defined?(Part)
  else
    class Part
      sig { returns(String) }
      def value; "b"; end
    end unless defined?(Part)
  end
end
"#;
    assert_eq!(declared(source, "Outer::Part"), Vec::<String>::new());
}

/// Across files, too, a name defined on both sides keeps no signature:
/// `a.rb`'s property signs `Point#value`, and `b.rb` defines
/// `Point.value`.
#[test]
fn a_property_signature_does_not_hold_where_another_file_defines_the_class_method() {
    let app = surveyed(&[
        ("lib/a.rb", "class Point < T::Struct\n  prop :value, Integer\nend\n"),
        ("lib/b.rb", "class Point\n  def self.value; \"x\"; end\nend\n"),
    ]);
    assert_eq!(signature(&app, "Point", "value"), None);
}

/// A property whose type the reader cannot read still defines its reader
/// on the instance side, so the branches' `self.value` keeps no signature.
#[test]
fn a_property_with_an_unread_type_still_counts_on_the_instance_side() {
    let source = r#"class Point < T::Struct
  prop :value, T.unreadable(1)

  if ENV["A"]
    sig { returns(String) }
    def self.value; "a"; end
  else
    sig { returns(String) }
    def self.value; "b"; end
  end
end
"#;
    assert!(!declared(source, "Point").contains(&"value".to_string()), "{:?}", declared(source, "Point"));
}

/// A reload-guarded reopening may not run: where the class is there
/// already, the earlier `Part#value` (`Integer`) holds, so the guarded
/// `String` does not type it.
#[test]
fn a_reload_guarded_reopening_is_no_sure_replacement() {
    let source = r#"class Part
  sig { returns(Integer) }
  def value; 1; end
end

class Part
  sig { returns(String) }
  def value; "a"; end
end unless defined?(Part)
"#;
    assert_eq!(declared(source, "Part"), Vec::<String>::new());
}

/// Where the guarded reopening agrees with what came before, the
/// signature holds whichever runs.
#[test]
fn a_reload_guarded_reopening_that_agrees_keeps_the_signature() {
    let source = r#"class Part
  sig { returns(Integer) }
  def value; 1; end
end

class Part
  sig { returns(Integer) }
  def value; 2; end
end unless defined?(Part)
"#;
    assert_eq!(declared(source, "Part"), vec!["value".to_string()]);
}

/// A `T::Enum` reopening whose members say nothing leaves the generated
/// names unsigned: the branches' `self.values` signature, read before,
/// does not survive as one read outside any branch.
#[test]
fn an_enum_reopening_clears_what_was_read_for_its_generated_methods() {
    let source = r#"class Kind < T::Enum
  if ENV["A"]
    #: () -> String
    def self.values; "a"; end
  else
    #: () -> String
    def self.values; "b"; end
  end
end

class Kind < T::Enum
  def marker; 0; end
end
"#;
    assert!(!declared(source, "Kind").contains(&"values".to_string()), "{:?}", declared(source, "Kind"));
}
