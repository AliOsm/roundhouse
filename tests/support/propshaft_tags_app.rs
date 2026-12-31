//! Propshaft's asset tags: a tag for each source, the groups `:app` and `:all`, and `integrity:`. The expected markup is propshaft
//! 1.3.2's on Rails 8.1, digests aside. Shared by `emit_and_run::propshaft_tags` (ruby) and `spinel_toolchain::propshaft_tags`.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/tags_controller_test.rb";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/initializers/assets.rb", "Rails.application.config.assets.version = \"1.0\"\nRails.application.config.assets.paths << Rails.root.join(\"lib/assets/stylesheets\")\nRails.application.config.assets.integrity_hash_algorithm = \"sha256\"\n")
        .write("app/assets/stylesheets/tagged/button.css", ".button { color: red }\n")
        .write("app/assets/stylesheets/all.css", ".all { color: red }\n")
        .write("app/assets/stylesheets/tagged.min.css", ".min { color: red }\n")
        .write("lib/assets/stylesheets/tagged_library.css", ".lib { color: green }\n")
        .write("app/assets/tailwind/source_only.css", ".source { color: red }\n")
        .write("app/assets/javascripts/first.js", "console.log(1)\n")
        .write("app/assets/javascripts/second.js", "console.log(2)\n")
        .write("app/controllers/tags_controller.rb", "class TagsController < ActionController::Base\n  layout false\n\n  def each\n  end\n\n  def groups\n  end\n\n  def checked\n  end\n\n  def paths\n  end\nend\n")
        .write("app/views/tags/each.html.erb", "<%= javascript_include_tag \"first\", \"second\", defer: true %>\n<%= stylesheet_link_tag \"tagged/button\", \"tagged_library\" %>\n<%= javascript_include_tag \"first\", crossorigin: true %>\n<%= javascript_include_tag :first, :second, skip_pipeline: true %>\n")
        .write("app/views/tags/groups.html.erb", "<%= stylesheet_link_tag :app %>\n<hr>\n<%= stylesheet_link_tag :all %>\n")
        .write("app/views/tags/checked.html.erb", "<%= javascript_include_tag \"first\", \"second\", integrity: true %>\n<%= stylesheet_link_tag \"tagged/button\", integrity: false %>\n")
        .write("app/views/tags/paths.html.erb", "<%= app_stylesheets_paths.include?(\"tagged_library.css\") %> <%= all_stylesheets_paths.include?(\"tagged_library.css\") %> <%= asset_integrity(\"first\", type: :javascript) %> <%= asset_integrity(\"first.js\", extname: false) %> <%= compute_asset_path(\"first.js\") %>\n")
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            "Rails.application.routes.draw do\n  get \"/tags/each\", to: \"tags#each\"\n  get \"/tags/groups\", to: \"tags#groups\"\n  get \"/tags/checked\", to: \"tags#checked\"\n  get \"/tags/paths\", to: \"tags#paths\"\n",
        )
        .write(
            TEST,
            r##"require "test_helper"

class TagsControllerTest < ActionDispatch::IntegrationTest
  FIRST = "sha256-OHml2TCuGZmyeKOkmPfeP9g7qNrlkzD8+i2zHBA6wh0="
  SECOND = "sha256-elSZ3StNUSFqQBy1HqDlkVTDAOlQR2g+ouX7BFaKaPY="

  def page(path, env = {})
    get path, env: env
    response.body.gsub(/-[0-9a-f]{8}\./, "-D.").strip
  end

  test "a tag for each source" do
    assert_equal <<~HTML.strip, page("/tags/each")
      <script src="/assets/first-D.js" defer="defer"></script>
      <script src="/assets/second-D.js" defer="defer"></script>
      <link rel="stylesheet" href="/assets/tagged/button-D.css" />
      <link rel="stylesheet" href="/assets/tagged_library-D.css" />
      <script src="/assets/first-D.js" crossorigin="anonymous"></script>
      <script src="/javascripts/first.js"></script>
      <script src="/javascripts/second.js"></script>
    HTML
  end

  test "the app's stylesheets, and every one" do
    app, all = page("/tags/groups").split("<hr>")
    assert_includes app, %(<link rel="stylesheet" href="/assets/tagged/button-D.css" />)
    assert_not_includes app, "tagged_library"
    assert_equal 1, all.scan("tagged.min").size
    assert_includes all, "/assets/all-D.css"
    assert_not_includes all, "source_only"
    assert_includes all, %(<link rel="stylesheet" href="/assets/tagged/button-D.css" />\n<link rel="stylesheet" href="/assets/tagged_library-D.css" />)
  end

  test "integrity where the browser checks it" do
    checked = <<~HTML.strip
      <script src="/assets/first-D.js" integrity="#{FIRST}"></script>
      <script src="/assets/second-D.js" integrity="#{SECOND}"></script>
      <link rel="stylesheet" href="/assets/tagged/button-D.css" />
    HTML
    assert_equal checked, page("/tags/checked")
    assert_equal checked.gsub(/ integrity="[^"]*"/, ""), page("/tags/checked", { "REMOTE_ADDR" => "8.8.8.8" })
    assert_equal checked, page("/tags/checked", { "REMOTE_ADDR" => "8.8.8.8", "HTTPS" => "on" })
  end

  test "the helpers beside them" do
    assert_equal "false true #{FIRST} #{FIRST} /assets/first-D.js", page("/tags/paths")
  end
end
"##,
        )
}
