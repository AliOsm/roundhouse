//! `around_save` and its kin: two of them, their conditions, and the callbacks written above and below. The test passes on
//! Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  belongs_to :loan\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
    t.integer "pages"
  end

  create_table "cards" do |t|
    t.integer "loan_id"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  has_many :cards

  after_save { note "after first" }
  before_save :ahead
  around_save :stamp, if: [:stamped?, -> { name != "plain" }]
  before_save { note "inside" }
  around_save :inner!, unless: :plain?
  after_save { note "after last" }
  around_create :made
  after_create { note "created" }
  around_update :changed_once
  around_destroy :removed

  def log
    @log ||= []
  end

  def note(text)
    log << text
  end

  private

  def ahead
    note "ahead"
  end

  def stamped?
    name.present?
  end

  def plain?
    name == "plain"
  end

  def stamp
    renamed = will_save_change_to_name?
    was = name_was
    note "stamp in #{new_record?}"

    yield

    note "stamp out #{new_record?} #{saved_change_to_name?}"
    return unless renamed

    note "renamed from #{was.inspect}"
  end

  def inner!
    note "inner in"
    yield
    note "inner out"
  end

  def made
    note "made in #{id.inspect}"
    yield
    note "made out #{id.nil?}"
  end

  def changed_once
    pages_before = pages_was
    yield
    note "pages #{pages_before.inspect} to #{pages.inspect}"
  end

  def removed
    count = Loan.count
    yield
    note "removed #{destroyed?} #{count - Loan.count}"
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "around a create" do
    loan = Loan.create!(name: "a")
    assert_equal ["ahead", "stamp in true", "inside", "inner in", "made in nil", "made out false", "created",
      "inner out", "stamp out false true", "renamed from nil", "after first", "after last"], loan.log
  end

  test "around an update, and one that renames nothing" do
    loan = Loan.find(Loan.create!(name: "a", pages: 1).id)
    loan.update!(pages: 2)
    assert_equal ["ahead", "stamp in false", "inside", "inner in", "pages 1 to 2", "inner out", "stamp out false false",
      "after first", "after last"], loan.log
    loan.log.clear
    loan.update!(name: "b")
    assert_includes loan.log, "renamed from \"a\""
  end

  test "neither around where its condition does not hold, after a save where it did" do
    loan = Loan.create!(name: "a")
    loan.log.clear
    loan.update!(name: "plain")
    assert_equal ["ahead", "inside", "pages nil to nil", "after first", "after last"], loan.log
  end

  test "around a destroy" do
    loan = Loan.create!(name: "a")
    loan.log.clear
    loan.destroy!
    assert_equal ["removed true 1"], loan.log
  end
end
"##;
