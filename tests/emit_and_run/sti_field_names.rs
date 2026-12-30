use super::sti_field_names_app::{TEST, app};

#[test]
fn a_forms_fields_are_named_by_its_rows_own_class() {
    app().run_test(TEST).assert_passes();
}
