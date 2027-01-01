//! `I18n.t(..., raise:)` and controller, mailer, and view `t(..., raise:)`:
//! a truthy literal `raise:` raises `I18n::MissingTranslationData` on a
//! missing key regardless of `config.i18n.raise_on_missing_translations`,
//! while `raise: false` and `raise: nil` defer to the environment's
//! exception policy. Expected values are Rails 8.1.4.1 / i18n 1.15.2's.

use super::emit_and_run;
use super::i18n_locales_app::locales_app;

const FOLDED_EN_YML: &str = "en:
  probe:
    greet: \"Hello\"
    hi: \"Hi %{name}\"
    tree:
      title: \"Tree title\"
      body: \"Tree body\"
    days:
      - \"Mon\"
      - \"Tue\"
";

const FOLDED_METHODS: &str = "  validates :title, presence: true

  def self.present_raise
    I18n.t(\"probe.greet\", raise: true)
  end

  def self.missing_raise_true
    I18n.t(\"probe.missing\", raise: true)
  end

  def self.missing_raise_int
    I18n.t(\"probe.missing\", raise: 1)
  end

  def self.missing_raise_zero
    I18n.t(\"probe.missing\", raise: 0)
  end

  def self.missing_raise_str
    I18n.t(\"probe.missing\", raise: \"no\")
  end

  def self.missing_raise_sym
    I18n.t(\"probe.missing\", raise: :yes)
  end

  def self.missing_raise_false
    I18n.t(\"probe.missing\", raise: false)
  end

  def self.missing_raise_nil
    I18n.t(\"probe.missing\", raise: nil)
  end

  def self.missing_dup_false
    I18n.t(\"probe.missing\", raise: true, raise: false)
  end

  def self.missing_dup_true
    I18n.t(\"probe.missing\", raise: false, raise: true)
  end

  def self.default_text_raise
    I18n.t(\"probe.missing\", default: \"FB\", raise: true)
  end

  def self.default_keys_raise
    I18n.t(\"probe.missing\", default: [:\"probe.a\", :\"probe.b\"], raise: true)
  end

  def self.prefix_dynamic_raise(k)
    I18n.t(\"probe.#{k}\", raise: true)
  end

  def self.split_key_raise(flag)
    I18n.t(flag ? \"probe.greet\" : \"probe.missing\", raise: true)
  end

  def self.present_tree_raise
    I18n.t(\"probe.tree\", raise: true)
  end

  def self.present_array_raise
    I18n.t(\"probe.days\", raise: true)
  end

  def self.present_tree_json_raise
    I18n.t(\"probe.tree\", raise: true).to_json
  end
";

fn folded_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/locales/en.yml", FOLDED_EN_YML)
        .edit("app/models/article.rb", "  validates :title, presence: true\n", FOLDED_METHODS)
}

const FOLDED_ASSERTIONS: &str = r##"expect = lambda { |what, got, want| raise "#{what}: #{got.inspect}" unless got == want }
expect_raises = lambda do |what, want_msg, &blk|
  begin
    blk.call
    raise "#{what}: expected I18n::MissingTranslationData"
  rescue I18n::MissingTranslationData => e
    expect.call(what, e.message, want_msg)
  end
end

expect.call("present", Article.present_raise, "Hello")
expect.call("default text", Article.default_text_raise, "FB")
expect.call("prefix dynamic hit", Article.prefix_dynamic_raise("greet"), "Hello")
expect.call("split key hit", Article.split_key_raise(true), "Hello")
expect.call("present tree", Article.present_tree_raise, { title: "Tree title", body: "Tree body" })
expect.call("present array", Article.present_array_raise, ["Mon", "Tue"])
expect.call("present tree json", Article.present_tree_json_raise, "{\"title\":\"Tree title\",\"body\":\"Tree body\"}")

expect.call("raise: false", Article.missing_raise_false, "Translation missing: en.probe.missing")
expect.call("raise: nil", Article.missing_raise_nil, "Translation missing: en.probe.missing")
expect.call("dup last-key-wins false", Article.missing_dup_false, "Translation missing: en.probe.missing")

expect_raises.call("raise: true", "Translation missing: en.probe.missing") { Article.missing_raise_true }
expect_raises.call("raise: 1", "Translation missing: en.probe.missing") { Article.missing_raise_int }
expect_raises.call("raise: 0", "Translation missing: en.probe.missing") { Article.missing_raise_zero }
expect_raises.call("raise: str", "Translation missing: en.probe.missing") { Article.missing_raise_str }
expect_raises.call("raise: sym", "Translation missing: en.probe.missing") { Article.missing_raise_sym }
expect_raises.call("dup last-key-wins true", "Translation missing: en.probe.missing") { Article.missing_dup_true }
expect_raises.call(
  "default keys",
  "Translation missing. Options considered were:\n- en.probe.missing\n- en.probe.a\n- en.probe.b"
) { Article.default_keys_raise }
expect_raises.call("prefix dynamic miss", "Translation missing: en.probe.nope") { Article.prefix_dynamic_raise("nope") }
expect_raises.call("split key miss", "Translation missing: en.probe.missing") { Article.split_key_raise(false) }

puts "folded raise passed"
"##;

const FOLDED_RAISING_POLICY_ASSERTIONS: &str = r##"expect_raises = lambda do |what, want_msg, &blk|
  begin
    blk.call
    raise "#{what}: expected I18n::MissingTranslationData"
  rescue I18n::MissingTranslationData => e
    raise "#{what}: #{e.message.inspect}" unless e.message == want_msg
  end
end

expect_raises.call("raise: false under raising policy", "Translation missing: en.probe.missing") { Article.missing_raise_false }
expect_raises.call("raise: nil under raising policy", "Translation missing: en.probe.missing") { Article.missing_raise_nil }
expect_raises.call("dup false under raising policy", "Translation missing: en.probe.missing") { Article.missing_dup_false }
puts "folded raising policy passed"
"##;

#[test]
fn folded_raise_option_matches_i18n_semantics() {
    folded_app().run_ruby(FOLDED_ASSERTIONS).assert_passes();
    folded_app()
        .edit(
            "config/environments/development.rb",
            "  # config.i18n.raise_on_missing_translations = true",
            "  config.i18n.raise_on_missing_translations = true",
        )
        .run_ruby_development(FOLDED_RAISING_POLICY_ASSERTIONS)
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn folded_raise_option_matches_i18n_semantics_on_spinel() {
    folded_app().run_spinel(FOLDED_ASSERTIONS).assert_passes();
}

fn table_site_app() -> emit_and_run::Overlay {
    locales_app()
        .edit("config/application.rb", "    config.i18n.fallbacks = [ :en ]\n", "")
        .edit(
            "app/models/article.rb",
            "  def self.lookups\n",
            "  def self.only_en_default\n    I18n.t(\"probe.only_en\")\n  end\n\n  def self.only_en_raise\n    I18n.t(\"probe.only_en\", raise: true)\n  end\n\n  def self.lookups\n",
        )
}

const TABLE_SITE_ASSERTIONS: &str = r##"expect = lambda { |what, got, want| raise "#{what}: #{got.inspect}" unless got == want }
expect.call("en default", Article.only_en_default, "English only")
expect.call("en raise", Article.only_en_raise, "English only")
expect.call("pl default", Article.in_locale(:pl) { Article.only_en_default }, "Translation missing: pl.probe.only_en")
begin
  Article.in_locale(:pl) { Article.only_en_raise }
  raise "expected pl raise"
rescue I18n::MissingTranslationData => e
  expect.call("pl raise", e.message, "Translation missing: pl.probe.only_en")
end
puts "table site raise passed"
"##;

#[test]
fn multi_locale_table_site_honors_raise_option_per_call() {
    table_site_app().run_ruby(TABLE_SITE_ASSERTIONS).assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn multi_locale_table_site_honors_raise_option_per_call_on_spinel() {
    table_site_app().run_spinel(TABLE_SITE_ASSERTIONS).assert_passes();
}

const RUNTIME_METHODS: &str = "  validates :title, presence: true

  def self.with_opts(opts)
    I18n.t(\"probe.missing\", **opts)
  end

  def self.dynamic_key_raise(key)
    I18n.t(key, raise: true)
  end

  def self.dynamic_key_raise_false(key)
    I18n.t(key, raise: false)
  end

  def self.dynamic_scope_raise(scope)
    I18n.t(:missing, scope: scope, raise: true)
  end
";

fn runtime_raise_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/locales/en.yml", FOLDED_EN_YML)
        .edit("app/models/article.rb", "  validates :title, presence: true\n", RUNTIME_METHODS)
}

const RUNTIME_ASSERTIONS: &str = r##"expect = lambda { |what, got, want| raise "#{what}: #{got.inspect}" unless got == want }
expect_raises = lambda do |what, want_msg, &blk|
  begin
    blk.call
    raise "#{what}: expected I18n::MissingTranslationData"
  rescue I18n::MissingTranslationData => e
    expect.call(what, e.message, want_msg)
  end
end

expect_raises.call("opts raise: true", "Translation missing: en.probe.missing") { Article.with_opts({ raise: true }) }
expect_raises.call("opts raise: 1", "Translation missing: en.probe.missing") { Article.with_opts({ raise: 1 }) }
expect.call("opts raise: false", Article.with_opts({ raise: false }), "Translation missing: en.probe.missing")
expect.call("opts raise: nil", Article.with_opts({ raise: nil }), "Translation missing: en.probe.missing")

expect.call("dynamic key hit", Article.dynamic_key_raise("probe.greet"), "Hello")
expect.call("dynamic key opaque hit", Article.dynamic_key_raise("probe.days"), ["Mon", "Tue"])
expect_raises.call("dynamic key miss", "Translation missing: en.probe.missing") { Article.dynamic_key_raise("probe.missing") }
expect.call("dynamic key raise: false", Article.dynamic_key_raise_false("probe.missing"), "Translation missing: en.probe.missing")

expect_raises.call("dynamic scope sym", "Translation missing: en.probe.missing") { Article.dynamic_scope_raise(:probe) }
expect_raises.call("dynamic scope array", "Translation missing: en.probe.missing") { Article.dynamic_scope_raise([:probe]) }

puts "runtime raise passed"
"##;

const RUNTIME_RAISING_POLICY_ASSERTIONS: &str = r##"expect_raises = lambda do |what, want_msg, &blk|
  begin
    blk.call
    raise "#{what}: expected I18n::MissingTranslationData"
  rescue I18n::MissingTranslationData => e
    raise "#{what}: #{e.message.inspect}" unless e.message == want_msg
  end
end

expect_raises.call("opts raise: false under raising policy", "Translation missing: en.probe.missing") { Article.with_opts({ raise: false }) }
expect_raises.call("opts raise: nil under raising policy", "Translation missing: en.probe.missing") { Article.with_opts({ raise: nil }) }
expect_raises.call("dynamic key raise: false under raising policy", "Translation missing: en.probe.missing") { Article.dynamic_key_raise_false("probe.missing") }
puts "runtime raising policy passed"
"##;

#[test]
fn runtime_path_honors_raise_option() {
    runtime_raise_app().run_ruby(RUNTIME_ASSERTIONS).assert_passes();
    runtime_raise_app()
        .edit(
            "config/environments/development.rb",
            "  # config.i18n.raise_on_missing_translations = true",
            "  config.i18n.raise_on_missing_translations = true",
        )
        .run_ruby_development(RUNTIME_RAISING_POLICY_ASSERTIONS)
        .assert_passes();
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn runtime_path_honors_raise_option_on_spinel() {
    runtime_raise_app().run_spinel(RUNTIME_ASSERTIONS).assert_passes();
}

fn controller_and_view_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/locales/en.yml", FOLDED_EN_YML)
        .edit(
            "app/controllers/articles_controller.rb",
            "    @articles = Article.includes(:comments).order(created_at: :desc)\n",
            "    @articles = Article.includes(:comments).order(created_at: :desc)
    mode = params[:mode].to_s
    @ctrl_text = if mode == \"ctrl_raise\"
      t(\"probe.missing\", raise: true)
    elsif mode == \"ctrl_lazy_raise\"
      t(\".missing\", raise: true)
    elsif mode == \"ctrl_false\"
      t(\"probe.missing\", raise: false)
    else
      t(\"probe.greet\", raise: true)
    end
",
        )
        .edit(
            "app/views/articles/index.html.erb",
            "<h1",
            "<p id=\"ctrl\"><%= @ctrl_text %></p><p id=\"view-present\"><%= t(\"probe.greet\", raise: true) %></p><p id=\"view-json\"><%= raw(t(\"probe.tree\", raise: true).to_json) %></p><% if params[:mode] == \"view_raise\" %><%= t(\"probe.missing\", raise: true) %><% end %><% if params[:key].present? %><p id=\"view-dyn\"><%= t(params[:key], raise: true) %></p><% end %>\n<h1",
        )
        .write(
            "test/controllers/i18n_raise_controller_test.rb",
            r##"require "test_helper"

class I18nRaiseControllerTest < ActionDispatch::IntegrationTest
  test "controller and view raise: true and false" do
    get articles_url
    assert_includes response.body, "<p id=\"ctrl\">Hello</p>"
    assert_includes response.body, "<p id=\"view-present\">Hello</p>"
    assert_includes response.body, "<p id=\"view-json\">{\"title\":\"Tree title\",\"body\":\"Tree body\"}</p>"

    get articles_url(key: "probe.greet")
    assert_includes response.body, "<p id=\"view-dyn\">Hello</p>"

    get articles_url(mode: "ctrl_false")
    assert_includes response.body, "<p id=\"ctrl\">Translation missing: en.probe.missing</p>"

    begin
      get articles_url(mode: "ctrl_raise")
      flunk "expected controller t(raise: true) to raise"
    rescue => e
      err = e.cause || e
      assert err.is_a?(I18n::MissingTranslationData), "got #{err.class}: #{err.message}"
      assert_equal "Translation missing: en.probe.missing", err.message
    end

    begin
      get articles_url(mode: "ctrl_lazy_raise")
      flunk "expected controller lazy t(.missing, raise: true) to raise"
    rescue => e
      err = e.cause || e
      assert err.is_a?(I18n::MissingTranslationData), "got #{err.class}: #{err.message}"
      assert_equal "Translation missing. Options considered were:\n- en.articles.index.missing\n- en.articles.missing", err.message
    end

    begin
      get articles_url(mode: "view_raise")
      flunk "expected view t(raise: true) to raise"
    rescue => e
      err = e.cause || e
      assert err.is_a?(I18n::MissingTranslationData), "got #{err.class}: #{err.message}"
      assert_equal "Translation missing: en.probe.missing", err.message
    end

    begin
      get articles_url(key: "probe.missing")
      flunk "expected view dynamic t(params[:key], raise: true) to raise"
    rescue => e
      err = e.cause || e
      assert err.is_a?(I18n::MissingTranslationData), "got #{err.class}: #{err.message}"
      assert_equal "Translation missing: en.probe.missing", err.message
    end
  end
end
"##,
        )
}

#[test]
fn controller_mailer_and_view_honor_raise_option() {
    controller_and_view_app()
        .run_test("test/controllers/i18n_raise_controller_test.rb")
        .assert_passes();

    controller_and_view_app()
        .edit(
            "config/environments/test.rb",
            "  # config.i18n.raise_on_missing_translations = true",
            "  config.i18n.raise_on_missing_translations = true",
        )
        .write(
            "test/controllers/i18n_raise_policy_controller_test.rb",
            r##"require "test_helper"

class I18nRaisePolicyControllerTest < ActionDispatch::IntegrationTest
  test "controller raise: false still raises under raising policy" do
    begin
      get articles_url(mode: "ctrl_false")
      flunk "expected controller t(raise: false) to raise under raising policy"
    rescue => e
      err = e.cause || e
      assert err.is_a?(I18n::MissingTranslationData), "got #{err.class}: #{err.message}"
      assert_equal "Translation missing: en.probe.missing", err.message
    end
  end
end
"##,
        )
        .run_test("test/controllers/i18n_raise_policy_controller_test.rb")
        .assert_passes();

    emit_and_run::real_blog()
        .write(
            "config/locales/en.yml",
            "en:\n  probe_mailer:\n    present:\n      subject: \"Notice subject\"\n",
        )
        .write(
            "app/mailers/probe_mailer.rb",
            "class ProbeMailer < ApplicationMailer\n  def present\n    mail(to: \"reader@example.com\", subject: t(\".subject\", raise: true))\n  end\n\n  def notice\n    mail(to: \"reader@example.com\", subject: t(\".missing\", raise: true))\n  end\nend\n",
        )
        .write("app/views/probe_mailer/present.text.erb", "Present\n")
        .write("app/views/probe_mailer/notice.text.erb", "Notice\n")
        .run_ruby(
            r##"m = ProbeMailer.present.deliver_now
raise m.subject.inspect unless m.subject == "Notice subject"
begin
  ProbeMailer.notice.deliver_now
  raise "expected mailer lazy t(.missing, raise: true) to raise"
rescue I18n::MissingTranslationData => e
  want = "Translation missing. Options considered were:\n- en.probe_mailer.notice.missing\n- en.probe_mailer.missing"
  raise e.message.inspect unless e.message == want
end
puts "mailer raise passed"
"##,
        )
        .assert_passes();
}

#[test]
fn unsupported_raise_shapes_stay_compile_time_errors() {
    let (_emitted, errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", FOLDED_EN_YML)
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  validates :title, presence: true

  def self.refuse_static(flag)
    I18n.t(\"probe.missing\", raise: flag)
  end

  def self.refuse_dynamic_key(var, flag)
    I18n.t(var, raise: flag)
  end

  def self.refuse_dynamic_scope(s, flag)
    I18n.t(\"probe.missing\", scope: s, raise: flag)
  end

  def self.refuse_tree(flag)
    I18n.t(\"probe.tree\", raise: flag)
  end

  def self.refuse_array
    I18n.t(\"probe.missing\", raise: [I18n::MissingTranslationData])
  end
",
        )
        .emit(roundhouse::project::BuildTarget::Ruby);
    let runtime_raise_errors: Vec<&String> = errors
        .iter()
        .filter(|e| e.contains("a `raise:` option computed at run time"))
        .collect();
    assert_eq!(runtime_raise_errors.len(), 5, "all 5 non-literal raise: sites must error:\n{errors:#?}");

    let (_emitted, view_errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", FOLDED_EN_YML)
        .write(
            "app/helpers/probe_helper.rb",
            "module ProbeHelper\n  def forward_view_raise_false(**)\n    t(\"probe.missing\", raise: false, **)\n  end\nend\n",
        )
        .edit(
            "app/views/articles/index.html.erb",
            "<h1",
            "<% flag = params[:f].present?; var = params[:k].to_s; s = params[:s].to_s; opts = { name: \"x\" } %>\
<%= t(\"probe.missing\", raise: false) %>\
<%= t(\"probe.missing\", raise: nil) %>\
<%= t(\"probe.missing\", raise: flag) %>\
<%= t(var, raise: false) %>\
<%= t(var, raise: nil) %>\
<%= t(\"probe.missing\", scope: s, raise: false) %>\
<%= t(\"probe.missing\", raise: false, **opts) %>\
<%= t(\"probe.missing\", **opts, raise: false) %>\
<%= forward_view_raise_false(name: \"x\") %>\n<h1",
        )
        .emit(roundhouse::project::BuildTarget::Ruby);
    let view_non_true: Vec<&String> = view_errors
        .iter()
        .filter(|e| e.contains("the `raise:` option in a view with a value other than `true`"))
        .collect();
    let view_dynamic: Vec<&String> = view_errors
        .iter()
        .filter(|e| e.contains("a `raise:` option computed at run time"))
        .collect();
    assert_eq!(view_non_true.len(), 8, "all 8 view non-true raise: sites must error:\n{view_errors:#?}");
    assert_eq!(view_dynamic.len(), 1, "view non-literal raise: must error:\n{view_errors:#?}");
}

#[test]
fn folded_raise_true_emits_cleanly_on_rust() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write("config/locales/en.yml", "en:\n  probe:\n    greet: \"Hello\"\n")
        .edit(
            "app/models/article.rb",
            "  validates :title, presence: true\n",
            "  validates :title, presence: true\n\n  def self.present_strict\n    I18n.t(\"probe.greet\", raise: true)\n  end\n\n  def self.missing_strict\n    I18n.t(\"probe.missing\", raise: true)\n  end\n",
        )
        .emit(roundhouse::project::BuildTarget::Rust);
    assert!(errors.is_empty(), "{errors:#?}");
    let article = std::fs::read_to_string(emitted.join("src/models/article.rs")).expect("emitted article.rs");
    assert!(article.contains("missing_translation"), "{article}");
    assert!(article.contains("true"), "{article}");
}
