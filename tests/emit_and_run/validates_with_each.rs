//! `validates_with` of an `ActiveModel::EachValidator`, the app's own or Rails' `PresenceValidator`, with `attributes:`.
//! Rails walks the attributes in the base `validate`, which reads each by its name. Spinel cannot, so it takes
//! the literal names at compile time and refuses the rest. The answers below are Active Record 8.1.4's.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const SCHEMA: &str = "ActiveRecord::Schema.define do\n  create_table \"notes\", force: :cascade do |t|\n    t.string \"title\"\n    t.string \"body\"\n    t.string \"slug\"\n  end\nend\n";

const RESERVED: &str = "class ReservedValidator < ActiveModel::EachValidator\n  def validate_each(record, attribute, value)\n    record.errors.add(attribute, \"is reserved\") if options[:words].include?(value)\n  end\nend\n";

const NOTE: &str = "class Note < ApplicationRecord
  validates_with ActiveModel::Validations::PresenceValidator, attributes: [:title]
  validates_with ActiveModel::Validations::PresenceValidator, attributes: :body, message: \"must be given\", if: -> { title == \"long\" }
  validates_with ReservedValidator, attributes: [:title, :slug], words: %w[admin new], allow_nil: true, on: :create

  # `errors` is a plain Array on Spinel, and the script below is not lowered.
  def problems
    errors.full_messages
  end
end
";

const CASES: &str = r#"
note = Note.new(title: "")
raise "blank" unless !note.valid? && note.problems == ["Title can't be blank"]
note = Note.new(title: "long", body: " ")
raise "message" unless !note.valid? && note.problems == ["Body must be given"]
note = Note.new(title: "admin", slug: "new")
raise "each" unless !note.valid? && note.problems == ["Title is reserved", "Slug is reserved"]
note = Note.new(title: "ok")
raise "valid" unless note.valid? && note.save
note.title = "admin"
raise "on create" unless note.valid?
puts "validates_with each passed"
"#;

fn app(note: &str) -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("db/schema.rb", SCHEMA)
        .write("app/validators/reserved_validator.rb", RESERVED)
        .write("app/models/note.rb", note)
}

#[test]
fn an_each_validator_given_its_attributes_checks_them() {
    app(NOTE).run_ruby(CASES).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_each_validator_given_its_attributes_checks_them_on_spinel() {
    app(NOTE).run_spinel_with_db(CASES).assert_passes();
}

#[test]
fn spinel_refuses_what_would_check_nothing() {
    let presence = "ActiveModel::Validations::PresenceValidator";
    for (what, note) in [
        ("computed attributes", format!("class Note < ApplicationRecord\n  NAMES = [:title]\n  validates_with {presence}, attributes: NAMES\nend\n")),
        ("computed attributes of the app's own", "class Note < ApplicationRecord\n  NAMES = [:title]\n  validates_with ReservedValidator, attributes: NAMES, words: []\nend\n".to_string()),
        ("a value prepared first", "class LowerValidator < ReservedValidator\n  def prepare_value_for_validation(value, _record, _attribute)\n    value.to_s.downcase\n  end\nend\n\nclass Note < ApplicationRecord\n  validates_with LowerValidator, attributes: [:title], words: [\"admin\"]\nend\n".to_string()),
        ("a subclass", format!("class Filled < {presence}\nend\n\nclass Note < ApplicationRecord\n  validates_with Filled, attributes: [:title]\nend\n")),
    ] {
        let errors = app(&note).lowering_errors(&[BuildTarget::Ruby, BuildTarget::Spinel]);
        let told = |errors: &[String]| errors.iter().any(|e| e.contains("EachValidator") || e.contains("PresenceValidator"));
        assert!(!told(&errors[0]), "{what} on Ruby: {:?}", errors[0]);
        assert!(told(&errors[1]), "{what} on Spinel: {:?}", errors[1]);
    }
}
