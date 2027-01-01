//! `ActionDispatch::Request#filtered_path` across analyzer, strict-target
//! refusal, and emitted CRuby end-to-end execution.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::project::BuildTarget;

fn filtered_path_app_files() -> HashMap<PathBuf, Vec<u8>> {
    let files: Vec<(&str, &str)> = vec![
        (
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"widgets\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n",
        ),
        (
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        ),
        (
            "app/models/widget.rb",
            "class Widget < ApplicationRecord\nend\n",
        ),
        (
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        ),
        (
            "app/helpers/widgets_helper.rb",
            r##"module WidgetsHelper
  def filtered_path_summary
    changed = request.filtered_path != request.fullpath
    "#{changed}|#{request.filtered_path.upcase}"
  end
end
"##,
        ),
        (
            "app/controllers/widgets_controller.rb",
            r#"class WidgetsController < ApplicationController
  def show
    @controller_filtered = request.filtered_path
    @controller_changed = request.filtered_path != request.fullpath
    @controller_upper = request.filtered_path.upcase
  end
end
"#,
        ),
        (
            "app/views/widgets/show.html.erb",
            "<%= @controller_filtered %>|<%= @controller_changed %>|<%= @controller_upper %>|<%= request.filtered_path %>|<%= request.filtered_path != request.fullpath %>|<%= filtered_path_summary %>\n",
        ),
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"widgets/show\", to: \"widgets#show\"\nend\n",
        ),
    ];
    files
        .into_iter()
        .map(|(p, c)| (PathBuf::from(p), c.as_bytes().to_vec()))
        .collect()
}

#[test]
fn filtered_path_dispatches_as_string_in_controller_helper_and_view() {
    let mut app = ingest_app_from_tree(filtered_path_app_files()).expect("ingest");
    let residue = roundhouse::session::analyze_and_lower(&mut app);
    let diags: Vec<String> = residue
        .iter()
        .chain(roundhouse::analyze::diagnose(&app).iter())
        .map(roundhouse::diagnostic::Diagnostic::to_string)
        .filter(|d| d.contains("send_dispatch_failed"))
        .collect();
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn strict_target_refuses_request_filtered_path() {
    let (_emitted, errors) = emit_and_run::empty_app()
        .write(
            "config/application.rb",
            "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Shop\n  class Application < Rails::Application\n    config.load_defaults 8.1\n  end\nend\n",
        )
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write(
            "app/controllers/widgets_controller.rb",
            "class WidgetsController < ApplicationController\n  def show\n    render plain: request.filtered_path\n  end\nend\n",
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"widgets/show\", to: \"widgets#show\"\nend\n",
        )
        .emit(BuildTarget::Rust);
    assert!(
        errors.iter().any(|e| e.contains("ActionDispatch::Request reader")),
        "expected ActionDispatch::Request reader refusal on Rust target, got: {errors:?}"
    );
}

#[test]
fn filtered_path_masks_query_params_in_controllers_helpers_views_and_mounts() {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define(version: 1) do\n  create_table \"widgets\", force: :cascade do |t|\n    t.string \"name\"\n  end\nend\n",
        )
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n")
        .write("app/models/widget.rb", "class Widget < ApplicationRecord\nend\n")
        .write(
            "app/models/query_scrubber.rb",
            r#"class QueryScrubber
  def self.scrub!(value)
    return unless value.is_a?(String) && !value.frozen?
    value.replace("[SCRUBBED]") if value.include?("TOPSECRET")
  end
end
"#,
        )
        .write(
            "config/application.rb",
            "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Shop\n  class Application < Rails::Application\n    config.load_defaults 8.1\n  end\nend\n",
        )
        .write(
            "config/initializers/filter_parameter_logging.rb",
            "Rails.application.config.filter_parameters += [\n  :passw,\n  \"token\",\n  /\\bapi_key(?!_id\\b)/,\n  ->(_key, value) { QueryScrubber.scrub!(value) },\n]\n",
        )
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write(
            "app/helpers/widgets_helper.rb",
            r##"module WidgetsHelper
  def analytics_safe_path
    "#{request.filtered_path}|#{request.filtered_path != request.fullpath}"
  end
end
"##,
        )
        .write(
            "app/controllers/widgets_controller.rb",
            r#"class WidgetsController < ApplicationController
  def show
    @path = request.filtered_path
    @changed = request.filtered_path != request.fullpath
  end

  def plain
    render plain: request.filtered_path
  end
end
"#,
        )
        .write(
            "app/views/widgets/show.html.erb",
            "<%= @path %>|<%= @changed %>|<%= analytics_safe_path %>",
        )
        .write(
            "app/controllers/strict_filter_controller.rb",
            r#"class StrictFilterController < ApplicationController
  PARAMETER_FILTER = [ // ].freeze

  def show
    render plain: request.filtered_path
  end

  private

  def process_action(...)
    request.set_header("action_dispatch.parameter_filter", PARAMETER_FILTER)
    super
  end
end
"#,
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"widgets/show\", to: \"widgets#show\"\n  get \"widgets/plain\", to: \"widgets#plain\"\n  get \"strict/show\", to: \"strict_filter#show\"\nend\n",
        )
        .run_ruby(
            r##"
def run_get(path, query, script_name: "")
  env = {
    "REQUEST_METHOD" => "GET",
    "SCRIPT_NAME" => script_name,
    "PATH_INFO" => path,
    "QUERY_STRING" => query,
  }
  status, _headers, out = Main.run_rack(env)
  text = +""
  out.each { |part| text << part }
  raise "HTTP #{status}: #{text}" unless status == 200
  text
end

# Empty query string -> path with no `?`, filtered_path == fullpath.
got_empty = run_get("/widgets/show", "")
want_empty = "/widgets/show|false|/widgets/show|false"
raise "empty mismatch: #{got_empty.inspect}" unless got_empty == want_empty

# Unfiltered query string -> filtered_path == fullpath.
got_unfiltered = run_get("/widgets/show", "page=2&api_key_id=7")
want_unfiltered = "/widgets/show?page=2&amp;api_key_id=7|false|/widgets/show?page=2&amp;api_key_id=7|false"
raise "unfiltered mismatch: #{got_unfiltered.inspect}" unless got_unfiltered == want_unfiltered

# Symbol, String, Regexp, Proc filters + `&`/`;` delimiters + bare flag + multiple `=`, rendered via controller, view, and helper.
query = "password&passw=1;token=a=b&api_key=k1&api_key_id=9&note=TOPSECRET-1&page=3"
expected_path = "/widgets/show?password&passw=[FILTERED];token=[FILTERED]&api_key=[FILTERED]&api_key_id=9&note=[SCRUBBED]&page=3"
expected_html = expected_path.gsub("&", "&amp;")
got_filtered = run_get("/widgets/show", query)
want_filtered = "#{expected_html}|true|#{expected_html}|true"
raise "filtered mismatch: #{got_filtered.inspect}" unless got_filtered == want_filtered

# Plain render verifies raw unescaped `&` and `;` delimiters.
got_plain = run_get("/widgets/plain", query)
want_plain = "/widgets/plain?password&passw=[FILTERED];token=[FILTERED]&api_key=[FILTERED]&api_key_id=9&note=[SCRUBBED]&page=3"
raise "plain mismatch: #{got_plain.inspect}" unless got_plain == want_plain

# SCRIPT_NAME mount prefix (CRuby overlay lane).
got_mounted = run_get("/widgets/plain", "password=secret&page=1", script_name: "/blog")
raise "mounted mismatch: #{got_mounted.inspect}" unless got_mounted == "/blog/widgets/plain?password=[FILTERED]&page=1"

# Direct Request with SCRIPT_NAME and empty PATH_INFO matches Rails 8.1.4.1 (`/blog?token=[FILTERED]`).
mounted_root = ActionDispatch::Request.new({
  "SCRIPT_NAME" => "/blog",
  "PATH_INFO" => "",
  "QUERY_STRING" => "token=1",
})
raise "mounted root mismatch: #{mounted_root.filtered_path.inspect}" unless mounted_root.filtered_path == "/blog?token=[FILTERED]"

# process_action override before `super` narrows action_dispatch.parameter_filter to `[ // ].freeze`.
got_strict = run_get("/strict/show", "public=1;other=2&bare")
raise "strict override mismatch: #{got_strict.inspect}" unless got_strict == "/strict/show?public=[FILTERED];other=[FILTERED]&bare"

puts "ALL OK"
"##,
        )
        .assert_passes();
}
