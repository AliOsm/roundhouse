//! `fields_for "cards[]", card` outside a form, whose fields are numbered by the record. Expected values: Rails 8.1.4, but
//! for the `autocomplete` of a hidden input, a setting's.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\nend\n")
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  validates :tag1, presence: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/new.html.erb", PAGE)
        .write(TEST, &REQUESTS.replace("WANT", WANT))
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
end
"##;

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def new
    @loan = Loan.new(name: "n")
    empty = Card.new(tag1: "")
    empty.valid?
    @cards = [Card.create!(id: 7, tag1: "a&b", late: true), empty]
  end
end
"##;

const PAGE: &str = r##"<% @cards.each do |card| %><%= fields_for "loan[cards][]", card do |f| %>
<p><%= f.label :tag1, "T" %><%= f.text_field :tag1 %><%= f.check_box :late %></p>
<p><%= f.object_name %>|<%= f.field_id(:tag1) %>|<%= f.object.tag1 %></p>
<p><%= f.radio_button :tag1, "x" %></p>
<% end %><% end %>
<%= fields_for "cards[]", @cards.first do |f| %><p><%= f.text_field :tag1 %></p><% end %>
<%= fields_for "a[b[]]", @cards.first do |f| %><p><%= f.text_field :tag1 %></p><% end %>
<%= fields_for "x&y[]", @cards.last do |f| %><p><%= f.text_field :tag1 %></p><% end %>
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  def sorted(html) = html.gsub(" autocomplete=\"off\"", "").gsub(/<(\w+) ([^>]*)>/) { "<#{$1} #{$2.scan(/[\w-]+="[^"]*"/).sort.join(" ")}>" }

  test "the fields are named and filled as Rails does" do
    Card.delete_all
    get "/loans/new"
    assert_response :success
    want = <<~HTML
WANT    HTML
    assert_equal sorted(want), sorted(response.body.scan(/<p>.*?<\/p>/).join("\n") + "\n")
  end
end
"##;

const WANT: &str = r##"      <p><label for="loan_cards_7_tag1">T</label><input type="text" value="a&amp;b" name="loan[cards][7][tag1]" id="loan_cards_7_tag1" /><input name="loan[cards][7][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" checked="checked" name="loan[cards][7][late]" id="loan_cards_7_late" /></p>
      <p>loan[cards][]|loan_cards__tag1|a&amp;b</p>
      <p><input type="radio" value="x" name="loan[cards][7][tag1]" id="loan_cards_7_tag1_x" /></p>
      <p><div class="field_with_errors"><label for="loan_cards__tag1">T</label></div><div class="field_with_errors"><input type="text" value="" name="loan[cards][][tag1]" id="loan_cards__tag1" /></div><input name="loan[cards][][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="loan[cards][][late]" id="loan_cards__late" /></p>
      <p>loan[cards][]|loan_cards__tag1|</p>
      <p><div class="field_with_errors"><input type="radio" value="x" name="loan[cards][][tag1]" id="loan_cards__tag1_x" /></div></p>
      <p><input type="text" value="a&amp;b" name="cards[7][tag1]" id="cards_7_tag1" /></p>
      <p><input type="text" value="a&amp;b" name="a[b][7][tag1]" id="a_b_7_tag1" /></p>
      <p><div class="field_with_errors"><input type="text" value="" name="x&amp;y[][tag1]" id="x_y__tag1" /></div></p>
"##;
