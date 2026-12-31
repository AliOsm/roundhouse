//! `options_for_select(list, selected: "a", disabled: ["b"])` in a form's select. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/loans_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :loans, only: [:new, :create]\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/loan.rb", "class Loan < ApplicationRecord\n  STATES = [\"open\", \"late\", \"closed\"]\nend\n")
        .write("app/models/desk.rb", "class Desk < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/loans_controller.rb", CONTROLLER)
        .write("app/views/loans/new.html.erb", PAGE)
        .write(TEST, ANSWERS)
}

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "loans" do |t|
    t.string "state"
    t.string "note"
    t.integer "desk_id"
  end
  create_table "desks" do |t|
    t.string "name"
  end
end
"##;

const CONTROLLER: &str = r##"class LoansController < ApplicationController
  def new
    @loan = Loan.new(state: "late")
    @desks = Desk.order(:id)
    @closed = ["1", "3"]
    @queue = ["late", "open", "lost"]
  end
end
"##;

const PAGE: &str = r##"<%= form_with model: @loan do |f| %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"]], selected: @loan.state), {}, { class: "x" } %>
<%= f.select :state, options_for_select([["None", ""], ["Late", "late"]], selected: @loan.note) %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"], ["Lost", "lost"]], selected: "open", disabled: ["late", "lost"]) %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"]], disabled: @loan.state) %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"]], { selected: :open }), include_blank: true %>
<%= f.select :state, options_for_select(["open", "late"], "selected" => ["open", "late"]), {}, multiple: true %>
<%= f.select :state, options_for_select(Loan::STATES, selected: @loan.state, disabled: "open") %>
<%= f.select :desk_id, options_for_select(@desks.map { |desk| [desk.name, desk.id] }, selected: 2, disabled: @closed) %>
<%= f.select :desk_id, options_from_collection_for_select(@desks, :id, :name, selected: 3, disabled: [1]) %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"]], "late") %>
<%= f.select :state, options_for_select([["Open", "open"], ["Late", "late"], ["Lost", "lost"]], disabled: @queue.shift, selected: @queue.shift) %>
<%= f.select :desk_id, options_from_collection_for_select(@desks, :id, :name, selected: 2, disabled: proc { |desk| desk.name == "North" }) %>
<%= f.select :desk_id, options_from_collection_for_select(@desks, :id, :name, disabled: lambda { |desk| desk.id > 2 }) %>
<% end %>
"##;

const ANSWERS: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "the choices are marked" do
    ["North", "South", "East"].each { |name| Desk.create!(name: name) }
    get "/loans/new"
    marks = response.body.scan(/<select.*?<\/select>/m).map do |select|
      select.scan(/<option(.*?)>/m).flatten.map(&:strip)
    end
    assert_equal WANT, marks
  end

  ON = ' selected="selected"'
  OFF = ' disabled="disabled"'
  def self.marked(*list) = list.map { |marks, value| "#{marks} value=\"#{value}\"".strip }
  WANT = [
    marked(["", "open"], [ON, "late"]),
    marked(["", ""], ["", "late"]),
    marked([ON, "open"], [OFF, "late"], [OFF, "lost"]),
    marked(["", "open"], [OFF, "late"]),
    ['value="" label=" "'] + marked([ON, "open"], ["", "late"]),
    marked([ON, "open"], [ON, "late"]),
    marked([OFF, "open"], [ON, "late"], ["", "closed"]),
    marked([OFF, 1], [ON, 2], [OFF, 3]),
    marked([OFF, 1], ["", 2], [ON, 3]),
    marked(["", "open"], [ON, "late"]),
    marked([ON, "open"], [OFF, "late"], ["", "lost"]),
    marked([OFF, 1], [ON, 2], ["", 3]),
    marked(["", 1], ["", 2], [OFF, 3])
  ]
end
"##;
