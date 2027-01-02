//! A class macro in the concern that `ApplicationRecord` includes, which declares a scope and a list with an order on the
//! model that calls it, and a class method beside it that reads what the macro set. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/concerns/shelving.rb", SHELVING)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\n\n  include Shelving\n\n  PLACE = 9\n\n  def self.described\n    \"a \" + noun + \" of \" + self.noun_size.to_s\n  end\n\n  def file_slip(note)\n    filing(note).note\n  end\n\n  def slip_total\n    slips.count\n  end\n\n  def slip_total\n    42\n  end\n\n  def slip_line\n    slips.map { |slip| slip.note }.join(\"+\")\n  end\n\n  private\n\n  def filing(note)\n    slips.create(place: PLACE, note: note)\n  end\nend\n")
        .write("app/models/slip.rb", "class Slip < ApplicationRecord\n  belongs_to :filed, polymorphic: true\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  PLACE = 1\n\n  shelved({\n    columns: [:title].map(&:to_s),\n    under: :genre\n  })\n\n  def self.noun\n    \"book\"\n  end\n\n  def self.noun_size\n    4\n  end\nend\n")
        .write("app/models/titled.rb", "module Titled\n  def slip_line\n    \"titled\"\n  end\nend\n")
        .write("app/models/sheet.rb", "class Sheet < ApplicationRecord\n  self.abstract_class = true\n\n  include Titled\nend\n")
        .write("app/models/plan.rb", "class Plan < Sheet\n  self.table_name = \"maps\"\n\n  has_many :slips, as: :filed\nend\n")
        .write("app/models/map.rb", "class Map < ApplicationRecord\n  attr_accessor :slip_line\n\n  shelved\n\n  def self.noun\n    \"map\"\n  end\n\n  def self.noun_size\n    3\n  end\n\n  def file_slip(note)\n    super(\"m \" + note)\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    render plain: \"books\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/book_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "books" do |t|
    t.string "title"
    t.string "genre"
  end

  create_table "maps" do |t|
    t.string "title"
  end

  create_table "slips" do |t|
    t.string "filed_type"
    t.integer "filed_id"
    t.integer "place"
    t.string "note"
  end
end
"##;

const SHELVING: &str = r##"module Shelving
  extend ActiveSupport::Concern

  class_methods do
    def shelved(options = {})
      class_attribute :shelved_options
      class_attribute :shelved_under
      keep_shelved_options options

      has_many :slips, -> { order(place: :asc) }, as: :filed, inverse_of: :filed, dependent: nil
      scope :by_title, -> { order(title: :desc) }

      after_create :write_slip
    end

    def keep_shelved_options(options)
      self.shelved_options = options
      self.shelved_under = options[:under]
    end

    def shelved_columns
      self.shelved_options[:columns]
    end
  end

  included do
    def write_slip
      slips.create(place: 2, note: shelf_note)
    end

    def shelf_note
      columns = self.class.shelved_columns
      columns.nil? ? "all" : columns.join(",")
    end
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BookTest < ActiveSupport::TestCase
  test "what the macro declares on a model" do
    book = Book.create!(title: "a", genre: "g")
    Slip.create!(filed: book, place: 1, note: "first")
    assert_equal %w[first title], Book.find(book.id).slips.map { |slip| slip.note }
    Book.create!(title: "b", genre: "g")
    assert_equal %w[b a], Book.by_title.map { |one| one.title }
  end

  test "a class method of the base calls one that each model defines" do
    assert_equal ["a book of 4", "a map of 3"], [Book.described, Map.described]
  end

  test "a method of the base files a slip on the model it runs on" do
    book = Book.create!(title: "a", genre: "g")
    map = Map.create!(title: "m")
    assert_equal ["x", "m y"], [book.file_slip("x"), map.file_slip("y")]
    assert_equal [%w[title x], ["all", "m y"]], [book, map].map { |one| one.class.find(one.id).slips.map { |slip| slip.note } }
  end

  test "a method nearer than the base's is the one that answers" do
    book = Book.create!(title: "a", genre: "g")
    book.file_slip("x")
    assert_equal 9, Slip.where(note: "x").first.place
    assert_equal "title+x", Book.find(book.id).slip_line
    map = Map.create!(title: "m")
    map.slip_line = "own"
    assert_equal "own", map.slip_line
    assert_equal 42, book.slip_total
    assert_equal "titled", Plan.create!(title: "p").slip_line
  end

  test "each model keeps its own options" do
    map = Map.create!(title: "m")
    assert_equal ["all"], map.slips.map { |slip| slip.note }
    assert_equal [["title"], :genre], [Book.shelved_columns, Book.shelved_under]
    assert_nil Map.shelved_columns
    assert_nil Map.shelved_under
  end
end
"##;
