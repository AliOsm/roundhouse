use super::own_association_query_app::{TEST, app};

#[test]
fn a_query_on_its_own_association_is_handed_on() {
    app().run_test(TEST).assert_passes();
}
