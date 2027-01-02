//! `OpenURI::HTTPError`, `OpenURI::HTTPRedirect`, and
//! `OpenURI::TooManyRedirects`, plus `require "open-uri"` for the Ruby family
//! (CRuby and JRuby). Spinel and all strict targets do not ship `open-uri` and
//! refuse the three exception classes as `bundled_constant`. Bare `OpenURI` and
//! all unmodeled `OpenURI` APIs remain rejected on every target.

use std::path::Path;

use roundhouse::project::BuildTarget;

use super::emit_and_run;

fn collect_rb_files(dir: &Path, out: &mut Vec<(String, String)>) {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|ext| ext == "rb") {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                out.push((rel, content));
            }
        }
    }
    walk(dir, dir, out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
}

fn any_rb_requires_open_uri(dir: &Path) -> bool {
    let mut files = Vec::new();
    collect_rb_files(dir, &mut files);
    files.iter().any(|(_, content)| {
        content
            .lines()
            .any(|line| line.trim_start().starts_with("require \"open-uri\""))
    })
}

const FETCHER_WITH_REQUIRE: &str = r#"require "open-uri"

class OpenUriFetcher
  class CustomHttpError < OpenURI::HTTPError
  end

  def self.retryable?(error)
    return false unless error.is_a?(OpenURI::HTTPError)
    error.io.respond_to?(:status) ? error.io.status.first.to_i >= 500 : false
  end

  def self.rescue_http(err)
    raise err
  rescue OpenURI::HTTPError => e
    [e.class.name, e.message, e.io.status]
  end

  def self.rescue_redirect(io, uri)
    raise OpenURI::HTTPRedirect.new("302 Found", io, uri)
  rescue OpenURI::HTTPRedirect => e
    [e.class.name, e.message, e.io.status, e.uri]
  end

  def self.rescue_too_many(io)
    raise OpenURI::TooManyRedirects.new("too many", io)
  rescue OpenURI::HTTPError => e
    [e.class.name, e.message, e.io.status]
  end

  def self.rescue_custom(io)
    raise CustomHttpError.new("503 Service Unavailable", io)
  rescue OpenURI::HTTPError => e
    [e.class.name, e.message, e.io.status]
  end

  def self.rescue_as_standard(io)
    raise OpenURI::HTTPError.new("404 Not Found", io)
  rescue StandardError => e
    [e.is_a?(OpenURI::HTTPError), e.message]
  end

  def self.raise_one_arg
    raise OpenURI::HTTPError, "404"
  end
end
"#;

#[test]
fn open_uri_errors_run_on_ruby() {
    let run = emit_and_run::real_blog()
        .write("app/models/open_uri_fetcher.rb", FETCHER_WITH_REQUIRE)
        .run_ruby(
            r##"
FakeIO = Struct.new(:status)
io404 = FakeIO.new(["404", "Not Found"])
io503 = FakeIO.new(["503", "Service Unavailable"])
io302 = FakeIO.new(["302", "Found"])
dest = URI("https://example.com/next")

http_err = OpenURI::HTTPError.new("404 Not Found", io404)
server_err = OpenURI::HTTPError.new("503 Service Unavailable", io503)
redir_err = OpenURI::HTTPRedirect.new("302 Found", io302, dest)
too_many_err = OpenURI::TooManyRedirects.new("too many", io302)

got_http = OpenUriFetcher.rescue_http(http_err)
raise got_http.inspect unless got_http == ["OpenURI::HTTPError", "404 Not Found", ["404", "Not Found"]]

got_redir_as_http = OpenUriFetcher.rescue_http(redir_err)
raise got_redir_as_http.inspect unless got_redir_as_http == ["OpenURI::HTTPRedirect", "302 Found", ["302", "Found"]]

got_too_many_as_http = OpenUriFetcher.rescue_http(too_many_err)
raise got_too_many_as_http.inspect unless got_too_many_as_http == ["OpenURI::TooManyRedirects", "too many", ["302", "Found"]]

got_redir = OpenUriFetcher.rescue_redirect(io302, dest)
raise got_redir.inspect unless got_redir == ["OpenURI::HTTPRedirect", "302 Found", ["302", "Found"], dest]

got_too_many = OpenUriFetcher.rescue_too_many(io302)
raise got_too_many.inspect unless got_too_many == ["OpenURI::TooManyRedirects", "too many", ["302", "Found"]]

got_custom = OpenUriFetcher.rescue_custom(io503)
raise got_custom.inspect unless got_custom == ["OpenUriFetcher::CustomHttpError", "503 Service Unavailable", ["503", "Service Unavailable"]]

raise "expected 503 retryable" unless OpenUriFetcher.retryable?(server_err) == true
raise "expected 404 not retryable" unless OpenUriFetcher.retryable?(http_err) == false
raise "expected StandardError not retryable" unless OpenUriFetcher.retryable?(StandardError.new("boom")) == false

got_std = OpenUriFetcher.rescue_as_standard(io404)
raise got_std.inspect unless got_std == [true, "404 Not Found"]

raised_arg_error = false
begin
  OpenUriFetcher.raise_one_arg
rescue ArgumentError
  raised_arg_error = true
end
raise "expected raise OpenURI::HTTPError, '404' to raise ArgumentError" unless raised_arg_error
"##,
        );
    run.assert_passes();
}

#[test]
fn open_uri_required_only_in_config_application_runs_on_ruby() {
    let run = emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "require \"rails/all\"\n",
            "require \"rails/all\"\nrequire \"open-uri\"\n",
        )
        .write(
            "app/models/open_uri_fetcher.rb",
            r#"class OpenUriFetcher
  def self.catch_error(io)
    raise OpenURI::HTTPError.new("502 Bad Gateway", io)
  rescue OpenURI::HTTPError => e
    [e.message, e.io.status]
  end
end
"#,
        )
        .run_ruby(
            r##"
FakeIO = Struct.new(:status)
got = OpenUriFetcher.catch_error(FakeIO.new(["502", "Bad Gateway"]))
raise got.inspect unless got == ["502 Bad Gateway", ["502", "Bad Gateway"]]
"##,
        );
    run.assert_passes();
}

#[test]
fn open_uri_patch_in_lib_with_config_application_require_runs_on_ruby() {
    let run = emit_and_run::real_blog()
        .edit(
            "config/application.rb",
            "require \"rails/all\"\n",
            "require \"rails/all\"\nrequire \"open-uri\"\nrequire_relative \"../lib/core_ext/open_uri_patch\"\n",
        )
        .edit(
            "config/application.rb",
            "config.autoload_lib(ignore: %w[assets tasks])",
            "config.autoload_lib(ignore: %w[assets tasks core_ext])",
        )
        .write(
            "lib/core_ext/open_uri_patch.rb",
            r#"module OpenURI
  def self.redirectable?(_from, _to)
    true
  end
end
"#,
        )
        // Loaded after `lib/core_ext/open_uri_patch.rb` (required via `require_relative`
        // in `config/application.rb`), pinning that the patch file requires `open-uri`
        // before reopening `module OpenURI` so a later file's `require "open-uri"` does
        // not overwrite `OpenURI.redirectable?`.
        .write(
            "app/models/url_fetcher.rb",
            r#"class UrlFetcher
  def self.catch_error(io)
    raise OpenURI::HTTPError.new("404 Not Found", io)
  rescue OpenURI::HTTPError => e
    [e.message, e.io.status]
  end
end
"#,
        )
        .run_ruby(
            r##"
FakeIO = Struct.new(:status)
got = UrlFetcher.catch_error(FakeIO.new(["404", "Not Found"]))
raise got.inspect unless got == ["404 Not Found", ["404", "Not Found"]]
# Unpatched CRuby returns nil for an HTTPS -> HTTP downgrade.
downgrade = OpenURI.redirectable?(URI("https://a.example"), URI("http://b.example"))
raise "expected patched redirectable? == true, got #{downgrade.inspect}" unless downgrade == true
"##,
        );
    run.assert_passes();

    // Confirm the emitted program carries the patch file and requires open-uri
    // before opening `module OpenURI`.
    let mut emitted_files = Vec::new();
    collect_rb_files(&run.emitted, &mut emitted_files);
    let patch = emitted_files
        .iter()
        .find(|(_, content)| content.contains("def self.redirectable?"))
        .expect("emitted tree must carry the OpenURI.redirectable? patch");
    let req_at = patch
        .1
        .find("require \"open-uri\"")
        .expect("patch file must require open-uri before reopening module OpenURI");
    let mod_at = patch
        .1
        .find("module OpenURI")
        .expect("patch file must open module OpenURI");
    assert!(req_at < mod_at, "require must precede module OpenURI in {}", patch.0);
}

#[test]
fn open_uri_lazy_require_and_defined_const_work_on_ruby() {
    let run = emit_and_run::real_blog()
        .write(
            "app/models/lazy_open_uri_probe.rb",
            r#"class LazyOpenUriProbe
  def self.before
    defined?(OpenURI::HTTPError)
  end

  def self.load_and_name
    require "open-uri"
    [defined?(OpenURI::HTTPError), OpenURI::HTTPError.name]
  end
end
"#,
        )
        .run_ruby(
            r##"
raise "open-uri preloaded" unless $LOADED_FEATURES.none? { |f| f.end_with?("/open-uri.rb") }
before = LazyOpenUriProbe.before
raise "expected nil before lazy require, got #{before.inspect}" unless before.nil?
after = LazyOpenUriProbe.load_and_name
raise "expected constant after lazy require, got #{after.inspect}" unless after == ["constant", "OpenURI::HTTPError"]
"##,
        );
    run.assert_passes();
}

#[test]
fn unmodeled_open_uri_constructs_remain_rejected() {
    // Use a model subclass (`< ApplicationRecord`) so full `diagnose_expr`
    // method-dispatch checks run alongside constant and mixin checks (e.g.,
    // `URI.open` fails with `send_dispatch_failed` on known `URI`).
    let cases = [
        (
            "OpenURI.open_uri",
            "require \"open-uri\"\nclass OpenUriProbe < ApplicationRecord\n  self.table_name = \"articles\"\n  def self.go\n    OpenURI.open_uri(\"https://example.com\")\n  end\nend\n",
        ),
        (
            "include OpenURI",
            "require \"open-uri\"\nclass OpenUriProbe < ApplicationRecord\n  self.table_name = \"articles\"\n  include OpenURI\nend\n",
        ),
        (
            "URI.open",
            "require \"open-uri\"\nclass OpenUriProbe < ApplicationRecord\n  self.table_name = \"articles\"\n  def self.go\n    URI.open(\"https://example.com\")\n  end\nend\n",
        ),
        (
            "OpenURI::Meta",
            "require \"open-uri\"\nclass OpenUriProbe < ApplicationRecord\n  self.table_name = \"articles\"\n  def self.go\n    OpenURI::Meta\n  end\nend\n",
        ),
        (
            "OpenURI::Buffer",
            "require \"open-uri\"\nclass OpenUriProbe < ApplicationRecord\n  self.table_name = \"articles\"\n  def self.go\n    OpenURI::Buffer\n  end\nend\n",
        ),
    ];

    for (label, source) in cases {
        let errors = emit_and_run::real_blog()
            .write("app/models/open_uri_probe.rb", source)
            .check_errors();
        assert!(
            !errors.is_empty(),
            "expected `{label}` to remain rejected by check, but got no errors"
        );
    }
}

#[test]
fn open_uri_errors_are_reported_where_absent() {
    use BuildTarget::*;

    let overlay = || {
        emit_and_run::real_blog().write(
            "app/models/open_uri_errors_probe.rb",
            r#"require "open-uri"

class OpenUriErrorsProbe
  def self.all_three
    [OpenURI::HTTPError, OpenURI::HTTPRedirect, OpenURI::TooManyRedirects]
  end
end
"#,
        )
    };

    for target in [Spinel, Rust, Typescript, Go, Python, CSharp, Kotlin, Swift, Elixir, Crystal] {
        let (emitted, _app, errors) = overlay().emit_with_app(target);
        for cls in ["OpenURI::HTTPError", "OpenURI::HTTPRedirect", "OpenURI::TooManyRedirects"] {
            assert!(
                errors.iter().any(|d| d.message.contains("bundled_constant") && d.message.contains(cls)),
                "{target:?}: expected bundled_constant refusal for {cls}; got: {errors:#?}"
            );
        }
        if target == Spinel {
            assert!(
                !any_rb_requires_open_uri(&emitted),
                "Spinel emitted files must not contain `require \"open-uri\"`"
            );
        }
    }

    for target in [Ruby, Jruby] {
        let (emitted, _app, errors) = overlay().emit_with_app(target);
        assert!(
            errors.is_empty(),
            "{target:?}: expected zero errors; got: {errors:#?}"
        );
        assert!(
            any_rb_requires_open_uri(&emitted),
            "{target:?}: expected emitted files to contain `require \"open-uri\"`"
        );
    }
}

#[test]
fn app_defined_open_uri_is_not_refused_or_required() {
    use BuildTarget::*;

    let overlay = || {
        emit_and_run::real_blog()
            .write(
                "app/models/open_uri.rb",
                r#"module OpenURI
  class HTTPError < StandardError
  end
end
"#,
            )
            .write(
                "app/models/custom_fetcher.rb",
                r#"class CustomFetcher
  def self.build_and_rescue
    raise OpenURI::HTTPError.new("one arg")
  rescue OpenURI::HTTPError => e
    e.message
  end
end
"#,
            )
    };

    for target in [Spinel, Rust, Typescript, Go, Python, CSharp, Kotlin, Swift, Elixir, Crystal] {
        let (_emitted, _app, errors) = overlay().emit_with_app(target);
        assert!(
            !errors.iter().any(|d| d.message.contains("bundled_constant") && d.message.contains("OpenURI")),
            "{target:?}: app-defined OpenURI::HTTPError must not be refused as bundled_constant; got: {errors:#?}"
        );
    }

    let (emitted, _app, errors) = overlay().emit_with_app(Ruby);
    assert!(errors.is_empty(), "Ruby emit errors: {errors:#?}");
    assert!(
        !any_rb_requires_open_uri(&emitted),
        "Ruby emit must not inject `require \"open-uri\"` when the app defines OpenURI::HTTPError itself"
    );

    let run = overlay().run_ruby(
        r##"
raise "open-uri preloaded" unless $LOADED_FEATURES.none? { |f| f.end_with?("/open-uri.rb") }
got = CustomFetcher.build_and_rescue
raise "expected one arg, got #{got.inspect}" unless got == "one arg"
"##,
    );
    run.assert_passes();
}

#[test]
fn open_uri_skip_and_top_level_detection_edge_cases() {
    let base = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define do\nend\n")
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
    };

    // 1. A real production `class OpenURI` without `require "open-uri"` skips
    // injection so stdlib `module OpenURI` does not collide with `TypeError`.
    let (emitted, _app, errors) = base()
        .write("app/models/open_uri.rb", "class OpenURI\n  def self.tag = \"app\"\nend\n")
        .emit_with_app(BuildTarget::Ruby);
    assert!(errors.is_empty(), "class OpenURI errors: {errors:#?}");
    assert!(
        !any_rb_requires_open_uri(&emitted),
        "app-defined `class OpenURI` must not inject `require \"open-uri\"`"
    );

    // 2. Indented nested `module OpenURI` inside another namespace and
    // prefix-sharing `module OpenURIFoo` must not trigger `require "open-uri"`.
    let (emitted, _app, errors) = base()
        .write(
            "app/models/my_app.rb",
            "module MyApp\n  module OpenURI\n    def self.ping = :pong\n  end\nend\n",
        )
        .write(
            "app/models/open_uri_foo.rb",
            "module OpenURIFoo\n  def self.ping = :foo\nend\n",
        )
        .emit_with_app(BuildTarget::Ruby);
    assert!(errors.is_empty(), "nested/prefix errors: {errors:#?}");
    assert!(
        !any_rb_requires_open_uri(&emitted),
        "nested `MyApp::OpenURI` and `OpenURIFoo` must not inject `require \"open-uri\"`"
    );

    // 3. Compact `class OpenURI::HTTPError < StandardError` without an
    // app-defined `module OpenURI` still gets `require "open-uri"`.
    let (emitted, _app, errors) = base()
        .write(
            "app/models/http_error_ext.rb",
            "class OpenURI::HTTPError < StandardError\n  def self.marker = :ext\nend\n",
        )
        .emit_with_app(BuildTarget::Ruby);
    assert!(errors.is_empty(), "compact reopen errors: {errors:#?}");
    assert!(
        any_rb_requires_open_uri(&emitted),
        "compact `class OpenURI::HTTPError < StandardError` without `module OpenURI` must inject `require \"open-uri\"`"
    );

    // 4. Nested parentless reopen (`module OpenURI; class HTTPError; ...; end; end`)
    // without an explicit superclass still gets `require "open-uri"`.
    let (emitted, _app, errors) = base()
        .write(
            "app/models/open_uri_ext.rb",
            "module OpenURI\n  class HTTPError\n    def extra = 1\n  end\nend\n",
        )
        .emit_with_app(BuildTarget::Ruby);
    assert!(errors.is_empty(), "parentless nested reopen errors: {errors:#?}");
    assert!(
        any_rb_requires_open_uri(&emitted),
        "nested parentless `module OpenURI; class HTTPError` reopen must inject `require \"open-uri\"`"
    );

    // 5. A test-only double inside `test/` must not turn off `require "open-uri"`
    // for production code.
    let (emitted, _app, errors) = base()
        .write(
            "app/models/fetcher.rb",
            "class Fetcher\n  def self.check(e)\n    e.is_a?(OpenURI::HTTPError)\n  end\nend\n",
        )
        .write(
            "test/models/fetcher_test.rb",
            "require \"test_helper\"\n\nclass FetcherTest < ActiveSupport::TestCase\n  class OpenURI\n  end\n\n  test \"ok\" do\n    assert true\n  end\nend\n",
        )
        .emit_with_app(BuildTarget::Ruby);
    assert!(errors.is_empty(), "test double errors: {errors:#?}");
    let mut files = Vec::new();
    collect_rb_files(&emitted, &mut files);
    let fetcher = files
        .iter()
        .find(|(p, _)| p == "app/models/fetcher.rb")
        .expect("app/models/fetcher.rb emitted");
    assert!(
        fetcher.1.contains("require \"open-uri\""),
        "test-only double must not suppress `require \"open-uri\"` in production fetcher:\n{}",
        fetcher.1
    );
}
