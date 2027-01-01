//! `validates …, strict: true` raises the full message in place of recording the error, as Rails 8.1.4 does.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const PROBE: &str = r##"class Probe < ApplicationRecord
  class TooLong < StandardError
  end

  self.table_name = "articles"

  validates :body, length: { minimum: 3 }, if: -> { title != "skip" }
  validates :title, presence: true, strict: true
  validates :title, length: { maximum: 5 }, format: { without: /!/, message: "shouts" }, strict: TooLong
  validates :body, exclusion: { in: ["nope"] }, strict: false
  validates_format_of :body, without: /\?/, strict: true, if: -> { title == "ask" }

  # `errors` is a plain Array on Spinel, and the script below is not lowered.
  def problems
    errors.full_messages
  end
end
"##;

const ASSERTIONS: &str = r##"def outcome(title, body)
  probe = Probe.new(title: title, body: body)
  [probe.valid?, probe.problems]
rescue StandardError => e
  [e.class.name, e.message, probe.problems]
end

{
  ["ok", "long enough"] => [true, []],
  [nil, "long enough"] => ["ActiveModel::StrictValidationFailed", "Title can't be blank", []],
  ["", "x"] => ["ActiveModel::StrictValidationFailed", "Title can't be blank", ["Body is too short (minimum is 3 characters)"]],
  ["too long", "long enough"] => ["Probe::TooLong", "Title is too long (maximum is 5 characters)", []],
  ["hey!", "long enough"] => ["Probe::TooLong", "Title shouts", []],
  ["ok", "nope"] => [false, ["Body is reserved"]],
  ["ask", "why?"] => ["ActiveModel::StrictValidationFailed", "Body is invalid", []],
  ["ok", "why?"] => [true, []]
}.each do |(title, body), want|
  got = outcome(title, body)
  raise "#{title.inspect}, #{body.inspect}: #{got.inspect}, not #{want.inspect}" unless got == want
end

begin
  Probe.create!(title: nil, body: "long enough")
  raise "saved"
rescue ActiveModel::StrictValidationFailed => e
  raise e.message unless e.message == "Title can't be blank"
end
begin
  Probe.new(title: nil, body: "long enough").save
  raise "save answered"
rescue ActiveModel::StrictValidationFailed
end
puts "strict passed"
"##;

#[test]
fn a_strict_rule_raises_its_full_message() {
    emit_and_run::real_blog().write("app/models/probe.rb", PROBE).run_ruby(ASSERTIONS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_strict_rule_raises_its_full_message_on_spinel() {
    emit_and_run::real_blog().write("app/models/probe.rb", PROBE).run_spinel_with_db(ASSERTIONS).assert_passes();
}

#[test]
fn a_target_without_the_class_reports_the_rule() {
    for target in [BuildTarget::Rust, BuildTarget::Roda] {
        let (_, errors) = emit_and_run::real_blog().write("app/models/probe.rb", PROBE).emit(target);
        assert!(errors.iter().any(|e| e.contains("validates :title, strict:")), "{target:?}: {errors:#?}");
    }
}

const MANY: &str = r##"class Many < ApplicationRecord
  self.table_name = "articles"
  validates :title, :body, presence: true, length: { minimum: 3 }, strict: true
end
"##;

#[test]
fn the_first_rule_reaches_every_attribute_before_the_next() {
    emit_and_run::real_blog()
        .write("app/models/many.rb", MANY)
        .run_ruby(
            r##"begin
  Many.new(title: "x", body: nil).valid?
  raise "valid"
rescue ActiveModel::StrictValidationFailed => e
  raise e.message unless e.message == "Body can't be blank"
end
"##,
        )
        .assert_passes();
}

const PLACE: &str = r##"class Place < ApplicationRecord
  class Bad < StandardError
  end
end
"##;

const SHOP: &str = r##"class Shop < Place
  class Bad < StandardError
  end

  validates :title, presence: true, strict: Bad
end
"##;

const SHOP_ASSERTIONS: &str = r##"begin
  Shop.new.valid?
  raise "valid"
rescue Shop::Bad => e
  raise e.message unless e.message == "Title can't be blank"
end
raise "the parent" unless Place.new.valid?
"##;

#[test]
fn a_subclass_raises_the_class_it_names() {
    emit_and_run::real_blog()
        .edit(
            "db/schema.rb",
            "  create_table \"articles\", force: :cascade do |t|\n",
            "  create_table \"places\", force: :cascade do |t|\n    t.string \"type\"\n    t.string \"title\"\n  end\n\n  create_table \"articles\", force: :cascade do |t|\n",
        )
        .write("app/models/place.rb", PLACE)
        .write("app/models/shop.rb", SHOP)
        .run_ruby(SHOP_ASSERTIONS)
        .assert_passes();
}
