//! The native half of `emit_and_run::paginate_helper`.

use super::paginate_helper_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn the_pagination_links_are_kaminari_s_natively() {
    app().run_spin_test(TEST).assert_passes();
}
