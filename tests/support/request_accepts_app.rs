//! Shared app fixture and Rails-parity `Mime::Type.parse` / `request.accepts`
//! edge-case suite used by both `emit_and_run::request_accepts` (CRuby) and
//! `spinel_toolchain::request_accepts` (Spinel AOT).

use super::emit_and_run;

pub const TEST: &str = "test/controllers/docs_controller_test.rb";

const CONTROLLER: &str = r##"class DocsController < ApplicationController
  def index
    render plain: "docs:" + request.accepts.map { |t| t.nil? ? "nil" : t.to_s }.join(",")
  end

  def accepts_list
    render plain: request.accepts.map { |t| t.nil? ? "nil" : t.to_s }.join(",")
  end

  def cached
    first_list = request.accepts
    first_len = first_list.length
    first_list << Mime::Type.lookup("text/csv")
    second_list = request.accepts
    render plain: "#{first_len}:#{second_list.length}:#{second_list.last.to_s}"
  end
end
"##;

const CONTROLLER_TEST: &str = r##"require "test_helper"

class DocsControllerTest < ActionDispatch::IntegrationTest
  test "route constraint accepts html, xhtml, wildcard, and q-reordered headers" do
    get "/docs", headers: { "Accept" => "text/html" }
    assert_response :success
    assert_equal "docs:text/html", response.body

    get "/docs", headers: { "Accept" => "application/xhtml+xml" }
    assert_response :success
    assert_equal "docs:text/html", response.body

    get "/docs", headers: { "Accept" => "*/*" }
    assert_response :success
    assert_equal "docs:*/*", response.body

    get "/docs", headers: { "Accept" => "application/json;q=0.2, text/html;q=0.9" }
    assert_response :success
    assert_equal "docs:text/html,application/json", response.body
  end

  test "route constraint rejects json Accept with 404" do
    get "/docs", headers: { "Accept" => "application/json" }
    assert_response :not_found
  end

  test "malformed Accept header answers 406 on guarded and unguarded routes" do
    get "/docs", headers: { "Accept" => "text/html, foo" }
    assert_response :not_acceptable
    assert_equal "text/html; charset=utf-8", response.content_type

    get "/accepts/show", headers: { "Accept" => "text/html, foo" }
    assert_response :not_acceptable
    assert_equal "text/html; charset=utf-8", response.content_type
  end

  test "empty Accept falls back to content_mime_type" do
    get "/docs", headers: { "Accept" => "" }
    assert_response :not_found

    get "/docs", headers: { "Accept" => "", "Content-Type" => "text/html" }
    assert_response :success
    assert_equal "docs:text/html", response.body

    get "/accepts/show", headers: { "Accept" => "" }
    assert_response :success
    assert_equal "nil", response.body

    get "/accepts/show", headers: { "Accept" => "", "Content-Type" => "application/json; charset=utf-8" }
    assert_response :success
    assert_equal "application/json", response.body
  end

  test "request.accepts caches per Request instance" do
    get "/accepts/cached", headers: { "Accept" => "text/html" }
    assert_response :success
    assert_equal "1:2:text/csv", response.body
  end
end
"##;

pub const EDGE_CASE_SCRIPT: &str = r##"
raise "InvalidType must subclass Mime::Type::InvalidMimeType" unless ActionDispatch::Http::MimeNegotiation::InvalidType < Mime::Type::InvalidMimeType

star = Mime::Type.lookup("*/*")
raise "lookup('*/*') must stay unregistered" unless star.to_s == "*/*" && star.all? == false && star.html? == false

def assert_parse(header, expected)
  got = Mime::Type.parse(header).map { |t| t.to_s }
  raise "Mime::Type.parse(#{header.inspect}): got #{got.inspect}, want #{expected.inspect}" unless got == expected
end

def assert_parse_empty(header)
  got = Mime::Type.parse(header)
  raise "Mime::Type.parse(#{header.inspect}): expected [], got #{got.map { |t| t.to_s }.inspect}" unless got.empty?
end

# Rails integration default (actionpack integration.rb)
assert_parse(
  "text/xml,application/xml,application/xhtml+xml,text/html;q=0.9,text/plain;q=0.8,image/png,*/*;q=0.5",
  ["text/html", "application/xml", "image/png", "text/plain", "*/*"]
)

# Rails XHR default
assert_parse(
  "text/javascript, text/html, application/xml, text/xml, */*",
  ["text/javascript", "text/html", "application/xml", "*/*"]
)

# Browser Accept with q=0.9 xml
assert_parse(
  "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,image/apng,*/*;q=0.8",
  ["text/html", "image/webp", "image/apng", "application/xml", "*/*"]
)

# text/xml with higher q than application/xml
assert_parse(
  "text/xml;q=0.9, application/json;q=0.8, application/xml;q=0.5",
  ["application/xml", "application/json"]
)

# text/xml alone (renamed without running the +xml swap loop)
assert_parse(
  "text/xml, application/rss+xml",
  ["application/xml", "application/rss+xml"]
)

# +xml swap (swap, not insert)
assert_parse(
  "application/xml, text/html, application/rss+xml",
  ["application/rss+xml", "text/html", "application/xml"]
)

# Multiple +xml swaps
assert_parse(
  "application/xml, text/html, application/rss+xml, application/atom+xml",
  ["application/rss+xml", "text/html", "application/atom+xml", "application/xml"]
)

# q= edge cases
assert_parse("text/html;q=, application/json;q=0.5", ["text/html", "application/json"])
assert_parse("*/*, text/html;q=0.1", ["text/html", "*/*"])
assert_parse("*/*;level=1, text/html;q=0.5", ["*/*", "text/html"])
assert_parse("text/html;q=0.2;q=0.9, application/json;q=0.5", ["application/json", "text/html"])
assert_parse('text/html;q="0.8", application/json;q=0.9;level=1', ["application/json", "text/html"])

# String#to_f edge-case probes (Rails scores: inf=>0, nan=>0, 0x10=>0, 1_0=>1000, .5=>50)
assert_parse("text/html;q=inf, application/json;q=0.1", ["application/json", "text/html"])
assert_parse("text/html;q=nan, application/json;q=0.1", ["application/json", "text/html"])
assert_parse("text/html;q=0x10, application/json;q=0.1", ["application/json", "text/html"])
assert_parse("text/html;q=1_0, application/json;q=5", ["text/html", "application/json"])
assert_parse("text/html;q=.5, application/json;q=0.4, text/plain;q=0.6", ["text/plain", "text/html", "application/json"])

# Trailing stars (pinned to actionpack 8.1.3.1 + turbo-rails 2.0.23)
text_star = [
  "text/html", "text/plain", "text/javascript", "text/css", "text/calendar",
  "text/csv", "text/vcard", "text/vtt", "text/markdown", "application/xml",
  "application/x-yaml", "application/json", "text/vnd.turbo-stream.html"
]
app_star = [
  "text/html", "text/javascript", "application/xml", "application/rss+xml",
  "application/atom+xml", "application/x-yaml", "application/x-www-form-urlencoded",
  "application/json", "application/pdf", "application/zip", "application/gzip"
]
assert_parse("text/*", text_star)
assert_parse("  text/*; q=0.5  ", text_star)
assert_parse("application/*", app_star)
assert_parse("text/*;q=0.5, application/pdf", ["application/pdf"] + text_star)

# Quoted commas, non-ASCII UTF-8 parameters, and whitespace
assert_parse('text/html;a="b,c", application/json', ["text/html", "application/json"])
assert_parse('text/html;title="héllo,世界", application/json', ["text/html", "application/json"])
assert_parse("  text/html; q=0.5  ", ["text/html"])

# Blank / comma-only headers
assert_parse_empty("")
assert_parse_empty("   ")
assert_parse_empty(";q=0.5")
assert_parse_empty(" , , ")

# Invalid MIME types raise Mime::Type::InvalidMimeType
invalid_single_raised = false
begin
  Mime::Type.parse("foo")
rescue Mime::Type::InvalidMimeType
  invalid_single_raised = true
end
raise "expected InvalidMimeType for single invalid token" unless invalid_single_raised

invalid_multi_raised = false
begin
  Mime::Type.parse("text/html, foo")
rescue Mime::Type::InvalidMimeType
  invalid_multi_raised = true
end
raise "expected InvalidMimeType for multi invalid token" unless invalid_multi_raised

# Overflow q (must include a comma so the multi-entry path parses q=)
overflow_raised = false
begin
  Mime::Type.parse("text/html;q=1e400, application/json")
rescue RangeError
  overflow_raised = true
end
raise "expected RangeError for q=1e400" unless overflow_raised

# Performance: 20k+ expanded items (~65,000 items from 5,000 text/* entries)
big = +""
5000.times { big << "text/*," }
assert_parse(big, text_star)

# ActionDispatch::Request#accepts direct probes (shared Request.for seam)
req_empty = ActionDispatch::Request.for({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/docs" }, {})
empty_accepts = req_empty.accepts
raise "expected [nil], got #{empty_accepts.inspect}" unless empty_accepts.length == 1 && empty_accepts[0].nil?

req_ct = ActionDispatch::Request.for({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/docs", "HTTP_ACCEPT" => "   ", "CONTENT_TYPE" => "text/html; charset=utf-8" }, {})
ct_accepts = req_ct.accepts
raise "expected [text/html], got #{ct_accepts.inspect}" unless ct_accepts.length == 1 && !ct_accepts[0].nil? && ct_accepts[0].to_s == "text/html"

req_cache = ActionDispatch::Request.for({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/docs", "HTTP_ACCEPT" => "text/html" }, {})
cached_a = req_cache.accepts
cached_a << Mime::Type.lookup("text/csv")
cached_b = req_cache.accepts
raise "expected cached mutation" unless cached_b.length == 2 && cached_b[1].to_s == "text/csv"

req_bad = ActionDispatch::Request.for({ "REQUEST_METHOD" => "GET", "PATH_INFO" => "/docs", "HTTP_ACCEPT" => "text/html, foo" }, {})
invalid_type_raised = false
is_invalid_mime = false
begin
  req_bad.accepts
rescue ActionDispatch::Http::MimeNegotiation::InvalidType => e
  invalid_type_raised = true
  is_invalid_mime = e.is_a?(Mime::Type::InvalidMimeType)
end
raise "expected ActionDispatch::Http::MimeNegotiation::InvalidType" unless invalid_type_raised && is_invalid_mime

puts "request_accepts edge cases passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"docs\", to: \"docs#index\", constraints: ->(request) { %w[text/html application/xhtml+xml */*].include?(request.accepts.first.to_s) }\n  get \"accepts/show\", to: \"docs#accepts_list\"\n  get \"accepts/cached\", to: \"docs#cached\"\n",
        )
        .write("app/controllers/docs_controller.rb", CONTROLLER)
        .write(TEST, CONTROLLER_TEST)
}
