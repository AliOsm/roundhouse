//! Records over an `hstore` column beside the reads and writes of `hstore_column.rs`: a copy's value, a simple
//! projection, an app's own writer, an accessor's first write and `deep_merge`. A json column stands beside it where
//! both take the same path. Each answer is native Rails 8.1's.

use super::emit_and_run::{Overlay, empty_app};
use roundhouse::project::BuildTarget;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  enable_extension "hstore"

  create_table "lamps", force: :cascade do |t|
    t.string "name"
    t.hstore "options"
    t.json "extra"
  end

  create_table "shades", force: :cascade do |t|
    t.string "name"
    t.hstore "options"
    t.json "extra"
  end
end
"#;

/// The projections are the model's: the script is run as it is, and only the app's own calls are lowered.
const LAMP: &str = r#"class Lamp < ApplicationRecord
  store_accessor :options, :color, :level

  validates :color, inclusion: { in: %w[red blue] }, allow_nil: true

  def self.all_options = Lamp.pluck(:options)

  def self.options_named(name) = Lamp.where(name: name).pluck(:options)

  def self.option_counts = Lamp.group(:options).count

  def merge_level(level)
    update!(options: options.deep_merge(level: level))
  end
end
"#;

const SHADE: &str = r#"class Shade < ApplicationRecord
  def options=(value)
    super(value.transform_values { |held| held.to_s.upcase })
  end

  def extra=(value)
    super(value.merge("seen" => true))
  end
end
"#;

fn app(lamp: &str) -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/lamp.rb", lamp)
        .write("app/models/shade.rb", SHADE)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

const PROBE: &str = r##"made = Lamp.create!(name: "a", options: { "color" => "red" }, extra: { "k" => 0 })
source = Lamp.find(made.id)
source.options["level"] = "1"
source.extra["k"] = 1
copy = source.dup
copy.options["color"] = "blue"
copy.extra["k"] = 2
source.update!(name: "renamed")
copy.save!
got = [Lamp.find(made.id).options, Lamp.find(copy.id).options]
raise "dup: #{got.inspect}" unless got == [{ "color" => "red", "level" => "1" }, { "color" => "blue", "level" => "1" }]
got = [Lamp.find(made.id).extra["k"], Lamp.find(copy.id).extra["k"]]
raise "dup of json: #{got.inspect}" unless got == [1, 2]
raise "dup before a read" unless Lamp.find(made.id).dup.options == { "color" => "red", "level" => "1" }

got = Lamp.options_named("renamed")
raise "pluck: #{got.inspect}" unless got == [{ "color" => "red", "level" => "1" }]
got = Lamp.all_options.map { |options| options["color"] }
raise "pluck of all: #{got.inspect}" unless got == ["red", "blue"]

lamp = Lamp.new(color: :red)
raise "first write: #{lamp.color.inspect} #{lamp.options.inspect}" unless lamp.valid? && lamp.options == { "color" => "red" }
lamp = Lamp.new(level: 5)
raise "first level: #{lamp.level.inspect}" unless lamp.level == "5"
lamp = Lamp.new
lamp.color = nil
raise "nil written: #{lamp.options.inspect}" unless lamp.options == {}
lamp.color = "blue"
raise "second write: #{lamp.options.inspect}" unless lamp.options == { "color" => "blue" }

shade = Shade.new(name: "s")
raise "own writer, not given: #{shade.options.inspect} #{shade.extra.inspect}" unless shade.options.nil? && shade.extra.nil?
shade = Shade.create!(options: { "a" => "x" }, extra: { "b" => 1 })
shade = Shade.find(shade.id)
raise "own writer: #{shade.options.inspect} #{shade.extra.inspect}" unless shade.options == { "a" => "X" } && shade.extra == { "b" => 1, "seen" => true }

source = Lamp.find(made.id)
source.merge_level(2)
raise "deep_merge: #{source.options.inspect}" unless Lamp.find(made.id).options == { "color" => "red", "level" => "2" }
"##;

/// A Hash with Hash keys, on the ruby family. The third row's `{}` is what the validation's read of `color` made it.
const GROUPS: &str = r##"Lamp.create!(options: { "color" => "red" })
Lamp.create!(options: { "color" => "red" })
Lamp.create!
got = Lamp.option_counts
raise "group: #{got.inspect}" unless got == { { "color" => "red" } => 2, {} => 1 }
"##;

#[test]
fn an_hstore_value_is_its_own_records() {
    app(LAMP).run_ruby(PROBE).assert_passes();
    app(LAMP).run_ruby(GROUPS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel compiler"]
fn an_hstore_value_is_its_own_records_on_spinel() {
    app(LAMP).run_spinel_with_db(PROBE).assert_passes();
}

/// Spinel holds no Hash of String and Symbol keys, so the merge is refused there as a json column's is. CRuby's tree has
/// `Hash#deep_merge`.
#[test]
fn a_deep_merge_of_other_keys_not_written_back_is_an_error() {
    let lamp = "class Lamp < ApplicationRecord\n  def merged = options.deep_merge(level: 1)\n\n  def shown = merged.size\nend\n";
    let (_, errors) = app(lamp).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("decoded JSON value")), "{errors:#?}");
    let (_, errors) = app(lamp).emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
}
