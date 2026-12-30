use super::job_keyword_defaults_app::{TEST, app};

#[test]
fn a_job_works_its_defaults_out_as_it_runs() {
    app().run_test(TEST).assert_passes();
}
