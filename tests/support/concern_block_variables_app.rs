//! A `def` in a concern's `included` block that reads what the concern's own methods write. The test passes on
//! Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :books, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/concerns/stamped.rb", STAMPED)
        .write("app/models/concerns/library/noted.rb", NOTED)
        .write("app/models/concerns/library/kept.rb", KEPT)
        .write("app/models/book.rb", "class Book < ApplicationRecord\n  include Stamped\n  include Library::Kept\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/books_controller.rb", "class BooksController < ApplicationController\n  def index\n    render plain: \"books\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/book_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "books" do |t|
    t.string "title"
    t.string "stamp"
    t.string "note"
  end
end
"##;

const STAMPED: &str = r##"module Stamped
  extend ActiveSupport::Concern

  attr_writer :unstamped

  included do
    before_save :put_stamp, if: :stamped?

    def put_stamp
      self.stamp = "in"
    end

    def stamped?
      @unstamped.nil? && has_changes_to_save?
    end
  end
end
"##;

const NOTED: &str = r##"module Library::Noted
  extend ActiveSupport::Concern

  def noting(text)
    @noting = text
    self
  end
end
"##;

const KEPT: &str = r##"module Library::Kept
  extend ActiveSupport::Concern
  include Library::Noted

  included do
    before_save :write_note

    def write_note
      self.note = @noting if @noting
    end
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class BookTest < ActiveSupport::TestCase
  test "what is set from outside is read by the callback's condition" do
    book = Book.create!(title: "a")
    assert_equal "in", book.stamp
    book.update_columns(stamp: nil)
    book.unstamped = true
    book.update!(title: "b")
    assert_nil book.reload.stamp
    book.unstamped = nil
    book.update!(title: "c")
    assert_equal "in", Book.find(book.id).stamp
  end

  test "and what a module under the concern writes" do
    book = Book.new(title: "a")
    book.save!
    assert_nil book.note
    book.noting("worn").save!
    assert_equal "worn", Book.find(book.id).note
  end
end
"##;
