//! An `attribute` default that runs code waits for the attribute's first read or the save, as in Rails, and a name given
//! both as a String and as a Symbol is assigned twice. [`CHECKS`] runs on Rails and on Spinel too.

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
    t.date "day"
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

  create_table "gauges", force: :cascade do |t|
    t.integer "room_id"
    t.string "type"
    t.string "name"
    t.integer "score"
    t.integer "size"
    t.date "day"
    t.boolean "lit"
    t.json "prefs"
    t.string "code"
  end

  create_table "stamps", force: :cascade do |t|
    t.integer "holder_id"
    t.string "holder_type"
    t.string "name"
    t.string "kind"
    t.datetime "stamped_at"
  end

  create_table "tallies", force: :cascade do |t|
    t.string "owner_name"
    t.string "name"
    t.integer "pos"
  end

  create_table "covers", force: :cascade do |t|
    t.string "type"
    t.integer "room_id"
    t.string "name"
    t.string "code"
  end

  create_table "bolts", force: :cascade do |t|
    t.string "type"
    t.integer "room_id"
    t.string "name"
    t.string "code"
  end
"#;

const LAMP: &str = r##"class Lamp < ApplicationRecord
  belongs_to :room, optional: true
  serialize :notes, coder: JSON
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

  def grow
    self.size += 1
  end

  def self.created_or_found(name)
    create_or_find_by(name: name) { |lamp| lamp.code = "z" }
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
  def counted(count) = update_attribute!(:count, count)

  before_save do
    raise "refused" if code == "raise!"
    throw :abort if halt
  end

  def try_save = save(validate: false)
end
"#;

/// What a writer of a concern's and of a subclass's is given, and a hook an abstract parent has.
const HEARD: &str = r#"module Heard
  def score=(value)
    super(value.is_a?(String) ? value.delete(",") : value)
  end

  def size=(value)
    self[:size] = value
  end

  def lit=(value)
    write_attribute(:lit, value)
  end
end
"#;
const GAUGE_BASE: &str = r#"class GaugeBase < ApplicationRecord
  self.abstract_class = true

  def marshal_dump = [name, code]

  def marshal_load(values)
    @restored = values
  end

  attr_reader :restored
end
"#;
const GAUGE: &str = r#"class Gauge < GaugeBase
  include Heard
  belongs_to :room, optional: true
  attribute :code, default: -> { Log.said("gauge", "g") }
  after_initialize { freeze if new_record? && name == "frozen" }
end
"#;
const DIAL: &str = r#"class Dial < Gauge
  def lit=(value)
    self.name = value.inspect
    super
  end
end
"#;
/// A subclass alone has the default, and its base holds nothing.
const BOLT: &str = "class Bolt < Badge2\n  attribute :code, default: -> { Log.said(\"code\", \"c\") }\nend\n";
const BADGE2: &str = "class Badge2 < ApplicationRecord\n  self.table_name = \"bolts\"\n  belongs_to :room, optional: true\nend\n";
/// In a list of two models' that have the same name, by another key than their id.
const TALLY: &str = "class Tally < ApplicationRecord\n  attribute :pos, default: -> { Log.said(\"pos\", 1) }\nend\n";
const DESK: &str = "class Desk < ApplicationRecord\n  self.table_name = \"rooms\"\n  has_many :tallies, primary_key: :title, foreign_key: :owner_name\nend\n";
/// A subclass whose last default for the column is no lambda.
const COVER: &str = "class Cover < ApplicationRecord\n  belongs_to :room, optional: true\nend\n";
const CAP: &str = "class Cap < Cover\n  attribute :code, default: -> { Log.said(\"cap\", \"c\") }\n  attribute :code, default: \"plain\"\nend\n";
/// A scope's values, which a record's own writer or a nil given replaces.
const STAMP: &str = r#"class Stamp < ApplicationRecord
  belongs_to :holder, polymorphic: true, optional: true
  default_scope { where(name: "scoped", stamped_at: Time.utc(2020, 1, 1)) }

  def year=(value)
    self.stamped_at = Time.utc(value, 5, 5)
  end
end
"#;
/// Reads the ivars itself. Ruby alone: Rails keeps no value in one.
const PACKING: &str = "module Packing\n  def marshal_dump = instance_variables.to_h { |name| [name, instance_variable_get(name)] }\nend\n";
const DUMPED: &str = r#"class Dumped < ApplicationRecord
  include Packing
  self.table_name = "lamps"
  self.inheritance_column = nil
  attribute :code, default: -> { Log.said("dumped", "d#{Log.count}") }

  def respond_to?(all, hidden = false) = super

  def marshal_load(values)
    values.each { |name, value| instance_variable_set(name, value) }
  end
end
"#;
const ROOM: &str = r#"class Room < ApplicationRecord
  has_one :badge
  has_many :lamps
  has_many :links
  has_many :linked, through: :links, source: :lamp
  has_one :star, class_name: "Lamp"
  has_many :gauges
  has_many :wires
  has_many :bolts
  has_many :covers
  has_many :stamps, as: :holder
  has_many :tallies, primary_key: :title, foreign_key: :owner_name
  accepts_nested_attributes_for :bolts, :covers

  def self.pushed
    room = new(gauges: [Gauge.new])
    room.gauges << Gauge.new
    room.gauges = room.gauges.to_a + [Gauge.new]
    room.gauges.length
  end

  def self.tallied(at_desk, way)
    owner = at_desk ? Desk.create!(title: "o") : Room.create!(title: "o")
    tally =
      case way
      when "new" then owner.tallies.new
      when "build" then owner.tallies.build(name: "n")
      when "block" then owner.tallies.new { |made| made.name = "b" }
      end
    tally.pos = 7
    tally.save!
    [tally.pos, tally.owner_name]
  end

  def self.capped = create!(title: "c", covers_attributes: [{ name: "x" }]).covers.map(&:name)

  def stamped(way)
    stamp =
      case way
      when "nil" then stamps.first_or_create!(name: nil)
      when "narrowed nil" then stamps.where(kind: "k").first_or_create(name: nil)
      when "writer" then stamps.build(year: 2024)
      when "narrowed writer" then stamps.where(kind: "k").new(year: 2024)
      when "created writer" then stamps.where(kind: "k").create(year: 2024)
      end
    [stamp.name, stamp.stamped_at.year]
  end

  def held_by(given)
    stamp = stamps.where(kind: "k").create(given)
    [stamp.holder_id == id, stamp.holder_type]
  end

  def built(way)
    list = lamps.where(name: "n")
    case way
    when "build" then lamps.build
    when "block" then lamps.build { |lamp| lamp.name = Log.taken.join(" ") }
    when "narrowed" then lamps.where(name: "n").new
    when "local" then list.new
    when "one" then build_star
    when "through" then linked.build
    end
  end

  def created_in_a_list(given) = wires.where(code: "z!").create(given).room_id

  def built_in_a_narrowed_list(given) = gauges.where(name: "n").new(given).room_id

  def built_without_a_room
    [gauges.where(name: "n").new(room: nil), gauges.where(name: "none").first_or_create("room" => nil, room: nil)].map(&:room_id)
  end

  # Whether a default ran before the block did.
  def first_or_made
    lamps.where(name: "first").first_or_create { |lamp| lamp.name = Log.taken.length.to_s }.name
  end

  def built_frozen = [gauges.build(name: "frozen", prefs: { "a" => 1 }).frozen?, gauges.where(name: "frozen").new(prefs: {}).frozen?]
end
"#;

const CHECKS: &str = r##"def check(name, got, wanted)
  raise "#{name}: #{got.inspect}, wanted #{wanted.inspect}" unless got == wanted
end

ALL = %w[code size must lit seen_at]
room = Room.create!(title: "r")

# Rails computes the class's `column_defaults` once, at the first `new` of a model with subclasses.
Lamp.new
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
wire = Wire.new(halt: true)
check "halted", [wire.try_save, Log.taken], [false, ["room"]]

check "a concern's writer in turn", [Sign.new(nick: "x", name: "b").name, Sign.new(name: "b", nick: "x").name], %w[b bx]
sign = Sign.create!(name: "o")
sign.update!(nick: "x", name: "b")
check "updated in turn", Sign.find(sign.id).name, "b"
sign.update!(name: "c", nick: "x")
check "updated in turn the other way", Sign.find(sign.id).name, "cx"
check "a subclass's writer, where given", [Arrow.new(name: "b").name, Arrow.new.name], ["b>", nil]
check "a subclass's writer of a serialized column", [Spot.new(notes: { "a" => 1 }).notes, Spot.new.notes], [{ "a" => 1 }, nil]
other = Room.create!(title: "other")
check "created in an owner's list", [{ room: nil }, { room: other }, { room_id: other.id }, { room: other, room_id: nil }].map { |given| room.created_in_a_list(given) }, [room.id] * 4
wire = Wire.new("code" => "x", "day" => "2026-01-02")
check "by Strings, a date by its text", [wire.code, wire.day.to_s, Wire.new(day: "").day.nil?], ["x!", "2026-01-02", true]
wire.assign_attributes(day: "2026-01-03")
wire.save!
check "a date assigned by its text", Wire.find(wire.id).day.to_s, "2026-01-03"
wire.update(day: "2026-01-04")
check "a date updated by its text", Wire.find(wire.id).day.to_s, "2026-01-04"
Log.taken
created = Lamp.created_or_found("cf")
check "a default a block's write replaces", [created.code, Log.taken.include?("code")], ["z", false]
check "a subclass's writer in turn", [Arrow.new(nick: "x", name: "b").name, Arrow.new(name: "b", nick: "x").name], %w[b> b>x>]
Log.taken
%w[build narrowed local one].each do |way|
  room.built(way)
  check "run where the list builds it: #{way}", Log.taken, ALL
end
check "run ahead of the block", [room.built("block").name, Log.taken], [ALL.join(" "), []]
check "a concern's writer is given what was given", [Gauge.new(score: "1,234").score, Gauge.create!(score: "1,234").reload.score], [1234, 1234]
gauge = Gauge.create!(score: 1)
gauge.assign_attributes(score: "2,345")
check "assigned", gauge.score, 2345
gauge.update!(score: "3,456")
check "updated", Gauge.find(gauge.id).score, 3456
[Gauge.new(size: "", lit: ""), Gauge.create!(size: 1, lit: true).tap { |made| made.update!(size: "", lit: "") }, Gauge.new.tap { |made| made.assign_attributes(size: "", lit: "") }].each do |made|
  check "a blank, by a writer that writes by name", [made.size, made.lit], [nil, nil]
end
Log.taken
check "not run by a new owner's list", [Room.pushed, Log.taken], [3, []]
check "a default its subclass declares again", [Room.capped, Cap.new.code, Log.taken], [["x"], "plain", []]
check "one of two owners' list", [true, false].flat_map { |at_desk| ["new", "build", "block"].map { |way| [Room.tallied(at_desk, way), Log.taken] } }, [[[7, "o"], ["pos"]]] * 6
check "a scope's value, nil given", ["nil", "narrowed nil"].map { |way| Room.create!(title: "s").stamped(way) }, [[nil, 2020]] * 2
check "a scope's value, by a writer", ["writer", "narrowed writer", "created writer"].map { |way| Room.create!(title: "s").stamped(way) }, [["scoped", 2024]] * 3
check "an `as:` list's owner", [{ holder: nil }, { holder: other }, { holder_id: 0, holder_type: "Wire" }].map { |given| room.held_by(given) }, [[true, "Room"]] * 3
check "a subclass's writer too", [Dial.new(lit: "0"), Dial.new(lit: 1)].map { |dial| [dial.name, dial.lit] }, [["\"0\"", false], ["1", true]]
Log.taken
"##;

/// What Spinel has no counterpart of: String keys beside Symbols, Dirty of a new record, and records Ruby itself reads.
const RUBY_CHECKS: &str = r##"wire.update("day" => "2026-01-05")
check "updated by a String", Wire.find(wire.id).day.to_s, "2026-01-05"
check "no number", [Gauge.new(size: true).size, Gauge.new(size: [1]).size, Gauge.new(size: "4.7").size], [1, nil, 4]
other = Room.create!(title: "another")
check "built in an owner's list", [{ room: other }, { room: other, room_id: other.id }, { room_id: other.id, room: nil }, { "room_id" => nil }].map { |given| room.built_in_a_narrowed_list(given) }, [room.id] * 4
check "a Hash replaces what stands after it", Gauge.new("prefs" => { "a" => 1 }, prefs: "s").prefs, { "a" => 1 }
check "a value another replaces", [Gauge.new("day" => false, day: "2026-01-03").day.to_s, Gauge.create!.tap { |made| made.update!("day" => false, day: "2026-01-03") }.day.to_s], ["2026-01-03"] * 2
Log.taken
wire = Wire.new(code: "raise")
refused = (wire.save rescue $!.message)
check "a default where the save raised", [refused, Log.taken, (wire.counted(1) rescue $!.message), Log.taken], ["refused", ["room"], "refused", []]
check "found or created in a list", room.lamps.create_or_find_by(name: "cofb", room_id: other.id).room.equal?(room), true
check "an unknown name", (Gauge.new(5 => 1) rescue $!.class.name), "ActiveModel::UnknownAttributeError"
check "an owner's list of its reader's", [room.gauges.where(name: "z").first_or_create!(room_id: 0).room_id, room.gauges.where(name: "zz").first_or_initialize(room_id: 0).room_id, room.stamps.where(kind: "y").first_or_create!(holder_id: 0, holder_type: "Wire").then { |made| [made.holder_id, made.holder_type] }], [room.id, room.id, [room.id, "Room"]]
check "a String's nil in a scope's list", Room.create!(title: "s").then { |own| [own.stamps.first_or_create!("name" => nil).name, own.stamps.where(kind: "z").first_or_create("name" => nil).name] }, [nil, nil]
check "a nil association in its owner's list", room.built_without_a_room, [room.id, room.id]
Log.taken
room.built("through")
check "run where a list through another builds it", Log.taken, ALL
check "run ahead of the block of a first one", room.first_or_made, ALL.length.to_s
check "built frozen", room.built_frozen, [true, true]
check "a parent's marshal_dump", Marshal.load(Marshal.dump(Gauge.new(name: "n"))).restored, ["n", "g"]
Log.taken
Room.new(bolts_attributes: [{ name: "x" }])
check "a subclass's default, built by nested attributes", Log.taken, ["code"]
check "no number", [Wire.new(count: "abc").valid?, Wire.new(count: "7").valid?, Wire.new(count: "abc").save], [false, true, false]
wire = Wire.create!(code: "n")
check "no number updated", [wire.update(count: "abc"), Wire.find(wire.id).count], [false, 5]
wire = Wire.create!(code: "z")
check "a concern's writer, not run by a load", [Wire.find(wire.id).code, Wire.where(id: wire.id).to_a.map(&:code)], ["z!", ["z!"]]
check "frozen, inspected", Lamp.create!(name: "f", prefs: {}).freeze.inspect.include?("Lamp"), true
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
"##;

/// Each has its own way to be written or read, which goes before what runs the default.
const CRATE: &str = "class Crate < ApplicationRecord\n  self.table_name = \"covers\"\n  attribute :code, default: -> { Log.said(\"crate\", \"c#{Log.count}\") }\n  attr_accessor :hook, :read\n\n  def respond_to?(asked) = asked == :hooked || super\nend\n";
const PARCEL: &str = r#"class Parcel < Crate
  def _dump(level) = code

  def self._load(text) = new(code: text).tap { |made| made.read = "_load #{text}" }
end
"#;
const PACKET: &str = r#"class Packet < Parcel
  def marshal_dump = [instance_variable_get(:@code)]

  def marshal_load(values)
    @read = "marshal_load #{values.first}"
  end
end
"#;
/// Its one is not there as the module loads.
const FOLDING: &str = "module Folding\n  if ENV[\"FOLDED\"] == \"yes\"\n    def marshal_dump = [code]\n  end\nend\n";
/// No record, and with nothing to ask it.
const BARE: &str = "class Bare < BasicObject\n  def marshal_dump = [1]\n\n  def marshal_load(values)\n    @values = values\n  end\n\n  def values = @values\nend\n";
const LOOSE: &str = "class Loose < Crate\n  include Folding\n  delegate_missing_to :name\n\n  def marshal_load(values)\n    raise \"not what wrote it\"\n  end\nend\n";

/// A record written by Marshal has its values, not the default still to be run. Not on Rails, whose Marshal takes no model
/// that `normalizes` with a lambda.
const MARSHAL: &str = r##"Log.taken
lamp = Marshal.load(Marshal.dump(Lamp.new))
check "marshalled", [lamp.code, Log.taken], ["c", ALL]
bytes = Marshal.dump(Dumped.new)
check "its concern's marshal_dump", [Marshal.load(bytes).code, Marshal.load(bytes).code, Log.taken], ["d0", "d0", ["dumped"]]
twice = ->(record) { Marshal.dump(record).then { |text| [text, text] }.map { |text| Marshal.load(text).then { |made| made.read || made.code } }.uniq + Log.taken }
check "no record", Marshal.load(Marshal.dump(Bare.new)).values, [1]
check "its own respond_to?", [Crate, Loose].map { |model| model.new.respond_to?(:hooked) }, [true, true]
check "its subclasses'", [Crate, Loose].map { |model| twice.(model.new) }, [["c0", "crate"]] * 2
check "its subclasses' own", [Parcel, Packet].map { |model| twice.(model.new.tap { |made| made.hook = proc { 1 } }) }, [["_load c0", "crate"], ["marshal_load c0", "crate"]]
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
        .write("app/models/sign.rb", SIGN)
        .write("app/models/arrow.rb", ARROW)
        .write("app/models/wire.rb", WIRE)
        .write("app/models/room.rb", ROOM)
        .write("app/models/concerns/heard.rb", HEARD)
        .write("app/models/gauge_base.rb", GAUGE_BASE)
        .write("app/models/gauge.rb", GAUGE)
        .write("app/models/dial.rb", DIAL)
        .write("app/models/badge2.rb", BADGE2)
        .write("app/models/bolt.rb", BOLT)
        .write("app/models/cover.rb", COVER)
        .write("app/models/cap.rb", CAP)
        .write("app/models/stamp.rb", STAMP)
        .write("app/models/tally.rb", TALLY)
        .write("app/models/desk.rb", DESK)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

#[test]
fn a_computed_default_waits_for_the_first_read() {
    app()
        .write("app/models/concerns/packing.rb", PACKING)
        .write("app/models/concerns/folding.rb", FOLDING)
        .write("app/models/bare.rb", BARE)
        .write("app/models/dumped.rb", DUMPED)
        .write("app/models/crate.rb", CRATE)
        .write("app/models/parcel.rb", PARCEL)
        .write("app/models/packet.rb", PACKET)
        .write("app/models/loose.rb", LOOSE)
        .run_ruby(&format!("{CHECKS}{RUBY_CHECKS}{MARSHAL}")).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_computed_default_waits_for_the_first_read_on_spinel() {
    app().run_spinel_with_db(CHECKS).assert_passes();
}

#[test]
fn a_computed_default_waits_for_the_first_read_on_rails() {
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
{LOG}{LINK}{NOTED}{PLATE}{DISH}{NICKED}{NAMING}{HIDDEN}{SIGN}{ARROW}{LAMP}{SPOT}{BADGE}{MARKED}{WIRE}{HEARD}{GAUGE_BASE}{GAUGE}{DIAL}{BADGE2}{BOLT}{COVER}{CAP}{STAMP}{TALLY}{DESK}{ROOM}{CHECKS}{RUBY_CHECKS}"#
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
