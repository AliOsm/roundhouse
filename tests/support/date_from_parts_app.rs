//! A Date made of the parts a `date_select` sends. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.date \"due_on\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def index
    sent = { "from(1i)" => params[:year], "from(2i)" => params[:month], "from(3i)" => params[:day] }
    from = date_of(sent, "from") || Date.new(2024, 1, 1)
    first = Date.new(2025, *[params[:month] || "4", "1"].map(&:to_i))
    render plain: "#{from.iso8601} #{first.iso8601} #{sent.size}"
  end

  private

  def date_of(sent, key)
    parts = (1..3).map { |i| sent.delete("#{key}(#{i}i)") }
    Date.new(*parts.map(&:to_i)) if parts.any?
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "the parts make a date" do
    get "/loans", params: { year: "2026", month: "2", day: "28" }
    assert_equal "2026-02-28 2025-02-01 0", response.body
  end

  test "none sent leaves the default" do
    get "/loans"
    assert_equal "2024-01-01 2025-04-01 0", response.body
  end
end
"##;
