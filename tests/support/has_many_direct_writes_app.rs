//! What a has_many of the target's own rows writes: records added under each
//! of Rails' names for it, taken off as the association's `dependent:` says,
//! started and saved with their owner, and keyed by `primary_key:`. The
//! values are ActiveRecord 8.1.4's, for the same models. The calls are in the
//! app's own methods, as in `has_many_list_writes.rs`; the lists the checks
//! handle are the Ruby target's proxy.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", r##"class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end
"##)
        .write("app/models/shelf.rb", r##"class Shelf < ApplicationRecord
  has_many :books
  has_many :discs, dependent: :destroy
  has_many :maps, dependent: :delete_all
  has_many :labels, primary_key: :code, foreign_key: :shelf_code
  has_many :notices, as: :about
  has_many :stamps, as: :about
  has_many :long_books, -> { where(pages: 9) }, class_name: "Book"
  has_many :spare_books, class_name: "Book", inverse_of: false
  has_many :red_notices, -> { where(color: "red") }, as: :about, class_name: "Notice"

  def shelve(one, other)
    !books.push(Book.new(title: one), Book.new(title: other)).nil?
  end

  def shelve_last(title)
    !books.append(Book.new(title: title)).nil?
  end

  def shelve_all(titles)
    !books.concat(titles.map { |title| Book.new(title: title) }).nil?
  end

  def stick(form, title)
    case form
    when "<<" then labels << Label.new(title: title)
    when "push" then labels.push(Label.new(title: title))
    when "create!" then labels.create!(title: title)
    else labels.build(title: title)
    end
    label_titles
  end

  def announce(title)
    notices.push(Notice.new(title: title))
    notices.map(&:title)
  end

  def drop_book(title)
    books.delete(Book.find_by!(title: title)).map(&:title)
  end

  def drop_disc(title)
    discs.delete(Disc.find_by!(title: title)).map(&:title)
  end

  def drop_map(title)
    maps.delete(Map.find_by!(title: title)).map(&:title)
  end

  def drop_label(title)
    labels.delete(Label.find_by!(title: title)).map(&:title)
  end

  def drop_notice(title)
    notices.delete(Notice.find_by!(title: title)).map(&:title)
  end

  def destroy_map(title)
    maps.destroy(Map.find_by!(title: title)).map(&:title)
  end

  def destroy_discs
    discs.build(title: "c")
    discs.destroy_all.map(&:title)
  end

  def delete_books
    books.delete_all
  end

  def delete_discs
    discs.delete_all
  end

  def delete_maps
    maps.delete_all
  end

  def clear_labels
    labels.clear
    label_titles
  end

  def relabel(title)
    self.labels = [Label.new(title: title)]
    label_titles
  end

  # Labels already saved.
  def adopt(how, *titles)
    given = titles.map { |title| Label.create!(title: title) }
    if how == "="
      self.labels = given
    else
      given.each { |label| labels << label }
    end
    [label_titles, label_counts]
  end

  def clear_notices
    notices.clear
    notices.map(&:title)
  end

  def start(form, title)
    case form
    when "build" then books.build(title: title)
    when "where" then books.where(pages: 9).build(title: title)
    when "find" then books.find_or_initialize_by(title: title)
    else books.where(title: title).first_or_initialize
    end
  end

  def start_long(title)
    long_books.build(title: title)
  end

  def stamp(title)
    stamps.build(title: title)
  end

  # Made on this shelf's lists, given what would make each another's.
  def claim(form, other)
    case form
    when "build" then long_books.build(title: form, shelf_id: other.id)
    when "owner" then long_books.build(title: form, shelf: other)
    when "block" then long_books.build(shelf_id: other.id) { |book| book.title = form }
    when "where" then long_books.where(title: "w").build(title: form, shelf_id: other.id)
    when "find" then long_books.find_or_initialize_by(title: form, shelf_id: other.id)
    when "spare" then spare_books.find_or_initialize_by(title: form, shelf_id: other.id)
    when "create!" then long_books.create!(title: form, shelf_id: other.id)
    else long_books.create_or_find_by!(title: form, shelf_id: other.id)
    end
  end

  def claim_notice(form, other)
    case form
    when "build" then red_notices.build(title: form, about: other)
    when "block" then red_notices.build(about_type: "Library", about_id: other.id) { |notice| notice.title = form }
    when "find" then red_notices.find_or_initialize_by(title: form, about_type: "Library")
    else red_notices.create_or_find_by!(title: form, about_type: "Library", about_id: other.id)
    end
  end

  def keep_long(book)
    !(long_books << book).nil?
  end

  def keep_red(notice)
    !(red_notices << notice).nil?
  end

  def make_long(title)
    books.where(pages: 9).create!(title: title)
  end

  def find_or_make(title)
    books.find_or_create_by!(title: title)
  end

  def find_or_make_long(title)
    long_books.find_or_create_by!(title: title) { |book| book.title = "#{book.title}, long" }
  end

  def make(title)
    books.create(title: title)
  end

  def make_with_a_block(title)
    books.create! { |book| book.title = title }
  end

  def titles
    books.map(&:title)
  end

  def reread
    books.reload
    titles
  end

  def keep(book)
    !(books << book).nil?
  end

  # A list of its own, which is not the shelf's.
  def books_apart(form)
    case form
    when "Array" then Array(books)
    when "wrap" then Array.wrap(books)
    else Array.wrap(form == "either" ? books : discs)
    end
  end

  def book_errors
    errors[:books]
  end

  def sorted_titles
    books.order(:title).map(&:title)
  end

  def how_many
    books.size
  end

  def label_titles
    labels.map(&:title)
  end

  def label_ends
    [labels.first&.title, labels.last&.title]
  end

  def label_counts
    [labels.size, labels.length, labels.empty?, labels.any?]
  end

  def destroy_labels
    labels.destroy_all.size
  end

  def destroy_books
    books.destroy_all.map(&:title)
  end
end
"##)
        .write("app/models/library.rb", r##"class Library < ApplicationRecord
  has_many :shelves
  has_many :books, through: :shelves
end
"##)
        .write("app/models/book.rb", r##"class Book < ApplicationRecord
  belongs_to :shelf, counter_cache: true, optional: true
  validates :title, presence: true
  after_destroy :say_goodbye

  def say_goodbye
    Farewell.create!(label: "book")
  end
end
"##)
        .write("app/models/disc.rb", r##"class Disc < ApplicationRecord
  belongs_to :shelf
  validates :title, presence: true
  after_destroy :say_goodbye

  def say_goodbye
    Farewell.create!(label: "disc")
  end
end
"##)
        .write("app/models/map.rb", r##"class Map < ApplicationRecord
  belongs_to :shelf, counter_cache: true
  after_destroy :say_goodbye

  def say_goodbye
    Farewell.create!(label: "map")
  end
end
"##)
        .write("app/models/label.rb", r##"class Label < ApplicationRecord
  belongs_to :shelf, primary_key: :code, foreign_key: :shelf_code, optional: true
  validates :title, presence: true
end
"##)
        .write("app/models/notice.rb", r##"class Notice < ApplicationRecord
  belongs_to :about, polymorphic: true, optional: true
end
"##)
        .write("app/models/stamp.rb", r##"class Stamp < ApplicationRecord
  belongs_to :about, polymorphic: true
end
"##)
        .write("app/models/farewell.rb", r##"class Farewell < ApplicationRecord
end
"##)
        .write("app/models/probe.rb", r##"module Probe
  def self.clean
    [Book, Disc, Map, Label, Notice, Stamp, Shelf, Library, Farewell].each(&:delete_all)
  end

  # A shelf with one of each for every title.
  def self.shelf(*titles)
    shelf = Shelf.create!(code: "s")
    titles.each do |title|
      Book.create!(shelf: shelf, title: title)
      Disc.create!(shelf: shelf, title: title)
      Map.create!(shelf: shelf, title: title)
      Label.create!(shelf: shelf, title: title)
      Notice.create!(about: shelf, title: title)
    end
    Shelf.find(shelf.id)
  end

  # The rows of each table, with a star while they have an owner.
  def self.books
    Book.order(:id).map { |row| row.shelf_id.nil? ? row.title : "#{row.title}*" }
  end

  def self.discs
    Disc.order(:id).map { |row| row.shelf_id.nil? ? row.title : "#{row.title}*" }
  end

  def self.maps
    Map.order(:id).map { |row| row.shelf_id.nil? ? row.title : "#{row.title}*" }
  end

  def self.labels
    Label.order(:id).map { |row| row.shelf_code.nil? ? row.title : "#{row.title}*" }
  end

  def self.notices
    Notice.order(:id).map { |row| row.about_id.nil? && row.about_type.nil? ? row.title : "#{row.title}*" }
  end

  # How many books and maps the shelf's row says it has.
  def self.counted(shelf)
    row = Shelf.find(shelf.id)
    [row.books_count, row.maps_count]
  end
end
"##)
        .write("db/schema.rb", r##"ActiveRecord::Schema.define do
  create_table "libraries", force: :cascade do |t|
    t.string "name"
  end
  create_table "shelves", force: :cascade do |t|
    t.integer "library_id"
    t.string "code"
    t.integer "books_count", default: 0, null: false
    t.integer "maps_count", default: 0, null: false
  end
  create_table "books", force: :cascade do |t|
    t.integer "shelf_id"
    t.string "title"
    t.integer "pages"
  end
  create_table "discs", force: :cascade do |t|
    t.integer "shelf_id"
    t.string "title"
  end
  create_table "maps", force: :cascade do |t|
    t.integer "shelf_id"
    t.string "title"
  end
  create_table "labels", force: :cascade do |t|
    t.string "shelf_code"
    t.string "title"
  end
  create_table "notices", force: :cascade do |t|
    t.string "about_type"
    t.integer "about_id"
    t.string "title"
    t.string "color"
  end
  create_table "stamps", force: :cascade do |t|
    t.string "about_type"
    t.integer "about_id"
    t.string "title"
  end
  create_table "farewells", force: :cascade do |t|
    t.string "label"
  end
end
"##)
}

pub fn passes(run: emit_and_run::Run) {
    run.assert_passes();
    assert!(run.stdout.contains("probe passed"), "{}", run.stdout);
}

pub const PUSHED: &str = r##"Probe.clean
shelf = Shelf.create!(code: "s")
got = [shelf.shelve("a", "b"), shelf.shelve_last("c"), shelf.shelve_all(["d", "e"]), shelf.titles, Probe.books, Probe.counted(shelf)]
raise "push, append, concat: #{got.inspect}" unless got == [true, true, true, %w[a b c d e], %w[a* b* c* d* e*], [5, 0]]
got = [shelf.shelve("f", ""), Probe.books.length, shelf.titles.length, shelf.how_many, shelf.save, shelf.book_errors]
raise "one of two not valid: #{got.inspect}" unless got == [false, 5, 7, 7, false, ["is invalid"]]
shelf = Shelf.new(code: "new")
got = [shelf.shelve("x", "y"), shelf.titles, Book.count]
raise "a new shelf's, before its save: #{got.inspect}" unless got == [true, %w[x y], 5]
shelf.save!
got = [shelf.titles, Book.count, Probe.counted(shelf)]
raise "a new shelf's, after its save: #{got.inspect}" unless got == [%w[x y], 7, [2, 0]]
got = [shelf.announce("n"), Probe.notices, Notice.find_by!(title: "n").about_type]
raise "a polymorphic list: #{got.inspect}" unless got == [%w[n], %w[n*], "Shelf"]
puts "probe passed"
"##;

pub const TAKEN: &str = r##"Probe.clean
shelf = Probe.shelf("a", "b")
got = [shelf.drop_book("a"), Probe.books, Probe.counted(shelf), shelf.books_count, shelf.titles, Farewell.count]
raise "a book: #{got.inspect}" unless got == [%w[a], %w[a b*], [1, 2], 1, %w[b], 0]
got = [shelf.drop_disc("a"), Probe.discs, Farewell.count]
raise "a disc, dependent: :destroy: #{got.inspect}" unless got == [%w[a], %w[b*], 1]
got = [shelf.drop_map("a"), Probe.maps, Probe.counted(shelf), Farewell.count]
raise "a map, dependent: :delete_all: #{got.inspect}" unless got == [%w[a], %w[b*], [1, 1], 1]
got = [shelf.destroy_map("b"), Probe.maps, Probe.counted(shelf), Farewell.count]
raise "a map, destroyed: #{got.inspect}" unless got == [%w[b], [], [1, 0], 2]
got = [shelf.drop_label("a"), Probe.labels, shelf.label_titles]
raise "a label, by its shelf's code: #{got.inspect}" unless got == [%w[a], %w[a b*], %w[b]]
got = [shelf.drop_notice("a"), Probe.notices]
raise "a notice, polymorphic: #{got.inspect}" unless got == [%w[a], %w[a b*]]
other = Shelf.create!(code: "o")
got = [other.drop_book("b"), Probe.books, Probe.counted(shelf), Probe.counted(other)]
raise "another shelf's book: #{got.inspect}" unless got == [%w[b], %w[a b*], [1, 0], [0, 0]]
Probe.clean
shelf = Probe.shelf("a", "b")
got = [shelf.delete_books, shelf.delete_discs, shelf.delete_maps, Probe.books, Probe.discs, Probe.maps, Probe.counted(shelf), shelf.titles, Farewell.count]
raise "delete_all: #{got.inspect}" unless got == [2, 2, 2, %w[a b], [], [], [0, 0], [], 0]
got = [shelf.clear_labels, Probe.labels, shelf.clear_notices, Probe.notices]
raise "clear: #{got.inspect}" unless got == [[], %w[a b], [], %w[a b]]
shelf = Shelf.new(code: "new")
got = [shelf.stick("build", "x"), shelf.clear_labels]
shelf.save!
got += [shelf.label_titles, Label.where(title: "x").count]
raise "a new shelf's: #{got.inspect}" unless got == [%w[x], [], [], 0]
puts "probe passed"
"##;

pub const STARTED: &str = r##"Probe.clean
FORMS = ["build", "where", "find", "first"]
got = FORMS.map do |form|
  shelf = Shelf.create!(code: form)
  book = shelf.start(form, form)
  before = [book.new_record?, shelf.titles, shelf.how_many, Book.count]
  shelf.save!
  after = [book.new_record?, shelf.titles, Probe.books]
  Probe.clean
  before + after
end
want = FORMS.map { |form| [true, [form], 1, 0, false, [form], ["#{form}*"]] }
raise "a saved shelf's: #{got.inspect}" unless got == want
got = FORMS.map do |form|
  shelf = Shelf.new(code: form)
  book = shelf.start(form, form)
  before = [book.new_record?, shelf.titles, shelf.how_many, Book.count]
  shelf.save!
  after = [book.new_record?, shelf.titles, Probe.books]
  Probe.clean
  before + after
end
raise "a new shelf's: #{got.inspect}" unless got == want
Probe.shelf("b")
shelf = Shelf.includes(:books).first
shelf.start("build", "a")
got = [shelf.titles, shelf.how_many, shelf.sorted_titles, Book.count]
raise "a list read before: #{got.inspect}" unless got == [%w[b a], 2, %w[b], 1]
shelf.save!
got = [shelf.titles, shelf.how_many, shelf.sorted_titles, Book.count]
raise "that list, after the save: #{got.inspect}" unless got == [%w[b a], 2, %w[a b], 2]
shelf = Shelf.create!(code: "t")
got = [shelf.make("").new_record?, shelf.titles, shelf.save, shelf.book_errors]
raise "one that create did not save: #{got.inspect}" unless got == [true, [""], false, ["is invalid"]]
Probe.clean
shelf = Shelf.new(id: 50, code: "given")
book = shelf.start("build", "x")
got = [book.save, Shelf.count, Book.where(shelf_id: 50).count]
raise "a new shelf given an id, saved with its book: #{got.inspect}" unless got == [true, 1, 1]
Probe.clean
shelf = Probe.shelf("a")
shelf.start("build", "b")
got = [shelf.titles, shelf.reread, shelf.save, Probe.books]
raise "read again: #{got.inspect}" unless got == [%w[a b], %w[a], true, %w[a*]]
shelf = Shelf.new(code: "n")
shelf.keep(Book.find_by!(title: "a"))
got = [shelf.destroy_books, Book.count]
raise "a saved book of a new shelf, destroyed: #{got.inspect}" unless got == [%w[a], 0]
book = Book.create!(title: "gone")
book.destroy
got = [shelf.keep(book), shelf.save, Book.count]
raise "a destroyed book on a new shelf: #{got.inspect}" unless got == [true, true, 0]
puts "probe passed"
"##;

pub const KEYED: &str = r##"Probe.clean
Shelf.create!(code: "first")
shelf = Shelf.create!(code: "s")
got = ["<<", "push", "create!", "build"].map { |form| shelf.stick(form, form) }
raise "a saved shelf's: #{got.inspect}" unless got.last == ["<<", "push", "create!", "build"]
got = [Label.count, shelf.save, Label.order(:id).map(&:shelf_code)]
raise "a saved shelf's rows: #{got.inspect}" unless got == [3, true, ["s"] * 4]
shelf = Shelf.new(code: "new")
got = ["<<", "push", "build"].map { |form| shelf.stick(form, form) }
raise "a new shelf's: #{got.inspect}" unless got.last == ["<<", "push", "build"]
got = [Label.count, shelf.save, Label.order(:id).map(&:shelf_code).last(3)]
raise "a new shelf's rows: #{got.inspect}" unless got == [4, true, ["new"] * 3]
# A new shelf whose code has labels already has them, and they leave it.
shelf = Shelf.new(code: "s")
got = [shelf.label_titles.length, shelf.clear_labels, Label.order(:id).map(&:shelf_code)]
raise "a new shelf's, cleared: #{got.inspect}" unless got == [4, [], [nil] * 4 + ["new"] * 3]
shelf = Shelf.new(code: "new")
got = [shelf.relabel("other"), Label.order(:id).map(&:shelf_code)]
raise "a new shelf's, replaced: #{got.inspect}" unless got == [["other"], [nil] * 7]
Probe.clean
got = ["<<", "="].map do |how|
  shelf = Shelf.new(code: how)
  [shelf.adopt(how, "a", "b"), shelf.save, Label.where(shelf_code: how).map(&:title)]
end
raise "a new shelf's, saved before: #{got.inspect}" unless got == [[[%w[a b], [2, 2, false, true]], true, %w[a b]]] * 2
shelf = Shelf.new(code: "gone")
got = [shelf.adopt("<<", "c").first, shelf.destroy_labels, shelf.save, Label.where(title: "c").count]
raise "a new shelf's, saved before and destroyed: #{got.inspect}" unless got == [["c"], 1, true, 0]
puts "probe passed"
"##;

/// `app` with a list whose rows `delete_all` deletes, keyed by a column that a saved shelf may not have.
pub fn tabbed_app() -> emit_and_run::Overlay {
    app().edit(
        "app/models/shelf.rb",
        "  has_many :notices, as: :about\n",
        r##"  has_many :notices, as: :about
  has_many :tabs, class_name: "Label", primary_key: :code, foreign_key: :shelf_code, dependent: :delete_all

  def drop_tabs
    tabs.delete_all
  end

  def clear_tabs
    tabs.clear
    tabs.map(&:title)
  end
"##,
    )
}

/// Not Rails' answer for the shelf with no code: its list reads none of the labels that are nobody's, and here takes none.
pub const UNKEYED: &str = r##"Probe.clean
Label.create!(title: "loose")
shelf = Shelf.create!
got = [shelf.tabs.size, shelf.drop_tabs, shelf.clear_tabs, Label.count]
raise "a shelf with no code: #{got.inspect}" unless got == [0, 0, [], 1]
shelf = Shelf.create!(code: "s")
Label.create!(title: "mine", shelf_code: "s")
got = [shelf.drop_tabs, Label.order(:id).map(&:title)]
raise "a shelf with one: #{got.inspect}" unless got == [1, ["loose"]]
puts "probe passed"
"##;

pub const BEGUN: &str = r##"Probe.clean
# A record started on a new shelf's list saves the shelf first, by its own save.
got = ["build", "where", "find", "first"].map do |form|
  shelf = Shelf.new(code: form)
  saved = shelf.start(form, form).save
  answer = [saved, shelf.persisted?, Book.find_by!(title: form).shelf_id == shelf.id]
  Probe.clean
  answer
end
raise "saved before its new shelf: #{got.inspect}" unless got == [[true, true, true]] * 4
shelf = Shelf.new(code: "p")
stamp = shelf.stamp("a")
got = [shelf.save, stamp.persisted?, Stamp.find_by!(title: "a").about_id == shelf.id]
raise "a stamp a new shelf holds: #{got.inspect}" unless got == [true, true, true]
shelf = Shelf.new(code: "q")
got = [shelf.stamp("b").save, shelf.persisted?, Stamp.find_by!(title: "b").about_id == shelf.id]
raise "a stamp saved before its new shelf: #{got.inspect}" unless got == [true, true, true]
shelf = Shelf.new(code: "l")
got = [shelf.start_long("x").pages, shelf.save, Book.find_by!(title: "x").pages, shelf.long_books.map(&:title)]
raise "a scoped list's, on a new shelf: #{got.inspect}" unless got == [9, true, 9, ["x"]]
Probe.clean
Probe.shelf("a")
shelf = Shelf.includes(:books).first
got = [shelf.make_long("n").pages, shelf.titles, shelf.how_many]
raise "created on a part of a list read before: #{got.inspect}" unless got == [9, %w[a n], 2]
got = [shelf.find_or_make("a").title, shelf.find_or_make("m").title, shelf.titles, Book.count]
raise "found or created: #{got.inspect}" unless got == ["a", "m", %w[a n m], 3]
made = shelf.find_or_make_long("o")
got = [shelf.find_or_make_long("n").title, made.title, made.pages, Book.count]
raise "found or created on a scoped list: #{got.inspect}" unless got == ["n", "o, long", 9, 4]
begin
  Shelf.new(code: "z").find_or_make("k")
  raise "found or created for a new shelf"
rescue ActiveRecord::RecordNotSaved => e
  raise e.message unless e.message == "You cannot call create unless the parent is saved"
end
Probe.clean
# A new shelf with a code has the labels of that code.
Label.create!(shelf_code: "s", title: "a")
Label.create!(shelf_code: "s", title: "b")
Label.create!(shelf_code: nil, title: "c")
shelf = Shelf.new(code: "s")
got = [shelf.label_ends, shelf.label_counts]
raise "a new shelf's labels, by its code: #{got.inspect}" unless got == [["a", "b"], [2, 2, false, true]]
shelf.stick("build", "d")
got = [shelf.label_ends, shelf.label_counts, shelf.label_titles]
raise "with one it holds: #{got.inspect}" unless got == [["a", "d"], [3, 3, false, true], %w[a b d]]
got = [shelf.destroy_labels, Label.order(:id).map(&:title), shelf.label_titles]
raise "destroyed: #{got.inspect}" unless got == [3, ["c"], []]
shelf = Probe.shelf("a")
shelf.start("build", "b")
got = [shelf.destroy_discs, Farewell.count, shelf.destroy_books, Farewell.count, shelf.titles, shelf.save, Book.count]
raise "destroyed with one never saved: #{got.inspect}" unless got == [%w[a c], 1, %w[a b], 2, [], true, 0]
shelf = Shelf.new
got = [shelf.label_ends, shelf.label_counts, shelf.label_titles]
raise "a new shelf with no code: #{got.inspect}" unless got == [[nil, nil], [0, 0, true, false], []]
puts "probe passed"
"##;

/// Whose a record is, when what it is given names another shelf.
/// The ways to make a record that the checks below ask: `EVERY_WAY` or `NATIVE_WAYS` goes before them. On Spinel a list with a
/// scope is read as a relation that has no owner, so what is made on that relation keeps the key it is given.
pub const EVERY_WAY: &str = r##"MADE = ["build", "owner", "block", "where", "find", "spare"]
CREATED = ["create!", "create_or_find_by!"]
TOLD = ["build", "block", "find"]
TOLD_CREATED = ["create_or_find_by!"]
"##;

pub const NATIVE_WAYS: &str = r##"MADE = ["build", "owner", "block", "spare"]
CREATED = []
TOLD = ["build", "block"]
TOLD_CREATED = []
"##;

pub const OWNED: &str = r##"Probe.clean
other = Shelf.create!(code: "o")
shelf = Shelf.create!(code: "s")
got = (MADE + CREATED).map do |form|
  book = shelf.claim(form, other)
  mine = book.shelf_id == shelf.id
  [mine, book.save, Book.find_by!(title: form).shelf_id == shelf.id]
end
raise "a saved shelf's books: #{got.inspect}" unless got == [[true, true, true]] * (MADE + CREATED).size
got = (TOLD + TOLD_CREATED).map do |form|
  notice = shelf.claim_notice(form, other)
  mine = [notice.about_id == shelf.id, notice.about_type]
  mine + [notice.save, Notice.find_by!(title: form).about_type, Notice.find_by!(title: form).about_id == shelf.id]
end
raise "a saved shelf's notices: #{got.inspect}" unless got == [[true, "Shelf", true, "Shelf", true]] * (TOLD + TOLD_CREATED).size
Probe.clean
other = Shelf.create!(code: "o")
got = MADE.map do |form|
  shelf = Shelf.new(code: form)
  shelf.claim(form, other)
  [shelf.save, Book.find_by!(title: form).shelf_id == shelf.id]
end
raise "a new shelf's books, saved with it: #{got.inspect}" unless got == [[true, true]] * MADE.size
got = TOLD.map do |form|
  shelf = Shelf.new(code: form)
  shelf.claim_notice(form, other)
  [shelf.save, Notice.find_by!(title: form).about_type, Notice.find_by!(title: form).about_id == shelf.id]
end
raise "a new shelf's notices, saved with it: #{got.inspect}" unless got == [[true, "Shelf", true]] * TOLD.size
shelf = Shelf.new(code: "p")
got = [shelf.keep_red(Notice.new(title: "pushed", about_type: "Library")), shelf.save, Notice.find_by!(title: "pushed").about_type]
raise "one pushed onto a new shelf: #{got.inspect}" unless got == [true, true, "Shelf"]
Probe.clean
other = Shelf.create!(code: "o")
# The record has its new shelf, and its own save saves that one too. Not where the list has no inverse: the shelf stays new.
got = MADE.map do |form|
  shelf = Shelf.new(code: form)
  book = shelf.claim(form, other)
  [book.shelf_id.nil?, book.save, shelf.new_record?, Book.find_by!(title: form).shelf_id.nil?]
end
raise "saved before their new shelf: #{got.inspect}" unless got == [[true, true, false, false]] * (MADE.size - 1) + [[true, true, true, true]]
shelf = Shelf.new(code: "p")
book = Book.new(title: "pushed")
got = [shelf.keep_long(book), book.save, shelf.new_record?]
raise "one pushed, saved before its new shelf: #{got.inspect}" unless got == [true, true, false]
puts "probe passed"
"##;

/// `app` with the defaults of Rails 6.1, where a list with a scope has no inverse.
pub fn older_app() -> emit_and_run::Overlay {
    app().write("config/application.rb", r##"module Shelves
  class Application < Rails::Application
    config.load_defaults 6.1
  end
end
"##)
}

pub const OLDER: &str = r##"Probe.clean
other = Shelf.create!(code: "o")
got = MADE.map do |form|
  shelf = Shelf.new(code: form)
  book = shelf.claim(form, other)
  [book.shelf_id.nil?, book.save, shelf.new_record?, Book.find_by!(title: form).shelf_id.nil?]
end
raise "saved before their new shelf: #{got.inspect}" unless got == [[true, true, true, true]] * MADE.size
shelf = Shelf.new(code: "p")
book = Book.new(title: "pushed")
got = [shelf.keep_long(book), book.save, shelf.new_record?]
raise "one pushed, saved before its new shelf: #{got.inspect}" unless got == [true, true, true]
puts "probe passed"
"##;

/// `app` with a shelf that starts nothing on its lists: it only creates there.
pub fn creating_app() -> emit_and_run::Overlay {
    app().write("app/models/shelf.rb", r##"class Shelf < ApplicationRecord
  has_many :books
  has_many :long_books, -> { where(pages: 9) }, class_name: "Book"
  has_many :red_notices, -> { where(color: "red") }, as: :about, class_name: "Notice"

  def claim(title, other)
    books.create_or_find_by!(title: title, shelf_id: other.id)
  end

  def claim_long(title, other)
    long_books.create_or_find_by!(title: title, shelf_id: other.id)
  end

  def claim_notice(title, other)
    red_notices.create_or_find_by!(title: title, about_type: "Library", about_id: other.id)
  end
end
"##)
}

pub const CREATED: &str = r##"Probe.clean
other = Shelf.create!(code: "o")
shelf = Shelf.create!(code: "s")
book = shelf.claim("a", other)
got = [book.shelf_id == shelf.id, Book.find_by!(title: "a").shelf_id == shelf.id]
raise "a book: #{got.inspect}" unless got == [true, true]
puts "probe passed"
"##;

pub const CREATED_ON_A_SCOPE: &str = r##"Probe.clean
other = Shelf.create!(code: "o")
shelf = Shelf.create!(code: "s")
book = shelf.claim_long("a", other)
got = [book.shelf_id == shelf.id, Book.find_by!(title: "a").shelf_id == shelf.id, book.pages]
raise "a book: #{got.inspect}" unless got == [true, true, 9]
notice = shelf.claim_notice("b", other)
got = [notice.about_id == shelf.id, notice.about_type, Notice.find_by!(title: "b").about_type]
raise "a notice: #{got.inspect}" unless got == [true, "Shelf", "Shelf"]
puts "probe passed"
"##;
