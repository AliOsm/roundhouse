//! `delegated_alias_app` on CRuby.

use super::delegated_alias_app::app;

#[test]
fn an_alias_of_a_method_a_superclass_delegates_answers_it() {
    app().run_test("test/models/loan_policy_test.rb").assert_passes();
}

#[test]
fn an_alias_of_a_name_no_delegate_makes_is_still_reported() {
    // `keeper?` is made as `reader_keeper?` alone.
    let errors = app()
        .write("app/policies/desk_policy.rb", "class DeskPolicy < BasePolicy\n  alias edit? keeper?\nend\n")
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("alias names a method this body has not defined")), "{errors:#?}");
}
