use super::nested_hidden_id_app::{SCRIPT, app};

#[test]
fn a_nested_record_s_hidden_id_is_added_as_rails_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("hidden id passed"), "{}", run.stdout);
}
