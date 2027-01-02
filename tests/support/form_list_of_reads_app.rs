//! A partial's form handed a list naming a read chain (`[:desk, current_reader.card]`), beside an object that renders
//! itself and whose argument only ends like the partial's name.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/cards_controller_test.rb";
pub const ANSWERS: &str = r##"require "test_helper"

class CardsControllerTest < ActionDispatch::IntegrationTest
  test "each page's list names its record" do
    reader = Reader.create!(name: "r")
    card = Card.create!(reader_id: reader.id, label: "c")
    get "/cards/#{card.id}/edit"
    assert_select "form[action='/own'] input[name='card[label]'][value=c]", 1
    get "/desk/cards/#{card.id}/edit"
    assert_select "form[action='/desk/cards/#{card.id}'] input[name='card[label]'][value=c]", 1
    assert_select "input[name=_method][value=patch]", 1
    get "/cards/#{card.id}"
    assert_select "b", text: "list-form", count: 1
  end
end
"##;

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :cards, only: [:show, :edit, :update]\n  namespace :desk do\n    resources :cards, only: [:edit, :update]\n  end\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define(version: 1) do\n  create_table \"readers\" do |t|\n    t.string \"name\"\n  end\n\n  create_table \"cards\" do |t|\n    t.integer \"reader_id\"\n    t.string \"label\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/reader.rb", "class Reader < ApplicationRecord\n  has_one :card\nend\n")
        .write("app/models/card.rb", "class Card < ApplicationRecord\n  belongs_to :reader\nend\n")
        .write("app/models/badge.rb", "class Badge\n  def initialize(id:)\n    @id = id\n  end\n\n  def render_in(_view_context)\n    ActiveSupport::SafeBuffer.new(\"<b>list-form</b>\")\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  helper_method :current_reader\n\n  private\n\n  def current_reader\n    @current_reader ||= Reader.first\n  end\nend\n")
        .write("app/controllers/cards_controller.rb", "class CardsController < ApplicationController\n  def show\n  end\n\n  def edit\n    @card = Card.find(params[:id])\n  end\nend\n")
        .write("app/controllers/desk/cards_controller.rb", "class Desk::CardsController < ApplicationController\n  def edit\n  end\nend\n")
        .write("app/views/cards/show.html.erb", "<%= render Badge.new(id: \"list-form\") %>\n")
        .write("app/views/cards/edit.html.erb", "<%= render \"shared/form\", model: [@card], url: \"/own\" %>\n")
        .write("app/views/desk/cards/edit.html.erb", "<%= render \"shared/form\", model: [:desk, current_reader.card], url: desk_card_path(current_reader.card) %>\n")
        .write("app/views/shared/_form.html.erb", "<%= form_with model: model, url: url do |f| %>\n  <%= f.text_field :label %>\n<% end %>\n")
        .write(TEST, ANSWERS)
}
