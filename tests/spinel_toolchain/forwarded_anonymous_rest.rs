//! The Spinel twin of `argument_forwarding::forwarded_anonymous_rest_runs_on_ruby_and_emits_for_spinel`.

use super::forwarded_anonymous_rest_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn forwarded_anonymous_rest_in_models_and_controllers_runs_natively_on_spinel() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("forwarded anonymous rest passed"), "{}", run.stdout);
}
