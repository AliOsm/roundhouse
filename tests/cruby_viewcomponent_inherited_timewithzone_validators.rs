//! End-to-end regressions for:
//! 1. `inherited(child)` built-in scalar queries (`child.name.underscore`) leaving
//!    subclass keyword constructors verified while still refusing overrides of `name`.
//! 2. `ActiveSupport::TimeWithZone` in RBS/inline declared types resolving to `Ty::Time`.
//! 3. `JobRegistry.locate` omitting an empty `case ... else` block on Ruby 4.0 when
//!    an app has no locatable models.
//! 4. ViewComponent plain global `t("...")` / `translate("...")` lowering to `I18n`
//!    when no sidecar locale files exist, while still reporting relative/sidecar/HTML calls.
//! 5. Standard Rails framework constants (`Arel::Nodes::True`/`False`,
//!    `ActionDispatch::ParamError`, `ActiveRecord::Type::DateTime`,
//!    `ActiveModel::Validations::PresenceValidator`, `ActiveModel::Errors`,
//!    `ActiveStorage::Attached::One`/`Many`) and `ActiveModel::EachValidator#validate`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::process::Command;

use roundhouse::project::BuildTarget;

#[test]
fn inherited_builtin_scalar_query_keeps_keyword_constructor_and_refuses_overrides() {
    let base = r#"class BaseWidget
  def self.virtual_path
    @virtual_path
  end

  def self.virtual_path=(value)
    @virtual_path = value
  end

  def self.inherited(child)
    child.virtual_path = child.name ? child.name.underscore : nil
    super
  end
end
"#;
    let sub = r#"class BadgeWidget < BaseWidget
  attr_reader :label, :tone

  def initialize(label:, tone: "neutral")
    @label = label
    @tone = tone
  end
end
"#;

    let caller = r#"class BadgeCaller
  def self.make
    BadgeWidget.new(label: "Beta", tone: "info")
  end
end
"#;

    // Positive: unrelated `def name` and `def underscore` on other classes do not shadow
    // `Module#name` on `child` (so `child.name.underscore` stays modeled).
    let unrelated = r#"class UnrelatedThing
  def name
    public_send(@reader)
  end

  def underscore
    public_send(@reader)
  end
end
"#;
    let run = emit_and_run::real_blog()
        .write("app/lib/base_widget.rb", base)
        .write("app/lib/badge_widget.rb", sub)
        .write("app/lib/badge_caller.rb", caller)
        .write("app/lib/unrelated_thing.rb", unrelated)
        .run_ruby(
            r#"
w = BadgeCaller.make
raise "wrong widget: #{w.label}/#{w.tone}" unless w.label == "Beta" && w.tone == "info"
raise "wrong virtual_path: #{BadgeWidget.virtual_path.inspect}" unless BadgeWidget.virtual_path == "badge_widget"
puts "inherited_scalar_ok"
"#,
        );
    assert!(
        !run.errors.iter().any(|e| e.contains("constructor keyword arguments")),
        "{:#?}",
        run.errors
    );
    run.assert_passes();
    assert!(run.stdout.contains("inherited_scalar_ok"), "{}", run.stdout);

    // Adversarial negative: overriding `self.name` on the family or `Object`, dynamically
    // defining `name`, or recovering the class via `constantize` / `const_get` must refuse.
    for extra in [
        "class ShadowWidget < BaseWidget\n  def self.name\n    self\n  end\nend\n",
        "class Object\n  def name\n    self\n  end\nend\n",
        "class Installer\n  def self.wire\n    BaseWidget.define_singleton_method(:name) { self }\n  end\nend\n",
        "class ReopenBase < BaseWidget\n  def self.inherited(child)\n    child.name.constantize.define_singleton_method(:new) { |*a| a }\n    super\n  end\nend\nclass ReopenSub < ReopenBase\n  def initialize(label:)\n    @label = label\n  end\nend\nclass ReopenCaller\n  def self.make\n    ReopenSub.new(label: \"x\")\n  end\nend\n",
        "class HelperBase < BaseWidget\n  def self.install(name)\n    name.constantize.define_singleton_method(:new) { |*a| a }\n  end\n  def self.inherited(child)\n    install(child.name)\n    super\n  end\nend\nclass HelperSub < HelperBase\n  def initialize(label:)\n    @label = label\n  end\nend\nclass HelperCaller\n  def self.make\n    HelperSub.new(label: \"x\")\n  end\nend\n",
    ] {
        let (_, errors) = emit_and_run::real_blog()
            .write("app/lib/base_widget.rb", base)
            .write("app/lib/badge_widget.rb", sub)
            .write("app/lib/badge_caller.rb", caller)
            .write("app/lib/unrelated_thing.rb", unrelated)
            .write("app/lib/extra.rb", extra)
            .emit(BuildTarget::Ruby);
        assert!(
            errors.iter().any(|e| e.contains("constructor keyword arguments")),
            "expected refusal for:\n{extra}\ngot: {errors:#?}"
        );
    }
}

#[test]
fn time_with_zone_declared_type_and_framework_constants_and_each_validator_work() {
    let run = emit_and_run::real_blog()
        .write(
            "app/lib/deadline_box.rb",
            r#"class DeadlineBox
  attr_reader :due_at

  def initialize(due_at)
    @due_at = due_at #: ActiveSupport::TimeWithZone
  end

  def iso
    @due_at.iso8601
  end
end
"#,
        )
        .write(
            "app/lib/sandbox/active_support/time_with_zone.rb",
            "module Sandbox\n  module ActiveSupport\n    class TimeWithZone\n      def label\n        \"scoped_twz\"\n      end\n    end\n  end\nend\n",
        )
        .write(
            "app/lib/sandbox/reader.rb",
            "module Sandbox\n  class Reader\n    def initialize(val)\n      @val = val #: ActiveSupport::TimeWithZone\n    end\n    def label\n      @val.label\n    end\n  end\nend\n",
        )
        .write(
            "app/validators/non_blank_code_validator.rb",
            r#"class NonBlankCodeValidator < ActiveModel::EachValidator
  def prepare_value_for_validation(value, _record, _attribute)
    value.is_a?(String) ? value.downcase : value
  end

  def validate_each(record, attribute, value)
    record.errors.add(attribute, :invalid) unless value == "ok"
  end
end
"#,
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  validates_with NonBlankCodeValidator, attributes: [:title]\n  validates_with ActiveModel::Validations::PresenceValidator, attributes: [:body], message: \"must be given\"\n",
        )
        .run_ruby(
            r##"
t = ActiveRecord::Type::DateTime.new.cast("2026-05-01T12:00:00Z")
raise "DateTime cast failed: #{t.inspect}" unless t.is_a?(Time)
d = ActiveRecord::Type::DateTime.new.cast(Date.new(2026, 5, 1))
raise "DateTime cast(Date) should return Time, got #{d.class}" unless d.is_a?(Time)
n = ActiveRecord::Type::DateTime.new.cast(7)
raise "DateTime cast(7) should return nil, got #{n.inspect}" unless n.nil?
box = DeadlineBox.new(t)
raise "DeadlineBox iso failed: #{box.iso.inspect}" unless box.iso.start_with?("2026-05-01T12:00:00")
scoped = Sandbox::Reader.new(Sandbox::ActiveSupport::TimeWithZone.new)
raise "Lexical TimeWithZone failed: #{scoped.label}" unless scoped.label == "scoped_twz"

raise "Arel False failed" unless Arel::Nodes::False.new.to_sql == "FALSE"
raise "Arel True failed" unless Arel::Nodes::True.new.to_sql == "TRUE"
raise "ActionDispatch::ParamError not StandardError" unless ActionDispatch::ParamError < StandardError
raise "PresenceValidator not EachValidator" unless ActiveModel::Validations::PresenceValidator < ActiveModel::EachValidator

a = Article.new(title: "BAD", body: "   ")
raise "Validators did not reject invalid article" if a.valid?
raise "Custom EachValidator did not reject BAD title: #{a.errors.full_messages}" unless a.errors.of_kind?(:title, :invalid)
raise "PresenceValidator did not record :blank with option: #{a.errors.full_messages}" unless a.errors.of_kind?(:body, :blank) && a.errors[:body].include?("must be given")
raise "ActiveModel::Errors constant mismatch" unless a.errors.is_a?(ActiveModel::Errors)
raise "ActiveModel::Error constant mismatch" unless a.errors.first.is_a?(ActiveModel::Error)

# Two-argument message proc receives (record, data) and strict: true raises StrictValidationFailed.
proc_validator = ActiveModel::Validations::PresenceValidator.new(
  attributes: [:body],
  message: ->(record, data) { "#{data[:attribute]} required for #{record.title}" }
)
a2 = Article.new(title: "OK", body: "   ")
proc_validator.validate(a2)
raise "2-arg message proc failed: #{a2.errors[:body].inspect}" unless a2.errors[:body].include?("Body required for OK")

strict_raised = false
begin
  ActiveModel::Validations::PresenceValidator.new(attributes: [:body], strict: true).validate(Article.new(title: "OK", body: "   "))
rescue ActiveModel::StrictValidationFailed => e
  strict_raised = e.message.include?("Body")
end
raise "strict: true did not raise ActiveModel::StrictValidationFailed" unless strict_raised

# Uppercase "OK" passes because prepare_value_for_validation downcases it before validate_each.
b = Article.new(title: "OK", body: "present body")
raise "EachValidator#validate rejected valid title: #{b.errors.full_messages}" unless b.valid?

# Plain owner without error_details works with ActiveModel::Errors.new(self).
plain = Object.new
errs = ActiveModel::Errors.new(plain)
errs.add(:name, :blank)
raise "Plain owner messages failed: #{errs.messages.inspect}" unless errs.messages[:name] == ["can't be blank"]
errs.clear
raise "Plain owner clear failed: #{errs.messages.inspect}" unless errs.empty? && errs.messages.empty?

puts "wave8_constants_ok"
"##,
        );
    assert!(
        !run.errors.iter().any(|e| e.contains("declared type not supported") || e.contains("constant not supported")),
        "{:#?}",
        run.errors
    );
    run.assert_passes();
    assert!(run.stdout.contains("wave8_constants_ok"), "{}", run.stdout);
}

#[test]
fn job_registry_locate_stays_valid_ruby_without_locatable_models() {
    let app = emit_and_run::empty_app()
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write(
            "app/jobs/ping_job.rb",
            "class PingJob < ApplicationJob\n  def perform(msg)\n    msg\n  end\nend\n",
        );

    let (emitted, _errors) = app.emit(BuildTarget::Ruby);
    let registry = emitted.join("runtime/job_registry.rb");
    let src = std::fs::read_to_string(&registry).expect("runtime/job_registry.rb");
    assert!(!src.contains("case model_name\n    else"), "empty case emitted:\n{src}");

    let out = Command::new("ruby")
        .args(["-c", registry.to_str().unwrap()])
        .output()
        .expect("ruby -c");
    assert!(
        out.status.success(),
        "ruby -c failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn view_component_global_translation_lowers_without_sidecar_and_reports_relative_or_sidecar() {
    let vc_base = r#"module ViewComponent
  module Translatable
    def translate(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end
    def t(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end
  end

  class Base
    include ViewComponent::Translatable

    def self.__vc_compile; nil; end
    def self.registered_slots; @registered_slots ||= {}; end
    def self.registered_slots=(v); @registered_slots = v; end
    def self.__vc_provided_collection_parameter; nil; end
    def self.with_collection_parameter(_p); nil; end
    def self.identifier; @identifier; end
    def self.identifier=(v); @identifier = v; end
    def self.virtual_path; @virtual_path; end
    def self.virtual_path=(v); @virtual_path = v; end
  end
end
"#;

    let locales = "en:\n  shared:\n    saving: \"Saving...\"\n    greeting: \"Hi %{name}\"\n";

    // Plain global t("shared.saving") without sidecar locale files lowers to I18n.
    let run = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/components/save_button_component.rb",
            r#"class SaveButtonComponent < ViewComponent::Base
  def initialize(name:)
    @name = name
  end

  def label
    t("shared.saving")
  end

  def greeting
    translate("shared.greeting", name: @name)
  end
end
"#,
        )
        .run_ruby(
            r#"
btn = SaveButtonComponent.new(name: "Ada")
raise "label mismatch: #{btn.label.inspect}" unless btn.label == "Saving..."
raise "greeting mismatch: #{btn.greeting.inspect}" unless btn.greeting == "Hi Ada"
puts "vc_global_t_ok"
"#,
        );
    assert!(
        !run.errors.iter().any(|e| e.contains("component's translation")),
        "{:#?}",
        run.errors
    );
    run.assert_passes();
    assert!(run.stdout.contains("vc_global_t_ok"), "{}", run.stdout);

    // Relative keys and components with sidecar .yml files must still report unsupported.
    let (_, rel_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/components/rel_component.rb",
            "class RelComponent < ViewComponent::Base\n  def label\n    t(\".title\")\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        rel_errors.iter().any(|e| e.contains("component's translation")),
        "expected relative key warning: {rel_errors:#?}"
    );

    let (_, sidecar_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write("app/components/sidecar_component.en.yml", "en:\n  title: \"Sidecar\"\n")
        .write(
            "app/components/sidecar_component.rb",
            "class SidecarComponent < ViewComponent::Base\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        sidecar_errors.iter().any(|e| e.contains("component's translation")),
        "expected sidecar locale warning: {sidecar_errors:#?}"
    );

    // Non-app/components base sidecar, -html / /html keys, and descendant `t` overrides must NOT lower to I18n.
    let (_, lib_sidecar_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write("app/lib/shared_base_component.en.yml", "en:\n  title: \"Lib\"\n")
        .write(
            "app/lib/shared_base_component.rb",
            "class SharedBaseComponent < ViewComponent::Base\nend\n",
        )
        .write(
            "app/components/child_of_lib_component.rb",
            "class ChildOfLibComponent < SharedBaseComponent\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        lib_sidecar_errors.iter().any(|e| e.contains("component's translation")),
        "expected non-app/components ancestor sidecar warning: {lib_sidecar_errors:#?}"
    );

    for html_key in ["shared-html", "shared/html", "shared_html", "html"] {
        let (_, html_errors) = emit_and_run::real_blog()
            .write("config/locales/en.yml", locales)
            .write("app/lib/view_component/base.rb", vc_base)
            .write(
                "app/components/html_key_component.rb",
                &format!("class HtmlKeyComponent < ViewComponent::Base\n  def label\n    t({html_key:?})\n  end\nend\n"),
            )
            .emit(BuildTarget::Ruby);
        assert!(
            html_errors.iter().any(|e| e.contains("component's translation")),
            "expected html key warning for {html_key:?}: {html_errors:#?}"
        );
    }

    let (_, override_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/components/parent_t_component.rb",
            "class ParentTComponent < ViewComponent::Base\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .write(
            "app/components/child_t_component.rb",
            "class ChildTComponent < ParentTComponent\n  def t(_key)\n    \"child override\"\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        override_errors.iter().any(|e| e.contains("component's translation")),
        "expected descendant t override to block parent lowering: {override_errors:#?}"
    );

    // Included module `t` override must preserve receiver dispatch (not lower to I18n.t).
    let mod_run = emit_and_run::real_blog()
        .write("config/locales/en.yml", locales)
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/lib/custom_labels.rb",
            "module CustomLabels\n  def t(_key)\n    \"from_mixin\"\n  end\nend\n",
        )
        .write(
            "app/components/mixin_t_component.rb",
            "class MixinTComponent < ViewComponent::Base\n  include CustomLabels\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .run_ruby(
            "raise 'mixin t bypassed' unless MixinTComponent.new.label == 'from_mixin'\nputs 'mixin_t_ok'\n",
        );
    mod_run.assert_passes();
    assert!(mod_run.stdout.contains("mixin_t_ok"), "{}", mod_run.stdout);
}

#[test]
fn real_view_component_4_keeps_keyword_constructors_modeled() {
    let out = Command::new("ruby")
        .args(["-e", "print Gem::Specification.find_by_name('view_component', '>= 4.0').gem_dir"])
        .output();
    let Ok(out) = out else { return };
    if !out.status.success() {
        return;
    }
    let gem_dir = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).into_owned());
    let ver = gem_dir
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("view_component-"))
        .unwrap_or("4.25.0")
        .to_string();

    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }

    let fixture = roundhouse::fixtures::real_blog();
    let lock = std::fs::read_to_string(fixture.join("Gemfile.lock"))
        .unwrap()
        .replacen(
            "\n    rack (",
            &format!("\n    view_component ({ver})\n      actionview (>= 7.1.0)\n      activesupport (>= 7.1.0)\n    rack ("),
            1,
        )
        .replacen("DEPENDENCIES\n", "DEPENDENCIES\n  view_component\n", 1);
    let gemfile = std::fs::read_to_string(fixture.join("Gemfile")).unwrap() + "gem \"view_component\"\n";

    let mut overlay = emit_and_run::real_blog()
        .write("Gemfile", &gemfile)
        .write("Gemfile.lock", &lock)
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write(
            "app/components/pill_component.rb",
            r#"class PillComponent < ViewComponent::Base
  def initialize(label:, tone: "info")
    @label = label
    @tone = tone
  end

  def call
    "<span class=\"pill-#{@tone}\">#{@label}</span>".html_safe
  end
end
"#,
        )
        .write(
            "app/lib/pill_probe.rb",
            r#"class PillProbe
  def self.render_one
    PillComponent.new(label: "Live", tone: "ok").render_in(ActionView::Base.new).to_s
  end
end
"#,
        );
    let mut files = Vec::new();
    walk(&gem_dir, &gem_dir.join("lib"), &mut files);
    for file in files {
        let Ok(text) = std::fs::read_to_string(gem_dir.join(&file)) else { continue };
        overlay = overlay.write(
            &format!("vendor/bundle/ruby/4.0.0/gems/view_component-{ver}/{}", file.display()),
            &text,
        );
    }

    let run = overlay.run_ruby(
        r#"
html = PillProbe.render_one
raise "wrong pill html: #{html.inspect}" unless html == "<span class=\"pill-ok\">Live</span>"
puts "vc4_kw_ctor_ok"
"#,
    );
    let kw_errors: Vec<_> = run
        .errors
        .iter()
        .filter(|e| e.contains("constructor keyword arguments"))
        .collect();
    assert!(kw_errors.is_empty(), "ViewComponent 4 constructor errors: {kw_errors:#?}");
    assert!(
        run.stdout.contains("vc4_kw_ctor_ok"),
        "ViewComponent 4 probe failed:\nstdout: {}\nstderr: {}",
        run.stdout,
        run.stderr
    );
}

#[test]
fn source_gem_each_validator_via_validates_with_survives_shake() {
    let fixture = roundhouse::fixtures::real_blog();
    let lock = std::fs::read_to_string(fixture.join("Gemfile.lock"))
        .unwrap()
        .replacen(
            "\n    rack (",
            "\n    oauthkit (1.0.0)\n      railties (>= 7.0)\n    rack (",
            1,
        )
        .replacen("DEPENDENCIES\n", "DEPENDENCIES\n  oauthkit\n", 1);
    let gemfile = std::fs::read_to_string(fixture.join("Gemfile")).unwrap() + "gem \"oauthkit\"\n";
    let gem_root = "vendor/bundle/ruby/4.0.0/gems/oauthkit-1.0.0";

    let run = emit_and_run::real_blog()
        .write("Gemfile", &gemfile)
        .write("Gemfile.lock", &lock)
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write(
            &format!("{gem_root}/lib/oauthkit.rb"),
            r#"require "oauthkit/orm/active_record"
module Oauthkit
  def self.boot!; true; end
end
"#,
        )
        .write(
            &format!("{gem_root}/lib/oauthkit/orm/active_record.rb"),
            r#"module Oauthkit
  autoload :CustomUriValidator, "oauthkit/orm/active_record/custom_uri_validator"
  module Orm
    module ActiveRecord
      autoload :ApplicationMixin, "oauthkit/orm/active_record/application_mixin"
    end
  end
end
"#,
        )
        .write(
            &format!("{gem_root}/lib/oauthkit/orm/active_record/custom_uri_validator.rb"),
            r#"require "uri"
module Oauthkit
  class CustomUriValidator < ActiveModel::EachValidator
    def validate_each(record, attribute, value)
      record.errors.add(attribute, :invalid) unless value.to_s.start_with?("https://")
    end
  end
end
"#,
        )
        .write(
            &format!("{gem_root}/lib/oauthkit/orm/active_record/application_mixin.rb"),
            r#"module Oauthkit
  module Orm
    module ActiveRecord
      module ApplicationMixin
        extend ActiveSupport::Concern
        included do
          validates_with Oauthkit::CustomUriValidator, attributes: [:title]
        end
      end
    end
  end
end
"#,
        )
        .write(
            "config/initializers/oauthkit.rb",
            "Oauthkit.boot!\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  include Oauthkit::Orm::ActiveRecord::ApplicationMixin\n",
        )
        .run_ruby(
            r#"
bad = Article.new(title: "http://bad", body: "hello world body")
raise "expected invalid article" if bad.valid?
good = Article.new(title: "https://ok", body: "hello world body")
raise "expected valid article: #{good.errors.full_messages}" unless good.valid?
puts "source_gem_validator_ok"
"#,
        );
    assert!(
        run.emitted.join("app/models/oauthkit/custom_uri_validator.rb").exists(),
        "expected emitted source-gem validator file; oauthkit files: {:?}",
        std::fs::read_dir(run.emitted.join("app/models/oauthkit"))
            .ok()
            .map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
    run.assert_passes();
    assert!(run.stdout.contains("source_gem_validator_ok"), "{}", run.stdout);
}

#[test]
fn real_doorkeeper_redirect_uri_validator_emits_and_validates() {
    let out = Command::new("ruby")
        .args(["-e", "print Gem::Specification.find_by_name('doorkeeper').gem_dir"])
        .output();
    let Ok(out) = out else { return };
    if !out.status.success() {
        return;
    }
    let gem_dir = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).into_owned());
    let ver = gem_dir
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("doorkeeper-"))
        .unwrap_or("5.9.10")
        .to_string();

    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }

    let fixture = roundhouse::fixtures::real_blog();
    let lock = std::fs::read_to_string(fixture.join("Gemfile.lock"))
        .unwrap()
        .replacen(
            "\n    rack (",
            &format!("\n    doorkeeper ({ver})\n      railties (>= 7.0)\n    rack ("),
            1,
        )
        .replacen("DEPENDENCIES\n", "DEPENDENCIES\n  doorkeeper\n", 1);
    let gemfile = std::fs::read_to_string(fixture.join("Gemfile")).unwrap() + "gem \"doorkeeper\"\n";

    let mut overlay = emit_and_run::real_blog()
        .write("Gemfile", &gemfile)
        .write("Gemfile.lock", &lock)
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write(
            "config/initializers/doorkeeper.rb",
            "Doorkeeper.configure do\n  orm :active_record\nend\n",
        )
        .edit(
            "db/schema.rb",
            "  create_table \"articles\"",
            "  create_table \"oauth_applications\", force: :cascade do |t|\n    t.string \"name\", null: false\n    t.string \"uid\", null: false\n    t.string \"secret\", null: false\n    t.text \"redirect_uri\", null: false\n    t.string \"scopes\", default: \"\", null: false\n    t.boolean \"confidential\", default: true, null: false\n    t.datetime \"created_at\", null: false\n    t.datetime \"updated_at\", null: false\n  end\n\n  create_table \"oauth_access_grants\", force: :cascade do |t|\n    t.integer \"resource_owner_id\", null: false\n    t.integer \"application_id\", null: false\n    t.string \"token\", null: false\n    t.integer \"expires_in\", null: false\n    t.text \"redirect_uri\", null: false\n    t.string \"scopes\", default: \"\", null: false\n    t.datetime \"created_at\", null: false\n    t.datetime \"revoked_at\"\n  end\n\n  create_table \"oauth_access_tokens\", force: :cascade do |t|\n    t.integer \"resource_owner_id\"\n    t.integer \"application_id\"\n    t.string \"token\", null: false\n    t.string \"refresh_token\"\n    t.integer \"expires_in\"\n    t.string \"scopes\", default: \"\", null: false\n    t.datetime \"created_at\", null: false\n    t.datetime \"revoked_at\"\n  end\n\n  create_table \"articles\"",
        )
        .write(
            "app/models/oauth/application.rb",
            "class Oauth::Application < ApplicationRecord\n  include ::Doorkeeper::Orm::ActiveRecord::Mixins::Application\nend\n",
        );

    let mut files = Vec::new();
    walk(&gem_dir, &gem_dir.join("lib"), &mut files);
    for file in files {
        let Ok(text) = std::fs::read_to_string(gem_dir.join(&file)) else { continue };
        overlay = overlay.write(
            &format!("vendor/bundle/ruby/4.0.0/gems/doorkeeper-{ver}/{}", file.display()),
            &text,
        );
    }

    let (emitted, errors) = overlay.emit(BuildTarget::Ruby);
    let validator_file = emitted.join("app/models/doorkeeper/redirect_uri_validator.rb");
    assert!(
        validator_file.exists(),
        "Doorkeeper::RedirectUriValidator missing! doorkeeper files: {:?}\nerrors: {errors:#?}",
        std::fs::read_dir(emitted.join("app/models/doorkeeper"))
            .ok()
            .map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
    );
}

#[test]
fn plain_errors_optional_proc_dup_and_mixin_translation_and_eval_guards() {
    let vc_base = r#"module ViewComponent
  module Translatable
    def translate(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end
    def t(key = nil, **options)
      raise NotImplementedError, "roundhouse: component translations are not supported"
    end
  end

  class Base
    include ViewComponent::Translatable

    def self.__vc_compile; nil; end
    def self.registered_slots; @registered_slots ||= {}; end
    def self.registered_slots=(v); @registered_slots = v; end
    def self.__vc_provided_collection_parameter; nil; end
    def self.with_collection_parameter(_p); nil; end
    def self.identifier; @identifier; end
    def self.identifier=(v); @identifier = v; end
    def self.virtual_path; @virtual_path; end
    def self.virtual_path=(v); @virtual_path = v; end
    def self.config; @config ||= {}; end
  end
end
"#;

    // 1. `child.name.instance_eval` in `inherited` preserves conservative constructor handling.
    let (_, eval_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/eval_hook_base.rb",
            r#"class EvalHookBase
  def self.inherited(child)
    child.name.instance_eval do
      Object.const_get(self).define_singleton_method(:new) { |*a| [:hooked, *a] }
    end
    super
  end
end
class EvalHookChild < EvalHookBase
  def initialize(label:)
    @label = label
  end
end
class EvalHookCaller
  def self.make
    EvalHookChild.new(label: "x")
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        eval_errors.iter().any(|e| e.contains("constructor keyword arguments")),
        "expected child.name.instance_eval hook to refuse keyword constructor, got: {eval_errors:#?}"
    );

    // 2. `class String; def install_factory` on `child.name` stays conservative.
    let (_, string_helper_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/string_factory_hook.rb",
            r#"class String
  def install_factory
    Object.const_get(self).define_singleton_method(:new) { |*a| a }
  end
end
class StringHookBase
  def self.inherited(child)
    child.name.install_factory
    super
  end
end
class StringHookChild < StringHookBase
  def initialize(label:)
    @label = label
  end
end
class StringHookCaller
  def self.make
    StringHookChild.new(label: "x")
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        string_helper_errors.iter().any(|e| e.contains("constructor keyword arguments")),
        "expected String#install_factory on child.name to refuse keyword constructor, got: {string_helper_errors:#?}"
    );

    // 3. `t("missing", default: :shared_html)` stays unsupported (HTML-safe fallback key).
    let (_, html_default_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", "en:\n  shared_html: \"<b>hi</b>\"\n")
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/components/html_default_component.rb",
            "class HtmlDefaultComponent < ViewComponent::Base\n  def label\n    t(\"missing\", default: :shared_html)\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        html_default_errors.iter().any(|e| e.contains("component's translation")),
        "expected HTML-safe default: symbol to stay unsupported, got: {html_default_errors:#?}"
    );

    // 4. Optional-arg message proc (`->(record = nil)`), 1-arg non-lambda `proc { |record| ... }`,
    //    `errors.dup; copy.clear` detaching details, independent `ActiveModel::Errors.new(record)`,
    //    public `ActiveModel::Error.new(record, :title, :blank)`, and `extend` / `prepend`
    //    (including shadowed `Admin::LabelsMixin` vs global `LabelsMixin`) ViewComponent `t` overrides.
    let run = emit_and_run::real_blog()
        .write("config/locales/en.yml", "en:\n  shared:\n    saving: \"Saving...\"\n")
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/lib/labels_mixin.rb",
            "module LabelsMixin\n  def t(_key)\n    \"custom_from_mixin\"\n  end\nend\nmodule Admin\n  module LabelsMixin\n  end\nend\n",
        )
        .write(
            "app/components/prepended_component.rb",
            "class PrependedComponent < ViewComponent::Base\n  prepend LabelsMixin\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .write(
            "app/components/admin/shadow_prepended_component.rb",
            "class Admin::ShadowPrependedComponent < ViewComponent::Base\n  prepend LabelsMixin\n  def label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .write(
            "app/components/extended_component.rb",
            "class ExtendedComponent < ViewComponent::Base\n  extend LabelsMixin\n  def self.label\n    t(\"shared.saving\")\n  end\nend\n",
        )
        .write(
            "app/components/class_missing_key_component.rb",
            "class ClassMissingKeyComponent < ViewComponent::Base\n  def self.missing_label\n    t(\"shared.not_defined\")\n  end\nend\n",
        )
        .run_ruby(
            r##"
owner = Struct.new(:name).new("Ada")
errors = ActiveModel::Errors.new(owner)
errors.add(:name, "invalid", message: ->(record = nil) { "missing" })
raise "optional proc failed: #{errors[:name].inspect}" unless errors[:name] == ["missing"]
errors.add(:title, "invalid", message: proc { |record| "#{record.name} missing" })
raise "non-lambda 1-arg proc failed: #{errors[:title].inspect}" unless errors[:title] == ["Ada missing"]
copy = errors.dup
copy.clear
raise "dup leaked clear to original: #{errors[:name].inspect}" unless errors[:name] == ["missing"]

article = Article.new(title: "ok", body: "text")
article.errors.add(:title, "already broken")
independent = ActiveModel::Errors.new(article)
raise "independent errors leaked record errors: #{independent[:title].inspect}" unless independent.empty? && independent[:title] == []
independent.add(:body, "separate")
independent.clear
raise "clearing independent errors mutated record errors: #{article.errors[:title].inspect}" unless article.errors[:title] == ["already broken"]

err = ActiveModel::Error.new(article, :title, :blank)
raise "public Error base mismatch" unless err.base.equal?(article)
raise "public Error fields mismatch: #{[err.attribute, err.type, err.message, err.full_message].inspect}" unless err.attribute == :title && err.type == :blank && err.message == "can't be blank" && err.full_message == "Title can't be blank"

raise "prepend t bypassed: #{PrependedComponent.new.label.inspect}" unless PrependedComponent.new.label == "custom_from_mixin"
raise "shadowed prepend t bypassed: #{Admin::ShadowPrependedComponent.new.label.inspect}" unless Admin::ShadowPrependedComponent.new.label == "custom_from_mixin"
raise "extend t bypassed: #{ExtendedComponent.label.inspect}" unless ExtendedComponent.label == "custom_from_mixin"
raise "class-side missing key unexpected: #{ClassMissingKeyComponent.missing_label.inspect}" unless ClassMissingKeyComponent.missing_label.include?("shared.not_defined")
puts "round3_guards_ok"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("round3_guards_ok"), "{}", run.stdout);

    // 5. Intermediate chained calls (`child.name.split.install_factory`) stay conservative.
    let (_, chained_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/array_factory_hook.rb",
            r#"class Array
  def install_factory
    Object.const_get(first).define_singleton_method(:new) { |*a| a }
  end
end
class ChainHookBase
  def self.inherited(child)
    child.name.split.install_factory
    super
  end
end
class ChainHookChild < ChainHookBase
  def initialize(label:)
    @label = label
  end
end
class ChainHookCaller
  def self.make
    ChainHookChild.new(label: "x")
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        chained_errors.iter().any(|e| e.contains("constructor keyword arguments")),
        "expected child.name.split.install_factory to refuse keyword constructor, got: {chained_errors:#?}"
    );

    // 6. Indirect scalar class mutation (`String.send(:include, Factory)`) stays conservative.
    let (_, indirect_scalar_errors) = emit_and_run::real_blog()
        .write(
            "app/lib/indirect_scalar_hook.rb",
            r#"module ScalarFactoryMod
  def install_factory
    Object.const_get(self).define_singleton_method(:new) { |*a| a }
  end
end
class ScalarInstaller
  def self.install
    String.send(:include, ScalarFactoryMod)
  end
end
class IndirectScalarBase
  def self.inherited(child)
    child.name.install_factory
    super
  end
end
class IndirectScalarChild < IndirectScalarBase
  def initialize(label:)
    @label = label
  end
end
class IndirectScalarCaller
  def self.make
    IndirectScalarChild.new(label: "x")
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        indirect_scalar_errors.iter().any(|e| e.contains("constructor keyword arguments")),
        "expected String.send(:include, ...) to refuse keyword constructor, got: {indirect_scalar_errors:#?}"
    );

    // 7. Instance-side component `t("shared.not_defined")` without default/locale entry stays unsupported
    //    so ActionView's missing-translation span is not silently replaced with I18n's plain string.
    let (_, missing_instance_t_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", "en:\n  shared:\n    saving: \"Saving...\"\n")
        .write("app/lib/view_component/base.rb", vc_base)
        .write(
            "app/components/missing_key_component.rb",
            "class MissingKeyComponent < ViewComponent::Base\n  def label\n    t(\"shared.not_defined\")\n  end\nend\n",
        )
        .emit(BuildTarget::Ruby);
    assert!(
        missing_instance_t_errors.iter().any(|e| e.contains("component's translation")),
        "expected absent instance-side component translation key to stay unsupported, got: {missing_instance_t_errors:#?}"
    );

    // 8. On Spinel, `ActiveModel::Validations::PresenceValidator` (`validates_with` of
    //    computed attributes, subclassing, direct instantiation) and the same `validates_with` on a custom
    //    `EachValidator` without its own `validate` are reported as unsupported rather than silently passing.
    let (_, spinel_presence_direct) = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord",
            "class Article < ApplicationRecord\n  CHECKED = [:title]\n  validates_with ActiveModel::Validations::PresenceValidator, attributes: CHECKED",
        )
        .emit(BuildTarget::Spinel);
    assert!(
        spinel_presence_direct.iter().any(|e| e.contains("PresenceValidator")),
        "expected Spinel to report PresenceValidator validates_with as unsupported, got: {spinel_presence_direct:#?}"
    );

    let (_, spinel_presence_sub) = emit_and_run::real_blog()
        .write(
            "app/validators/filled_validator.rb",
            "class FilledValidator < ActiveModel::Validations::PresenceValidator\nend\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord",
            "class Article < ApplicationRecord\n  validates_with FilledValidator, attributes: [:title]",
        )
        .emit(BuildTarget::Spinel);
    assert!(
        spinel_presence_sub.iter().any(|e| e.contains("PresenceValidator") || e.contains("EachValidator")),
        "expected Spinel to report PresenceValidator subclass as unsupported, got: {spinel_presence_sub:#?}"
    );

    let (_, spinel_presence_block) = emit_and_run::real_blog()
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord",
            "class Article < ApplicationRecord\n  validate { ActiveModel::Validations::PresenceValidator.new(attributes: [:title]).validate(self) }",
        )
        .emit(BuildTarget::Spinel);
    assert!(
        spinel_presence_block.iter().any(|e| e.contains("PresenceValidator")),
        "expected Spinel to report direct PresenceValidator instantiation as unsupported, got: {spinel_presence_block:#?}"
    );

    let (_, spinel_custom_each) = emit_and_run::real_blog()
        .write(
            "app/validators/custom_each_validator.rb",
            "class CustomEachValidator < ActiveModel::EachValidator\n  def validate_each(record, attribute, value)\n    record.errors.add(attribute, :blank) if value.blank?\n  end\nend\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord",
            "class Article < ApplicationRecord\n  CHECKED = [:title]\n  validates_with CustomEachValidator, attributes: CHECKED",
        )
        .emit(BuildTarget::Spinel);
    assert!(
        spinel_custom_each.iter().any(|e| e.contains("EachValidator")),
        "expected Spinel to report validates_with on custom EachValidator without validate as unsupported, got: {spinel_custom_each:#?}"
    );
}
