//! lobsters' Content-Security-Policy: the app's policy with a nonce generator (`script-src` only), and a stories
//! controller's `content_security_policy(only: :show)` whose `img-src` lambda reads `@story`. Every response carries the
//! header Rails' middleware writes, with the request's nonce on `script-src` and the same nonce in the layout's
//! `<script nonce=…>`; the lambda runs as the header is built, after the action set `@story`. `EXPECTED` is what Rails
//! 8.1.4 answers for the same app (`a_policy_and_its_nonce_match_rails`), each nonce written `N`.

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::emit_and_run;

const POLICY: &str = r#"Rails.application.configure do
  config.content_security_policy do |policy|
    policy.default_src :none
    policy.img_src :self, :data
    policy.script_src :self
  end

  config.content_security_policy_nonce_generator = ->(request) { SecureRandom.base64(16) }
  config.content_security_policy_nonce_directives = %w[script-src]
end
"#;

const CONTROLLER: &str = r#"class StoriesController < ApplicationController
  content_security_policy(only: :show) do |policy|
    policy.img_src :self, :data, -> { @story ? "https:" : "" }
  end

  def show
    @story = params[:id] == "1" ? "story" : nil
  end

  def index
  end
end
"#;

const LAYOUT: &str = "<html><head><script type=\"speculationrules\" nonce=\"<%= content_security_policy_nonce %>\">{}</script></head><body><%= yield %></body></html>\n";

fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/stories_controller.rb", CONTROLLER)
        .write("app/views/layouts/application.html.erb", LAYOUT)
        .write("app/views/stories/show.html.erb", "<p>show</p>\n")
        .write("app/views/stories/index.html.erb", "<p>index</p>\n")
        .write("config/application.rb", "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Probe\n  class Application < Rails::Application\n    config.load_defaults 8.1\n  end\nend\n")
        .write("config/initializers/content_security_policy.rb", POLICY)
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n")
        .write("app/models/story.rb", "class Story < ApplicationRecord\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\n  resources :stories, only: [:index, :show]\nend\n")
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define(version: 2026_01_01_000000) do\n  create_table \"stories\", force: :cascade do |t|\n    t.string \"title\"\n  end\nend\n",
        )
}

const EXPECTED: &str = "default-src 'none'; img-src 'self' data: https:; script-src 'self' 'nonce-N'\n\
default-src 'none'; img-src 'self' data: ; script-src 'self' 'nonce-N'\n\
default-src 'none'; img-src 'self' data:; script-src 'self' 'nonce-N'\n\
nonces differ\n";

/// `get(path)` answers `[header, body]`; each nonce must be the body's too, and a new one per request.
const ASSERTIONS: &str = r##"
nonces = []
answer = +""
["/stories/1", "/stories/2", "/stories"].each do |path|
  header, body = get(path)
  nonce = header[/'nonce-([^']+)'/, 1] or raise "no nonce in #{header.inspect}"
  raise "the layout's nonce is not the header's: #{body}" unless body.include?(%(nonce="#{nonce}"))
  nonces << nonce
  answer << header.sub(nonce, "N") << "\n"
end
answer << (nonces.uniq.length == 3 ? "nonces differ\n" : "nonces repeat\n")
print answer
"##;

const RACK_GET: &str = r#"def get(path)
  status, headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  raise "GET #{path} answered #{status}" unless status == 200
  text = +""
  body.each { |part| text << part }
  [headers["content-security-policy"].to_s, text]
end
"#;

#[test]
fn a_policy_its_nonce_and_a_controller_s_lambda_source_go_out_on_each_response() {
    let run = app().run_ruby(&format!("{RACK_GET}{ASSERTIONS}"));
    run.assert_passes();
    assert!(run.stdout.ends_with(EXPECTED), "{}", run.stdout);
}

/// Rails' middleware writes the header after a halted chain as after an
/// action: on the 403 of a parent's filter, and of an own one, which stays
/// in the chain beside an after filter.
#[test]
fn a_policy_goes_out_on_a_refusal_too() {
    let run = app()
        .write(
            "app/controllers/members_controller.rb",
            "class MembersController < ApplicationController\n  before_action :admit\n  after_action :count\n\n  private\n\n  def admit\n    head :forbidden unless params[:id] == \"1\"\n  end\n\n  def count\n    response.headers[\"X-Count\"] = \"1\"\n  end\nend\n",
        )
        .write(
            "app/controllers/halls_controller.rb",
            "class HallsController < MembersController\n  def show = render(plain: \"a hall\")\nend\n",
        )
        .write(
            "app/controllers/yards_controller.rb",
            "class YardsController < MembersController\n  before_action :close\n\n  def show = render(plain: \"a yard\")\n\n  private\n\n  def close\n    head :gone if params[:id] == \"1\"\n  end\nend\n",
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  resources :stories, only: [:index, :show]\n  resources :halls, only: :show\n  resources :yards, only: :show\nend\n",
        )
        .run_ruby(
            r##"%w[/halls/1 /halls/2 /yards/1 /yards/2].each do |path|
  status, headers, _body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  puts "#{path} #{status} #{headers["x-count"].inspect} #{headers["content-security-policy"].to_s.sub(/nonce-[^']+/, "N")}"
end
"##,
        );
    run.assert_passes();
    let policy = "default-src 'none'; img-src 'self' data:; script-src 'self' 'N'";
    let expected = format!("/halls/1 200 \"1\" {policy}\n/halls/2 403 nil {policy}\n/yards/1 410 nil {policy}\n/yards/2 403 nil {policy}\n");
    assert!(run.stdout.ends_with(&expected), "{}", run.stdout);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn a_policy_its_nonce_and_a_controller_s_lambda_source_go_out_on_each_response_on_spinel() {
    let run = app().run_spinel(&format!(
        r##"def get(path)
  id = path.split("/")[2]
  request = ActionDispatch::Request.new
  request.request_method = "GET"
  request.path = path
  request.query_string = ""
  ActionController::Current.request = request
  controller = StoriesController.new
  controller.request = request
  ActionController::Current.controller = controller
  controller.request_method = "GET"
  controller.params = id.nil? ? {{}} : {{ "id" => id }}
  controller.process_action(id.nil? ? :index : :show)
  [controller.headers["Content-Security-Policy"].to_s, controller.body]
end
{ASSERTIONS}"##
    ));
    run.assert_passes();
    assert!(run.stdout.ends_with(EXPECTED), "{}", run.stdout);
}

#[test]
fn a_policy_and_its_nonce_match_rails() {
    let root = std::env::temp_dir().join(format!("roundhouse_csp_oracle_{}", std::process::id()));
    for (path, content) in [
        ("app/views/layouts/application.html.erb", LAYOUT),
        ("app/views/stories/show.html.erb", "<p>show</p>\n"),
        ("app/views/stories/index.html.erb", "<p>index</p>\n"),
    ] {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).expect("create app directory");
        std::fs::write(file, content).expect("write app file");
    }
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let script = format!(
        r#"require {helper:?}
unless RailsOracle.available?("railties", "actionpack", "actionview")
  warn "skipping CSP oracle: #{{RailsOracle.label}} needs railties, actionpack and actionview"
  exit 77
end
RailsOracle.activate("railties", "actionpack", "actionview")
require "rails"
require "action_controller/railtie"
class CspOracle < Rails::Application
  config.root = {root:?}
  config.load_defaults 8.1
  config.eager_load = false
  config.hosts.clear
  config.logger = Logger.new(File::NULL)
  config.secret_key_base = "csp-oracle"
  routes.append {{ resources :stories, only: [:index, :show] }}
end
{POLICY}class ApplicationController < ActionController::Base
end
{CONTROLLER}CspOracle.initialize!
def get(path)
  response = Rack::MockRequest.new(CspOracle).get(path)
  raise "GET #{{path}} answered #{{response.status}}" unless response.status == 200
  [response.headers["content-security-policy"].to_s, response.body]
end
{ASSERTIONS}"#,
        root = root.display().to_string(),
    );
    let output = std::process::Command::new("ruby").args(["-e", &script]).output().expect("Rails oracle");
    let _ = std::fs::remove_dir_all(&root);
    if output.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&output.stderr).trim());
        return;
    }
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), EXPECTED);
}

/// Only the ruby family writes the header: elsewhere the policy is refused, not a class the runtime lacks called on every page.
#[test]
fn a_target_without_the_header_refuses_the_policy() {
    use roundhouse::project::BuildTarget;
    for target in [BuildTarget::Typescript, BuildTarget::Crystal, BuildTarget::Python] {
        let (_emitted, errors) = app().emit(target);
        for whose in ["the app's", "`StoriesController`'s"] {
            assert!(errors.iter().any(|e| e.contains("content_security_policy not supported") && e.contains(&format!("{whose} policy"))), "{target:?} {whose}: {errors:?}");
        }
    }
}

/// A concern-declared `content_security_policy` (even with no app initializer) is also refused on non-Ruby targets.
#[test]
fn a_target_without_the_header_refuses_a_concern_policy() {
    use roundhouse::project::BuildTarget;
    let overlay = || {
        emit_and_run::empty_app()
            .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
            .write(
                "app/controllers/concerns/strict_csp.rb",
                "module StrictCsp\n  extend ActiveSupport::Concern\n\n  included do\n    content_security_policy do |p|\n      p.default_src :self\n    end\n  end\nend\n",
            )
            .write(
                "app/controllers/pages_controller.rb",
                "class PagesController < ApplicationController\n  include StrictCsp\n\n  def show\n    render plain: \"ok\"\n  end\nend\n",
            )
            .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/page\", to: \"pages#show\"\nend\n")
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
    };
    for target in [BuildTarget::Typescript, BuildTarget::Crystal, BuildTarget::Python] {
        let (_emitted, errors) = overlay().emit(target);
        assert!(
            errors.iter().any(|e| e.contains("content_security_policy not supported") && e.contains("`PagesController`'s policy")),
            "{target:?}: {errors:?}"
        );
    }
}

const EXTENDED_POLICY: &str = r#"Rails.application.configure do
  config.content_security_policy do |policy|
    policy.default_src :self
    policy.script_src :self
  end
end
"#;

const EXTENDED_CONCERN_NARROW: &str = r#"module ScriptNarrowing
  extend ActiveSupport::Concern

  included do
    content_security_policy if: -> { content_security_policy? } do |policy|
      if sources = policy.directives["script-src"]
        policy.directives["script-src"] = sources - ["'self'"] + ["'sha256-narrowed'"]
      end
    end
  end
end
"#;

const EXTENDED_CONCERN_APPEND: &str = r#"module EvalExtension
  extend ActiveSupport::Concern

  included do
    content_security_policy do |p|
      p.script_src(*p.script_src, :unsafe_eval)
    end
  end
end
"#;

const EXTENDED_CONCERN_SCOPED: &str = r#"module ScopedDisable
  extend ActiveSupport::Concern

  included do
    content_security_policy false, only: :disabled
    content_security_policy only: :scoped do |p|
      p.frame_ancestors :none
    end
  end
end
"#;

const EXTENDED_CONTROLLERS: &[(&str, &str)] = &[
    (
        "app/controllers/disable_all_controller.rb",
        r#"class DisableAllController < ApplicationController
  content_security_policy false

  def show
    render plain: "off"
  end
end
"#,
    ),
    (
        "app/controllers/disable_child_block_controller.rb",
        r#"class DisableChildBlockController < DisableAllController
  content_security_policy do |policy|
    policy.default_src :none
  end

  def show
    render plain: "rebuilt"
  end
end
"#,
    ),
    (
        "app/controllers/disable_child_true_controller.rb",
        r#"class DisableChildTrueController < DisableAllController
  content_security_policy true

  def show
    render plain: "still_off"
  end
end
"#,
    ),
    (
        "app/controllers/guarded_disable_controller.rb",
        r#"class GuardedDisableController < ApplicationController
  content_security_policy false, only: :only_off
  content_security_policy false, except: :kept
  content_security_policy false, if: -> { params[:off] == "1" }
  content_security_policy false, unless: :keep_csp?

  def only_off = render(plain: "only_off")
  def kept = render(plain: "kept")
  def other = render(plain: "other")

  private

  def keep_csp?
    params[:drop] != "1"
  end
end
"#,
    ),
    (
        "app/controllers/directives_controller.rb",
        r#"class DirectivesController < ApplicationController
  content_security_policy only: :full do |policy|
    @ret_u = policy.upgrade_insecure_requests
    policy.default_src :self
    @ret_b = policy.block_all_mixed_content
    @ret_s = policy.sandbox
    @ret_sri = policy.require_sri_for(:script, "style")
    @ret_rep = policy.report_uri("/r1")
    @read_rep = policy.directives["report-uri"].dup
    policy.directives["report-uri"] << "/r2"
    policy.script_src(*policy.script_src, "sha256-abc", "sha1-raw")
    policy.style_src(*policy.style_src, :unsafe_inline)
  end

  content_security_policy only: :overwrite_order do |policy|
    policy.default_src false
    policy.script_src false
    policy.sandbox
    policy.default_src :self
    policy.sandbox "allow-scripts"
  end

  content_security_policy only: :empty_policy do |policy|
    policy.default_src false
    policy.script_src false
  end

  content_security_policy only: :bad_raw_report do |policy|
    policy.report_uri 123
  end

  content_security_policy only: :bad_raw_sandbox do |policy|
    policy.sandbox 123
  end

  content_security_policy only: :clear_sandbox do |policy|
    policy.sandbox "allow-scripts"
    policy.sandbox false
  end

  def full
    render plain: [@ret_u, @ret_b, @ret_s, @ret_sri, @ret_rep, @read_rep].inspect
  end

  def overwrite_order = render(plain: "ok")
  def empty_policy = render(plain: "empty")
  def bad_raw_report = render(plain: "never")
  def bad_raw_sandbox = render(plain: "never")
  def clear_sandbox = render(plain: "cleared")
end
"#,
    ),
    (
        "app/controllers/general_blocks_controller.rb",
        r#"class GeneralBlocksController < ApplicationController
  rescue_from StandardError do |_e|
    render plain: "rescued"
  end

  content_security_policy only: :locals_and_helpers do |policy|
    extra = extra_hosts.map { |u| "https://#{u}" }
    if allow_frames?
      policy.frame_ancestors :self, *extra
    else
      policy.frame_ancestors :none
    end
  end

  content_security_policy only: :next_guard do |policy|
    next if params[:skip] == "1"
    policy.img_src :self, :data
  end

  content_security_policy false, only: :next_with_false do |policy|
    next if params[:skip] == "1"
    policy.img_src :none
  end

  before_action only: :zero_param_mutation do
    request.content_security_policy = request.content_security_policy.dup
  end

  content_security_policy only: :zero_param_mutation do
    request.content_security_policy.script_src :unsafe_eval
  end

  content_security_policy only: :nil_restore do |policy|
    request.content_security_policy = nil
    policy.img_src :data
  end

  content_security_policy only: :mid_raise do |policy|
    policy.default_src :none
    raise "boom"
  end

  def locals_and_helpers = render(plain: "ok")
  def next_guard = render(plain: "ok")
  def next_with_false = render(plain: "ok")
  def zero_param_mutation = render(plain: "ok")
  def nil_restore = render(plain: "ok")
  def mid_raise = render(plain: "never")

  private

  def extra_hosts
    ["a.example", "b.example"]
  end

  def allow_frames?
    params[:frames] == "1"
  end
end
"#,
    ),
    (
        "app/controllers/dynamic_sources_controller.rb",
        r#"class DynamicSourcesController < ApplicationController
  content_security_policy only: :variants do |policy|
    policy.script_src :self, -> {
      case params[:mode]
      when "nil" then nil
      when "sym" then :unsafe_eval
      when "arr" then [:self, "https:"]
      when "empty" then ""
      when "hash" then "sha256-xyz"
      when "false" then false
      when "nested" then [[:self]]
      else "https://ok.example"
      end
    }
  end

  content_security_policy only: :conditional_lambda do |policy|
    if params[:dyn] == "1"
      policy.img_src :self, -> { params[:host] }
    end
  end

  def variants = render(plain: "ok")
  def conditional_lambda = render(plain: "ok")
end
"#,
    ),
    (
        "app/controllers/security_rescue_controller.rb",
        r#"class SecurityRescueController < ApplicationController
  rescue_from StandardError do |_e|
    render plain: "rescued"
  end

  content_security_policy only: :static_bad do |policy|
    policy.frame_ancestors params[:o]
  end

  content_security_policy only: :dynamic_bad do |policy|
    policy.img_src :self, -> { "a.com\nX-Evil: 1" }
  end

  content_security_policy only: :dynamic_false do |policy|
    policy.img_src :self, -> { false }
  end

  def static_bad = render(plain: "ok")
  def dynamic_bad = render(plain: "ok")
  def dynamic_false = render(plain: "ok")

  def action_raises
    raise "action boom"
  end
end
"#,
    ),
    (
        "app/controllers/concern_parent_controller.rb",
        r#"class ConcernParentController < ApplicationController
  include EvalExtension

  def show = render(plain: "parent")
end
"#,
    ),
    (
        "app/controllers/concern_child_controller.rb",
        r#"class ConcernChildController < ConcernParentController
  include EvalExtension

  def show = render(plain: "child")
end
"#,
    ),
    (
        "app/controllers/concern_mixed_controller.rb",
        r#"class ConcernMixedController < ApplicationController
  include ScriptNarrowing
  include ScopedDisable

  def normal = render(plain: "normal")
  def disabled = render(plain: "disabled")
  def scoped = render(plain: "scoped")
end
"#,
    ),
];

const EXTENDED_ROUTES: &str = r#"Rails.application.routes.draw do
  get "/disable_all", to: "disable_all#show"
  get "/disable_child_block", to: "disable_child_block#show"
  get "/disable_child_true", to: "disable_child_true#show"
  get "/guarded/only_off", to: "guarded_disable#only_off"
  get "/guarded/kept", to: "guarded_disable#kept"
  get "/guarded/other", to: "guarded_disable#other"
  get "/dir/full", to: "directives#full"
  get "/dir/overwrite_order", to: "directives#overwrite_order"
  get "/dir/empty_policy", to: "directives#empty_policy"
  get "/dir/bad_raw_report", to: "directives#bad_raw_report"
  get "/dir/bad_raw_sandbox", to: "directives#bad_raw_sandbox"
  get "/dir/clear_sandbox", to: "directives#clear_sandbox"
  get "/gen/locals", to: "general_blocks#locals_and_helpers"
  get "/gen/next", to: "general_blocks#next_guard"
  get "/gen/next_false", to: "general_blocks#next_with_false"
  get "/gen/zero_param", to: "general_blocks#zero_param_mutation"
  get "/gen/nil_restore", to: "general_blocks#nil_restore"
  get "/gen/mid_raise", to: "general_blocks#mid_raise"
  get "/dyn/variants", to: "dynamic_sources#variants"
  get "/dyn/cond", to: "dynamic_sources#conditional_lambda"
  get "/sec/static_bad", to: "security_rescue#static_bad"
  get "/sec/dynamic_bad", to: "security_rescue#dynamic_bad"
  get "/sec/dynamic_false", to: "security_rescue#dynamic_false"
  get "/sec/action_raises", to: "security_rescue#action_raises"
  get "/concern/parent", to: "concern_parent#show"
  get "/concern/child", to: "concern_child#show"
  get "/concern/normal", to: "concern_mixed#normal"
  get "/concern/disabled", to: "concern_mixed#disabled"
  get "/concern/scoped", to: "concern_mixed#scoped"
end
"#;

fn extended_app() -> emit_and_run::Overlay {
    let mut overlay = emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/concerns/script_narrowing.rb", EXTENDED_CONCERN_NARROW)
        .write("app/controllers/concerns/eval_extension.rb", EXTENDED_CONCERN_APPEND)
        .write("app/controllers/concerns/scoped_disable.rb", EXTENDED_CONCERN_SCOPED)
        .write("config/application.rb", "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Probe\n  class Application < Rails::Application\n    config.load_defaults 8.1\n  end\nend\n")
        .write("config/initializers/content_security_policy.rb", EXTENDED_POLICY)
        .write("config/routes.rb", EXTENDED_ROUTES)
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n");
    for (path, content) in EXTENDED_CONTROLLERS {
        overlay = overlay.write(path, content);
    }
    overlay
}

const EXTENDED_PROBE: &str = r##"
def probe(path, qs = "")
  status, headers, body = req(path, qs)
  key_present = headers.key?("content-security-policy")
  csp = key_present ? headers["content-security-policy"] : :ABSENT
  [status, csp, body]
rescue => e
  [:RAISE, e.class.name]
end

cases = [
  ["disable_all", "/disable_all", ""],
  ["disable_child_block", "/disable_child_block", ""],
  ["disable_child_true", "/disable_child_true", ""],
  ["guarded_only_off", "/guarded/only_off", ""],
  ["guarded_kept", "/guarded/kept", ""],
  ["guarded_kept_if_off", "/guarded/kept", "off=1"],
  ["guarded_kept_unless_drop", "/guarded/kept", "drop=1"],
  ["guarded_other", "/guarded/other", ""],
  ["dir_full", "/dir/full", ""],
  ["dir_overwrite_order", "/dir/overwrite_order", ""],
  ["dir_empty_policy", "/dir/empty_policy", ""],
  ["dir_bad_raw_report", "/dir/bad_raw_report", ""],
  ["dir_bad_raw_sandbox", "/dir/bad_raw_sandbox", ""],
  ["dir_clear_sandbox", "/dir/clear_sandbox", ""],
  ["gen_locals_off", "/gen/locals", ""],
  ["gen_locals_on", "/gen/locals", "frames=1"],
  ["gen_next_run", "/gen/next", ""],
  ["gen_next_skip", "/gen/next", "skip=1"],
  ["gen_next_false_run", "/gen/next_false", ""],
  ["gen_next_false_skip", "/gen/next_false", "skip=1"],
  ["gen_zero_param", "/gen/zero_param", ""],
  ["gen_nil_restore", "/gen/nil_restore", ""],
  ["gen_mid_raise", "/gen/mid_raise", ""],
  ["dyn_nil", "/dyn/variants", "mode=nil"],
  ["dyn_sym", "/dyn/variants", "mode=sym"],
  ["dyn_arr", "/dyn/variants", "mode=arr"],
  ["dyn_empty", "/dyn/variants", "mode=empty"],
  ["dyn_hash", "/dyn/variants", "mode=hash"],
  ["dyn_false", "/dyn/variants", "mode=false"],
  ["dyn_nested", "/dyn/variants", "mode=nested"],
  ["dyn_cond_off", "/dyn/cond", ""],
  ["dyn_cond_on", "/dyn/cond", "dyn=1&host=https://img.example"],
  ["sec_static_bad", "/sec/static_bad", "o=a.com;+script-src+*"],
  ["sec_dynamic_bad", "/sec/dynamic_bad", ""],
  ["sec_dynamic_false", "/sec/dynamic_false", ""],
  ["sec_action_raises", "/sec/action_raises", ""],
  ["concern_parent", "/concern/parent", ""],
  ["concern_child", "/concern/child", ""],
  ["concern_normal", "/concern/normal", ""],
  ["concern_disabled", "/concern/disabled", ""],
  ["concern_scoped", "/concern/scoped", ""],
]

cases.each do |label, path, qs|
  puts "#{label}: #{probe(path, qs).inspect}"
end
"##;

const EXTENDED_EXPECTED: &str = r#"disable_all: [200, :ABSENT, "off"]
disable_child_block: [200, "default-src 'none'", "rebuilt"]
disable_child_true: [200, :ABSENT, "still_off"]
guarded_only_off: [200, :ABSENT, "only_off"]
guarded_kept: [200, "default-src 'self'; script-src 'self'", "kept"]
guarded_kept_if_off: [200, :ABSENT, "kept"]
guarded_kept_unless_drop: [200, :ABSENT, "kept"]
guarded_other: [200, :ABSENT, "other"]
dir_full: [200, "default-src 'self'; upgrade-insecure-requests; block-all-mixed-content; sandbox; require-sri-for script style; report-uri /r1 /r2; script-src 'self' 'sha256-abc' sha1-raw; style-src 'unsafe-inline'", "[true, true, true, [:script, \"style\"], [\"/r1\", \"/r2\"], [\"/r1\"]]"]
dir_overwrite_order: [200, "sandbox allow-scripts; default-src 'self'", "ok"]
dir_empty_policy: [200, "", "empty"]
dir_bad_raw_report: [:RAISE, "RuntimeError"]
dir_bad_raw_sandbox: [:RAISE, "RuntimeError"]
dir_clear_sandbox: [200, "default-src 'self'; script-src 'self'", "cleared"]
gen_locals_off: [200, "default-src 'self'; script-src 'self'; frame-ancestors 'none'", "ok"]
gen_locals_on: [200, "default-src 'self'; script-src 'self'; frame-ancestors 'self' https://a.example https://b.example", "ok"]
gen_next_run: [200, "default-src 'self'; script-src 'self'; img-src 'self' data:", "ok"]
gen_next_skip: [200, "default-src 'self'; script-src 'self'", "ok"]
gen_next_false_run: [200, :ABSENT, "ok"]
gen_next_false_skip: [200, :ABSENT, "ok"]
gen_zero_param: [200, "default-src 'self'; script-src 'self'", "ok"]
gen_nil_restore: [200, "default-src 'self'; script-src 'self'; img-src data:", "ok"]
gen_mid_raise: [200, "default-src 'self'; script-src 'self'", "rescued"]
dyn_nil: [200, "default-src 'self'; script-src 'self'", "ok"]
dyn_sym: [200, "default-src 'self'; script-src 'self' 'unsafe-eval'", "ok"]
dyn_arr: [200, "default-src 'self'; script-src 'self' 'self' https:", "ok"]
dyn_empty: [200, "default-src 'self'; script-src 'self' ", "ok"]
dyn_hash: [200, "default-src 'self'; script-src 'self' 'sha256-xyz'", "ok"]
dyn_false: [:RAISE, "ArgumentError"]
dyn_nested: [:RAISE, "ArgumentError"]
dyn_cond_off: [200, "default-src 'self'; script-src 'self'", "ok"]
dyn_cond_on: [200, "default-src 'self'; script-src 'self'; img-src 'self' https://img.example", "ok"]
sec_static_bad: [:RAISE, "ActionDispatch::ContentSecurityPolicy::InvalidDirectiveError"]
sec_dynamic_bad: [:RAISE, "ActionDispatch::ContentSecurityPolicy::InvalidDirectiveError"]
sec_dynamic_false: [:RAISE, "ArgumentError"]
sec_action_raises: [200, "default-src 'self'; script-src 'self'", "rescued"]
concern_parent: [200, "default-src 'self'; script-src 'self' 'unsafe-eval'", "parent"]
concern_child: [200, "default-src 'self'; script-src 'self' 'unsafe-eval'", "child"]
concern_normal: [200, "default-src 'self'; script-src 'sha256-narrowed'", "normal"]
concern_disabled: [200, :ABSENT, "disabled"]
concern_scoped: [200, "default-src 'self'; script-src 'sha256-narrowed'; frame-ancestors 'none'", "scoped"]
"#;

#[test]
fn controller_and_concern_csp_directives_blocks_and_security_match_rails() {
    let script = format!(
        r#"def req(path, qs)
  status, headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => qs, "rack.input" => StringIO.new(""))
  text = +""
  body.each {{ |part| text << part }}
  [status, headers, text]
end
{EXTENDED_PROBE}"#
    );
    let run = extended_app().run_ruby(&script);
    run.assert_passes();
    assert!(run.stdout.ends_with(EXTENDED_EXPECTED), "got:\n{}\nexpected:\n{}", run.stdout, EXTENDED_EXPECTED);
}

#[test]
fn concern_csp_without_app_initializer_writes_header() {
    let run = emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write(
            "app/controllers/concerns/standalone_csp.rb",
            r#"module StandaloneCsp
  extend ActiveSupport::Concern

  included do
    content_security_policy do |p|
      p.default_src :none
      p.frame_ancestors :self
    end
  end
end
"#,
        )
        .write(
            "app/controllers/pages_controller.rb",
            "class PagesController < ApplicationController\n  include StandaloneCsp\n\n  def show\n    render plain: \"ok\"\n  end\nend\n",
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/page\", to: \"pages#show\"\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .run_ruby(
            r##"status, headers, _body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => "/page", "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
puts "#{status} #{headers["content-security-policy"].inspect}"
"##,
        );
    run.assert_passes();
    assert!(
        run.stdout.ends_with("200 \"default-src 'none'; frame-ancestors 'self'\"\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn extended_csp_semantics_match_live_rails_oracle() {
    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let mut controllers_rb = String::new();
    for (_path, src) in EXTENDED_CONTROLLERS {
        controllers_rb.push_str(src);
        controllers_rb.push('\n');
    }
    let script = format!(
        r##"require {helper:?}
unless RailsOracle.available?("railties", "actionpack", "actionview")
  warn "skipping extended CSP oracle: #{{RailsOracle.label}} needs railties, actionpack and actionview"
  exit 77
end
RailsOracle.activate("railties", "actionpack", "actionview")
require "rails"
require "action_controller/railtie"
class ExtendedCspOracle < Rails::Application
  config.load_defaults 8.1
  config.eager_load = false
  config.hosts.clear
  config.logger = Logger.new(File::NULL)
  config.secret_key_base = "extended-csp-oracle"
  config.action_dispatch.show_exceptions = :none
end
{EXTENDED_POLICY}
class ApplicationController < ActionController::Base
end
{EXTENDED_CONCERN_NARROW}
{EXTENDED_CONCERN_APPEND}
{EXTENDED_CONCERN_SCOPED}
{controllers_rb}
ExtendedCspOracle.initialize!
{EXTENDED_ROUTES}
def req(path, qs)
  url = qs.empty? ? path : "#{{path}}?#{{qs}}"
  response = Rack::MockRequest.new(ExtendedCspOracle).get(url)
  [response.status, response.headers.transform_keys(&:downcase), response.body]
end
{EXTENDED_PROBE}"##,
    );
    let output = std::process::Command::new("ruby").args(["-e", &script]).output().expect("Rails oracle");
    if output.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&output.stderr).trim());
        return;
    }
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), EXTENDED_EXPECTED);
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn extended_csp_semantics_match_rails_on_spinel() {
    let run = extended_app().run_spinel(
        r##"def dispatch(klass, action, params = {})
  request = ActionDispatch::Request.new
  request.request_method = "GET"
  request.path = "/"
  request.query_string = ""
  ActionController::Current.request = request
  controller = klass.new
  controller.request = request
  ActionController::Current.controller = controller
  controller.request_method = "GET"
  controller.params = params
  controller.process_action(action)
  [controller.headers["Content-Security-Policy"], controller.body]
end
puts dispatch(DisableAllController, :show).inspect
puts dispatch(DisableChildBlockController, :show).inspect
puts dispatch(ConcernChildController, :show).inspect
puts dispatch(ConcernMixedController, :scoped).inspect
"##,
    );
    run.assert_passes();
    let expected = "[nil, \"off\"]\n[\"default-src 'none'\", \"rebuilt\"]\n[\"default-src 'self'; script-src 'self' 'unsafe-eval'\", \"child\"]\n[\"default-src 'self'; script-src 'sha256-narrowed'; frame-ancestors 'none'\", \"scoped\"]\n";
    assert!(run.stdout.ends_with(expected), "{}", run.stdout);
}

/// Globals (`$...`), class variables (`@@...`), and nested numbered block
/// parameters (`_1`..`_9`) are allowed in both `before_action` `if:`/`unless:`
/// guard lambdas and `content_security_policy` blocks/hoisted lambdas.
#[test]
fn globals_class_vars_and_numbered_block_params_work_in_guards_and_csp_blocks() {
    let run = emit_and_run::empty_app()
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write(
            "app/controllers/flags_controller.rb",
            r#"class FlagsController < ApplicationController
  before_action :tag_beta, if: -> { $beta_flag && @@allow_img && role_list.any? { _1 == "admin" } }

  content_security_policy if: -> { $csp_guard_flag && @@allow_img && role_list.any? { _1 == "admin" } } do |policy|
    policy.default_src :self
    if $beta_flag && @@allow_img
      extra = host_list.map { "https://#{_1}" }
      policy.img_src :self, *extra
      policy.connect_src :self, -> { host_list.map { "wss://#{_1}" } }
    end
  end

  def show
    render plain: (@beta || "off")
  end

  private

  def tag_beta
    @beta = "beta"
  end

  def role_list
    params[:admin] == "1" ? ["member", "admin"] : ["member"]
  end

  def host_list
    ["a.example", "b.example"]
  end
end
"#,
        )
        .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/flags\", to: \"flags#show\"\nend\n")
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
        .run_ruby(
            r##"def get_flags(qs)
  status, headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => "/flags", "QUERY_STRING" => qs, "rack.input" => StringIO.new(""))
  text = +""
  body.each { |part| text << part }
  [status, headers["content-security-policy"], text]
end

FlagsController.class_variable_set(:@@allow_img, true)
$beta_flag = true
$csp_guard_flag = true
puts get_flags("admin=1").inspect
puts get_flags("admin=0").inspect
$beta_flag = false
puts get_flags("admin=1").inspect
$beta_flag = true
FlagsController.class_variable_set(:@@allow_img, false)
puts get_flags("admin=1").inspect
"##,
        );
    run.assert_passes();
    let expected = "[200, \"default-src 'self'; img-src 'self' https://a.example https://b.example; connect-src 'self' wss://a.example wss://b.example\", \"beta\"]\n\
[200, nil, \"off\"]\n\
[200, \"default-src 'self'\", \"off\"]\n\
[200, nil, \"off\"]\n";
    assert!(run.stdout.ends_with(expected), "got:\n{}\nexpected:\n{}", run.stdout, expected);
}

const GUARDED_CONCERN: &str = r#"module GuardedCspConcern
  extend ActiveSupport::Concern

  included do
    content_security_policy(false) if respond_to?(:content_security_policy)
  end
end
"#;

const GUARDED_CONTROLLERS: &[(&str, &str)] = &[
    (
        "app/controllers/base_guarded_controller.rb",
        r#"class BaseGuardedController < ActionController::Base
  include GuardedCspConcern

  def show
    render plain: "base"
  end
end
"#,
    ),
    (
        "app/controllers/api_guarded_controller.rb",
        r#"class ApiGuardedController < ActionController::API
  include GuardedCspConcern

  def show
    render plain: "api"
  end
end
"#,
    ),
    (
        "app/controllers/api_csp_guarded_controller.rb",
        r#"class ApiCspGuardedController < ActionController::API
  include ActionController::ContentSecurityPolicy
  include GuardedCspConcern

  def show
    render plain: "api-csp"
  end
end
"#,
    ),
    (
        "app/controllers/build_and_clone_controller.rb",
        r##"class BuildAndCloneController < ActionController::Base
  def show
    orig = ActionDispatch::ContentSecurityPolicy.new
    orig.script_src :self, +"https://cdn.example"
    orig.style_src :self
    orig.img_src :self
    orig.report_uri +"/csp-report"
    copy = orig.clone
    if (s = copy.directives["script-src"]) && (v = s[1])
      v << "/mutated"
    end
    if (r = copy.directives["report-uri"]) && (u = r[0])
      u << "/mutated"
    end
    render plain: "#{orig.build(self)}|#{copy.build(self)}|#{orig.build(self, "abc")}|#{orig.build(nil, "abc")}"
  end
end
"##,
    ),
];

const GUARDED_ROUTES: &str = r#"Rails.application.routes.draw do
  get "/base_guarded", to: "base_guarded#show"
  get "/api_guarded", to: "api_guarded#show"
  get "/api_csp_guarded", to: "api_csp_guarded#show"
  get "/build_and_clone", to: "build_and_clone#show"
end
"#;

const GUARDED_EXPECTED: &str = "/base_guarded => 200 nil \"base\"\n\
/api_guarded => 200 \"default-src 'self'\" \"api\"\n\
/api_csp_guarded => 200 nil \"api-csp\"\n\
/build_and_clone => 200 \"default-src 'self'\" \"script-src 'self' https://cdn.example; style-src 'self'; img-src 'self'; report-uri /csp-report|script-src 'self' https://cdn.example/mutated; style-src 'self'; img-src 'self'; report-uri /csp-report/mutated|script-src 'self' https://cdn.example 'nonce-abc'; style-src 'self' 'nonce-abc'; img-src 'self'; report-uri /csp-report|script-src 'self' https://cdn.example 'nonce-abc'; style-src 'self' 'nonce-abc'; img-src 'self'; report-uri /csp-report\"\n";

/// A concern's `content_security_policy(false) if respond_to?(:content_security_policy)`
/// disables CSP on `ActionController::Base` and on `ActionController::API` that
/// explicitly includes `ActionController::ContentSecurityPolicy`, while leaving
/// a plain `ActionController::API` controller's global CSP header intact.
/// Also verifies `policy.build(self)` and `clone` String-mutation isolation
/// against both emitted Ruby and live Rails.
#[test]
fn guarded_csp_concern_and_build_clone_match_rails() {
    let mut overlay = emit_and_run::empty_app()
        .write("config/application.rb", "require_relative \"boot\"\nrequire \"rails/all\"\n\nmodule Probe\n  class Application < Rails::Application\n    config.load_defaults 8.1\n  end\nend\n")
        .write(
            "config/initializers/content_security_policy.rb",
            "Rails.application.configure do\n  config.content_security_policy do |policy|\n    policy.default_src :self\n  end\nend\n",
        )
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("app/controllers/concerns/guarded_csp_concern.rb", GUARDED_CONCERN)
        .write("config/routes.rb", GUARDED_ROUTES)
        .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n");
    for (path, src) in GUARDED_CONTROLLERS {
        overlay = overlay.write(path, src);
    }

    let run = overlay.run_ruby(
        r##"%w[/base_guarded /api_guarded /api_csp_guarded /build_and_clone].each do |path|
  status, headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  text = +""
  body.each { |part| text << part }
  puts "#{path} => #{status} #{headers["content-security-policy"].inspect} #{text.inspect}"
end
"##,
    );
    run.assert_passes();
    assert!(run.stdout.ends_with(GUARDED_EXPECTED), "got:\n{}\nexpected:\n{}", run.stdout, GUARDED_EXPECTED);

    let helper = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/rails_oracle.rb");
    let mut controllers_rb = String::new();
    for (_path, src) in GUARDED_CONTROLLERS {
        controllers_rb.push_str(src);
        controllers_rb.push('\n');
    }
    let script = format!(
        r##"require {helper:?}
unless RailsOracle.available?("railties", "actionpack", "actionview")
  warn "skipping guarded CSP oracle: #{{RailsOracle.label}} needs railties, actionpack and actionview"
  exit 77
end
RailsOracle.activate("railties", "actionpack", "actionview")
require "rails"
require "action_controller/railtie"
class GuardedCspOracle < Rails::Application
  config.load_defaults 8.1
  config.eager_load = false
  config.hosts.clear
  config.logger = Logger.new(File::NULL)
  config.secret_key_base = "guarded-csp-oracle"
  config.action_dispatch.show_exceptions = :none
  config.content_security_policy do |policy|
    policy.default_src :self
  end
end
{GUARDED_CONCERN}
{controllers_rb}
GuardedCspOracle.initialize!
GuardedCspOracle.routes.draw do
  get "/base_guarded", to: "base_guarded#show"
  get "/api_guarded", to: "api_guarded#show"
  get "/api_csp_guarded", to: "api_csp_guarded#show"
  get "/build_and_clone", to: "build_and_clone#show"
end
%w[/base_guarded /api_guarded /api_csp_guarded /build_and_clone].each do |path|
  r = Rack::MockRequest.new(GuardedCspOracle).get(path)
  puts "#{{path}} => #{{r.status}} #{{r.headers["content-security-policy"].inspect}} #{{r.body.inspect}}"
end
"##,
    );
    let output = std::process::Command::new("ruby").args(["-e", &script]).output().expect("Rails oracle");
    if output.status.code() == Some(77) {
        prerequisite::missing(String::from_utf8_lossy(&output.stderr).trim());
        return;
    }
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), GUARDED_EXPECTED);
}

/// An app with no app-wide policy and no block-synthesized CSP — only a guarded
/// `content_security_policy(false)` (as in `ViewComponent::PreviewActions`) —
/// emits cleanly on non-Ruby targets without raising an Error.
#[test]
fn a_target_without_the_header_allows_pure_disable_only_csp() {
    use roundhouse::project::BuildTarget;
    let overlay = || {
        emit_and_run::empty_app()
            .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
            .write("app/controllers/concerns/guarded_csp_concern.rb", GUARDED_CONCERN)
            .write(
                "app/controllers/preview_controller.rb",
                "class PreviewController < Rails::ApplicationController\n  include GuardedCspConcern\n\n  def show\n    render plain: \"preview\"\n  end\nend\n",
            )
            .write("config/routes.rb", "Rails.application.routes.draw do\n  get \"/preview\", to: \"preview#show\"\nend\n")
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
    };
    for target in [BuildTarget::Typescript, BuildTarget::Crystal, BuildTarget::Python] {
        let (_emitted, errors) = overlay().emit(target);
        assert!(
            !errors.iter().any(|e| e.contains("content_security_policy")),
            "{target:?} should not refuse pure-disable CSP: {errors:?}"
        );
    }
}
