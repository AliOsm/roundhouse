//! `format.json { render json: record }` of a model whose JSON no typed writer covers: an attribute no column backs, and
//! decimals. Expected bodies: Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def show
    @card = Card.find(params[:id])
    respond_to do |format|
      format.html { render plain: "html" }
      format.json { render json: @card }
    end
  end

  def index
    @cards = Card.order(:id)
    respond_to do |format|
      format.html { render plain: "html" }
      format.json { render json: @cards, status: :created }
    end
  end

  def new
    @card = Card.find_by(tag1: "none")
    respond_to do |format|
      format.html { render plain: "html" }
      format.json { render json: @card }
    end
  end

  def edit
    @cards = Card.order(:id).to_a
    render json: @cards
  end
end
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  FIRST = '{"id":7,"tag1":"a","late":true,"fee":"1.5","pages":3,"due":"2026-01-02","on_app":false,"note":null}'
  SECOND = '{"id":8,"tag1":null,"late":null,"fee":"100.0","pages":null,"due":null,"on_app":false,"note":null}'

  setup do
    Card.delete_all
    Card.create!(id: 7, tag1: "a", late: true, fee: "1.50", pages: 3, due: "2026-01-02")
    Card.create!(id: 8, fee: 100)
  end

  test "one record" do
    get "/loans/7.json"
    assert_response :success
    assert_equal "application/json; charset=utf-8", response.headers["Content-Type"]
    assert_equal FIRST, response.body
  end

  test "several, with a status" do
    get "/loans.json"
    assert_response :created
    assert_equal "[#{FIRST},#{SECOND}]", response.body
  end

  test "no record" do
    get "/loans/new.json"
    assert_response :success
    assert_equal "null", response.body
  end

  test "outside an arm" do
    get "/loans/7/edit"
    assert_equal "application/json; charset=utf-8", response.headers["Content-Type"]
    assert_equal "[#{FIRST},#{SECOND}]", response.body
  end

  test "the html arm" do
    get "/loans/7"
    assert_equal "html", response.body
  end
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "cards" do |t|
    t.string "tag1"
    t.boolean "late"
    t.decimal "fee", precision: 10, scale: 2
    t.decimal "pages", precision: 10, scale: 0
    t.date "due"
  end
end
"##;

const CARD: &str = "class Card < ApplicationRecord\n  attribute :on_app, :boolean, default: false\n  attribute :note, :string\nend\n";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/card.rb", CARD)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write(TEST, REQUESTS)
}
