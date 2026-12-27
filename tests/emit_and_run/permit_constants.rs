//! `permit` with a list kept in a controller constant, and `fetch` of a key not sent.

use super::permit_constants_app;

#[test]
fn a_controllers_own_list_permits_as_in_rails() {
    permit_constants_app::app().run_test(permit_constants_app::TEST).assert_passes();
}

/// The keys are known only at the run, so the request's own hash filters them.
#[test]
fn a_list_a_method_works_out_permits_too() {
    super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"/pick\", to: \"picks#create\"\n")
        .write(
            "app/controllers/picks_controller.rb",
            "class PicksController < ApplicationController\n  def create\n    render json: params.require(:pick).permit(allowed)\n  end\n\n  private\n\n  def allowed\n    keys = [:a]\n    keys << :b if params[:more]\n    keys\n  end\nend\n",
        )
        .write(
            "test/controllers/picks_controller_test.rb",
            "require \"test_helper\"\n\nclass PicksControllerTest < ActionDispatch::IntegrationTest\n  test \"pick\" do\n    post \"/pick\", params: { more: \"1\", pick: { a: \"x\", b: \"y\", c: \"z\" } }\n    assert_equal({ \"a\" => \"x\", \"b\" => \"y\" }, JSON.parse(response.body))\n  end\nend\n",
        )
        .run_test("test/controllers/picks_controller_test.rb")
        .assert_passes();
}

/// The run reads the second list, so the first is not written in its place.
#[test]
fn a_list_written_again_by_its_full_name_is_read_at_the_run() {
    super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"/pick\", to: \"picks#create\"\n")
        .write(
            "app/controllers/picks_controller.rb",
            "class PicksController < ApplicationController\n  FIELDS = %i[a].freeze\n  PicksController::FIELDS = %i[a b].freeze\n\n  def create\n    render json: params.require(:pick).permit(FIELDS)\n  end\nend\n",
        )
        .write(
            "test/controllers/picks_controller_test.rb",
            "require \"test_helper\"\n\nclass PicksControllerTest < ActionDispatch::IntegrationTest\n  test \"pick\" do\n    post \"/pick\", params: { pick: { a: \"x\", b: \"y\", c: \"z\" } }\n    assert_equal({ \"a\" => \"x\", \"b\" => \"y\" }, JSON.parse(response.body))\n  end\nend\n",
        )
        .run_test("test/controllers/picks_controller_test.rb")
        .assert_passes();
}

/// A parent's longer list does not stand in for the one the class defines under a condition.
#[test]
fn a_list_defined_under_a_condition_hides_the_parents() {
    super::emit_and_run::real_blog()
        .edit("config/routes.rb", "  root \"articles#index\"\n", "  root \"articles#index\"\n  post \"/pick\", to: \"picks#create\"\n")
        .write("app/controllers/picking_controller.rb", "class PickingController < ApplicationController\n  FIELDS = %i[a admin].freeze\nend\n")
        .write(
            "app/controllers/picks_controller.rb",
            "class PicksController < PickingController\n  FIELDS = %i[a].freeze if Rails.env.test?\n\n  def create\n    render json: params.require(:pick).permit(FIELDS).to_h\n  end\nend\n",
        )
        .write(
            "test/controllers/picks_controller_test.rb",
            "require \"test_helper\"\n\nclass PicksControllerTest < ActionDispatch::IntegrationTest\n  test \"pick\" do\n    post \"/pick\", params: { pick: { a: \"x\", admin: \"1\" } }\n    assert_equal({ \"a\" => \"x\" }, JSON.parse(response.body))\n  end\nend\n",
        )
        .run_test("test/controllers/picks_controller_test.rb")
        .assert_passes();
}
