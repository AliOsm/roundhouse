use super::destroyed_record_save_app::{app, SCRIPT};

#[test]
fn a_destroyed_record_is_neither_new_nor_saved_again() {
    app().run_ruby(SCRIPT).assert_passes();
}
