//! Kaminari's `paginate` over the gem's own templates and the app's, with the options it passes them. The test passes on
//! Rails 8.1.4 with kaminari 1.2.2.

use super::emit_and_run::{Overlay, empty_app};

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";
const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    kaminari (1.2.2)\n      kaminari-core (= 1.2.2)\n    kaminari-core (1.2.2)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  kaminari\n";

pub fn app() -> Overlay {
    empty_app()
        .write("Gemfile.lock", LOCK)
        .write("config/routes.rb", ROUTES)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/shelf.rb", "class Shelf < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/shelves_controller.rb", CONTROLLER)
        .write("app/views/shelves/index.html.erb", INDEX)
        .write("app/views/shelves/short.html.erb", SHORT)
        .write("app/views/shelves/_footer.html.erb", FOOTER)
        .write("app/views/shelves/list.html.erb", LIST)
        .write("app/views/kaminari/short/_paginator.html.erb", SHORTPAGINATOR)
        .write("app/views/kaminari/short/_prev_page.html.erb", SHORTPREV)
        .write("app/views/kaminari/short/_next_page.html.erb", SHORTNEXT)
        .write(TEST, ANSWERS)
}

const ROUTES: &str = r##"Rails.application.routes.draw do
  get "/shelves", to: "shelves#index"
  get "/shelves/short", to: "shelves#short"
  get "/shelves/list", to: "shelves#list"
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
    @shelves = Shelf.order(:id).page(params[:page]).per(2)
  end

  def short
    @shelves = Shelf.order(:id).page(params[:at]).per(2)
  end

  def list
    @names = Kaminari.paginate_array(Shelf.order(:id).pluck(:name)).page(params[:page]).per(10)
  end
end
"##;

const INDEX: &str = r##"<% @shelves.each do |shelf| %>
<b><%= shelf.name %></b>
<% end %>
<%= paginate @shelves %>
"##;

const SHORT: &str = r##"<%= render partial: "footer", locals: { pager: @shelves } %>
"##;

const FOOTER: &str = r##"<%= paginate pager, theme: "short", param_name: :at, remote: true, label: "Shelves", params: { sort: "name", old: nil } %>
"##;

const LIST: &str = r##"<%= paginate @names, window: 1, outer_window: 1 %>
"##;

const SHORTPAGINATOR: &str = r##"<%= paginator.render do %>
  <ul title="<%= label %>">
    <%= prev_page_tag %>
    <li><%= current_page %> of <%= total_pages %>, <%= per_page %> each</li>
    <%= next_page_tag %>
  </ul>
<% end %>
"##;

const SHORTPREV: &str = r##"<li class="prev"><%= link_to_unless current_page.first?, "back", url, rel: "prev", remote: remote %></li>
"##;

const SHORTNEXT: &str = r##"<li class="next">
  <% if current_page.last? %>
    <i>end of <%= label %></i>
  <% else %>
    <%= link_to "on", url, rel: "next", remote: remote %>
  <% end %>
</li>
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  def shown
    response.body.gsub(/\s+/, " ").gsub("> <", "><").strip
  end

  test "one page shows no links" do
    2.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves"
    assert_equal "<b>s0</b><b>s1</b>", shown[/<b>.*<\/b>/]
    assert_not_includes shown, "<nav"
  end

  test "the gem's own templates" do
    30.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves"
    assert_equal <<~HTML.gsub("\n", ""), shown[/<nav.*<\/nav>/]
      <nav class="pagination" role="navigation" aria-label="pager">
      <span class="page current"> 1 </span>
      <span class="page"><a rel="next" href="/shelves?page=2">2</a></span>
      <span class="page"><a href="/shelves?page=3">3</a></span>
      <span class="page"><a href="/shelves?page=4">4</a></span>
      <span class="page"><a href="/shelves?page=5">5</a></span>
      <span class="page gap">&hellip;</span>
      <span class="next"><a rel="next" href="/shelves?page=2">Next &rsaquo;</a></span>
      <span class="last"><a href="/shelves?page=15">Last &raquo;</a></span>
      </nav>
    HTML
    get "/shelves", params: { page: 8, tags: ["a", "b"], name: "x&y" }
    assert_equal ["/shelves?name=x%26y&amp;tags%5B%5D=a&amp;tags%5B%5D=b", "/shelves?name=x%26y&amp;page=7&amp;tags%5B%5D=a&amp;tags%5B%5D=b"], shown[/<nav.*<\/nav>/].scan(/href="([^"]*)"/).flatten.first(2)
    assert_equal ["4", "5", "6", "7", "8", "9", "10", "11", "12"], shown.scan(/<span class="page(?: current)?">(?:<a[^>]*>)? ?(\d+)/).flatten
    assert_equal 2, shown.scan("page gap").size
    get "/shelves", params: { page: 2 }
    assert_includes shown, '<span class="page"><a rel="prev" href="/shelves">1</a></span>'
    get "/shelves", params: { page: 99 }
    assert_not_includes shown, "Next"
  end

  test "a theme of the app's, and what the call hands it" do
    6.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves/short", params: { at: 2, old: "1", kind: "k" }
    assert_equal '<ul title="Shelves"><li class="prev"><a rel="prev" data-remote="true" href="/shelves/short?kind=k&amp;sort=name">back</a></li><li>2 of 3, 2 each</li><li class="next"><a rel="next" data-remote="true" href="/shelves/short?at=3&amp;kind=k&amp;sort=name">on</a></li></ul>', shown[/<ul.*<\/ul>/]
    get "/shelves/short", params: { at: 3 }
    assert_includes shown, '<li class="next"><i>end of Shelves</i></li>'
    get "/shelves/short"
    assert_includes shown, '<li class="prev">back</li><li>1 of 3, 2 each</li>'
  end

  test "a list, with windows of its own" do
    100.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves/list", params: { page: 5 }
    assert_equal ["1", "gap", "4", "5", "6", "gap", "10"], shown.scan(/<span class="page([^"]*)">(?:<a[^>]*>)? ?([^< ]+)/).map { |kind, text| kind == " gap" ? "gap" : text }
  end
end
"##;
