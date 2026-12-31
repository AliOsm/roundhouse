use super::marked_labels_app::{TEST, app};

#[test]
fn marked_text_is_shown_as_it_is() {
    app().run_test(TEST).assert_passes();
}

/// `link_to_if` hands its block the label as it was given. The test passes on Rails 8.1.4.
#[test]
fn a_block_takes_the_label_unchanged() {
    let view = "<i><%= link_to \"/back\".html_safe %></i><p><%= link_to_if params[:on], (params[:id] ? \"&uarr;\".html_safe : params[:name].to_s), \"/\" do |name| %><%= name %><% end %></p>\n";
    let test = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "a block" do
    get "/shelves", params: { name: "<n>" }
    assert_includes response.body, "<p>&lt;n&gt;</p>"
    assert_includes response.body, '<i><a href="/back">/back</a></i>'
  end
end
"##;
    app()
        .write("app/views/shelves/index.html.erb", view)
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}
