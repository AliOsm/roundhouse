//! `t.hstore`: a Hash of Strings over PostgreSQL's text for it. Rails' own answers on PostgreSQL are
//! `tests/hstore_columns_pg_runtime.rs`'s; here the emitted program runs on SQLite, which stores the same text.

use super::emit_and_run::{Overlay, empty_app};

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  enable_extension "hstore"

  create_table "lamps", force: :cascade do |t|
    t.string "name"
    t.hstore "options"
    t.hstore "labels", default: {}, null: false
    t.hstore "presets", default: { "dim" => 1, "warm" => nil }
  end
end
"#;

fn lamps(schema: &str) -> Overlay {
    empty_app()
        .write("db/schema.rb", schema)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/lamp.rb", "class Lamp < ApplicationRecord\n  store_accessor :options, :color\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

const PROBE: &str = r##"lamp = Lamp.new(name: "a")
got = [lamp.options, lamp.labels, lamp.presets]
raise "new: #{got.inspect}" unless got == [nil, {}, { "dim" => "1", "warm" => nil }]
lamp.color = "red"
lamp.options["on"] = false
lamp.options["odd \"key\""] = "a\\b, \"c\"=>d"
raise "held: #{lamp.options.inspect}" unless lamp.options["on"] == false
lamp.save!
raise "saved: #{lamp.options.inspect}" unless lamp.options["on"] == "false"
found = Lamp.find(lamp.id)
got = [found.color, found.options]
raise "found: #{got.inspect}" unless got == ["red", { "color" => "red", "on" => "false", "odd \"key\"" => "a\\b, \"c\"=>d" }]
raise "clean" if found.changed?
found.options = { "b" => 2, "a" => nil }
raise "assigned: #{found.options.inspect}" unless found.options == { "b" => "2", "a" => nil } && found.changed?
found.save!
raise "resaved" unless Lamp.find(lamp.id).options == { "a" => nil, "b" => "2" }
written = Lamp.type_for_attribute("options").serialize({ "a" => 1, "b" => nil })
raise "type: #{written.inspect}" unless written == "\"a\"=>\"1\", \"b\"=>NULL"
"##;

#[test]
fn an_hstore_column_is_a_hash_of_strings() {
    lamps(SCHEMA).run_ruby(PROBE).assert_passes();
}

#[test]
#[ignore = "requires the Spinel compiler"]
fn an_hstore_column_is_a_hash_of_strings_on_spinel() {
    lamps(SCHEMA).run_spinel_with_db(PROBE).assert_passes();
}

/// A column's default is no change of the record's, and the `ActionController::Parameters` a form gives writes its pairs.
#[test]
fn a_create_reports_what_was_set_and_params_are_a_hash() {
    lamps(SCHEMA)
        .run_ruby(
            r##"made = Lamp.create!(name: "a")
raise "defaults: #{made.saved_changes.inspect}" if made.saved_changes.key?("labels") || made.saved_changes.key?("presets")
made = Lamp.create!(labels: { "x" => 1 })
raise "set: #{made.saved_changes.inspect}" unless made.saved_changes["labels"] == [{}, { "x" => "1" }]
params = ActionController::Parameters.new(options: { color: "red", level: 3 }).permit(options: {})
lamp = Lamp.new
lamp.options = params[:options]
raise "assigned: #{lamp.options.inspect}" unless lamp.options == { "color" => "red", "level" => "3" }
lamp.save!
raise "stored" unless Lamp.find(lamp.id).options == { "color" => "red", "level" => "3" }
"##,
        )
        .assert_passes();
}

/// A fixture's mapping is the Hash Rails casts, and its String is hstore's own text.
#[test]
fn a_fixture_fills_an_hstore_column() {
    lamps(SCHEMA)
        .write("test/fixtures/lamps.yml", "one:\n  name: one\n  options:\n    color: red\n    level: 3\ntwo:\n  name: two\n  options: '\"color\"=>\"blue\"'\n")
        .write(
            "test/models/lamp_test.rb",
            "require \"test_helper\"\n\nclass LampTest < ActiveSupport::TestCase\n  test \"options\" do\n    assert_equal({ \"color\" => \"red\", \"level\" => \"3\" }, lamps(:one).options)\n    assert_equal \"blue\", lamps(:two).color\n  end\nend\n",
        )
        .write("test/test_helper.rb", "ENV[\"RAILS_ENV\"] ||= \"test\"\nrequire_relative \"../config/environment\"\nrequire \"rails/test_help\"\n\nmodule ActiveSupport\n  class TestCase\n    fixtures :all\n  end\nend\n")
        .run_test("test/models/lamp_test.rb")
        .assert_passes();
}

/// The migrations and the schema a program runs itself: a Hash default is the column's text, and a model a migration
/// defines over the table reads and writes a Hash.
#[test]
fn a_migration_run_by_the_program_writes_hstore() {
    lamps(SCHEMA)
        .run_ruby(
            r##"conn = ActiveRecord::Base.connection
conn.create_table(:boxes) do |t|
  t.string :name
  t.hstore :extra, default: { a: 1, "b" => nil }
end
conn.add_column(:boxes, :more, :hstore, default: { "c" => "it's" })
conn.execute("INSERT INTO boxes (name) VALUES ('x')")
got = [conn.select_value("SELECT extra FROM boxes"), conn.select_value("SELECT more FROM boxes")]
raise "defaults: #{got.inspect}" unless got == ["\"a\"=>\"1\", \"b\"=>NULL", "\"c\"=>\"it's\""]
model = Class.new(ActiveRecord::Base) { self.table_name = "lamps" }
made = model.create!(name: "m", options: { "k" => 1 })
got = [model.find(made.id).options, Lamp.find(made.id).options]
raise "model: #{got.inspect}" unless got == [{ "k" => "1" }, { "k" => "1" }]
box = Class.new(ActiveRecord::Base) { self.table_name = "boxes" }
made = box.create!(name: "own", extra: { "k" => 1 })
got = [conn.select_value("SELECT extra FROM boxes WHERE name = 'own'"), box.find(made.id).extra]
raise "own table: #{got.inspect}" unless got == ["\"k\"=>\"1\"", { "k" => "1" }]
conn.change_column_default(:boxes, :extra, { "e" => 5 })
conn.change_column_default(:lamps, :options, { "a" => 1 })
conn.execute("INSERT INTO boxes (name) VALUES ('y')")
conn.execute("INSERT INTO lamps (name) VALUES ('y')")
got = [conn.select_value("SELECT extra FROM boxes WHERE name = 'y'"), Lamp.find_by!(name: "y").options]
raise "new default: #{got.inspect}" unless got == ["\"e\"=>\"5\"", { "a" => "1" }]
conn.drop_table(:boxes)
ActiveRecord::Tasks::DatabaseTasks.load_ruby_schema(<<~SCHEMA)
  ActiveRecord::Schema[8.1].define(version: 2) do
    enable_extension "hstore"

    create_table "boxes", force: :cascade do |t|
      t.hstore "extra", default: {"d" => "2"}, null: false
    end
  end
SCHEMA
conn.execute("INSERT INTO boxes DEFAULT VALUES")
got = conn.select_value("SELECT extra FROM boxes")
raise "schema: #{got.inspect}" unless got == "\"d\"=>\"2\""
dumped = StringIO.new
ActiveRecord::SchemaDumper.dump(ActiveRecord::Base.connection_pool, dumped)
raise dumped.string unless dumped.string.include?("t.hstore \"extra\", default: {\"d\" => \"2\"}, null: false")
raise "extensions" if dumped.string.include?("enable_extension")
"##,
        )
        .assert_passes();
}

/// activerecord-import writes a row's Hash and a record's held one as the column's text.
#[test]
fn a_bulk_import_writes_an_hstore_column() {
    let lock = "GEM\n  remote: https://rubygems.org/\n  specs:\n    activerecord-import (2.3.0)\n      activerecord (>= 4.2)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  activerecord-import\n";
    lamps(SCHEMA)
        .write("Gemfile.lock", lock)
        // The app's own call is what ships the import runtime.
        .write("app/models/loader.rb", "class Loader\n  def self.load(rows)\n    Lamp.import(rows)\n  end\nend\n")
        .run_ruby(
            r##"Loader.load([{ name: "a", options: { color: :red, n: 1 } }, { name: "b", options: nil }])
held = Lamp.new(name: "c", options: { "x" => "1" })
held.options["y"] = 2
Loader.load([held])
got = Lamp.order(:name).pluck(:options)
raise "import: #{got.inspect}" unless got == [{ "color" => "red", "n" => "1" }, nil, { "x" => "1", "y" => "2" }]
"##,
        )
        .assert_passes();
}

/// A target whose runtime has no hstore codec refuses the column.
#[test]
fn an_hstore_column_is_refused_where_nothing_reads_it() {
    use roundhouse::project::BuildTarget;
    for target in [BuildTarget::Rust, BuildTarget::Typescript, BuildTarget::Go] {
        let (_, errors) = lamps(SCHEMA).emit(target);
        assert!(errors.iter().any(|e| e.contains("`options` is a PostgreSQL hstore column")), "{target:?}: {errors:#?}");
    }
}
