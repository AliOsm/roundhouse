//! The pagy gem (43.6.2) in analysis and lowering: what is modeled types
//! and resolves, what is not is refused by name, and nothing is modeled
//! unless `Gemfile.lock` carries the gem. The emitted program's behavior
//! is pinned by `tests/emit_and_run/pagy.rs`, against the real gem.

use std::collections::HashMap;
use std::path::PathBuf;

use roundhouse::analyze::diagnose;
use roundhouse::diagnostic::Severity;
use roundhouse::ingest::ingest_app_from_tree;

const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    pagy (43.6.2)\n      json\n      yaml\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  pagy (~> 43.0)\n";

const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :articles do |t|
    t.string :title
  end
end
"#;

const CONCERN: &str = "module Pagination
  extend ActiveSupport::Concern

  module BoundsCheck
    def pagy(collection, **vars)
      pagy, records = super
      raise ActiveRecord::RecordNotFound if pagy.page > pagy.last

      [pagy, records]
    end
  end

  included do
    include Pagy::Method
    prepend BoundsCheck
  end
end
";

const VIEW: &str = "<% if @pagy.last > 1 %>\n  <%== @pagy.series_nav %>\n<% end %>\n<%= @pagy.info_tag %>\n<p><%= @pagy.count %> / <%= @pagy.page %> / <%= @pagy.limit %> / <%= @pagy.in %> / <%= @pagy.next %></p>\n<% @articles.each do |article| %>\n  <%= article.title %>\n<% end %>\n";

fn tree(lock: Option<&str>, extra: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    let mut files: Vec<(String, String)> = vec![
        ("db/schema.rb".into(), SCHEMA.into()),
        ("config/routes.rb".into(), "Rails.application.routes.draw do\n  resources :articles, only: :index\nend\n".into()),
        ("app/models/application_record.rb".into(), "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n".into()),
        ("app/models/article.rb".into(), "class Article < ApplicationRecord\nend\n".into()),
        ("app/controllers/application_controller.rb".into(), "class ApplicationController < ActionController::Base\nend\n".into()),
        ("app/views/articles/index.html.erb".into(), VIEW.into()),
    ];
    if let Some(lock) = lock {
        files.push(("Gemfile.lock".into(), lock.into()));
    }
    for (path, content) in extra {
        files.retain(|(p, _)| p != path);
        files.push(((*path).into(), (*content).into()));
    }
    files.into_iter().map(|(p, c)| (p.into(), c.into_bytes())).collect()
}

fn articles_controller(index_body: &str) -> (&'static str, String) {
    (
        "app/controllers/articles_controller.rb",
        format!("class ArticlesController < ApplicationController\n  def index\n    {index_body}\n  end\nend\n"),
    )
}

/// Analysis and lowering error messages for a tree.
fn errors(files: HashMap<PathBuf, Vec<u8>>) -> Vec<String> {
    let mut app = ingest_app_from_tree(files).expect("ingest");
    let lower = roundhouse::session::analyze_and_lower(&mut app);
    diagnose(&app)
        .into_iter()
        .chain(lower)
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect()
}

fn with_controller(lock: Option<&str>, index_body: &str) -> HashMap<PathBuf, Vec<u8>> {
    let (path, src) = articles_controller(index_body);
    tree(lock, &[(path, src.as_str())])
}

#[test]
fn the_destructured_pair_is_typed_and_the_view_reads_resolve() {
    let errs = errors(with_controller(Some(LOCK), "@pagy, @articles = pagy(Article.order(:id), limit: 3)"));
    assert!(errs.is_empty(), "{errs:?}");
    // And with no options, and from a scope held in a local.
    let errs = errors(with_controller(Some(LOCK), "scope = Article.where.not(title: nil)\n    @pagy, @articles = pagy(scope)"));
    assert!(errs.is_empty(), "{errs:?}");
}

/// A scope method with a path the analysis cannot type (here a class
/// method nothing defines) is a union of a Relation and an open type: still
/// paginated, typed gradually, with the one unknown-method error the cause
/// deserves and no pagy refusal on top of it.
#[test]
fn a_scope_that_is_partly_untyped_is_not_a_second_error() {
    let (path, _) = articles_controller("");
    let src = "class ArticlesController < ApplicationController\n  def index\n    @pagy, @articles = pagy(visible(params[:q]))\n  end\n\n  private\n\n  def visible(q)\n    return Article.none if q.blank?\n    Article.no_such_scope(q)\n  end\nend\n";
    let errs = errors(tree(Some(LOCK), &[(path, src)]));
    assert!(!errs.iter().any(|e| e.contains("pagy")), "{errs:?}");
    assert!(!errs.iter().any(|e| e.contains("@articles has no known type") || e.contains("@pagy has no known type")), "{errs:?}");
}

#[test]
fn without_the_gem_in_the_lock_nothing_is_modeled() {
    let errs = errors(with_controller(None, "@pagy, @articles = pagy(Article.order(:id), limit: 3)"));
    assert!(
        errs.iter().any(|e| e.contains("@pagy has no known type")) && errs.iter().any(|e| e.contains("@articles has no known type")),
        "{errs:?}"
    );
}

#[test]
fn what_the_gem_offers_beyond_the_modeled_surface_is_refused() {
    let cases: [(&str, &str); 9] = [
        ("@pagy, @articles = pagy(:keyset, Article.order(:id))", "paginator `:keyset` is not modeled"),
        ("@pagy, @articles = pagy(:searchkick, Article.order(:id))", "paginator `:searchkick` is not modeled"),
        ("@pagy, @articles = pagy(Article.order(:id), limit: 5, max_limit: 50)", "option `max_limit:` is not modeled"),
        ("@pagy, @articles = pagy(Article.order(:id), limit: 0)", "`limit:` must be a literal Integer of at least 1"),
        ("@pagy, @articles = pagy(Article.order(:id), limit: -2)", "`limit:` must be a literal Integer of at least 1"),
        ("@pagy, @articles = pagy(:countless, Article.all.to_a)", "paginating an Array with `:countless` is not modeled"),
        ("@pagy, @articles = pagy(:countless, Article.order(:id), count_over: true)", "option `count_over:` is not modeled on `:countless`"),
        ("@pagy, @articles = pagy(Article.order(:id), { limit: 3 })", "keyword arguments, not a positional Hash literal"),
        ("@pagy, @articles = pagy(123)", "must be an ActiveRecord scope or an Array"),
    ];
    for (body, want) in cases {
        let errs = errors(with_controller(Some(LOCK), body));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains(want)),
            "{body}: wanted an error mentioning {want:?}, got {errs:?}"
        );
    }
}

/// pagy 43.6.2 reads no `items:` option (it is `limit:` now), so
/// `pagy(scope, items: 50)` pages by 20. Modeled as the gem behaves, with a
/// warning: EngineeredAt's Madmin indexes write exactly this.
#[test]
fn items_is_ignored_as_the_gem_ignores_it_and_says_so() {
    let mut app = ingest_app_from_tree(with_controller(Some(LOCK), "@pagy, @articles = pagy(Article.order(:id), items: 50)"))
        .expect("ingest");
    let lower = roundhouse::session::analyze_and_lower(&mut app);
    let all: Vec<_> = diagnose(&app).into_iter().chain(lower).collect();
    assert!(!all.iter().any(|d| d.severity == Severity::Error), "{all:?}");
    assert!(
        all.iter().any(|d| d.severity == Severity::Warning
            && d.message.contains("pagy(..., items:)")
            && d.message.contains("page size stays 20")),
        "{all:?}"
    );
}

#[test]
fn the_pagy_object_offers_what_the_runtime_models_and_nothing_else() {
    let call = "@pagy, @articles = pagy(Article.order(:id), limit: 3)";
    // Not on the object: refused as an unknown method on Pagy.
    for (view_line, method) in [
        ("<%= @pagy.page_url(:next) %>", "page_url"),
        ("<%= @pagy.options %>", "options"),
        ("<%== @pagy.series_nav_js %>", "series_nav_js"),
    ] {
        let view = format!("{VIEW}{view_line}\n");
        let (path, src) = articles_controller(call);
        let errs = errors(tree(Some(LOCK), &[(path, src.as_str()), ("app/views/articles/index.html.erb", view.as_str())]));
        assert!(
            errs.iter().any(|e| e.contains(&format!("no known method `{method}` on Pagy"))),
            "{method}: {errs:?}"
        );
    }
    // On the object but taking no arguments here: refused, not ignored.
    for view_line in ["<%== @pagy.series_nav(id: \"nav\") %>", "<%== @pagy.info_tag(item_name: \"posts\") %>", "<%= @pagy.in(1) %>"] {
        let view = format!("{VIEW}{view_line}\n");
        let (path, src) = articles_controller(call);
        let errs = errors(tree(Some(LOCK), &[(path, src.as_str()), ("app/views/articles/index.html.erb", view.as_str())]));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains("takes no arguments here")),
            "{view_line}: {errs:?}"
        );
    }
}

#[test]
fn the_bounds_check_concern_is_admitted_and_wraps_the_gems_pagy() {
    let (path, src) = articles_controller("@pagy, @articles = pagy(Article.order(:id), limit: 3)");
    let files = tree(
        Some(LOCK),
        &[
            (path, src.as_str()),
            ("app/controllers/concerns/pagination.rb", CONCERN),
            (
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\n  include Pagination\nend\n",
            ),
        ],
    );
    let mut app = ingest_app_from_tree(files).expect("ingest");
    let lower = roundhouse::session::analyze_and_lower(&mut app);
    let errs: Vec<String> = diagnose(&app)
        .into_iter()
        .chain(lower)
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    // The wrapper reached the controller that includes the concern, with
    // its `super` to the gem's `pagy`.
    let application = app.controllers.iter().find(|c| c.name.0.as_str() == "ApplicationController").unwrap();
    let wrapper = application.actions().find(|a| a.name.as_str() == "pagy").expect("pagy spliced into ApplicationController");
    assert!(format!("{:?}", wrapper.body).contains("Super"), "{:?}", wrapper.body);
    // `include Pagy::Method` and `prepend BoundsCheck` were consumed; the
    // block is gone with them.
    let module = app.library_classes.iter().find(|c| c.name.0.as_str() == "Pagination").unwrap();
    assert!(module.calls().all(|c| !format!("{c:?}").contains("BoundsCheck")), "{:?}", module.calls().collect::<Vec<_>>());
}

#[test]
fn a_wrapper_that_does_not_hand_back_the_gems_pair_is_refused() {
    let wrappers = [
        // never asks the gem
        "def pagy(collection, **vars)\n      [nil, collection]\n    end",
        // asks, then returns something else
        "def pagy(collection, **vars)\n      pagy, records = super\n      records\n    end",
        // rebinds either name before handing the pair back, however nested
        "def pagy(collection, **vars)\n      pagy, records = super\n      pagy = Pagy.new(0, 1, 1, \"/\", \"\") if collection.nil?\n      [pagy, records]\n    end",
        "def pagy(collection, **vars)\n      pagy, records = super\n      records ||= collection\n      [pagy, records]\n    end",
        "def pagy(collection, **vars)\n      pagy, records = super\n      if collection.nil?\n        records, other = [], 1\n      end\n      [pagy, records]\n    end",
        "def pagy(collection, **vars)\n      pagy, records = super\n      begin\n        raise ArgumentError\n      rescue ArgumentError => records\n        nil\n      end\n      [pagy, records]\n    end",
    ];
    for wrapper in wrappers {
        let concern = format!(
            "module Pagination\n  extend ActiveSupport::Concern\n\n  module BoundsCheck\n    {wrapper}\n  end\n\n  included do\n    prepend BoundsCheck\n  end\nend\n"
        );
        let files = tree(
            Some(LOCK),
            &[
                ("app/controllers/concerns/pagination.rb", concern.as_str()),
                (
                    "app/controllers/application_controller.rb",
                    "class ApplicationController < ActionController::Base\n  include Pagination\nend\n",
                ),
            ],
        );
        let err = ingest_app_from_tree(files).err().expect("refused");
        assert!(err.to_string().contains("overrides the pagy gem's `pagy`"), "{err}");
    }
}

#[test]
fn a_controller_that_defines_pagy_itself_cannot_also_take_the_wrapper() {
    let files = tree(
        Some(LOCK),
        &[
            ("app/controllers/concerns/pagination.rb", CONCERN),
            (
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::Base\n  include Pagination\n\n  def pagy(collection, **vars)\n    pagy, records = super\n    [pagy, records]\n  end\nend\n",
            ),
        ],
    );
    let err = ingest_app_from_tree(files).err().expect("refused");
    assert!(err.to_string().contains("defines `pagy` itself"), "{err}");
}

#[test]
fn a_strict_target_ledgers_the_call_instead_of_emitting_it() {
    use roundhouse::project::{target_files, BuildTarget};
    let mut app = ingest_app_from_tree(with_controller(Some(LOCK), "@pagy, @articles = pagy(Article.order(:id), limit: 3)"))
        .expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    for target in [BuildTarget::Python, BuildTarget::Typescript, BuildTarget::Go] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| target_files(&app, std::path::Path::new("."), target));
        files.expect("target files");
        assert!(
            diags.iter().any(|d| d.severity == Severity::Error
                && matches!(&d.kind, roundhouse::diagnostic::DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "pagy")),
            "{target:?}: {diags:?}"
        );
    }
    // The ruby family and spinel carry the runtime and report nothing.
    for target in [BuildTarget::Ruby, BuildTarget::Spinel] {
        let (files, diags) = roundhouse::emit::diagnostics::scope(|| target_files(&app, std::path::Path::new("."), target));
        files.expect("target files");
        assert!(
            !diags.iter().any(|d| matches!(&d.kind, roundhouse::diagnostic::DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "pagy")),
            "{target:?}: {diags:?}"
        );
    }
}

#[test]
fn the_runtime_rides_the_tree_only_when_the_lock_has_pagy() {
    use roundhouse::project::{target_files, BuildTarget};
    let has = |lock: Option<&str>| {
        let mut app = ingest_app_from_tree(with_controller(lock, "@articles = Article.order(:id)")).expect("ingest");
        roundhouse::session::analyze_and_lower(&mut app);
        let files = target_files(&app, std::path::Path::new("."), BuildTarget::Spinel).expect("target files");
        let aggregator = files.iter().find(|(p, _)| p == "runtime/action_controller.rb").expect("aggregator").1.clone();
        let carries_file = files.iter().any(|(p, _)| p == "runtime/action_controller/pagy.rb");
        (carries_file, aggregator.contains("action_controller/pagy"))
    };
    assert_eq!(has(Some(LOCK)), (true, true));
    assert_eq!(has(None), (false, false));
}

#[test]
fn raw_output_tags_do_not_escape() {
    let compiled = roundhouse::erb::compile_erb("<%== @pagy.series_nav %>|<%= @pagy.info_tag %>|<%== yield %>|<%== render \"x\" %>");
    assert!(compiled.contains("raw((@pagy.series_nav))"), "{compiled}");
    assert!(!compiled.contains("raw((@pagy.info_tag))"), "{compiled}");
    // `yield` and `render` are never escaped by the view lowering, so the
    // raw tag leaves them as they were.
    assert!(!compiled.contains("raw((yield))") && !compiled.contains("raw((render"), "{compiled}");
}

/// Pagy 43's offset paginator natively paginates both ActiveRecord Relations
/// and Arrays (via `pagy(array)` and `pagy(:offset, array)`), while `:countless`
/// stays restricted to Relations.
#[test]
fn offset_accepts_arrays_and_relations_while_countless_refuses_arrays() {
    for body in [
        "@pagy, @articles = pagy(Article.all.to_a)",
        "@pagy, @articles = pagy(:offset, Article.all.to_a, limit: 3, page: 2)",
        "@pagy, @articles = pagy([Article.first!])",
        "@pagy, @articles = pagy(Article.where(title: \"x\").order(:id).limit(3))",
        "@pagy, @articles = pagy(:offset, Article.order(:id), limit: 3, count_over: true)",
        "@pagy, @articles = pagy(:countless, Article.order(:id))",
        "n = params[:per].to_i\n    @pagy, @articles = pagy(:countless, Article.order(:id), limit: n, page: params[:page])",
    ] {
        let errs = errors(with_controller(Some(LOCK), body));
        assert!(errs.is_empty(), "{body}: {errs:?}");
    }
    for body in [
        "@pagy, @articles = pagy(:countless, Article.all.to_a)",
        "@pagy, @articles = pagy(:countless, [Article.first!])",
    ] {
        let errs = errors(with_controller(Some(LOCK), body));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains("Array")),
            "{body}: {errs:?}"
        );
    }
}

/// Only a complete bare `yield` / `render` is left unwrapped; anything
/// chained or operated on it is an expression the walker would escape, and
/// `<%==` never escapes.
#[test]
fn raw_output_wraps_everything_but_a_bare_yield_or_render() {
    for bare in ["yield", "yield :slot", "render \"x\"", "render(\"x\", a: 1)", "render partial: \"x\""] {
        let compiled = roundhouse::erb::compile_erb(&format!("<%== {bare} %>"));
        assert!(!compiled.contains("raw(("), "{bare}: {compiled}");
    }
    for chained in ["render(\"x\") + extra", "yield.upcase", "yield + \"!\"", "render(\"x\").strip", "render \"x\" if ok", "yield || render(\"y\")", "renderer", "yield_value"] {
        let compiled = roundhouse::erb::compile_erb(&format!("<%== {chained} %>"));
        assert!(compiled.contains(&format!("raw(({chained}))")), "{chained}: {compiled}");
    }
}

fn wrapper_is_refused(wrapper: &str) -> bool {
    let concern = format!(
        "module Pagination\n  extend ActiveSupport::Concern\n\n  module BoundsCheck\n    {wrapper}\n  end\n\n  included do\n    prepend BoundsCheck\n  end\nend\n"
    );
    let files = tree(
        Some(LOCK),
        &[
            ("app/controllers/concerns/pagination.rb", concern.as_str()),
            ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include Pagination\nend\n"),
        ],
    );
    match ingest_app_from_tree(files) {
        Err(e) => e.to_string().contains("overrides the pagy gem's `pagy`"),
        Ok(_) => false,
    }
}

#[test]
fn a_wrapper_that_rebinds_or_returns_otherwise_in_any_form_is_refused() {
    let bodies = [
        ("case_in_bind", "case collection\n      in { title: pagy }\n        nil\n      else\n        nil\n      end"),
        ("rightward_bind", "collection => { title: records }"),
        ("predicate_bind", "collection in [pagy, _]"),
        ("splat_multi", "first, *records = [1, 2]"),
        ("nested_multi", "(a, pagy), b = [1, 2], 3"),
        ("opassign_plus", "records += []"),
        ("block_write", "[1].each { |x| pagy = x }"),
        ("while_write", "while true\n        records = nil\n        break\n      end"),
        ("rescue_mod_write", "(pagy = Integer(\"x\")) rescue nil"),
        ("early_return_other_pair", "return [nil, collection] if collection.nil?"),
        ("early_return_other_pair2", "return [pagy, []] if pagy.page > 1"),
    ];
    let mut leaked = vec![];
    for (name, body) in bodies {
        let w = format!("def pagy(collection, **vars)\n      pagy, records = super\n      {body}\n      [pagy, records]\n    end");
        if !wrapper_is_refused(&w) {
            leaked.push(name);
        }
    }
    assert!(leaked.is_empty(), "accepted (should refuse): {leaked:?}");
}

/// `for records in ...` writes the outer local (a `for` opens no scope), so
/// the wrapper is refused as any other rebinding is.
#[test]
fn a_for_loop_in_the_wrapper_is_refused() {
    let wrapper = "def pagy(collection, **vars)\n      pagy, records = super\n      for records in [1]\n        nil\n      end\n      [pagy, records]\n    end";
    assert!(wrapper_is_refused(wrapper), "accepted a wrapper whose `for` rebinds `records`");
}

#[test]
fn raw_output_wraps_bodies_with_anything_after_the_call() {
    // each must be wrapped in raw((...)): not a complete bare yield/render
    for body in [
        "yield; foo",
        "yield\nfoo",
        "yield # c\nfoo",
        "self.render \"x\"",
        "render(\"x\").to_s",
        "render \"x\" do\n 1\nend.upcase",
    ] {
        let compiled = roundhouse::erb::compile_erb(&format!("<%== {body} %>"));
        assert!(compiled.contains("raw(("), "{body:?}: {compiled}");
    }
}

/// A body that closes the probe's wrapper `def` early and opens another
/// is malformed ERB anyway, but must not be classified as a bare `yield`.
#[test]
fn raw_output_wraps_a_body_that_closes_the_probe_def_early() {
    let compiled = roundhouse::erb::compile_erb("<%== yield\nend\ndef x\nfoo %>");
    assert!(compiled.contains("raw(("), "{compiled}");
}

#[test]
fn a_return_of_exactly_the_pair_is_accepted_and_any_other_exit_refused() {
    let mk = |body: &str| format!("def pagy(collection, **vars)\n      pagy, records = super\n      {body}\n      [pagy, records]\n    end");
    let accepted = [
        "return [pagy, records] if collection.nil?",
        "return pagy, records if collection.nil?",
        "return ([pagy, records]) if collection.nil?",
        "raise ActiveRecord::RecordNotFound if pagy.page > pagy.last",
        "[1].each { |x| next if x }",
        "[1].each { |x| next x }",
        "while true\n        break\n      end",
    ];
    let refused = [
        "return [records, pagy] if collection.nil?",
        "return pagy, records, 1 if collection.nil?",
        "return *[pagy, records] if collection.nil?",
        "return if collection.nil?",
        "return pagy if collection.nil?",
        "return [pagy, records.to_a] if collection.nil?",
        "next [nil, nil] if collection.nil?",
        "next if collection.nil?",
        "x = -> { return [nil, nil] }",
        "begin\n        return [nil, nil]\n      ensure\n        nil\n      end",
        "pagy.page > 1 ? (return [nil, nil]) : nil",
        "collection.nil? && (return [nil, nil])",
    ];
    let bad_acc: Vec<_> = accepted.iter().filter(|b| wrapper_is_refused(&mk(b))).collect();
    let bad_ref: Vec<_> = refused.iter().filter(|b| !wrapper_is_refused(&mk(b))).collect();
    assert!(bad_acc.is_empty() && bad_ref.is_empty(), "wrongly refused: {bad_acc:?}\nwrongly accepted: {bad_ref:?}");
}

fn lock_version(version: &str) -> String {
    format!(
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    pagy ({version})\n      json\n      yaml\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  pagy\n"
    )
}

#[test]
fn version_range_gate_accepts_modeled_and_refuses_others() {
    for ok in ["43.6.2", "43.6.3", "43.7.0", "43.7.1", "43.8.3", "43.8.4", "43.8.8", "43.8.13"] {
        let lock = lock_version(ok);
        let errs = errors(with_controller(Some(&lock), "@pagy, @articles = pagy(Article.order(:id))"));
        assert!(errs.is_empty(), "pagy {ok} should be accepted: {errs:?}");
    }
    for bad in ["8.6.3", "10.0.0", "42.9.9", "43.0.0", "43.6.1", "43.8.14", "43.8.17", "43.9.0", "44.0.0"] {
        let lock = lock_version(bad);
        let errs = errors(with_controller(Some(&lock), "@pagy, @articles = pagy(Article.order(:id))"));
        assert!(
            errs.iter().any(|e| e.contains(&format!("pagy {bad} is not modeled"))),
            "pagy {bad} should be refused: {errs:?}"
        );
    }
}

#[test]
fn pagy43_and_pagy9_initializer_and_boot_file_options_diagnostics() {
    let lock43 = lock_version("43.8.8");
    let lock9 = lock_version("9.3.5");
    let (ctrl_path, ctrl_src) = articles_controller("@pagy, @articles = pagy(Article.order(:id))");

    // Valid Pagy 43 initializer: Pagy::OPTIONS[:limit] = <int >= 1> + .freeze (last write wins).
    let files = tree(
        Some(&lock43),
        &[
            (ctrl_path, ctrl_src.as_str()),
            (
                "config/initializers/pagy.rb",
                "Pagy::OPTIONS[:limit] = 10\nPagy::OPTIONS[:limit] = 15\nPagy::OPTIONS.freeze\n",
            ),
        ],
    );
    let mut app = ingest_app_from_tree(files).expect("ingest");
    assert_eq!(app.pagy.options_limit, Some(15));
    assert!(app.pagy.options_frozen);
    let lower = roundhouse::session::analyze_and_lower(&mut app);
    let errs: Vec<String> = diagnose(&app)
        .into_iter()
        .chain(lower)
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert!(errs.is_empty(), "{errs:?}");

    // Every unmodeled/invalid initializer form on Pagy 43 produces a hard Error.
    let bad_inits: [(&str, &str); 12] = [
        ("Pagy::DEFAULT[:limit] = 10\n", "FrozenError"),
        ("require \"pagy/extras/overflow\"\n", "LoadError"),
        ("Pagy::OPTIONS.store(:limit, 10)\n", "Pagy::OPTIONS.store"),
        ("Pagy::OPTIONS.merge!(limit: 10)\n", "Pagy::OPTIONS.merge!"),
        ("Pagy::OPTIONS[:slots] = 5\n", "Pagy::OPTIONS[:slots]"),
        ("Pagy::OPTIONS[:limit] = 0\n", "Pagy::OPTIONS[:limit]"),
        ("Pagy::OPTIONS[:limit] = 10\nPagy::OPTIONS.freeze\nPagy::OPTIONS[:limit] = 20\n", "after `Pagy::OPTIONS.freeze`"),
        ("Pagy::OPTIONS[:limit] = 10 if Rails.env.production?\n", "Pagy::OPTIONS[:limit]"),
        ("if ENV[\"PAGY_LIMIT\"]\n  Pagy::OPTIONS[:limit] = 10\nend\n", "Pagy::OPTIONS[:limit]"),
        ("Rails.application.config.to_prepare do\n  Pagy::OPTIONS[:limit] = 10\nend\n", "Pagy::OPTIONS[:limit]"),
        ("return if Rails.env.test?\nPagy::OPTIONS[:limit] = 10\n", "Pagy::OPTIONS[:limit]"),
        ("return if Rails.env.test?\nPagy::OPTIONS.freeze\n", "Pagy::OPTIONS.freeze"),
    ];
    for (init_src, want) in bad_inits {
        let errs = errors(tree(
            Some(&lock43),
            &[(ctrl_path, ctrl_src.as_str()), ("config/initializers/pagy.rb", init_src)],
        ));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains(want)),
            "pagy 43 init {init_src:?}: wanted {want:?}, got {errs:?}"
        );
    }

    // Boot files outside host `config/initializers/`: environments, application.rb, and engine initializers
    // MUST error on BOTH Pagy 43 AND Pagy 9 (Pagy 9 defines no Pagy::OPTIONS -> NameError).
    let engine_lock43 = "PATH\n  remote: engines/billing\n  specs:\n    billing (0.1.0)\n\n\
        GEM\n  remote: https://rubygems.org/\n  specs:\n    pagy (43.8.8)\n\nDEPENDENCIES\n  pagy\n  billing!\n";
    let engine_lock9 = "PATH\n  remote: engines/billing\n  specs:\n    billing (0.1.0)\n\n\
        GEM\n  remote: https://rubygems.org/\n  specs:\n    pagy (9.3.5)\n\nDEPENDENCIES\n  pagy\n  billing!\n";
    let boot_cases: Vec<(&str, &str, Vec<(&str, &str)>)> = vec![
        (
            "config/environments/production.rb",
            "production.rb",
            vec![("config/environments/production.rb", "Rails.application.configure do\n  Pagy::OPTIONS[:limit] = 7\nend\n")],
        ),
        (
            "config/application.rb",
            "application.rb",
            vec![("config/application.rb", "module Demo\n  class Application < Rails::Application\n    Pagy::OPTIONS[:limit] = 7\n  end\nend\n")],
        ),
        (
            "config/environment.rb",
            "environment.rb",
            vec![("config/environment.rb", "Rails.application.initialize!\nPagy::OPTIONS[:limit] = 7\n")],
        ),
        (
            "engine initializer",
            "engines/billing/config/initializers/pagy.rb",
            vec![
                ("engines/billing/lib/billing/engine.rb", "module Billing\n  class Engine < ::Rails::Engine\n  end\nend\n"),
                ("engines/billing/config/initializers/pagy.rb", "Pagy::OPTIONS[:limit] = 7\n"),
            ],
        ),
    ];
    for (label, want_loc, extra_files) in boot_cases {
        // Pagy 43
        let mut f43 = vec![(ctrl_path, ctrl_src.as_str())];
        f43.extend(extra_files.iter().copied());
        let l43 = if label == "engine initializer" { engine_lock43 } else { lock43.as_str() };
        let errs43 = errors(tree(Some(l43), &f43));
        assert!(
            errs43.iter().any(|e| e.contains("Pagy::OPTIONS") && e.contains(want_loc)),
            "pagy 43 {label}: got {errs43:?}"
        );
        // Pagy 9 (Opus condition #1: NameError at boot on Pagy 9 too!)
        let mut f9 = vec![
            ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include Pagy::Backend\nend\n"),
            ("app/views/articles/index.html.erb", "<%= @pagy.page %>\n"),
            (ctrl_path, ctrl_src.as_str()),
        ];
        f9.extend(extra_files.iter().copied());
        let l9 = if label == "engine initializer" { engine_lock9 } else { lock9.as_str() };
        let errs9 = errors(tree(Some(l9), &f9));
        assert!(
            errs9.iter().any(|e| e.contains("Pagy::OPTIONS") && e.contains("NameError")),
            "pagy 9 {label}: got {errs9:?}"
        );
    }
    // Also host initializer `Pagy::OPTIONS` on Pagy 9 -> NameError diagnostic.
    let errs9_init = errors(tree(
        Some(&lock9),
        &[
            ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include Pagy::Backend\nend\n"),
            ("app/views/articles/index.html.erb", "<%= @pagy.page %>\n"),
            (ctrl_path, ctrl_src.as_str()),
            ("config/initializers/pagy.rb", "Pagy::OPTIONS[:limit] = 10\n"),
        ],
    ));
    assert!(
        errs9_init.iter().any(|e| e.contains("Pagy::OPTIONS") && e.contains("NameError")),
        "pagy 9 host init: {errs9_init:?}"
    );
}

#[test]
fn items_warning_reflects_configured_options_limit() {
    let lock = lock_version("43.8.8");
    let (ctrl_path, ctrl_src) = articles_controller("@pagy, @articles = pagy(Article.order(:id), items: 50)");
    let files = tree(
        Some(&lock),
        &[
            (ctrl_path, ctrl_src.as_str()),
            ("config/initializers/pagy.rb", "Pagy::OPTIONS[:limit] = 10\nPagy::OPTIONS.freeze\n"),
        ],
    );
    let mut app = ingest_app_from_tree(files).expect("ingest");
    let lower = roundhouse::session::analyze_and_lower(&mut app);
    let all: Vec<_> = diagnose(&app).into_iter().chain(lower).collect();
    assert!(!all.iter().any(|d| d.severity == Severity::Error), "{all:?}");
    assert!(
        all.iter().any(|d| d.severity == Severity::Warning
            && d.message.contains("pagy(..., items:)")
            && d.message.contains("page size stays 10")),
        "{all:?}"
    );
}

#[test]
fn pagy_countless_object_enforces_same_argument_refusal_as_pagy() {
    let call = "@pagy, @articles = pagy(:countless, Article.order(:id))";
    for view_line in ["<%== @pagy.series_nav(id: \"nav\") %>", "<%== @pagy.info_tag(item_name: \"posts\") %>"] {
        let view = format!("{VIEW}{view_line}\n");
        let (path, src) = articles_controller(call);
        let errs = errors(tree(
            Some(LOCK),
            &[(path, src.as_str()), ("app/views/articles/index.html.erb", view.as_str())],
        ));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains("takes no arguments here")),
            "{view_line}: {errs:?}"
        );
    }
    let view = format!("{VIEW}<%= @pagy.page_url(:next) %>\n");
    let (path, src) = articles_controller(call);
    let errs = errors(tree(
        Some(LOCK),
        &[(path, src.as_str()), ("app/views/articles/index.html.erb", view.as_str())],
    ));
    assert!(
        errs.iter().any(|e| e.contains("no known method `page_url` on Pagy::Countless")),
        "{errs:?}"
    );
}

#[test]
fn wrapper_allowlist_for_implicit_and_explicit_calls() {
    let run_with_wrapper = |header: &str, call: &str| -> Vec<String> {
        let concern = format!(
            "module Pagination\n  extend ActiveSupport::Concern\n\n  module BoundsCheck\n    def pagy({header})\n      pagy, records = super\n      raise ActiveRecord::RecordNotFound if pagy.page > pagy.last\n      [pagy, records]\n    end\n  end\n\n  included do\n    include Pagy::Method\n    prepend BoundsCheck\n  end\nend\n"
        );
        let (path, src) = articles_controller(call);
        errors(tree(
            Some(LOCK),
            &[
                (path, src.as_str()),
                ("app/controllers/concerns/pagination.rb", concern.as_str()),
                (
                    "app/controllers/application_controller.rb",
                    "class ApplicationController < ActionController::Base\n  include Pagination\nend\n",
                ),
            ],
        ))
    };

    let implicit = "@pagy, @articles = pagy(Article.order(:id), limit: 3)";
    let explicit_offset = "@pagy, @articles = pagy(:offset, Article.order(:id), limit: 3)";
    let explicit_countless = "@pagy, @articles = pagy(:countless, Article.order(:id), limit: 3)";

    // Forwarding wrappers accepted for BOTH implicit and explicit calls.
    for header in ["*args, **vars", "*, **", "..."] {
        for call in [implicit, explicit_offset, explicit_countless] {
            let errs = run_with_wrapper(header, call);
            assert!(errs.is_empty(), "wrapper ({header}) with {call}: {errs:?}");
        }
    }

    // `(collection, **vars)` accepted for implicit ONLY, refused for explicit.
    assert!(run_with_wrapper("collection, **vars", implicit).is_empty());
    for call in [explicit_offset, explicit_countless] {
        let errs = run_with_wrapper("collection, **vars", call);
        assert!(
            errs.iter().any(|e| e.contains("wrapper takes `(collection, **vars)`")),
            "(collection, **vars) with {call}: {errs:?}"
        );
    }

    // Every other wrapper signature refused for BOTH implicit and explicit calls.
    for header in [
        "paginator = :offset, collection, **vars",
        "collection, options = {}",
        "collection, extra = nil, **vars",
        "collection, page:, **vars",
        "*args",
        "first, *rest",
    ] {
        for call in [implicit, explicit_offset] {
            let errs = run_with_wrapper(header, call);
            assert!(
                errs.iter().any(|e| e.contains("wrapper signature is not modeled")),
                "wrapper ({header}) with {call} should be refused: {errs:?}"
            );
        }
    }

    // Explicit-argument `super(args.last, **vars)` refused at ingest (`passes_through` requires strict zsuper).
    assert!(wrapper_is_refused(
        "def pagy(*args, **vars)\n      pagy, records = super(args.last, **vars)\n      [pagy, records]\n    end"
    ));
}

#[test]
fn keyword_splats_and_forwarding_remain_honestly_refused() {
    let cases = [
        (
            "KeywordSplat",
            "class ArticlesController < ApplicationController\n  def index\n    @pagy, @articles = paginate_with(Article.order(:id), limit: 5)\n  end\n  private\n  def paginate_with(scope, **opts)\n    pagy(:offset, scope, **opts)\n  end\nend\n",
        ),
        (
            "ForwardKeywords",
            "class ArticlesController < ApplicationController\n  def index\n    @pagy, @articles = paginate_with(Article.order(:id), limit: 5)\n  end\n  private\n  def paginate_with(scope, **)\n    pagy(:offset, scope, **)\n  end\nend\n",
        ),
        (
            "ForwardKeywordsWithPairs",
            "class ArticlesController < ApplicationController\n  def index\n    @pagy, @articles = paginate_with(Article.order(:id), page: 2)\n  end\n  private\n  def paginate_with(scope, **)\n    pagy(:offset, scope, limit: 5, **)\n  end\nend\n",
        ),
    ];
    for (label, ctrl) in cases {
        let errs = errors(tree(Some(LOCK), &[("app/controllers/articles_controller.rb", ctrl)]));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains("keyword splat")),
            "{label}: expected keyword splat refusal, got {errs:?}"
        );
    }
}

#[test]
fn strict_target_ledgers_explicit_and_countless_pagy() {
    use roundhouse::project::{target_files, BuildTarget};
    for body in [
        "@pagy, @articles = pagy(:offset, Article.order(:id), limit: 3)",
        "@pagy, @articles = pagy(:countless, Article.order(:id), limit: 3)",
    ] {
        let mut app = ingest_app_from_tree(with_controller(Some(LOCK), body)).expect("ingest");
        roundhouse::session::analyze_and_lower(&mut app);
        for target in [BuildTarget::Python, BuildTarget::Typescript, BuildTarget::Go] {
            let (files, diags) = roundhouse::emit::diagnostics::scope(|| {
                target_files(&app, std::path::Path::new("."), target)
            });
            files.expect("target files");
            assert!(
                diags.iter().any(|d| d.severity == Severity::Error
                    && matches!(&d.kind, roundhouse::diagnostic::DiagnosticKind::Unsupported { construct, .. } if construct.as_str() == "pagy")),
                "{body} on {target:?}: {diags:?}"
            );
        }
    }
}

/// Directly exercise the shared (non-CRuby-overlaid) `runtime/ruby/action_controller/pagy.rb`
/// 64-bit integer overflow guards and `countless_fetch_limit` so Spinel safety is pinned
/// independently of `pagy_cruby.rb`.
#[test]
fn shared_runtime_guards_64bit_overflow_and_countless_fetch_limit() {
    let script = r##"
      require_relative "runtime/ruby/action_controller/pagy"
      def assert_eq(got, want, label)
        raise "#{label}: got #{got.inspect}, want #{want.inspect}" unless got == want
      end
      def assert_range_error(label)
        begin
          yield
          raise "#{label}: expected RangeError, did not raise"
        rescue RangeError
        end
      end

      assert_eq(Pagy.parse_int(42), 42, "int")
      assert_eq(Pagy.parse_int(3.9), 3, "float")
      assert_eq(Pagy.parse_int("9223372036854775807"), 9223372036854775807, "i64 max")
      assert_eq(Pagy.parse_int("-9223372036854775808"), -9223372036854775808, "i64 min")
      assert_eq(Pagy.parse_int("00000000000000000000005"), 5, "leading zeros")
      assert_eq(Pagy.parse_int("1_0"), 10, "single underscore")
      assert_eq(Pagy.parse_int("1__0"), 1, "double underscore")
      assert_eq(Pagy.parse_int("abc"), 0, "non-numeric")
      assert_eq(Pagy.parse_int(true), nil, "bool returns nil")

      assert_range_error("i64 max + 1") { Pagy.parse_int("9223372036854775808") }
      assert_range_error("20-digit bignum") { Pagy.parse_int("99999999999999999999") }
      assert_eq(Pagy.parse_int("-9223372036854775809"), -9223372036854775808, "negative overflow saturates to i64 min")
      assert_eq(Pagy.parse_int("-99999999999999999999"), -9223372036854775808, "20-digit negative saturates to i64 min")
      assert_eq(Pagy.page_param("page=-99999999999999999999"), 1, "negative overflow page param floors to 1")
      c_neg = Pagy.build_countless(nil, "/articles", "page=2+-99999999999999999999")
      assert_eq([c_neg.page, c_neg.last], [2, 1], "negative overflow known_last ignored")

      assert_range_error("float 1e20") { Pagy.parse_int(1e20) }
      assert_range_error("float NaN") { Pagy.parse_int(Float::NAN) }
      assert_range_error("float +Inf") { Pagy.parse_int(Float::INFINITY) }
      assert_range_error("float -Inf") { Pagy.parse_int(-Float::INFINITY) }

      Pagy.clamp_offset = false
      assert_range_error("unclamped safe_offset overflow") { Pagy.safe_offset(2, Pagy::MAX_OFFSET) }
      Pagy.clamp_offset = true
      assert_eq(Pagy.safe_offset(2, Pagy::MAX_OFFSET), Pagy::MAX_OFFSET, "clamped safe_offset")

      assert_eq(Pagy.countless_fetch_limit(20), 21, "fetch limit 20")
      assert_range_error("fetch limit MAX_OFFSET") { Pagy.countless_fetch_limit(Pagy::MAX_OFFSET) }

      # After loading CRuby overlay, unclamped safe_offset and negative overflow keep exact Bignums.
      require_relative "runtime/spinel/scaffold/ruby_overlay/runtime/pagy_cruby"
      Pagy.clamp_offset = false
      assert_eq(Pagy.safe_offset(2, 99999999999999999999), 199999999999999999996, "cruby unclamped safe_offset bignum")
      assert_eq(Pagy.parse_int("-99999999999999999999"), -99999999999999999999, "cruby negative overflow bignum")
      puts "PASS"
    "##;
    let out = std::process::Command::new("ruby")
        .args(["-e", script])
        .output()
        .expect("spawn ruby");
    assert!(
        out.status.success(),
        "shared pagy.rb overflow guard test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

#[test]
fn bare_array_limit_and_page_are_refused_while_params_reads_are_accepted() {
    for ok in [
        "@pagy, @articles = pagy(Article.order(:id), page: params[:page], limit: params[:limit])",
        "@pagy, @articles = pagy(:countless, Article.order(:id), page: params[:page], limit: params[:limit])",
    ] {
        let errs = errors(with_controller(Some(LOCK), ok));
        assert!(errs.is_empty(), "{ok}: {errs:?}");
    }
    for (bad, opt) in [
        ("@pagy, @articles = pagy(Article.order(:id), limit: [10])", "`limit:`"),
        ("@pagy, @articles = pagy(Article.order(:id), page: [1])", "`page:`"),
        ("@pagy, @articles = pagy(:countless, Article.order(:id), page: [1])", "`page:`"),
        ("p = params[:x] ? [1] : nil\n    @pagy, @articles = pagy(Article.order(:id), page: p)", "`page:`"),
    ] {
        let errs = errors(with_controller(Some(LOCK), bad));
        assert!(
            errs.iter().any(|e| e.contains("pagy") && e.contains(opt)),
            "{bad}: wanted refusal for {opt}, got {errs:?}"
        );
    }
}

#[test]
fn wrapper_allowlist_combines_stacked_ancestors_and_descendant_overrides() {
    let bounds_concern = |header: &str| {
        format!(
            "module Pagination\n  extend ActiveSupport::Concern\n\n  module BoundsCheck\n    def pagy({header})\n      pagy, records = super\n      raise ActiveRecord::RecordNotFound if pagy.page > pagy.last\n      [pagy, records]\n    end\n  end\n\n  included do\n    include Pagy::Method\n    prepend BoundsCheck\n  end\nend\n"
        )
    };

    // 1. Stacked wrappers: ApplicationController has `(collection, **vars)` AND
    // ArticlesController defines `(*args, **vars)`. Most restrictive (`ImplicitOnly`)
    // wins: explicit `:offset` / `:countless` are refused, implicit is accepted.
    let sub_forwarding = |call: &str| {
        format!(
            "class ArticlesController < ApplicationController\n  def index\n    {call}\n  end\n\n  private\n\n  def pagy(*args, **vars)\n    pagy, records = super\n    [pagy, records]\n  end\nend\n"
        )
    };
    for (call, expect_ok) in [
        ("@pagy, @articles = pagy(Article.order(:id), limit: 3)", true),
        ("@pagy, @articles = pagy(:offset, Article.order(:id), limit: 3)", false),
        ("@pagy, @articles = pagy(:countless, Article.order(:id), limit: 3)", false),
    ] {
        let errs = errors(tree(
            Some(LOCK),
            &[
                ("app/controllers/concerns/pagination.rb", &bounds_concern("collection, **vars")),
                ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include Pagination\nend\n"),
                ("app/controllers/articles_controller.rb", &sub_forwarding(call)),
            ],
        ));
        if expect_ok {
            assert!(errs.is_empty(), "stacked implicit {call}: {errs:?}");
        } else {
            assert!(
                errs.iter().any(|e| e.contains("wrapper takes `(collection, **vars)`")),
                "stacked explicit {call} should be refused: {errs:?}"
            );
        }
    }

    // 2. Positive stacked case: both ApplicationController and ArticlesController are `Forwarding`.
    for call in [
        "@pagy, @articles = pagy(Article.order(:id), limit: 3)",
        "@pagy, @articles = pagy(:offset, Article.order(:id), limit: 3)",
        "@pagy, @articles = pagy(:countless, Article.order(:id), limit: 3)",
    ] {
        let errs = errors(tree(
            Some(LOCK),
            &[
                ("app/controllers/concerns/pagination.rb", &bounds_concern("*args, **vars")),
                ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include Pagination\nend\n"),
                ("app/controllers/articles_controller.rb", &sub_forwarding(call)),
            ],
        ));
        assert!(errs.is_empty(), "stacked both forwarding {call}: {errs:?}");
    }

    // 3. Descendant override: helper on ApplicationController calls `pagy(:countless, ...)`
    // while subclass ArticlesController defines `def pagy(collection, **vars)` -> refused!
    let helper_concern = "module SearchHelper\n  extend ActiveSupport::Concern\n\n  private\n\n  def paginate_scope(scope)\n    pagy(:countless, scope, limit: 3)\n  end\nend\n";
    let errs_desc = errors(tree(
        Some(LOCK),
        &[
            ("app/controllers/concerns/search_helper.rb", helper_concern),
            ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  include SearchHelper\nend\n"),
            (
                "app/controllers/articles_controller.rb",
                "class ArticlesController < ApplicationController\n  def index\n    @pagy, @articles = paginate_scope(Article.order(:id))\n  end\n\n  private\n\n  def pagy(collection, **vars)\n    pagy, records = super\n    [pagy, records]\n  end\nend\n",
            ),
        ],
    ));
    assert!(
        errs_desc.iter().any(|e| e.contains("wrapper takes `(collection, **vars)`")),
        "descendant ImplicitOnly wrapper should refuse ancestor :countless call: {errs_desc:?}"
    );
}

#[test]
fn spinel_emit_and_rbs_signature_are_valid() {
    use roundhouse::project::{target_files, BuildTarget};
    let lock = lock_version("43.8.8");
    let (path, src) = articles_controller("@pagy, @articles = pagy(:countless, Article.order(:id), limit: 3)");
    let mut app = ingest_app_from_tree(tree(
        Some(&lock),
        &[
            (path, src.as_str()),
            ("config/initializers/pagy.rb", "Pagy::OPTIONS[:limit] = 10\nPagy::OPTIONS.freeze\n"),
        ],
    ))
    .expect("ingest");
    roundhouse::session::analyze_and_lower(&mut app);
    let files = target_files(&app, std::path::Path::new("."), BuildTarget::Spinel).expect("spinel target files");
    let pagy_rb = &files
        .iter()
        .find(|(p, _)| p == "runtime/action_controller/pagy.rb")
        .expect("pagy.rb emitted for Spinel")
        .1;
    assert!(pagy_rb.contains("Pagy.default_limit = 10"));
    assert!(pagy_rb.contains("Pagy.clamp_offset = true"));
    assert!(pagy_rb.contains("Pagy.floor_countless_page = true"));
    let check_rb = std::process::Command::new("ruby")
        .args(["-c", "-e", pagy_rb])
        .output()
        .expect("ruby -c");
    assert!(
        check_rb.status.success(),
        "emitted Spinel pagy.rb failed `ruby -c`:\n{}",
        String::from_utf8_lossy(&check_rb.stderr)
    );
    let check_rbs = std::process::Command::new("ruby")
        .args(["-rrbs", "-e", r#"RBS::Parser.parse_signature(File.read("runtime/ruby/action_controller/pagy.rbs"))"#])
        .output()
        .expect("ruby -rrbs");
    assert!(
        check_rbs.status.success(),
        "pagy.rbs failed RBS::Parser.parse_signature:\n{}",
        String::from_utf8_lossy(&check_rbs.stderr)
    );
}

const MULTI_MODEL_SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :articles do |t|
    t.string :title
    t.text :body
  end
  create_table :comments do |t|
    t.integer :article_id
    t.string :commenter
    t.text :body
  end
end
"#;

const MULTI_MODEL_VIEW: &str = "<% if @pagy.last > 1 %>\n  <%== @pagy.series_nav %>\n<% end %>\n<%= @pagy.info_tag %>\n<p><%= @pagy.count %> / <%= @pagy.page %> / <%= @pagy.limit %> / <%= @pagy.in %> / <%= @pagy.next %></p>\n<% @records.each do |record| %>\n  <%= record.body %>\n<% end %>\n";

const PAGY9_MULTI_MODEL_VIEW: &str = "<p><%= @pagy.count %> / <%= @pagy.page %> / <%= @pagy.limit %> / <%= @pagy.last %> / <%= @pagy.next %></p>\n<% @records.each do |record| %>\n  <%= record.body %>\n<% end %>\n";

fn multi_model_tree(lock: &str, view: &str, extra: &[(&str, &str)]) -> HashMap<PathBuf, Vec<u8>> {
    let mut overrides: Vec<(&str, &str)> = vec![
        ("db/schema.rb", MULTI_MODEL_SCHEMA),
        ("app/models/comment.rb", "class Comment < ApplicationRecord\nend\n"),
        ("app/views/articles/index.html.erb", view),
    ];
    overrides.extend_from_slice(extra);
    tree(Some(lock), &overrides)
}

#[test]
fn multi_model_relation_unions_type_in_pagy43_offset_and_countless() {
    let lock = lock_version("43.8.8");

    let valid_cases = [
        (
            "implicit offset over two-model relation union",
            "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(scope, limit: 2)\n    @bodies = @records.map(&:body)",
        ),
        (
            "explicit offset with count_over over two-model relation union",
            "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(:offset, scope, limit: 2, count_over: true)\n    @bodies = @records.map(&:body)",
        ),
        (
            "offset over two-model relation plus Array union",
            "scope = if params[:kind] == \"comments\"\n      Comment.order(:id)\n    elsif params[:kind] == \"array\"\n      Article.order(:id).to_a\n    else\n      Article.order(:id)\n    end\n    @pagy, @records = pagy(scope, limit: 2)\n    @bodies = @records.map(&:body)",
        ),
        (
            "countless over two-model relation union",
            "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(:countless, scope, limit: 2)\n    @bodies = @records.map(&:body)",
        ),
    ];

    for (label, body) in valid_cases {
        let (path, src) = articles_controller(body);
        let errs = errors(multi_model_tree(&lock, MULTI_MODEL_VIEW, &[(path, src.as_str())]));
        assert!(errs.is_empty(), "{label}: {errs:?}");
    }

    // Calling a method missing on EVERY arm of the union is still rejected for
    // both `:offset` and `:countless`.
    for (label, call) in [
        ("offset", "pagy(scope, limit: 2)"),
        ("countless", "pagy(:countless, scope, limit: 2)"),
    ] {
        let body = format!(
            "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = {call}\n    @bad = @records.map(&:no_such_attr)"
        );
        let (path, src) = articles_controller(&body);
        let errs = errors(multi_model_tree(&lock, MULTI_MODEL_VIEW, &[(path, src.as_str())]));
        assert!(
            errs.iter().any(|e| e.contains("no_such_attr")),
            "{label} missing method on all arms should be rejected: {errs:?}"
        );
        assert!(
            !errs.iter().any(|e| e.contains("pagy")),
            "{label} should not emit a pagy refusal: {errs:?}"
        );
    }
}

#[test]
fn multi_model_relation_union_refusals_and_pagy9() {
    let lock43 = lock_version("43.8.8");

    // `:countless` still refuses any union containing an Array arm.
    let (path, src) = articles_controller(
        "scope = if params[:kind] == \"comments\"\n      Comment.order(:id)\n    elsif params[:kind] == \"array\"\n      Article.order(:id).to_a\n    else\n      Article.order(:id)\n    end\n    @pagy, @records = pagy(:countless, scope, limit: 2)",
    );
    let errs = errors(multi_model_tree(&lock43, MULTI_MODEL_VIEW, &[(path, src.as_str())]));
    assert!(
        errs.iter().any(|e| e.contains("pagy") && e.contains("paginating an Array with `:countless` is not modeled")),
        "countless with array arm should be refused: {errs:?}"
    );

    // `:offset` still refuses any union containing `nil`.
    let (path, src) = articles_controller(
        "scope = if params[:kind] == \"comments\"\n      Comment.order(:id)\n    elsif params[:kind] == \"articles\"\n      Article.order(:id)\n    else\n      nil\n    end\n    @pagy, @records = pagy(scope, limit: 2)",
    );
    let errs = errors(multi_model_tree(&lock43, MULTI_MODEL_VIEW, &[(path, src.as_str())]));
    assert!(
        errs.iter().any(|e| e.contains("pagy") && e.contains("must be an ActiveRecord scope or an Array")),
        "offset with nil arm should be refused: {errs:?}"
    );

    // Pagy 9 accepts a multi-model Relation union and still refuses Relation | Array.
    let lock9 = lock_version("9.3.5");
    let app_ctrl = "class ApplicationController < ActionController::Base\n  include Pagy::Backend\nend\n";

    let (path, src) = articles_controller(
        "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(scope, limit: 2)\n    @bodies = @records.map(&:body)",
    );
    let errs = errors(multi_model_tree(
        &lock9,
        PAGY9_MULTI_MODEL_VIEW,
        &[
            ("app/controllers/application_controller.rb", app_ctrl),
            (path, src.as_str()),
        ],
    ));
    assert!(errs.is_empty(), "pagy 9 multi-model relation union: {errs:?}");

    let (path, src) = articles_controller(
        "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(scope, limit: 2)\n    @bad = @records.map(&:no_such_attr)",
    );
    let errs = errors(multi_model_tree(
        &lock9,
        PAGY9_MULTI_MODEL_VIEW,
        &[
            ("app/controllers/application_controller.rb", app_ctrl),
            (path, src.as_str()),
        ],
    ));
    assert!(
        errs.iter().any(|e| e.contains("no_such_attr")),
        "pagy 9 missing method on all arms should be rejected: {errs:?}"
    );

    let (path, src) = articles_controller(
        "scope = params[:kind] == \"comments\" ? Comment.order(:id).to_a : Article.order(:id)\n    @pagy, @records = pagy(scope, limit: 2)",
    );
    let errs = errors(multi_model_tree(
        &lock9,
        PAGY9_MULTI_MODEL_VIEW,
        &[
            ("app/controllers/application_controller.rb", app_ctrl),
            (path, src.as_str()),
        ],
    ));
    assert!(
        errs.iter().any(|e| e.contains("pagy") && e.contains("must be an ActiveRecord scope the analysis can type")),
        "pagy 9 Relation | Array should be refused: {errs:?}"
    );
}

#[test]
fn partly_untyped_multi_model_relation_union_is_not_a_second_error() {
    let lock = lock_version("43.8.8");
    for (label, call) in [
        ("offset", "pagy(visible(params[:kind]), limit: 2)"),
        ("countless", "pagy(:countless, visible(params[:kind]), limit: 2)"),
    ] {
        let src = format!(
            "class ArticlesController < ApplicationController\n  def index\n    @pagy, @records = {call}\n  end\n\n  private\n\n  def visible(kind)\n    return Article.order(:id) if kind == \"articles\"\n    return Comment.order(:id) if kind == \"comments\"\n    Article.no_such_scope(kind)\n  end\nend\n"
        );
        let errs = errors(multi_model_tree(
            &lock,
            MULTI_MODEL_VIEW,
            &[("app/controllers/articles_controller.rb", src.as_str())],
        ));
        assert!(
            errs.iter().any(|e| e.contains("no_such_scope")),
            "{label}: expected root error for no_such_scope, got {errs:?}"
        );
        assert!(
            !errs.iter().any(|e| e.contains("pagy")),
            "{label}: expected no second pagy refusal, got {errs:?}"
        );
        assert!(
            !errs.iter().any(|e| e.contains("@records has no known type") || e.contains("@pagy has no known type")),
            "{label}: expected @pagy and @records to stay typed, got {errs:?}"
        );
    }
}

#[test]
fn multi_model_relation_union_spinel_emit_is_valid() {
    use roundhouse::project::{target_files, BuildTarget};
    let lock = lock_version("43.8.8");

    let cases = [
        (
            "offset_union",
            "scope = if params[:kind] == \"comments\"\n      Comment.order(:id)\n    elsif params[:kind] == \"array\"\n      Article.order(:id).to_a\n    else\n      Article.order(:id)\n    end\n    @pagy, @records = pagy(scope, limit: 2)",
        ),
        (
            "countless_union",
            "scope = params[:kind] == \"comments\" ? Comment.order(:id) : Article.order(:id)\n    @pagy, @records = pagy(:countless, scope, limit: 2)",
        ),
    ];

    for (label, body) in cases {
        let (path, src) = articles_controller(body);
        let mut app = ingest_app_from_tree(multi_model_tree(
            &lock,
            MULTI_MODEL_VIEW,
            &[(path, src.as_str())],
        ))
        .expect("ingest");
        let lower_diags = roundhouse::session::analyze_and_lower(&mut app);
        let analysis_errs: Vec<_> = diagnose(&app)
            .into_iter()
            .chain(lower_diags)
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message)
            .collect();
        assert!(analysis_errs.is_empty(), "{label} analysis errors: {analysis_errs:?}");

        let (files_res, emit_diags) = roundhouse::emit::diagnostics::scope(|| {
            target_files(&app, std::path::Path::new("."), BuildTarget::Spinel)
        });
        let files = files_res.expect("spinel target files");
        let emit_errs: Vec<_> = emit_diags
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.message)
            .collect();
        assert!(emit_errs.is_empty(), "{label} spinel emit errors: {emit_errs:?}");

        let mut checked_controller = false;
        let mut checked_view = false;
        let mut checked_pagy = false;
        for (rel, content) in &files {
            let is_target = rel == "runtime/action_controller/pagy.rb"
                || rel == "app/controllers/articles_controller.rb"
                || (rel.ends_with(".rb") && rel.contains("views") && rel.contains("articles"));
            if !is_target {
                continue;
            }
            if rel == "runtime/action_controller/pagy.rb" {
                checked_pagy = true;
            } else if rel == "app/controllers/articles_controller.rb" {
                checked_controller = true;
            } else {
                checked_view = true;
            }
            let check = std::process::Command::new("ruby")
                .args(["-c", "-e", content])
                .output()
                .expect("ruby -c");
            assert!(
                check.status.success(),
                "{label}: emitted Spinel {rel} failed `ruby -c`:\n{}",
                String::from_utf8_lossy(&check.stderr)
            );
        }
        assert!(checked_pagy, "{label}: missing runtime/action_controller/pagy.rb");
        assert!(checked_controller, "{label}: missing app/controllers/articles_controller.rb");
        assert!(checked_view, "{label}: missing emitted Spinel view for articles");
    }
}
