//! A value class a model declares in its body with `Data.define(...) do
//! … end` or `Struct.new(...) do … end` keeps the methods its block
//! defines, endless or not, and the model's own methods build and read
//! it. A block method reads the model's constant and a sibling value
//! class, as the block's lexical scope is the model. The probe's
//! expected values are ActiveRecord 8.1.4's answers.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/recipe.rb", r##"class Recipe < ApplicationRecord
  SHORTLIST = 2

  Tally = Data.define(:recipe, :words) do
    def distinct = words.uniq.sort
    def count = words.size
    def shortlist = distinct.first(SHORTLIST)
    def timing = Window.new(recipe.prep_minutes, recipe.cook_minutes)

    def summary
      "#{recipe.title}: #{count} words, #{distinct.size} distinct"
    end
  end

  Window = Struct.new(:low, :high) do
    def span = high - low

    def cover?(value)
      value >= low && value <= high
    end
  end

  def self.tallies(recipes)
    recipes.map { |r| Tally.new(r, r.steps.split(" ")) }
  end

  def minutes_range
    Window.new(prep_minutes, prep_minutes + cook_minutes)
  end
end
"##)
        .write("app/models/admin/menu.rb", r##"module Admin
  class Menu < ApplicationRecord
    Pair = Data.define(:first, :second) do
      def total = first + second
    end

    Scale = Struct.new(:factor) do
      def apply(value) = value * factor
    end

    def self.priced(first, second)
      Scale.new(3).apply(Pair.new(first, second).total)
    end
  end
end
"##)
        .write("app/models/memo.rb", r##"class Memo < ApplicationRecord
  JSON = Struct.new(:tag) do
    def label = tag.upcase
  end
end
"##)
        .write("app/models/ticket.rb", r##"class Ticket < ApplicationRecord
  class JSON
    def self.shout(text) = text + "!"
  end
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.check(label, ok)
    raise "#{label} differs from Rails" unless ok
  end

  # Rails: [["boil", "salt", "water"], 4, "soup: 4 words, 3 distinct"]
  def self.data_block_methods
    soup = Recipe.create!(title: "soup", steps: "boil water salt water", prep_minutes: 5, cook_minutes: 20)
    tally = Recipe.tallies([soup]).first
    [tally.distinct, tally.count, tally.summary]
  end

  # The block reads the model's constant and a sibling value class: Rails: [["boil", "salt"], 15]
  def self.data_block_reads_the_model_scope
    soup = Recipe.create!(title: "soup", steps: "boil water salt water", prep_minutes: 5, cook_minutes: 20)
    tally = Recipe.tallies([soup]).first
    [tally.shortlist, tally.timing.span]
  end

  # Rails: [5, 25, 20, true, false]
  def self.struct_block_methods
    stew = Recipe.create!(title: "stew", steps: "chop", prep_minutes: 5, cook_minutes: 20)
    range = stew.minutes_range
    [range.low, range.high, range.span, range.cover?(10), range.cover?(30)]
  end

  # A model nested in a module: Rails: 21
  def self.namespaced_model_value_classes
    Admin::Menu.priced(3, 4)
  end

  # A value class named JSON, and a nested class JSON, beside the model's
  # own code: the models load. Rails: ["A", "b!"]
  def self.json_named_classes
    [Memo::JSON.new("a").label, Ticket::JSON.shout("b")]
  end

  def self.run
    check("json_named_classes", json_named_classes == ["A", "b!"])
    check("data_block_methods", data_block_methods == [["boil", "salt", "water"], 4, "soup: 4 words, 3 distinct"])
    check("data_block_reads_the_model_scope", data_block_reads_the_model_scope == [["boil", "salt"], 15])
    check("namespaced_model_value_classes", namespaced_model_value_classes == 21)
    check("struct_block_methods", struct_block_methods == [5, 25, 20, true, false])
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "recipes", force: :cascade do |t|
    t.string "title"
    t.string "steps"
    t.integer "prep_minutes"
    t.integer "cook_minutes"
  end
  create_table "menus", force: :cascade do |t|
    t.string "name"
  end
  create_table "memos", force: :cascade do |t|
    t.string "body"
  end
  create_table "tickets", force: :cascade do |t|
    t.string "body"
  end
end
"##)
}

const SCRIPT: &str = "Probe.run\nputs \"probe passed\"\n";

#[test]
fn a_models_value_class_block_methods_answer_as_rails_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_models_value_class_block_methods_answer_as_rails_does_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

fn struct_constant_app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/ticket.rb", r##"class Ticket < ApplicationRecord
  Outcome = Struct.new(:ticket, :created, :reason, keyword_init: true)
  Span = Struct.new(:low, :high)

  def settle
    with_lock do
      return Outcome.new(reason: "blank") if body.nil?

      Outcome.new(ticket: self, created: true)
    end
  end

  def self.settled(body)
    outcome = create!(body: body).settle
    return outcome.reason unless outcome.ticket

    outcome.reason = "new" if outcome.created
    [outcome.ticket.body, outcome.reason]
  end

  def self.span
    span = Span.new(1)
    span.high = 4
    [span.low, span.high, Span.new(2).high]
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "tickets", force: :cascade do |t|
    t.string "body"
  end
end
"##)
}

/// Rails: `["a", "new"]`, "blank" and `[1, 4, nil]`
const STRUCT_CONSTANT_SCRIPT: &str = r#"raise Ticket.settled("a").inspect unless Ticket.settled("a") == ["a", "new"]
raise Ticket.settled(nil).inspect unless Ticket.settled(nil) == "blank"
raise Ticket.span.inspect unless Ticket.span == [1, 4, nil]
puts "probe passed"
"#;

#[test]
fn a_models_struct_constant_without_a_block_is_the_class_it_defines() {
    let errors = struct_constant_app().check_errors();
    assert!(errors.is_empty(), "{errors:?}");
    let errors = struct_constant_app().edit("app/models/ticket.rb", "Span.new(2).high", "Span.new(2).width").check_errors();
    assert!(matches!(errors.as_slice(), [error] if error.contains("no known method `width` on Ticket::Span")), "{errors:?}");
    let run = struct_constant_app().run_ruby(STRUCT_CONSTANT_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);

    let given = |rest: &str, call: &str| {
        struct_constant_app().write("app/models/ticket.rb", &format!(
            "class Ticket < ApplicationRecord\n  Span = Struct.new(:low, :high{rest})\n\n  def self.top = {call}\nend\n"
        ))
    };
    for (rest, call) in [
        ("", "(Span.new(low: 1, high: 3).low + 1) + Span.new(low: 1, high: 3).high"),
        ("", "Span.new(high: 4).high + 1"),
        ("", "Span.new(**{ low: 1, high: \"4\" }).low + 4"),
        ("", "Span.new(low: 1, **{ high: \"4\" }).low + 4"),
        ("", "Span.new(1, high: 4).high.fetch(:high) + 1"),
        ("", "Span.new({ low: 1, high: 4 }).low.fetch(:high) + 1"),
        (", keyword_init: false", "Span.new(low: 1, high: 4).low.fetch(:high) + 1"),
    ] {
        given(rest, call).run_ruby("raise Ticket.top.inspect unless Ticket.top == 5\n").assert_passes();
    }
    let errors = given("", "Span.new(low: \"1\", high: 4).low + 1").check_errors();
    assert!(!errors.is_empty() && errors.iter().all(|e| e.contains("String")), "{errors:?}");

    for block in ["", " do\n    def twice = low\n  end"] {
        let app = || struct_constant_app().write("app/models/ticket.rb", &format!(
            "class Ticket < ApplicationRecord\n  Span = Struct.new(:low){block}\n  Span = \"written again\"\n\n  def self.top = Span.upcase\nend\n"
        ));
        let errors = app().check_errors();
        assert!(errors.is_empty(), "{errors:?}");
        let (emitted, _) = app().emit(BuildTarget::Ruby);
        assert_eq!(emitted.join("app/models/ticket/span.rb").exists(), !block.is_empty(), "{block}");
    }

    // A nested class's `Span` is another constant, unless the write names the model.
    let nested = |within: &str, write: &str, call: &str| {
        struct_constant_app().write("app/models/ticket.rb", &format!(
            "class Ticket < ApplicationRecord\n  Span = Struct.new(:low)\n\n  {within}\n    {write}\n  end\n\n  def self.top = {call}\nend\n"
        ))
    };
    for (within, write) in [
        ("class Nested", "Span = \"nested\""),
        ("module Nested", "self::Span = \"nested\""),
        ("class << self", "Span = \"nested\""),
    ] {
        let errors = nested(within, write, "Span.new(5).low").check_errors();
        assert!(errors.is_empty(), "{within} {write}: {errors:?}");
        let errors = nested(within, write, "Span.new(5).width").check_errors();
        assert!(matches!(errors.as_slice(), [error] if error.contains("no known method `width` on Ticket::Span")), "{within} {write}: {errors:?}");
    }
    nested("class Nested", "Span = \"nested\"", "Span.new(5).low").run_ruby("raise Ticket.top.inspect unless Ticket.top == 5\n").assert_passes();
    for (within, write) in [
        ("class Nested", "Ticket::Span = \"written again\""),
        ("class ::Ticket", "Span = \"written again\""),
        ("module ::Nested", "Span = \"another\""),
    ] {
        let errors = nested(within, write, "Span.upcase").check_errors();
        assert!(!errors.iter().any(|e| e.contains("Ticket::Span")), "{within} {write}: {errors:?}");
    }
}

/// Ruby's own Struct: it is a Hash key by its members, which a class with their readers is not.
#[test]
fn the_ruby_family_writes_a_models_struct_constant_without_a_block_as_it_stands() {
    for target in [BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel] {
        let (emitted, errors) = struct_constant_app().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:?}");
        let model = std::fs::read_to_string(emitted.join("app/models/ticket.rb")).unwrap();
        assert!(model.contains("  Outcome = Struct.new(:ticket, :created, :reason, keyword_init: true)\n  Span = Struct.new(:low, :high)\n"), "{target:?}: {model}");
        assert!(!emitted.join("app/models/ticket/span.rb").exists(), "{target:?}");
    }
    let run = struct_constant_app().run_ruby(r#"raise "not a Struct" unless Ticket::Span.new(1, 2).is_a?(Struct)
raise "not equal" unless ({ Ticket::Span.new(1, 2) => :found })[Ticket::Span.new(1, 2)] == :found
raise "keywords" unless Ticket::Span.new(low: 1, high: 2).high == 2
puts "probe passed"
"#);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

/// A type read from the struct is no class the target can write.
#[test]
fn every_target_but_the_ruby_family_refuses_a_models_struct_constant_without_a_block() {
    let others = [BuildTarget::Blog, BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel];
    for target in BuildTarget::ALL.iter().copied().filter(|t| !others.contains(t)) {
        let (_, errors) = struct_constant_app().emit(target);
        assert!(errors.iter().any(|e| e.contains("Struct is not available as a class/module value")), "{target:?}: {errors:?}");
    }
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_models_struct_constant_without_a_block_is_the_class_it_defines_on_spinel() {
    let run = struct_constant_app().run_spinel_with_db(STRUCT_CONSTANT_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}
