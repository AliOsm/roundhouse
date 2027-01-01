//! The native half of `emit_and_run::inherited_class_queries`.

use super::inherited_class_queries_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_query_in_a_parents_class_method_is_the_callers_on_spinel() {
    let run = app().run_spinel_with_db(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("inherited class queries passed"), "{}", run.stdout);
}
