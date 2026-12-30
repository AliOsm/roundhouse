//! What a record does not do at the write but at the first read or save, as Rails: cast the object a decoded column was
//! given, and run an `attribute` default. And a name given both as a String and as a Symbol, assigned twice.
//! [`CHECKS`] runs on Rails and on Spinel too.

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::emit_and_run::{Overlay, empty_app};

const SCHEMA: &str = r#"  create_table "rooms", force: :cascade do |t|
    t.string "title"
  end

  create_table "links", force: :cascade do |t|
    t.integer "room_id"
    t.integer "lamp_id"
  end

  create_table "lamps", force: :cascade do |t|
    t.string "type"
    t.integer "room_id"
    t.string "name"
    t.json "prefs"
    t.text "notes"
    t.text "tags"
    t.text "bag"
    t.json "norm"
    t.text "tally"
    t.json "seed"
    t.string "code"
    t.integer "size"
    t.string "must", null: false
    t.boolean "lit"
    t.datetime "seen_at"
    t.string "blank"
    t.string "sort"
  end

  create_table "badges", force: :cascade do |t|
    t.integer "room_id"
    t.string "name"
  end

  create_table "wires", force: :cascade do |t|
    t.integer "room_id"
    t.integer "owner_id"
    t.string "owner_type"
    t.string "code"
    t.json "prefs"
    t.boolean "halt"
    t.integer "count"
  end

  create_table "plates", force: :cascade do |t|
  end

  create_table "signs", force: :cascade do |t|
    t.string "type"
    t.string "name"
  end

  create_table "logs", force: :cascade do |t|
    t.string "name"
  end
"#;

const LAMP: &str = r##"class Lamp < ApplicationRecord
  belongs_to :room, optional: true
  serialize :notes, coder: JSON
  serialize :tags, type: Array, coder: YAML
  store :bag, accessors: [:hue], coder: JSON
  serialize :tally, coder: Tally
  normalizes :norm, with: ->(value) { Log.said("norm", value.reject { |key, _| key == "drop" }) }
  normalizes :seed, with: ->(value) { value || { "s" => 1 } }, apply_to_nil: true
  normalizes :code, with: ->(value) { value.strip }
  attribute :code, default: -> { Log.said("code", " c ") }
  attribute :size, :integer, default: -> { Log.said("size", 5) }
  attribute :must, default: -> { Log.said("must", "m") }
  attribute :lit, default: -> { Log.said("lit", true) }
  attribute :seen_at, default: -> { Log.said("seen_at", nil); Time.utc(2020, 1, 2) }
  attribute :blank, default: -> { nil }
  validates :name, length: { maximum: 9 }

  def both=(value)
    self.name = "#{name}#{value}"
  end

  def copied=(_value)
    self.name = code
  end

  def seed=(value)
    super
  end

  def coded=(value)
    self.code = value
  end

  def fill_prefs
    given = (self.prefs ||= { "a" => 1 })
    given["b"] = 2
    prefs
  end

  def fill_notes
    (self.notes ||= {})["k"] = "v"
    notes
  end

  def fill_norm
    (self.norm ||= { "drop" => 1 })["k"] = "v"
    norm
  end

  def fill_after_a_read
    given = (self.prefs ||= { "a" => 1 })
    prefs
    given["late"] = 1
    prefs
  end

  def fill_symbol
    given = (self.prefs ||= { a: 1 })
    given[:b] = 2
    [given.keys, prefs]
  end

  def grow
    self.size += 1
  end

  def kept = clone

  def glows = lit?

  def changes_of_size = [size_was, size_changed?]
end
"##;

const SPOT: &str = r#"class Spot < Lamp
  attribute :sort, default: -> { Log.said("sort", "s") }

  def notes=(value)
    raise ArgumentError, "given nil" if value.nil?
    super
  end
end
"#;

const LOG: &str = "class Log < ApplicationRecord\n  def self.said(name, value)\n    Log.create!(name: name)\n    value\n  end\n\n  def self.taken\n    names = Log.order(:id).map(&:name)\n    Log.all.each(&:destroy)\n    names\n  end\nend\n";

const LINK: &str = "class Link < ApplicationRecord\n  belongs_to :room, optional: true\n  belongs_to :lamp, optional: true\nend\n";

const BADGE: &str = "class Badge < ApplicationRecord\n  belongs_to :room, optional: true\nend\n";

/// A coder of the app's.
const TALLY: &str = "class Tally\n  def self.dump(value)\n    Log.said(\"dump\", JSON.generate(value))\n  end\n\n  def self.load(text)\n    text.nil? ? {} : JSON.parse(text)\n  end\nend\n";

/// Writers a model does not define itself: a concern's concern has one, and a subclass.
const NICKED: &str = "module Nicked\n  def nick=(value)\n    self.name = \"#{name}#{value}\"\n  end\nend\n";
const HIDDEN: &str = "class Hidden < ApplicationRecord\n  self.table_name = \"signs\"\n  self.inheritance_column = nil\n  include Naming\n\n  private\n\n  def nick=(value)\n    self.name = value\n  end\nend\n";
const NAMING: &str = "module Naming\n  include Nicked\nend\n";
const SIGN: &str = "class Sign < ApplicationRecord\n  include Naming\nend\n";
const ARROW: &str = "class Arrow < Sign\n  def name=(value)\n    super(\"#{value}>\")\n  end\nend\n";

/// No column but its key, and a writer of a concern's that only a subclass includes.
const NOTED: &str = "module Noted\n  def note=(value)\n    @note = value\n  end\n\n  def note = @note\nend\n";
const PLATE: &str = "class Plate < ApplicationRecord\nend\n";
const DISH: &str = "class Dish < Plate\n  include Noted\nend\n";

const MARKED: &str = "module Marked\n  def code=(value)\n    super(\"#{value}!\")\n  end\nend\n";

/// Keys with a default, which the readers of its associations read, and a writer of a concern's.
const WIRE: &str = r#"class Wire < ApplicationRecord
  include Marked
  belongs_to :room, optional: true
  belongs_to :owner, polymorphic: true, optional: true
  has_one :badge, through: :room
  attribute :room_id, default: -> { Log.said("room", Room.order(:id).first.id) }
  attribute :owner_id, default: -> { Room.order(:id).first.id }
  attribute :owner_type, default: -> { "Ro" + "om" }
  attribute :code, default: -> { "d".dup }
  attribute :count, default: -> { 2 + 3 }
  validates :count, numericality: true, allow_nil: true
  before_save { throw :abort if halt }

  def try_save = save(validate: false)
end
"#;

const ROOM: &str = r#"class Room < ApplicationRecord
  has_one :badge
  has_many :lamps
  has_many :links
  has_many :linked, through: :links, source: :lamp
  has_one :star, class_name: "Lamp"

  def built_with(given)
    first = lamps.build(prefs: given)
    given["k"] = 1
    [first.prefs, lamps.build(prefs: given).prefs]
  end

  def built_with_a_block(given)
    lamps.build(prefs: given) { |lamp| lamp.name = given["k"] = "b" }
  end

  def built_in_a_list(given)
    lamp = lamps.where(name: "n").new(prefs: given)
    given["k"] = 1
    lamp.prefs
  end

  def star_with(given)
    star = build_star(prefs: given)
    given["k"] = 1
    star.prefs
  end
end
"#;

const CHECKS: &str = r##"def check(name, got, wanted)
  raise "#{name}: #{got.inspect}, wanted #{wanted.inspect}" unless got == wanted
end

ALL = %w[code size must lit seen_at]
given = { "a" => 1 }
lamp = Lamp.new
lamp.prefs = given
given["b"] = 2
check "changed before a read", lamp.prefs, { "a" => 1, "b" => 2 }
given["c"] = 3
check "changed after a read", lamp.prefs, { "a" => 1, "b" => 2 }
given = { "a" => 1 }
lamp = Lamp.new(prefs: given)
given["b"] = 2
lamp.save!
given["c"] = 3
check "changed before a save", [lamp.prefs, Lamp.find(lamp.id).prefs], [{ "a" => 1, "b" => 2 }, { "a" => 1, "b" => 2 }]
given = { "drop" => 1 }
lamp = Lamp.new
lamp.norm = given
given["k"] = 1
check "normalized at the read", [lamp.norm, given], [{ "k" => 1 }, { "drop" => 1, "k" => 1 }]
given = { "drop" => 1 }
lamp = Lamp.new
lamp.norm = given
given["k"] = 1
lamp.save!
check "normalized at the save", Lamp.find(lamp.id).norm, { "k" => 1 }
given = {}
lamp = Lamp.new(notes: given)
copy = lamp.dup
given["k"] = 1
check "a copy has its own", [lamp.notes, copy.notes], [{ "k" => 1 }, {}]
given = {}
lamp = Lamp.new(prefs: given, name: "much too long")
check "refused", lamp.save, false
given["k"] = 1
check "changed after a failed save", lamp.prefs, {}
check "filled", [Lamp.new.fill_prefs, Lamp.new.fill_notes, Lamp.new.fill_norm], [{ "a" => 1, "b" => 2 }, { "k" => "v" }, { "k" => "v" }]
check "filled after a read", Lamp.new.fill_after_a_read, { "a" => 1 }
check "filled by Symbols", Lamp.new.fill_symbol, [[:a, :b], { "a" => 1, "b" => 2 }]
room = Room.create!(title: "r")
check "built with one Hash", [room.built_with({}), room.star_with({})], [[{}, { "k" => 1 }], {}]

Log.taken
lamp = Lamp.new
check "not run by new", Log.taken, []
check "run by its reader", [lamp.code, lamp.code, Log.taken], ["c", "c", ["code"]]
lamp.size = 7
check "not run once assigned", [lamp.size, Log.taken], [7, []]
lamp.save!
check "run by the save", [lamp.must, lamp.lit, lamp.blank, Log.taken], ["m", true, nil, %w[must lit seen_at]]
found = Lamp.find(lamp.id)
check "stored", [found.code, found.size, found.must, found.lit, found.seen_at.year, found.blank, Log.taken], ["c", 7, "m", true, 2020, nil, []]
lamp = Lamp.new(code: "given", size: nil)
check "not run where given", [lamp.code, lamp.size, Log.taken], ["given", nil, []]
lamp.code = nil
check "assigned nil", [lamp.code, Log.taken], [nil, []]
lamp = Lamp.new
lamp.valid?
check "not run by valid?", Log.taken, []
lamp.attributes
check "run by attributes", Log.taken, ALL
lamp = Lamp.new
check "by its name", [lamp["code"], lamp[:size], Log.taken], ["c", 5, %w[code size]]
lamp = Lamp.new
lamp.grow
check "read by an operator", [lamp.size, Log.taken], [6, ["size"]]
check "a writer that reads it", [Lamp.new(copied: 1).name, Log.taken], ["c", ["code"]]
lamp = Lamp.new(copied: 1, code: "x")
check "read, then given", [lamp.name, lamp.code, Log.taken], ["c", "x", ["code"]]
check "given, then read", [Lamp.new(code: "x", copied: 1).name, Log.taken], ["x", []]
check "written by another writer", [Lamp.new(coded: "w").code, Log.taken], ["w", []]
lamp = Lamp.new
copy = lamp.dup
check "a copy runs its own", [copy.code, Log.taken], ["c", ALL]
check "the original too", [lamp.code, Log.taken], ["c", ["code"]]
lamp = Lamp.new
clone = lamp.kept
check "a clone shares it", [clone.code, lamp.code, Log.taken], ["c", "c", ["code"]]
clone = Lamp.new.kept
clone.code = "z"
check "a clone's write", [clone.code, Log.taken], ["z", []]
spot = Spot.new
check "a subclass's, not run by new", Log.taken, []
check "a subclass's", [spot.sort, spot.code, Log.taken], ["s", "c", %w[sort code]]
check "a subclass's where given", [Spot.new(sort: "x").sort, Lamp.new.sort, Log.taken], ["x", nil, []]
spot = Spot.create!(name: "spot")
check "a subclass's saved", [Spot.find(spot.id).sort, Log.taken], ["s", ALL + ["sort"]]
lamp = Lamp.new(name: "much too long")
check "refused, and run", [lamp.save, lamp.code, Log.taken], [false, "c", ALL]
check "a nil asked", [Lamp.new(lit: nil).glows, Lamp.new.glows], [false, true]
Log.taken

first = Room.order(:id).first
badge = Badge.create!(room: first, name: "b")
wire = Wire.new
check "through a key's", [wire.badge == badge, Log.taken], [true, ["room"]]
check "a key's association", [Wire.new.room == first, Wire.new.owner == first], [true, true]
Log.taken
wire = Wire.new(room: nil, owner: nil)
check "no association given", [wire.room_id, wire.owner_id, wire.owner_type, wire.badge, Log.taken], [nil, nil, nil, nil, []]
wire = Wire.new
wire.room = room
check "an association assigned", [wire.room_id == room.id, Log.taken], [true, []]
given = {}
wire = Wire.new(halt: true, prefs: given)
check "halted", [wire.try_save, Log.taken], [false, ["room"]]
given["k"] = 1
check "changed after it was halted", wire.prefs, {}

lamp = Lamp.new(norm: { "drop" => 1, "k" => [1] })
check "normalized once", [lamp.norm, lamp.norm, Log.taken], [{ "k" => [1] }, { "k" => [1] }, ["norm"]]
lamp = Lamp.new(tally: { "a" => 1 })
check "dumped once", [lamp.tally, Log.taken], [{ "a" => 1 }, ["dump"]]
given = { "a" => { "b" => [1] } }
lamp = Lamp.new(tally: given)
given["a"]["b"] << 2
check "changed inside", lamp.tally, { "a" => { "b" => [1, 2] } }
given = { "a" => { "b" => [1] } }
lamp = Lamp.new(tally: given, norm: given)
given["a"]["b"] << 2
lamp.save!
found = Lamp.find(lamp.id)
check "changed inside before a save", [found.tally, found.norm], [{ "a" => { "b" => [1, 2] } }, { "a" => { "b" => [1, 2] } }]

check "a concern's writer in turn", [Sign.new(nick: "x", name: "b").name, Sign.new(name: "b", nick: "x").name], %w[b bx]
sign = Sign.create!(name: "o")
sign.update!(nick: "x", name: "b")
check "updated in turn", Sign.find(sign.id).name, "b"
sign.update!(name: "c", nick: "x")
check "updated in turn the other way", Sign.find(sign.id).name, "cx"
check "a subclass's writer, where given", [Arrow.new(name: "b").name, Arrow.new.name], ["b>", nil]
check "a subclass's writer of a serialized column", [Spot.new(notes: { "a" => 1 }).notes, Spot.new.notes], [{ "a" => 1 }, nil]
check "a subclass's writer in turn", [Arrow.new(nick: "x", name: "b").name, Arrow.new(name: "b", nick: "x").name], %w[b> b>x>]
"##;

/// What Spinel has no counterpart of: String keys beside Symbols, Dirty of a new record, and records Ruby itself reads.
const RUBY_CHECKS: &str = r##"check "no number", [Wire.new(count: "abc").valid?, Wire.new(count: "7").valid?, Wire.new(count: "abc").save], [false, true, false]
wire = Wire.create!(code: "n")
check "no number updated", [wire.update(count: "abc"), Wire.find(wire.id).count], [false, 5]
wire = Wire.create!(code: "z")
check "a concern's writer, not run by a load", [Wire.find(wire.id).code, Wire.where(id: wire.id).to_a.map(&:code)], ["z!", ["z!"]]
check "frozen, inspected", Lamp.create!(name: "f", prefs: {}).freeze.inspect.include?("Lamp"), true
check "built with a block", room.built_with_a_block({}).then { |l| [l.name, l.prefs] }, ["b", {}]
check "built in a list", room.built_in_a_list({}), {}
given = {}
lamp = Lamp.new(prefs: given)
copy = lamp.kept
check "a clone reads it", copy.prefs, {}
given["k"] = 1
check "a clone's read is the original's", [lamp.prefs, lamp.prefs.equal?(copy.prefs)], [{}, true]
lamp = Lamp.new
lamp.assign_attributes("prefs" => { "a" => 1 }, prefs: { "b" => 1 })
check "two Hashes", lamp.prefs, { "b" => 1 }
permitted = Class.new do
  def initialize(given) = @given = given
  def permitted? = true
  def empty? = @given.empty?
  def to_h = @given
  def each_pair(&block) = @given.each_pair(&block)
end
lamp.assign_attributes(permitted.new({ "name" => "p", "prefs" => { "c" => 1 } }))
check "permitted parameters", [lamp.name, lamp.prefs], ["p", { "c" => 1 }]
other = Sign.create!(name: "o")
other.update(permitted.new({ "name" => "b", "nick" => "x" }))
check "permitted parameters updated", other.name, "bx"
hidden = Hidden.create!(name: "o")
refused = begin
  hidden.update(nick: "x")
rescue ActiveModel::UnknownAttributeError
  hidden.name
end
check "a writer the model makes private", refused, "o"
dish = Dish.new(note: 1)
dish.save!
dish.update!(note: 2)
check "no column", dish.note, 2
lamp = Lamp.new(name: "n")
lamp.assign_attributes("both" => {}, copied: {}, both: {})
check "two Hashes in the first's place", lamp.name, "c"
given = [["x"], ["x"]]
lamp = Lamp.new(tags: given)
given[1] = given[0]
lamp.save!
tags = Lamp.find(lamp.id).tags
tags[0] << "y"
check "one Array twice", tags, [%w[x y], %w[x y]]
copy = Lamp.new(tags: [given[0], given[0]]).dup
copy.tags[0] << "z"
check "one Array twice in a copy", copy.tags, [%w[x z], %w[x z]]
Log.taken
lamp = Lamp.new(tally: { "a" => 1.to_s })
check "an ASCII String dumped once", [lamp.tally, Log.taken], [{ "a" => "1" }, ["dump"]]
check "nil where not given", [Lamp.new.seed, Lamp.new(seed: nil).seed, Lamp.new(seed: { "a" => 1 }).seed], [nil, { "s" => 1 }, { "a" => 1 }]
Log.taken
check "a Hash and then none", Lamp.new("prefs" => { "a" => 1 }, prefs: "s").prefs, { "a" => 1 }

check "both ways", [Lamp.new("both" => "a", both: "b").name, Lamp.new(both: "b", "both" => "a").name], %w[ab ba]
check "both ways with others between", Lamp.new("both" => "a", name: "n", both: "b").name, "nb"
check "both ways created", Lamp.find(Lamp.create!("both" => "a", both: "b").id).name, "ab"
lamp = Lamp.create!(name: "x")
lamp.update!("both" => "a", both: "b")
check "both ways updated", Lamp.find(lamp.id).name, "xab"
lamp.assign_attributes("both" => "c", both: "d")
check "both ways assigned", lamp.name, "xabcd"
check "both ways over a scope", Lamp.where(name: "s").new("both" => "a", both: "b").name, "sab"
check "both ways built", room.lamps.build("both" => "a", both: "b", "room_id" => 0, room_id: 0).then { |l| [l.name, l.room_id] }, ["ab", room.id]
check "both ways by a concern's writer", [Sign.new("nick" => "a", nick: "b").name, Sign.new("nick" => "a", name: "n", nick: "b").name], %w[ab nb]
check "both ways by a subclass's writer", Arrow.new("nick" => "a", nick: "b").name, "a>b>"
sign.update!("nick" => "a", nick: "b")
check "both ways updated by a concern's writer", Sign.find(sign.id).name, "cxab"
lamp = Lamp.create!(norm: { "drop" => 1, "k" => 1 }, tally: { "a" => 1 })
Log.taken
check "loaded, run by nothing", [Lamp.find(lamp.id).norm, Lamp.find(lamp.id).tally, Log.taken - ["dump"]], [{ "k" => 1 }, { "a" => 1 }, []]
given = { "both" => "a", both: "b" }
Lamp.new(given)
check "what was given stays", given, { "both" => "a", both: "b" }

Log.taken
check "a change", [Lamp.new.changes_of_size, Lamp.new.changes["code"]], [[nil, true], [nil, "c"]]
Log.taken
lamp = Lamp.new
lamp.code = "z"
lamp.restore_attributes
check "restored", [lamp.code, lamp.changed.include?("code")], [nil, false]
lamp = Lamp.new.freeze
check "frozen", [lamp.code, lamp.size], ["c", 5]
Log.taken
lamp = Lamp.new
lamp.inspect
check "run by inspect", Log.taken, ALL
given = {}
built = room.linked.build(prefs: given)
given["k"] = 1
check "built through another", built.prefs, {}
given = {}
lamp = Lamp.new(prefs: given)
lamp.inspect
given["k"] = 1
check "changed after inspect", lamp.prefs, {}
text = +"x"
lamp = Lamp.new(prefs: text)
text << "y"
check "a String", lamp.prefs, "xy"
given = ["x"]
lamp = Lamp.new
lamp.tags = given
given << "y"
check "a list", lamp.tags, %w[x y]
given = { "hue" => 1 }
lamp = Lamp.new
lamp.bag = given
given["hue"] = 2
check "a store", lamp.hue, 2
"##;

/// A record written by Marshal has its values, not the default still to be run. Not on Rails, whose Marshal
/// takes no model that `normalizes` with a lambda.
const MARSHAL: &str = r##"Log.taken
lamp = Marshal.load(Marshal.dump(Lamp.new))
check "marshalled", [lamp.code, Log.taken], ["c", ALL]
"##;

fn app() -> Overlay {
    empty_app()
        .write("db/schema.rb", &format!("ActiveRecord::Schema[8.1].define(version: 1) do\n{SCHEMA}end\n"))
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/lamp.rb", LAMP)
        .write("app/models/spot.rb", SPOT)
        .write("app/models/log.rb", LOG)
        .write("app/models/link.rb", LINK)
        .write("app/models/badge.rb", BADGE)
        .write("app/models/concerns/marked.rb", MARKED)
        .write("app/models/concerns/nicked.rb", NICKED)
        .write("app/models/concerns/naming.rb", NAMING)
        .write("app/models/concerns/noted.rb", NOTED)
        .write("app/models/plate.rb", PLATE)
        .write("app/models/dish.rb", DISH)
        .write("app/models/hidden.rb", HIDDEN)
        .write("app/models/tally.rb", TALLY)
        .write("app/models/sign.rb", SIGN)
        .write("app/models/arrow.rb", ARROW)
        .write("app/models/wire.rb", WIRE)
        .write("app/models/room.rb", ROOM)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

#[test]
fn a_given_value_and_a_default_wait_for_the_first_read() {
    app().run_ruby(&format!("{CHECKS}{RUBY_CHECKS}{MARSHAL}")).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_given_value_and_a_default_wait_for_the_first_read_on_spinel() {
    app().run_spinel_with_db(CHECKS).assert_passes();
}

#[test]
fn a_given_value_and_a_default_wait_for_the_first_read_on_rails() {
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let script = format!(
        r#"require {helper:?}
unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
  warn "skipping the late default oracle: #{{RailsOracle.label}} needs activerecord and sqlite3"
  exit 77
end
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
{SCHEMA}end
class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
end
{LOG}{LINK}{TALLY}{NOTED}{PLATE}{DISH}{NICKED}{NAMING}{HIDDEN}{SIGN}{ARROW}{LAMP}{SPOT}{BADGE}{MARKED}{WIRE}{ROOM}{CHECKS}{RUBY_CHECKS}"#
    );
    let Some(out) = prerequisite::output_of(std::process::Command::new("ruby").args(["-e", &script])) else {
        return;
    };
    if out.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&out.stderr).trim());
        return;
    }
    assert!(out.status.success(), "stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}
