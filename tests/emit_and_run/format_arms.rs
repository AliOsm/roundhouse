use super::format_arms_app::{TEST, app};

#[test]
fn an_arm_whose_block_answers_runs_in_its_format() {
    app().run_test(TEST).assert_passes();
}
