//! An import map whose pins say when they preload, and importmap-rails' other tag helpers, beside what Rails 8.1 with importmap-rails
//! 2.2.3 renders. Shared by `emit_and_run::importmap_preloads` (ruby) and `spinel_toolchain::importmap_preloads` (the Spinel lane).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/import_pages_controller_test.rb";

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write(
            "config/importmap.rb",
            r##"enable_integrity!
pin_all_from "app/javascript/widgets", under: "widgets", preload: false
pin "application", to: "https://x.dev/old.js"
pin "application", to: "https://x.dev/app.js?a=1&b=2"
pin "editor", to: "https://x.dev/editor.js", preload: "admin", integrity: "sha384-abc+/="
pin "chart", to: "https://x.dev/chart.js", preload: ["admin", "report"]
pin "never", to: "https://x.dev/never.js", preload: false
pin "query", to: "query.js?next=https://x.dev", preload: false
pin "again", to: "https://x.dev/chart.js", preload: "report"
pin "sym", to: "/sym.js", preload: :admin
pin 'q"u', to: "data:text/javascript,1", preload: false
"##,
        )
        .write("app/javascript/widgets/index.js", "export {}\n")
        .write("app/javascript/widgets/special_index.js", "export {}\n")
        .write("app/javascript/widgets/both.js", "export {}\n")
        .write("app/javascript/widgets/both/index.js", "export {}\n")
        .write("app/controllers/import_pages_controller.rb", "class ImportPagesController < ApplicationController\n  layout false\n\n  def index\n    @entry = params[:entry].to_s\n  end\nend\n")
        .write(
            "app/views/import_pages/index.html.erb",
            r##"[default]<%= javascript_importmap_tags %>
[admin]<%= javascript_importmap_tags "admin" %>
[chosen]<%= javascript_importmap_tags @entry %>
[inline]<%= javascript_inline_importmap_tag %>
[preload]<%= javascript_importmap_module_preload_tags entry_point: ["admin", "report"] %>
[modules]<%= javascript_import_module_tag "application", "editor" %>
[given]<%= javascript_inline_importmap_tag "{}" %>
[once]<% names = ["admin", "report"] %><%= javascript_importmap_tags names.shift.to_s %>
[paths]<%= javascript_module_preload_tag "/a.js", "/b.js?x=1&y=2" %>
[end]
"##,
        )
        .edit("config/routes.rb", "Rails.application.routes.draw do\n", "Rails.application.routes.draw do\n  get \"/import_pages\", to: \"import_pages#index\"\n")
        .write(
            TEST,
            r##"require "test_helper"

class ImportPagesControllerTest < ActionDispatch::IntegrationTest
  APP = %(<link rel="modulepreload" href="https://x.dev/app.js?a=1&amp;b=2">)
  EDITOR = %(<link rel="modulepreload" href="https://x.dev/editor.js" integrity="sha384-abc+/=">)
  CHART = %(<link rel="modulepreload" href="https://x.dev/chart.js">)

  def part(name, following)
    response.body.split("[#{name}]").last.split("[#{following}]").first.strip
  end

  test "each entry point preloads its own pins" do
    get "/import_pages", params: { entry: "report" }
    map = part("inline", "preload")
    assert_equal ["application", "editor", "chart", "never", "query", "again", "sym", "q\\\"u", "widgets/both", "widgets", "widgets/special_index"], map.split("integrity").first.scan(/^    "(.+?)": /).flatten
    assert_includes map, %("application": "https://x.dev/app.js?a=1&b=2")
    assert_match %r{"widgets/both": "/assets/widgets/both/index[^"/]*\.js"}, map
    assert_includes map, %("query": "/assets/query.js?next=https://x.dev")
    assert map.end_with?(%(\n  },\n  "integrity": {\n    "https://x.dev/editor.js": "sha384-abc+/="\n  }\n}</script>))
    assert map.start_with?(%(<script type="importmap" data-turbo-track="reload">{))
    assert_equal [map, APP, %(<script type="module">import "application"</script>)].join("\n"), part("default", "admin")
    assert_equal [map, APP, EDITOR, CHART, %(<script type="module">import "admin"</script>)].join("\n"), part("admin", "chosen")
    assert_equal [map, APP, CHART, %(<script type="module">import "report"</script>)].join("\n"), part("chosen", "inline")
  end

  test "the parts of the import map" do
    get "/import_pages", params: { entry: "other" }
    assert_equal [part("inline", "preload"), APP, %(<script type="module">import "other"</script>)].join("\n"), part("chosen", "inline")
    assert_equal [APP, EDITOR, CHART].join("\n"), part("preload", "modules")
    assert_equal %(<script type="module">import "application"\nimport "editor"</script>), part("modules", "given")
    assert_equal %(<script type="importmap" data-turbo-track="reload">{}</script>), part("given", "once")
    assert_equal part("admin", "chosen"), part("once", "paths")
    assert_includes part("inline", "preload"), %("q\\"u": "data:text/javascript,1")
    assert_equal %(<link rel="modulepreload" href="/a.js">\n<link rel="modulepreload" href="/b.js?x=1&amp;y=2">), part("paths", "end")
  end
end
"##,
        )
}
