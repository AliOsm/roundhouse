use super::bigdecimal_methods_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_bigdecimal_answers_as_ruby_does() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn it_is_not_reported_on_spinel() {
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}
