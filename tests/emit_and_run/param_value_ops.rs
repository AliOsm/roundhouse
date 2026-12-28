use super::param_value_ops_app::{SCRIPT, app};

#[test]
fn a_parameter_answers_as_the_list_number_or_file_it_holds() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("param value ops passed"), "{}", run.stdout);
}
