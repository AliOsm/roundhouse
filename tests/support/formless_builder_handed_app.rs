//! The builder of a `fields_for` outside a form, handed to a partial and by that one to another. Expected values: Rails
//! 8.1.4, but for the `autocomplete` of a hidden input, a setting's.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"cards\" do |t|\n    t.string \"tag1\"\n    t.boolean \"late\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  validates :tag1, presence: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/new.html.erb", PAGE)
        .write("app/views/loans/_card.html.erb", "<p><%= f.label :tag1, title %><%= f.text_field :tag1, class: \"k\" %></p>\n<p><%= f.label :tag1 %><%= f.object.tag1 %></p>\n<%= render \"loans/kinds/late\", form: f %>\n")
        .write("app/views/loans/kinds/_late.html.erb", "<p><%= form.check_box :late %>|<%= form.object_name %></p>\n<p><%= form.label :late do %><b>L</b><% end %></p>\n")
        .write(TEST, &REQUESTS.replace("WANT", WANT))
}

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def new
    empty = Card.new(tag1: "")
    empty.valid?
    @card = Card.create!(tag1: "a&b", late: true)
    @cards = [@card, empty]
  end
end
"##;

const PAGE: &str = r##"<% @cards.each_with_index do |card, i| %><%= fields_for "loan[cards_attributes][#{i}]", card do |f| %><%= render "loans/card", f: f, title: "T#{i}" %><% end %><% end %>
<%= fields_for :card, @card do |g| %><%= render partial: "loans/card", locals: { f: g, title: "S" } %><% end %>
"##;

const REQUESTS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  def sorted(html) = html.gsub(" autocomplete=\"off\"", "").gsub(/<(\w+) ([^>]*)>/) { "<#{$1} #{$2.scan(/[\w-]+="[^"]*"/).sort.join(" ")}>" }

  test "both partials write the fields as if they were in the page" do
    get "/loans/new"
    assert_response :success
    assert_equal sorted(<<~HTML), sorted(response.body.scan(/<p>.*?<\/p>/).join("\n") + "\n")
WANT    HTML
  end
end
"##;

const WANT: &str = r##"      <p><label for="loan_cards_attributes_0_tag1">T0</label><input class="k" type="text" value="a&amp;b" name="loan[cards_attributes][0][tag1]" id="loan_cards_attributes_0_tag1" /></p>
      <p><label for="loan_cards_attributes_0_tag1">Tag1</label>a&amp;b</p>
      <p><input name="loan[cards_attributes][0][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" checked="checked" name="loan[cards_attributes][0][late]" id="loan_cards_attributes_0_late" />|loan[cards_attributes][0]</p>
      <p><label for="loan_cards_attributes_0_late"><b>L</b></label></p>
      <p><div class="field_with_errors"><label for="loan_cards_attributes_1_tag1">T1</label></div><div class="field_with_errors"><input class="k" type="text" value="" name="loan[cards_attributes][1][tag1]" id="loan_cards_attributes_1_tag1" /></div></p>
      <p><div class="field_with_errors"><label for="loan_cards_attributes_1_tag1">Tag1</label></div></p>
      <p><input name="loan[cards_attributes][1][late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="loan[cards_attributes][1][late]" id="loan_cards_attributes_1_late" />|loan[cards_attributes][1]</p>
      <p><label for="loan_cards_attributes_1_late"><b>L</b></label></p>
      <p><label for="card_tag1">S</label><input class="k" type="text" value="a&amp;b" name="card[tag1]" id="card_tag1" /></p>
      <p><label for="card_tag1">Tag1</label>a&amp;b</p>
      <p><input name="card[late]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" checked="checked" name="card[late]" id="card_late" />|card</p>
      <p><label for="card_late"><b>L</b></label></p>
"##;
