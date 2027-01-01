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
//! The same app runs under Rails too, and has to give the same answers, but
//! for those `a_value_written_over_the_parts_of_a_date_select_is_kept` names.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/prerequisite.rs"]
mod prerequisite;

/// What every action is sent.
const SENT: &str = "note[title]=T&note[user_id]=99&note[ip]=6.6&note[due(1i)]=2024&note[due(2i)]=5&note[due(3i)]=6";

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

  def updated_parsed_hash
    counts = JSON.parse('{"a": 1}')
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

  def early_params
    return { "title" => "own" } if params[:note]
    params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
  end

  def overridden_params = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)

  def aliased_params = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)

  def without_title(given)
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7) if given.nil?
    given.except(:title)
  end

  def guarded_params
    return {} if params[:note].blank?
    params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
  end

  def unless_given
    return nil unless params[:note]
    params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
  end

  def merged_params
    params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
  end
end
"##;

/// Each action, and what it answers to `SENT`.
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
    ("updated_parsed_hash", "4"),
];

fn answers_as_rails(another: &str, answers: &[(&str, &str)]) {
    answers_as_rails_but(another, answers, &[]);
}

/// `differ`: what Rails answers where the emitted app gives another answer.
fn answers_as_rails_but(another: &str, answers: &[(&str, &str)], differ: &[(&str, &str)]) {
    let answers: Vec<(&str, &str)> = ANSWERS.iter().chain(answers).copied().collect();
    let app = |verb: &str| {
        // `own_…` is asked of the subclass.
        let controller = |action: &str| if action.starts_with("own_") { "own_notes" } else { "notes" };
        let routes: String =
            answers.iter().map(|(action, _)| format!("  {verb} \"/{action}\", to: \"{}#{action}\"\n", controller(action))).collect();
        let mut app = emit_and_run::empty_app();
        if routes.contains("own_notes#") {
            app = app.write(
                "app/controllers/own_notes_controller.rb",
                "class OwnNotesController < NotesController\n  private\n\n  def overridden_params = { \"title\" => \"own\" }\n\n  def own_params = { \"title\" => \"own\" }\n  alias_method :aliased_params, :own_params\nend\n",
            );
        }
        app
            .write("db/schema.rb", SCHEMA)
            .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
            .write("app/models/user.rb", "class User < ApplicationRecord\nend\n")
            .write("app/models/note.rb", "class Note < ApplicationRecord\n  belongs_to :user, optional: true\nend\n")
            .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
            .write("app/controllers/notes_controller.rb", &CONTROLLER.replace("  # ANOTHER ACTION\n", another))
            .write("config/routes.rb", &format!("Rails.application.routes.draw do\n{routes}end\n"))
    };
    let mut probe = format!(
        r##"
def post(path)
  body = "{SENT}"
  env = {{ "REQUEST_METHOD" => "POST", "PATH_INFO" => path, "QUERY_STRING" => "", "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }}
  _status, _headers, out = Main.run_rack(env)
  text = +""
  out.each {{ |part| text << part }}
  text
rescue StandardError => e
  "#{{e.class}}: #{{e.message}}"
end
bad = []
"##
    );
    for (action, want) in &answers {
        probe.push_str(&format!("got = post(\"/{action}\")\nbad << \"{action}: #{{got}}\" unless got == %q({want})\n"));
    }
    probe.push_str("raise bad.join(\"\\n\") unless bad.empty?\nputs \"ALL OK\"\n");
    app("post").run_ruby(&probe).assert_passes();

    let paths: Vec<String> = answers.iter().map(|(action, _)| format!("/{action}")).collect();
    let requests: Vec<(&str, &str)> = paths.iter().map(|path| (path.as_str(), SENT)).collect();
    // `GET`, as the Rails side takes a path and a query.
    let Some(given) = app("get").requests_under_rails(&[], "", &requests) else {
        return prerequisite::missing("chained merges: Rails is not installed");
    };
    for (name, rails) in differ {
        assert!(answers.iter().any(|(action, emitted)| action == name && emitted != rails), "{name} does not differ");
    }
    for ((action, emitted), given) in answers.iter().zip(&given) {
        let want = differ.iter().find(|(name, _)| name == action).map_or(*emitted, |(_, rails)| *rails);
        assert_eq!(*given, serde_json::json!([200, want]), "{action} under Rails");
    }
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

/// A key the action asks for makes the params a map of the values: a default
/// that loses to a merge still runs, once and in its place, and a number
/// merged over a permitted key is one the client sent as far as `update!` sees.
#[test]
fn every_value_is_evaluated_and_assigned_where_the_params_are_asked_for_a_key() {
    answers_as_rails(
        r#"  def asked_in_order
    given = params.require(:note).permit(:title).merge(user_id: 7).reverse_merge(user_id: tick, state: tick.to_s)
    given.key?(:state)
    show(Note.new(given))
  end

  def asked_repeated
    given = params.require(:note).permit(:title).merge(user_id: tick).merge(user_id: tick + 5).reverse_merge(ip: tick.to_s)
    given.key?(:ip)
    show(Note.new(given))
  end

  def asked_compacted
    given = params.require(:note).permit(:title).merge(title: nil, user_id: 7).compact.merge(user_id: nil).reverse_merge(title: "d", ip: "i")
    given.key?(:ip)
    show(Note.new(given))
  end

  def numbered
    given = params.require(:note).permit(:title, :size).merge(size: 7).reverse_merge(ip: "d")
    given.key?(:size)
    note = Note.create!(title: "Old", size: 1)
    note.update!(params.require(:note).permit(:title, :size).merge(size: 7).reverse_merge(ip: "d"))
    render plain: [note.title, note.size, note.ip].inspect
  end
"#,
        &[
            ("asked_in_order", r#"["T", "2", 7, nil]"#),
            ("asked_repeated", r#"["T", nil, 7, "3"]"#),
            ("asked_compacted", r#"["d", nil, nil, "i"]"#),
            ("numbered", r#"["T", 7, "d"]"#),
        ],
    );
}

/// What follows a `reverse_merge`. The next merge answers a Hash of String
/// keys, on which `except(:user_id)` removed nothing, and the params object
/// had no `compact`.
#[test]
fn the_steps_after_a_reverse_merge_are_taken_in_order() {
    answers_as_rails(
        r#"  def merged_and_removed = show(Note.new(params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7).except(:user_id)))

  def sliced = show(Note.new(params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7).slice(:title, :user_id)))

  def defaulted_twice = show(Note.new(params.require(:note).permit(:title).reverse_merge(state: "d").reverse_merge(state: "e", user_id: 1).except(:title)))

  def defaulted_and_replaced = show(Note.new(params.require(:note).permit(:title).reverse_merge(user_id: tick, title: "d").merge(user_id: tick + 5)))

  def default_compacted = show(Note.new(params.require(:note).permit(:title).reverse_merge(state: "d", user_id: nil).compact))

  def nil_compacted_after_a_default = show(Note.new(params.require(:note).permit(:title).merge(state: nil).reverse_merge(user_id: 1, state: "d").compact))

  def defaulted_after_the_nil_is_gone
    show(Note.new(params.require(:note).permit(:title).merge(title: nil).reverse_merge(user_id: 1).compact.reverse_merge(title: "d", user_id: 2)))
  end

  def updated_after_a_default
    note = Note.create!(title: "Old", user_id: 1)
    note.update!(params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7).except(:user_id))
    show(note)
  end

  def read_like_a_hash
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    render plain: [given["title"], given["user_id"], given.keys.size].inspect
  end

  def compacted_after_a_filter = show(Note.new(params.require(:note).permit(:title, :ip).except(:ip).compact))

  def removed_from_a_helper = show(Note.new(default_params.reverse_merge(user_id: 1).except("state")))

  def removed_from_a_merged_helper = show(Note.new(merged_params.except(:user_id)))

  def removed_from_a_local
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    show(Note.new(given.except(:user_id)))
  end

  def removed_from_a_local_in_place
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    given = given.except(:user_id)
    show(Note.new(given))
  end

  def removed_after_a_compact
    given = params.require(:note).permit(:title).reverse_merge(state: "d").reverse_merge(user_id: 1).compact
    show(Note.new(given.except(:user_id)))
  end

  def removed_from_a_helper_in_a_local
    given = merged_params
    show(Note.new(given.except(:user_id)))
  end

  def removed_from_two_merges_in_a_local
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7).merge(ip: "i")
    show(Note.new(given.except(:user_id, :ip)))
  end

  def removed_from_a_hash_returned_early = render(plain: early_params.except(:title).to_h.inspect)

  def own_removed = render(plain: overridden_params.except(:title).to_h.inspect)

  def own_removed_through_an_alias = render(plain: aliased_params.except(:title).to_h.inspect)

  def removed_from_a_parameter = render(plain: without_title({ "title" => "own" }).inspect)

  def removed_from_a_matched_hash
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    case { own: { "title" => "own" } }
    in { own: given }
      render plain: given.except(:title).inspect
    end
  end

  def removed_behind_a_guard = render(plain: [guarded_params.except(:user_id), unless_given.except(:user_id)].map { |h| h.to_h.keys.map(&:to_s).sort }.inspect)

  def removed_in_a_block_of_its_own
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    kept = []
    [{ "title" => "block" }].each { |given = nil| kept << given.except(:title) }
    render plain: [given.keys.size, kept].inspect
  end

  def compacted_parts
    ["due(1i)", "due(2i)", "due(3i)"].each { |part| params[:note][part] = nil }
    render plain: params.require(:note).permit(:title, :due).reverse_merge(ip: "i").compact.to_h.keys.sort.inspect
  end

  def sliced_the_last_merge = show(Note.new(params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7).merge(user_id: 8).slice(:title, :user_id)))

  def sliced_over_the_client
    given = params.require(:note).permit(:title, :user_id).reverse_merge(ip: "x").merge(state: "open").merge(user_id: 7).slice(:title, :user_id)
    show(Note.new(given))
  end

  def sliced_a_nil_over_the_client
    given = params.require(:note).permit(:title, :user_id).reverse_merge(state: "d").merge(ip: "i").merge(user_id: nil).slice(:user_id, :title)
    show(Note.new(given.compact))
  end

  def sliced_after_a_write
    given = params.require(:note).permit(:title).reverse_merge(state: "d").merge(user_id: 7)
    given[:user_id] = nil
    show(Note.new(given.slice(:user_id)))
  end

  def sliced_a_losing_default = show(Note.new(params.require(:note).permit(:title).reverse_merge(ip: "i").reverse_merge(title: "e", user_id: 1).slice("title", :user_id)))

  # A plain Hash in Rails too: the Symbol does not name the request's key.
  def merged_into_a_hash = show(Note.new({ state: "d" }.merge(params.require(:note).permit(:title, :user_id)).merge(ip: "z").except(:user_id)))

  def asked_after_a_default
    given = params.require(:note).permit(:title).reverse_merge(state: "d", ip: nil).merge(user_id: 7).compact.reverse_merge(user_id: 1, ip: "i")
    given.key?(:ip)
    show(Note.new(given))
  end

  def asked_for_a_dropped_key
    given = params.require(:note).permit(:title).merge(state: nil).reverse_merge(ip: "i", state: "d").compact
    render plain: [given.key?(:title), given.key?(:state), given.key?(:ip)].inspect
  end
"#,
        &[
            ("merged_and_removed", r#"["T", "d", nil, nil]"#),
            ("sliced", r#"["T", nil, 7, nil]"#),
            ("defaulted_twice", r#"[nil, "d", 1, nil]"#),
            ("defaulted_and_replaced", r#"["T", nil, 7, nil]"#),
            ("default_compacted", r#"["T", "d", nil, nil]"#),
            ("nil_compacted_after_a_default", r#"["T", nil, 1, nil]"#),
            ("defaulted_after_the_nil_is_gone", r#"["d", nil, 1, nil]"#),
            ("updated_after_a_default", r#"["T", "d", 1, nil]"#),
            ("read_like_a_hash", r#"["T", 7, 3]"#),
            ("compacted_after_a_filter", r#"["T", nil, nil, nil]"#),
            ("removed_from_a_helper", r#"["T", nil, 1, nil]"#),
            ("removed_from_a_merged_helper", r#"["T", "d", nil, nil]"#),
            ("removed_from_a_local", r#"["T", "d", nil, nil]"#),
            ("removed_from_a_local_in_place", r#"["T", "d", nil, nil]"#),
            ("removed_after_a_compact", r#"["T", "d", nil, nil]"#),
            ("removed_from_a_helper_in_a_local", r#"["T", "d", nil, nil]"#),
            ("removed_from_two_merges_in_a_local", r#"["T", "d", nil, nil]"#),
            ("removed_from_a_hash_returned_early", r#"{"title" => "own"}"#),
            ("own_removed", r#"{"title" => "own"}"#),
            ("own_removed_through_an_alias", r#"{"title" => "own"}"#),
            ("removed_from_a_parameter", r#"{"title" => "own"}"#),
            ("removed_from_a_matched_hash", r#"{"title" => "own"}"#),
            ("removed_behind_a_guard", r#"[["state", "title"], ["state", "title"]]"#),
            ("removed_in_a_block_of_its_own", r#"[3, [{"title" => "block"}]]"#),
            ("compacted_parts", r#"["ip", "title"]"#),
            ("sliced_the_last_merge", r#"["T", nil, 8, nil]"#),
            ("sliced_over_the_client", r#"["T", nil, 7, nil]"#),
            ("sliced_a_nil_over_the_client", r#"["T", nil, nil, nil]"#),
            ("sliced_after_a_write", "[nil, nil, nil, nil]"),
            ("sliced_a_losing_default", r#"["T", nil, 1, nil]"#),
            ("merged_into_a_hash", r#"["T", "d", 99, "z"]"#),
            ("asked_after_a_default", r#"["T", "d", 7, "i"]"#),
            ("asked_for_a_dropped_key", "[true, false, true]"),
        ],
    );
}

/// A date the action writes or merges over the parts of a date select is not
/// read as parts. Rails assigns the parts last (`2024-05-06`), which is not
/// modeled: the server's date stays. The parts written back over themselves
/// are still parts.
#[test]
fn a_value_written_over_the_parts_of_a_date_select_is_kept() {
    answers_as_rails_but(
        r#"  def written_text
    given = params.require(:note).permit(:title, :due)
    given[:due] = JSON.parse('["2030-01-02"]')[0]
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: note.due.to_s
  end

  def written_date
    given = params.require(:note).permit(:title, :due)
    given[:due] = Date.new(2030, 1, 2)
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: note.due.to_s
  end

  def written_or_kept
    given = params.require(:note).permit(:title, :due)
    given[:due] ||= Date.new(2030, 1, 2)
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: note.due.to_s
  end

  def written_from_itself
    given = params.require(:note).permit(:title, :due)
    given[:due] = given[:due].presence || Date.new(2030, 1, 2)
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: note.due.to_s
  end

  def written_through_a_local
    given = params.require(:note).permit(:title, :due)
    due = given[:due].presence || Date.new(2030, 1, 2)
    given[:due] = due
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: note.due.to_s
  end

  def written_on_condition
    given = params.require(:note).permit(:title, :due)
    given[:due] = given[:due].present? ? Date.new(2030, 1, 2) : Date.new(2031, 1, 2)
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: (note.due.year > 2029).to_s
  end

  def merged_date
    note = Note.create!(title: "Old")
    note.update!(params.require(:note).permit(:title, :due).merge(due: Date.new(2030, 1, 2)))
    render plain: note.due.to_s
  end

  def merged_text
    note = Note.create!(title: "Old")
    note.update!(params.require(:note).permit(:title, :due).merge(due: "2030-01-02"))
    render plain: note.due.to_s
  end
"#,
        &[
            ("written_text", "2030-01-02"),
            ("written_date", "2030-01-02"),
            ("written_or_kept", "2030-01-02"),
            ("written_from_itself", "2024-05-06"),
            ("written_through_a_local", "2024-05-06"),
            ("written_on_condition", "true"),
            ("merged_date", "2030-01-02"),
            ("merged_text", "2030-01-02"),
        ],
        &[
            ("written_text", "2024-05-06"),
            ("written_date", "2024-05-06"),
            ("written_or_kept", "2024-05-06"),
            ("written_on_condition", "false"),
            ("merged_date", "2024-05-06"),
            ("merged_text", "2024-05-06"),
        ],
    );
}

/// On Spinel only a String counts as sent, so `update!` skipped a number merged
/// over a permitted key. A date written over the parts of a
/// date select is kept there too, where Rails takes the parts. What follows a
/// `reverse_merge` is taken there as well.
#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_number_and_a_date_the_server_gives_are_assigned_on_spinel() {
    emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"notes\", force: :cascade do |t|\n    t.string \"title\"\n    t.integer \"size\"\n    t.string \"ip\"\n    t.date \"due\"\n  end\nend\n")
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/note.rb", "class Note < ApplicationRecord\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n")
        .write(
            "app/controllers/notes_controller.rb",
            r##"class NotesController < ApplicationController
  def change
    note = Note.create!(title: "Old", size: 1)
    note.update!(note_params) if note_params.key?(:size)
    render plain: "#{note.title} #{note.size} #{note.ip}"
  end

  def date
    given = params.require(:note).permit(:title, :due)
    given[:due] = "2030-01-02"
    note = Note.create!(title: "Old")
    note.update!(given)
    render plain: "#{note.title} #{note.due}"
  end

  def filter
    removed = Note.new(params.require(:note).permit(:title).reverse_merge(ip: "d").merge(size: 7).except(:size))
    compacted = Note.new(params.require(:note).permit(:title, :ip).reverse_merge(size: 4).compact)
    render plain: "#{removed.title} #{removed.ip} #{removed.size.to_i} #{compacted.title} #{compacted.size}"
  end

  private

  def note_params
    params.require(:note).permit(:title, :size).merge(size: 7).reverse_merge(ip: "d")
  end
end
"##,
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\n  post \"/change\", to: \"notes#change\"\n  post \"/date\", to: \"notes#date\"\n  post \"/filter\", to: \"notes#filter\"\nend\n")
        .run_spinel_with_db(
            r##"
c = NotesController.new
c.params = { "note" => { "title" => "T", "size" => "3" } }
c.process_action(:change)
raise "got #{c.response_body}" unless c.response_body == "T 7 d"
c = NotesController.new
c.params = { "note" => { "title" => "T", "due(1i)" => "2024", "due(2i)" => "5", "due(3i)" => "6" } }
c.process_action(:date)
raise "got #{c.response_body}" unless c.response_body == "T 2030-01-02"
c = NotesController.new
c.params = { "note" => { "title" => "T", "size" => "3" } }
c.process_action(:filter)
raise "got #{c.response_body}" unless c.response_body == "T d 0 T 4"
puts "assigned"
"##,
        )
        .assert_passes();
}
