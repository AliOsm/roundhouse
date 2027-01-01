use super::destroyed_record_save_app::{app, SCRIPT};

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_destroyed_record_is_neither_new_nor_saved_again_natively() {
    app().run_spinel_with_db(SCRIPT).assert_passes();
}
