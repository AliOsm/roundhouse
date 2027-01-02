//! A query on an association of one of two models (`who = all ? desk : desk.readers.find(id)`; `who.loans`) handed to a
//! method that queries its parameter. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/loans_controller_test.rb";
pub const ANSWERS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "the rows of whichever owner it is" do
    desk = Desk.create!(name: "d")
    reader = Reader.create!(desk_id: desk.id, name: "r")
    Loan.create!(desk_id: desk.id + 1, reader_id: reader.id + 1, title: "a")
    Loan.create!(desk_id: desk.id, reader_id: reader.id + 1, title: "a")
    Loan.create!(desk_id: desk.id, reader_id: reader.id, title: "b")
    Loan.create!(desk_id: desk.id + 1, reader_id: reader.id, title: "c")
    get "/loans/0"
    assert_equal "a|ab|ab|AB|2,ab,b", response.body
    get "/loans/#{reader.id}"
    assert_equal "|bc|bc|BC|1,c,c", response.body
  end
end
"##;
const LOANS: &str = r##"class LoansController < ApplicationController
  def show
    desk = Desk.first
    who = params[:id] == "0" ? desk : desk.readers.find(params[:id])
    first = who.loans.where(title: "a").order(:id)
    every = who.loans
    render plain: [titles_of(first), titles_of(every), titles_of(who.loans), shouted(who.loans.order(:id)), late_of(who)].join("|")
  end

  private

  def titles_of(scope)
    scope.reorder(:title).pluck(:title).join
  end

  # Asked again once the rows are loaded.
  def late_of(who)
    size = who.late_loans.to_a.size
    [size, titles_of(who.late_loans), titles_of(who.late_loans.where.not(title: "a"))].join(",")
  end

  def shouted(loans)
    out = +""
    loans.where.not(title: "z").find_each { |loan| out << loan.title.upcase }
    out
  end
end
"##;

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: [:show]\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"desks\" do |t|\n    t.string \"name\"\n  end\n\n  create_table \"readers\" do |t|\n    t.integer \"desk_id\"\n    t.string \"name\"\n  end\n\n  create_table \"loans\" do |t|\n    t.integer \"reader_id\"\n    t.integer \"desk_id\"\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/desk.rb", "class Desk < ApplicationRecord\n  has_many :readers\n  has_many :loans\n  has_many :late_loans, class_name: \"Loan\"\nend\n")
        .write("app/models/reader.rb", "class Reader < ApplicationRecord\n  has_many :loans\n  has_many :late_loans, -> { where(title: \"c\") }, class_name: \"Loan\"\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", LOANS)
        .write(TEST, ANSWERS)
}
