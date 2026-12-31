//! `find` by a list, asked of the model itself. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: [:index, :show]\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\n  has_many :books\nend\n")
        .write("app/models/book.rb", BOOK)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", CONTROLLER)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/books_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "name"
  end

  create_table "books" do |t|
    t.string "title"
    t.integer "shelf_id"
    t.integer "place"
    t.integer "size"
  end
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
  belongs_to :shelf, optional: true

  def self.titles(ids)
    find(ids).map(&:title)
  end

  def self.titles_or_none(ids)
    Book.find(ids&.map { |id| id }).map(&:title)
  end
end
"##;

const CONTROLLER: &str = r##"class BooksController < ApplicationController
  def index
    placed = []
    Shelf.find(params[:shelf]).books.find(sent_ids).each do |book|
      book.place = sent_ids.find_index(book.id.to_s) + 1
      placed << "#{book.title}#{book.place}"
    end
    Book.find(sent_ids).each { |book| placed << book.title }
    picked = Book.find(params[:picked]&.keys)
    picked&.each { |book| placed << book.title }
    render plain: placed.join(" ")
  end

  def show
    book = params[:shelf] ? Shelf.find(params[:shelf]).books.find(params[:id]) : Book.find(params[:id])
    render plain: "#{book.title}#{Book.find(params[:id]).size}"
  end

  private

  def sent_ids
    params.require(:ids)
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BooksControllerTest < ActionDispatch::IntegrationTest
  setup do
    @shelf = Shelf.create!(name: "low")
    @a = Book.create!(title: "a", shelf: @shelf)
    @b = Book.create!(title: "b", shelf: @shelf, size: 7)
    @c = Book.create!(title: "c")
  end

  test "a list answers each, in its order" do
    assert_equal ["c", "a"], Book.titles([@c.id, @a.id])
    assert_equal ["b"], Book.titles([@b.id])
    assert_equal [], Book.titles([])
    assert_equal ["b", "c"], Book.titles_or_none([@b.id, @c.id])
  end

  test "one missing, or none given, raises" do
    missing = assert_raises(ActiveRecord::RecordNotFound) { Book.titles([@a.id, 0]) }
    assert_equal "Couldn't find all Books with 'id': (#{@a.id}, 0) (found 1 results, but was looking for 2).", missing.message
    none = assert_raises(ActiveRecord::RecordNotFound) { Book.titles_or_none(nil) }
    assert_equal "Couldn't find Book without an ID", none.message
  end

  test "a list the request sent" do
    get "/books", params: { shelf: @shelf.id, ids: [@b.id, @a.id], picked: { @a.id => "1", @c.id => "1" } }
    assert_equal "b1 a2 b a a c", response.body
  end

  test "one id is one record" do
    get "/books/#{@c.id}"
    assert_equal "c", response.body
    get "/books/#{@b.id}", params: { shelf: @shelf.id }
    assert_equal "b7", response.body
  end

  test "one of another shelf is not found" do
    get "/books/#{@c.id}", params: { shelf: @shelf.id }
    assert_response :not_found
  end
end
"##;
