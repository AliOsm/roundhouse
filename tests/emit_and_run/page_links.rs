use super::page_links_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn the_links_to_the_pages_beside_are_kaminari_s() {
    app().run_test(TEST).assert_passes();
}

/// The app's own helper of the name is called.
#[test]
fn a_helper_of_the_app_s_of_the_name_is_called() {
    let test = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "the app's own" do
    get "/shelves/names"
    assert_equal "[0:On]", response.body.strip
  end
end
"##;
    app()
        .write("app/helpers/shelves_helper.rb", "module ShelvesHelper\n  def link_to_next_page(list, text)\n    \"[#{list.length}:#{text}]\"\n  end\nend\n")
        .write("app/views/shelves/names.html.erb", "<%= link_to_next_page @names, \"On\" %>\n")
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}

/// So is a controller's.
#[test]
fn a_helper_method_of_the_name_is_called() {
    let controller = "class ShelvesController < ApplicationController\n  helper_method :next_page_path\n\n  def names\n    @names = Kaminari.paginate_array([1, 2]).page(1).per(5)\n  end\n\n  private\n\n  def next_page_path(list)\n    \"/own/#{list.length}\"\n  end\nend\n";
    let test = "require \"test_helper\"\n\nclass ShelvesControllerTest < ActionDispatch::IntegrationTest\n  test \"the controller's own\" do\n    get \"/shelves/names\"\n    assert_equal \"/own/2\", response.body.strip\n  end\nend\n";
    app()
        .write("app/controllers/shelves_controller.rb", controller)
        .write("app/views/shelves/index.html.erb", "x")
        .write("app/views/shelves/names.html.erb", "<%= next_page_path(@names) %>\n")
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}

/// `render @book_shelves` shows the partial from any page, one with the page in its path among them.
#[test]
fn a_link_in_a_collection_s_partial_is_reported_where_a_path_holds_the_page() {
    let routes = "Rails.application.routes.draw do\n  get \"/shelves/names\", to: \"shelves#names\"\n  get \"/shelves\", to: \"shelves#index\"\n  get \"/desks/:page\", to: \"desks#index\"\nend\n";
    let desks = "class DesksController < ApplicationController\n  def index\n    @listed = BookShelf.page(params[:page])\n  end\nend\n";
    let (_emitted, errors) = app()
        .write("config/routes.rb", routes)
        .write("app/controllers/book_shelves_controller.rb", "class BookShelvesController < ApplicationController\nend\n")
        .write("app/controllers/desks_controller.rb", desks)
        .write("app/views/desks/index.html.erb", "<%= render @listed %>\n")
        .write("app/views/book_shelves/_book_shelf.html.erb", "<%= link_to_next_page @listed, \"On\" %>\n")
        .write(TEST, "")
        .emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("link_to_next_page")), "{errors:#?}");
}

#[test]
fn a_link_not_known_here_is_reported() {
    for (name, call) in [
        // Rails writes the block's text twice, the second time escaped.
        ("link_to_next_page", "link_to_next_page @shelves, \"On\" do %><i>end</i><% end"),
        ("link_to_next_page", "link_to_next_page @shelves, \"On\", **options_for_link"),
        ("link_to_prev_page", "link_to_prev_page @shelves, \"Back\", params: { controller: \"names\" }"),
        ("link_to_prev_page", "link_to_prev_page BookShelf.page(2), \"Back\""),
        ("next_page_path", "next_page_path @shelves, theme: \"a\""),
        ("next_page_path", "next_page_path @shelves, param_name: \"p[]\""),
        // It asks `path_to_prev_page`, the app's own below.
        ("link_to_prev_page", "link_to_prev_page @shelves, \"Back\""),
        ("page_entries_info", "page_entries_info @shelves"),
    ] {
        let (_emitted, errors) = app()
            .write("app/helpers/shelves_helper.rb", "module ShelvesHelper\n  def options_for_link\n    { class: \"a\" }\n  end\n\n  def path_to_prev_page(list, options = {})\n    \"/own\"\n  end\nend\n")
            .write("app/views/shelves/names.html.erb", &format!("<%= {call} %>\n"))
            .write(TEST, "")
            .emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains(name)), "{call}: {errors:#?}");
    }
}

#[test]
fn a_link_of_a_route_with_the_page_in_its_path_is_reported() {
    let routes = "Rails.application.routes.draw do\n  get \"/shelves(/page/:page)\", to: \"shelves#index\"\n  get \"/shelves/names\", to: \"shelves#names\"\nend\n";
    let (_emitted, errors) = app().write("config/routes.rb", routes).write(TEST, "").emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("link_to_next_page")), "{errors:#?}");
}
