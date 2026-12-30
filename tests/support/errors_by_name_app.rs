//! `errors.added?`, `of_kind?`, `where`, `include?` and `delete` asked of a field worked out at run time, and an error asked
//! whether it is on a field. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"reader\"\n    t.string \"shelf\"\n    t.integer \"days\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const LOAN: &str = r##"class Loan < ApplicationRecord
  validates :reader, presence: true
  validates :reader, length: { minimum: 3 }
  validates :shelf, presence: true
  validate :told

  attr_reader :asked, :copy_title

  def told
    errors.add(:days, "are few")
    errors.add("copy_title", :blank)
  end

  def column_of(field)
    @asked = asked.to_i + 1
    case field
    when :who
      :reader
    when :where
      :shelf
    else
      field
    end
  end

  def missing
    [:who, :where, :days].select { |field| errors.added?(column_of(field), :blank) }
  end

  def forget_copy
    keys = []
    errors.details.each { |key, _| keys << key if key.to_s.start_with?("copy") }
    keys.each { |key| errors.delete(key) }
  end

  def told_of
    errors.map do |error|
      if error.match?(:copy_title) || error.match?(:shelf)
        "short"
      elsif error.match?(:reader, :blank)
        "who"
      else
        error.message
      end
    end
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  setup do
    @loan = Loan.new(reader: "")
    @loan.valid?
  end

  test "a field worked out is asked once" do
    assert_equal [:who, :where], @loan.missing
    assert_equal 3, @loan.asked
  end

  test "each question, by a Symbol and by a String" do
    answers = [:reader, :days, :id].map { |field| [@loan.errors.include?(field), @loan.errors.of_kind?(field, :too_short), @loan.errors.added?(field, :too_short), @loan.errors.where(field).size] }
    assert_equal [[true, true, false, 2], [true, false, false, 1], [false, false, false, 0]], answers
    answers = ["reader", "days"].map { |field| [@loan.errors.include?(field), @loan.errors.of_kind?(field, "are few"), @loan.errors.where(field, :blank).map(&:message)] }
    assert_equal [[true, false, ["can't be blank"]], [true, true, []]], answers
  end

  test "errors are dropped by their own keys" do
    @loan.forget_copy
    assert_equal [:reader, :shelf, :days], @loan.errors.attribute_names
    assert_equal 4, @loan.errors.count
  end

  test "an error says whether it is on a field" do
    assert_equal ["who", "is too short (minimum is 3 characters)", "short", "are few", "short"], @loan.told_of
  end
end
"##;
