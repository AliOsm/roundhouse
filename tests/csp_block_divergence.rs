//! Controller & concern `content_security_policy` lowering and honest refusals.
//! Modeled forms (bare blocks, `only:`/`except:`/`if:`/`unless:`, `false`/`true`,
//! dynamic method calls, concern `included do`) lower cleanly with zero gap and
//! zero divergence. Unmodeled or unsafe shapes (`return`, `break`, closures over
//! enclosing locals in blocks or guard lambdas, unhoisted Procs, unknown option
//! keys, computed `enabled`, 2-param blocks, shadowing `param`/`request`,
//! `self.content_security_policy` / conditional calls in concerns) still record
//! blocking gaps and stay on Rails under `--target futamura`.

#[path = "support/scratch.rs"]
mod scratch;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    scratch::dir(&format!("roundhouse-csp-{name}"))
}

fn write(root: &Path, rel: &str, content: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

const OLD_DIVERGENCE: &str = "content_security_policy: not emitted, the lowered app sends no CSP header";
const BLOCK_GAP: &str = "controller class-body block not recognized: `content_security_policy`";
const MACRO_GAP: &str = "controller class-body macro not recognized: `content_security_policy`";

fn run_futamura_survey(name: &str, extra_files: &[(&str, &str)]) -> String {
    let src = scratch(&format!("{name}-src"));
    let out = scratch(&format!("{name}-out"));
    write(&src, "Gemfile", b"source \"https://rubygems.org\"\ngem \"rails\"\n");
    write(&src, "config/routes.rb", b"Rails.application.routes.draw do\n  get \"widgets\" => \"widgets#index\"\nend\n");
    write(&src, "app/controllers/application_controller.rb", b"class ApplicationController < ActionController::Base\nend\n");
    write(&src, "app/views/widgets/index.html.erb", b"<%= @name %>\n");
    for (rel, body) in extra_files {
        write(&src, rel, body.as_bytes());
    }
    let run = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "futamura", "--survey", "-o"])
        .arg(&out)
        .arg(&src)
        .env("ROUNDHOUSE_FUTAMURA_LEDGER", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.success(), "{name}:\n{stderr}");
    let _ = fs::remove_dir_all(&src);
    let _ = fs::remove_dir_all(&out);
    stderr
}

#[test]
fn modeled_controller_and_concern_csp_forms_clear_without_gap_or_divergence() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "ctrl-literal",
            &[(
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.default_src :self, :https
    policy.script_src :self
    policy.base_uri false
  end

  def index
    @name = "hi"
  end
end
"#,
            )],
        ),
        (
            "concern-literal",
            &[
                (
                    "app/controllers/concerns/csp_setup.rb",
                    r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    content_security_policy do |policy|
      policy.default_src :none
      policy.frame_ancestors :none
      policy.script_src false
    end
  end
end
"#,
                ),
                (
                    "app/controllers/widgets_controller.rb",
                    r#"class WidgetsController < ApplicationController
  include CspSetup

  def index
    @name = "hi"
  end
end
"#,
                ),
            ],
        ),
        (
            "ctrl-dynamic-method",
            &[(
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.script_src nonce_source
  end

  def index
    @name = "hi"
  end

  private

  def nonce_source
    "https://cdn.example.com"
  end
end
"#,
            )],
        ),
        (
            "ctrl-only",
            &[(
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < ApplicationController
  content_security_policy only: :index do |policy|
    policy.frame_ancestors(false)
  end

  def index
    @name = "hi"
  end
end
"#,
            )],
        ),
        (
            "concern-only",
            &[
                (
                    "app/controllers/concerns/csp_setup.rb",
                    r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    content_security_policy only: :index do |policy|
      policy.frame_ancestors(false)
    end
  end
end
"#,
                ),
                (
                    "app/controllers/widgets_controller.rb",
                    r#"class WidgetsController < ApplicationController
  include CspSetup

  def index
    @name = "hi"
  end
end
"#,
                ),
            ],
        ),
        (
            "ctrl-false",
            &[(
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < ApplicationController
  content_security_policy false, only: :index

  def index
    @name = "hi"
  end
end
"#,
            )],
        ),
    ];

    for (name, files) in cases {
        let stderr = run_futamura_survey(name, files);
        assert!(!stderr.contains(OLD_DIVERGENCE), "{name}:\n{stderr}");
        assert!(!stderr.contains(BLOCK_GAP), "{name}:\n{stderr}");
        assert!(!stderr.contains(MACRO_GAP), "{name}:\n{stderr}");
        assert!(
            stderr.contains("whole-route: 1 GET action(s) served by the lowered app; 0 left to Rails"),
            "{name}:\n{stderr}"
        );
    }
}

#[test]
fn unsafe_and_unmodeled_csp_blocks_still_record_blocking_gaps() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "refuse-return",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    return if params[:skip]
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-break",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    break if params[:skip]
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-block-closure",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  flag = true
  content_security_policy do |policy|
    policy.default_src :self if flag
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-guard-closure",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  flag = true
  content_security_policy(if: -> { flag }) do |policy|
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-guard-closure-in-numbered-block",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  flag = 1
  content_security_policy(if: -> { [1].any? { _1 == flag } }) do |policy|
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-bare-numbered-param-in-csp-block",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do
    _1.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-hoisted-lambda-local-closure",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    host = "https://cdn.example.com"
    policy.img_src :self, -> { host }
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-hoisted-lambda-param-closure",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.img_src :self, -> { policy.directives["img-src"] }
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-unhoisted-proc",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.img_src :self, proc { "https:" }
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-lambda-in-local",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    fn = -> { "https:" }
    policy.img_src :self, fn
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-splatted-lambda",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.img_src(*[-> { "https:" }])
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-computed-enabled",
            MACRO_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy some_flag

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-unknown-option",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy unknown_opt: true do |policy|
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-two-params",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy, extra|
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-param-shadow",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy = nil
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-request-shadow",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    request = nil
    policy.default_src :self
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
        (
            "refuse-rescue-request-shadow",
            BLOCK_GAP,
            r#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    begin
      policy.default_src :self
    rescue => request
      policy.default_src :none
    end
  end

  def index
    @name = "hi"
  end
end
"#,
        ),
    ];

    for (name, expected_gap, controller_src) in cases {
        let stderr = run_futamura_survey(
            name,
            &[("app/controllers/widgets_controller.rb", controller_src)],
        );
        assert!(stderr.contains(expected_gap), "{name} missing {expected_gap:?}:\n{stderr}");
        assert!(!stderr.contains(OLD_DIVERGENCE), "{name}:\n{stderr}");
        assert!(
            stderr.contains("whole-route: 0 GET action(s) served by the lowered app; 1 left to Rails"),
            "{name}:\n{stderr}"
        );
    }
}

#[test]
fn concern_self_and_conditional_csp_calls_record_honest_refusals() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "concern-self-csp",
            "controller concern macro not recognized: `content_security_policy`",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    self.content_security_policy do |policy|
      policy.default_src :self
    end
  end
end
"#,
        ),
        (
            "concern-cond-csp",
            "controller concern `content_security_policy` under a condition is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    if Rails.env.production?
      content_security_policy do |policy|
        policy.default_src :self
      end
    end
  end
end
"#,
        ),
        (
            "concern-guard-with-else",
            "controller concern `content_security_policy` under a condition is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    if respond_to?(:content_security_policy)
      content_security_policy false
    else
      before_action :noop
    end
  end
end
"#,
        ),
        (
            "concern-guard-mixed-body",
            "controller concern `before_action` under a condition is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    if respond_to?(:content_security_policy)
      before_action :noop
      content_security_policy false
    end
  end
end
"#,
        ),
        (
            "concern-guard-two-args",
            "controller concern `content_security_policy` under a condition is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    content_security_policy(false) if respond_to?(:content_security_policy, true)
  end
end
"#,
        ),
        (
            "concern-guard-unless",
            "controller concern `content_security_policy` under a condition is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    content_security_policy(false) unless respond_to?(:content_security_policy)
  end
end
"#,
        ),
        (
            "concern-nested-csp",
            "controller concern `content_security_policy` inside another statement is not modelled",
            r#"module CspSetup
  extend ActiveSupport::Concern

  included do
    [:index].each do |action|
      content_security_policy only: action do |policy|
        policy.default_src :self
      end
    end
  end
end
"#,
        ),
        (
            "concern-self-included-hook-csp",
            "controller concern `content_security_policy` in a `self.included` hook is not modelled",
            r#"module CspSetup
  def self.included(base)
    base.content_security_policy false
  end
end
"#,
        ),
        (
            "concern-self-included-class-eval-csp",
            "controller concern `content_security_policy` in a `self.included` hook is not modelled",
            r#"module CspSetup
  def self.included(base)
    base.class_eval do
      content_security_policy do |policy|
        policy.default_src :self
      end
    end
  end
end
"#,
        ),
    ];

    let controller_src = r#"class WidgetsController < ApplicationController
  include CspSetup

  def index
    @name = "hi"
  end
end
"#;

    for (name, expected_msg, concern_src) in cases {
        let survey_stderr = run_futamura_survey(
            name,
            &[
                ("app/controllers/concerns/csp_setup.rb", concern_src),
                ("app/controllers/widgets_controller.rb", controller_src),
            ],
        );
        assert!(survey_stderr.contains(expected_msg), "{name} survey:\n{survey_stderr}");
        assert!(survey_stderr.contains("Survey: 1 ingest gap(s)"), "{name} survey:\n{survey_stderr}");

        // Without `--survey`, concern refusals fail ingest outright rather than dropping the macro.
        let src = scratch(&format!("{name}-strict-src"));
        let out = scratch(&format!("{name}-strict-out"));
        write(&src, "Gemfile", b"source \"https://rubygems.org\"\ngem \"rails\"\n");
        write(&src, "config/routes.rb", b"Rails.application.routes.draw do\n  get \"widgets\" => \"widgets#index\"\nend\n");
        write(&src, "app/controllers/application_controller.rb", b"class ApplicationController < ActionController::Base\nend\n");
        write(&src, "app/controllers/concerns/csp_setup.rb", concern_src.as_bytes());
        write(&src, "app/controllers/widgets_controller.rb", controller_src.as_bytes());
        write(&src, "app/views/widgets/index.html.erb", b"<%= @name %>\n");
        let strict = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
            .args(["--target", "ruby", "-o"])
            .arg(&out)
            .arg(&src)
            .output()
            .unwrap();
        let strict_stderr = String::from_utf8_lossy(&strict.stderr);
        assert!(!strict.status.success(), "{name} should fail strict ingest:\n{strict_stderr}");
        assert!(strict_stderr.contains(expected_msg), "{name} strict:\n{strict_stderr}");
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&out);
    }
}

#[test]
fn removed_navigate_to_directive_fails_dispatch() {
    let src = scratch("navigate-to-src");
    let out = scratch("navigate-to-out");
    write(&src, "Gemfile", b"source \"https://rubygems.org\"\ngem \"rails\"\n");
    write(&src, "config/routes.rb", b"Rails.application.routes.draw do\n  get \"widgets\" => \"widgets#index\"\nend\n");
    write(&src, "app/controllers/application_controller.rb", b"class ApplicationController < ActionController::Base\nend\n");
    write(
        &src,
        "app/controllers/widgets_controller.rb",
        br#"class WidgetsController < ApplicationController
  content_security_policy do |policy|
    policy.navigate_to :self
  end

  def index
    @name = "hi"
  end
end
"#,
    );
    write(&src, "app/views/widgets/index.html.erb", b"<%= @name %>\n");

    let run = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "ruby", "-o"])
        .arg(&out)
        .arg(&src)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success(), "expected navigate_to to fail analysis:\n{stderr}");
    assert!(
        stderr.contains("navigate_to"),
        "expected error naming navigate_to:\n{stderr}"
    );

    let _ = fs::remove_dir_all(&src);
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn before_action_guard_closure_is_refused_while_globals_cvars_and_numbered_params_pass() {
    let refused_stderr = run_futamura_survey(
        "before-action-guard-closure",
        &[(
            "app/controllers/widgets_controller.rb",
            r#"class WidgetsController < ApplicationController
  flag = true
  before_action :mark, if: -> { flag }

  def index
    @name = "hi"
  end

  private

  def mark
    @name = "marked"
  end
end
"#,
        )],
    );
    assert!(
        refused_stderr.contains("`before_action :mark` `if:`/`unless:` is not a Symbol, a lambda/proc or a literal array of them"),
        "{refused_stderr}"
    );
    assert!(
        refused_stderr.contains("whole-route: 0 GET action(s) served by the lowered app; 1 left to Rails"),
        "{refused_stderr}"
    );

    let allowed_stderr = run_futamura_survey(
        "before-action-guard-globals-cvars-numbered",
        &[(
            "app/controllers/widgets_controller.rb",
            r#"class WidgetsController < ApplicationController
  before_action :mark, if: -> { $rollout_enabled && @@guard_enabled && roles.any? { _1 == "admin" } }

  def index
    @name = "hi"
  end

  private

  def roles
    ["admin"]
  end

  def mark
    @name = "marked"
  end
end
"#,
        )],
    );
    assert!(
        allowed_stderr.contains("whole-route: 1 GET action(s) served by the lowered app; 0 left to Rails"),
        "{allowed_stderr}"
    );
}

#[test]
fn guarded_csp_concern_on_unknown_root_and_controller_conditionals_record_gaps() {
    let guarded_concern = r#"module GuardedCsp
  extend ActiveSupport::Concern

  included do
    content_security_policy(false) if respond_to?(:content_security_policy)
  end
end
"#;

    // On ActionController::Base (via ApplicationController), the guarded call lowers cleanly.
    let base_stderr = run_futamura_survey(
        "guarded-concern-base",
        &[
            ("app/controllers/concerns/guarded_csp.rb", guarded_concern),
            (
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < ApplicationController
  include GuardedCsp

  def index
    @name = "hi"
  end
end
"#,
            ),
        ],
    );
    assert!(
        base_stderr.contains("whole-route: 1 GET action(s) served by the lowered app; 0 left to Rails"),
        "{base_stderr}"
    );

    // On an unknown root class, the guarded call cannot be decided and records a gap instead of silently dropping.
    let unknown_root_stderr = run_futamura_survey(
        "guarded-concern-unknown-root",
        &[
            ("app/controllers/concerns/guarded_csp.rb", guarded_concern),
            (
                "app/controllers/widgets_controller.rb",
                r#"class WidgetsController < UnknownCustomBase
  include GuardedCsp

  def index
    @name = "hi"
  end
end
"#,
            ),
        ],
    );
    assert!(
        unknown_root_stderr.contains("controller class-body `content_security_policy` under a condition is not modelled"),
        "{unknown_root_stderr}"
    );
    assert!(
        unknown_root_stderr.contains("whole-route: 0 GET action(s) served by the lowered app; 1 left to Rails"),
        "{unknown_root_stderr}"
    );

    // Controller-body conditional `content_security_policy` also records a gap instead of silently dropping.
    let ctrl_cond_stderr = run_futamura_survey(
        "controller-body-conditional-csp",
        &[(
            "app/controllers/widgets_controller.rb",
            r#"class WidgetsController < ApplicationController
  content_security_policy false if Rails.env.test?

  def index
    @name = "hi"
  end
end
"#,
        )],
    );
    assert!(
        ctrl_cond_stderr.contains("controller class-body `content_security_policy` under a condition is not modelled"),
        "{ctrl_cond_stderr}"
    );
    assert!(
        ctrl_cond_stderr.contains("whole-route: 0 GET action(s) served by the lowered app; 1 left to Rails"),
        "{ctrl_cond_stderr}"
    );
}
