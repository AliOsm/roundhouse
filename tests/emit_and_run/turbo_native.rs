//! `Turbo::Native::Navigation`, on CRuby.

use super::emit_and_run;
use super::turbo_native_contract as contract;

#[test]
fn a_native_app_is_sent_to_its_page_and_a_browser_is_redirected() {
    contract::overlay().run_test(contract::TEST).assert_passes();
}

/// Its own `turbo_native_app?` is not the gem's.
#[test]
fn an_apps_own_predicate_is_kept() {
    contract::overlay()
        .edit(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\n",
            "class ApplicationController < ActionController::Base\n  helper_method :turbo_native_app?\n\n  def turbo_native_app?\n    params[:id] == \"3\"\n  end\n\n",
        )
        .write(
            "test/controllers/own_predicate_controller_test.rb",
            "require \"test_helper\"\n\nclass OwnPredicateControllerTest < ActionDispatch::IntegrationTest\n  test \"own\" do\n    get tray_url(id: 3)\n    assert_match(/native 3 in a browser/, response.body)\n  end\nend\n",
        )
        .run_test("test/controllers/own_predicate_controller_test.rb")
        .assert_passes();
}

#[test]
fn a_refresh_carries_the_id_of_the_request_that_caused_it() {
    contract::refreshes().run_test(contract::REFRESH_TEST).assert_passes();
}

#[test]
fn another_controllers_method_of_the_name_is_not_this_ones() {
    contract::overlay()
        .write(
            "app/controllers/desks_controller.rb",
            "class DesksController < ApplicationController\n  private\n\n  def recede_or_redirect_to(url)\n    head :teapot\n  end\nend\n",
        )
        .run_test(contract::TEST)
        .assert_passes();
}

#[test]
fn options_known_only_as_they_run_are_reported() {
    let (_tree, errors) = emit_and_run::real_blog()
        .write(
            "app/controllers/desks_controller.rb",
            "class DesksController < ApplicationController\n  def index\n    options = { notice: params[:n] }\n    recede_or_redirect_to articles_url, **options\n  end\nend\n",
        )
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("recede_or_redirect_to")), "{errors:?}");
}

#[test]
fn the_predicate_is_a_method_of_the_controller() {
    contract::predicates().run_test(contract::PREDICATES_TEST).assert_passes();
}

#[test]
fn a_guard_written_as_a_block_is_enough() {
    emit_and_run::real_blog()
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  resources :mats, only: :index\n")
        .write("app/controllers/mats_controller.rb", "class MatsController < ApplicationController\n  before_action :mark, if: -> { turbo_native_app? }\n\n  def index\n    render plain: @mark.to_s\n  end\n\n  private\n\n  def mark\n    @mark = \"app\"\n  end\nend\n")
        .write(
            "test/controllers/mats_controller_test.rb",
            "require \"test_helper\"\n\nclass MatsControllerTest < ActionDispatch::IntegrationTest\n  test \"guard\" do\n    get mats_url\n    assert_equal \"\", response.body\n    get mats_url, headers: { \"User-Agent\" => \"X Turbo Native\" }\n    assert_equal \"app\", response.body\n  end\nend\n",
        )
        .run_test("test/controllers/mats_controller_test.rb")
        .assert_passes();
}
