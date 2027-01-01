//! `render partial: kind` over names the template itself writes out: a list its block goes over, a local's own values,
//! and a name from the root of the views (`"/desks/kinds/#{…}"`). Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"readers\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/desks_controller.rb", DESKS)
        .write("app/views/desks/listed.html.erb", LISTED)
        .write("app/views/desks/counted.html.erb", COUNTED)
        .write("app/views/desks/chosen.html.erb", CHOSEN)
        .write("app/views/desks/rooted.html.erb", ROOTED)
        .write("app/views/desks/_wide.html.erb", "<p>wide<%= local_assigns[:at] %></p>\n")
        .write("app/views/desks/_slim.html.erb", "<p>slim<%= local_assigns[:at] %></p>\n")
        .write("app/views/desks/kinds/_wide.html.erb", "<p>kind wide <%= at %></p>\n")
        .write("app/views/desks/kinds/_slim.html.erb", "<p>kind slim <%= at %></p>\n")
        .write("config/routes.rb", ROUTES)
        .write("test/controllers/desks_controller_test.rb", TEST)
}

const DESKS: &str = r##"class DesksController < ApplicationController
  def listed
  end

  def counted
  end

  def chosen
    @big = params[:big] == "1"
  end

  def rooted
    @kind = params[:kind]
  end
end
"##;

const LISTED: &str = r##"<% %w[slim wide].each do |kind| %><%= render partial: kind %><% end %>
<% %w[slim wide].each do |kind| %><%= render kind, at: 1 %><% end %>
"##;

const COUNTED: &str = r##"<% kinds = %w[slim wide] %>
<% kinds.each.with_index do |kind, i| %><%= render partial: kind, locals: { at: i } %><% end %>
<% kinds.each_with_index do |name, i| %><%= render partial: name, locals: { at: i + 5 } %><% end %>
<p>of <%= kinds.size %></p>
"##;

const CHOSEN: &str = r##"<% kind = "slim" %>
<% kind = "desks/wide" if @big %>
<%= render partial: kind, locals: { at: 3 } %>
"##;

const ROOTED: &str = r##"<%= render partial: "/desks/kinds/#{@kind}", locals: { at: 4 } %>
<%= render partial: "/desks/slim" %>
"##;

const ROUTES: &str = r##"Rails.application.routes.draw do
  get "/listed", to: "desks#listed"
  get "/counted", to: "desks#counted"
  get "/chosen", to: "desks#chosen"
  get "/rooted", to: "desks#rooted"
end
"##;

const TEST: &str = r##"require "test_helper"

class DesksControllerTest < ActionDispatch::IntegrationTest
  def words
    response.body.gsub(/<[^>]*>/, " ").split.join(" ")
  end

  test "each name of a list is rendered" do
    get "/listed"
    assert_equal "slim wide slim1 wide1", words
  end

  test "a list held in a local, by each.with_index and each_with_index" do
    get "/counted"
    assert_equal "slim0 wide1 slim5 wide6 of 2", words
  end

  test "a local's own values" do
    get "/chosen", params: { big: "1" }
    assert_equal "wide3", words
    get "/chosen", params: { big: "0" }
    assert_equal "slim3", words
  end

  test "a name from the root of the views" do
    get "/rooted", params: { kind: "wide" }
    assert_equal "kind wide 4 slim", words
    get "/rooted", params: { kind: "slim" }
    assert_equal "kind slim 4 slim", words
  end
end
"##;
