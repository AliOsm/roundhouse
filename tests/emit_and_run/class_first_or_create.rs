//! `first_or_create`, `first_or_create!` and `first_or_initialize` called on a model class, by name or bare in one of
//! its class methods: Rails delegates them to `all`. Each expected value is ActiveRecord 8.1.4's.

use super::emit_and_run;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/models/setting.rb",
            r#"class Setting < ApplicationRecord
  self.table_name = "articles"
  validates :title, presence: true

  def self.instance
    first_or_create!(title: "One", body: "A long enough body")
  end

  def self.on_self
    self.first_or_create(title: "Self")
  end

  def self.bare
    first_or_create!
  end

  def self.from_block
    first_or_create(body: "given") { |setting| setting.title = "from the block" }
  end

  def self.built
    first_or_initialize(body: "given") { |setting| setting.title = "built" }
  end
end
"#,
        )
        .write(
            "app/models/pinned_setting.rb",
            r#"class PinnedSetting < ApplicationRecord
  self.table_name = "articles"
  default_scope { where(title: "pinned") }

  def self.instance
    first_or_create!(body: "A long enough body")
  end
end
"#,
        )
        .write(
            "app/models/own_setting.rb",
            r#"class OwnSetting < ApplicationRecord
  self.table_name = "articles"

  def self.first_or_create!(attributes = nil)
    "its own"
  end

  def self.instance
    first_or_create!(title: "One")
  end
end
"#,
        )
        .write(
            "app/models/setting_calls.rb",
            r#"class SettingCalls
  def self.named(title)
    Setting.first_or_create!(title: title)
  end

  def self.soft
    Setting.first_or_create
  end

  def self.unsaved
    Setting.first_or_initialize(title: "unsaved")
  end

  def self.scoped(body)
    Setting.where(body: body).instance
  end

  def self.scoped_on_self(body)
    Setting.where(body: body).on_self
  end

  def self.scoped_built(title)
    Setting.where(created_at: nil, title: title).built
  end

  def self.scoping(body)
    Setting.where(body: body).scoping { Setting.first_or_create!(title: "scoping") }
  end
end
"#,
        )
}

const SCRIPT: &str = r##"
def check(name, got, want)
  raise "#{name}: #{got.inspect}, Rails #{want.inspect}" unless got == want
end

def seen(record)
  [record.title, record.body, record.persisted?, Article.count]
end

def empty
  Article.delete_all
end

empty
invalid = begin
  Setting.bare
rescue ActiveRecord::RecordInvalid => e
  e.message
end
check "bang, invalid", [invalid, Article.count], ["Validation failed: Title can't be blank", 0]
check "invalid", seen(SettingCalls.soft), [nil, nil, false, 0]
check "initialize", seen(SettingCalls.unsaved), ["unsaved", nil, false, 0]
check "initialize, block", seen(Setting.built), ["built", "given", false, 0]

check "implicit self", seen(Setting.instance), ["One", "A long enough body", true, 1]
log = Db.capture_sql do
  check "found", seen(Setting.instance), ["One", "A long enough body", true, 1]
  check "found by name", seen(SettingCalls.named("Two")), ["One", "A long enough body", true, 1]
  check "found, no arguments", seen(Setting.bare), ["One", "A long enough body", true, 1]
  check "found, block not run", seen(Setting.from_block), ["One", "A long enough body", true, 1]
end
check "writes for a found row", log.grep(/\A\s*(INSERT|UPDATE)/i), []

empty
check "by name", seen(SettingCalls.named("Two")), ["Two", nil, true, 1]
empty
check "self", seen(Setting.on_self), ["Self", nil, true, 1]
empty
check "block", seen(Setting.from_block), ["from the block", "given", true, 1]

check "default scope", seen(PinnedSetting.instance), ["pinned", "A long enough body", true, 2]
check "default scope, found", seen(PinnedSetting.instance), ["pinned", "A long enough body", true, 2]

check "a relation's class method", seen(SettingCalls.scoped_on_self("scoped")), ["Self", "scoped", true, 3]
check "a relation's class method, found", seen(SettingCalls.scoped("scoped")), ["Self", "scoped", true, 3]
check "a relation's class method, block", seen(SettingCalls.scoped_built("absent")), ["built", "given", false, 3]
check "scoping", seen(SettingCalls.scoping("in scoping")), ["scoping", "in scoping", true, 4]

check "the class's own", [OwnSetting.instance, OwnSetting.first_or_create!], ["its own", "its own"]
puts "class first_or_create passed"
"##;

#[test]
fn a_model_class_answers_first_or_create_through_all() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("class first_or_create passed"), "{}", run.stdout);
}

/// No other runtime has them on the class: each call is reported, not emitted.
#[test]
fn the_other_targets_report_it() {
    use roundhouse::project::BuildTarget;
    let model = |body: &str| {
        emit_and_run::real_blog().write(
            "app/models/setting.rb",
            &format!("class Setting < ApplicationRecord\n  self.table_name = \"articles\"\n\n  def self.instance\n    {body}\n  end\nend\n"),
        )
    };
    let reported = |body: &str, target| {
        let (_tree, errors) = model(body).emit(target);
        errors.iter().any(|e| e.contains("first_or_create on a model class"))
    };
    for target in [BuildTarget::Spinel, BuildTarget::Typescript, BuildTarget::Rust] {
        for body in ["first_or_create!(title: \"One\")", "self.first_or_create", "Setting.first_or_create!", "first_or_initialize(title: \"One\")"] {
            assert!(reported(body, target), "{target:?}: {body}");
        }
    }
    assert!(!reported("first_or_initialize", BuildTarget::Spinel));
    assert!(!reported("first_or_create!(title: \"One\")", BuildTarget::Jruby));
}
