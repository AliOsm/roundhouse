//! `superclass_constants_app` on CRuby.

use super::superclass_constants_app::{SCRIPT, app};

#[test]
fn constants_read_through_superclass_read_as_it_does() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("superclass constants OK"),
        "{}",
        run.stdout
    );
}
