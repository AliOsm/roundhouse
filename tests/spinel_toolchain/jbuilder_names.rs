//! The native half of `emit_and_run::jbuilder_names`.

use super::jbuilder_names_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn names_counted_out_in_a_template_are_its_keys_natively() {
    app().run_spin_test(TEST).assert_passes();
}
