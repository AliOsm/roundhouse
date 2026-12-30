//! A column moved to another table: ignored where it was, and delegated to where it is. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", LOAN)
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  belongs_to :loan, optional: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", "class LoansController < ApplicationController\n  def index\n    render plain: \"loans\"\n  end\nend\n")
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/loan_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
    t.integer "pages"
    t.datetime "seen_at"
  end

  create_table "cards" do |t|
    t.integer "loan_id"
    t.integer "pages"
    t.datetime "seen_at"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  self.ignored_columns += %w[pages seen_at]

  has_one :card
  delegate :pages, :seen_at, to: :card, allow_nil: true

  def long?
    pages.to_i > 5
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoanTest < ActiveSupport::TestCase
  test "the association answers for the ignored columns" do
    loan = Loan.create!(name: "n")
    Card.create!(loan: loan, pages: 9, seen_at: Time.utc(2026, 1, 2))
    loan = Loan.find(loan.id)
    assert_equal 9, loan.pages
    assert_equal 2026, loan.seen_at.year
    assert loan.long?
    assert_equal 9, Loan.select(:id).find(loan.id).pages
  end

  test "without one they are nil, and no attribute" do
    loan = Loan.create!(name: "n")
    assert_nil loan.pages
    assert_not loan.long?
    assert_equal %w[id name], loan.attributes.keys
  end
end
"##;
