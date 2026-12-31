use super::owner_create_app::{TEST, app};

#[test]
fn a_test_creates_through_its_owner() {
    app().run_test(TEST).assert_passes();
}
