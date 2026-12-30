use super::named_for_a_model_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_hash_named_for_a_model_is_read_as_the_hash_it_is() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn it_is_not_reported_on_spinel() {
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}
