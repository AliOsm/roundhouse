//! A class macro given a Hash whose value is worked out with `&:to_s`. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/concerns/jotted.rb", JOTTED)
        .write("app/models/jotting.rb", "class Jotting < ApplicationRecord\n  belongs_to :subject, polymorphic: true\nend\n")
        .write("app/models/book.rb", BOOK)
        .write("app/models/shelf.rb", SHELF)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    render plain: \"books\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/book_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "books" do |t|
    t.string "title"
    t.string "place"
    t.integer "shelf_id"
  end

  create_table "shelves" do |t|
    t.string "name"
  end

  create_table "jottings" do |t|
    t.string "subject_type"
    t.integer "subject_id"
    t.string "said"
  end
end
"##;

const JOTTED: &str = r##"module Jotted
  extend ActiveSupport::Concern

  class_methods do
    def jotted(options = {})
      class_attribute :jotted_options
      class_attribute :jotted_beside
      set_jotted_options options

      has_many :jottings, -> { order(id: :asc) }, as: :subject, dependent: nil

      after_create :jot_made
      before_destroy :jot_gone
    end

    def set_jotted_options(options)
      self.jotted_options = options
      self.jotted_beside = options[:beside]
    end

    def jotted_columns
      jotted_options[:target]
    end
  end

  included do
    def jot_made
      jot("made")
    end

    def jot_gone
      jot("gone")
    end

    private

    def jot(what)
      told = attributes.slice(*self.class.jotted_columns).map { |name, value| "#{name}=#{value}" }
      Jotting.create!(subject: self, said: "#{what} #{told.join(",")} #{self.class.jotted_beside.inspect}")
    end
  end
end
"##;

const BOOK: &str = r##"class Book < ApplicationRecord
  include Jotted

  jotted({
    target: [:title, :place].map(&:to_s),
    beside: :shelf
  })

  belongs_to :shelf, optional: true
end
"##;

const SHELF: &str = r##"class Shelf < ApplicationRecord
  include Jotted

  jotted({ target: [:name].map(&:to_s) })

  has_many :books
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BookTest < ActiveSupport::TestCase
  test "each class keeps the columns it named" do
    assert_equal ["title", "place"], Book.jotted_columns
    assert_equal ["name"], Shelf.jotted_columns
    assert_equal :shelf, Book.jotted_beside
    assert_nil Shelf.jotted_beside
  end

  test "its callbacks and association are declared" do
    book = Book.create!(title: "north", place: "low")
    Shelf.create!(name: "s").destroy
    book.destroy
    assert_equal ["made title=north,place=low :shelf", "gone title=north,place=low :shelf"], book.jottings.map(&:said)
    assert_equal ["Book", "Shelf", "Shelf", "Book"], Jotting.order(:id).pluck(:subject_type)
  end
end
"##;
