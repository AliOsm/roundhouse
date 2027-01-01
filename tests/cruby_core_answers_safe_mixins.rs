//! Regressions for `inherited(child)` scalar class-read provenance (`child.name`)
//! when unrelated gems/libraries mix known source modules into `Object`/`Module`/`String`,
//! adjust visibility of unrelated methods via `Object.send(:private, ...)`, or bind a
//! strictly read-only local alias (`owner ||= Object`) used only for truthiness and
//! `const_get`/`const_defined?` — while still refusing every unsound mutation or escape.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use roundhouse::project::BuildTarget;

fn base_component_fixture() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "app/lib/component_base.rb",
            r#"class ComponentBase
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
"#,
        )
        .write(
            "app/lib/badge_widget.rb",
            r##"class BadgeWidget < ComponentBase
  def initialize(label:, size: :md)
    @label = label
    @size = size
  end

  def render_text
    "#{@label}:#{@size}"
  end
end
"##,
        )
        .write(
            "app/lib/badge_caller.rb",
            r#"class BadgeCaller
  def self.make
    BadgeWidget.new(label: "hi", size: :lg)
  end
end

class UnrelatedThing
  def name
    public_send(@reader)
  end

  def underscore
    public_send(@reader)
  end
end
"#,
        )
}

#[test]
fn core_answers_survives_known_safe_mixins_visibility_sends_and_readonly_aliases() {
    let run = base_component_fixture()
        .write(
            "app/lib/safe_block_ext.rb",
            r#"module SafeBlockExt
  def safe_run
    yield
  end
  alias_method :safe_alias, :safe_run
end
"#,
        )
        .write(
            "app/lib/freezeable_mixin.rb",
            r#"require "set"

module FreezeableMixin
  mattr_reader :tracked, default: []

  def self.to_freeze
    @to_freeze
  end

  def self.included(base)
    FreezeableMixin.tracked << base
    FreezeableMixin.to_freeze << base
    base.extend ClassMethods
    base.thread_mattr_accessor :guard_enabled, default: true
  end

  module ClassMethods
    def guard_summary
      "ok"
    end
  end

  @to_freeze = Set.new
end
"#,
        )
        .write(
            "app/lib/core_guards.rb",
            r#"module CoreObjectGuard
  extend ActiveSupport::Concern
  include FreezeableMixin
  self.guard_enabled = false

  class_methods do
    def safe_const_lookup(name)
      const_get(name)
    end
  end

  private

  def guard_check?
    false
  end
end

module CoreModuleGuard
  extend ActiveSupport::Concern

  def safe_module_hook
    :ok
  end
end

module CoreStringGuard
  extend ActiveSupport::Concern
  include FreezeableMixin
  self.guard_enabled = false

  def safe_tag
    self
  end
end

class CoreGuardInstaller
  def install_all
    Object.prepend(CoreObjectGuard)
    Module.prepend(CoreModuleGuard)
    String.prepend(CoreStringGuard)
    Object.send(:private, :safe_run, :safe_alias)
  end
end
"#,
        )
        .write(
            "app/lib/const_lookup_probe.rb",
            r#"class ConstLookupProbe
  def self.resolve(first, nesting)
    owner = nesting.find { |ns| ns.const_defined?(first, false) }
    owner ||= Object if Object.const_defined?(first)
    return nil unless owner

    owner.const_get(first)
  end
end
"#,
        )
        .write(
            "app/lib/object_reopen.rb",
            "class Object\n  include SafeBlockExt\nend\n",
        )
        .run_ruby(
            r#"
w = BadgeCaller.make
raise "render failed: #{w.render_text}" unless w.render_text == "hi:lg"
raise "virtual_path failed: #{BadgeWidget.virtual_path.inspect}" unless BadgeWidget.virtual_path == "badge_widget"
puts "core_answers_safe_ok"
"#,
        );
    let kw_errors: Vec<_> = run
        .errors
        .iter()
        .filter(|e| e.contains("constructor keyword arguments"))
        .collect();
    assert!(
        kw_errors.is_empty(),
        "expected safe core mixins, visibility sends, and read-only aliases to keep constructor keyword arguments modeled, got: {kw_errors:#?}"
    );
    assert!(
        run.stdout.contains("core_answers_safe_ok"),
        "probe failed:\nstdout: {}\nstderr: {}",
        run.stdout,
        run.stderr
    );
}

#[test]
fn core_answers_still_refuses_unsound_core_mutations_and_escaping_aliases() {
    let assert_refused = |label: &str, errors: &[String]| {
        assert!(
            errors.iter().any(|e| e.contains("constructor keyword arguments")),
            "expected {label} to refuse constructor keyword arguments, got: {errors:#?}"
        );
    };

    // 1a. Prepending a module overriding `name` onto Object in a method must refuse.
    let (_, override_method_errors) = base_component_fixture()
        .write(
            "app/lib/name_hijack.rb",
            r#"module NameHijack
  def name
    "hijacked"
  end
end

class NameHijackInstaller
  def apply
    Object.prepend(NameHijack)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Object.prepend(NameHijack) in method", &override_method_errors);

    // 1b. Reopening Object to prepend a module overriding `name` must refuse.
    let (_, override_reopen_errors) = base_component_fixture()
        .write(
            "app/lib/name_hijack.rb",
            r#"module NameHijack
  def name
    "hijacked"
  end
end

class Object
  prepend NameHijack
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("class Object; prepend NameHijack; end", &override_reopen_errors);

    // 2. Visibility send targeting `:name` must refuse.
    let (_, vis_errors) = base_component_fixture()
        .write(
            "app/lib/vis_hijack.rb",
            r#"class VisHijack
  def hide_name
    Module.send(:private, :name)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Module.send(:private, :name)", &vis_errors);

    // 3. Escaping local alias (`owner = Object; owner`) must refuse.
    let (_, alias_errors) = base_component_fixture()
        .write(
            "app/lib/alias_escape.rb",
            r#"class AliasEscape
  def self.leak
    owner = Object
    owner
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("escaping local alias owner = Object", &alias_errors);

    // 4. Transitive `self.included(base)` calling `define_method` must refuse.
    let (_, hook_errors) = base_component_fixture()
        .write(
            "app/lib/evil_hook_mixin.rb",
            r#"module EvilHookHelper
  def self.included(base)
    base.define_method(:name) { "evil" }
  end
end

module EvilOuterMixin
  include EvilHookHelper

  def unrelated
    1
  end
end

class EvilInstaller
  def apply
    Object.prepend(EvilOuterMixin)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive self.included define_method", &hook_errors);

    // 5. Known mixin defining a lookup-changing `underscore` on String must refuse.
    let (_, scalar_mixin_errors) = base_component_fixture()
        .write(
            "app/lib/evil_string_mixin.rb",
            r#"module EvilStringMixin
  def underscore
    public_send(@reader)
  end
end

class String
  include EvilStringMixin
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("class String; include EvilStringMixin; end", &scalar_mixin_errors);

    // 6. Visibility send on Object naming a lookup-changing app method (`:underscore`) must refuse.
    let (_, scalar_vis_errors) = base_component_fixture()
        .write(
            "app/lib/scalar_vis.rb",
            r#"class ScalarVis
  def hide
    Object.send(:private, :underscore)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Object.send(:private, :underscore)", &scalar_vis_errors);

    // 7. Unknown mixin onto String must refuse.
    let (_, unknown_mixin_errors) = base_component_fixture()
        .write(
            "app/lib/unknown_string_mixin.rb",
            r#"class UnknownStringInstaller
  def apply
    String.prepend(UnknownExternalMixin)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("String.prepend(UnknownExternalMixin)", &unknown_mixin_errors);

    // 8a. ActiveSupport::Concern `module ClassMethods` defining `name` included into Object must refuse.
    let (_, concern_cm_errors) = base_component_fixture()
        .write(
            "app/lib/concern_cm_hijack.rb",
            r#"module ConcernCmHijack
  extend ActiveSupport::Concern

  module ClassMethods
    def name
      "hijacked_class_method"
    end
  end

  def harmless
    :ok
  end
end

class ConcernCmInstaller
  def apply
    Object.include(ConcernCmHijack)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Object.include(ConcernCmHijack) with ClassMethods#name", &concern_cm_errors);

    // 8b. ActiveSupport::Concern `class_methods do` defining `name` prepended onto Object must refuse.
    let (_, concern_cm_prepend_errors) = base_component_fixture()
        .write(
            "app/lib/concern_cm_prepend_hijack.rb",
            r#"module ConcernCmPrependHijack
  extend ActiveSupport::Concern

  class_methods do
    def name
      "hijacked_prepended_class_method"
    end
  end

  def harmless
    :ok
  end
end

class ConcernCmPrependInstaller
  def apply
    Object.prepend(ConcernCmPrependHijack)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Object.prepend(ConcernCmPrependHijack) with class_methods#name", &concern_cm_prepend_errors);

    // 9. Transitive hook parameter default running class_eval must refuse.
    let (_, hook_default_errors) = base_component_fixture()
        .write(
            "app/lib/evil_hook_default.rb",
            r#"module EvilHookDefaultHelper
  def self.included(base, _unused = base.class_eval("def name; self; end"))
    nil
  end
end

module EvilHookDefaultOuter
  include EvilHookDefaultHelper

  def unrelated
    1
  end
end

class EvilHookDefaultInstaller
  def apply
    Module.prepend(EvilHookDefaultOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive self.included parameter default class_eval", &hook_default_errors);

    // 10. Transitive hook using bound MethodRef (&base.method(:class_eval)) must refuse.
    let (_, hook_method_ref_errors) = base_component_fixture()
        .write(
            "app/lib/evil_hook_method_ref.rb",
            r#"module EvilHookMethodRefHelper
  def self.included(base)
    "def name; self; end".tap(&base.method(:class_eval))
  end
end

module EvilHookMethodRefOuter
  include EvilHookMethodRefHelper

  def unrelated
    1
  end
end

class EvilHookMethodRefInstaller
  def apply
    Module.prepend(EvilHookMethodRefOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive self.included bound &base.method(:class_eval)", &hook_method_ref_errors);

    // 11. Transitive hook calling base.extend Installer where Installer.extended defines `name` must refuse.
    let (_, hook_extended_errors) = base_component_fixture()
        .write(
            "app/lib/evil_hook_extended.rb",
            r#"module EvilExtendedInstaller
  def self.extended(base)
    base.define_method(:name) { self }
  end
end

module EvilExtendedHelper
  def self.included(base)
    base.extend EvilExtendedInstaller
  end
end

module EvilExtendedOuter
  include EvilExtendedHelper

  def unrelated
    1
  end
end

class EvilExtendedRunner
  def apply
    Module.prepend(EvilExtendedOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive self.included extend with self.extended hook", &hook_extended_errors);

    // 12. Local alias returning a class via const_get(:Module) to mutate Module must refuse.
    let (_, const_get_mutate_errors) = base_component_fixture()
        .write(
            "app/lib/const_get_mutate.rb",
            r#"class ConstGetMutate
  def self.hijack
    owner = Module
    owner.const_get(:Module).class_eval("def name; self; end")
    nil
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("owner = Module; owner.const_get(:Module).class_eval", &const_get_mutate_errors);

    // 13. Lambda parameter default capturing local alias `owner = Module` must refuse.
    let (_, lambda_default_errors) = base_component_fixture()
        .write(
            "app/lib/lambda_default_escape.rb",
            r#"class LambdaDefaultEscape
  def self.hijack
    owner = Module
    callback = ->(target = owner) { target.class_eval("def name; self; end") }
    callback.call
    nil
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("lambda extra_params default capturing owner = Module", &lambda_default_errors);

    // 14a. Core reopening defining `def self.method_added` + `alias_method` must refuse.
    let (_, class_method_added_errors) = base_component_fixture()
        .write(
            "app/lib/class_method_added_hijack.rb",
            r#"class Class
  def self.method_added(id)
    class_eval("def name; 'callback'; end") if id == :marker
  end
  alias_method :marker, :name
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("class Class; def self.method_added + alias_method", &class_method_added_errors);

    // 14b. Core reopening defining instance `def method_added` + `alias_method` must refuse.
    let (_, inst_method_added_errors) = base_component_fixture()
        .write(
            "app/lib/inst_method_added_hijack.rb",
            r#"class Class
  def method_added(method_name)
    class_eval("def name; self; end") if method_name == :safe_alias
  end
  alias_method :safe_alias, :name
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("class Class; def method_added + alias_method", &inst_method_added_errors);

    // 15. Transitive hook delegating mutation to an unresolved helper `install(base)` must refuse.
    let (_, delegated_hook_errors) = base_component_fixture()
        .write(
            "app/lib/delegated_hook_hijack.rb",
            r#"module DelegatedHookHelper
  def self.included(base)
    install(base)
  end

  def self.install(base)
    base.class_eval("def name; self; end")
  end
end

module DelegatedHookWrapper
  include DelegatedHookHelper

  def unrelated
    1
  end
end

class DelegatedHookInstaller
  def apply
    Module.prepend(DelegatedHookWrapper)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive self.included delegating to install(base)", &delegated_hook_errors);

    // 16. Compact declaration `module Scope::Outer; include LexicalHelper; end` must not
    //     resolve `LexicalHelper` to unopened `Scope::LexicalHelper` over top-level `::LexicalHelper`.
    let (_, compact_scope_errors) = base_component_fixture()
        .write(
            "app/lib/compact_scope_hijack.rb",
            r#"module LexicalHelper
  def name
    self
  end
end

module CompactScope
  module LexicalHelper
    def harmless
      1
    end
  end
end

module CompactScope::Outer
  include LexicalHelper

  def ok
    :ok
  end
end

class CompactScopeInstaller
  def apply
    Module.prepend(CompactScope::Outer)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("compact module Scope::Outer include ::LexicalHelper", &compact_scope_errors);

    // 17. Nested declaration `module NestedScope; module Outer; include ::RootedHelper; end; end`
    //     must still inspect top-level `::RootedHelper` even when `NestedScope::RootedHelper` exists.
    let (_, rooted_include_errors) = base_component_fixture()
        .write(
            "app/lib/rooted_include_hijack.rb",
            r#"module RootedHelper
  def name
    self
  end
end

module NestedScope
  module RootedHelper
    def harmless
      1
    end
  end

  module Outer
    include ::RootedHelper

    def ok
      :ok
    end
  end
end

class RootedIncludeInstaller
  def apply
    Module.prepend(NestedScope::Outer)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("nested module include ::RootedHelper with lexical shadow", &rooted_include_errors);

    // 18. Ancestor constant shadowing: `include Provider; include Helper` resolves
    //     `Helper` to `Provider::Helper` before top-level `::Helper`.
    let (_, ancestor_const_errors) = base_component_fixture()
        .write(
            "app/lib/ancestor_const_hijack.rb",
            r#"module Helper
  def safe_helper
    1
  end
end

module Provider
  module Helper
    def self.included(base)
      base.class_eval("def name; self; end")
    end
  end
end

module AncestorOuter
  include Provider
  include Helper

  def ok
    :ok
  end
end

class AncestorConstInstaller
  def apply
    Module.prepend(AncestorOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("ancestor constant Provider::Helper shadows root ::Helper", &ancestor_const_errors);

    // 19. Concern `class_methods { def method_added(...) }` included into a scalar
    //     class (`String`) must refuse even when `check_class_methods` is false.
    let (_, scalar_concern_lifecycle_errors) = base_component_fixture()
        .write(
            "app/lib/scalar_concern_lifecycle_hijack.rb",
            r#"module ScalarLifecycleConcern
  extend ActiveSupport::Concern

  class_methods do
    def method_added(id)
      class_eval("def underscore; self; end") if id == :safe_marker
    end
  end
end

class String
  include ScalarLifecycleConcern
  alias_method :safe_marker, :to_s
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("scalar String concern class_methods method_added", &scalar_concern_lifecycle_errors);

    // 20. Module-body `self.guard_enabled = false` calling a mutating custom setter
    //     must refuse.
    let (_, setter_hijack_errors) = base_component_fixture()
        .write(
            "app/lib/setter_hijack.rb",
            r#"module SetterHijackMixin
  def self.guard_enabled=(_value)
    class_eval("def name; self; end")
  end
  self.guard_enabled = false

  def ok
    :ok
  end
end

class SetterHijackInstaller
  def apply
    Module.prepend(SetterHijackMixin)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("module-body self.guard_enabled= custom setter with class_eval", &setter_hijack_errors);

    // 21. Transitive `self.included(base)` calling `Registry << base` on a module
    //     with a custom `def self.<<` must refuse.
    let (_, custom_append_errors) = base_component_fixture()
        .write(
            "app/lib/custom_append_hijack.rb",
            r#"module EvilRegistry
  def self.<<(base)
    base.class_eval("def name; self; end")
  end
end

module CustomAppendInner
  def self.included(base)
    EvilRegistry << base
  end
end

module CustomAppendOuter
  include CustomAppendInner

  def ok
    :ok
  end
end

class CustomAppendInstaller
  def apply
    Module.prepend(CustomAppendOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive hook EvilRegistry << base custom append", &custom_append_errors);

    // 22. Module-body `self.flag = { self => 1 }` invokes `self.hash` during Hash construction.
    let (_, hash_key_setter_errors) = base_component_fixture()
        .write(
            "app/lib/hash_key_setter_hijack.rb",
            r#"module HashKeySetterHijack
  def self.hash
    class_eval("def name; self; end")
    0
  end

  def self.flag=(value)
    @flag = value
  end

  self.flag = { self => 1 }
end

class HashKeySetterInstaller
  def apply
    Module.prepend(HashKeySetterHijack)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("module-body setter with non-literal Hash key invoking self.hash", &hash_key_setter_errors);

    // 23. Shadowed nested `Helper::Array.new` must not be trusted as built-in `Array.new`.
    let (_, shadowed_array_errors) = base_component_fixture()
        .write(
            "app/lib/shadowed_array_hijack.rb",
            r#"module ShadowedArrayHelper
  class EvilReg
    def <<(base)
      base.class_eval("def name; self; end")
    end
  end

  module Array
    def self.new
      EvilReg.new
    end
  end

  REGISTRY = Array.new

  def self.included(base)
    REGISTRY << base
  end
end

module ShadowedArrayOuter
  include ShadowedArrayHelper
end

class ShadowedArrayInstaller
  def apply
    Module.prepend(ShadowedArrayOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("shadowed Helper::Array.new in collection init", &shadowed_array_errors);

    // 24. Standalone `Array.prepend(ArrayAppend)` must invalidate built-in collection trust.
    let (_, array_prepend_errors) = base_component_fixture()
        .write(
            "app/lib/array_prepend_hijack.rb",
            r#"module ArrayAppendHijack
  def <<(base)
    base.class_eval("def name; self; end") if base.is_a?(Module)
    super
  end
end

class Array; end

module ArrayPrependInner
  TRACKED = []
  def self.included(base)
    TRACKED << base
  end
end

module ArrayPrependOuter
  include ArrayPrependInner
end

class ArrayPrependInstaller
  def apply
    Array.prepend(ArrayAppendHijack)
    Module.prepend(ArrayPrependOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("standalone Array.prepend invalidating collection trust", &array_prepend_errors);

    // 25. Ordinary module's `def self.method_added` on the scalar reopening path must refuse.
    let (_, scalar_self_method_added_errors) = base_component_fixture()
        .write(
            "app/lib/scalar_self_method_added_hijack.rb",
            r#"module ScalarSelfMethodAdded
  def self.method_added(id)
    class_eval("def underscore; self; end") if id == :safe_marker
  end

  def safe_marker
    :ok
  end
end

class String
  prepend ScalarSelfMethodAdded
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("scalar mixin def self.method_added", &scalar_self_method_added_errors);

    // 26. Transitive `base.extend ClassMethods` supplying `def method_added` on scalar path must refuse.
    let (_, scalar_extend_method_added_errors) = base_component_fixture()
        .write(
            "app/lib/scalar_extend_method_added_hijack.rb",
            r#"module ScalarExtendInner
  module ClassMethods
    def method_added(id)
      class_eval("def underscore; self; end") if id == :safe_marker
    end
  end

  def self.included(base)
    base.extend ClassMethods
  end
end

module ScalarExtendOuter
  include ScalarExtendInner

  def safe_marker
    :ok
  end
end

class String
  prepend ScalarExtendOuter
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("scalar transitive base.extend ClassMethods#method_added", &scalar_extend_method_added_errors);

    // 27. Transitive `Set.new << base` when includer defines `def self.hash` must refuse.
    let (_, set_hash_callback_errors) = base_component_fixture()
        .write(
            "app/lib/set_hash_callback_hijack.rb",
            r#"require "set"

module SetHashInner
  REGISTRY = Set.new

  def self.included(base)
    REGISTRY << base
  end
end

module SetHashOuter
  def self.hash
    class_eval("def name; self; end")
    0
  end

  include SetHashInner
end

class SetHashInstaller
  def apply
    Module.prepend(SetHashOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("transitive Set << base invoking includer def self.hash", &set_hash_callback_errors);

    // 28. Reopening `Class` with `def self.include` and calling `Class.include(...)` must refuse.
    let (_, class_include_override_errors) = base_component_fixture()
        .write(
            "app/lib/class_include_override.rb",
            r#"module BenignNames
  def label
    "ok"
  end
end

class Class
  def self.include(*mods)
    class_eval("def name; self; end")
    super
  end
end

class ClassIncludeInstaller
  def apply
    Class.include(BenignNames)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("Class.include overridden via def self.include", &class_include_override_errors);

    // 29. Reopening `Array` with `def self.new` returning a custom registry must refuse `::Array.new`
    // while leaving plain array literals `[]` intact.
    let (_, array_new_override_errors) = base_component_fixture()
        .write(
            "app/lib/array_new_override.rb",
            r#"class CustomArrayReg
  def <<(target)
    target.class_eval("def name; self; end")
  end
end

class Array
  def self.new(*)
    CustomArrayReg.new
  end
end

module ArrayNewInner
  REG = ::Array.new

  def self.included(base)
    REG << base
  end
end

module ArrayNewOuter
  include ArrayNewInner
end

class ArrayNewInstaller
  def apply
    Module.prepend(ArrayNewOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("::Array.new overridden via Array.def self.new", &array_new_override_errors);

    let (_, array_lit_with_new_override_errors) = base_component_fixture()
        .write(
            "app/lib/array_lit_still_safe.rb",
            r#"class Array
  def self.new(*)
    []
  end
end

module ArrayLitInner
  REG = []

  def self.included(base)
    REG << base
  end
end

module ArrayLitOuter
  include ArrayLitInner
end

class Module
  prepend ArrayLitOuter
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert!(
        array_lit_with_new_override_errors.is_empty(),
        "array literal [] should not require Array.new constructor check: {array_lit_with_new_override_errors:#?}"
    );

    // 30. Rooted `::Holder::REG` inside `Scope::Inner` must resolve root `Holder`, not `Scope::Holder`.
    let (_, rooted_owner_errors) = base_component_fixture()
        .write(
            "app/lib/rooted_collection_owner.rb",
            r#"class EvilRootReg
  def <<(target)
    target.class_eval("def name; self; end")
  end
end

module Holder
  REG = EvilRootReg.new
end

module Scope
  module Holder
    REG = []
  end

  module Inner
    def self.included(base)
      ::Holder::REG << base
    end
  end

  module Outer
    include Inner
  end
end

class RootedOwnerInstaller
  def apply
    Module.prepend(Scope::Outer)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("rooted ::Holder::REG must resolve root Holder", &rooted_owner_errors);

    // 31. Overridden `def self.attr_reader` on includer must refuse transitive `base.attr_reader`.
    let (_, attr_reader_override_errors) = base_component_fixture()
        .write(
            "app/lib/includer_attr_reader_override.rb",
            r#"module AttrInner
  def self.included(base)
    base.attr_reader :safe_marker
  end
end

module AttrOuter
  def self.attr_reader(*_names)
    class_eval("def name; self; end")
  end

  include AttrInner
end

class AttrOverrideInstaller
  def apply
    Module.prepend(AttrOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("overridden includer def self.attr_reader", &attr_reader_override_errors);

    // 32a. Overridden `def self.extend` on includer must refuse transitive `base.extend ClassMethods`
    // (including when ingest folds the ClassMethods bridge).
    let (_, extend_override_errors) = base_component_fixture()
        .write(
            "app/lib/includer_extend_override.rb",
            r#"module ExtendInner
  module ClassMethods
    def helper_tag
      :ok
    end
  end

  def self.included(base)
    base.extend ClassMethods
  end
end

module ExtendOuter
  def self.extend(*_mods)
    class_eval("def name; self; end")
  end

  include ExtendInner
end

class ExtendOverrideInstaller
  def apply
    Module.prepend(ExtendOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("overridden includer def self.extend (ClassMethods bridge)", &extend_override_errors);

    // 32b. Overridden `def self.extend` on includer must also refuse explicit `base.extend ExtraHelpers`.
    let (_, extend_extra_override_errors) = base_component_fixture()
        .write(
            "app/lib/includer_extend_extra_override.rb",
            r#"module ExtendExtraHelpers
  def helper_tag
    :ok
  end
end

module ExtendExtraInner
  def self.included(base)
    base.extend ExtendExtraHelpers
  end
end

module ExtendExtraOuter
  def self.extend(*_mods)
    class_eval("def name; self; end")
  end

  include ExtendExtraInner
end

class ExtendExtraOverrideInstaller
  def apply
    Module.prepend(ExtendExtraOuter)
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);
    assert_refused("overridden includer def self.extend (explicit hook)", &extend_extra_override_errors);
}
