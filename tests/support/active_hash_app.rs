//! active_hash 4.1.0's records: rows in the class, a YAML file's, their finders, scopes and enums, and the associations
//! between them and Active Record. The tests pass on Rails 8.1.4 with the gem.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/models/genre_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\nend\n",
        )
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/genre.rb", GENRE)
        .write("app/models/yaml_record.rb", YAMLRECORD)
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/book.rb", BOOK)
        .write("app/models/room.rb", ROOM)
        .write("app/models/desk.rb", DESK)
        .write("app/models/concerns/printed.rb", "module Printed\n  def printed = \"[#{id}]\"\nend\n")
        .write("app/models/concerns/counted.rb", "module Counted\n  def held = \"#{count} held\"\nend\n")
        .write("app/models/card.rb", CARD)
        .write("app/models/library/colour.rb", COLOUR)
        .write("app/models/library/stamp.rb", STAMP)
        .write("app/models/library.rb", "module Library\nend\n")
        .write("app/models/library/opening.rb", OPENING)
        .write(
            "db/fixtures/library/openings.yml",
            "early:\n  id: 1\n  hour: 8\n  days: [1, 2]\n  since: 1990-04-01\n  kind: :day\n  code: \"2020-01-02\"\n  sign: \"No\"\n  note: \"Notes: No. 1, None\"\nlate:\n  id: 2\n  hour: 12\n  days: []\n",
        )
        .write("app/models/library/closing.rb", "class Library::Closing < YamlRecord\n  field :hour\nend\n")
        .write("db/fixtures/library/closings.yml", "")
        .write("app/models/coded_record.rb", CODED)
        .write("app/models/grade.rb", GRADE)
        .write("app/models/drawer.rb", "class Drawer < CodedRecord\n  def told = secret\n\n  private\n\n  def secret = \"s#{id}\"\nend\n")
        .write("db/fixtures/drawers.yml", "- id: 1\n  answer: 'yes'\n  name: Pens\n  shelfmark: 18446744073709551615\n  weight: 1.5e+2\n")
        .write("Gemfile.lock", LOCK)
        .write("db/fixtures/shelves.yml", SHELVES)
        .write(TEST, ANSWERS)
}

pub const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    active_hash (4.1.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  active_hash\n";

const ROOM: &str = r##"class Room < ActiveHash::Base
  include ActiveHash::Associations
  include ActiveHash::Enum

  fields :name, :kind, :floor, :size, default: 0
  self.data = [
    # The next id is given to one without.
    { id: 4, name: "Reading Hall", kind: "quiet", floor: 1, size: 30 },
    { name: "Map room", kind: "quiet", floor: 2 },
    { name: "Café", kind: "loud", floor: 1, size: 12 },
  ]
  enum_accessor :name
  enum kind: [:quiet, :loud]
  has_one :desk

  scope :wide, -> {
    where(size: 10..99) # square metres
      .order(:size)
  }

  scope :sized, ->(least) {
    least = least.to_i
    if least > 20 # a hall
      all.select do |room|
        room.size >= least
      end
    elsif least == 0
      where(size: 0)
    else
      case least
      when 1, 2
        where(id: least)
      else where(kind: "loud")
      end
    end
  }

  scope :marked, -> mark {
    if mark.present?
      mark = mark.to_s
      mark = mark.gsub(/_\d+/, "")
      where(kind: mark)
    end
  }

  LOWEST = where(floor: 1)

  scope :on, ->(floor) { where(floor: floor) }

  def name = "#{read_attribute(:name)}!"

  # Its own, over the gem's.
  def self.exists?(id)
    id == 4 || rows_named("Map room").any?
  end

  def self.rows_named(name) = where(name: name)
end
"##;

const DESK: &str = r##"class Desk < ActiveHash::Base
  include ActiveHash::Associations

  belongs_to :room
  field :label
  add id: 1, label: "D1", room_id: 5
  add id: 2, label: "D2", room_id: 9
end
"##;

// Its shelf is not required, as a `belongs_to` of Active Record's own is.
const CARD: &str = r##"class Card < ApplicationRecord
  extend ActiveHash::Associations::ActiveRecordExtensions, Counted
  belongs_to :shelf
end
"##;

const COLOUR: &str = r##"class Library::Colour < ActiveHash::Base
  include ActiveHash::Associations, Printed

  field :tools, default: {
    pens: 2, # blue ones
    "caps" => [1,
               2]
  }
  self.data = [{ id: nil, name: nil, code: "r" }, { name: "Green", code: "g" }]

  def self.green = find_by_name_and_code("Green", "g")
end
"##;

const STAMP: &str = r##"module Library
  class Stamp < ApplicationRecord
    self.table_name = "stamps"
    validates :colour_id, inclusion: { in: Colour.ids }
  end
end
"##;

const OPENING: &str = r##"class Library::Opening < YamlRecord
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "books", force: :cascade do |t|
    t.string "title"
    t.integer "genre_id"
    t.integer "shelf_id"
    t.integer "room_id"
  end

  create_table "cards", force: :cascade do |t|
    t.integer "shelf_id"
  end

  create_table "stamps", force: :cascade do |t|
    t.integer "colour_id"
  end
end
"##;

const GENRE: &str = r##"class Genre < ActiveHash::Base
  include ActiveHash::Associations

  field :lendable, default: true
  field :days, default: 14
  has_many :books, dependent: :destroy

  self.data = [
    { id: 1, name: "Novel", code: "n" },
    { id: 2, name: "Atlas", code: "a", lendable: false },
    { id: 3, name: "Comic", code: "c", days: 7 },
  ]

  def self.named(code)
    find_by(code: code) || raise(KeyError, "no genre #{code}")
  end

  def label
    "#{name} (#{days})"
  end
end
"##;

const YAMLRECORD: &str = r##"class YamlRecord < ActiveYaml::Base
  set_root_path Rails.root.join("db/fixtures")
  include ActiveHash::Associations
end
"##;

const GRADE: &str = r##"class Grade < ActiveHash::Base
  self.data = [
    { "id" => 1, name: "First", marks: ["a", "b"], force: true },
    *(1..3).map do |n|
      {
        id: 10 + n,
        name: "step_#{n}", # counted
        rank: 100 + (n * 2),
        label: "no. #{n}".upcase,
      }
    end,
    *["x", "y"].map { |code| { name: code, rank: nil } },
  ]
  add name: "Late"

  scope :ranked, -> { where.not(rank: nil) }

  def self.name_of(rank)
    row = data.find { |given| given[:rank] == rank }
    row&.dig(:name)
  end

  def self.marked = self.data.flat_map { |row| row[:marks] || [] }.sort

  def self.names_of(ids) = ranked.where(id: ids).map(&:name).sort_by(&:downcase)
end
"##;

const CODED: &str = r##"class CodedRecord < YamlRecord
  def to_param = "row-#{id}"

  def name = "no. #{id}"
end
"##;

const SHELF: &str = r##"class Shelf < YamlRecord
  has_many :books, dependent: :nullify

  scope :open, -> { where(status: 1) }

  def holds?(name)
    [room, code].include?(name)
  end
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
  extend ActiveHash::Associations::ActiveRecordExtensions

  belongs_to_active_hash :genre
  belongs_to :shelf, optional: true
  belongs_to_active_hash :place, class_name: "Room", foreign_key: :room_id, shortcuts: [:floor, :name]

  validates :genre_id, inclusion: { in: Genre.ids }
  delegate :days, to: :genre
end
"##;

const SHELVES: &str = r##"- id: 1
  room: "North"
  code: "N1"
  status: 1
- id: 2
  room: "South"
  code: "S1"
  status: 0
"##;

const ANSWERS: &str = r##"require "test_helper"

class GenreTest < ActiveSupport::TestCase
  test "rows are found" do
    assert_equal ["Novel", "Atlas", "Comic"], Genre.all.map(&:name)
    assert_equal [1, 2, 3], Genre.ids
    assert_equal 3, Genre.count
    assert_equal "Atlas", Genre.find(2).name
    assert_equal "Comic", Genre.find_by(code: "c").name
    assert_nil Genre.find_by(code: "z")
    assert_nil Genre.find_by_id(9)
    assert_raises(ActiveHash::RecordNotFound) { Genre.find(9) }
    assert_raises(KeyError) { Genre.named("z") }
    assert_equal "Novel (14)", Genre.named("n").label
  end

  test "a field's default stands in" do
    assert_equal [true, false, true], Genre.all.map(&:lendable)
    assert_equal ["Novel", "Comic"], Genre.where(lendable: true).map(&:name)
    assert_equal ["Atlas"], Genre.where.not(lendable: true).pluck(:name)
    assert Genre.find(1).lendable?
    assert_equal 7, Genre.find(3).days
  end

  test "rows are read from YAML" do
    assert_equal ["North", "South"], Shelf.all.map(&:room)
    assert_equal ["N1"], Shelf.open.map(&:code)
    assert Shelf.find(2).holds?("S1")
  end

  test "a record belongs to a row" do
    book = Book.create!(title: "Dune", genre_id: 3, shelf_id: 1)
    assert_equal "Comic", book.genre.name
    assert_equal "North", book.shelf.room
    assert_equal 7, book.days
    book.genre = Genre.find(1)
    assert_equal 1, book.genre_id
    book.save!
    assert_equal ["Dune"], Genre.find(1).books.map(&:title)
    assert_empty Genre.find(3).books.to_a
    assert_not Book.new(genre_id: 8).valid?
    assert_nil Book.new(genre_id: 1).shelf
  end

  test "rows are asked for in the gem's ways" do
    assert_equal ["Novel", "Comic"], Genre.where(id: [1, "3"]).map(&:name)
    assert_equal ["Novel", "Atlas"], Genre.where(days: 10..20).map(&:name)
    assert_equal ["Atlas", "Comic"], Genre.where(name: /^[AC]/).map(&:name)
    assert_equal ["Novel"], Genre.where(id: "1", code: "n").map(&:name)
    assert_empty Genre.where(code: nil)
    assert_equal ["Comic"], Genre.where.not(id: 1, code: "a").map(&:name)
    assert_equal ["Novel", "Comic", "Atlas"], Genre.order(name: :desc).map(&:name)
    assert_equal ["Atlas", "Comic", "Novel"], Genre.order(:name).map(&:name)
    assert_equal [["Novel", 14], ["Atlas", 14], ["Comic", 7]], Genre.pluck(:name, :days)
    assert_equal "Atlas", Genre.find_by_name("Atlas").name
    assert_equal 1, Genre.find_all_by_code("n").size
    assert_equal "Atlas", Genre.find_by_name_and_code("Atlas", "a").name
    assert_nil Genre.find_by_name_and_code("Atlas", "n")
    error = assert_raises(ActiveHash::RecordNotFound) { Genre.find_by_code!("z") }
    assert_equal "Couldn't find Genre with code = z", error.message
    error = assert_raises(ActiveHash::RecordNotFound) { Genre.find(9) }
    assert_equal "Couldn't find Genre with ID=9", error.message
    assert_equal ["Novel", "Comic"], [Genre.first.name, Genre.last.name]
    assert_equal [true, false], [Genre.exists?(code: "n"), Genre.exists?(code: "z")]
    assert_equal ["2", true, false], [Genre.find(2).to_param, Genre.find(2).persisted?, Genre.new(id: 8).persisted?]
    assert_equal Genre.find(2), Genre.find_by(name: "Atlas")
    assert_equal ["Novel", "Comic", "Atlas"], Genre.order("name DESC").map(&:name)
    assert_equal "Comic", Genre.order(:name).order(days: :asc).first.name
    assert_equal "Comic", Genre.order(:days, name: :asc).first.name
    assert_equal ["Novel (14)", "Atlas (14)", "Comic (7)"], Genre.pluck(:label)
    assert_equal [true, false, true, false], [Genre.exists?, Genre.exists?(nil), Genre.exists?("2"), Genre.exists?(9)]
    assert_equal 3, Genre.where(nil).count
    assert_equal ["Atlas"], Genre.where(lendable: true).invert_where.map(&:name)
    assert_equal "Atlas", Genre.all.second.name
    assert_equal ["Comic", "Atlas", "Novel"], Genre.order(:name).reorder(id: :desc).map(&:name)
    assert_equal [2, nil], [Genre.find(2)[:id], Genre.find(2)["id"]]
  end

  test "a search shares its conditions, as the gem's does" do
    lent = Genre.where(lendable: true)
    assert_equal ["Comic"], lent.where(days: 7).map(&:name)
    assert_equal ["Comic"], lent.map(&:name)
  end

  test "rows have ids, constants and questions of their own" do
    assert_equal [4, 5, 6], Room.ids
    assert_equal 4, Room::READING_HALL.id
    assert_equal "Map room!", Room::MAP_ROOM.name
    assert_equal [0, 12], [Room.find(5).size, Room.find(6).size]
    assert_equal [true, false], [Room.find(4).quiet?, Room.find(4).loud?]
    assert_equal [4, 6], Room::LOWEST.map(&:id)
    assert_equal [5], Room.on(2).map(&:id)
    assert_equal [6], Room.where(kind: :loud).on(1).map(&:id)
    assert_equal "D1", Room.find(5).desk.label
    assert_nil Room.find(4).desk
    assert_equal 5, Desk.find(1).room.id
    assert_nil Desk.find(2).room
    early = Library::Opening.find(1)
    assert_equal [1991, :day, "2020-01-02"], [early.since.next_year.year, early.kind, early.code]
    assert_equal [true, true], [Room.exists?(4), Room.exists?(9)]
    drawer = Drawer.first
    assert_equal ["yes", "row-1", "no. 1", "s1", 18446744073709551615, 150.0], [drawer.answer, drawer.to_param, drawer.name, drawer.told, drawer.shelfmark, drawer.weight]
    assert_equal [["yes", "no. 1"]], Drawer.pluck(:answer, :name)
    assert_equal [0, nil], [Library::Closing.count, Library::Closing.first]
    assert_equal ["Map room!", nil], [Room.find { |room| room.floor == 2 }&.name, Room.find { |room| room.floor == 9 }]
    assert_equal [5, 6], Room.where(floor: 2).or(Room.where(kind: "loud").or(Room.where(id: 5))).order(:id).map(&:id)
    assert_includes Room.ids, Room.where(floor: 1).sample.id
    assert_equal 4, Desk.new(room: Room.find(4)).room_id
    assert_equal 2, Room.all.count { |room| room.floor == 1 }
    assert_equal 3, Room.order(nil).count
    assert_equal 8, Room.new(id: 7) { |room| room.floor = 8 }.floor
    assert_equal [:name, :kind, :floor, :size] * 3, Room.field_names
    assert_equal ["lendable", "days", "name", "code", "lendable", "days"], Genre.column_names
    assert_equal [:room_id, :label], Desk.field_names
  end

  test "a class written over several lines reads as it is written" do
    assert_equal [6, 4], Room.wide.map(&:id)
    assert_equal [4], Room.where(floor: 1).wide.where(kind: "quiet").map(&:id)
    assert_equal [4, 5], Room.marked("quiet_12").map(&:id)
    assert_equal [[4], [5], [], [6]], [21, "0", 2, 9].map { |least| Room.sized(least).map(&:id) }
    assert_equal({ pens: 2, "caps" => [1, 2] }, Library::Colour.find(1).tools)
  end

  test "the gem's extension asks for no row" do
    card = Card.new
    assert card.valid?
    assert_equal "0 held", Card.held
    assert_nil card.shelf
    card.shelf = Shelf.find(2)
    assert_equal "South", card.shelf.room
  end

  test "a row given no id has the next, and a nil is no text" do
    assert_equal [1, 2], Library::Colour.ids
    assert_equal ["r"], Library::Colour.where(name: nil).map(&:code)
    assert_empty Library::Colour.where(name: /^$/)
    assert_equal 1, Library::Colour.count { |colour| colour.name.nil? }
    assert_equal "[2]", Library::Colour.green.printed
    assert_equal ["r0", "g1"], Library::Colour.all.each.with_index.map { |colour, n| "#{colour.code}#{n}" }
    assert Library::Stamp.new(colour_id: 2).valid?
    assert_not Library::Stamp.new(colour_id: 9).valid?
  end

  test "a file's rows may each have a key" do
    assert_equal ["early", "late"], Library::Opening.pluck(:key)
    assert_equal [1, 2], Library::Opening.find_by(hour: 8).days
    assert_equal ["No", "Notes: No. 1, None"], [Library::Opening.find(1).sign, Library::Opening.find(1).note]
  end

  test "a record reads through its row" do
    book = Book.new(genre_id: 1, room_id: 5)
    assert_equal [2, "Map room!"], [book.place_floor, book.place_name]
    book.place = Room.find(6)
    assert_equal 6, book.room_id
    book.place = nil
    assert_nil book.place_floor
  end

  test "rows made by a map, the hashes given, and what each row has" do
    assert_equal [1, 11, 12, 13, 14, 15, 16], Grade.ids
    assert_equal ["First", "step_1", "step_2", "step_3", "x", "y", "Late"], Grade.pluck(:name)
    assert_equal [106, "NO. 3"], [Grade.find(13).rank, Grade.find(13).label]
    assert_equal 6, Grade.data.length
    assert_equal [1, 11, 12, 13, 14, 15], Grade.data.pluck(:id)
    assert_equal({ name: "y", rank: nil, id: 15 }, Grade.data.last)
    assert_equal ["step_2", nil, ["a", "b"]], [Grade.name_of(104), Grade.name_of(1), Grade.marked]
    assert_equal ["step_1", "step_3"], Grade.names_of([13, 11, 1])
    assert_equal [true, false, true], [Grade.first.attributes.key?(:force), Grade.last.attributes.key?(:force), Grade.find(15).attributes.key?(:rank)]
    assert_equal({ id: 11, name: "step_1", rank: 102, label: "NO. 1" }, Grade.find(11).attributes)
    late = Grade.last
    late.rank = 7
    assert_equal({ name: "Late", id: 16, rank: 7 }, late.attributes)
  end
end
"##;
