//! `before_commit`: when it runs, for which records, and what stops it. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/models/card.rb", CARD)
        .write("app/models/note.rb", NOTE)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
    t.integer "pages"
    t.string "kind"
  end

  create_table "cards" do |t|
    t.string "name"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  before_commit :settle, if: :open?
  before_commit { Note.write("second #{pages.inspect}") }
  before_commit :first_time, on: :create, unless: -> { name.empty? }, if: -> { !name.nil? }
  before_commit(if: :kind) { Note.write("kind #{kind}") }
  before_commit(on: [:update, :destroy], unless: -> { name == "quiet" }) { Note.write("later") }
  after_commit { Note.write("committed") }

  def open?
    name != "off"
  end

  private

  def settle
    Note.write("settle #{name}")
    Card.create!(name: "made") if name == "makes"
    update!(pages: 9) if name == "again" && pages != 9
    throw :abort if name == "stop"
    raise ArgumentError, "refused" if name == "refuse"
  end

  def first_time
    Note.write("first time")
  end
end
"##;

const CARD: &str = r##"class Card < ApplicationRecord
  before_commit { Note.write("card #{name}") }
end
"##;

const NOTE: &str = r##"class Note
  def self.all
    @all ||= []
  end

  def self.write(text)
    all << text
  end

  def self.take
    taken = all.dup
    all.clear
    taken
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  setup { Note.take }

  test "ahead of the commit, by what happened" do
    loan = Loan.create!(name: "a")
    assert_equal ["settle a", "second nil", "first time", "committed"], Note.take
    loan.update!(pages: 1)
    assert_equal ["settle a", "second 1", "later", "committed"], Note.take
    loan.update!(name: "off")
    assert_equal ["second 1", "later", "committed"], Note.take
    loan.update_column(:pages, 2)
    assert_equal [], Note.take
    loan.destroy!
    assert_equal ["second 2", "later", "committed"], Note.take
  end

  test "once for a record, at the outermost" do
    loan = Loan.create!(name: "a")
    Note.take
    Loan.transaction do
      Loan.transaction(requires_new: true) { loan.update!(pages: 3) }
      loan.update!(pages: 4)
      Loan.create!(name: "quiet")
      Note.write("end")
    end
    assert_equal ["end", "settle a", "second 4", "later", "settle quiet", "second nil", "first time", "committed", "committed"], Note.take
  end

  test "an if: is asked ahead of an unless:" do
    Loan.create!(pages: 1)
    assert_equal ["settle ", "second 1", "committed"], Note.take
  end

  test "an attribute named as the event might be" do
    Loan.create!(name: "off", kind: "short")
    assert_equal ["second nil", "first time", "kind short", "committed"], Note.take
  end

  test "what one of them writes" do
    Loan.create!(name: "makes")
    assert_equal ["settle makes", "second nil", "first time", "committed"], Note.take
    assert_equal 1, Card.where(name: "made").count
    loan = Loan.create!(name: "again")
    assert_equal ["settle again", "second 9", "first time", "committed"], Note.take
    assert_equal 9, loan.reload.pages
  end

  test "one that stops, one that raises, and a rollback" do
    assert Loan.create!(name: "stop").persisted?
    assert_equal ["settle stop", "committed"], Note.take
    assert_raises(ArgumentError) { Loan.create!(name: "refuse") }
    assert_equal ["settle refuse"], Note.take
    assert_equal 0, Loan.where(name: "refuse").count
    Loan.transaction do
      Loan.create!(name: "gone")
      raise ActiveRecord::Rollback
    end
    assert_equal [], Note.take
  end
end
"##;
