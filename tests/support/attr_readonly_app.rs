//! `attr_readonly`: every way to assign one before and after the save. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/models/reader.rb", READER)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "readers" do |t|
    t.string "name"
  end

  create_table "loans" do |t|
    t.string "name"
    t.integer "pages"
    t.string "shelf"
    t.integer "reader_id"
    t.integer "renewals"
    t.integer "status"
    t.integer "cover"
    t.string "holder_type"
    t.integer "holder_id"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  attr_readonly :pages, "shelf"
  attr_readonly :reader_id
  attr_readonly :status, :holder_type, :cover

  belongs_to :reader, optional: true
  belongs_to :holder, polymorphic: true, optional: true

  enum :status, { waiting: 0, lent: 1 }
  enum :cover, { soft: 0, hard: 1 }
  alias_attribute :length, :pages

  before_create { self.pages ||= 10 }

  def cover=(value)
    super(value)
  end

  def shelf=(value)
    super(value.to_s.upcase)
  end
end
"##;

const READER: &str = r##"class Reader < ApplicationRecord
  has_many :loans
  has_many :held, as: :holder, class_name: "Loan"
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  def refused(name)
    error = assert_raises(ActiveRecord::ReadonlyAttributeError) { yield }
    assert_equal name, error.message
  end

  setup do
    @reader = Reader.create!(name: "Ann")
    @loan = Loan.new(name: "a", shelf: "b2", reader: @reader)
    @loan.shelf = "b3"
    @loan.save!
  end

  test "free until it is saved" do
    assert_equal [10, "B3", @reader.id], [@loan.pages, @loan.shelf, @loan.reader_id]
    assert_equal [10, "B3"], [@loan.reload.pages, Loan.find(@loan.id).shelf]
  end

  test "an assignment once it is saved" do
    refused("pages") { @loan.pages = 11 }
    refused("pages") { @loan.pages = @loan.pages }
    refused("pages") { @loan[:pages] = 11 }
    refused("pages") { @loan.write_attribute(:pages, 11) }
    refused("pages") { @loan.increment(:pages) }
    refused("shelf") { @loan.shelf = "c1" }
    refused("shelf") { Loan.find(@loan.id).update(shelf: "c1") }
    refused("pages") { @loan.update!(name: "z", pages: 11) }
    refused("pages") { @loan.assign_attributes(pages: 11) }
    assert_equal [10, "B3"], [@loan.pages, @loan.shelf]
    assert_equal "a", @loan.reload.name
  end

  test "the record it belongs to" do
    other = Reader.create!(name: "Bo")
    refused("reader_id") { @loan.reader = other }
    refused("reader_id") { @loan.reader = @reader }
    refused("reader_id") { @loan.reader = nil }
    refused("reader_id") { @loan.reader_id = other.id }
    assert_equal ["Ann", @reader.id], [@loan.reader.name, @loan.reader_id]
  end

  test "an enum, an alias and a polymorphic type" do
    @loan.name = "still free"
    refused("status") { @loan.status = :lent }
    refused("status") { @loan.lent! }
    refused("cover") { @loan.cover = :hard }
    assert_equal "hard", Loan.create!(name: "c", cover: :hard).reload.cover
    refused("pages") { @loan.length = 11 }
    key = ["length", "name"].first
    refused("holder_type") { @loan.holder = @reader }
    assert_equal [nil, 10, nil], [@loan.status, @loan.length, @loan.holder_type]
    @loan.reload
    @loan[key] = 11
    @loan.name = "b"
    assert @loan.save
    assert_equal [10, "b"], [@loan.reload.pages, @loan.name]
  end

  test "one its owner made, then loaded" do
    made = @reader.loans.create!(name: "made", pages: 7)
    assert_equal ["a", "made"], @reader.loans.to_a.map { |loan| loan.name }.sort
    assert_equal 7, made.pages
    refused("pages") { made.pages = 8 }
  end

  test "a write past the callbacks" do
    error = assert_raises(ActiveRecord::ActiveRecordError) { @loan.update_column(:pages, 11) }
    assert_equal "pages is marked as readonly", error.message
    error = assert_raises(ActiveRecord::ActiveRecordError) { @loan.update_columns(renewals: 4, pages: 11) }
    assert_equal "pages is marked as readonly", error.message
    error = assert_raises(ActiveRecord::ActiveRecordError) { @loan.update_attribute(:shelf, "c1") }
    assert_equal "shelf is marked as readonly", error.message
    assert_nil @loan.renewals
    Loan.update_all(pages: 12)
    assert_equal 12, @loan.reload.pages
  end

  test "the rest of the record, and a copy" do
    @loan.update!(name: "b", renewals: 1)
    @loan.update_columns(renewals: 2)
    @loan.update_attribute(:name, "c")
    assert_equal ["c", 2, 10], [@loan.reload.name, @loan.renewals, @loan.pages]
    copy = @loan.dup
    copy.pages = 3
    copy.save!
    assert_equal 3, copy.reload.pages
    refused("pages") { copy.pages = 4 }
  end

  test "what a model lists" do
    assert_equal ["pages", "shelf", "reader_id", "status", "holder_type", "cover"], Loan.readonly_attributes
    assert_equal [], Reader.readonly_attributes
    assert Loan.readonly_attribute?("pages")
    assert_not Loan.readonly_attribute?("name")
  end
end
"##;
