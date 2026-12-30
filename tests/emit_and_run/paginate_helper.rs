use super::emit_and_run::Overlay;
use super::paginate_helper_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn the_pagination_links_are_kaminari_s() {
    app().run_test(TEST).assert_passes();
}

/// The test passes on Rails 8.1.4 with kaminari 1.2.2.
#[test]
fn the_initializer_s_settings_are_read() {
    let settings = r##"Kaminari.configure do |config|
  config.default_per_page = 10
  config.window = 0b1
  config.outer_window = 02
  config.right = 1
  config.param_name = :leaf
end
"##;
    let test = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "the windows and the name of the page" do
    40.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves", params: { page: 10 }
    nav = response.body.gsub(/\s+/, " ").gsub("> <", "><")[/<nav.*<\/nav>/]
    assert_equal ["1", "2", "gap", "9", "10", "11", "gap", "20"], nav.scan(/<span class="page([^"]*)">(?:<a[^>]*>)? ?([^< ]+)/).map { |kind, text| kind == " gap" ? "gap" : text }
    assert_includes nav, 'href="/shelves?leaf=11&amp;page=10"'
  end
end
"##;
    app()
        .write("config/initializers/kaminari_config.rb", settings)
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}

/// An app's template for one locale. The test passes on Rails 8.1.4 with kaminari 1.2.2.
#[test]
fn a_locale_s_own_template_is_read() {
    let first =
        "<b class=\"first\"><%= link_to_unless current_page.first?, \"start\", url %></b>\n";
    let test = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "the first page's tag" do
    40.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves", params: { page: 3 }
    assert_includes response.body, '<b class="first"><a href="/shelves">start</a></b>'
  end
end
"##;
    app()
        .write("app/views/kaminari/_first_page.en.html.erb", first)
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}

fn refused(app: Overlay) {
    let (_emitted, errors) = app.write(TEST, "").emit(BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("paginate")), "{errors:#?}");
}

#[test]
fn a_call_whose_links_or_templates_are_not_known_here_is_reported() {
    for call in [
        "paginate @shelves, theme: params[:theme]",
        "paginate @shelves, theme: \"missing\"",
        "paginate @shelves, views_prefix: \"admin\"",
        "paginate @shelves, params: { action: \"short\" }",
        "paginate @shelves, **options",
        "paginate @shelves, param_name: \"leaf-number\"",
        "paginate @shelves, class: \"compact\"",
        "paginate @shelves, \"data-x\": 1",
        "paginate Shelf.order(:id).page(params[:page])",
    ] {
        refused(app().write(
            "app/views/shelves/index.html.erb",
            &format!("<%= {call} %>\n"),
        ));
    }
}

fn with_page_in_a_path_of(controller: &str) -> Overlay {
    let routes = format!(
        "Rails.application.routes.draw do\n  get \"/shelves\", to: \"shelves#index\"\n  get \"/of/:page\", to: \"{controller}#index\"\n  get \"/shelves/short\", to: \"shelves#short\"\n  get \"/shelves/list\", to: \"shelves#list\"\nend\n"
    );
    app()
        .write("config/routes.rb", &routes)
        .write("app/controllers/readers_controller.rb", "class ReadersController < ApplicationController\n  def index\n    render plain: params[:page]\n  end\nend\n")
        .write("app/controllers/lists_controller.rb", "class ListsController < ApplicationController\n  def index\n    @shelves = Shelf.page(params[:page])\n    render template: \"shelves/index\"\n  end\nend\n")
        .write("app/controllers/small_shelves_controller.rb", "class SmallShelvesController < ShelvesController\nend\n")
}

#[test]
fn a_route_with_the_page_in_its_path_is_reported() {
    for controller in ["shelves", "lists", "small_shelves"] {
        refused(with_page_in_a_path_of(controller));
    }
}

#[test]
fn a_route_of_a_controller_that_shows_no_link_is_not() {
    with_page_in_a_path_of("readers")
        .run_test(TEST)
        .assert_passes();
}

#[test]
fn strict_targets_report_it() {
    let (_emitted, errors) = app().emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains("request in a view")),
        "{errors:#?}"
    );
}
