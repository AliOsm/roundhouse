use super::select_alias_forms_app::{SCRIPT, app};

#[test]
fn a_select_s_aliases_are_read_from_a_list_and_through_an_association() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("select alias forms passed"), "{}", run.stdout);
}
