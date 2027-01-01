//! ActiveRecord callback enhancements:
//! - `prepend: true` on `before_*` callbacks (including running ahead of `dependent: :destroy`
//!   so `throw :abort` prevents deleting children, and matching ActiveSupport's per-target LIFO
//!   prepend order for `before_destroy :a, :b, prepend: true`)
//! - `after_commit ..., on: %i[create update]` (and single-element array `on: %i[create]`)
//! - `if:` / `unless:` / `on:` / `prepend:` options on block and lambda-argument callbacks
//! - `after_touch` (symbol and block/lambda forms)

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema[8.0].define(version: 1) do
  create_table "parents" do |t|
    t.string "name"
    t.string "visibility"
    t.string "note"
    t.boolean "locked", default: false
    t.datetime "updated_at"
  end

  create_table "children" do |t|
    t.integer "parent_id"
    t.string "label"
  end
end
"#;

const PARENT_MODEL: &str = r#"class Parent < ApplicationRecord
  has_many :children, dependent: :destroy

  before_destroy :log_base
  before_destroy :log_a, :log_b, prepend: true
  before_destroy :refuse_when_locked, prepend: true

  before_save -> { self.note = "private_note" }, if: -> { visibility == "private" }
  after_save { @save_touched = true }
  after_commit :record_save_commit, on: %i[create update], if: -> { @save_touched }
  after_update_commit -> { EVENTS << "update_lambda:#{name}" }, if: -> { name == "updated" }
  after_commit -> { EVENTS << "commit_lambda:#{name}" }, unless: :quiet?
  after_touch :note_touch, unless: -> { @blind_touch }

  EVENTS = []

  def quiet?
    visibility == "quiet"
  end

  def blind_touch!
    @blind_touch = true
    touch
    @blind_touch = false
  end

  private

  def log_base
    EVENTS << "bd:base"
  end

  def log_a
    EVENTS << "bd:a"
  end

  def log_b
    EVENTS << "bd:b"
  end

  def refuse_when_locked
    EVENTS << "bd:guard"
    if locked
      errors.add(:base, "locked")
      throw :abort
    end
  end

  def record_save_commit
    @save_touched = nil
    EVENTS << "save_commit:#{name}"
  end

  def note_touch
    EVENTS << "touched:#{name}"
  end
end
"#;

const CHILD_MODEL: &str = r#"class Child < ApplicationRecord
  belongs_to :parent
end
"#;

#[test]
fn callbacks_prepend_options_and_after_touch_run_on_ruby() {
    let app = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/parent.rb", PARENT_MODEL)
        .write("app/models/child.rb", CHILD_MODEL);

    let probe = r#"
# 1. before_save lambda with if:, after_commit on: %i[create update], after_commit lambda unless:
p1 = Parent.create!(name: "one", visibility: "private", locked: true)
raise "before_save lambda if: failed: #{p1.note.inspect}" unless p1.note == "private_note"
raise "unexpected create events: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["save_commit:one", "commit_lambda:one"]

Parent::EVENTS.clear
p2 = Parent.create!(name: "silent", visibility: "quiet", locked: false)
raise "before_save lambda if: should skip: #{p2.note.inspect}" unless p2.note.nil?
raise "unless: :quiet? should skip commit_lambda: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["save_commit:silent"]

# 2. after_update_commit lambda with if:
Parent::EVENTS.clear
p1.update!(name: "updated")
raise "unexpected update events: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["save_commit:updated", "update_lambda:updated", "commit_lambda:updated"]

# 3. after_touch with unless: -> { @blind_touch } (Rails touch also fires update/commit callbacks)
Parent::EVENTS.clear
p1.touch
raise "touch should fire after_touch first: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["touched:updated", "update_lambda:updated", "commit_lambda:updated"]

Parent::EVENTS.clear
p1.blind_touch!
raise "blind_touch should skip after_touch: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["update_lambda:updated", "commit_lambda:updated"]

# 4. before_destroy prepend: true halts BEFORE dependent: :destroy
Child.create!(parent_id: p1.id, label: "keep_me")
Parent::EVENTS.clear
res = p1.destroy
raise "locked parent should not be destroyed" if res
raise "dependent child must survive aborted destroy" unless Child.where(parent_id: p1.id).count == 1
raise "guard must run first: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == ["bd:guard"]

# 5. Unlocked destroy runs prepend chain in exact ActiveRecord LIFO order ahead of base + does NOT fire on: %i[create update]
p1.update!(locked: false)
Parent::EVENTS.clear
p1.destroy!
raise "dependent child must be deleted on successful destroy" unless Child.where(parent_id: p1.id).count == 0
expected_destroy = ["bd:guard", "bd:b", "bd:a", "bd:base", "commit_lambda:updated"]
raise "unexpected destroy order: #{Parent::EVENTS.inspect}" unless Parent::EVENTS == expected_destroy

puts "OK"
"#;

    let run = app.run_ruby(probe);
    assert!(run.errors.is_empty(), "emit errors: {:#?}", run.errors);
    run.assert_passes();
    assert_eq!(run.stdout.trim(), "OK", "stderr: {}", run.stderr);
}

#[test]
fn unsupported_callback_prepend_and_on_combinations_stay_declined() {
    let source = r#"class BadCallbacks < ApplicationRecord
  after_save :x, prepend: true
  after_create_commit :x, on: :create
  after_commit :x, on: []
  after_touch :x, on: :create
  before_save -> { 1 }, if: [:a, :b]
  after_save -> { 1 }, prepend: true
  def x; end
end
"#;
    let schema = r#"ActiveRecord::Schema[8.0].define(version: 1) do
  create_table "bad_callbacks" do |t|
    t.string "name"
  end
end
"#;
    let (_, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", schema)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/bad_callbacks.rb", source)
        .emit(roundhouse::project::BuildTarget::Ruby);
    for hook in ["after_save", "after_create_commit", "after_commit", "after_touch", "before_save"] {
        assert!(
            errors.iter().any(|e| e.contains(&format!("`{hook}`"))),
            "expected `{hook}` to be reported unsupported; got: {errors:#?}"
        );
    }
}

#[test]
fn condition_lambda_capturing_outer_local_stays_declined() {
    let source = r#"class CapturedCond < ApplicationRecord
  enabled = true
  before_save(if: -> { enabled }) { self.name = "x" }
  after_save(if: ->(r) { enabled && r.name == "x" }) { self.name = "y" }
end
"#;
    let schema = r#"ActiveRecord::Schema[8.0].define(version: 1) do
  create_table "captured_conds" do |t|
    t.string "name"
  end
end
"#;
    let (_, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", schema)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/captured_cond.rb", source)
        .emit(roundhouse::project::BuildTarget::Ruby);
    for hook in ["before_save", "after_save"] {
        assert!(
            errors.iter().any(|e| e.contains(&format!("`{hook}`"))),
            "expected `{hook}` with captured outer local in condition lambda to stay declined; got: {errors:#?}"
        );
    }
}

#[test]
fn condition_lambda_defined_record_or_outer_stays_declined_while_defined_method_substitutes() {
    let schema = r#"ActiveRecord::Schema[8.0].define(version: 1) do
  create_table "defined_conds" do |t|
    t.string "name"
  end
end
"#;
    let (_, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", schema)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/defined_cond.rb",
            r#"class DefinedCond < ApplicationRecord
  outer = true
  before_save(if: ->(r) { defined?(r) }) { self.name = "x" }
  after_save(if: -> { defined?(outer) }) { self.name = "y" }
end
"#,
        )
        .emit(roundhouse::project::BuildTarget::Ruby);
    for hook in ["before_save", "after_save"] {
        assert!(
            errors.iter().any(|e| e.contains(&format!("`{hook}`"))),
            "expected `{hook}` with defined?(record/outer) to stay declined; got: {errors:#?}"
        );
    }

    let app = emit_and_run::empty_app()
        .write("db/schema.rb", schema)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/defined_cond.rb",
            r#"class DefinedCond < ApplicationRecord
  before_save(if: ->(r) { defined?(r.name) && r.name == "go" }) { self.name = "ran" }
end
"#,
        );
    let probe = r#"
rec = DefinedCond.create!(name: "go")
raise "expected callback to fire, got #{rec.name.inspect}" unless rec.name == "ran"
puts "OK"
"#;
    let run = app.run_ruby(probe);
    assert!(run.errors.is_empty(), "emit errors: {:#?}", run.errors);
    run.assert_passes();
    assert_eq!(run.stdout.trim(), "OK", "stderr: {}", run.stderr);
}

const EARLY_EXIT_MODEL: &str = r#"class Parent < ApplicationRecord
  EVENTS = []

  after_initialize { next if name.nil?; EVENTS << "init" }
  before_validation(on: :create) { next if name == "skip"; EVENTS << "validation" }
  before_validation { EVENTS << "validation2" }
  before_save do
    next false if name == "skip"
    next (next if name == "b"; EVENTS << "value") if note == "n"
    EVENTS << "save"
  end
  before_save -> { return if name == "skip"; EVENTS << "lambda" }
  before_save -> { break if name != "c"; EVENTS << "break" }
  before_save { name == "c" and next EVENTS << "and"; EVENTS << "or" if %w[c halt].include?(name) }
  before_save { (name == "c" and next EVENTS << "nested") or (name == "b" and EVENTS << "other"); EVENTS << "after" if %w[b c halt].include?(name) }
  before_save -> { rows = [1, 0, 2]; while (row = rows.shift); (row > 0 or (name == "b" and return) or next) and EVENTS << "row#{row}"; end }
  before_save { |parent| next unless parent.name == "skip"; EVENTS << "record" }
  before_save(prepend: true) { next if name == "skip"; EVENTS << "first" }
  before_save { [1, 2, 3].each { |n| next if n == 2; EVENTS << "each#{n}" } }
  before_create { next if name == "skip"; throw :abort if name == "halt" }
  after_create :created
  before_update { next if name == "skip"; EVENTS << "update" }
  after_save(if: -> { visibility == "public" }) { next if name == "skip"; EVENTS << "public" }
  after_save { EVENTS << "last" }
  before_destroy { next if name == "skip"; throw :abort }

  def created
    EVENTS << "created"
  end
end
"#;

/// A `next`, or a lambda's `return`, leaves its own callback and not the ones declared after it.
#[test]
fn a_callback_that_leaves_early_does_not_skip_the_next_ones() {
    let run = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/parent.rb", EARLY_EXIT_MODEL)
        .run_ruby(EARLY_EXIT_PROBE);
    assert!(run.errors.is_empty(), "emit errors: {:#?}", run.errors);
    run.assert_passes();
    assert_eq!(run.stdout.trim(), EARLY_EXIT_ANSWERS, "stderr: {}", run.stderr);
}

const EARLY_EXIT_PROBE: &str = r#"
def events
  Parent::EVENTS.clear
  answer = yield
  puts [answer, *Parent::EVENTS].join(" ")
end
events { Parent.new.name.inspect }
events { Parent.new(name: "a", visibility: "public").save }
events { Parent.new(name: "skip", visibility: "public").save }
events { Parent.new(name: "halt").save }
skipped = Parent.find_by!(name: "skip")
events { skipped.update(note: "n") }
events { skipped.update(name: "b") }
events { skipped.destroy ? true : false }
events { skipped.update(name: "skip") }
events { skipped.destroy ? true : false }
events { Parent.new(name: "c", note: "n").save }
"#;

/// What Rails 8.1.4 prints for the probe.
const EARLY_EXIT_ANSWERS: &str = "nil
true init validation validation2 first save lambda row1 row2 each1 each3 created public last
true init validation2 row1 row2 record each1 each3 created last
false init validation validation2 first save lambda or after row1 row2 each1 each3
true validation2 row1 row2 record each1 each3 last
true validation2 first lambda other after row1 each1 each3 update public last
false
true validation2 row1 row2 record each1 each3 last
true
true init validation validation2 first value lambda break and nested row1 row2 each1 each3 created last";

/// A strict target's text for a model whose callbacks leave early.
#[test]
fn a_callback_that_leaves_early_is_valid_on_strict_targets() {
    let model = r#"class Parent < ApplicationRecord
  SKIP = "skip"
  attr_accessor :token
  before_save -> { self.note = "changed"; return if locked }
  before_save -> { return if locked }
  before_update :rename, :look
  before_destroy :stamp
  before_validation -> { self.rename; return if locked }
  before_validation { self.note = "valid" }
  after_validation -> { self.rename; if locked then return else puts("x") end }
  after_save -> { return name if locked; return name == "x" if note; return id + 1 if visibility; return id if name; return !locked if updated_at; return [1, 2].count if name; return name.to_s if note; return token if name; return Parent if note; return ::Parent::SKIP if name; return String if note; return id.nil? if name; return errors if note; return persisted? if name; next *([id] if id > 0) if locked; look }
  after_create -> { self.rename; locked or return look }
  after_update { self.rename; (locked and next look) or look }
  after_validation { self.rename; (locked and next look) or look; self.note = "x" }
  before_validation(prepend: true) { self.rename; next *[name] if locked }
  before_create { self.note = "a"; next if locked; if name then stamp; look end; look }
  after_destroy { case name when "skip" then next else look end; self.note = "after" }
  after_destroy -> { self.rename; (locked and return) or look; self.note = "x" }

  def rename
    return if locked
    self.name = "renamed"
  end

  def look = puts(name)

  def stamp
    self.note = "stamped"
    return true
  end
end
"#;
    let child = r#"class Child < Audited
  before_create -> { next false if label == "a"; while label == "b" do return bump end; next bump }
  before_create -> { [1].each { return }; [1].map { return } }
  before_create -> { case label when "c" then return else bump end; bump }
  before_create -> { return if label == "d"; bump if (case label when "e" then 5 else 6 end) == 5 }
  before_save -> { return }

  def bump = 1
end
"#;
    let audited = "class Audited < ApplicationRecord\n  self.abstract_class = true\n  before_save { puts(\"audit\") }\nend\n";
    let files = [
        ("db/schema.rb", SCHEMA),
        ("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n"),
        ("app/models/audited.rb", audited),
        ("app/models/parent.rb", model),
        ("app/models/child.rb", child),
    ];
    let tree = files.iter().map(|(path, text)| (std::path::PathBuf::from(path), text.as_bytes().to_vec())).collect();
    let mut app = roundhouse::ingest::ingest_app_from_tree(tree).expect("ingest");
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let method = |files: &[roundhouse::emit::EmittedFile], file: &str, def: &str, end: &str| {
        let text = &files.iter().find(|f| f.path.ends_with(file)).unwrap_or_else(|| panic!("{file}")).content;
        let rest = text.split(def).nth(1).unwrap_or_else(|| panic!("`{def}` is missing in:\n{text}"));
        rest.split(end).next().unwrap().to_string()
    };

    // Elixir's record is a value: the hook answers the one its callbacks changed, also when the last one changes none.
    let elixir = roundhouse::emit::elixir::emit(&app);
    let helper = method(&elixir, "parent.ex", "def _callback_parent_0(record) do", "\n  end");
    assert!(helper.contains("note: \"changed\"") && !helper.contains("nil"), "{helper}");
    let hook = method(&elixir, "parent.ex", "def before_save(record) do", "\n  end");
    assert!(hook.contains("record = _callback_parent_0(record)") && hook.trim_end().ends_with("record"), "{hook}");
    let hook = method(&elixir, "parent.ex", "def before_update(record) do", "\n  end");
    assert!(hook.contains("record = rename(record)") && hook.trim_end().ends_with("record"), "{hook}");

    let hook = method(&elixir, "parent.ex", "def before_destroy(record) do", "\n  end");
    assert_eq!(hook.trim(), "stamp(record)", "the callback answers the record and its value");

    // A block that changes the record only through a method it calls does so too.
    let helper = method(&elixir, "parent.ex", "def _callback_parent_2(record) do", "\n  end");
    assert!(helper.contains("record = rename(record)") && !helper.contains("nil"), "{helper}");
    let hook = method(&elixir, "parent.ex", "def before_validation(record) do", "\n  end");
    assert!(hook.contains("record = _callback_parent_2(record)") && hook.contains("note: \"valid\""), "{hook}");
    // Each exit answers the record, one that ends in another value too.
    let helper = method(&elixir, "parent.ex", "def _callback_parent_3(record) do", "\n  end");
    assert_eq!(helper.lines().filter(|line| line.trim() == "record").count(), 2, "{helper}");

    // Nor does an early exit after `and` or `or`, or one with a list, lose the change.
    for (hook, helper) in [("after_create", 5), ("after_update", 6), ("after_validation", 7), ("before_validation", 8), ("after_destroy", 11)] {
        let text = method(&elixir, "parent.ex", &format!("def _callback_parent_{helper}(record) do"), "\n  end");
        assert!(text.contains("record = rename(record)") && !text.contains("nil") && !text.contains("not supported") && !text.contains("{record,"), "{text}");
        assert!(text.trim_end().ends_with("record") || text.trim_end().ends_with("end"), "{text}");
        let text = method(&elixir, "parent.ex", &format!("def {hook}(record) do"), "\n  end");
        assert!(text.contains(&format!("record = _callback_parent_{helper}(record)")), "{text}");
    }

    // So does a call that answers the record and a value, in one branch of an `if`.
    let helper = method(&elixir, "parent.ex", "def _callback_parent_9(record) do", "\n  end");
    assert!(helper.contains("record = if ") && helper.contains("{record, _} = stamp(record)"), "{helper}");

    // The parent's callbacks do not run there yet: that is reported, and not left out.
    let hook = method(&elixir, "child.ex", "def before_save(record) do", "\n  end");
    assert!(hook.contains("Super"), "{hook}");

    // Go's helper has no result to return, in a loop neither. A closure in it has one.
    let go = roundhouse::emit::go::emit(&app);
    let helper = method(&go, "child.go", "CallbackChild0() {", "\n}\n\nfunc ");
    assert!(helper.contains("for ") && !helper.contains("return "), "{helper}");
    let helper = method(&go, "child.go", "CallbackChild1() {", "\n}\n\nfunc ");
    assert!(helper.lines().all(|line| line.trim() != "return") && !helper.contains("append(out, return"), "{helper}");
    // A `case` nothing reads is no closure: an exit in it leaves the callback.
    for (file, name) in [("child.go", "CallbackChild2() {"), ("parent.go", "CallbackParent10() {")] {
        let helper = method(&go, file, name, "\n}\n\nfunc ");
        assert!(helper.contains("switch ") && helper.lines().any(|line| line.trim() == "return") && !helper.contains("func()"), "{helper}");
    }
    // An exit in an operand of an operand is a guard, and the other operand comes after it.
    for (name, before) in [("CallbackParent6() {", "self.Look()"), ("CallbackParent7() {", "self.Look()"), ("CallbackParent11() {", "if self.Locked {")] {
        let helper = method(&go, "parent.go", name, "\n}\n\nfunc ");
        let lines: Vec<&str> = helper.split(['\n', ';']).map(str::trim).filter(|line| !line.is_empty()).collect();
        let exit = lines.iter().position(|line| *line == "return").unwrap_or_else(|| panic!("{helper}"));
        assert!(!helper.contains("||") && lines[exit - 1] == before && lines[exit..].contains(&"self.Look()"), "{helper}");
    }
    // A `case` read as a value answers it, in a method with no result too.
    let helper = method(&go, "child.go", "CallbackChild3() {", "\n}\n\nfunc ");
    assert!(helper.contains("return 5"), "{helper}");
    // A value is no statement there.
    let helper = method(&go, "parent.go", "CallbackParent4() {", "\n}\n\nfunc ");
    assert!(helper.contains("self.Look()") && helper.contains("_ = self.ID\n") && helper.contains("_ = self.Token\n"), "{helper}");
    assert!(helper.contains("_ = self.Errors\n") && helper.contains("_ = self.Persisted\n"), "{helper}");
    // Go negates no pointer, and a model's name is a type.
    assert!(!helper.contains("!(self.Locked)") && helper.contains("_ = (*Parent)(nil)\n") && helper.contains("_ = Parent_SKIP\n") && !helper.contains("String)"), "{helper}");
    let statement = |line: &str| line.is_empty() || ["_ = ", "if ", "}", "return", "self.Look()"].iter().any(|start| line.starts_with(start));
    assert!(helper.lines().all(|line| statement(line.trim())), "{helper}");
}
