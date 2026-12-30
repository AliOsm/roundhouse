//! Instance variables and a partial's local named for a model, that hold Hashes, lists of them, or Strings.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    let app = empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/index.html.erb", PAGE)
        .write("app/views/loans/_list.html.erb", LIST)
        .write("app/views/loans/index.json.jbuilder", JSON)
        .write(TEST, REQUESTS);
    ["Loan", "Card", "Reader", "Desk", "Shelf"].iter().fold(app, |app, model| {
        app.write(&format!("app/models/{}.rb", model.to_lowercase()), &format!("class {model} < ApplicationRecord\nend\n"))
    })
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "name"
  end

  create_table "cards" do |t|
    t.string "tag1"
    t.boolean "late"
  end

  create_table "readers" do |t|
    t.string "name"
  end

  create_table "desks" do |t|
    t.string "name"
  end

  create_table "shelves" do |t|
    t.string "name"
  end
end
"##;

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def index
    Card.delete_all
    Loan.delete_all
    first = Loan.create!(id: 3, name: "n")
    Loan.create!(id: 4, name: "m")
    Card.create!(tag1: "n", late: true)
    Card.create!(tag1: "n", late: false)
    loans = Loan.order(:id)
    @loans = loans.map { |loan| { n: loan.name, loan: loan } }
    @loans << { n: "z", loan: first }
    @loans.sort_by! { |loan| loan.dig(:n) }.reverse!
    @cards = Card.order(:id).group_by(&:tag1)
    @readers = []
    @readers = loans.map { |loan| { counts: [loan.id, 1], by_id: loan.id } } if params[:x]
    @desk = { name: "d", size: 2 }
    @shelves = loans.map(&:name)
    respond_to do |format|
      format.html
      format.json
    end
  end
end
"##;

const PAGE: &str = r##"<% @loans.each do |item| %><p><%= item.dig(:n) %>:<%= item[:loan].name %></p><% end %>
<% ["n", "q"].each do |key| %><% cards = @cards[key] %><% if cards %><p><%= cards.size %><% first = cards.shift %>:<%= first.tag1 %>:<% cards.each do |card| %><%= card.late %><% end %></p><% end %><% end %>
<% @readers.each do |reader| %><p><%= reader.dig(:counts, 0) %>/<%= reader[:by_id] %></p><% end %>
<p><%= @desk[:name] %><%= @desk.size %></p>
<p><%= @shelves.map { |shelf| shelf.upcase }.join(",") %></p>
<%= render "loans/list", readers: @readers %>
"##;

const LIST: &str = r##"<p><% readers.each do |reader| %><%= reader.dig(:by_id) %>;<% end %></p>
"##;

const JSON: &str = r##"json.loans @loans do |item|
  json.n item.dig(:n)
  json.name item[:loan].name
end
json.first @readers.first&.dig(:counts, 0)
json.desk @desk[:name]
json.cards @cards["n"].size
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "the page" do
    get "/loans", params: { x: "1" }
    assert_response :success
    assert_equal %w[z:n n:n m:m 2:n:false 3/3 4/4 d2 N,M 3;4;], response.body.scan(/<p>(.*?)<\/p>/).flatten
  end

  test "the lists left empty" do
    get "/loans"
    assert_response :success
    assert_equal ["z:n", "n:n", "m:m", "2:n:false", "d2", "N,M", ""], response.body.scan(/<p>(.*?)<\/p>/).flatten
  end

  test "the JSON" do
    get "/loans.json", params: { x: "1" }
    assert_equal '{"loans":[{"n":"z","name":"n"},{"n":"n","name":"n"},{"n":"m","name":"m"}],"first":3,"desk":"d","cards":2}', response.body
  end
end
"##;
