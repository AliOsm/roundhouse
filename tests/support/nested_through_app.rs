//! `accepts_nested_attributes_for` a has_many `through:` a join. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :readers, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/reader.rb", READER)
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  belongs_to :reader\n  belongs_to :book\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  has_many :loans\n  validates :title, presence: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/readers_controller.rb", "class ReadersController < ApplicationController\n  def index\n    render plain: \"readers\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/reader_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "readers" do |t|
    t.string "name"
  end

  create_table "loans" do |t|
    t.integer "reader_id"
    t.integer "book_id"
  end

  create_table "books" do |t|
    t.string "title"
    t.integer "pages"
  end
end
"##;

const READER: &str = r##"class Reader < ApplicationRecord
  has_many :loans
  has_many :books, -> { order(:id) }, through: :loans
  accepts_nested_attributes_for :books, allow_destroy: true, reject_if: :untouched?

  def untouched?(given)
    given[:title] == "skip"
  end

  def titles
    books.map { |book| book.title }
  end

  def unsaved_books
    books.select { |book| book.new_record? }.size
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ReaderTest < ActiveSupport::TestCase
  def rows
    Loan.order(:id).map { |loan| [loan.reader_id, loan.book_id] }
  end

  def reader_of(*titles)
    Reader.create!(name: "a", books_attributes: titles.map { |title| { title: title } })
  end

  def ids
    Book.order(:id).map { |book| book.id }
  end

  setup do
    Loan.delete_all
    Book.delete_all
    Reader.delete_all
  end

  test "a new reader's books are written with their rows" do
    reader = reader_of("x", "skip", "y")
    assert_equal %w[x y], reader.titles
    assert_equal %w[x y], Reader.find(reader.id).titles
    assert_equal ids.map { |id| [reader.id, id] }, rows
  end

  test "books given to a saved reader wait for its save" do
    reader = Reader.find(reader_of("x").id)
    reader.books_attributes = { "0" => { "title" => "y" } }
    assert_equal [%w[x y], 1, 1], [reader.titles, reader.unsaved_books, Book.count]
    reader.save!
    assert_equal [%w[x y], 0, 2], [reader.titles, reader.unsaved_books, rows.size]
    reader.save!
    assert_equal [2, 2], [Book.count, rows.size]
  end

  test "a book with an id is changed, and its row left alone" do
    reader = Reader.find(reader_of("x", "y").id)
    was = rows
    reader.update!(books_attributes: [{ id: ids.first, title: "x2", pages: 3 }, { id: ids.last.to_s, title: "skip" }])
    assert_equal %w[x2 y], Reader.find(reader.id).titles
    assert_equal [3, was], [Book.find(ids.first).pages, rows]
  end

  test "a book marked for destruction loses its row and stays" do
    reader = Reader.find(reader_of("x", "y").id)
    first, last = ids
    reader.update!(books_attributes: [{ id: first, _destroy: "1" }, { title: "z" }])
    assert_equal %w[y z], reader.titles
    assert_equal %w[y z], Reader.find(reader.id).titles
    assert_equal [%w[x y z], true], [Book.order(:id).map { |book| book.title }, rows.include?([reader.id, last])]
    reader.update!(books_attributes: [{ title: "w", _destroy: true }, { id: last, _destroy: "0", title: "y2" }])
    assert_equal [%w[y2 z], 3], [Reader.find(reader.id).titles, Book.count]
  end

  test "a new reader lets go of a book it was given" do
    first = Book.create!(title: "x")
    last = Book.create!(title: "y")
    reader = Reader.new(name: "a")
    reader.books = [first, last]
    reader.books_attributes = [{ id: first.id, _destroy: true }, { id: last.id, title: "y2" }]
    reader.save!
    assert_equal [%w[y2], %w[y2]], [reader.titles, Reader.find(reader.id).titles]
    assert_equal [[[reader.id, last.id]], 2], [rows, Book.count]
    alone = Reader.new(name: "b")
    alone.books = [first]
    alone.books_attributes = [{ id: first.id, _destroy: "1" }]
    alone.save!
    assert_equal [[], [], 1, 2], [alone.titles, Reader.find(alone.id).titles, rows.size, Book.count]
  end

  test "another reader keeps a book one lets go" do
    reader = Reader.find(reader_of("x").id)
    other = Reader.create!(name: "b")
    other.books << Book.find(ids.first)
    other.update!(books_attributes: [{ id: ids.first, _destroy: 1 }])
    assert_equal [%w[x], []], [Reader.find(reader.id).titles, Reader.find(other.id).titles]
  end

  test "a book that is not valid stops the save, by its own message" do
    reader = Reader.find(reader_of("x").id)
    assert_equal false, reader.update(name: "c", books_attributes: [{ title: "" }])
    assert_equal ["Books title can't be blank"], reader.errors.full_messages
    assert_equal ["a", 1, 1], [Reader.find(reader.id).name, Book.count, rows.size]
    again = Reader.find(reader.id)
    assert_equal false, again.update(books_attributes: [{ id: ids.first, title: "" }])
    assert_equal ["Books title can't be blank"], again.errors.full_messages
    fresh = Reader.new(name: "d", books_attributes: [{ title: "" }])
    assert_equal [false, ["Books title can't be blank"]], [fresh.save, fresh.errors.full_messages]
    assert_equal 1, Reader.count
  end

  test "an id the reader has not" do
    reader = reader_of("x")
    stray = Book.create!(title: "stray")
    error = assert_raises(ActiveRecord::RecordNotFound) { Reader.find(reader.id).update(books_attributes: [{ id: stray.id, title: "q" }]) }
    assert_equal "Couldn't find Book with ID=#{stray.id} for Reader with ID=#{reader.id}", error.message
    assert_equal "stray", Book.find(stray.id).title
  end
end
"##;
