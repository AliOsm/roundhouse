//! A form over a row of an STI base: the row's own class names its fields, unless the family keeps one `model_name`.
//! Expected markup: Rails 8.1.4, less the wording of labels and buttons, but for the `autocomplete` of a hidden input, a setting's.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :papers\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/paper.rb", "class Paper < ApplicationRecord\nend\n")
        .write("app/models/memo.rb", "class Memo < Paper\nend\n")
        .write("app/models/papers/map.rb", "class Papers::Map < Paper\nend\n")
        .write("app/models/html_note.rb", "class HTMLNote < Paper\nend\n")
        .write("config/locales/en.yml", LOCALE)
        .write("app/models/filed.rb", "class Filed < ApplicationRecord\n  self.abstract_class = true\n\n  def self.model_name\n    ActiveModel::Name.new(self, nil, \"Folder\")\n  end\nend\n")
        .write("app/models/tray.rb", "class Tray < Filed\n  self.table_name = \"trays\"\nend\n")
        .write("app/models/box.rb", "class Box < Tray\nend\n")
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

  create_table "trays" do |t|
    t.string "name"
    t.string "type"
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
    HTMLNote.create!(id: 5, name: "h")
    Binder.create!(id: 1, name: "b")
    @papers = Paper.order(:id)
    Box.create!(id: 1, name: "t")
    @folder = Folder.find(1)
    @tray = Tray.find(1)
  end
end
"##;

const PAGE: &str = r##"<% @papers.each do |paper| %>
<%= form_with(model: paper, url: "/x") do |f| %><p><%= f.label :name %><%= f.text_field :name %><%= f.check_box :kept %><%= f.object_name %> <%= f.field_id(:name) %> <%= f.submit %></p><% end %>
<%= form_for(paper, url: "/x") do |f| %><p><%= f.text_field :name, class: "a" %></p><% end %>
<%= form_with(model: paper, scope: :sheet, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
<% end %>
<%= form_with(model: Paper.new, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
<%= form_with(model: @folder, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
<%= form_with(model: @tray, url: "/x") do |f| %><p><%= f.text_field :name %></p><% end %>
"##;

const WANT: &str = r##"      <p><label for="papers_map_name">Name</label><input type="text" value="m" name="papers_map[name]" id="papers_map_name" /><input name="papers_map[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="papers_map[kept]" id="papers_map_kept" />papers_map papers_map_name <input type="submit" name="commit" value="Update Map" data-disable-with="Update Map" /></p>
      <p><input class="a" type="text" value="m" name="papers_map[name]" id="papers_map_name" /></p>
      <p><input type="text" value="m" name="sheet[name]" id="sheet_name" /></p>
      <p><label for="memo_name">Name</label><input type="text" value="o" name="memo[name]" id="memo_name" /><input name="memo[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="memo[kept]" id="memo_kept" />memo memo_name <input type="submit" name="commit" value="Update Memo" data-disable-with="Update Memo" /></p>
      <p><input class="a" type="text" value="o" name="memo[name]" id="memo_name" /></p>
      <p><input type="text" value="o" name="sheet[name]" id="sheet_name" /></p>
      <p><label for="paper_name">Title</label><input type="text" value="p" name="paper[name]" id="paper_name" /><input name="paper[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="paper[kept]" id="paper_kept" />paper paper_name <input type="submit" name="commit" value="Keep Paper" data-disable-with="Keep Paper" /></p>
      <p><input class="a" type="text" value="p" name="paper[name]" id="paper_name" /></p>
      <p><input type="text" value="p" name="sheet[name]" id="sheet_name" /></p>
      <p><label for="html_note_name">Name</label><input type="text" value="h" name="html_note[name]" id="html_note_name" /><input name="html_note[kept]" type="hidden" value="0" autocomplete="off" /><input type="checkbox" value="1" name="html_note[kept]" id="html_note_kept" />html_note html_note_name <input type="submit" name="commit" value="Update Html note" data-disable-with="Update Html note" /></p>
      <p><input class="a" type="text" value="h" name="html_note[name]" id="html_note_name" /></p>
      <p><input type="text" value="h" name="sheet[name]" id="sheet_name" /></p>
      <p><input type="text" name="paper[name]" id="paper_name" /></p>
      <p><input type="text" value="b" name="folder[name]" id="folder_name" /></p>
      <p><input type="text" value="t" name="folder[name]" id="folder_name" /></p>
"##;

const REQUESTS: &str = r##"require "test_helper"

class PapersControllerTest < ActionDispatch::IntegrationTest
  test "each row names its fields by its own class" do
    get "/papers"
    assert_response :success
    want = <<~HTML
WANT    HTML
    assert_equal sorted(want), sorted(response.body.scan(/<p>.*?<\/p>/).join("\n") + "\n")
    # A base row's own wording: a subclass's, translated by its own name in Rails, is the base's here.
    assert_includes response.body, %(<label for="paper_name">Title</label>)
    assert_includes response.body, %(value="Keep Paper")
    assert_equal ["edit_papers_map edit_papers_map_1", "edit_memo edit_memo_2", "edit_paper edit_paper_4", "edit_html_note edit_html_note_5"], response.body.scan(/<form class="([^"]*)" id="([^"]*)"/).map { |found| found.join(" ") }
  end

  private

  def sorted(html)
    html = html.gsub(/(<label[^>]*>)[^<]*/) { $1 }.gsub(/<input type="submit"[^>]*>/, "")
    html.gsub(/<(\w+)((?: [\w-]+="[^"]*")+)( ?\/?)>/) { "<#{$1} #{$2.scan(/[\w-]+="[^"]*"/).reject { |a| a.start_with?("autocomplete") }.sort.join(" ")}>" }
  end
end
"##;

const LOCALE: &str = r##"en:
  helpers:
    label:
      paper:
        name: "Title"
    submit:
      paper:
        update: "Keep %{model}"
"##;
