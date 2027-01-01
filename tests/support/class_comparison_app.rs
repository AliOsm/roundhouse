//! `value.class == Date` says what a value is, as `is_a?` does. Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write("app/models/loan.rb", LOAN)
        .write("app/models/paper.rb", "module Paper\nend\n")
        .write("app/models/paper/string.rb", "class Paper::String\n  def width = 7\nend\n")
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/loans_controller.rb", LOANS)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/late\", to: \"loans#late\"\nend\n",
        )
        .write("test/controllers/loans_controller_test.rb", TEST)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "loans", force: :cascade do |t|
    t.datetime "due_at"
  end
end
"##;

const LOAN: &str = r##"class Loan < ApplicationRecord
  def due_after(time_or_string)
    time = if time_or_string.class == String
      Time.zone.parse(time_or_string)
    elsif time_or_string.class == Date
      time_or_string.beginning_of_day
    else
      time_or_string
    end
    due_at > time
  end

  def self.spelled(value)
    return "text" if value.class != Date
    value.strftime("%Y/%m")
  end

  def self.record?(value) = value.class == Class && ::ApplicationRecord > value

  def self.record_or_base?(value) = value.class == Class && value <= ::ApplicationRecord

  def self.width_of(value)
    return value.width if value.class == Paper::String
    0
  end
end
"##;

const LOANS: &str = r##"class LoansController < ApplicationController
  def late
    loan = Loan.first
    render plain: [loan.due_after(params[:since]), Loan.spelled(params[:since])].join(" ")
  end
end
"##;

const TEST: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "a String from the request, and a Date and a Time" do
    loan = Loan.create!(due_at: Time.utc(2026, 5, 2, 12))
    get "/late", params: { since: "2026-05-01" }
    assert_equal "true text", response.body
    get "/late", params: { since: "2026-05-03" }
    assert_equal "false text", response.body
    assert loan.due_after(Date.new(2026, 5, 2))
    refute loan.due_after(Time.utc(2026, 5, 2, 13))
    assert_equal "2026/05", Loan.spelled(Date.new(2026, 5, 2))
    assert_equal [true, nil, false], [Loan.record?(Loan), Loan.record?(Date), Loan.record?("Loan")]
    assert_equal [true, true, nil], [Loan.record_or_base?(Loan), Loan.record_or_base?(ApplicationRecord), Loan.record_or_base?(Date)]
    assert_equal [7, 0], [Loan.width_of(Paper::String.new), Loan.width_of("ab")]
  end
end
"##;
