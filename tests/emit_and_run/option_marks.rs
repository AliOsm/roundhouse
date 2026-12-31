use super::option_marks_app::{TEST, app};

#[test]
fn a_select_marks_what_its_choices_name() {
    app().run_test(TEST).assert_passes();
}

const MATCHERS: &str = r##"<%= form_with model: @loan do |f| %>
<%= f.select :desk_id, options_from_collection_for_select(@desks, :id, :name, selected: 2, disabled: proc { |desk| desk.name == "North" }) %>
<%= f.select :desk_id, options_from_collection_for_select(@desks, :id, :name, disabled: lambda { |desk| desk.id > 2 }) %>
<% end %>
"##;

const MATCHED: &str = r##"require "test_helper"

class LoansControllerTest < ActionDispatch::IntegrationTest
  test "a matcher is asked about each element" do
    ["North", "South", "East"].each { |name| Desk.create!(name: name) }
    get "/loans/new"
    selects = response.body.scan(/<select.*?<\/select>/m).map { |select| select.scan(/<option.*?>/m) }
    assert_equal [
      ['<option disabled="disabled" value="1">', '<option selected="selected" value="2">', '<option value="3">'],
      ['<option value="1">', '<option value="2">', '<option disabled="disabled" value="3">']
    ], selects
  end
end
"##;

/// Not on Spinel, whose runtime has no matchers to call. Passes on Rails 8.1.4.
#[test]
fn a_matcher_marks_the_elements_it_picks() {
    app().write("app/views/loans/new.html.erb", MATCHERS).write(TEST, MATCHED).run_test(TEST).assert_passes();
}
