//! End-to-end tests for Wave 3 fixes:
//! - `delegate(*Config.defaults.keys, to: :config)` where `defaults` constructs an
//!   `ActiveSupport::OrderedOptions` subclass in a local, assigns keys, and returns it
//!   (ViewComponent 4.25's `ViewComponent::Config.defaults`), keeping constructor keyword
//!   arguments modeled on subclasses.
//! - `add_check_constraint` / `t.check_constraint` with `validate: false` (emits `NOT VALID`
//!   on PostgreSQL DDL and enforces new rows on both SQLite and PostgreSQL).
//! - `encrypts :col, *CONSTANT_ARRAY` splatting a literal/composed constant array of symbols
//!   defined earlier on the model.
//! - Non-ActiveRecord classes (e.g. test inner classes) that `include AASM` replay `aasm do`
//!   on the Ruby target.
//! - `ActiveSupport.on_load(:active_record) { extend ... }` pure mixin hooks do not poison
//!   `configured_superclass::replay` when unrelated classes define `extend`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/pg_test_url.rs"]
mod pg_test_url;

use roundhouse::project::BuildTarget;
use std::process::Command;

const CONFIG_CLASS_RB: &str = r#"
module UiKit
  class Config
    class Options < ActiveSupport::OrderedOptions
      def initialize(namespace, allowed_keys, default: nil)
        super(default)
        @namespace = namespace
        @allowed_keys = allowed_keys
      end
    end

    class << self
      def defaults
        options = Options.new(
          "config.uikit",
          %i[generate previews instrumentation_enabled]
        )
        options.generate = default_generate_options
        options.previews = { enabled: false }
        options.instrumentation_enabled = false
        options
      end

      def default_generate_options
        { path: "app/components" }
      end

      def current
        @current ||= defaults
      end
    end
  end

  class BaseComponent
    class << self
      delegate(*UiKit::Config.defaults.keys, to: :config)

      def config
        UiKit::Config.current
      end
    end

    def initialize
    end
  end

  class BadgeComponent < BaseComponent
    attr_reader :label, :tone

    def initialize(label:, tone: :neutral)
      @label = label
      @tone = tone
    end
  end

  class BadgeCaller
    def self.make
      BadgeComponent.new(label: "Ready", tone: :ok)
    end
  end
end
"#;

const SCHEMA_WITH_UNVALIDATED_CHECK: &str = r#"
ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "profiles", force: :cascade do |t|
    t.string "legal_name"
    t.string "city"
    t.string "state"
    t.integer "rank", default: 1, null: false
    t.datetime "created_at", null: false
    t.datetime "updated_at", null: false
  end

  add_check_constraint "profiles", "rank >= 1", name: "profiles_rank_positive", validate: false
end
"#;

const PROFILE_MODEL_RB: &str = r#"
class Profile < ApplicationRecord
  ADDRESS_FIELDS = %i[city state].freeze
  encrypts :legal_name, *ADDRESS_FIELDS
end
"#;

const ENCRYPTION_INIT_RB: &str = r#"
ActiveRecord::Encryption.configure(
  primary_key: "p" * 32,
  deterministic_key: "d" * 32,
  key_derivation_salt: "s" * 32
)
"#;

const WAVE3_SQLITE_TEST_RB: &str = r#"
require "test_helper"

class Wave3SqliteTest < ActiveSupport::TestCase
  test "ordered options subclass delegate splat preserves constructor keyword arguments" do
    badge = UiKit::BadgeCaller.make
    assert_equal "Ready", badge.label
    assert_equal :ok, badge.tone
    assert_equal false, UiKit::BaseComponent.instrumentation_enabled
  end

  test "encrypts with splatted constant array encrypts all listed columns" do
    p = Profile.create!(legal_name: "Acme Ltd", city: "Curitiba", state: "PR", rank: 2)
    reloaded = Profile.find(p.id)
    assert_equal "Acme Ltd", reloaded.legal_name
    assert_equal "Curitiba", reloaded.city
    assert_equal "PR", reloaded.state

    raw = ActiveRecord::Base.connection.select_one("SELECT legal_name, city, state FROM profiles WHERE id = #{p.id}")
    refute_equal "Acme Ltd", raw["legal_name"]
    refute_equal "Curitiba", raw["city"]
    refute_equal "PR", raw["state"]
  end

  test "unvalidated check constraint still enforces new inserts" do
    assert_raises(ActiveRecord::StatementInvalid) do
      Profile.create!(legal_name: "Bad", rank: 0)
    end
  end
end
"#;

#[test]
fn wave3_ordered_options_delegate_splat_encrypts_const_splat_and_check_validate_false() {
    let app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA_WITH_UNVALIDATED_CHECK)
            .write(
                "app/models/application_record.rb",
                "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
            )
            .write("app/models/profile.rb", PROFILE_MODEL_RB)
            .write("app/models/ui_kit.rb", CONFIG_CLASS_RB)
            .write("config/initializers/encryption.rb", ENCRYPTION_INIT_RB)
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
            .write(
                "test/test_helper.rb",
                "require_relative \"../config/environment\"\nrequire \"rails/test_help\"\n",
            )
            .write("test/models/wave3_sqlite_test.rb", WAVE3_SQLITE_TEST_RB)
    };

    let (emitted, errors) = app().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "unexpected emit errors: {errors:#?}");

    let caller = std::fs::read_to_string(emitted.join("app/models/ui_kit/badge_caller.rb"))
        .expect("emitted badge_caller.rb");
    assert!(
        caller.contains("BadgeComponent.new(label: \"Ready\", tone: :ok)"),
        "expected clean constructor kwargs call:\n{caller}"
    );
    assert!(
        !caller.contains("constructor keyword arguments not supported"),
        "constructor kwargs should not be stubbed:\n{caller}"
    );

    app()
        .run_tests(&["test/models/wave3_sqlite_test.rb"])
        .assert_passes();
}

#[test]
fn wave3_pg_check_constraint_validate_false_emits_not_valid() {
    let pg_database_yml = "default: &default\n  adapter: postgresql\n  encoding: unicode\ntest:\n  <<: *default\n  database: wave3_pg_test\n";
    let (emitted, errors) = emit_and_run::empty_app()
        .write("config/database.yml", pg_database_yml)
        .write("db/schema.rb", SCHEMA_WITH_UNVALIDATED_CHECK)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/profile.rb", "class Profile < ApplicationRecord\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "test/test_helper.rb",
            "require_relative \"../config/environment\"\nrequire \"rails/test_help\"\n",
        )
        .write(
            "test/models/wave3_pg_check_test.rb",
            "require \"test_helper\"\nclass Wave3PgCheckTest < ActiveSupport::TestCase\n  test \"enforces not-valid check constraint on new rows\" do\n    p = Profile.create!(legal_name: \"Good\", rank: 3)\n    assert_equal 3, p.rank\n    assert_raises(ActiveRecord::StatementInvalid) { Profile.create!(legal_name: \"Bad\", rank: 0) }\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);

    assert!(errors.is_empty(), "unexpected emit errors: {errors:#?}");
    let schema = std::fs::read_to_string(emitted.join("config/schema.rb")).expect("config/schema.rb");
    assert!(
        schema.contains("NOT VALID"),
        "expected NOT VALID in PG schema DDL:\n{schema}"
    );

    let Some(pg) = pg_test_url::pg_test_db("wave3_pg_check") else {
        return;
    };
    let out = Command::new("ruby")
        .arg("test/models/wave3_pg_check_test.rb")
        .current_dir(&emitted)
        .env("DATABASE_URL", &pg.url)
        .output()
        .expect("run pg check test");
    assert!(
        out.status.success(),
        "pg check test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn wave3_non_ar_class_including_aasm_replays_aasm_block() {
    let aasm_stub = r#"
module AASM
  def self.included(base)
    base.extend(ClassMethods)
  end

  module ClassMethods
    def aasm(&block)
      @aasm_defined = true
    end

    def aasm_defined?
      @aasm_defined == true
    end
  end
end
"#;
    let test_rb = r#"
require "test_helper"

class StateMachineSpecTest < ActiveSupport::TestCase
  class CycleBox
    include AASM

    aasm do
      state :draft, initial: true
    end
  end

  test "replays aasm block on inner class" do
    assert CycleBox.aasm_defined?
  end
end
"#;
    let (emitted, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA_WITH_UNVALIDATED_CHECK)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write("app/models/aasm.rb", aasm_stub)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "test/test_helper.rb",
            "require_relative \"../config/environment\"\nrequire \"rails/test_help\"\n",
        )
        .write("test/models/state_machine_spec_test.rb", test_rb)
        .emit(BuildTarget::Ruby);

    assert!(errors.is_empty(), "unexpected emit errors: {errors:#?}");
    let emitted_test =
        std::fs::read_to_string(emitted.join("test/models/state_machine_spec_test.rb"))
            .expect("emitted state_machine_spec_test.rb");
    assert!(
        emitted_test.contains("aasm do"),
        "expected `aasm do` block to be replayed in emitted inner class:\n{emitted_test}"
    );
}

