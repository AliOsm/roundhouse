//! The Ruby lane of `support/human_attribute_name_locale_app.rs`.

use super::human_attribute_name_locale_app::{COMPUTED, LOCALES, OVERRIDDEN, computed, locales, overridden};

#[test]
fn a_requested_locale_and_a_default_are_read() {
    let run = locales().run_ruby(LOCALES);
    run.assert_passes();
    assert_eq!(run.stdout.trim_end(), "locales passed", "{}", run.stdout);
}

#[test]
fn an_inherited_human_attribute_name_answers() {
    let run = overridden().run_ruby(OVERRIDDEN);
    run.assert_passes();
    assert_eq!(run.stdout.trim_end(), "override passed", "{}", run.stdout);
}

#[test]
fn an_attribute_worked_out_as_it_runs_is_named() {
    let run = computed().run_ruby(COMPUTED);
    run.assert_passes();
    assert_eq!(run.stdout.trim_end(), "computed passed", "{}", run.stdout);
}

/// No table of the locale's names is carried elsewhere.
#[test]
fn an_attribute_worked_out_as_it_runs_is_reported_on_a_strict_target() {
    let (_tree, _app, errors) = computed().emit_with_app(roundhouse::project::BuildTarget::Rust);
    let named = errors.iter().filter(|e| e.message.contains("human_attribute_name")).count();
    assert_eq!(named, 4, "{errors:#?}");
}
