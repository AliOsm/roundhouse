//! `superclass_constants_app` on Spinel.

use super::superclass_constants_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn constants_read_through_superclass_run_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("superclass constants OK"),
        "{}",
        run.stdout
    );
}
