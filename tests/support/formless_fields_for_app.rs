//! `fields_for` outside a form's builder: named by a String the page works out, by a Symbol and by the record alone, over a
//! record, nil and nothing. Expected values: Rails 8.1.4, but for the `autocomplete` of a hidden input, a setting's.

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
    @cards = [Card.create!(tag1: "a&b", late: true), empty]
  end
end
"##;

const PAGE: &str = r##"<% @cards.each_with_index do |card, i| %><%= fields_for "loan[cards_attributes][#{i}]", card do |f| %>
<p><%= f.label :tag1, "T" %><%= f.text_field :tag1, class: "k" %></p>
<p><%= f.check_box :late %><%= f.hidden_field :id %></p>
<p><%= f.object_name %>|<%= f.object.tag1 %>|<%= f.object_name %></p>
<p><%= f.label :late do %><b>L</b><% end %></p>
<% end %><% end %>
<%= fields_for :card, @cards.first do |f| %><p><%= f.text_field :tag1 %><%= f.label :tag1 %></p><% end %>
<%= fields_for @cards.last do |f| %><p><%= f.text_field :tag1 %></p><% end %>
<%= fields_for :card, @cards.find { |card| card.tag1 == "none" } do |f| %><p><%= f.label :tag1, "T" %><%= f.text_field :tag1 %></p><% end %>
<%= fields_for "other[a&b]", @cards.first do |f| %><p><%= f.text_field :tag1 %></p><% end %>
<%= fields_for :query do |f| %><p><%= f.text_field :q, value: "v" %><%= f.check_box :late %></p><% end %>
<%= form_with(model: @loan, url: "/loans") do |form| %><%= fields_for :card, @cards.first do |f| %><p><%= f.text_field :tag1 %><%= form.text_field :name %></p><% end %><% end %>
<%= fields_for :outer, @cards.first do |f| %><%= fields_for :inner, @cards.last do |f| %><p><%= f.text_field :tag1 %></p><% end %><p><%= f.text_field :tag1 %></p><% end %>
<%= fields_for :card, @cards.first do |f| %><p><%= f.submit %></p><% end %>
<%= fields_for :card, @cards.last do |f| %><p><%= f.submit %><%= f.button %></p><% end %>
<%= fields_for :query do |f| %><p><%= f.submit %></p><% end %>
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  def sorted(html) = html.gsub(" autocomplete=\"off\"", "").gsub(/<(\w+) ([^>]*)>/) { "<#{$1} #{$2.scan(/[\w-]+="[^"]*"/).sort.join(" ")}>" }

  test "the fields are named and filled as Rails does" do
    Card.delete_all
    get "/loans/new"
    assert_response :success
    first = Card.first.id
    want = <<~HTML
WANT    HTML
    assert_equal sorted(want.gsub('value="1" name="loan[cards_attributes][0][id]"', "value=\"#{first}\" name=\"loan[cards_attributes][0][id]\"")), sorted(response.body.scan(/<p>.*?<\/p>/).join("\n") + "\n")
  end
end
"##;

const WANT: &str = r##"      <p><label for="loan_cards_attributes_0_tag1">T</label><input class="k" type="text" value="a&amp;b" name="loan[cards_attributes][0][tag1]" id="loan_cards_attributes_0_tag1" /></p>
      <p><input name="loan[cards_attributes][0][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" checked="checked" name="loan[cards_attributes][0][late]" id="loan_cards_attributes_0_late" /><input autocomplete="off" type="hidden" value="1" name="loan[cards_attributes][0][id]" id="loan_cards_attributes_0_id" /></p>
      <p>loan[cards_attributes][0]|a&amp;b|loan[cards_attributes][0]</p>
      <p><label for="loan_cards_attributes_0_late"><b>L</b></label></p>
      <p><div class="field_with_errors"><label for="loan_cards_attributes_1_tag1">T</label></div><div class="field_with_errors"><input class="k" type="text" value="" name="loan[cards_attributes][1][tag1]" id="loan_cards_attributes_1_tag1" /></div></p>
      <p><input name="loan[cards_attributes][1][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="loan[cards_attributes][1][late]" id="loan_cards_attributes_1_late" /><input autocomplete="off" type="hidden" name="loan[cards_attributes][1][id]" id="loan_cards_attributes_1_id" /></p>
      <p>loan[cards_attributes][1]||loan[cards_attributes][1]</p>
      <p><label for="loan_cards_attributes_1_late"><b>L</b></label></p>
      <p><input type="text" value="a&amp;b" name="card[tag1]" id="card_tag1" /><label for="card_tag1">Tag1</label></p>
      <p><div class="field_with_errors"><input type="text" value="" name="card[tag1]" id="card_tag1" /></div></p>
      <p><label for="card_tag1">T</label><input type="text" name="card[tag1]" id="card_tag1" /></p>
      <p><input type="text" value="a&amp;b" name="other[a&amp;b][tag1]" id="other_a_b_tag1" /></p>
      <p><input value="v" type="text" name="query[q]" id="query_q" /><input name="query[late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="query[late]" id="query_late" /></p>
      <p><input type="text" value="a&amp;b" name="card[tag1]" id="card_tag1" /><input type="text" value="n" name="loan[name]" id="loan_name" /></p>
      <p><div class="field_with_errors"><input type="text" value="" name="inner[tag1]" id="inner_tag1" /></div></p>
      <p><input type="text" value="a&amp;b" name="outer[tag1]" id="outer_tag1" /></p>
      <p><input type="submit" name="commit" value="Update Card" data-disable-with="Update Card" /></p>
      <p><input type="submit" name="commit" value="Create Card" data-disable-with="Create Card" /><button name="button" type="submit">Create Card</button></p>
      <p><input type="submit" name="commit" value="Save Query" data-disable-with="Save Query" /></p>
"##;
