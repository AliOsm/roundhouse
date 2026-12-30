//! A nested child whose save raises is still to be saved: the same parent saved again writes it. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/models/shelf_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/shelves\", to: \"shelves#index\"\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/library.rb", "class Library < ApplicationRecord\n  before_save { raise \"closed\" if name == \"shut\" }\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\n  belongs_to :library, optional: true\n  has_many :books\n  has_one :card\n  accepts_nested_attributes_for :library, :books, :card\nend\n")
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  belongs_to :shelf\n  before_save :jam\n\n  def jam\n    raise \"jam\" if title == \"stuck\" && Library.count == 0\n  end\nend\n")
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  belongs_to :shelf\n  before_save { raise \"torn\" if Library.count == 0 }\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    render plain: Shelf.count.to_s\n  end\nend\n")
        .write(TEST, ANSWERS)
}

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "libraries" do |t|
    t.string "name"
  end
  create_table "shelves" do |t|
    t.string "name"
    t.integer "library_id"
  end
  create_table "books" do |t|
    t.string "title"
    t.integer "shelf_id"
  end
  create_table "cards" do |t|
    t.string "text"
    t.integer "shelf_id"
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelfTest < ActiveSupport::TestCase
  test "children built for a new parent" do
    shelf = Shelf.new(name: "A", books_attributes: [{ title: "first" }, { title: "stuck" }, { title: "last" }])
    assert_raises(RuntimeError) { shelf.save }
    assert_equal [0, 0], [Shelf.count, Book.count]
    Library.create!(name: "open")
    assert shelf.save
    assert_equal %w[first stuck last], Book.order(:id).pluck(:title)
    assert_equal [shelf.id], Book.distinct.pluck(:shelf_id)
    assert shelf.save
    assert_equal 3, Book.count
  end

  test "children added to a saved parent" do
    shelf = Shelf.create!(name: "A")
    assert_raises(RuntimeError) { shelf.update(books_attributes: [{ title: "first" }, { title: "stuck" }]) }
    assert_equal 0, Book.count
    Library.create!(name: "open")
    assert shelf.save
    assert_equal %w[first stuck], Book.order(:id).pluck(:title)
  end

  test "a card" do
    shelf = Shelf.new(name: "A", card_attributes: { text: "t" })
    assert_raises(RuntimeError) { shelf.save }
    Library.create!(name: "open")
    assert shelf.save
    assert_equal [["t", shelf.id]], Card.pluck(:text, :shelf_id)
  end

  test "a parent's parent" do
    shelf = Shelf.new(name: "A", library_attributes: { name: "shut" })
    assert_raises(RuntimeError) { shelf.save }
    shelf.library_attributes = { name: "open" }
    assert shelf.save
    assert_equal ["open"], Library.pluck(:name)
    assert_equal Library.first.id, shelf.reload.library_id
  end
end
"##;
