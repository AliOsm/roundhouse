//! The native half of `emit_and_run::association_in_form_list`.

use super::association_in_form_list_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_parent_reached_through_an_association_names_the_url_natively() {
    app().run_spin_test(TEST).assert_passes();
}
