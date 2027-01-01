//! `length:` with a message for each bound (`too_short:`, `too_long:`, `wrong_length:`). The expected errors are
//! activerecord 8.1.4's, which runs the same models and script where it is installed.
#[path = "../support/prerequisite.rs"]
mod prerequisite;
use super::emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema.define do
  create_table "labels", force: :cascade do |t|
    t.string "both"
    t.string "one"
    t.string "exact"
    t.string "general"
    t.string "named"
    t.string "skipped"
    t.string "strict_nil"
    t.string "left"
    t.string "right"
    t.string "guarded"
  end
end
"#;

const APPLICATION_RECORD: &str = "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n";

const LABEL: &str = r#"class Label < ApplicationRecord
  LONG = "runs past %{count}"

  validates :both, length: { in: 2..4, too_short: "needs %{count} letters", too_long: "is over %{count}: %{value}" }
  validates :one, length: { minimum: 2, maximum: 4, too_long: LONG }
  validates :exact, length: { is: 3, wrong_length: "is not %{count} long", too_long: "is never read" }
  validates :general, length: { in: 2..4, message: "is a bad size", too_long: "is never read" }
  validates :named, length: { in: 2..4, too_short: :blank, too_long: :invalid }
  validates :skipped, length: { minimum: 2, too_short: "is short" }, allow_nil: true
  validates :strict_nil, length: { maximum: 4, allow_nil: false, too_long: "is long" }
  validates :left, :right, length: { in: 2..4, too_short: "is short", too_long: "is long" }
  validates :guarded, length: { in: 2..4, too_short: "is short", too_long: "is long", if: -> { one == "ab" } }, on: :create
end
"#;

const SCRIPT: &str = r##"FINE = { both: "abc", one: "abc", exact: "abc", general: "abc", named: "abc", skipped: "abc", strict_nil: "abc", left: "abc", right: "abc", guarded: "abc" }
def label(changed)
  record = Label.new
  FINE.merge(changed).each { |name, value| record.public_send(:"#{name}=", value) }
  record
end
def check(changed, want)
  record = label(changed)
  record.valid?
  got = record.errors.to_a
  raise "#{changed}: #{got.inspect}, not #{want.inspect}" unless got == want
end
check({}, [])
check({ both: "a" }, ["Both needs 2 letters"])
check({ both: "abcde" }, ["Both is over 4: abcde"])
check({ both: nil }, ["Both needs 2 letters"])
check({ one: "a" }, ["One is too short (minimum is 2 characters)"])
check({ one: "abcde" }, ["One runs past 4"])
check({ exact: "abcd" }, ["Exact is not 3 long"])
check({ exact: nil }, ["Exact is not 3 long"])
check({ general: "a" }, ["General is a bad size"])
check({ general: "abcde" }, ["General is a bad size"])
check({ named: "a" }, ["Named can't be blank"])
check({ named: "abcde" }, ["Named is invalid"])
check({ skipped: nil }, [])
check({ skipped: "a" }, ["Skipped is short"])
check({ strict_nil: nil }, ["Strict nil is long"])
check({ left: "a", right: "abcde" }, ["Left is short", "Right is long"])
check({ guarded: "abcde" }, [])
check({ guarded: "abcde", one: "ab" }, ["Guarded is long"])
record = label(both: "abcde")
record.valid?
raise "details: #{record.errors.details[:both].inspect}" unless record.errors.details[:both].map { |d| d[:error] } == [:too_long]
puts "bound messages passed"
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("db/schema.rb", SCHEMA)
        .write("app/models/label.rb", LABEL)
}

#[test]
fn each_bound_has_its_message_on_ruby() {
    assert!(!app().ingest_warnings().iter().any(|w| w.contains("length:")), "{:#?}", app().ingest_warnings());
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("bound messages passed"), "{}", run.stdout);
}

#[test]
fn rails_answers_the_bound_messages_script() {
    let probe = r#"gem "activerecord", "8.1.4"; require "active_record"; require "sqlite3""#;
    if !std::process::Command::new("ruby").args(["-e", probe]).status().is_ok_and(|s| s.success()) {
        prerequisite::missing("ruby with activerecord 8.1.4 and sqlite3 not available");
        return;
    }
    let script = format!(
        r##"gem "activerecord", "8.1.4"
require "active_record"
require "sqlite3"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
{SCHEMA}
{APPLICATION_RECORD}
{LABEL}
{SCRIPT}"##
    );
    let output = std::process::Command::new("ruby").arg("-e").arg(&script).output().expect("ruby is on PATH");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("bound messages passed"),
        "activerecord 8.1.4 disagrees\n=== stdout ===\n{stdout}\n=== stderr ===\n{stderr}"
    );
}

/// A validator placed first registers whole, and a value can fail `is:` with another bound: neither is split, and each says so.
#[test]
fn a_validator_that_is_not_split_keeps_the_default_message_and_says_so() {
    let told = |options: &str| {
        let warnings = app().edit("app/models/label.rb", "length: { minimum: 2, too_short: \"is short\" }", options).ingest_warnings();
        warnings.iter().any(|w| w.contains("validates :skipped, length: too_short:") && w.contains("the rule runs with its default message"))
    };
    assert!(told("length: { prepend: true, minimum: 2, too_short: \"is short\" }"));
    assert!(told("length: { is: 3, minimum: 2, too_short: \"is short\" }"));
    assert!(!told("length: { prepend: false, minimum: 2, too_short: \"is short\" }"));
}

/// Rails gives a nil that fails both bounds the first one's text twice, which a text for each bound would not.
#[test]
fn bounds_that_nil_fails_together_keep_the_default_message_and_say_so() {
    let own = "length: { in: 2..4, too_short: \"is short\", too_long: \"is long\", allow_nil: false }";
    let call = "length: { in: 2..4, too_short: \"is short\", too_long: \"is long\" }, allow_nil: false";
    for options in [own, call] {
        let warnings = app()
            .edit("app/models/label.rb", "length: { minimum: 2, too_short: \"is short\" }, allow_nil: true", options)
            .ingest_warnings();
        for key in ["too_short", "too_long"] {
            let construct = format!("validates :skipped, length: {key}:");
            let told = warnings.iter().any(|w| w.contains(&construct) && w.contains("the rule runs with its default message"));
            assert!(told, "{options}: {warnings:#?}");
        }
    }
}

/// Sequel's helpers take the String as it is, so the count is written in.
#[test]
fn roda_writes_the_count_into_the_message() {
    let (tree, errors) = app().emit(roundhouse::project::BuildTarget::Roda);
    assert!(errors.is_empty(), "{errors:#?}");
    let mut dirs = vec![tree.to_path_buf()];
    let mut text = String::new();
    while let Some(dir) = dirs.pop() {
        for path in std::fs::read_dir(&dir).expect("readdir").flatten().map(|e| e.path()) {
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rb") {
                text.push_str(&std::fs::read_to_string(&path).expect("read"));
            }
        }
    }
    assert!(text.contains("validates_min_length 2, :both, message: \"needs 2 letters\""), "{text}");
    assert!(text.contains("validates_max_length 4, :one, message: \"runs past 4\""), "{text}");
}
