use super::controller_url_for_app::{TEST, app};
use super::emit_and_run::real_blog;

#[test]
fn a_controllers_url_for_writes_the_routes_url() {
    app().run_test(TEST).assert_passes();
}

#[test]
fn an_apps_own_url_for_is_the_one_called() {
    real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  get \"/mine\", to: \"mine#show\"\n")
        .write(
            "app/controllers/mine_controller.rb",
            "class MineController < ApplicationController\n  def show\n    render plain: url_for(action: \"show\")\n  end\n\n  private\n\n  def url_for(options)\n    \"mine \" + options[:action]\n  end\nend\n",
        )
        .write(
            "test/controllers/mine_controller_test.rb",
            "require \"test_helper\"\n\nclass MineControllerTest < ActionDispatch::IntegrationTest\n  test \"own\" do\n    get \"/mine\"\n    assert_equal \"mine show\", response.body\n  end\nend\n",
        )
        .run_test("test/controllers/mine_controller_test.rb")
        .assert_passes();
}
