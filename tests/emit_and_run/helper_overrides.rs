//! What a bare call in a template or a helper runs where a helper module has it from another module.

use super::emit_and_run;

/// Any name's: a template and another helper reach what a helper module prepends, or includes through another module.
#[test]
fn a_helper_module_answers_with_what_it_prepends_or_includes_through_another() {
    emit_and_run::real_blog()
        .write("app/models/near_name.rb", "module NearName\n  def near_name\n    \"near\"\n  end\nend\n")
        .write("app/models/far_name.rb", "module FarName\n  def far_name\n    \"far\"\n  end\nend\n")
        .write("app/models/between.rb", "module Between\n  include FarName\nend\n")
        .write("app/helpers/names_helper.rb", "module NamesHelper\n  include Between\n  prepend NearName\n\n  def both_names\n    near_name + far_name\n  end\nend\n")
        .edit(
            "app/views/articles/index.html.erb",
            "<%= turbo_stream_from \"articles\" %>\n",
            "<%= turbo_stream_from \"articles\" %>\n<p id=\"names\"><%= near_name %>,<%= far_name %>,<%= both_names %></p>\n",
        )
        .write(
            "test/controllers/names_controller_test.rb",
            "require \"test_helper\"\n\nclass NamesControllerTest < ActionDispatch::IntegrationTest\n  test \"names\" do\n    get articles_url\n    assert_select \"p#names\", \"near,far,nearfar\"\n  end\nend\n",
        )
        .run_test("test/controllers/names_controller_test.rb")
        .assert_passes();
}
