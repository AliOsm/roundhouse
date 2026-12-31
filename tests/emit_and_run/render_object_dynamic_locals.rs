//! `render partial:, object:, locals: @opts`: Rails' answers, from Action View 8.1.4.

use super::emit_and_run;

const PAGE: &str = "<%= render partial: \"shared/card\", object: @note, locals: @opts %>
<%= render partial: \"shared/card\", object: @note, as: :item, locals: @named %>
<%= render partial: \"shared/card\", object: @note, locals: @clash %>
<%= render partial: \"notes/note\", object: @note, locals: @mark %>
<%= render partial: \"shared/card\", object: @note, locals: { label: \"literal\" } %>
<%= render partial: \"shared/card\", object: @note, locals: @missing %>
";

const CONTROLLER: &str = "class NotesController < ApplicationController
  def show
    @note = Note.new(title: \"T1\")
    @opts = { label: \"dyn\" }
    @named = { card: Note.new(title: \"T2\"), label: \"two\" }
    @clash = { card: Note.new(title: \"T3\"), label: \"three\" }
    @mark = { mark: \"+\" }
    @missing = nil
  end
end
";

const SCRIPT: &str = r#"
_status, _headers, body = Main.run_rack({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/show", "QUERY_STRING" => "", "rack.input" => StringIO.new("") })
got = body.each.to_a.join.scan(/<p>(.*?)<\/p>/).flatten
want = ["T1-dyn-none", "T2-two-T1", "T1-three-none", "T1", "T1-literal-none", "T1-none-none"]
raise got.inspect unless got == want
puts "object with dynamic locals passed"
"#;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema.define do\n  create_table \"notes\", force: :cascade do |t|\n    t.string \"title\"\n  end\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/notes_controller.rb", CONTROLLER)
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/show\", to: \"notes#show\"\nend\n")
        .write("app/views/notes/show.html.erb", PAGE)
        .write("app/views/shared/_card.html.erb", "<%# locals: (card:, label: \"none\", item: nil) %>\n<p><%= card.title %>-<%= label %>-<%= item ? item.title : \"none\" %></p>\n")
        .write("app/views/notes/_note.html.erb", "<p><%= note.title %></p>\n")
}

#[test]
fn an_object_joins_locals_known_only_when_they_run() {
    app().run_ruby(SCRIPT).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_object_joins_locals_known_only_when_they_run_on_spinel() {
    app().run_spinel(SCRIPT).assert_passes();
}
