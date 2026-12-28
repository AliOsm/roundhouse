use super::relation_update_app::{SCRIPT, app};

#[test]
fn update_on_a_relation_updates_each_row() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("relation update passed"), "{}", run.stdout);
}
