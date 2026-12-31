//! `turbo_frame_tag "x", **attrs do … end`: turbo-rails merges the id over the attributes. The test passes on Rails 8.1.4
//! with turbo-rails 2.0.23.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", ROUTES)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", CONTROLLER)
        .write("app/views/shelves/index.html.erb", INDEX)
        .write(TEST, ANSWERS)
}

const ROUTES: &str = r##"Rails.application.routes.draw do
  get "/shelves", to: "shelves#index"
end
"##;

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "shelves" do |t|
    t.string "name"
  end
end
"##;

const CONTROLLER: &str = r##"class ShelvesController < ApplicationController
  def index
    @shelf = Shelf.create!(name: "s")
    @attrs = { class: "wide", id: "no" }
  end
end
"##;

const INDEX: &str = r##"<% a = { class: "c", id: "no", data: { turbo_action: "advance" } } %>
<%= turbo_frame_tag "x", **a do %><b><%= params[:q] %></b><% end %>
<%= turbo_frame_tag "x", :y, **a %>
<%= turbo_frame_tag @shelf, :card, title: "t", **@attrs do %>z<% end %>
<%= turbo_frame_tag "plain", class: "c" do %>p<% end %>
<% none = nil %><%= turbo_frame_tag none, **a %>
<%= turbo_frame_tag ["p", "q"], **a %>
<%= turbo_frame_tag Shelf, **a %>
<%= turbo_frame_tag Shelf, :edit, **a %>
<%= turbo_frame_tag "w", **a do %><b>w</b><% "unused" %><% end %>
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "frames" do
    get "/shelves", params: { q: "<i>" }
    frames = response.body.scan(/<turbo-frame.*?<\/turbo-frame>/)
    assert_equal [
      '<turbo-frame class="c" id="x" data-turbo-action="advance"><b>&lt;i&gt;</b></turbo-frame>',
      '<turbo-frame class="c" id="x_y" data-turbo-action="advance"></turbo-frame>',
      %(<turbo-frame title="t" class="wide" id="card_shelf_#{Shelf.first.id}">z</turbo-frame>),
      '<turbo-frame class="c" id="plain">p</turbo-frame>',
      '<turbo-frame class="c" id="" data-turbo-action="advance"></turbo-frame>',
      '<turbo-frame class="c" id="p_q" data-turbo-action="advance"></turbo-frame>',
      '<turbo-frame class="c" id="new_shelf" data-turbo-action="advance"></turbo-frame>',
      '<turbo-frame class="c" id="edit_shelf" data-turbo-action="advance"></turbo-frame>',
      '<turbo-frame class="c" id="w" data-turbo-action="advance"><b>w</b></turbo-frame>'
    ], frames
  end
end
"##;
