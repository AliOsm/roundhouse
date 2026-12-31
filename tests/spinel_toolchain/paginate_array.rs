//! The native half of `emit_and_run::paginate_array`.

use super::paginate_array_app::{TEST, app};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_page_of_an_array_answers_as_kaminari_natively() {
    app().run_spin_test(TEST).assert_passes();
}
