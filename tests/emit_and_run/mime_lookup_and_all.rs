//! End-to-end runtime verification for `Mime.[]` (`Mime[:json]`, `Mime[type]`)
//! and `Mime::ALL` (`Mime::AllType`) on CRuby and Spinel, including both
//! integration-test dispatch and the production HTTP dispatchers.

use super::emit_and_run;

const CONTROLLER: &str = r##"class MimeProbesController < ApplicationController
  def json_body
    render plain: '{"ok":true}', content_type: Mime[:json].to_s
  end

  def html_or_all
    fmt = request.format
    if request.get? && (request.format.html? || request.format == Mime::ALL)
      render plain: "accepted:#{request.format == Mime::ALL}:#{request.format.html?}:#{fmt.html?}:#{fmt.to_s}:#{fmt.symbol.inspect}"
    else
      render plain: "rejected:#{request.format == Mime::ALL}:#{request.format.html?}:#{fmt.html?}:#{fmt.to_s}:#{fmt.symbol.inspect}", status: :not_acceptable
    end
  end

  def negotiated
    respond_to do |format|
      format.html { render plain: "resp_html:#{request.format == Mime::ALL}" }
      format.json { render plain: "resp_json:#{request.format == Mime::ALL}" }
    end
  end

  def show
  end
end
"##;

const HELPER: &str = r##"module MimeProbesHelper
  def mime_all_tag
    "#{Mime::ALL.to_s}:#{Mime::ALL.all?}:#{Mime[:html]&.all?}"
  end
end
"##;

const VIEW: &str = "all_html=<%= Mime::ALL.html? %>|fmt_all=<%= request.format == Mime::ALL %>|fmt_html=<%= request.format.html? %>|fmt_str=<%= request.format.to_s %>|fmt_sym=<%= request.format.symbol.inspect %>|json=<%= Mime[:json].to_s %>|helper=<%= mime_all_tag %>\n";

const MODEL_METHODS: &str = r##"
  def self.mime_lookup_probe
    [
      Mime[:json].to_s,
      Mime["json"].to_s,
      Mime[:unknown].nil?,
      Mime[nil].nil?,
      Mime[Mime[:json]].to_s,
      Mime[Mime::ALL].to_s,
      Mime::ALL.to_s,
      Mime::ALL.html?,
      Mime::ALL.all?,
      Mime::ALL.json?,
    ]
  end
"##;

const CONTROLLER_TEST: &str = r##"require "test_helper"

class MimeProbesControllerTest < ActionDispatch::IntegrationTest
  test "Mime[:json] sets content_type" do
    get "/mime_probes/json_body"
    assert_response :success
    assert_equal "application/json", response.media_type
    assert_equal '{"ok":true}', response.body
  end

  test "request.format.html? || request.format == Mime::ALL across Accept headers" do
    get "/mime_probes/html_or_all", headers: { "Accept" => "text/html" }
    assert_response :success
    assert_equal "accepted:false:true:true:text/html::html", response.body

    get "/mime_probes/html_or_all", headers: { "Accept" => "*/*" }
    assert_response :success
    assert_equal "accepted:true:false:false:*/*:nil", response.body

    get "/mime_probes/html_or_all", headers: { "Accept" => "application/json" }
    assert_response :not_acceptable
    assert_equal "rejected:false:false:false:application/json::json", response.body
  end

  test "erb view renders Mime::ALL and request.format == Mime::ALL" do
    get "/mime_probes/show", headers: { "Accept" => "text/html" }
    assert_response :success
    assert_includes response.body, "all_html=true|fmt_all=false|fmt_html=true|fmt_str=text/html|fmt_sym=:html|json=application/json|helper=*/*:true:false"

    get "/mime_probes/show", headers: { "Accept" => "*/*" }
    assert_response :success
    assert_includes response.body, "all_html=true|fmt_all=true|fmt_html=false|fmt_str=*/*|fmt_sym=nil|json=application/json|helper=*/*:true:false"
  end
end
"##;

const SEMANTICS_SCRIPT: &str = r##"
raise "is_a?(Mime::Type)" unless Mime::ALL.is_a?(Mime::Type)
raise "is_a?(Mime::AllType)" unless Mime::ALL.is_a?(Mime::AllType)
raise "to_s" unless Mime::ALL.to_s == "*/*"
raise "to_str" unless Mime::ALL.to_str == "*/*"
raise "ref" unless Mime::ALL.ref == "*/*"
raise "symbol" unless Mime::ALL.symbol.nil?
raise "to_sym" unless Mime::ALL.to_sym.nil?
raise "all?" unless Mime::ALL.all? == true
raise "html?" unless Mime::ALL.html? == true
raise "json?" unless Mime::ALL.json? == false
raise "frozen?" unless Mime::ALL.frozen? == false

html = Mime[:html]
json = Mime[:json]
raise "Mime[:html].all?" unless html.all? == false
raise "Mime[:json].all?" unless json.all? == false
star = Mime::Type.lookup("*/*")
raise "lookup('*/*').all?" unless star.all? == false
raise "lookup('*/*').html?" unless star.html? == false

raise 'ALL == "*/*"' unless (Mime::ALL == "*/*") == true
raise "ALL == :all" unless (Mime::ALL == :all) == false
raise "ALL == :html" unless (Mime::ALL == :html) == false
raise 'ALL == "html"' unless (Mime::ALL == "html") == false
raise "ALL == ALL" unless (Mime::ALL == Mime::ALL) == true
raise "ALL == lookup('*/*')" unless (Mime::ALL == star) == true
raise "lookup('*/*') == ALL" unless (star == Mime::ALL) == true
raise "ALL == Mime[:html]" unless (Mime::ALL == html) == false
raise "Mime[:html] == ALL" unless (html == Mime::ALL) == false

raise "Mime['json']" unless Mime["json"].to_s == "application/json"
raise "Mime[:unknown]" unless Mime[:unknown].nil?
raise "Mime[nil]" unless Mime[nil].nil?
raise "Mime[:all]" unless Mime[:all].nil?
raise "Mime['*/*']" unless Mime["*/*"].nil?
raise "Mime[Mime[:json]] equality" unless Mime[json] == json
raise "Mime[Mime::ALL] identity" unless Mime[Mime::ALL].equal?(Mime::ALL)
raise "Mime[lookup('*/*')].all?" unless Mime[star].all? == false
raise "Mime[lookup('*/*')].html?" unless Mime[star].html? == false
raise "Mime[lookup('*/*')] equality" unless Mime[star] == star

probe = Article.mime_lookup_probe
expected = ["application/json", "application/json", true, true, "application/json", "*/*", "*/*", true, true, false]
raise "probe mismatch: #{probe.inspect}" unless probe == expected
puts "mime_lookup_and_all semantics passed"
"##;

const CRUBY_SINGLETON_CHECK: &str = r##"
raise "CRuby overlay must preserve cached frozen singleton" unless Mime[:json].equal?(Mime::Type.lookup("application/json"))
raise "Mime[Mime[:json]] must preserve cached frozen singleton" unless Mime[Mime[:json]].equal?(Mime::Type.lookup("application/json"))
puts "cruby singleton caching passed"
"##;

const CRUBY_RACK_DISPATCH_SCRIPT: &str = r##"
def rack_get(path, accept = :omit)
  env = {
    "REQUEST_METHOD" => "GET",
    "PATH_INFO" => path,
    "QUERY_STRING" => "",
    "HTTP_HOST" => "localhost",
    "REMOTE_ADDR" => "127.0.0.1",
    "rack.input" => StringIO.new(""),
  }
  env["HTTP_ACCEPT"] = accept unless accept == :omit
  status, headers, body = Main.run_rack(env)
  [status, headers, body.join]
end

[
  ["*/*",                    200, "accepted:true:false:false:*/*:nil"],
  ["*/*;q=0.8",              200, "accepted:true:false:false:*/*:nil"],
  ["text/html",              200, "accepted:false:true:true:text/html::html"],
  [:omit,                    200, "accepted:false:true:true:text/html::html"],
  ["",                       200, "accepted:false:true:true:text/html::html"],
  ["text/html, */*",         200, "accepted:false:true:true:text/html::html"],
  ["*/*;q=0.5, text/html",   200, "accepted:false:true:true:text/html::html"],
  ["application/json",       406, "rejected:false:false:false:application/json::json"],
].each do |accept, want_status, want_body|
  status, _headers, body = rack_get("/mime_probes/html_or_all", accept)
  raise "html_or_all (#{accept.inspect}): got #{[status, body].inspect}, want #{[want_status, want_body].inspect}" unless status == want_status && body == want_body
end

# Implicit view rendering preserves default html template lookup while exposing `request.format == Mime::ALL`.
[
  ["*/*",       "all_html=true|fmt_all=true|fmt_html=false|fmt_str=*/*|fmt_sym=nil|json=application/json|helper=*/*:true:false"],
  ["text/html", "all_html=true|fmt_all=false|fmt_html=true|fmt_str=text/html|fmt_sym=:html|json=application/json|helper=*/*:true:false"],
  [:omit,       "all_html=true|fmt_all=false|fmt_html=true|fmt_str=text/html|fmt_sym=:html|json=application/json|helper=*/*:true:false"],
].each do |accept, want_fragment|
  status, _headers, body = rack_get("/mime_probes/show", accept)
  raise "show (#{accept.inspect}): status=#{status} body=#{body.inspect}" unless status == 200 && body.include?(want_fragment)
end

# `respond_to` negotiation and `Vary: Accept` remain unchanged for bare `Accept: */*`.
status, headers, body = rack_get("/mime_probes/negotiated", "*/*")
vary = (headers["vary"] || headers["Vary"]).to_s
raise "negotiated (*/*): status=#{status} vary=#{vary.inspect} body=#{body.inspect}" unless status == 200 && body == "resp_html:true" && vary.include?("Accept")

status, headers, body = rack_get("/mime_probes/json_body", "*/*")
ct = (headers["content-type"] || headers["Content-Type"]).to_s
raise "json_body: status=#{status} ct=#{ct.inspect} body=#{body.inspect}" unless status == 200 && ct.start_with?("application/json") && body == '{"ok":true}'

puts "cruby production rack dispatcher passed"
"##;

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/mime_probes/json_body\", to: \"mime_probes#json_body\"\n  get \"/mime_probes/html_or_all\", to: \"mime_probes#html_or_all\"\n  get \"/mime_probes/negotiated\", to: \"mime_probes#negotiated\"\n  get \"/mime_probes/show\", to: \"mime_probes#show\"\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            &format!("class Article < ApplicationRecord\n{MODEL_METHODS}"),
        )
        .write("app/controllers/mime_probes_controller.rb", CONTROLLER)
        .write("app/helpers/mime_probes_helper.rb", HELPER)
        .write("app/views/mime_probes/show.html.erb", VIEW)
        .write("test/controllers/mime_probes_controller_test.rb", CONTROLLER_TEST)
}

#[test]
fn mime_lookup_and_all_runtime_and_controller_cruby() {
    app()
        .run_test_frozen("test/controllers/mime_probes_controller_test.rb")
        .assert_passes();

    let script = format!("{SEMANTICS_SCRIPT}\n{CRUBY_SINGLETON_CHECK}");
    let run = app().run_ruby(&script);
    run.assert_passes();
    assert!(
        run.stdout.contains("mime_lookup_and_all semantics passed"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.contains("cruby singleton caching passed"),
        "{}",
        run.stdout
    );
}

#[test]
fn mime_lookup_and_all_production_dispatcher_cruby() {
    let run = app().run_ruby(CRUBY_RACK_DISPATCH_SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("cruby production rack dispatcher passed"),
        "{}",
        run.stdout
    );
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn mime_lookup_and_all_runtime_and_controller_spinel() {
    app()
        .run_spin_test("test/controllers/mime_probes_controller_test.rb")
        .assert_passes();

    let run = app().run_spinel(SEMANTICS_SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("mime_lookup_and_all semantics passed"),
        "{}",
        run.stdout
    );
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn mime_lookup_and_all_production_dispatcher_spinel() {
    let tree = app().native_http_tree();
    let server = super::native_http::Server::start(&tree);

    for (headers, want_status, want_body) in [
        (&[("Accept", "*/*")][..], 200u16, "accepted:true:false:false:*/*:nil"),
        (&[("Accept", "*/*;q=0.8")][..], 200, "accepted:true:false:false:*/*:nil"),
        (&[("Accept", "text/html")][..], 200, "accepted:false:true:true:text/html::html"),
        (&[][..], 200, "accepted:false:true:true:text/html::html"),
        (&[("Accept", "text/html, */*")][..], 200, "accepted:false:true:true:text/html::html"),
        (&[("Accept", "*/*;q=0.5, text/html")][..], 200, "accepted:false:true:true:text/html::html"),
        (&[("Accept", "application/json")][..], 406, "rejected:false:false:false:application/json::json"),
    ] {
        let res = server.get_with_headers("/mime_probes/html_or_all", headers);
        assert_eq!(
            (res.status, res.body.as_str()),
            (want_status, want_body),
            "html_or_all {headers:?}\n{}",
            server.log()
        );
    }

    let show_all = server.get_with_headers("/mime_probes/show", &[("Accept", "*/*")]);
    assert_eq!(show_all.status, 200, "{}", server.log());
    assert!(
        show_all.body.contains("all_html=true|fmt_all=true|fmt_html=false|fmt_str=*/*|fmt_sym=nil|json=application/json|helper=*/*:true:false"),
        "show (*/*): {}\n{}",
        show_all.body,
        server.log()
    );

    let show_omitted = server.get("/mime_probes/show");
    assert_eq!(show_omitted.status, 200, "{}", server.log());
    assert!(
        show_omitted.body.contains("all_html=true|fmt_all=false|fmt_html=true|fmt_str=text/html|fmt_sym=:html|json=application/json|helper=*/*:true:false"),
        "show (omitted Accept): {}\n{}",
        show_omitted.body,
        server.log()
    );

    let negotiated = server.get_with_headers("/mime_probes/negotiated", &[("Accept", "*/*")]);
    assert_eq!(
        (negotiated.status, negotiated.body.as_str()),
        (200, "resp_html:true"),
        "{}",
        server.log()
    );
    assert!(
        negotiated.headers.get("vary").is_some_and(|v| v.contains("Accept")),
        "negotiated (*/*) Vary header missing Accept: {:?}\n{}",
        negotiated.headers,
        server.log()
    );
}
