//! `permit(:title, :due).merge(user_id: 7)` with `due` sent by a date select (`due(1i)`): where the same keys are
//! also permitted without a merge, the chain is read as an attribute Hash, which held the parts' text and not the date,
//! so the date was lost with no error. The answers are Rails 8.1.4's.
#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "notes", force: :cascade do |t|
    t.string "title"
    t.integer "user_id"
    t.date "due"
    t.datetime "starts_at"
  end
end
"#;

const CONTROLLER: &str = r##"class NotesController < ApplicationController
  def create = show(Note.new(note_params.merge(user_id: 7)))

  def update
    note = Note.create!(title: "Old", user_id: 1, due: "2020-01-02", starts_at: "2020-01-02 03:04:00")
    note.update(note_params)
    show(note)
  end

  def merged
    note = Note.create!(title: "Old", user_id: 1, due: "2020-01-02", starts_at: "2020-01-02 03:04:00")
    note.update!(note_params.merge(user_id: 7))
    show(note)
  end

  def written = show(Note.new(params.require(:note).permit(:title, :due, :starts_at).merge(user_id: 7)))

  def replaced = show(Note.new(note_params.merge(title: "Server")))

  private

  def note_params = params.require(:note).permit(:title, :due, :starts_at)

  def show(note)
    at = note.starts_at
    render plain: "#{note.title} #{note.user_id.inspect} #{note.due} #{at ? at.strftime("%Y-%m-%d %H:%M") : "none"}"
  end
end
"##;

const REQUESTS: &str = r##"
sent = {
  "full" => ["2024", "5", "6", "2024", "5", "6", "7", "8"],
  "blank" => ["", "", "", "", "", "", "", ""]
}
want = {
  "full create" => "T 7 2024-05-06 2024-05-06 07:08",
  "full update" => "T 1 2024-05-06 2024-05-06 07:08",
  "full merged" => "T 7 2024-05-06 2024-05-06 07:08",
  "full written" => "T 7 2024-05-06 2024-05-06 07:08",
  "full replaced" => "Server nil 2024-05-06 2024-05-06 07:08",
  "blank create" => "T 7  none",
  "blank update" => "T 1  none",
  "blank merged" => "T 7  none",
  "blank written" => "T 7  none",
  "blank replaced" => "Server nil  none"
}
bad = []
sent.each do |name, v|
  %w[create update merged written replaced].each do |action|
    body = "note[title]=T&note[user_id]=99"
    (1..3).each { |i| body += "&note[due(#{i}i)]=#{v[i - 1]}" }
    (1..5).each { |i| body += "&note[starts_at(#{i}i)]=#{v[i + 2]}" }
    env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => "/#{action}", "QUERY_STRING" => "", "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }
    _status, _headers, out = Main.run_rack(env)
    got = out.each.to_a.join
    bad << "#{name} #{action}: #{got}" unless got == want["#{name} #{action}"]
  end
end
raise bad.join("\n") unless bad.empty?
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
        .write("app/controllers/notes_controller.rb", CONTROLLER)
        .write("config/routes.rb", &format!(
            "Rails.application.routes.draw do\n{}end\n",
            ["create", "update", "merged", "written", "replaced"].map(|a| format!("  post \"/{a}\", to: \"notes#{a}\"\n")).concat(),
        ))
}

#[test]
fn a_date_select_beside_a_merge_keeps_its_date() {
    app().run_ruby(REQUESTS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_date_select_beside_a_merge_keeps_its_date_on_spinel() {
    app()
        .run_spinel_with_db(
            r##"
[:create, :merged, :written].each do |action|
  c = NotesController.new
  c.params = { "note" => { "title" => "T", "due(1i)" => "2024", "due(2i)" => "5", "due(3i)" => "6" } }
  c.process_action(action)
  raise "#{action}: #{c.response_body}" unless c.response_body.start_with?("T 7 2024-05-06 ")
end
puts "dated"
"##,
        )
        .assert_passes();
}
