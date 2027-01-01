//! The scopes a through association reads its rows by: its own, its source's and its hop's, in the reader, a preload
//! and a join. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write("app/models/library.rb", LIBRARY)
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/book.rb", BOOK)
        .write("app/models/loan.rb", LOAN)
        .write("app/models/reader.rb", READER)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\nend\n",
        )
        .write("test/models/library_test.rb", TEST)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "libraries", force: :cascade do |t|
    t.string "name"
  end
  create_table "shelves", force: :cascade do |t|
    t.integer "library_id"
  end
  create_table "books", force: :cascade do |t|
    t.integer "shelf_id"
    t.string "title"
    t.integer "rank"
    t.boolean "lost", default: false
  end
  create_table "loans", force: :cascade do |t|
    t.integer "book_id"
    t.integer "reader_id"
    t.boolean "open", default: true
    t.integer "days"
  end
  create_table "readers", force: :cascade do |t|
    t.string "name"
    t.boolean "active", default: true
  end
end
"##;

const LIBRARY: &str = r##"class Library < ApplicationRecord
  has_many :shelves
  has_many :books, through: :shelves
  has_many :titled_books, -> { order(:title) }, through: :shelves, source: :books
  has_many :short_readers, through: :shelves
end
"##;

const SHELF: &str = r##"class Shelf < ApplicationRecord
  belongs_to :library
  has_many :books, -> { where(lost: false).order(:rank) }
  has_many :all_books, class_name: "Book"
  has_many :short_readers, -> { where.not(name: "Bob") }, through: :all_books, source: :seen_readers
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
  belongs_to :shelf, optional: true
  has_many :loans, -> { running.order(days: :desc) }
  has_many :readers, through: :loans
  has_many :ann_readers, -> { where(name: "Ann") }, through: :loans, source: :reader
  has_many :odd_readers, -> { where(name: "a INNER JOIN b") }, through: :loans, source: :reader
  has_many :all_loans, class_name: "Loan"
  has_many :seen_readers, through: :all_loans, source: :reader
  has_many :all_readers, through: :all_loans, source: :any_reader
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  belongs_to :book
  belongs_to :reader, -> { where(active: true) }, optional: true
  belongs_to :any_reader, class_name: "Reader", foreign_key: :reader_id
  has_one :shelf, through: :book
  scope :running, -> { where(open: true) }
end
"##;

const READER: &str = r##"class Reader < ApplicationRecord
end
"##;

const TEST: &str = r##"require "test_helper"

class LibraryTest < ActiveSupport::TestCase
  def stock
    library = Library.create!(name: "north")
    shelf = Shelf.create!(library: library)
    other = Shelf.create!(library: library)
    @first = Book.create!(shelf_id: shelf.id, title: "Zen", rank: 1)
    @second = Book.create!(shelf_id: other.id, title: "Ada", rank: 2)
    Book.create!(shelf_id: shelf.id, title: "Gone", rank: 0, lost: true)
    ann = Reader.create!(name: "Ann")
    bob = Reader.create!(name: "Bob")
    cat = Reader.create!(name: "Cat", active: false)
    Loan.create!(book: @first, reader_id: ann.id, days: 3)
    Loan.create!(book: @first, reader_id: cat.id, days: 9)
    Loan.create!(book: @second, reader_id: bob.id, days: 5)
    Loan.create!(book: @second, reader_id: ann.id, days: 1, open: false)
    library
  end

  test "the source's conditions and order are the through's" do
    library = stock
    assert_equal ["Zen", "Ada"], library.books.map(&:title)
    assert_equal ["Ada", "Zen"], library.titled_books.map(&:title)
    assert_equal 2, library.books.count
    assert_equal ["Ada"], library.books.where(rank: 2).map(&:title)
  end

  test "a hop with a named scope and an order" do
    stock
    assert_equal ["Ada", "Zen", "Zen"], Book.joins(:loans).order(:title).map(&:title)
    assert_equal [9, 3], @first.loans.map(&:days)
  end

  test "a scope two sources back" do
    library = stock
    assert_equal ["Ann", "Ann"], library.short_readers.map(&:name)
    assert_equal ["Ann"], Shelf.first.short_readers.map(&:name)
  end

  test "a belongs_to source" do
    stock
    assert_equal ["Ann"], @first.readers.map(&:name)
    assert_equal ["Bob"], @second.readers.map(&:name)
    assert_equal ["Ann", "Bob"], @second.all_readers.map(&:name).sort
  end

  test "a preload" do
    stock
    library = Library.includes(:books).first
    assert_equal ["Zen", "Ada"], library.books.map(&:title)
    assert_equal [["Ada", ["Bob"]], ["Gone", []], ["Zen", ["Ann"]]], Book.includes(:readers).order(:title).map { |b| [b.title, b.readers.map(&:name)] }
  end

  test "a join keeps the rows every scope keeps" do
    stock
    assert_equal ["Ada", "Zen"], Book.joins(:readers).order(:title).map(&:title)
    assert_equal ["Zen"], Book.joins(:ann_readers).map(&:title)
    assert_equal ["Ada", "Ada", "Zen", "Zen"], Book.joins(:all_readers).order(:title).map(&:title)
  end

  test "an outer join keeps the rows without a match" do
    stock
    assert_equal ["Ada", "Gone", "Zen", "Zen"], Book.left_outer_joins(:readers).order(:title).map(&:title)
    assert_equal ["Gone"], Book.left_joins(:all_readers).where(readers: { id: nil }).map(&:title)
    assert_equal 0, Book.left_joins(:odd_readers).where.not(readers: { id: nil }).count
    @first.all_loans.first.reader.update!(name: "a INNER JOIN b")
    assert_equal 1, Book.left_joins(:odd_readers).where.not(readers: { id: nil }).count
  end
end
"##;
