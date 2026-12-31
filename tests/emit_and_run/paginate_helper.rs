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

/// The other tags of a theme, a locale's paginator, and an option that answers once. The test passes on Rails 8.1.4 with
/// kaminari 1.2.2.
#[test]
fn a_page_after_a_gap_a_locale_s_paginator_and_an_option_read_once() {
    let test = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "each page knows what is before it" do
    100.times { |n| Shelf.create!(name: "s#{n}") }
    get "/shelves/list", params: { page: 6 }
    assert_equal "1:false 2:false - 5:true 6:false 7:false - ", response.body[/<u>(.*?)<\/u>/m, 1].gsub(/\s+/, " ").lstrip
    assert_equal ["/shelves/list?page=7"], response.body[/<s>.*<\/s>/m].scan(/href="([^"]*)"/).flatten
  end
end
"##;
    app()
        .write("app/helpers/shelves_helper.rb", "module ShelvesHelper\n  def next_width\n    @widths = [9, 2] if @widths.nil?\n    @widths.pop\n  end\nend\n")
        .write("app/views/shelves/list.html.erb", "<%= paginate @names, theme: \"gaps\", window: 1, left: next_width %><%= paginate @names, theme: \"near\" %>\n")
        .write("app/views/kaminari/gaps/_paginator.html.erb", "<%= paginator.render do %><u><% each_page do |page| %><% if page.display_tag? %><%= page_tag page %><% elsif !page.was_truncated? %><%= gap_tag %><% end %><% end %></u><% end %>\n")
        .write("app/views/kaminari/gaps/_page.html.erb", "<%= page %>:<%= page.was_truncated? %>\n")
        .write("app/views/kaminari/gaps/_gap.html.erb", "-\n")
        .write("app/views/kaminari/near/_paginator.html.erb", "<%= paginator.render do %><s>none</s><% end %>\n")
        .write("app/views/kaminari/near/_paginator.en.html.erb", "<%= paginator.render do %><s><%= next_page_tag %></s><% end %>\n")
        .write("app/views/kaminari/near/_next_page.html.erb", "<%= link_to \"on\", url %>\n")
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
        "paginate [@shelves].shift",
        "paginate @shelves, left: (n = [1, 2]).shift, window: n.shift",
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

/// Each way another controller comes to show the page's template, whichever of the routes is read first.
#[test]
fn a_route_with_the_page_in_its_path_is_reported_where_another_controller_shows_the_link() {
    let readers = |body: &str| with_page_in_a_path_of("readers").write("app/controllers/readers_controller.rb", &format!("class ReadersController < ApplicationController\n{body}end\n"));
    refused(readers("  def index\n    render \"readers/shown\"\n  end\n").write("app/views/readers/shown.html.erb", "<%= render template: \"shelves/index\" %>\n"));
    refused(readers("  layout \"plain\"\n\n  def index\n    render html: \"\"\n  end\n").write("app/views/layouts/plain.html.erb", "<%= yield %><%= render \"shelves/index\" %>\n"));
    refused(readers("  include ListsShelves\n\n  def index\n    @shelves = Shelf.page(params[:page])\n    listed\n  end\n")
        .write("app/controllers/concerns/lists_shelves.rb", "module ListsShelves\n  extend ActiveSupport::Concern\n\n  def listed\n    render template: \"shelves/index\"\n  end\nend\n"));
    refused(readers("  def index\n    @shelves = Shelf.page(params[:page])\n    render template: params[:template]\n  end\n"));
    refused(with_page_in_a_path_of("readers").write("app/views/shelves/_shelf.html.erb", "<% near = shelf.near.page(1) %><%= paginate near %>\n"));
}

/// A param every link is given changes the path of a route that has it there.
#[test]
fn a_param_of_the_path_is_reported() {
    refused(
        app()
            .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/readers/:reader_id/shelves\", to: \"shelves#index\"\n  get \"/shelves/short\", to: \"shelves#short\"\n  get \"/shelves/list\", to: \"shelves#list\"\nend\n")
            .write("app/views/shelves/index.html.erb", "<%= paginate @shelves, params: { reader_id: 2 } %>\n"),
    );
}

/// `local_assigns` tells a local not given from one given nil, and the call that gives fewer hands it nil.
#[test]
fn a_theme_that_asks_which_locals_it_has_is_reported_where_the_calls_differ() {
    refused(
        app()
            .write("app/views/kaminari/short/_next_page.html.erb", "<%= local_assigns.key?(:label) ? label : \"next\" %>\n")
            .write("app/views/shelves/index.html.erb", "<%= paginate @shelves, theme: \"short\" %>\n"),
    );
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
