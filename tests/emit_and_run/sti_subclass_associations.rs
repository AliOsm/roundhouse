use super::sti_subclass_associations_app::{SCRIPT, app};

#[test]
fn a_subclass_s_associations_are_its_own_records() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("subclass associations passed"), "{}", run.stdout);
}
