//! A load hook an app model fires: `ActiveSupport.run_load_hooks(:name, self)`
//! in the model's class body, and the `ActiveSupport.on_load(:name) do … end`
//! an initializer registered for it.
//!
//! Rails keeps a table of blocks per hook name. `run_load_hooks` walks that
//! table and runs each block as `base.class_eval(&block)`, so a block
//! registered in `config/initializers` declares its `class_attribute`, its
//! `def`s and its scopes on the model, at the point in the class body where
//! the model fires the hook. Initializers run before the app's models load,
//! so that is where a block from `config/initializers` runs. One registered
//! after the class has loaded would run at registration instead, after the
//! whole class body, where a later `def` of the same name in the body would
//! lose to it; a compile splices it at the `run_load_hooks` call either way.
//!
//! None of that was carried: the model's `run_load_hooks` statement was a body
//! item no target lowers, the block stayed in the initializer, and
//! `roundhouse check` was quiet — 0 errors while the emitted app lacked
//! everything the block declares and raised `NoMethodError` on first use. The
//! only trace was the initializer ledger's `unconsumed_initializer` warning,
//! which says the opposite of the truth here.
//!
//! This module is the table. [`gather`] reads the app's `config/initializers`
//! once, before the models, and records every top-level
//! `ActiveSupport.on_load(:name)` block with the shape Rails can `class_eval`;
//! [`splices`] answers a model's class body which blocks its `run_load_hooks`
//! statements run; `model::ingest_model` walks those statements as the model's
//! own, with spans naming the initializer they were written in. A block whose
//! shape cannot be class_eval'd is still recorded, so the model that fires it
//! reports an error naming both rather than dropping it; [`spliced`] answers
//! the initializer ledger, so a hook that did run is not reported unconsumed.
//!
//! Out of scope, and still reported elsewhere or unconsumed: hooks registered
//! in `lib/` or an engine (`on_load_reopen` owns the framework names there),
//! and a hook no model body fires.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ruby_prism::Node;

use crate::app::App;
use crate::diagnostic::Diagnostic;
use crate::dialect::{LibraryClass, MethodReceiver};
use crate::expr::ExprNode;
use crate::ident::{ClassId, Symbol};
use crate::span::Span;
use crate::vfs::Vfs;

use super::util::{constant_id_str, constant_path_of, flatten_statements, symbol_or_string_value};
use super::{IngestError, IngestResult, prism, sources};

use crate::ingest::prism_api::PrismLocation;

/// The construct an unspliceable hook is reported as, and the one a statement
/// of a spliced block the model ingest refuses is.
pub(super) const ON_LOAD: &str = "ActiveSupport.on_load";
pub(super) const ON_LOAD_STATEMENT: &str = "ActiveSupport.on_load block statement";

/// Load hook name and target class for custom Turbo Stream actions.
pub(crate) const TURBO_STREAMS_TAG_BUILDER_HOOK: &str = "turbo_streams_tag_builder";
pub(crate) const TURBO_STREAMS_TAG_BUILDER_CLASS: &str = "Turbo::Streams::TagBuilder";

/// Built-in and internal method names on `Turbo::Streams::TagBuilder` that an
/// `ActiveSupport.on_load(:turbo_streams_tag_builder)` block (or any module it
/// includes) must not override.
///
/// Note: `turbo_stream_dom_id` is reserved here so app code cannot shadow our
/// runtime `ActionHelper` helper, even though it is NOT registered as a
/// callable method on `Turbo::Streams::TagBuilder` in the analyzer registry
/// (real `turbo-rails` does not expose `turbo_stream_dom_id`).
pub(crate) const TAG_BUILDER_RESERVED_METHODS: &[&str] = &[
    "append",
    "prepend",
    "replace",
    "update",
    "before",
    "after",
    "remove",
    "refresh",
    "append_all",
    "prepend_all",
    "replace_all",
    "update_all",
    "before_all",
    "after_all",
    "remove_all",
    "action",
    "action_all",
    "render_template",
    "render_record",
    "initialize",
    "turbo_stream_action_tag",
    "turbo_stream_refresh_tag",
    "turbo_stream_dom_id",
];

pub(crate) fn is_reserved_tag_builder_method(name: &str) -> bool {
    TAG_BUILDER_RESERVED_METHODS.contains(&name)
}

/// A validated `ActiveSupport.on_load(:turbo_streams_tag_builder)` reopen
/// waiting for all library classes to be ingested so included modules can be
/// lexically resolved and checked against [`TAG_BUILDER_RESERVED_METHODS`].
struct PendingTagBuilderBlock {
    lc: LibraryClass,
    /// Enclosing module/class nesting at the `on_load` call (outermost first),
    /// for lexical resolution of unrooted `include` paths (e.g. inside a Railtie).
    scope: Vec<String>,
    /// Whether each corresponding entry of `lc.include_entries()` was written
    /// rooted (`::Mod`).
    rooted_includes: Vec<bool>,
}

/// One top-level `ActiveSupport.on_load(:name) do … end` of an initializer.
struct Hook {
    /// `:name`, without the colon.
    name: String,
    /// The initializer file, as ingest names it for spans.
    file: String,
    /// The same file relative to the app root: how the initializer ledger
    /// names a statement it reports, so the two can be matched.
    shown: String,
    /// The whole file, parsed again by the model that splices the block (the
    /// block's statements must carry spans into this text).
    text: Rc<Vec<u8>>,
    /// The `ActiveSupport.on_load(…)` call, for a refusal's span.
    span: Span,
    /// What keeps Rails from running the block the way a class body is run,
    /// when something does.
    refusal: Option<String>,
    /// The model whose class body the block was spliced into.
    spliced: Option<String>,
}

thread_local! {
    static HOOKS: RefCell<Vec<Hook>> = const { RefCell::new(Vec::new()) };
    static IN_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENDING_TAG_BUILDER_BLOCKS: RefCell<Vec<PendingTagBuilderBlock>> = const { RefCell::new(Vec::new()) };
}

/// A spliced hook statement is being ingested while this lives: a
/// declaration the model ingest would drop with a warning (a declined
/// `with_options`) is an error instead, which the hook reports.
pub(super) struct InHook(bool);

impl InHook {
    pub(super) fn enter() -> Self {
        InHook(IN_HOOK.with(|c| c.replace(true)))
    }
}

impl Drop for InHook {
    fn drop(&mut self) {
        IN_HOOK.with(|c| c.set(self.0));
    }
}

pub(super) fn in_hook() -> bool {
    IN_HOOK.with(std::cell::Cell::get)
}

/// The hooks one app ingest registered, cleared when it is dropped, so a
/// later standalone model ingest on the same thread sees none of them.
pub(super) struct Registry;

impl Drop for Registry {
    fn drop(&mut self) {
        HOOKS.with(|hooks| hooks.borrow_mut().clear());
        PENDING_TAG_BUILDER_BLOCKS.with(|pending| pending.borrow_mut().clear());
    }
}

/// Clear any pending `on_load(:turbo_streams_tag_builder)` blocks from an earlier ingest.
pub(super) fn reset_tag_builder_pending() {
    PENDING_TAG_BUILDER_BLOCKS.with(|pending| pending.borrow_mut().clear());
}

/// Read every `config/initializers/**/*.rb` and record the load hooks it
/// registers. Called once per app ingest, before the models: a model's class
/// body splices the blocks registered for the names it fires. The hooks stay
/// registered while the returned [`Registry`] lives.
pub(super) fn gather<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<Registry> {
    HOOKS.with(|hooks| hooks.borrow_mut().clear());
    let registry = Registry;
    let initializers = dir.join("config").join("initializers");
    if !vfs.is_dir(&initializers) {
        return Ok(registry);
    }
    for path in super::app::read_rb_files(vfs, &initializers)? {
        let Ok(bytes) = vfs.read(&path) else { continue };
        record_file(&path.display().to_string(), &bytes);
    }
    Ok(registry)
}

/// Record the top-level `ActiveSupport.on_load` blocks of one initializer.
fn record_file(file: &str, bytes: &[u8]) {
    let parsed = prism::parse_silent(bytes);
    // A file that does not parse has no block to read: prism's recovered tree
    // is not what Rails runs, and splicing a piece of it would report the
    // file's own syntax errors again, once per statement.
    let unparsed = parsed.errors().next().is_some();
    let root = parsed.node();
    let Some(program) = root.as_program_node() else { return };
    let text = Rc::new(bytes.to_vec());
    let src = String::from_utf8_lossy(bytes);
    for statement in program.statements().body().iter() {
        let Some(call) = statement.as_call_node() else { continue };
        if !is_on_load(&call) {
            continue;
        }
        let Some(name) = call
            .arguments()
            .and_then(|args| args.arguments().iter().next())
            .and_then(|first| first.as_symbol_node().map(|s| String::from_utf8_lossy(s.unescaped()).into_owned()))
        else {
            // No literal name: no model can fire it, and the ledger keeps
            // reporting the statement, so nothing is silent.
            continue;
        };
        let span = super::util::node_span(&statement, file);
        let refusal = if unparsed {
            Some("is written in a file that does not parse".to_string())
        } else {
            refusal(&call, &src)
        };
        let shown = sources::relative_path(file);
        HOOKS.with(|hooks| {
            hooks.borrow_mut().push(Hook {
                name,
                file: file.to_string(),
                shown,
                text: Rc::clone(&text),
                span,
                refusal,
                spliced: None,
            })
        });
    }
}

/// `Const.on_load(…)` with `Const` reaching `ActiveSupport`.
fn is_on_load(call: &ruby_prism::CallNode<'_>) -> bool {
    constant_id_str(&call.name()) == "on_load"
        && call.receiver().is_some_and(|recv| {
            constant_path_of(&recv).is_some_and(|path| path.join("::").trim_start_matches("::") == "ActiveSupport")
        })
}

/// Why this splice would not run the block as the model's class body: a
/// block parameter it does not bind, or registration options it does not
/// read.
fn refusal(call: &ruby_prism::CallNode<'_>, src: &str) -> Option<String> {
    let args: Vec<Node<'_>> = call.arguments().map(|a| a.arguments().iter().collect()).unwrap_or_default();
    if args.len() > 1 {
        let options = args[1..]
            .iter()
            .map(|arg| {
                let loc = arg.location();
                src[loc.start_offset()..loc.end_offset()].to_string()
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Some(format!("is registered with `{options}`, which this does not read"));
    }
    let Some(block) = call.block() else {
        return Some("has no block, which raises ArgumentError when the hook fires".to_string());
    };
    let Some(block) = block.as_block_node() else {
        return Some("is passed a block by reference, so what it would run is not written here".to_string());
    };
    if block.parameters().is_some() {
        return Some(
            "takes a block parameter, which this splice does not bind"
                .to_string(),
        );
    }
    None
}

/// One block a model's class body runs, with what it takes to splice it.
#[derive(Clone)]
pub(super) struct Splice {
    /// The hook name, without its colon.
    pub hook: String,
    /// The initializer file the block was written in.
    pub file: String,
    /// That file's text.
    pub text: Rc<Vec<u8>>,
    /// The `ActiveSupport.on_load(…)` call, for a refusal's span.
    pub span: Span,
    /// Why the block cannot be run as the class body, when it cannot.
    pub refusal: Option<String>,
}

/// The blocks the class body's `run_load_hooks` calls run: for each statement
/// that fires a hook, the blocks registered for that name, in the order the
/// initializers registered them.
pub(super) fn splices(stmts: &[Node<'_>]) -> Vec<(usize, Splice)> {
    let mut out = Vec::new();
    let fired: Vec<(usize, String)> = stmts.iter().enumerate().filter_map(|(at, stmt)| Some((at, fired_by(stmt)?))).collect();
    if fired.is_empty() {
        return out;
    }
    HOOKS.with(|hooks| {
        for (at, name) in fired {
            for hook in hooks.borrow().iter().filter(|h| h.name == name) {
                out.push((
                    at,
                    Splice {
                        hook: hook.name.clone(),
                        file: hook.file.clone(),
                        text: Rc::clone(&hook.text),
                        span: hook.span,
                        refusal: hook.refusal.clone(),
                    },
                ));
            }
        }
    });
    out
}

/// The hook name a statement fires, when it is the shape a model's class body
/// can splice: `ActiveSupport.run_load_hooks(:name, self)`. A base other than
/// `self` (Rails' default is `Object`) is not this model's class body, and a
/// name that is not a literal cannot be looked up at compile time.
pub(super) fn fired_by(stmt: &Node<'_>) -> Option<String> {
    let call = stmt.as_call_node()?;
    if constant_id_str(&call.name()) != "run_load_hooks" || call.block().is_some() {
        return None;
    }
    let recv = call.receiver()?;
    if constant_path_of(&recv).is_none_or(|p| p.join("::").trim_start_matches("::") != "ActiveSupport") {
        return None;
    }
    let args: Vec<Node<'_>> = call.arguments().map(|a| a.arguments().iter().collect()).unwrap_or_default();
    let [name, base] = args.as_slice() else { return None };
    if base.as_self_node().is_none() {
        return None;
    }
    name.as_symbol_node().map(|s| String::from_utf8_lossy(s.unescaped()).into_owned())
}

/// The statements a spliced block contributes to the class body: the block's
/// own, with a no-argument `class_eval do … end` / `class_exec do … end`
/// flattened into the statements it runs.
pub(super) fn block_statements<'a>(root: Node<'a>, at: usize) -> Vec<Node<'a>> {
    let Some(program) = root.as_program_node() else { return Vec::new() };
    let Some(stmt) = program
        .statements()
        .body()
        .iter()
        .find(|stmt| stmt.location().start_offset() == at)
    else {
        return Vec::new();
    };
    let Some(body) = stmt
        .as_call_node()
        .and_then(|call| call.block())
        .and_then(|block| block.as_block_node())
        .and_then(|block| block.body())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    flatten_class_evals(body, &mut out);
    out
}

fn flatten_class_evals<'a>(body: Node<'a>, out: &mut Vec<Node<'a>>) {
    for stmt in flatten_statements(body) {
        let inner = stmt
            .as_call_node()
            .filter(|call| {
                call.receiver().is_none()
                    && matches!(constant_id_str(&call.name()), "class_eval" | "class_exec")
                    && call.arguments().is_none()
                    && call
                        .block()
                        .and_then(|b| b.as_block_node())
                        .is_some_and(|b| b.parameters().is_none())
            })
            .and_then(|call| call.block())
            .and_then(|block| block.as_block_node())
            .and_then(|block| block.body());
        match inner {
            Some(inner) => flatten_class_evals(inner, out),
            None => out.push(stmt),
        }
    }
}

/// Record that `splice`'s block was written into `model`'s class body, so the
/// initializer ledger no longer calls the hook unconsumed.
pub(super) fn mark_spliced(splice: &Splice, model: &str) {
    HOOKS.with(|hooks| {
        for hook in hooks.borrow_mut().iter_mut() {
            if hook.file == splice.file && hook.span.start == splice.span.start {
                hook.spliced = Some(model.to_string());
            }
        }
    });
}

/// The model `node`'s block was spliced into, when it was: the initializer
/// ledger asks about the `ActiveSupport.on_load(…)` statement `node` is, in
/// the file `path` names.
pub(super) fn spliced(path: &str, node: &Node<'_>) -> Option<String> {
    let at = node.location().start_offset() as u32;
    HOOKS.with(|hooks| {
        hooks
            .borrow()
            .iter()
            .find(|hook| hook.shown == path && hook.span.start == at)
            .and_then(|hook| hook.spliced.clone())
    })
}

/// The message a refused block is reported with, naming the hook and the model
/// that fires it.
pub(super) fn refusal_message(hook: &str, model: &str, reason: &str) -> String {
    format!(
        "`{model}` runs `ActiveSupport.run_load_hooks(:{hook}, self)`, which runs the `ActiveSupport.on_load(:{hook})` block as `class_eval`; this one {reason}, so nothing it declares is carried into `{model}`"
    )
}

/// The message a refused statement of a spliced block is reported with.
pub(super) fn statement_message(hook: &str, model: &str, detail: &str) -> String {
    format!(
        "`{model}` runs `ActiveSupport.run_load_hooks(:{hook}, self)`, and this statement of the `ActiveSupport.on_load(:{hook})` block is not carried into its class body: {detail}"
    )
}

/// The detail half of an [`IngestError`], for a message that quotes it.
pub(super) fn error_detail(err: &IngestError) -> &str {
    match err {
        IngestError::Unsupported { message, .. } | IngestError::Parse { message, .. } => message,
        IngestError::Io(_) => "io error",
    }
}

/// Register an initializer file's text so its spans resolve, and parse it.
///
/// Silent on a syntax error: the initializer is parsed by the app's other
/// passes too, and the file's own diagnostics are theirs to report — a model
/// re-reporting them once per hook it fires would only repeat them.
pub(super) fn parse_hook_file<'a>(file: &str, text: &'a [u8]) -> ruby_prism::ParseResult<'a> {
    sources::register(file, &String::from_utf8_lossy(text));
    prism::parse_silent(text)
}

/// Purely syntactic check of one statement inside an
/// `ActiveSupport.on_load(:turbo_streams_tag_builder)` block. Returns `Ok(())`
/// when admitted, or `Err(reason)` explaining why the statement is refused.
///
/// Admitted statements:
/// - Instance `def <name>` (bare or prefixed with `public`/`protected`/`private`)
///   where `<name>` is not in [`TAG_BUILDER_RESERVED_METHODS`].
/// - Receiverless `include <LiteralConstPath>[, ...]` with no block.
/// - Receiverless `public` / `protected` / `private` (bare or naming literal
///   Symbol/String non-reserved method names) with no block.
/// - `alias new_name old_name` and receiverless `alias_method :new, :old` with
///   literal names where `new_name` is not in [`TAG_BUILDER_RESERVED_METHODS`].
pub(super) fn validate_tag_builder_statement(stmt: &Node<'_>) -> Result<(), String> {
    if let Some(def) = stmt.as_def_node() {
        return validate_tag_builder_def(&def);
    }
    if stmt.as_constant_write_node().is_some() || stmt.as_constant_path_write_node().is_some() {
        return Err(
            "constant assignment inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
             binds on the enclosing lexical scope rather than `Turbo::Streams::TagBuilder` \
             and is not supported"
                .to_string(),
        );
    }
    if let Some(alias) = stmt.as_alias_method_node() {
        let Some(new_name) = alias.new_name().as_symbol_node().map(|s| String::from_utf8_lossy(s.unescaped()).into_owned()) else {
            return Err("dynamic `alias` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` is not supported".to_string());
        };
        if alias.old_name().as_symbol_node().is_none() {
            return Err("dynamic `alias` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` is not supported".to_string());
        }
        if is_reserved_tag_builder_method(&new_name) {
            return Err(format!(
                "overriding reserved `Turbo::Streams::TagBuilder` method `{new_name}` via `alias` is not supported"
            ));
        }
        return Ok(());
    }
    if let Some(call) = stmt.as_call_node() {
        if call.receiver().is_some() || call.block().is_some() {
            return Err(
                "executable statement inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
                 is not supported; only `def`, `include`, visibility markers, and `alias`/`alias_method` are admitted"
                    .to_string(),
            );
        }
        let name = constant_id_str(&call.name());
        match name.as_ref() {
            "include" => {
                let args: Vec<Node<'_>> = call
                    .arguments()
                    .map(|a| a.arguments().iter().collect())
                    .unwrap_or_default();
                if args.is_empty() || !args.iter().all(|arg| constant_path_of(arg).is_some()) {
                    return Err(
                        "`include` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
                         must name literal module constants"
                            .to_string(),
                    );
                }
                return Ok(());
            }
            "prepend" | "extend" => {
                return Err(format!(
                    "`{name}` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` is not supported; use `include` or `def`"
                ));
            }
            "public" | "protected" | "private" => {
                let args: Vec<Node<'_>> = call
                    .arguments()
                    .map(|a| a.arguments().iter().collect())
                    .unwrap_or_default();
                if args.is_empty() {
                    return Ok(());
                }
                if let [only] = args.as_slice()
                    && let Some(def) = only.as_def_node()
                {
                    return validate_tag_builder_def(&def);
                }
                for arg in &args {
                    let Some(target) = symbol_or_string_value(arg) else {
                        return Err(format!(
                            "`{name}` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
                             must be bare, wrap a `def`, or name literal Symbol/String methods"
                        ));
                    };
                    if is_reserved_tag_builder_method(&target) {
                        return Err(format!(
                            "changing visibility of reserved `Turbo::Streams::TagBuilder` method `{target}` is not supported"
                        ));
                    }
                }
                return Ok(());
            }
            "alias_method" => {
                let args: Vec<Node<'_>> = call
                    .arguments()
                    .map(|a| a.arguments().iter().collect())
                    .unwrap_or_default();
                let [new_arg, old_arg] = args.as_slice() else {
                    return Err(
                        "`alias_method` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
                         must pass two literal method names"
                            .to_string(),
                    );
                };
                let (Some(new_name), Some(_old_name)) =
                    (symbol_or_string_value(new_arg), symbol_or_string_value(old_arg))
                else {
                    return Err(
                        "`alias_method` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` \
                         must pass two literal Symbol/String method names"
                            .to_string(),
                    );
                };
                if is_reserved_tag_builder_method(&new_name) {
                    return Err(format!(
                        "overriding reserved `Turbo::Streams::TagBuilder` method `{new_name}` via `alias_method` is not supported"
                    ));
                }
                return Ok(());
            }
            _ => {}
        }
    }
    Err(
        "statement inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` is not supported; \
         only instance `def`, literal `include`, visibility markers, and literal `alias`/`alias_method` are admitted"
            .to_string(),
    )
}

fn validate_tag_builder_def(def: &ruby_prism::DefNode<'_>) -> Result<(), String> {
    if def.receiver().is_some() {
        return Err(
            "singleton `def` inside `ActiveSupport.on_load(:turbo_streams_tag_builder)` is not supported; \
             only instance methods are admitted"
                .to_string(),
        );
    }
    let name = constant_id_str(&def.name());
    if is_reserved_tag_builder_method(&name) {
        return Err(format!(
            "overriding reserved `Turbo::Streams::TagBuilder` method `{name}` is not supported"
        ));
    }
    Ok(())
}

/// Purely syntactic predicate for `on_load_reopen::carries_all`: returns true
/// when `stmt` is admitted inside `ActiveSupport.on_load(:turbo_streams_tag_builder)`.
pub(super) fn tag_builder_statement_ok(stmt: &Node<'_>) -> bool {
    validate_tag_builder_statement(stmt).is_ok()
}

/// Collect the rootedness (`::Mod`) of each `include` argument in the same
/// order `library_class::walk_decl_body_with_visibility` records `includes`
/// (each `include A, B` iterates its arguments in reverse, matching Ruby, and
/// skips the view-helper, serialization, and concern marker includes).
fn collect_rooted_includes(body: Option<Node<'_>>) -> Vec<bool> {
    let mut out = Vec::new();
    let Some(body) = body else { return out };
    for stmt in flatten_statements(body) {
        let Some(call) = stmt.as_call_node() else { continue };
        if call.receiver().is_some() || call.block().is_some() || constant_id_str(&call.name()) != "include" {
            continue;
        }
        if let Some(args) = call.arguments() {
            let args: Vec<_> = args.arguments().iter().collect();
            for arg in args.into_iter().rev() {
                if let Some(path) = constant_path_of(&arg) {
                    let segs: Vec<&str> = path.iter().map(|p| p.as_str()).collect();
                    if super::util::is_view_helper_marker_include(&segs)
                        || super::util::is_serialization_marker_include(&segs)
                        || super::util::is_concern_marker_include(&segs)
                    {
                        continue;
                    }
                    let rooted = arg
                        .as_constant_path_node()
                        .is_some_and(|p| super::util::constant_path_is_rooted(&p));
                    out.push(rooted);
                }
            }
        }
    }
    out
}

/// Validate and queue one `ActiveSupport.on_load(:turbo_streams_tag_builder)`
/// call from `lib/`, support roots, source gems, or Railties (`on_load_reopen`)
/// or from `config/initializers` (`prepare_turbo_streams_tag_builder`).
///
/// Atomic all-or-nothing: if the call header or ANY statement inside its block
/// fails validation or walking, one or more hard `Diagnostic::unsupported`
/// errors are recorded in `app.turbo_streams_tag_builder_refusals` at the
/// offending span(s) and NOTHING from this block is carried.
pub(super) fn ingest_turbo_streams_tag_builder_call(
    call: &ruby_prism::CallNode<'_>,
    scope: &[String],
    source: &[u8],
    file: &str,
    app: &mut App,
) {
    let src = String::from_utf8_lossy(source);
    sources::register(file, &src);
    let call_span = super::util::node_span(&call.as_node(), file);
    if let Some(reason) = refusal(call, &src) {
        app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
            call_span,
            None,
            "ActiveSupport.on_load(:turbo_streams_tag_builder)",
            format!(
                "`ActiveSupport.on_load(:turbo_streams_tag_builder)` {reason}; \
                 nothing in this hook is carried"
            ),
        ));
        return;
    }
    let Some(block) = call.block().and_then(|b| b.as_block_node()) else {
        app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
            call_span,
            None,
            "ActiveSupport.on_load(:turbo_streams_tag_builder)",
            "`ActiveSupport.on_load(:turbo_streams_tag_builder)` has no block, which raises ArgumentError when the hook fires; nothing in this hook is carried",
        ));
        return;
    };
    let body = block.body();
    let Some(body_node) = body else {
        // Empty block is a valid no-op.
        return;
    };
    let stmts = flatten_statements(body_node);
    let mut bad = false;
    for stmt in &stmts {
        if let Err(reason) = validate_tag_builder_statement(stmt) {
            bad = true;
            let stmt_span = super::util::node_span(stmt, file);
            app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
                stmt_span,
                None,
                "ActiveSupport.on_load(:turbo_streams_tag_builder)",
                reason,
            ));
        }
    }
    if bad {
        return;
    }
    let rooted_includes = collect_rooted_includes(block.body());
    match super::library_class::walk_tag_builder_block(block.body(), file, call_span) {
        Ok(lc) => {
            debug_assert_eq!(lc.includes().count(), rooted_includes.len());
            PENDING_TAG_BUILDER_BLOCKS.with(|pending| {
                pending.borrow_mut().push(PendingTagBuilderBlock {
                    lc,
                    scope: scope.to_vec(),
                    rooted_includes,
                });
            });
        }
        Err(err) => {
            let err_span = super::error_site::of(&err)
                .map(|(start, end)| Span {
                    file: sources::file_id(file),
                    start: start as u32,
                    end: end as u32,
                })
                .unwrap_or(call_span);
            app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
                err_span,
                None,
                "ActiveSupport.on_load(:turbo_streams_tag_builder)",
                format!(
                    "`ActiveSupport.on_load(:turbo_streams_tag_builder)` block could not be carried: {}",
                    error_detail(&err)
                ),
            ));
        }
    }
}

/// Process all `ActiveSupport.on_load(:turbo_streams_tag_builder)` hooks
/// gathered from `config/initializers/**/*.rb`.
///
/// Must run BEFORE `sources::snapshot()` so every initializer file with a
/// `:turbo_streams_tag_builder` hook is registered in `sources` with real spans,
/// and BEFORE `keep_initializer_defined` so the returned top-level included
/// module names keep any initializer-defined modules alive.
pub(super) fn prepare_turbo_streams_tag_builder(app: &mut App) -> Vec<String> {
    struct InitializerHook {
        file: String,
        text: Rc<Vec<u8>>,
        start: usize,
        unparsed: bool,
    }
    let mut hooks_to_run: Vec<InitializerHook> = Vec::new();
    HOOKS.with(|hooks| {
        for hook in hooks.borrow_mut().iter_mut() {
            if hook.name != TURBO_STREAMS_TAG_BUILDER_HOOK {
                continue;
            }
            // Mark handled whether carried or refused with an ERROR, so
            // `initializer_ledger` never emits a contradictory warning beside a
            // hard refusal or drops a carried hook onto the unconsumed ledger.
            hook.spliced = Some(TURBO_STREAMS_TAG_BUILDER_CLASS.to_string());
            hooks_to_run.push(InitializerHook {
                file: hook.file.clone(),
                text: Rc::clone(&hook.text),
                start: hook.span.start as usize,
                unparsed: hook.refusal.as_deref() == Some("is written in a file that does not parse"),
            });
        }
    });
    for hook in hooks_to_run {
        let parsed = parse_hook_file(&hook.file, &hook.text);
        let root = parsed.node();
        let Some(program) = root.as_program_node() else { continue };
        let Some(stmt) = program
            .statements()
            .body()
            .iter()
            .find(|s| s.location().start_offset() == hook.start)
        else {
            continue;
        };
        let span = super::util::node_span(&stmt, &hook.file);
        if hook.unparsed {
            app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
                span,
                None,
                "ActiveSupport.on_load(:turbo_streams_tag_builder)",
                "`ActiveSupport.on_load(:turbo_streams_tag_builder)` is written in a file that does not parse; nothing in this hook is carried",
            ));
            continue;
        }
        if let Some(call) = stmt.as_call_node() {
            ingest_turbo_streams_tag_builder_call(&call, &[], &hook.text, &hook.file, app);
        }
    }
    // Collect top-level constant namespaces of modules `include`d by pending
    // blocks so `keep_initializer_defined` retains modules defined in initializers.
    let mut kept_namespaces = Vec::new();
    PENDING_TAG_BUILDER_BLOCKS.with(|pending| {
        for block in pending.borrow().iter() {
            for inc in block.lc.include_entries() {
                let raw = inc.module.0.as_str().trim_start_matches("::");
                if let Some(head) = raw.split("::").next()
                    && !head.is_empty()
                {
                    kept_namespaces.push(head.to_string());
                }
            }
        }
    });
    kept_namespaces
}

/// Finalize all pending `ActiveSupport.on_load(:turbo_streams_tag_builder)`
/// blocks (from both `config/initializers` and `on_load_reopen` in `lib/` and
/// source gems) AFTER all library classes — including `lib/`, source gems, and
/// initializer-defined modules — have been ingested into `app.library_classes`.
///
/// Checks every included module (directly and transitively) for reserved
/// `Turbo::Streams::TagBuilder` method overrides; any block whose included
/// module overrides a reserved name is refused atomically (carrying nothing
/// from that block).
pub(super) fn finalize_turbo_streams_tag_builder(app: &mut App) {
    let blocks = PENDING_TAG_BUILDER_BLOCKS.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    if blocks.is_empty() {
        return;
    }
    let known_classes: crate::det::HashSet<String> = app
        .library_classes
        .iter()
        .map(|lc| lc.name.0.as_str().to_string())
        .collect();

    for mut block in blocks {
        // Resolve unrooted `include`s lexically against `block.scope` (e.g.
        // `module MyGem; class Railtie < Rails::Railtie; ... include Actions; end; end`).
        if !block.scope.is_empty() && block.lc.has_includes() {
            let mut resolved_includes = Vec::new();
            for (idx, inc) in block.lc.include_entries().enumerate() {
                let rooted = block.rooted_includes.get(idx).copied().unwrap_or(false);
                let written = inc.module.0.as_str().trim_start_matches("::");
                let mut resolved = None;
                if !rooted {
                    for outer in block.scope.iter().rev() {
                        let candidate = format!("{outer}::{written}");
                        if known_classes.contains(&candidate) {
                            resolved = Some(candidate);
                            break;
                        }
                    }
                }
                resolved_includes.push(crate::dialect::Include {
                    module: ClassId(Symbol::from(resolved.as_deref().unwrap_or(written))),
                    span: inc.span,
                });
            }
            let constants = block.lc.take_constants();
            let calls: Vec<_> = block.lc.ran.calls().cloned().collect();
            let mut new_ran = crate::class_body::ClassBody::default();
            new_ran.take_walked(constants, resolved_includes, calls);
            block.lc.replace_body(new_ran);
        }

        // Check every included module (directly and transitively) for reserved
        // `Turbo::Streams::TagBuilder` method names.
        let mut conflicts = Vec::new();
        for inc in block.lc.include_entries() {
            let mut reserved_hits = Vec::new();
            collect_included_reserved_methods(
                &inc.module,
                &app.library_classes,
                &mut crate::det::HashSet::default(),
                &mut reserved_hits,
            );
            if !reserved_hits.is_empty() {
                reserved_hits.sort();
                reserved_hits.dedup();
                conflicts.push((inc.span, inc.module.0.as_str().to_string(), reserved_hits));
            }
        }
        if !conflicts.is_empty() {
            for (span, module_name, hits) in conflicts {
                let list = hits.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", ");
                app.turbo_streams_tag_builder_refusals.push(Diagnostic::unsupported(
                    span,
                    None,
                    "ActiveSupport.on_load(:turbo_streams_tag_builder)",
                    format!(
                        "module `{module_name}` included into `Turbo::Streams::TagBuilder` \
                         overrides reserved method(s) {list}; nothing in this hook is carried"
                    ),
                ));
            }
            continue;
        }

        // Only emit a `LibraryClass` reopen if the block contributed at least
        // one method, include, or visibility call.
        if block.lc.methods().next().is_some()
            || block.lc.has_includes()
            || block.lc.calls().next().is_some()
        {
            app.library_classes.push(block.lc);
        }
    }
}

fn collect_included_reserved_methods(
    module: &ClassId,
    library_classes: &[LibraryClass],
    seen: &mut crate::det::HashSet<ClassId>,
    out: &mut Vec<String>,
) {
    if !seen.insert(module.clone()) {
        return;
    }
    let normalized = module.0.as_str().trim_start_matches("::");
    for lc in library_classes
        .iter()
        .filter(|c| c.name.0.as_str().trim_start_matches("::") == normalized)
    {
        for m in lc.methods().filter(|m| m.receiver == MethodReceiver::Instance) {
            if is_reserved_tag_builder_method(m.name.as_str()) {
                out.push(m.name.as_str().to_string());
            }
        }
        // Also catch unexpanded `alias_method :reserved, :other` calls carried in the module body.
        for call in lc.calls() {
            if let ExprNode::Send { recv: None, method, args, .. } = &*call.node
                && method.as_str() == "alias_method"
                && let Some(first) = args.first()
            {
                let target = match &*first.node {
                    ExprNode::Lit { value: crate::expr::Literal::Sym { value } } => Some(value.as_str()),
                    ExprNode::Lit { value: crate::expr::Literal::Str { value } } => Some(value.as_str()),
                    _ => None,
                };
                if let Some(name) = target
                    && is_reserved_tag_builder_method(name)
                {
                    out.push(name.to_string());
                }
            }
        }
        for nested in lc.includes() {
            collect_included_reserved_methods(nested, library_classes, seen, out);
        }
    }
}
