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

#[test]
fn a_link_not_known_here_is_reported() {
    for (name, call) in [
        // Rails writes the block's text twice, the second time escaped.
        ("link_to_next_page", "link_to_next_page @shelves, \"On\" do %><i>end</i><% end"),
        ("link_to_next_page", "link_to_next_page @shelves, \"On\", **options_for_link"),
        ("link_to_prev_page", "link_to_prev_page @shelves, \"Back\", params: { controller: \"names\" }"),
        ("link_to_prev_page", "link_to_prev_page BookShelf.page(2), \"Back\""),
        ("next_page_path", "next_page_path @shelves, theme: \"a\""),
        ("page_entries_info", "page_entries_info @shelves"),
    ] {
        let (_emitted, errors) = app()
            .write("app/helpers/shelves_helper.rb", "module ShelvesHelper\n  def options_for_link\n    { class: \"a\" }\n  end\nend\n")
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
