//! More than one `.merge(k: v)` on a permit chain, and a merge under
//! `.compact` or `.reverse_merge`.
//!
//! Only the outermost merge's values were written. An earlier key was
//! still a field of the synthesized params class, so the value the client
//! sent for it (`note[user_id]=99`) was assigned where Rails assigns the
//! server's. With a bare permit of the same keys elsewhere in the app the
//! chain was converted to a Hash twice, a `NoMethodError`. Such a chain
//! written in `update` raised too on a model with a `belongs_to`; a helper
//! that ends in `reverse_merge` still has to reach a finder as a Hash.
//!
//! Every answer below is what Rails 8.1.4 gives for the same controller.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "notes", force: :cascade do |t|
    t.string "title"
    t.string "state"
    t.integer "user_id"
    t.string "ip"
    t.integer "size"
    t.date "due"
  end
  create_table "users", force: :cascade do |t|
    t.string "name"
  end
end
"#;

const CONTROLLER: &str = r##"class NotesController < ApplicationController
  def two = show(Note.new(params.require(:note).permit(:title).merge(user_id: 7).merge(ip: "1.1")))

  def expected = show(Note.new(params.expect(note: [:title]).merge(user_id: 7).merge(ip: "1.1")))

  def repeated = show(Note.new(params.require(:note).permit(:title).merge(user_id: 7, ip: "1.1").merge(user_id: 8)))

  def in_order = show(Note.new(params.require(:note).permit(:title).merge(user_id: tick).merge(ip: tick.to_s)))

  def compacted = show(Note.new(params.require(:note).permit(:title).merge(user_id: 7, ip: "1.1").compact))

  def compacted_nil = show(Note.new(params.require(:note).permit(:title).merge(user_id: nil).compact.merge(ip: "1.1")))

  def defaulted = show(Note.new(params.require(:note).permit(:title).merge(user_id: 7).reverse_merge(state: "draft", user_id: 1)))

  def helped = show(Note.new(note_params))

  def helped_more = show(Note.new(note_params.merge(state: "open")))

  def updated
    note = Note.create!(title: "Old", state: "open", user_id: 1)
    note.update!(params.require(:note).permit(:title).merge(user_id: 7).merge(ip: "1.1"))
    show(note)
  end

  def updated_nil
    note = Note.create!(title: "Old", state: "open", user_id: 1)
    note.update!(params.require(:note).permit(:title).merge(user_id: nil, ip: "1.1").compact)
    show(note)
  end

  def updated_over_permitted
    note = Note.create!(title: "Old", state: "open", user_id: 1)
    note.update!(params.require(:note).permit(:title, :user_id).merge(user_id: tick + 6))
    show(note)
  end

  def updated_defaults
    note = Note.create!(title: "Old", user_id: 1)
    note.update!(params.require(:note).permit(:title).merge(user_id: 7).reverse_merge(state: "draft"))
    show(note)
  end

  def updated_default_over_permitted
    note = Note.create!(title: "Old", state: "open", user_id: 1)
    note.update!(params.require(:note).permit(:ip, :size).reverse_merge(size: maybe(4)))
    render plain: "#{note.ip} #{note.size}"
  end

  def found_by_defaults = show(Note.find_or_initialize_by(default_params))

  def other_model
    user = User.create!(name: "Old")
    user.update!(params.require(:note).permit(:title).merge(name: "New").except(:title))
    render plain: user.name
  end

  def compacted_nil_call = show(Note.new(params.require(:note).permit(:title).merge(user_id: nothing, ip: "1.1").compact))

  def defaulted_after_nil = show(Note.new(params.require(:note).permit(:title).merge(title: nil, user_id: 7).compact.reverse_merge(title: "d")))

  def defaulted_date
    note = Note.new(params.require(:note).permit(:title).merge(user_id: 7).reverse_merge(due: Date.new(2020, 1, 2)))
    render plain: "#{note.user_id} #{note.due}"
  end

  def updated_hash
    counts = { "a" => 1 }
    counts.update(params.require(:note).permit(:title).merge(user_id: 7).merge(ip: "1.1"))
    render plain: counts.size.to_s
  end

  # ANOTHER ACTION

  private

  def show(note) = render(plain: [note.title, note.state, note.user_id, note.ip].inspect)

  def nothing = params[:user_id] ? 7 : nil

  def maybe(size) = params[:user_id] ? nil : size

  def tick = @tick = @tick.to_i + 1

  def note_params
    params.require(:note).permit(:title).merge(user_id: 7).merge(ip: "1.1")
  end

  def default_params
    params.require(:note).permit(:title).reverse_merge(state: "draft")
  end
end
"##;

/// Each action, and what it answers to
/// `note[title]=T&note[user_id]=99&note[ip]=6.6` and a date select's
/// `note[due(1i)]=2024&note[due(2i)]=5&note[due(3i)]=6`.
const ANSWERS: &[(&str, &str)] = &[
    ("two", r#"["T", nil, 7, "1.1"]"#),
    ("expected", r#"["T", nil, 7, "1.1"]"#),
    ("repeated", r#"["T", nil, 8, "1.1"]"#),
    ("in_order", r#"["T", nil, 1, "2"]"#),
    ("compacted", r#"["T", nil, 7, "1.1"]"#),
    ("compacted_nil", r#"["T", nil, nil, "1.1"]"#),
    ("defaulted", r#"["T", "draft", 7, nil]"#),
    ("helped", r#"["T", nil, 7, "1.1"]"#),
    ("helped_more", r#"["T", "open", 7, "1.1"]"#),
    ("updated", r#"["T", "open", 7, "1.1"]"#),
    ("updated_nil", r#"["T", "open", 1, "1.1"]"#),
    ("updated_over_permitted", r#"["T", "open", 7, nil]"#),
    ("updated_default_over_permitted", "6.6 4"),
    // Before `updated_defaults`, which stores a record this would find.
    ("found_by_defaults", r#"["T", "draft", nil, nil]"#),
    ("updated_defaults", r#"["T", "draft", 7, nil]"#),
    ("other_model", "New"),
    ("compacted_nil_call", r#"["T", nil, nil, "1.1"]"#),
    ("defaulted_after_nil", r#"["d", nil, 7, nil]"#),
    ("defaulted_date", "7 2020-01-02"),
    ("updated_hash", "4"),
];

fn answers_as_rails(another: &str, answers: &[(&str, &str)]) {
    let mut routes = String::from("Rails.application.routes.draw do\n");
    let mut probe = String::from(
        r##"
def post(path)
  body = "note[title]=T&note[user_id]=99&note[ip]=6.6&note[due(1i)]=2024&note[due(2i)]=5&note[due(3i)]=6"
  env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => path, "QUERY_STRING" => "", "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }
  _status, _headers, out = Main.run_rack(env)
  text = +""
  out.each { |part| text << part }
  text
rescue StandardError => e
  "#{e.class}: #{e.message}"
end
bad = []
"##,
    );
    for (action, want) in ANSWERS.iter().chain(answers) {
        routes.push_str(&format!("  post \"/{action}\", to: \"notes#{action}\"\n"));
        probe.push_str(&format!("got = post(\"/{action}\")\nbad << \"{action}: #{{got}}\" unless got == %q({want})\n"));
    }
    routes.push_str("end\n");
    probe.push_str("raise bad.join(\"\\n\") unless bad.empty?\nputs \"ALL OK\"\n");
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/user.rb", "class User < ApplicationRecord\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\n  belongs_to :user, optional: true\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
        .write("app/controllers/notes_controller.rb", &CONTROLLER.replace("  # ANOTHER ACTION\n", another))
        .write("config/routes.rb", &routes)
        .run_ruby(&probe)
        .assert_passes();
}

#[test]
fn every_merge_of_a_chain_is_assigned_over_what_the_client_sent() {
    answers_as_rails("", &[]);
}

/// The same keys, one of them permitted: both actions share a params class,
/// which has to read `user_id` from the request for this one.
#[test]
fn a_key_one_action_merges_is_still_read_for_the_action_that_permits_it() {
    answers_as_rails(
        "  def permitted = show(Note.new(params.require(:note).permit(:title, :user_id).merge(ip: \"2.2\")))\n",
        &[("permitted", r#"["T", nil, 99, "2.2"]"#)],
    );
}

/// A bare permit of the same keys gives them a params class, whose merges
/// are read as a Hash.
#[test]
fn every_merge_is_assigned_beside_a_bare_permit_of_the_same_keys() {
    answers_as_rails(
        "  def bare = show(Note.new(params.require(:note).permit(:title)))\n",
        &[("bare", r#"["T", nil, nil, nil]"#)],
    );
}

/// The date select's parts reach the action that permits the date, though
/// another merges a value of no known type for it.
#[test]
fn a_date_one_action_merges_is_still_read_from_its_parts_for_the_action_that_permits_it() {
    answers_as_rails(
        r#"  def dated = render(plain: Note.new(params.require(:note).permit(:title, :due)).due.to_s)

  def dated_by_server
    note = Note.new(params.require(:note).permit(:title).merge(due: JSON.parse('["2030-01-02"]')[0]))
    render plain: note.due.to_s
  end
"#,
        &[("dated", "2024-05-06"), ("dated_by_server", "2030-01-02")],
    );
}
