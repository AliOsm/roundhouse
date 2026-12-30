//! A form over a row of an STI base: the row's own class names its fields, unless the family keeps one `model_name`.
//! Expected markup: Rails 8.1.4, but for the `autocomplete` of a hidden input, a setting's.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/paper.rb", "class Paper < ApplicationRecord\nend\n")
        .write("app/models/memo.rb", "class Memo < Paper\nend\n")
        .write("app/models/papers/map.rb", "class Papers::Map < Paper\nend\n")
        .write("app/models/folder.rb", "class Folder < ApplicationRecord\nend\n")
        .write("app/models/binder.rb", "class Binder < Folder\n  def self.model_name\n    Folder.model_name\n  end\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/papers_controller.rb", CONTROLLER)
        .write("app/views/papers/index.html.erb", PAGE)
        .write(TEST, &REQUESTS.replace("WANT", WANT))
}

pub const TEST: &str = "test/controllers/papers_controller_test.rb";

const SCHEMA: &str = r##"ActiveRecord::Schema.define(version: 1) do
  create_table "papers" do |t|
    t.string "name"
    t.string "type"
    t.boolean "kept"
  end

  create_table "folders" do |t|
    t.string "name"
    t.string "type"
  end
end
"##;

const CONTROLLER: &str = r##"class PapersController < ApplicationController
  def index
    Memo.create!(id: 2, name: "o")
    Papers::Map.create!(id: 1, name: "m")
    Paper.create!(id: 4, name: "p")
    Binder.create!(id: 1, name: "b")
    @papers = Paper.order(:id)
    @folder = Folder.find(1)
  end
end
"##;

const PAGE: &str = r##"<% @papers.each do |paper| %>
<%= form_with(model: paper, url: "/x") do |f| %><p><%= f.label :name %><%= f.text_field :name %><%= f.check_box :kept %><%= f.object_name %> <%= f.field_id(:name) %></p><% end %>
<%= form_for(paper, url: "/x") do |f| %><p><%= f.text_field :name, class: "a" %></p><% end %>
<%= form_with(model: paper, scope: :sheet, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
<% end %>
<%= form_with(model: Paper.new, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
<%= form_with(model: @folder, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
"##;

const WANT: &str = r##"      <p><label for="papers_map_name">Name</label><input type="text" value="m" name="papers_map[name]" id="papers_map_name" /><input name="papers_map[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="papers_map[kept]" id="papers_map_kept" />papers_map papers_map_name</p>
      <p><input class="a" type="text" value="m" name="papers_map[name]" id="papers_map_name" /></p>
      <p><input type="text" value="m" name="sheet[name]" id="sheet_name" /></p>
      <p><label for="memo_name">Name</label><input type="text" value="o" name="memo[name]" id="memo_name" /><input name="memo[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="memo[kept]" id="memo_kept" />memo memo_name</p>
      <p><input class="a" type="text" value="o" name="memo[name]" id="memo_name" /></p>
      <p><input type="text" value="o" name="sheet[name]" id="sheet_name" /></p>
      <p><label for="paper_name">Name</label><input type="text" value="p" name="paper[name]" id="paper_name" /><input name="paper[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="paper[kept]" id="paper_kept" />paper paper_name</p>
      <p><input class="a" type="text" value="p" name="paper[name]" id="paper_name" /></p>
      <p><input type="text" value="p" name="sheet[name]" id="sheet_name" /></p>
      <p><input type="text" name="paper[name]" id="paper_name" /></p>
      <p><input type="text" value="b" name="folder[name]" id="folder_name" /></p>
"##;

const REQUESTS: &str = r##"require "test_helper"

class PapersControllerTest < ActionDispatch::IntegrationTest
  test "each row names its fields by its own class" do
    get "/papers"
    assert_response :success
    want = <<~HTML
WANT    HTML
    assert_equal sorted(want), sorted(response.body.scan(/<p>.*?<\/p>/).join("\n") + "\n")
    assert_equal ["edit_papers_map edit_papers_map_1", "edit_memo edit_memo_2", "edit_paper edit_paper_4"], response.body.scan(/<form class="([^"]*)" id="([^"]*)"/).map { |found| found.join(" ") }
  end

  private

  def sorted(html)
    html.gsub(/<(\w+)((?: [\w-]+="[^"]*")+)( ?\/?)>/) { "<#{$1} #{$2.scan(/[\w-]+="[^"]*"/).reject { |a| a.start_with?("autocomplete") }.sort.join(" ")}>" }
  end
end
"##;
