//! `polymorphic_condition_values_app` on CRuby.

use super::polymorphic_condition_values_app;

#[test]
fn a_list_a_relation_and_a_called_value_keep_their_types() {
    let run = polymorphic_condition_values_app::app().run_ruby(polymorphic_condition_values_app::SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(polymorphic_condition_values_app::EXPECTED), "{}", run.stdout);
}
