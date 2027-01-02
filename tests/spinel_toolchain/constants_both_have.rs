//! The Spinel half of `support/constants_both_have.rs`.

use super::constants_both_have_app::{SCRIPT, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn constants_ruby_and_spinel_have_are_read_natively() {
    let run = app().run_spinel(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("constants passed"), "{}", run.stdout);
}
