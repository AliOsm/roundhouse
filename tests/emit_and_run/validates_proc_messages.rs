//! A Proc `message:` that answers a String or an `I18n.t`. The expected errors are activerecord 8.1.4's, which runs the
//! same models and script where it is installed.
#[path = "../support/prerequisite.rs"]
mod prerequisite;
use super::emit_and_run;

const SCHEMA: &str = r#"ActiveRecord::Schema.define do
  create_table "replies", force: :cascade do |t|
    t.string "body"
    t.string "kind"
    t.string "author"
    t.string "code"
    t.string "title"
    t.string "slug"
    t.integer "score"
  end
end
"#;

const LOCALE: &str = "en:\n  replies:\n    body: \"needs words\"\n    gone: \"was deleted from its %{type}\"\n    long: \"runs 100% on\"\n    type:\n      item: \"item\"\n      story: \"story\"\n    filled: \"%{attribute} is odd\"\n";

const APPLICATION_RECORD: &str = "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n";

const REPLY: &str = r#"class Reply < ApplicationRecord
  validates :body, presence: { message: proc { I18n.t("replies.body") } }
  validates :author, presence: {
    message: lambda do |object, _data|
      I18n.t("replies.gone", type: I18n.t("replies.type.#{object.kind.presence || 'item'}"))
    end
  }
  validates :code, format: { with: /\A[a-z]+\z/, message: ->(reply, _data) { "is not a code for #{reply.kind}" } }
  validates :title, length: { maximum: 5, too_long: Proc.new { I18n.t("replies.long") } }
  validates :score, numericality: { greater_than: 1, message: proc { |_reply| "is too low" } }, if: -> { kind == "story" }
end
"#;

/// Counts how often its Proc is called.
const COUNTED: &str = r##"class Counted < ApplicationRecord
  self.table_name = "replies"
  def wording
    $asked += 1
    "asked for"
  end
  validates :body, presence: { message: proc { |record| "#{record.wording}" } }
end
"##;

const SCRIPT: &str = r##"FINE = { body: "b", kind: "story", author: "a", code: "abc", title: "t", score: 5 }
def check(changed, want)
  record = Reply.new
  FINE.merge(changed).each { |name, value| record.public_send(:"#{name}=", value) }
  record.valid?
  got = record.errors.to_a
  raise "#{changed}: #{got.inspect}, not #{want.inspect}" unless got == want
end
check({}, [])
check({ body: "" }, ["Body needs words"])
check({ author: "" }, ["Author was deleted from its story"])
check({ author: "", kind: nil }, ["Author was deleted from its item"])
check({ code: "A1" }, ["Code is not a code for story"])
check({ title: "far too long" }, ["Title runs 100% on"])
check({ score: 0 }, ["Score is too low"])
check({ score: 0, kind: "item" }, [])
record = Reply.new
record.valid?
raise record.errors[:body].inspect unless record.errors[:body] == ["needs words"]
raise record.errors.details[:body].inspect unless record.errors.details[:body] == [{ error: :blank }]
$asked = 0
Counted.new.valid?
raise "asked #{$asked} times" unless $asked <= 1
counted = Counted.new
counted.valid?
raise counted.errors[:body].inspect unless counted.errors[:body] == ["asked for"]
puts "proc messages passed"
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("db/schema.rb", SCHEMA)
        .write("config/locales/en.yml", LOCALE)
        .write("app/models/reply.rb", REPLY)
}

#[test]
fn a_proc_message_answers_as_rails_on_ruby() {
    let warnings = app().ingest_warnings();
    assert!(!warnings.iter().any(|w| w.contains("message")), "{warnings:#?}");
    let run = app().write("app/models/counted.rb", COUNTED).run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("proc messages passed"), "{}", run.stdout);
}

#[test]
fn rails_answers_the_proc_messages_script() {
    let probe = r#"gem "activerecord", "8.1.4"; require "active_record"; require "sqlite3""#;
    if !std::process::Command::new("ruby").args(["-e", probe]).status().is_ok_and(|s| s.success()) {
        prerequisite::missing("ruby with activerecord 8.1.4 and sqlite3 not available");
        return;
    }
    let script = format!(
        r##"gem "activerecord", "8.1.4"
require "active_record"
require "sqlite3"
require "yaml"
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
I18n.backend.store_translations(:en, YAML.load({LOCALE:?})["en"])
{SCHEMA}
{APPLICATION_RECORD}
{REPLY}
{COUNTED}
{SCRIPT}"##
    );
    let output = std::process::Command::new("ruby").arg("-e").arg(&script).output().expect("ruby is on PATH");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("proc messages passed"),
        "activerecord 8.1.4 disagrees\n=== stdout ===\n{stdout}\n=== stderr ===\n{stderr}"
    );
}

/// A body whose text Rails fills in afterwards, that reads the error's data, whose `self` is the class, or that a lambda
/// of another arity would raise for: the rule runs with the default text, and says so.
#[test]
fn a_proc_message_that_is_not_read_says_so() {
    for body in [
        "proc { \"%{attribute} is odd\" }",
        "proc { I18n.t(\"replies.filled\") }",
        "proc { \"so #{I18n.t(\"replies.filled\")}\" }",
        "proc { I18n.t(\"filled\", scope: :replies) }",
        "proc { I18n.t(\"replies.missing\", default: \"%{attribute} is odd\") }",
        "proc { I18n.t(\"replies.missing\", default: [:\"replies.other\", :\"replies.filled\"]) }",
        "proc { |reply| I18n.t(\"replies.fill#{reply.kind}\") }",
        "proc { \"#{@kind ||= \"fallback\"}\" }",
        "->(_reply, data) { \"is #{data[:value]}\" }",
        "proc { default_text }",
        "proc { self.default_text }",
        "-> { \"needs words\" }",
        "->(_reply) { \"needs words\" }",
        "proc { :invalid }",
    ] {
        let warnings = app().edit("app/models/reply.rb", "proc { I18n.t(\"replies.body\") }", body).ingest_warnings();
        let told = warnings.iter().any(|w| w.contains("validates :body") && w.contains("message") && w.contains("the rule runs with its default message"));
        assert!(told, "{body}: {warnings:#?}");
    }
}

/// A text that asks I18n for no translation is kept there: only a key built as the app runs is dropped.
#[test]
fn strict_targets_keep_a_message_naming_the_locale() {
    let (out, errors) = app()
        .edit("app/models/reply.rb", "proc { I18n.t(\"replies.body\") }", "proc { \"invalid in #{I18n.default_locale}\" }")
        .emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.is_empty(), "{errors:#?}");
    let reply = std::fs::read_to_string(out.join("src/models/reply.rs")).unwrap();
    assert!(reply.contains("invalid in"), "{reply}");
}

#[test]
fn strict_targets_take_a_proc_message() {
    use roundhouse::project::BuildTarget;
    for target in [BuildTarget::Rust, BuildTarget::Go, BuildTarget::Typescript] {
        let (_, errors) = app().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:#?}");
    }
}
