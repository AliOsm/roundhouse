//! `validates_associated` over a has_many, a has_one and a belongs_to. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :shelves, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/book.rb", BOOK)
        .write("app/models/card.rb", CARD)
        .write("app/models/desk.rb", DESK)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", "class ShelvesController < ApplicationController\n  def index\n    render plain: \"shelves\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/shelf_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "name"
  end

  create_table "books" do |t|
    t.string "title"
    t.integer "shelf_id"
  end

  create_table "cards" do |t|
    t.string "code"
    t.integer "shelf_id"
  end

  create_table "desks" do |t|
    t.string "name"
    t.integer "shelf_id"
  end
end
"##;

const SHELF: &str = r##"class Shelf < ApplicationRecord
  has_many :books, dependent: :destroy
  has_one :card

  validates_associated :books, :card
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
  belongs_to :shelf, optional: true

  validates :title, presence: true
  validates :title, length: { minimum: 3 }, on: :print
end
"##;

const CARD: &str = r##"class Card < ApplicationRecord
  belongs_to :shelf, optional: true

  validates :code, presence: true
end
"##;

const DESK: &str = r##"class Desk < ApplicationRecord
  belongs_to :shelf, optional: true

  validates_associated :shelf, message: "is not in order", unless: :loose?
  validates_associated :shelf, on: :print, message: "cannot be printed"

  def loose?
    name == "loose"
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelfTest < ActiveSupport::TestCase
  def saved_shelf(title)
    shelf = Shelf.create!(name: "a")
    shelf.books.create!(title: "One")
    Book.update_all(title: title)
    Shelf.find(shelf.id)
  end

  test "the records of a has_many" do
    assert saved_shelf("One").valid?
    shelf = saved_shelf(nil)
    assert_not shelf.valid?
    assert_equal ["Books is invalid"], shelf.errors.full_messages
    assert_equal [:invalid], shelf.errors.details[:books].map { |detail| detail[:error] }
    assert_not shelf.save
    assert_raises(ActiveRecord::RecordInvalid) { shelf.update!(name: "b") }
    assert_equal "a", shelf.reload.name
  end

  test "each is asked, and one to be destroyed is not" do
    shelf = saved_shelf(nil)
    shelf.books.create!(title: "Two")
    Book.update_all(title: "")
    shelf = Shelf.find(shelf.id)
    assert_not shelf.valid?
    assert_equal [["Title can't be blank"], ["Title can't be blank"]], shelf.books.map { |book| book.errors.full_messages }
    shelf.books.each { |book| book.mark_for_destruction }
    assert shelf.valid?
  end

  test "a has_one, and none" do
    shelf = Shelf.create!(name: "a")
    assert shelf.valid?
    Card.create!(code: "x", shelf: shelf)
    Card.update_all(code: nil)
    shelf = Shelf.find(shelf.id)
    assert_not shelf.valid?
    assert_equal ["Card is invalid"], shelf.errors.full_messages
  end

  test "a belongs_to, with a message, a condition and a context" do
    shelf = saved_shelf(nil)
    desk = Desk.new(name: "d", shelf_id: shelf.id)
    assert_not desk.valid?
    assert_equal ["Shelf is not in order"], desk.errors.full_messages
    assert Desk.new(name: "loose", shelf_id: shelf.id).valid?
    fine = saved_shelf("Of")
    desk = Desk.new(name: "loose", shelf_id: fine.id)
    assert desk.valid?
    assert_not desk.valid?(:print)
    assert_equal ["Shelf cannot be printed"], desk.errors.full_messages
  end
end
"##;
