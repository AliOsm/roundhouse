//! The controller forms of `controller_response_forms_app`.

use super::controller_response_forms_app;

#[test]
fn controllers_answer_as_in_rails() {
    controller_response_forms_app::app().run_test(controller_response_forms_app::TEST).assert_passes();
}

/// Dropped in silence, its errors went to a broader handler.
#[test]
fn a_list_no_constant_holds_is_reported() {
    let errors = super::emit_and_run::real_blog()
        .edit(
            "app/controllers/articles_controller.rb",
            "class ArticlesController < ApplicationController\n",
            "class ArticlesController < ApplicationController\n  rescue_from(*Rails.configuration.x.errors, with: :show)\n",
        )
        .check_errors();
    assert!(errors.iter().any(|e| e.contains("rescue_from")), "{errors:?}");
}
