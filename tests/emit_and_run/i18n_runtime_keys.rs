use super::i18n_runtime_keys_app::app;

const CRUBY_SCRIPT: &str = r##"got = Article.lookup_with("probe.greetings", "Ada")
raise "greetings #{got.inspect}" unless got == ["Hi Ada", "Bye", "Lit %{not-a-key}", "Pad    Ada!"]
raw = Article.lookup_raw("probe.greetings", "Ada")
raise "raw #{raw.inspect}" unless raw == ["Hi %{name}", "Bye", "Lit %{not-a-key}", "Pad %<name>6s!"]
I18n.enforce_available_locales = false
I18n.locale = :xx
I18n.enforce_available_locales = true
raise "locale #{I18n.locale.inspect}" unless I18n.locale == :xx
I18n.locale = :en
numbers = Article.lookup("probe.numbers")
raise "probe.numbers answered #{numbers.inspect}" unless numbers == [1, 2]
I18n.locale = :pl
menu = Article.lookup("menu")
raise "pl menu answered #{menu.inspect}" unless menu == { items: ["A"] }
I18n.locale = :en
puts "runtime keys passed"
"##;

#[test]
fn a_runtime_key_interpolates_an_array_reads_the_stored_locale_and_refuses_what_it_cannot_hold() {
    let run = app().run_ruby(CRUBY_SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("runtime keys passed"), "{}", run.stdout);
}
