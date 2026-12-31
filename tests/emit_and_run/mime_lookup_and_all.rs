//! End-to-end runtime verification for `Mime.[]` (`Mime[:json]`, `Mime[type]`)
//! and `Mime::ALL` (`Mime::AllType`) on CRuby and Spinel.

use super::emit_and_run;

const CONTROLLER: &str = r##"class MimeProbesController < ApplicationController
  def json_body
    render plain: '{"ok":true}', content_type: Mime[:json].to_s
  end

  def html_or_all
    fmt = request.format
    if request.get? && (request.format.html? || request.format == Mime::ALL)
      render plain: "accepted:#{request.format == Mime::ALL}:#{request.format.html?}:#{fmt.to_s}"
    else
      render plain: "rejected:#{request.format == Mime::ALL}:#{request.format.html?}:#{fmt.to_s}", status: :not_acceptable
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

const VIEW: &str = "all_html=<%= Mime::ALL.html? %>|fmt_all=<%= request.format == Mime::ALL %>|json=<%= Mime[:json].to_s %>|helper=<%= mime_all_tag %>\n";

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
    assert_equal "accepted:false:true:text/html", response.body

    get "/mime_probes/html_or_all", headers: { "Accept" => "*/*" }
    assert_response :success
    assert_equal "accepted:true:false:*/*", response.body

    get "/mime_probes/html_or_all", headers: { "Accept" => "application/json" }
    assert_response :not_acceptable
    assert_equal "rejected:false:false:application/json", response.body
  end

  test "erb view renders Mime::ALL and request.format == Mime::ALL" do
    get "/mime_probes/show", headers: { "Accept" => "text/html" }
    assert_response :success
    assert_includes response.body, "all_html=true|fmt_all=false|json=application/json|helper=*/*:true:false"

    get "/mime_probes/show", headers: { "Accept" => "*/*" }
    assert_response :success
    assert_includes response.body, "all_html=true|fmt_all=true|json=application/json|helper=*/*:true:false"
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
raise "Mime[Mime[:json]] identity" unless Mime[json].equal?(json)
raise "Mime[Mime::ALL] identity" unless Mime[Mime::ALL].equal?(Mime::ALL)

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

fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "  root \"articles#index\"\n",
            "  root \"articles#index\"\n  get \"/mime_probes/json_body\", to: \"mime_probes#json_body\"\n  get \"/mime_probes/html_or_all\", to: \"mime_probes#html_or_all\"\n  get \"/mime_probes/show\", to: \"mime_probes#show\"\n",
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
