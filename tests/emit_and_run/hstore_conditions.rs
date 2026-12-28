//! A Hash in a condition on one of the model's own columns is that column's value, as Rails' `has_column?` makes it:
//! compared with what an `hstore` or a json column stores, never left out. Each answer is native Rails 8.1's.

use super::emit_and_run::{Overlay, empty_app};

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  enable_extension "hstore"

  create_table "rooms", force: :cascade do |t|
    t.string "title"
  end

  create_table "lamps", force: :cascade do |t|
    t.integer "room_id"
    t.string "name"
    t.hstore "options"
    t.json "extra"
  end
end
"#;

const ROOM: &str = r#"class Room < ApplicationRecord
  has_many :lamps

  def self.lit_by_none = Room.joins(:lamps).where(lamps: { options: {} }).count

  def self.lit_by_red = Room.joins(:lamps).where(lamps: { options: { "color" => "red" } }).count

  def self.lit_by_no_one = Room.joins(:lamps).where(lamps: { name: [] }).count

  def self.lit_with_tags = Room.joins(:lamps).where(lamps: { extra: { "tags" => [] } }).count

  def like_red
    @options = { "color" => "red" }
    [Lamp.where(options: @options).count, Lamp.find_by(options: @options)&.name]
  end
end
"#;

const LAMP: &str = r#"class Lamp < ApplicationRecord
  belongs_to :room, optional: true
  validates :options, uniqueness: true, allow_nil: true

  def self.with(value) = Lamp.where(options: value).order(:id).pluck(:name)

  def self.without(value) = Lamp.where.not(options: value).order(:id).pluck(:name)

  def self.either(one, other) = Lamp.where(options: [one, other]).order(:id).pluck(:name)

  def self.with_extra(value) = Lamp.where(extra: value).order(:id).pluck(:name)

  def self.without_extra(value) = Lamp.where.not(extra: value).order(:id).pluck(:name)

  def self.named_with(name, value) = Lamp.where(name: name).exists?(options: value)

  def self.any_with?(value) = Lamp.exists?(options: value)

  def self.one_with(value) = Lamp.find_by(options: value)

  def self.made_with(value) = Lamp.find_or_create_by!(options: value)

  def self.own_table(value) = Lamp.where(lamps: { options: value }).order(:id).pluck(:name)

  def self.in_room(title) = Lamp.joins(:room).where(rooms: { title: title }).order(:id).pluck(:name)

  def self.rename_with(value, name) = Lamp.where(options: value).update_all(name: name)

  def self.delete_with(value) = Lamp.delete_by(options: value)
end
"#;

fn lamps() -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/room.rb", ROOM)
        .write("app/models/lamp.rb", LAMP)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

const PROBE: &str = r##"room = Room.create!(title: "attic")
Lamp.create!(name: "red", room_id: room.id, options: { "color" => "red" }, extra: { "tags" => [] })
Lamp.create!(name: "bare", options: {}, extra: {})
Lamp.create!(name: "unset")
got = [Lamp.with({ "color" => "red" }), Lamp.with({ color: :red }), Lamp.with({ "color" => "blue" }), Lamp.with({})]
raise "where: #{got.inspect}" unless got == [["red"], ["red"], [], ["bare"]]
got = [Lamp.without({ "color" => "red" }), Lamp.without({})]
raise "not: #{got.inspect}" unless got == [["bare"], ["red"]]
got = [Lamp.either({ "color" => "red" }, {}), Lamp.either({}, nil)]
raise "list: #{got.inspect}" unless got == [["red", "bare"], ["bare", "unset"]]
got = [Lamp.with_extra({ "tags" => [] }), Lamp.with_extra({}), Lamp.without_extra({ "tags" => [] })]
raise "json: #{got.inspect}" unless got == [["red"], ["bare"], ["bare"]]
got = [Lamp.named_with("red", {}), Lamp.named_with("bare", {}), Lamp.any_with?({ "color" => "red" }), Lamp.any_with?({ "on" => "1" })]
raise "exists: #{got.inspect}" unless got == [false, true, true, false]
found = Lamp.one_with({})
raise "find_by: #{found.inspect}" unless !found.nil? && found.name == "bare"
raise "find_by none" unless Lamp.one_with({ "on" => "1" }).nil?
got = [Lamp.own_table({ "color" => "red" }), Lamp.own_table({}), Lamp.in_room("attic"), Lamp.in_room("cellar")]
raise "tables: #{got.inspect}" unless got == [["red"], ["bare"], ["red"], []]
got = [Room.lit_by_none, Room.lit_by_red, Room.lit_with_tags, Room.lit_by_no_one]
raise "joined: #{got.inspect}" unless got == [0, 1, 1, 0]
raise "ivar: #{room.like_red.inspect}" unless room.like_red == [1, "red"]
got = [Lamp.new(options: { "color" => "red" }).valid?, Lamp.new(options: {}).valid?, Lamp.new(options: { "on" => 1 }).valid?, Lamp.new.valid?]
raise "unique: #{got.inspect}" unless got == [false, false, true, true]
made = Lamp.made_with({ "on" => 1 })
raise "made: #{made.options.inspect}" unless made.options == { "on" => "1" }
raise "made twice" unless Lamp.made_with({ "on" => 1 }).id == made.id && Lamp.count == 4
raise "update_all" unless Lamp.rename_with({}, "renamed") == 1 && Lamp.where(name: "renamed").count == 1
raise "delete_by" unless Lamp.delete_with({}) == 1 && Lamp.count == 3
"##;

#[test]
fn a_hash_condition_is_the_columns_value() {
    lamps().run_ruby(PROBE).assert_passes();
}

#[test]
#[ignore = "requires the Spinel compiler"]
fn a_hash_condition_is_the_columns_value_on_spinel() {
    lamps().run_spinel_with_db(PROBE).assert_passes();
}

/// A text column stores no Hash to compare one with: the condition is an error, not every row.
#[test]
fn a_hash_on_a_text_column_raises_as_in_rails() {
    lamps()
        .run_ruby(
            r##"Lamp.create!(name: "kept")
[{}, { "a" => 1 }, [{}]].each do |value|
  raised = begin
    Lamp.where(name: value).delete_all
    false
  rescue TypeError
    true
  end
  raise "ran: #{value.inspect}" unless raised && Lamp.count == 1
end
"##,
        )
        .assert_passes();
}

/// What a new record takes from its relation, and conditions replaced, taken out and combined.
#[test]
fn a_hash_condition_is_scoped_and_replaced_by_its_column() {
    lamps()
        .run_ruby(
            r##"red = Lamp.create!(name: "red", options: { "color" => "red" })
bare = Lamp.create!(name: "bare", options: {})
blue = Lamp.where(options: { color: "blue" })
got = [blue.new.options, Lamp.where(options: [{ "a" => 1 }]).new.options, Lamp.where.not(options: { "a" => 1 }).new.options]
raise "new: #{got.inspect}" unless got == [{ "color" => "blue" }, { "a" => "1" }, nil]
got = [blue.rewhere(options: {}).ids, blue.unscope(where: :options).ids, blue.merge(Lamp.where(options: { color: "red" })).ids]
raise "replaced: #{got.inspect}" unless got == [[bare.id], [red.id, bare.id], [red.id]]
got = [blue.or(Lamp.where(options: {})).ids, Lamp.in_order_of(:options, [{}, { "color" => "red" }]).ids]
raise "combined: #{got.inspect}" unless got == [[bare.id], [bare.id, red.id]]
"##,
        )
        .assert_passes();
}
