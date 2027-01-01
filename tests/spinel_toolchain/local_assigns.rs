//! The Spinel lane of `emit_and_run::local_assigns`.

use super::local_assigns_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_partial_hands_on_the_locals_it_was_given_on_spinel() {
    app().run_spin_test(TEST).assert_passes();
}
