//! A query on the record's own association, written without a receiver, held in a local and handed on. The test passes
//! on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :libraries, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/library.rb", LIBRARY)
        .write("app/models/concerns/recalls.rb", RECALLS)
        .write("app/models/loan.rb", LOAN)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/libraries_controller.rb", "class LibrariesController < ApplicationController\n  def index\n    render plain: \"libraries\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/library_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "libraries" do |t|
    t.string "name"
  end

  create_table "loans" do |t|
    t.integer "library_id"
    t.string "reader"
    t.boolean "returned", default: false
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  belongs_to :library
  scope :out, -> { where(returned: false) }
end
"##;

const LIBRARY: &str = r##"class Library < ApplicationRecord
  include Recalls

  has_many :loans

  def readers_out
    rows = loans.out.order(:reader)
    names = without(rows, "ann")
    names + rows.map(&:reader)
  end

  def of(reader)
    loans.where(reader: reader)
  end

  def first_of(reader)
    rows = of(reader)
    rows.order(id: :desc).first&.id
  end

  private

  def without(scope, reader) = scope.where.not(reader: reader).pluck(:reader)
end
"##;

const RECALLS: &str = r##"module Recalls
  extend ActiveSupport::Concern

  included do
    def recall!(ids)
      given = loans.where(id: ids)
      close(given)
      given.count
    end

    private

    def close(scope)
      scope.where(returned: false).update_all(returned: true)
    end
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LibraryTest < ActiveSupport::TestCase
  setup do
    @library = Library.create!(name: "north")
    @ann = @library.loans.create!(reader: "ann")
    @ben = @library.loans.create!(reader: "ben")
    @back = @library.loans.create!(reader: "cat", returned: true)
    @other = Library.create!(name: "south").loans.create!(reader: "dan")
  end

  test "a scope of its own rows is queried again" do
    assert_equal ["ben", "ann", "ben"], @library.readers_out
  end

  test "a method that answers one is queried by its caller" do
    again = @library.loans.create!(reader: "ann")
    assert_equal again.id, @library.first_of("ann")
    assert_nil @library.first_of("dan")
    assert_equal 2, @library.of("ann").where.not(id: 0).count
  end

  test "a concern's own reaches the rows of this record alone" do
    assert_equal 2, @library.recall!([@ann.id, @back.id, @other.id])
    assert_equal [@ben.id, @other.id], Loan.out.order(:id).pluck(:id)
  end
end
"##;
