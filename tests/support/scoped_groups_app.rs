//! Grouped sums and counts with a scope after the `group`, or a scope that groups; what a record says of its parent's change
//! and of its new id; `tableize` and `polymorphic_name`. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/models/loan_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n",
        )
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/models/library.rb",
            "class Library < ApplicationRecord\n  has_many :loans\nend\n",
        )
        .write(
            "app/models/shelf.rb",
            "class Shelf < ApplicationRecord\nend\n",
        )
        .write(
            "app/models/paper_shelf.rb",
            "class PaperShelf < Shelf\nend\n",
        )
        .write("app/models/loan.rb", LOAN)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: Loan.count.to_s\n  end\nend\n")
        .write(TEST, ANSWERS)
}

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "libraries" do |t|
    t.string "name"
  end
  create_table "shelves" do |t|
    t.string "type"
    t.string "name"
  end
  create_table "loans" do |t|
    t.integer "library_id"
    t.integer "shelf_id"
    t.string "place_kind"
    t.integer "place_id"
    t.string "reader"
    t.string "day"
    t.integer "state"
    t.integer "fee"
    t.float "weight"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  belongs_to :library, optional: true
  belongs_to :shelf, optional: true
  belongs_to :place, polymorphic: true, foreign_type: :place_kind, optional: true

  enum :state, { out: 0, back: 1 }

  scope :charged, -> { where.not(fee: nil) }
  scope :by_day, ->(length) { group(Arel.sql("substr(day, 1, #{length.to_i})")) }
  scope :by_state, -> { group(:state) }
  scope :charged_by_day, -> { charged.by_day(7) }

  def self.per_reader
    group(:reader)
  end

  def self.chosen
    group(:state)
  end

  def self.chosen
    where.not(fee: nil)
  end

  def told
    [shelf_changed?, shelf_previously_changed?, place_changed?].map { |changed| changed ? true : false }
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  setup do
    @library = Library.create!(name: "North")
    [["ann", "2026-01-02", 3, 1.5], ["ann", "2026-02-02", 4, 0.5], ["bob", "2026-01-05", 5, 2.0], ["bob", "2026-01-06", nil, 1.0]].each do |reader, day, fee, weight|
      @library.loans.create!(reader: reader, day: day, fee: fee, weight: weight)
    end
  end

  test "a scope after the group" do
    assert_equal({ "ann" => 7, "bob" => 5 }, @library.loans.group(:reader).charged.sum(:fee))
    assert_equal({ "ann" => 2, "bob" => 1 }, Loan.group(:reader).charged.count)
    assert_equal({ "ann" => 2.0, "bob" => 2.0 }, Loan.group(:reader).charged.sum(:weight))
  end

  test "a scope that groups" do
    assert_equal({ "2026-01" => 3, "2026-02" => 1 }, Loan.by_day(7).count)
    assert_equal({ "2026-01" => 8, "2026-02" => 4 }, Loan.charged_by_day.sum(:fee))
    assert_equal({ "ann" => 7, "bob" => 5 }, Loan.per_reader.sum(:fee))
  end

  test "a scope that groups by an enum" do
    Loan.where(reader: "bob").update_all(state: 1)
    Loan.where(reader: "ann").update_all(state: 0)
    assert_equal({ "out" => 7, "back" => 5 }, Loan.by_state.sum(:fee))
    assert_equal({ "out" => 2, "back" => 1 }, Loan.by_state.charged.count)
  end

  test "groups taken away, and a class method defined again" do
    assert_equal 4, Loan.group(:reader).except(:group).count
    assert_equal({ "ann" => 2, "bob" => 2 }, Loan.order(:id).group(:reader).except(:order).count)
    assert_equal 3, Loan.chosen.count
    Loan.where(reader: "ann").update_all(state: 0)
    assert_equal ["OUT"], Loan.where(reader: "ann").group(:state).charged.sum(:fee).keys.map(&:upcase)
  end

  test "both, and what is read from the answer" do
    sums = @library.loans.charged.group(:reader).by_day(7).sum(:fee)
    assert_equal({ ["ann", "2026-01"] => 3, ["ann", "2026-02"] => 4, ["bob", "2026-01"] => 5 }, sums)
    by_reader = sums.group_by { |(reader, _day), _fee| reader }
    assert_equal %w[ann bob], by_reader.keys.sort
    assert_equal 2, by_reader["ann"].size
  end

  test "whether a parent changed" do
    shelf = Shelf.create!(name: "A")
    loan = Loan.first
    assert_equal [false, false, false], loan.told
    loan.shelf = shelf
    assert_equal [true, false, false], loan.told
    loan.save!
    assert_equal [false, true, false], loan.told
    loan.place = shelf
    assert loan.place_changed?
    loan.save!
    assert_equal [false, false, false], loan.told
    loan.update!(shelf: nil)
    assert loan.shelf_previously_changed?
    loan.shelf = Shelf.new(name: "B")
    assert loan.shelf_changed?
  end

  test "the id a save gave" do
    loan = Loan.new(reader: "cid")
    assert_nil loan.saved_change_to_id
    loan.save!
    assert_equal [nil, loan.id], loan.saved_change_to_id
    given = loan.id
    loan.id = given + 100
    assert_equal [nil, given], loan.saved_change_to_id
    loan.id = given
    loan.update!(reader: "dee")
    assert_nil loan.saved_change_to_id
  end

  test "names" do
    assert_equal %w[book_shelves people ham_and_eggs loan/notes boxes], %w[BookShelf Person ham_and_egg Loan::Note Box].map { |name| name.tableize }
    assert_equal %w[Loan Shelf Shelf], [Loan.polymorphic_name, Shelf.polymorphic_name, PaperShelf.polymorphic_name]
  end
end
"##;
