use super::sti_field_names_app::{TEST, app};

#[test]
fn a_forms_fields_are_named_by_its_rows_own_class() {
    app().run_test(TEST).assert_passes();
}

/// A form object opened twice, its `model_name` in the second.
#[test]
fn a_model_name_in_a_later_opening_of_its_class_is_found() {
    let form = "class SearchForm\n  include ActiveModel::Model\n  attr_accessor :name\nend\n\nclass SearchForm\n  def self.model_name\n    ActiveModel::Name.new(self, nil, \"Paper\")\n  end\nend\n";
    let controller = "class PapersController < ApplicationController\n  def index\n    @form = SearchForm.new(name: \"q\")\n  end\nend\n";
    let test = "require \"test_helper\"\n\nclass PapersControllerTest < ActionDispatch::IntegrationTest\n  test \"name\" do\n    get \"/papers\"\n    assert_includes response.body, %(name=\"paper[name]\")\n  end\nend\n";
    app()
        .write("app/forms/search_form.rb", form)
        .write("app/controllers/papers_controller.rb", controller)
        .write("app/views/papers/index.html.erb", "<%= form_with(model: @form, url: \"/x\") do |f| %><%= f.text_field :name %><% end %>\n")
        .write(TEST, test)
        .run_test(TEST)
        .assert_passes();
}
