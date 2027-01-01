//! A form field whose name can be any column of a table of thirty: strings, a flag, a number, a date and a time, each
//! written as its own kind. Run on Rails 8.1.4 too.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :cards\nend\n",
        )
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/models/card.rb",
            "class Card < ApplicationRecord\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/cards_controller.rb", CONTROLLER)
        .write("app/views/cards/new.html.erb", PAGE)
        .write("test/controllers/cards_controller_test.rb", TESTS)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "cards", force: :cascade do |t|
    t.string "tag1"
    t.string "tag2"
    t.string "tag3"
    t.string "tag4"
    t.string "tag5"
    t.string "tag6"
    t.string "tag7"
    t.string "tag8"
    t.string "tag9"
    t.string "tag10"
    t.string "tag11"
    t.string "tag12"
    t.string "tag13"
    t.string "tag14"
    t.string "tag15"
    t.string "tag16"
    t.string "tag17"
    t.string "tag18"
    t.string "tag19"
    t.string "tag20"
    t.string "tag21"
    t.string "tag22"
    t.string "tag23"
    t.string "tag24"
    t.string "tag25"
    t.string "tag26"
    t.boolean "late", default: false
    t.integer "copies"
    t.date "due_on"
    t.datetime "due_at"
  end
end
"##;

const CONTROLLER: &str = r##"class CardsController < ApplicationController
  def new
    @card = Card.new(tag1: "x", tag26: "a&b", late: true, copies: 3, due_on: Date.new(2026, 5, 2), due_at: Time.utc(2026, 5, 2, 9, 30))
  end
end
"##;

const PAGE: &str = r##"<%= form_with(model: @card, url: "/cards") do |form| %>
<% params[:names].each do |name| %>
<%= form.label name %>
<%= form.text_field name, class: "t" %>
<% end %>
<% params[:flags].each do |name| %>
<%= form.check_box name %>
<%= form.radio_button name, true %>
<% end %>
<% end %>
"##;

const TESTS: &str = r##"require "test_helper"

class CardsControllerTest < ActionDispatch::IntegrationTest
  def tags(names, flags)
    get "/cards/new", params: { names: names, flags: flags }
    response.body.scan(/<(?:input|label)[^>]*>/).map { |tag| tag.scan(/[\w-]+="[^"]*"/).reject { |a| a.start_with?("autocomplete") }.sort.join(" ") }
  end

  test "each column is written as its own kind" do
    written = tags(["tag1", "tag26", "tag2", "copies", "due_on", "due_at", "late"], ["late", "copies"])
    assert_includes written, 'class="t" id="card_tag1" name="card[tag1]" type="text" value="x"'
    assert_includes written, 'class="t" id="card_tag26" name="card[tag26]" type="text" value="a&amp;b"'
    assert_includes written, 'class="t" id="card_tag2" name="card[tag2]" type="text"'
    assert_includes written, 'class="t" id="card_copies" name="card[copies]" type="text" value="3"'
    assert_includes written, 'class="t" id="card_due_on" name="card[due_on]" type="text" value="2026-05-02"'
    assert_includes written, 'class="t" id="card_due_at" name="card[due_at]" type="text" value="2026-05-02 09:30:00 UTC"'
    assert_includes written, 'class="t" id="card_late" name="card[late]" type="text" value="true"'
    assert_includes written, 'for="card_due_on"'
    assert_includes written, 'checked="checked" id="card_late" name="card[late]" type="checkbox" value="1"'
    assert_includes written, 'checked="checked" id="card_late_true" name="card[late]" type="radio" value="true"'
    assert_includes written, 'id="card_copies" name="card[copies]" type="checkbox" value="1"'
    assert_includes written, 'id="card_copies_true" name="card[copies]" type="radio" value="true"'
  end
end
"##;
