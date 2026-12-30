//! Writes that reach the record through its own writers, and a Hash filled where a column was given it: what
//! `update_attribute`, `update` and nested attributes are given is saved. [`WRITES`] runs on Rails too.

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::emit_and_run::{Overlay, empty_app};

const COLUMNS: &str = "    t.integer \"room_id\"\n    t.string \"name\"\n    t.string \"nick\"\n    t.string \"type\"\n    t.decimal \"price\", precision: 8, scale: 2\n    t.datetime \"seen_at\"\n    t.json \"prefs\"\n    t.text \"notes\"\n    t.text \"tags\"\n    t.text \"marks\"\n    t.json \"extra\"\n";

const BADGE_COLUMNS: &str = "    t.string \"name\"\n    t.string \"token\"\n    t.string \"code\"\n    t.integer \"kind\", default: 0\n    t.integer \"score\"\n    t.json \"extra\"\n    t.integer \"room_id\"\n";

const PINNED: &str = "class Pinned < ApplicationRecord\n  self.abstract_class = true\n  belongs_to :room, optional: true\nend\n";

/// A default computed for each record, and an association of its abstract class.
const BADGE: &str = r#"class Badge < Pinned
  enum :kind, { plain: 0, gold: 1 }
  attribute :token, :string, default: -> { Badge.fresh }
  attribute :code, :string, default: -> { " AB " }
  normalizes :code, with: ->(value) { value.strip.downcase }
  validates :score, numericality: true, allow_nil: true

  def self.fresh = Room.create!(title: "fresh").title

  def both=(value)
    self.name = value
  end

  def copied=(_value)
    self.name = token
  end

  def indexed=(_value)
    self.name = self[:token]
  end

  def cleared=(_value)
    self.token = nil
    self.name = token
  end

  def seed=(value)
    self.token = value
  end

  def label!(value) = update_attribute!(:extra, value ? { kind: :gold } : {})

  def label_set! = update_attribute!(:extra, (given = { kind: :gold }))

  def label_merged! = update_attribute!(:extra, { "a" => 1 }.merge(kind: :gold))

  def label_updated!
    data = { "b" => 1 }
    update_attribute!(:extra, data.update(kind: :gold))
  end

  def self.label_pair!(pair) = Pair.find(pair.id).update_attribute!(:extra, { kind: :gold }.dup)

  # A label of another model's enum is that one's.
  def self.gold_pairs = Pair.where(kind: :gold).count

  # A query's label is the column's, also within the value.
  def label_counted! = update_attribute!(:extra, { "gold" => Badge.where(kind: :gold).count })
end
"#;

/// The record it belongs to takes nested attributes, which autosave it.
const HOOK: &str = r#"class Hook < ApplicationRecord
  self.table_name = "badges"
  belongs_to :room, optional: true
  accepts_nested_attributes_for :room
end
"#;

/// The record it is saved with has a `save` of its own.
const SHELF: &str = r#"class Shelf < ApplicationRecord
  self.table_name = "badges"
  belongs_to :attic, optional: true, class_name: "Plinth", foreign_key: :room_id, autosave: true
end
"#;

const PLINTH: &str = r#"class Plinth < ApplicationRecord
  self.table_name = "rooms"
  attr_accessor :checks
  before_validation :count_check

  def count_check
    self.checks = (checks || 0) + 1
  end

  def save(**)
    return false if title == "refused"
    super
  end
end
"#;

/// The table of badges: a writer of a `serialize` column that takes no nil.
const LEDGER: &str = r#"class Ledger < ApplicationRecord
  self.table_name = "badges"
  serialize :token, coder: JSON
  belongs_to :room, optional: true, autosave: true

  def token=(value)
    super(value.merge("by" => "w"))
  end

  def both=(value)
    self.name = value
  end
end
"#;

/// The table of badges: no writer but a column's.
const PAIR: &str = r#"class Pair < ApplicationRecord
  self.table_name = "badges"
  enum :kind, { plain: 0, silver: 1, gold: 2 }

  class Hash
  end

  def name=(value)
    super
    self.code = value
  end

  def fill
    (self.extra ||= {})["k"] = "v"
    extra
  end
end
"#;

/// The table of badges: a scope's nil that is normalized, and a writer that adds to what it is given.
const PLATE: &str = r#"class Plate < ApplicationRecord
  self.table_name = "badges"
  normalizes :code, with: ->(value) { value || "none" }, apply_to_nil: true
  default_scope { where(code: nil) }

  def both=(value)
    self.name = value
  end

  def extra=(value)
    super(value.merge("by" => "w"))
  end

  def self.filled
    plate = Plate.new
    given = (plate.extra ||= { "a" => 1 })
    [given, plate.extra]
  end
end
"#;

const LAMP: &str = r#"class Lamp < ApplicationRecord
  belongs_to :room, optional: true
  store_accessor :prefs, :color, :level
  serialize :notes, coder: JSON
  serialize :tags, type: Array, coder: YAML
  serialize :marks, coder: BlankCoder
  attr_accessor :memo
  before_save { throw :abort if name == "halt" }
  before_update { raise ActiveRecord::Rollback if name == "rolled" }
  before_update { Lamp.new(name: "halt").save!(validate: false) if name == "nested" }
  validates :name, exclusion: { in: ["refused"] }

  def nick=(value)
    super(value.to_s.upcase)
  end

  def both=(value)
    self.name = value
    self.memo = value
  end

  def clear
    given = { color: nil, memo: nil }
    update!(given)
  end

  def fill
    (self.prefs ||= {})["k"] = "v"
    notes = (self.notes ||= {})
    notes["k"] = "v"
    list << 1
  end

  def list = self.tags ||= []

  def mark
    marks = (self.marks ||= {})
    marks.class.name
  end

  def self.first_filled
    prefs = (Lamp.where(name: "first").first.prefs ||= {})
    prefs["k"] = "v"
    prefs
  end

  # Keeps an empty value as NULL.
  def extra=(value)
    super(value.presence)
  end

  def fill_extra
    (self.extra ||= {}).class.name
  end

  # Not an empty Hash, and read back as it was given.
  def self.filled_with(count)
    lamp = Lamp.new(name: "with")
    (lamp.prefs ||= { "z" => 0, "in" => { "on" => true }, "n" => count })["k"] = "v"
    lamp.save!
    Lamp.find(lamp.id).prefs
  end

  # The Hash is given to the first record, whatever it leaves in the local.
  def self.filled_as_it_changes
    lamp = Lamp.new(name: "one")
    first = lamp
    (lamp.prefs ||= { "z" => (lamp = Lamp.new(name: "two")).name })["k"] = "v"
    [first.prefs, lamp.prefs]
  end

  # With a Symbol it is not: Rails has the Hash itself here.
  def self.symbol_kept
    (Lamp.new.prefs ||= { z: 0 })[:z]
  end

  def self.symbol_kept_within
    (Lamp.new.prefs ||= { "in" => { a: 1 } })["in"][:a]
  end

  def self.key_kept_within(key)
    (Lamp.new.prefs ||= { "in" => { key => 1 } })["in"][key]
  end

  def name!(value) = update_attribute!(:name, value)

  def save_anyway = save(validate: false)

  # Each model's label is its own, also in a query within another's.
  def self.golden_pairs
    Pair.where(name: Badge.where(name: "golden").where(kind: :gold).select(:name)).count
  end

  def self.filled_desk
    desk = DeskLamp.new(name: "desk")
    (desk.prefs ||= {})["k"] = "v"
    desk.save!
    Lamp.find(desk.id).prefs
  end

  def self.beside_own_local
    __rh_filled_1 = "mine"
    prefs = (Lamp.where(name: "own").first.prefs ||= {})
    prefs["k"] = "v"
    __rh_filled_1
  end

  def self.filled(lamp)
    (lamp.prefs ||= {})["k"] ||= "new"
    (lamp.prefs ||= { a: 1 })
    lamp.save!
    lamp.prefs
  end
end
"#;

const BASE: &str = r#"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class

  def remember(key, value)
    (self.prefs ||= {})[key] = value
  end
end
"#;

/// Writes an empty value as NULL.
const CODER: &str = r#"class BlankCoder
  def self.dump(value)
    value.nil? || value.empty? ? nil : value.to_json
  end

  def self.load(text)
    text.nil? ? nil : JSON.parse(text)
  end
end
"#;

/// No model, with an attribute named as one's column.
const SHADE: &str = r#"class Shade
  def prefs = @prefs

  def prefs=(value)
    @prefs = value.empty? ? nil : value
  end

  def fill
    prefs = (self.prefs ||= {})
    prefs.class.name
  end

  attr_writer :notes

  # Kept, though the reader has nil for an empty value.
  def notes = @notes.presence

  def note
    (self.notes ||= {})["k"] = "v"
    notes
  end

  class << self
    attr_accessor :tags
  end

  def self.tag
    (Shade.tags ||= []) << 1
    Shade.tags
  end
end
"#;

/// The table of badges once more: an inherited association's own writer, and a scope of the same key.
const TOKEN: &str = r#"class Token < Pinned
  self.table_name = "badges"
  default_scope { where(room_id: Token.home) }

  def self.home = 700

  def room=(value)
    super
    self.name = value.title
  end

  def both=(value)
    self.name = value
  end
end
"#;

const ROOM: &str = r#"class Room < ApplicationRecord
  has_many :lamps
  has_one :spot, class_name: "Lamp"
  attr_accessor :asked
  before_save :refuse_once

  def refuse_once
    self.asked = asked.to_i + 1
    throw :abort if title == "refused" && asked == 1
  end

  # A text column, where Lamp has a json one.
  def prefs=(value)
    super(value.to_s)
  end
  accepts_nested_attributes_for :lamps, :spot

  # One Hash given to several records is each one's own.
  def hang(names)
    given = {}
    names.each do |name|
      given["k"] = name
      lamps.build(name: name, prefs: given)
    end
    save!
  end
end
"#;

const WRITES: &str = r##"def check(name, got, wanted)
  raise "#{name}: #{got.inspect}" unless got == wanted
end

lamp = Lamp.create!(name: "a", prefs: { "k" => 1 })
check "update_attribute", lamp.update_attribute(:color, "red"), true
lamp.update_attribute("nick", "abc")
lamp.update_attribute(:both, "b")
check "memo", lamp.memo, "b"
found = Lamp.find(lamp.id)
check "saved", [found.prefs, found.nick, found.name], [{ "k" => 1, "color" => "red" }, "ABC", "b"]
unknown = begin
  lamp.update_attribute(:colour, "red")
rescue NoMethodError
  :refused
end
check "unknown", unknown, :refused

lamp.clear
check "nil", [Lamp.find(lamp.id).prefs, lamp.memo], [{ "k" => 1, "color" => nil }, nil]
lamp.memo = "m"
lamp.update(memo: nil)
check "nil by keyword", lamp.memo, nil

lamp.update(both: nil, name: "x")
check "in turn", [lamp.name, lamp.memo], ["x", nil]
lamp.update(name: "x", both: "y")
check "in turn, last", lamp.name, "y"
lamp.update(prefs: { "k" => 2 }, color: "red")
check "a Hash last", Lamp.find(lamp.id).prefs, { "k" => 2 }

made = Lamp.new(memo: "a", both: "c")
check "new in turn", [made.name, made.memo], ["c", "c"]
made = Lamp.new(both: "c", name: "a", nick: "n")
check "new in turn, last", [made.name, made.memo, made.nick], ["a", "c", "N"]
check "new, a Hash after", Lamp.new(color: "red", prefs: { "k" => 2 }).prefs, { "k" => 2 }
check "created in turn", Lamp.find(Lamp.create!(name: "x", both: "y").id).name, "y"
made = Lamp.create!(name: "priced")
check "update_attribute!", [made.name!("refused"), Lamp.find(made.id).name], [true, "refused"]
halted = begin
  made.name!("halt")
rescue ActiveRecord::RecordNotSaved
  :refused
end
check "halted", halted, :refused
nested = begin
  made.name!("nested")
rescue ActiveRecord::RecordNotSaved
  :refused
end
check "another record's save halted", [nested, Lamp.find(made.id).name], [:refused, "refused"]
check "rolled back", [made.name!("rolled"), Lamp.find(made.id).name], [nil, "refused"]

hung = Room.new(title: "hung")
lamp = Lamp.new(room: hung)
check "with a new record it belongs to", [lamp.name!("x"), hung.persisted?, Lamp.find(lamp.id).room_id == hung.id], [true, true, true]
hung = Room.new(title: "hung")
lamp = Lamp.new(room: hung)
check "with one, by update_attribute", [lamp.update_attribute(:name, "x"), hung.persisted?, Lamp.find(lamp.id).room_id == hung.id], [true, true, true]
hung = Room.new(title: "hung")
lamp = Lamp.new(room: hung)
check "with one, not validated", [lamp.save_anyway, hung.persisted?, Lamp.find(lamp.id).room_id == hung.id], [true, true, true]

hung = Room.new(title: "hung")
lamp = Lamp.new(room: hung)
hung.save!
hung.title = "changed"
check "with one saved meanwhile", [lamp.name!("x"), Lamp.find(lamp.id).room_id == hung.id, Room.find(hung.id).title], [true, true, "hung"]
hung = Room.new(title: "refused")
ledger = Ledger.new(room: hung)
check "with an autosaved one that refuses", [ledger.update_attribute(:name, "x"), hung.asked, hung.persisted?, ledger.persisted?], [false, 1, false, false]
hung = Room.new(title: "hung")
ledger = Ledger.new(room: hung, name: "kept")
check "with an autosaved one", [ledger.save, hung.asked, Ledger.find(ledger.id).room_id == hung.id], [true, 1, true]
apart = Room.new
ledger = Ledger.new(name: "l")
ledger.room = apart
apart.save!
ledger.save!
check "with an autosaved one saved apart", [Ledger.find(ledger.id).room_id == apart.id, ledger.room.equal?(apart)], [true, true]

hung = Room.new(title: "hung")
ledger = Ledger.new(name: "l", room: hung)
ledger.save!
hung.title = "changed"
ledger.save!
check "with an autosaved one changed later", [ledger.room.equal?(hung), Room.find(hung.id).title], [true, "changed"]
hung.mark_for_destruction
ledger.save!
check "with an autosaved one marked later", [Room.exists?(hung.id), Ledger.find(ledger.id).room_id], [false, nil]
shelf = Shelf.new(attic: Plinth.new(title: "refused"))
check "with an autosaved one whose own save refuses", [shelf.save, shelf.persisted?], [false, false]
shelf = Shelf.new(attic: Plinth.new(title: "kept"))
check "with an autosaved one of its own save", [shelf.save, Plinth.find(shelf.room_id).title], [true, "kept"]
gone = Room.new(title: "gone")
lamp = Lamp.new(room: gone)
ledger = Ledger.new(name: "l", room: gone)
gone.save!
gone.destroy!
lamp.update_attribute(:name, "x")
ledger.save!
check "with one destroyed meanwhile", [Lamp.find(lamp.id).room_id, Ledger.find(ledger.id).room_id], [nil, nil]
hung = Room.new(title: "hung")
hook = Hook.new(room: hung, name: "kept")
hung.save!
hung.title = "changed"
hook.save!
check "with a changed one of nested attributes", [Hook.find(hook.id).room_id == hung.id, Room.find(hung.id).title], [true, "changed"]
hung = Room.new(title: "hung")
hook = Hook.new(room: hung)
hung.save!
hung.lamps_attributes = [{ name: "pending" }]
hook.save!
check "with what one of nested attributes saves with it", Lamp.where(name: "pending", room_id: hung.id).count, 1
hung = Room.new(title: "hung")
ledger = Ledger.new(name: "l", room: hung)
hung.save!
hung.lamps_attributes = [{ name: "autosaved" }]
ledger.save!
check "with what an autosaved one saves with it", Lamp.where(name: "autosaved", room_id: hung.id).count, 1
rooms = Room.count
hook = Hook.new(room: Room.new(title: "replaced"))
hook.room_attributes = { title: "given" }
hook.update_attribute(:name, "x")
check "with one replaced by nested attributes", [Room.count - rooms, Room.find(hook.room_id).title], [1, "given"]

room = Room.create!(title: "r")
child = Lamp.create!(room_id: room.id, name: "c", prefs: { "k" => 1 })
room.update!(lamps_attributes: [{ id: child.id, color: "blue", nick: "xyz" }])
child = Lamp.find(child.id)
check "nested", [child.prefs, child.nick], [{ "k" => 1, "color" => "blue" }, "XYZ"]
other = Room.create!(title: "o")
other.update!(spot_attributes: { name: "s", color: "red" })
other.update!(spot_attributes: { id: other.spot.id, color: "blue", level: 2 })
check "nested has_one", Lamp.find(other.spot.id).prefs, { "color" => "blue", "level" => 2 }
misspelt = begin
  room.update!(lamps_attributes: [{ id: child.id, colour: "red" }])
rescue ActiveModel::UnknownAttributeError
  :refused
end
check "nested unknown", misspelt, :refused

lamp = Lamp.create!(name: "a")
lamp.fill
lamp.save!
found = Lamp.find(lamp.id)
check "filled", [found.prefs, found.notes, found.tags], [{ "k" => "v" }, { "k" => "v" }, [1]]

check "filled by another", Lamp.filled(Lamp.create!(name: "b")), { "k" => "new" }
check "filled over a value", Lamp.filled(Lamp.create!(name: "b", prefs: { "k" => 1 })), { "k" => 1 }

Lamp.create!(name: "first")
check "a record read twice", Lamp.first_filled, { "k" => "v" }
check "a subclass's record", Lamp.filled_desk, { "k" => "v" }
check "filled with values", Lamp.filled_with(2), { "z" => 0, "in" => { "on" => true }, "n" => 2, "k" => "v" }
check "filled as the local changes", Lamp.filled_as_it_changes, [{ "z" => "two", "k" => "v" }, nil]
check "a writer that adds to it", Plate.filled, [{ "a" => 1 }, { "a" => 1, "by" => "w" }]
check "a Symbol key", Lamp.symbol_kept, 0
check "a Symbol key within", Lamp.symbol_kept_within, 1
check "a key within that is a Symbol", Lamp.key_kept_within(:a), 1
Lamp.create!(name: "own")
check "a local of the same name", Lamp.beside_own_local, "mine"
check "a writer that keeps it as nil", Lamp.new.fill_extra, "Hash"
abstract = Lamp.new(name: "z")
abstract.remember("k", "v")
abstract.save!
check "in an abstract class", Lamp.find(abstract.id).prefs, { "k" => "v" }
check "no model", Shade.new.fill, "Hash"
check "no model's own reader", Shade.new.note, { "k" => "v" }
check "a class's attribute", Shade.tag, [1]
check "an empty value stored as NULL", Lamp.new.mark, "Hash"
badge = Badge.new(token: "x", kind: :gold, extra: { "a" => 1 }, room: room, both: "b")
check "a default not computed", [badge.token, badge.kind, badge.extra, badge.name, Room.where(title: "fresh").count], ["x", "gold", { "a" => 1 }, "b", 0]
check "a default nothing reads", [Badge.new(both: "b", token: "x").token, Room.where(title: "fresh").count], ["x", 0]
check "an abstract class's association", [badge.room_id, Badge.new(room_id: nil, room: room).room_id, Badge.new(room: room, room_id: nil).room_id, Badge.new(room_id: 1, room: nil).room_id], [room.id, room.id, nil, nil]
check "a default normalized", Badge.new.code, "ab"
check "a default computed", [Badge.new.token, Badge.new.kind], ["fresh", "plain"]
check "a default read before its turn", [Badge.new(copied: 1, token: "x").name, Badge.new(token: "x", copied: 1).name], ["fresh", "x"]
badge = Badge.new(copied: 1, token: "x")
check "a default read, then given", badge.token, "x"
badge = Badge.create!(name: "labelled")
badge.label!(true)
check "a default read by its name", Badge.new(indexed: 1, token: "x").name, "fresh"
badge = Badge.new(cleared: 1, token: "x")
check "a default after a nil", [badge.name, badge.token], [nil, "x"]
badge = Badge.new(seed: "s", copied: 1, token: "x")
check "a default another writer replaced", [badge.name, badge.token], ["s", "x"]
badge = Badge.new(seed: nil, copied: 1, token: "x")
check "a default another writer cleared", [badge.name, badge.token], [nil, "x"]
check "filled beside a class named Hash", Pair.new.fill, { "k" => "v" }
check "a column's own writer in turn", [Pair.new(code: "a", name: "b").code, Pair.new(name: "b", code: "a").code], ["b", "a"]
check "a serialize column's own writer", [Ledger.new.token, Ledger.new(token: { "a" => 1 }).token], [nil, { "a" => 1, "by" => "w" }]
badge = Badge.find_by!(name: "labelled")
check "a label in a json value", Badge.find(badge.id).extra, { "kind" => "gold" }
badge = Badge.find(badge.id)
badge.label_set!
check "a label in an assigned value", Badge.find(badge.id).extra, { "kind" => "gold" }
badge.label_merged!
check "a label in a merged value", Badge.find(badge.id).extra, { "a" => 1, "kind" => "gold" }
badge.label_updated!
check "a label in an updated value", Badge.find(badge.id).extra, { "b" => 1, "kind" => "gold" }
Badge.create!(name: "golden", kind: :gold)
badge.label_counted!
check "a label in a query in the value", Badge.find(badge.id).extra, { "gold" => 1 }
pair = Pair.create!(name: "p", kind: :gold)
Badge.label_pair!(pair)
check "a label in another model's json value", Pair.find(pair.id).extra, { "kind" => "gold" }
check "another model's label", [Badge.gold_pairs, Badge.where(kind: :gold).count], [1, 1]
check "a label in a query within another model's", Lamp.golden_pairs, 1
check "a scope's nil normalized", [Plate.new.code, Plate.new(both: "n").code], ["none", "none"]
room.hang(%w[p q])
check "built", Lamp.where(name: %w[p q]).order(:name).map(&:prefs), [{ "k" => "p" }, { "k" => "q" }]
"##;

/// A subclass's writer, which Spinel leaves an unknown attribute, String keys, which its `update!` does not take, and what only this runtime's lookup and casts could mistake.
const SUBCLASS: &str = r##"check "a text column of that name", [Attic.new.fill, Attic.fill_new], ["Hash", ["Hash", "Hash", "{}"]]
check "one of two classes", [Attic.either(true), Attic.either(false)], [{ "a" => 1 }, { "a" => 1 }]
over = Rational(100000000000000000001, 100000000000000000000)
check "a Rational checked", [over, 1r / 2, 3r / 2].map { |ratio| Attic.new(ratio: ratio).valid? }, [true, false, true]
check "a Rational equal to", [over, 1r, 1].map { |exact| Attic.new(exact: exact).valid? }, [false, true, true]
check "filled where a lambda sets the local", Attic.filled_by_lambda, [{ "z" => 1, "k" => "v" }, nil]
check "filled with a value that is cast", Lamp.filled_with(:two)["n"], "two"
check "a scope's value read by a writer", [Badge.where(token: "x").new(copied: 1, token: "y")].map { |b| [b.name, b.token] }, [["x", "y"]]
scoped = Badge.where(name: "scope").scope_attributes.merge(name: "own").freeze
check "a scope's values frozen", Badge.new(scoped).name, "own"
check "one name as a String and a Symbol", Lamp.new("both" => "first", name: "middle", both: "last").name, "last"
check "a Complex checked", Attic.new(phase: Complex(1, 2)).valid?, true
check "read through a json column", Room.fill_notes, { "k" => "v" }
check "another record's self", Attic.new.fill_lamp(Lamp.new(name: "lent")), { "k" => "v" }
desk = DeskLamp.create!(name: "d")
desk.update_attribute(:arm, "long")
desk.assign_attributes(arm: "longer", color: "red")
desk.save!
got = [Lamp.find(desk.id).nick, Lamp.find(desk.id).prefs]
raise "subclass: #{got.inspect}" unless got == ["LONGER", { "color" => "red" }]
desk.memo = "m"
given = { "memo" => nil, "color" => nil }
desk.update!(given)
raise "nil: #{desk.memo.inspect}" unless desk.memo.nil? && Lamp.find(desk.id).prefs == { "color" => nil }
desk.update_attribute(:price, 1r / 4)
raise "price: #{Lamp.find(desk.id).price}" unless Lamp.find(desk.id).price == 0.25
desk.assign_attributes(sized: { "w" => 1 }, name: "wide")
raise "a Hash last: #{desk.sized}" unless desk.sized == "wide 1"
made = Lamp.new("both" => "c", "name" => 999, price: "1.5", room: room)
check "new, cast", [made.name, made.memo, made.price, made.room.title], ["999", "c", 1.5, "r"]
made = DeskLamp.new(arm: "long", nick: "n", name: "wide", sized: { "w" => 1 })
check "new in a scope", Lamp.create_with(prefs: { "k" => 1 }).new(color: "red").prefs, { "k" => 1, "color" => "red" }
badge = Badge.new(score: "abc")
check "new, no number", [badge.valid?, Badge.new(score: "7").valid?, Badge.new(score: "7").score], [false, true, 7]
badge = Badge.new
badge.assign_attributes(score: "abc")
check "assigned, no number", badge.valid?, false
badge = Badge.create!(name: "n", score: 1)
check "updated, no number", [badge.update(score: "abc"), Badge.find(badge.id).score], [false, 1]
check "updated", [badge.update(score: "7"), Badge.find(badge.id).score, badge.update(score: nil), Badge.find(badge.id).score], [true, 7, true, nil]
shared = { "k" => 1 }
check "new, a Hash last", [Lamp.new(prefs: shared, color: "red").prefs, Lamp.new("prefs" => shared, "color" => "red").prefs], [shared, shared]
check "new in a scope, by name", Lamp.create_with(prefs: shared).new("color" => "red").prefs, { "k" => 1, "color" => "red" }
check "new in a scope, a Hash last", Lamp.create_with(prefs: shared, name: "s").new(prefs: { "k" => 2 }, color: "red").prefs, { "k" => 2 }
check "new over a scope", [Lamp.where(name: "s").new(both: "c", name: "x").name, Lamp.create_with(both: "s").new(name: "x", both: "c").name], ["x", "c"]
check "new after a scope", [Lamp.new(prefs: shared, color: "red").prefs, shared], [{ "k" => 1 }, { "k" => 1 }]
check "a subclass's writer of a column", [TallLamp.new(room_id: 1).room_id, TallLamp.new.room_id], [2, nil]
check "a writer of an inherited association", [Token.new(room: room).name, Token.new(room: room, name: "n").name, Token.new.room_id], ["r", "n", 700]
check "an inherited association over a scope", [Token.new(room: room).room_id, room.id == Token.new.room_id], [room.id, false]
attic = Plinth.new(title: "new")
shelf = Shelf.new(attic: attic)
check "an autosaved one validated once", [shelf.save, attic.checks], [true, 1]
attic.title = "changed"
check "a changed one validated once", [shelf.save, attic.checks, Plinth.find(attic.id).title], [true, 2, "changed"]
check "new of a subclass", [made.nick, made.sized, made.type], ["N", "wide 1", "DeskLamp"]
[nil, []].each do |given|
  desk.update(given)
  raise "updated with #{given.inspect}"
rescue ArgumentError
  nil
end
desk.update!(name_raw: "text")
raise "name_raw: #{desk.name_raw}" unless desk.name_raw == "text"
begin
  desk.assign_attributes("seen_at_raw" => "2024-01-01")
  raise "assigned"
rescue ActiveModel::UnknownAttributeError
  nil
end
"##;

const DESK_LAMP: &str = "class DeskLamp < Lamp\n  attr_accessor :name_raw\n  attr_reader :sized\n\n  def sized=(value)\n    @sized = \"#{name} #{value[\"w\"]}\"\n  end\n\n  def arm=(value)\n    self.nick = value\n  end\nend\n";

/// A writer that takes no nil, on a record that is only built.
const TALL_LAMP: &str = "class TallLamp < Lamp\n  def room_id=(value)\n    super(value + 1)\n  end\nend\n";

/// Methods of Room that answer a Hash for a text column, which Spinel types as a String.
const NOTES: &str = r#"  # A text column read through the json one.
  def notes = settings

  def notes=(value)
    self.settings = value
  end

  def self.fill_notes
    room = Room.create!(title: "notes")
    (room.notes ||= {})["k"] = "v"
    room.save!
    Room.find(room.id).settings
  end
"#;

/// Fills a text column, which Spinel does not compile.
const ATTIC: &str = r#"class Attic < Room
  attr_accessor :ratio, :phase, :exact
  validates :exact, numericality: { equal_to: 1 }, allow_nil: true
  validates :ratio, numericality: { greater_than: :floor }, allow_nil: true
  validates :phase, numericality: true, allow_nil: true

  def floor = 1

  def self.filled_by_lambda
    lamp = Lamp.new
    first = lamp
    change = -> { lamp = Lamp.new; 1 }
    (lamp.prefs ||= { "z" => change.call })["k"] = "v"
    [first.prefs, lamp.prefs]
  end

  def self.either(flag)
    record = flag ? Lamp.new : Room.new
    (record.prefs ||= { "a" => 1 })
  end

  def fill
    (self.prefs ||= {}).class.name
  end

  def self.fill_new
    room = Room.new
    room = Attic.new if room.title == "attic"
    attic = Attic.new
    [(room.prefs ||= {}).class.name, (attic.prefs ||= {}).class.name, attic.prefs]
  end

  def fill_lamp(lamp)
    lamp.instance_eval { (self.prefs ||= {})["k"] = "v" }
    lamp.save!
    Lamp.find(lamp.id).prefs
  end
end
"#;

fn room_with_notes() -> String {
    ROOM.replacen("  has_one ", &format!("{NOTES}\n  has_one "), 1)
}

fn app() -> Overlay {
    empty_app()
        .write(
            "db/schema.rb",
            &format!("ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"lamps\", force: :cascade do |t|\n{COLUMNS}  end\n\n  create_table \"rooms\", force: :cascade do |t|\n    t.string \"title\"\n    t.string \"type\"\n    t.text \"prefs\"\n    t.text \"notes\"\n    t.json \"settings\"\n  end\n\n  create_table \"badges\", force: :cascade do |t|\n{BADGE_COLUMNS}  end\nend\n"),
        )
        .write("app/models/application_record.rb", BASE)
        .write("app/models/blank_coder.rb", CODER)
        .write("app/models/shade.rb", SHADE)
        .write("app/models/lamp.rb", LAMP)
        .write("app/models/pinned.rb", PINNED)
        .write("app/models/badge.rb", BADGE)
        .write("app/models/plate.rb", PLATE)
        .write("app/models/ledger.rb", LEDGER)
        .write("app/models/hook.rb", HOOK)
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/plinth.rb", PLINTH)
        .write("app/models/pair.rb", PAIR)
        .write("app/models/desk_lamp.rb", DESK_LAMP)
        .write("app/models/room.rb", ROOM)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
}

#[test]
fn an_attribute_write_goes_through_the_records_writer() {
    app()
        .write("app/models/attic.rb", ATTIC)
        .write("app/models/tall_lamp.rb", TALL_LAMP)
        .write("app/models/token.rb", TOKEN)
        .write("app/models/room.rb", &room_with_notes())
        .run_ruby(&format!("{WRITES}{SUBCLASS}")).assert_passes();
}

/// `room.update(room_params)` where the parameters come to a model as the object that stands for them.
#[test]
fn permitted_parameters_update_a_model_with_its_own_writer() {
    app()
        .write("app/models/changer.rb", "class Changer\n  def self.change(record, given)\n    record.update(given)\n    record\n  end\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :rooms, only: :update\nend\n")
        .write(
            "app/controllers/rooms_controller.rb",
            "class RoomsController < ApplicationController\n  def update\n    Changer.change(Room.find(params[:id]), room_params)\n    head :ok\n  end\n\n  private\n\n  def room_params\n    params.require(:room).permit(:title)\n  end\nend\n",
        )
        .run_ruby(
            r##"room = Changer.change(Room.create!(title: "a"), RoomParams.from_raw({ "room" => { "title" => "b" } }))
raise room.title unless Room.find(room.id).title == "b"
"##,
        )
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_attribute_write_goes_through_the_records_writer_on_spinel() {
    app().run_spinel_with_db(WRITES).assert_passes();
}

#[test]
fn an_attribute_write_answers_the_same_on_rails() {
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let room = room_with_notes();
    let script = format!(
        r#"require {helper:?}
unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
  warn "skipping the attribute write oracle: #{{RailsOracle.label}} needs activerecord and sqlite3"
  exit 77
end
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table(:lamps) do |t|
{COLUMNS}  end
  create_table(:badges) do |t|
{BADGE_COLUMNS}  end
  create_table(:rooms) {{ |t| t.string :title; t.string :type; t.text :prefs; t.text :notes; t.json :settings }}
end
{BASE}{CODER}{SHADE}{LAMP}{DESK_LAMP}{PINNED}{BADGE}{PLATE}{LEDGER}{HOOK}{PLINTH}{SHELF}{PAIR}{TALL_LAMP}{TOKEN}{room}{ATTIC}{WRITES}{SUBCLASS}"#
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
