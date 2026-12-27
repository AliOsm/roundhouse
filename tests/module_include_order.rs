//! Which of two modules' methods a plain class or a model answers with, and where a hook's def stands (#2278).
//!
//! The answers are CRuby 4.0.9's with ActiveSupport 8.1.4, for the same modules and classes. Controllers are in
//! `concern_include_order`.

#[path = "support/emit_and_run.rs"]
#[allow(dead_code)]
mod emit_and_run;

use roundhouse::project::BuildTarget;

fn label(text: &str) -> String {
    format!("  def label\n    \"{text}\"\n  end\n")
}

fn hook(body: &str) -> String {
    format!("  extend ActiveSupport::Concern\n\n  included do\n{body}  end\n")
}

/// (module, its body)
fn modules() -> Vec<(&'static str, String)> {
    let concern = |body: &str| format!("  extend ActiveSupport::Concern\n\n{body}");
    let hook_label = |text: &str| hook(&format!("    def label\n      \"{text}\"\n    end\n"));
    let calls_super = "    def label\n      \"super:\" + super\n    end\n";
    vec![
        ("OrdA", label("a")),
        ("OrdB", label("b")),
        ("OrdC", label("c")),
        ("ConA", concern(&label("con a"))),
        ("ConB", concern(&label("con b"))),
        ("HookH", hook_label("h")),
        ("HookI", hook_label("i")),
        ("HookRe", hook_label("re")),
        ("HookReTwo", hook_label("re two")),
        ("SelfHook", hook_label("self").replace("  included do", "  self.included do")),
        ("HookReader", hook("    attr_reader :label\n")),
        ("HookSuper", hook(calls_super)),
        ("ReaderSuper", hook(&format!("    attr_reader :label\n{calls_super}"))),
        ("IncludesB", hook("    include OrdB\n")),
        ("IncludesAb", hook("    include OrdA, OrdB\n")),
        ("IncludesReTwo", hook("    include HookReTwo\n")),
        ("Bundle", concern("  include HookH\n")),
        ("BothCon", concern("  include ConA, ConB\n")),
        ("WrapArgs", "  include OrdA, OrdB\n".to_string()),
        ("WrapHook", "  include Bundle\n  include ConA\n".to_string()),
        ("SuperPlain", "  def label\n    \"plain:\" + super\n  end\n".to_string()),
    ]
}

/// (its name, the body of the class, Ruby's `label`)
const CASES: &[(&str, &str, &str)] = &[
    // [K, OrdA, OrdB]
    ("ArgsTwo", "  include OrdA, OrdB\n", "a"),
    // [K, WrapArgs, OrdA, OrdB]
    ("ArgsInModule", "  include WrapArgs\n", "a"),
    // [K, BothCon, ConA, ConB]
    ("ArgsInConcern", "  include BothCon\n", "con a"),
    // [K, OrdA, OrdB, IncludesAb]
    ("ArgsInHook", "  include IncludesAb\n", "a"),
    // [K, OrdC, OrdB, IncludesB]: the hook runs ahead of the arguments left of its module
    ("HookLast", "  include OrdB, OrdC, IncludesB\n", "c"),
    ("HookRight", "  include OrdC, IncludesB\n", "c"),
    ("HookThen", "  include IncludesB\n  include OrdC\n", "c"),
    ("HookThenAgain", "  include IncludesB\n  include OrdC\n  include OrdB\n", "c"),
];

/// `self.included do` is `included do`: its def is the model's own, ahead of a later concern's.
#[test]
fn a_model_runs_a_self_included_block() {
    let concern = |name: &str, body: &str| format!("module {name}\n  extend ActiveSupport::Concern\n\n{body}end\n");
    emit_and_run::real_blog()
        .write("app/models/concerns/self_hook.rb", &concern("SelfHook", "  self.included do\n    def label\n      \"self\"\n    end\n  end\n"))
        .write("app/models/concerns/con_a.rb", &concern("ConA", &label("con a")))
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < ApplicationRecord\n  include SelfHook\n  include ConA\n")
        .run_ruby("raise Article.new.label unless Article.new.label == \"self\"\n")
        .assert_passes();
}

fn snake(name: &str) -> String {
    name.char_indices().map(|(i, c)| if i > 0 && c.is_uppercase() { format!("_{}", c.to_lowercase()) } else { c.to_lowercase().to_string() }).collect()
}

fn with_modules() -> emit_and_run::Overlay {
    let mut app = emit_and_run::real_blog();
    for (name, body) in modules() {
        let reopened = if name.starts_with("HookRe") && name != "HookReader" { format!("\nmodule {name}\n{}end\n", label("ordinary")) } else { String::new() };
        app = app.write(&format!("app/models/concerns/{}.rb", snake(name)), &format!("module {name}\n{body}end\n{reopened}"));
    }
    app
}

fn asserts(rows: impl Iterator<Item = (String, String)>) -> String {
    let checks: String = rows.map(|(class, want)| format!("got = {class}.new.label\nwrong << [{class:?}, got, {want:?}] unless got == {want:?}\n")).collect();
    format!("wrong = []\n{checks}raise wrong.inspect unless wrong.empty?\n")
}

#[test]
fn a_plain_class_answers_with_the_method_ruby_finds() {
    let mut app = with_modules();
    for (name, body, _) in CASES {
        app = app.write(&format!("app/models/{}.rb", snake(name)), &format!("class {name}\n{body}end\n"));
    }
    let rows = CASES.iter().map(|(name, _, want)| (name, want));
    app.run_ruby(&asserts(rows.map(|(name, want)| (name.to_string(), want.to_string())))).assert_passes();
}

fn models() -> emit_and_run::Overlay {
    let mut app = with_modules();
    let mut tables = String::new();
    for (name, body, _) in CASES {
        app = app.write(&format!("app/models/{}_row.rb", snake(name)), &format!("class {name}Row < ApplicationRecord\n{body}end\n"));
        tables.push_str(&format!("  create_table \"{}_rows\", force: :cascade do |t|\n    t.string \"title\"\n  end\n\n", snake(name)));
    }
    app.edit("db/schema.rb", "  create_table \"articles\"", &format!("{tables}  create_table \"articles\""))
}

#[test]
fn a_model_answers_with_the_method_ruby_finds() {
    models().run_ruby(&asserts(CASES.iter().map(|(name, _, want)| (format!("{name}Row"), want.to_string())))).assert_passes();
}

/// A strict target's model has the method written on it.
#[test]
fn a_strict_models_copy_is_the_method_ruby_finds() {
    let signatures: String = modules().iter().map(|(name, _)| format!("module {name}\n  def label: () -> String\nend\n")).collect();
    let (emitted, errors) = models().write("sig/app/models/order.rbs", &signatures).emit(BuildTarget::Python);
    assert!(errors.is_empty(), "{errors:#?}");
    let source = std::fs::read_to_string(emitted.join("app/v2/models.py")).expect("the emitted models");
    for (name, _, want) in CASES.iter() {
        let class = source.split(&format!("class {name}Row(")).nth(1).unwrap_or_else(|| panic!("no {name}Row"));
        let class = class.split("\nclass ").next().unwrap_or_default();
        let answer = class.split("def label(self)").nth(1).and_then(|m| m.split('"').nth(1));
        assert_eq!(answer, Some(*want), "{name}: {class}");
    }
}
