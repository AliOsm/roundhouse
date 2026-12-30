//! `pluck` on lists made of a request's rows. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: :index\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"loans\" do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def index
    render plain: [shelf_ids, desk_ids, all_ids, pairs, kept].map(&:inspect).join(" ")
  end

  private

  def rows
    list = params[:filters]&.values || []
    list.delete_if { |row| row[:id].blank? }
    list.group_by { |row| row[:kind].to_sym }
  end

  def shelf_ids
    rows[:shelf]&.pluck(:id).presence
  end

  def desk_ids
    rows[:desk]&.pluck(:id)
  end

  def all_ids
    (params[:filters]&.values || []).pluck("id")
  end

  def pairs
    (params[:filters]&.values || []).pluck(:kind, :id)
  end

  def kept
    kept = (params[:filters]&.values || []).select { |row| row[:kind] == "shelf" }
    kept.pluck(:none)
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "rows of the request answer by a Symbol or a String" do
    get "/loans", params: { filters: { "0" => { kind: "shelf", id: "3" }, "1" => { kind: "desk", id: "" }, "2" => { kind: "shelf", id: "5" } } }
    assert_equal '["3", "5"] nil ["3", "", "5"] [["shelf", "3"], ["desk", ""], ["shelf", "5"]] [nil, nil]', response.body
  end

  test "with none sent" do
    get "/loans"
    assert_equal "nil nil [] [] []", response.body
  end
end
"##;
