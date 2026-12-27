use super::association_reader_override_app::{app, ANSWERS, SCRIPT};

#[test]
fn a_models_own_reader_of_an_association_is_the_one_called() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains(ANSWERS), "{}", run.stdout);
}
