use super::inherited_class_queries_app::{SCRIPT, app};

/// An abstract parent's query named the parent's own table, which is none, and a subclass's answered every row of its base.
#[test]
fn a_query_in_a_parents_class_method_is_the_callers() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("inherited class queries passed"), "{}", run.stdout);
}
