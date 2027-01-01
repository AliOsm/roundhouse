//! A has_many list while a record waits on it to be saved with its owner:
//! a list kept in a name, several records at once, a block, a key or a
//! counter said in more words than usual. The values are ActiveRecord
//! 8.1.4's, for the same models.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/post.rb", r##"class Post < ApplicationRecord
  has_many :taggings
  has_many :tags, through: :taggings

  def rows
    Tagging.where(post_id: id).map { |row| row.tag.name.to_s }.sort
  end

  # The record is added once, after its block.
  def self.block_built_new
    post = Post.new(title: "n")
    post.tags.build { |tag| tag.name = "x" }
    size = post.tags.size
    post.save!
    [size, post.rows, Tag.count]
  end

  def self.block_built_saved
    post = Post.create!(title: "s")
    post.tags.build { |tag| tag.name = "x" }
    size = post.tags.size
    post.save!
    [size, post.rows, Tag.count]
  end

  def self.block_built_given
    post = Post.new(title: "g")
    post.tags.build(name: "a") { |tag| tag.name = tag.name.to_s + "x" }
    post.save!
    [post.rows, Tag.count]
  end

  # A list kept in a name shows what its owner holds of it now, whoever changed that.
  def self.kept_reset
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    before = list.to_a.length
    list.reset
    after = list.to_a.length
    post.save!
    [before, after, post.rows]
  end

  def self.kept_reset_unread
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    list.reset
    [list.size, list.to_a.length, list.empty?]
  end

  def self.kept_reload
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    list.reload
    [list.size, list.to_a.length, list.empty?]
  end

  def self.kept_saved_size
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    post.save!
    [list.size, list.to_a.length, list.map { |tag| tag.name.to_s }]
  end

  def self.kept_saved_one
    post = Post.create!(title: "s")
    list = post.tags
    tag = list.build(name: "a")
    tag.save!
    [list.size, list.to_a.length, post.rows]
  end

  def self.kept_find_by
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    found = list.find_by(name: "b")
    [found.nil?, list.size]
  end

  def self.kept_take
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    tag = list.take
    [tag.nil? ? "none" : tag.name.to_s, list.size]
  end

  def self.many_built_new
    post = Post.new(title: "n")
    post.tags.build([{ name: "a" }, { name: "b" }])
    post.save!
    [post.rows, Tag.count]
  end

  def self.many_built_saved
    post = Post.create!(title: "s")
    post.tags.build([{ name: "a" }, { name: "b" }])
    size = post.tags.size
    post.save!
    [size, post.rows, Tag.count]
  end

  def self.block_new
    post = Post.new(title: "n")
    post.tags.new { |tag| tag.name = "x" }
    post.save!
    [post.rows, Tag.count]
  end

  def self.kept_other_reset
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    post.tags.reset
    [list.size, list.to_a.length]
  end

  def self.kept_other_build
    post = Post.create!(title: "s")
    list = post.tags
    post.tags.build(name: "a")
    [list.size, list.to_a.length]
  end

  def self.kept_part_build
    post = Post.create!(title: "s")
    list = post.tags
    list.where(name: "a").build(name: "a")
    [list.size, post.tags.size]
  end

  def self.kept_twice_saved
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    post.save!
    list.build(name: "b")
    before = list.size
    post.save!
    [before, list.size, list.to_a.length, post.rows]
  end

  def self.kept_loaded_saved
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    read = list.to_a.length
    post.save!
    [read, list.size, list.to_a.length]
  end

  def self.kept_find_sole_by
    post = Post.create!(title: "s")
    post.tags << Tag.create!(name: "b")
    list = post.tags
    list.build(name: "a")
    [list.find_sole_by(name: "b").name.to_s]
  end

  def self.kept_exists
    post = Post.create!(title: "s")
    list = post.tags
    list.build(name: "a")
    [list.exists?(name: "a"), list.exists?, list.where(name: "a").to_a.length, list.first.name.to_s, list.last.name.to_s]
  end

  def self.part_block_joined
    post = Post.new(title: "n")
    post.tags.where(name: "a").build { |tag| tag.name = tag.name.to_s + "x" }
    size = post.tags.size
    post.save!
    [size, post.rows, Tag.count]
  end

  def self.part_block_joined_saved
    post = Post.create!(title: "s")
    post.tags.where(name: "a").build { |tag| tag.name = tag.name.to_s + "x" }
    size = post.tags.size
    post.save!
    [size, post.rows, Tag.count]
  end
end
"##)
        .write("app/models/tag.rb", r##"class Tag < ApplicationRecord
  has_many :taggings
  has_many :note_tags
end
"##)
        .write("app/models/tagging.rb", r##"class Tagging < ApplicationRecord
  belongs_to :post
  belongs_to :tag
end
"##)
        .write("app/models/note.rb", r##"class Note < ApplicationRecord
  # The key it has with nothing said.
  has_many :note_tags, primary_key: :id
  has_many :tags, through: :note_tags

  def self.with(*names)
    note = Note.create!(title: "n")
    names.each { |name| NoteTag.create!(note: note, tag: Tag.create!(name: name)) }
    Note.find(note.id)
  end

  def push_new(name)
    tags << Tag.create!(name: name)
  end

  def self.id_destroy_all
    note = Note.with("a", "b")
    note.tags.destroy_all
    [Tag.count, NoteTag.count]
  end

  def self.id_delete_all
    note = Note.with("a", "b")
    note.tags.delete_all
    [Tag.count, NoteTag.count]
  end

  def self.id_create
    note = Note.with("a")
    note.tags.create!(name: "b")
    [Tag.count, NoteTag.count]
  end

  def self.id_push
    note = Note.with("a")
    note.push_new("b")
    [Tag.count, NoteTag.count]
  end

  def self.id_build
    note = Note.new(title: "x")
    note.tags.build(name: "b")
    note.save!
    [Tag.count, NoteTag.count]
  end
end
"##)
        .write("app/models/note_tag.rb", r##"class NoteTag < ApplicationRecord
  belongs_to :note
  belongs_to :tag
end
"##)
        .write("app/models/shelf.rb", r##"class Shelf < ApplicationRecord
  has_many :books
  has_many :red_books, -> { where(color: "red") }, class_name: "Book"
  has_many :labels, primary_key: :code, foreign_key: :shelf_code
  has_many :a_labels, -> { where(text: "a") }, class_name: "Label", primary_key: :code, foreign_key: :shelf_code
  has_many :sorted_books, -> { order(:title) }, class_name: "Book"
  has_many :told_books, -> { where("color = 'red'") }, class_name: "Book"
  has_many :noted_books, -> { where(color: "red") }, class_name: "Book", before_add: :note_book

  # The record that waits is among the rows in hand, and not in the database.
  def self.told_exists
    shelf = Shelf.create!(code: 5)
    shelf.told_books.build(title: "a", color: "red")
    waiting = [shelf.told_books.length, shelf.told_books.exists?]
    shelf.save!
    waiting + [Shelf.find(shelf.id).told_books.exists?]
  end

  def self.counted_delete_all
    shelf = Shelf.create!(code: 5)
    2.times { |i| Book.create!(title: i.to_s, shelf: shelf) }
    shelf = Shelf.find(shelf.id)
    before = shelf.books_count
    shelf.books.delete_all
    [before, Shelf.find(shelf.id).books_count, Book.where(shelf_id: shelf.id).count]
  end

  def self.counted_delete
    shelf = Shelf.create!(code: 5)
    books = ["a", "b"].map { |title| Book.create!(title: title, shelf: shelf) }
    shelf = Shelf.find(shelf.id)
    shelf.books.delete(books.first)
    [Shelf.find(shelf.id).books_count, Book.where(shelf_id: shelf.id).count]
  end

  # The list's key is the shelf's code, which the writer of `shelf` does not store.
  def self.keyed_where_build
    shelf = Shelf.create!(code: 99)
    label = shelf.labels.where(text: "a").build(text: "a")
    seeded = label.shelf_code
    label.save!
    [seeded, Label.find(label.id).shelf_code, shelf.labels.count]
  end

  def self.keyed_new_owner
    shelf = Shelf.new(code: 99)
    label = shelf.labels.where(text: "a").build(text: "a")
    seeded = label.shelf_code
    shelf.save!
    [seeded, Label.find(label.id).shelf_code, shelf.labels.count]
  end

  def self.scoped_build_many_saved
    shelf = Shelf.create!(code: 5)
    shelf.red_books.build([{ title: "a" }, { title: "b" }])
    shelf.save!
    Book.order(:id).map { |book| [book.title.to_s, book.color.to_s, book.shelf_id == shelf.id] }
  end

  def self.scoped_block_new
    shelf = Shelf.new(code: 5)
    shelf.red_books.build { |book| book.title = "x" }
    shelf.save!
    Book.order(:id).map { |book| [book.title.to_s, book.color.to_s, book.shelf_id == shelf.id] }
  end

  def self.scoped_block_saved
    shelf = Shelf.create!(code: 5)
    made = shelf.red_books.build { |book| book.title = "x" }
    seeded = made.shelf_id == shelf.id
    shelf.save!
    [seeded, Book.order(:id).map { |book| [book.title.to_s, book.color.to_s, book.shelf_id == shelf.id] }]
  end

  def self.scoped_build_variable
    shelf = Shelf.create!(code: 5)
    shelf.add_red([{ title: "a" }, { title: "b" }])
    shelf.save!
    Book.order(:id).map { |book| [book.title.to_s, book.color.to_s, book.shelf_id == shelf.id] }
  end

  def add_red(attributes)
    red_books.build(attributes)
  end

  def self.keyed_find_or_initialize
    shelf = Shelf.create!(code: 99)
    label = shelf.labels.find_or_initialize_by(text: "a")
    seeded = label.shelf_code
    shelf.save!
    [seeded, Label.find(label.id).shelf_code, shelf.labels.count]
  end

  def noted
    @noted || []
  end

  def self.scoped_block_size
    shelf = Shelf.new(code: 5)
    shelf.red_books.build(title: "a") { |book| book.title = book.title.to_s + "x" }
    size = shelf.red_books.size
    shelf.save!
    [size, Book.order(:id).map { |book| [book.title.to_s, book.color.to_s] }]
  end

  def self.scoped_block_inverse
    shelf = Shelf.new(code: 5)
    book = shelf.red_books.build { |made| made.title = "x" }
    [book.shelf.equal?(shelf), shelf.red_books.map { |one| one.title.to_s }]
  end

  def self.scoped_block_sees
    shelf = Shelf.new(code: 5)
    seen = []
    shelf.red_books.build(title: "a") { |book| seen << [book.color.to_s, book.title.to_s, shelf.red_books.size] }
    seen
  end

  def self.noted_block_new
    shelf = Shelf.new(code: 5)
    shelf.noted_books.build { |book| book.title = "x" }
    size = shelf.noted_books.size
    shelf.save!
    [shelf.noted, size, Book.order(:id).map { |book| [book.title.to_s, book.color.to_s] }]
  end

  def self.noted_block_saved
    shelf = Shelf.create!(code: 5)
    shelf.noted_books.build(title: "a") { |book| book.title = "x" }
    shelf.save!
    [shelf.noted, Book.order(:id).map { |book| [book.title.to_s, book.color.to_s] }]
  end

  def note_book(book)
    @noted = noted + [book.title.to_s]
  end

  def self.told_block_new
    shelf = Shelf.new(code: 5)
    shelf.told_books.build { |book| book.title = "x" }
    size = shelf.told_books.size
    shelf.save!
    [size, Book.order(:id).map { |book| [book.title.to_s, book.shelf_id == shelf.id] }]
  end

  def self.part_block_new
    shelf = Shelf.new(code: 5)
    shelf.books.where(color: "blue").build { |book| book.title = "x" }
    size = shelf.books.size
    shelf.save!
    [size, Book.order(:id).map { |book| [book.title.to_s, book.color.to_s, book.shelf_id == shelf.id] }]
  end

  # A new shelf with its code set, given a label saved before.
  def self.keyed_scoped_new
    shelf = Shelf.new(code: 99)
    shelf.a_labels << Label.create!(text: "a")
    shelf.a_labels.build
    before = shelf.a_labels.map { |one| one.text.to_s }
    [before, shelf.a_labels.destroy_all.size, shelf.save, Label.count]
  end
end
"##)
        .write("app/models/book.rb", r##"class Book < ApplicationRecord
  belongs_to :shelf, counter_cache: true, optional: true
  # The last one on the key, which counts nothing.
  belongs_to :same_shelf, class_name: "Shelf", foreign_key: :shelf_id, optional: true
end
"##)
        .write("app/models/label.rb", r##"class Label < ApplicationRecord
  belongs_to :shelf, foreign_key: :shelf_code, optional: true
end
"##)
        .write("app/models/tray.rb", r##"class Tray < ApplicationRecord
  has_many :slots
  has_many :goods, through: :slots

  def self.counted_through_delete
    tray = Tray.create!(name: "r")
    goods = ["a", "b"].map { |code| Good.create!(code: code) }
    goods.each { |good| Slot.create!(tray: tray, good: good) }
    tray = Tray.find(tray.id)
    before = tray.slots_count
    tray.goods.delete(goods.first)
    [before, Tray.find(tray.id).slots_count, Slot.count]
  end
end
"##)
        .write("app/models/slot.rb", r##"class Slot < ApplicationRecord
  belongs_to :tray, counter_cache: true
  belongs_to :same_tray, class_name: "Tray", foreign_key: :tray_id, optional: true
  belongs_to :good
end
"##)
        .write("app/models/good.rb", r##"class Good < ApplicationRecord
  has_many :slots
end
"##)
        .write("app/models/binder.rb", r##"class Binder < ApplicationRecord
  has_many :clips
  has_many :sheets, through: :clips

  def self.rows(binder)
    Clip.where(binder_id: binder.id).map { |row| row.sheet.name.to_s }.sort
  end

  def self.callback_after_rollback
    binder = Binder.create!(name: "n")
    sheets = ["drop", "b", "c"].map { |name| Sheet.create!(name: name) }
    Binder.transaction do
      binder.sheets << sheets
      raise ActiveRecord::Rollback
    end
    binder.save!
    [Binder.rows(binder), Clip.count]
  end

  def self.callback_on_pending
    binder = Binder.create!(name: "n")
    sheets = ["a", "b", "c"].map { |name| Sheet.create!(name: name) }
    Binder.transaction do
      binder.sheets << sheets
      raise ActiveRecord::Rollback
    end
    sheets.first.update!(name: "drop")
    binder.save!
    [Binder.rows(binder), Clip.count]
  end
end
"##)
        .write("app/models/sheet.rb", r##"class Sheet < ApplicationRecord
end
"##)
        .write("app/models/clip.rb", r##"class Clip < ApplicationRecord
  belongs_to :binder
  belongs_to :sheet
  after_create :drop_it

  def drop_it
    binder.sheets.delete(sheet) if sheet.name == "drop"
  end
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.clean
    [Tagging, NoteTag, Tag, Post, Note, Book, Label, Shelf, Slot, Good, Tray, Clip, Sheet, Binder].each(&:delete_all)
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "posts", force: :cascade do |t|
    t.string "title"
  end
  create_table "tags", force: :cascade do |t|
    t.string "name"
  end
  create_table "taggings", force: :cascade do |t|
    t.integer "post_id"
    t.integer "tag_id"
  end
  create_table "notes", force: :cascade do |t|
    t.string "title"
  end
  create_table "note_tags", force: :cascade do |t|
    t.integer "note_id"
    t.integer "tag_id"
  end
  create_table "shelves", force: :cascade do |t|
    t.integer "code"
    t.integer "books_count", default: 0, null: false
  end
  create_table "books", force: :cascade do |t|
    t.string "title"
    t.string "color"
    t.integer "shelf_id"
  end
  create_table "labels", force: :cascade do |t|
    t.string "text"
    t.integer "shelf_code"
  end
  create_table "trays", force: :cascade do |t|
    t.string "name"
    t.integer "slots_count", default: 0, null: false
  end
  create_table "goods", force: :cascade do |t|
    t.string "code"
  end
  create_table "slots", force: :cascade do |t|
    t.integer "tray_id"
    t.integer "good_id"
  end
  create_table "binders", force: :cascade do |t|
    t.string "name"
  end
  create_table "sheets", force: :cascade do |t|
    t.string "name"
  end
  create_table "clips", force: :cascade do |t|
    t.integer "binder_id"
    t.integer "sheet_id"
  end
end
"##)
}

pub fn passes(run: emit_and_run::Run) {
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

pub const WAITING: &str = r##"Probe.clean
got = Post.kept_reset
raise "a list kept in a name, read and then reset: #{got.inspect}" unless got == [1, 0, []]
Probe.clean
got = Post.kept_reset_unread
raise "a list kept in a name, reset: #{got.inspect}" unless got == [0, 0, true]
Probe.clean
got = Post.kept_reload
raise "a list kept in a name, reloaded: #{got.inspect}" unless got == [0, 0, true]
Probe.clean
got = Post.kept_other_reset
raise "a list kept in a name, reset through its owner: #{got.inspect}" unless got == [0, 0]
Probe.clean
got = Post.kept_other_build
raise "a list kept in a name, given a record through its owner: #{got.inspect}" unless got == [1, 1]
Probe.clean
got = Post.kept_part_build
raise "a list kept in a name, given a record through a part of it: #{got.inspect}" unless got == [1, 1]
Probe.clean
got = Post.kept_saved_one
raise "the record saved on its own: #{got.inspect}" unless got == [0, 0, []]
Probe.clean
got = Post.kept_saved_size
raise "the owner saved before the list is read: #{got.inspect}" unless got == [1, 1, ["a"]]
Probe.clean
got = Post.kept_twice_saved
raise "the owner saved twice: #{got.inspect}" unless got == [2, 2, 2, ["a", "b"]]
Probe.clean
got = Post.kept_loaded_saved
raise "the owner saved after the list is read: #{got.inspect}" unless got == [1, 1, 1]
puts "probe passed"
"##;

pub const FOUND: &str = r##"Probe.clean
got = Post.kept_find_by
raise "find_by beside a waiting record: #{got.inspect}" unless got == [true, 1]
Probe.clean
got = Post.kept_find_sole_by
raise "find_sole_by beside a waiting record: #{got.inspect}" unless got == ["b"]
Probe.clean
got = Post.kept_exists
raise "exists?, where, first and last beside a waiting record: #{got.inspect}" unless got == [false, false, 0, "a", "a"]
Probe.clean
got = Post.kept_take
raise "take beside a waiting record: #{got.inspect}" unless got == ["a", 1]
puts "probe passed"
"##;

pub const JOINED: &str = r##"Probe.clean
got = Note.id_create
raise "create!: #{got.inspect}" unless got == [2, 2]
Probe.clean
got = Note.id_build
raise "build: #{got.inspect}" unless got == [1, 1]
Probe.clean
got = Note.id_push
raise "<<: #{got.inspect}" unless got == [2, 2]
Probe.clean
got = Note.id_destroy_all
raise "destroy_all: #{got.inspect}" unless got == [2, 0]
Probe.clean
got = Note.id_delete_all
raise "delete_all: #{got.inspect}" unless got == [2, 0]
puts "probe passed"
"##;

pub const COUNTED: &str = r##"Probe.clean
got = Shelf.counted_delete_all
raise "delete_all: #{got.inspect}" unless got == [2, 0, 0]
Probe.clean
got = Shelf.counted_delete
raise "delete: #{got.inspect}" unless got == [1, 1]
Probe.clean
got = Tray.counted_through_delete
raise "delete, of a joined list: #{got.inspect}" unless got == [2, 1, 1]
puts "probe passed"
"##;

pub const KEYED: &str = r##"Probe.clean
got = Shelf.keyed_where_build
raise "on a part of the list: #{got.inspect}" unless got == [99, 99, 1]
Probe.clean
got = Shelf.keyed_new_owner
raise "on a part of a new owner's: #{got.inspect}" unless got == [99, 99, 1]
Probe.clean
got = Shelf.keyed_find_or_initialize
raise "find_or_initialize_by: #{got.inspect}" unless got == [99, 99, 1]
puts "probe passed"
"##;

pub const BLOCKS: &str = r##"Probe.clean
got = Post.block_built_new
raise "a new owner's joined list: #{got.inspect}" unless got == [1, ["x"], 1]
Probe.clean
got = Post.block_built_saved
raise "a saved owner's joined list: #{got.inspect}" unless got == [1, ["x"], 1]
Probe.clean
got = Post.block_built_given
raise "attributes and a block: #{got.inspect}" unless got == [["ax"], 1]
Probe.clean
got = Post.block_new
raise "new: #{got.inspect}" unless got == [["x"], 1]
Probe.clean
got = Post.part_block_joined
raise "a part of a new owner's joined list: #{got.inspect}" unless got == [1, ["ax"], 1]
Probe.clean
got = Post.part_block_joined_saved
raise "a part of a saved owner's joined list: #{got.inspect}" unless got == [1, ["ax"], 1]
Probe.clean
got = Shelf.scoped_block_new
raise "a new owner's scoped list: #{got.inspect}" unless got == [["x", "red", true]]
Probe.clean
got = Shelf.scoped_block_saved
raise "a saved owner's scoped list: #{got.inspect}" unless got == [true, [["x", "red", true]]]
Probe.clean
got = Shelf.scoped_block_size
raise "a scoped list, attributes and a block: #{got.inspect}" unless got == [1, [["ax", "red"]]]
Probe.clean
got = Shelf.scoped_block_inverse
raise "a scoped list, read: #{got.inspect}" unless got == [true, ["x"]]
Probe.clean
got = Shelf.scoped_block_sees
raise "what the block sees: #{got.inspect}" unless got == [["red", "a", 0]]
Probe.clean
got = Shelf.part_block_new
raise "a part of a new owner's list: #{got.inspect}" unless got == [1, [["x", "blue", true]]]
Probe.clean
got = Shelf.noted_block_new
raise "a new owner's scoped list with a before_add: #{got.inspect}" unless got == [["x"], 1, [["x", "red"]]]
Probe.clean
got = Shelf.noted_block_saved
raise "a saved owner's scoped list with a before_add: #{got.inspect}" unless got == [["x"], [["x", "red"]]]
puts "probe passed"
"##;

pub const PENDING: &str = r##"Probe.clean
got = Binder.callback_on_pending
raise "the first record is taken off: #{got.inspect}" unless got == [["b", "c"], 2]
Probe.clean
got = Binder.callback_after_rollback
raise "the record is taken off when its own row is written: #{got.inspect}" unless got == [["b", "c"], 2]
puts "probe passed"
"##;
