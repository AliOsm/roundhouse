//! Fixture values of an `hstore` column, as Rails inserts them: a row's value goes through the column type's
//! `serialize` (`OID::Hstore`), which writes a Hash's keys and values by their `to_s`, a String as it is, and nil NULL.
//! What it leaves for PostgreSQL to refuse is an ingest error (unit tests in `src/ingest/fixture.rs`).

use super::emit_and_run::{Overlay, empty_app};
use roundhouse::project::BuildTarget;
use std::process::Command;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  enable_extension "hstore"

  create_table "lamps", force: :cascade do |t|
    t.string "name"
    t.hstore "options"
    t.hstore "presets", default: { "dim" => 1 }
    t.json "extra"
  end
end
"#;

const FIXTURES: &str = r#"<% shade = "dark" %>
flat:
  name: flat
  options: { color: red, level: 3, lit: true, "odd \"key\"": "a\\b", none: ~ }
nested:
  options:
    size: { w: 1, unit: cm }
    list: [1, two]
    ratio: 1.5
rendered:
  options: <%= { color: "red", level: 3, none: nil, size: { w: 1 } }.to_json %>
generated:
  options: <%= JSON.generate({ "color" => "blue" }) %>
literal:
  options: <%= '{"color":"green"}' %>
tags:
  options: { color: <%= shade %>, note: "<%= 1 + 1 %> x", none: <%= nil %> }
stored:
  options: '"color"=>"blue", "none"=>NULL'
nothing:
  options: ~
  presets: ~
  extra: { color: red }
bare:
  options:
blank:
  options: ""
empty:
  options: {}
"#;

const TEST: &str = r##"require "test_helper"

class LampTest < ActiveSupport::TestCase
  test "options" do
    assert_equal({ "color" => "red", "level" => "3", "lit" => "true", "odd \"key\"" => "a\\b", "none" => nil }, lamps(:flat).options)
    assert_equal({ "size" => { "w" => 1, "unit" => "cm" }.to_s, "list" => [1, "two"].to_s, "ratio" => "1.5" }, lamps(:nested).options)
    assert_equal({ "color" => "red", "level" => "3", "none" => nil, "size" => { "w" => 1 }.to_s }, lamps(:rendered).options)
    assert_equal({ "color" => "blue" }, lamps(:generated).options)
    assert_equal({ "color" => "green" }, lamps(:literal).options)
    assert_equal({ "color" => "dark", "note" => "2 x", "none" => nil }, lamps(:tags).options)
    assert_equal({ "color" => "blue", "none" => nil }, lamps(:stored).options)
  end

  test "null is not an empty hstore" do
    assert_nil lamps(:nothing).options
    assert_nil lamps(:nothing).presets
    assert_nil lamps(:bare).options
    assert_equal({ "dim" => "1" }, lamps(:bare).presets)
    assert_equal({}, lamps(:blank).options)
    assert_equal({}, lamps(:empty).options)
    assert_equal 2, Lamp.where(options: nil).count
  end

  test "a json column beside it keeps its JSON" do
    assert_equal({ "color" => "red" }, lamps(:nothing).extra)
  end
end
"##;

const HELPER: &str = r#"ENV["RAILS_ENV"] ||= "test"
require_relative "../config/environment"
require "rails/test_help"

module ActiveSupport
  class TestCase
    fixtures :all
  end
end
"#;

fn app() -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/lamp.rb", "class Lamp < ApplicationRecord\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("test/fixtures/lamps.yml", FIXTURES)
        .write("test/models/lamp_test.rb", TEST)
        .write("test/test_helper.rb", HELPER)
}

#[test]
fn a_fixture_value_is_the_text_hstore_stores() {
    app().run_test("test/models/lamp_test.rb").assert_passes();
}

/// The same test, compiled as the emitted Makefile's spinel-test recipe compiles one.
#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_fixture_value_is_the_text_hstore_stores_on_spinel() {
    let (emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let compiler = std::env::var("SPINEL").unwrap_or_else(|_| "spinel".into());
    let compiled = Command::new(&compiler)
        .args(["-O", "0", "--no-inline-hot", "test/lamp_test.rb", "-o", "lamp_test"])
        .current_dir(&*emitted)
        .output()
        .expect("spawn spinel");
    assert!(
        compiled.status.success(),
        "spinel test/lamp_test.rb in {}:\n{}{}",
        emitted.display(),
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(emitted.join("lamp_test")).current_dir(&*emitted).output().expect("run");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success() && stdout.contains("LampTest: 3 tests passed"),
        "{stdout}{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
