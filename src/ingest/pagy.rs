//! The pagy gem's `Pagy::Method`, as an app wires it: a concern that
//! includes the module and WRAPS `pagy`.
//!
//! The gem's own half is runtime (runtime/ruby/action_controller/pagy.rb,
//! `pagy` on `ActionController::Base`) plus the analysis
//! (`analyze::body::pagy`). What an app adds on top is ordinary Ruby, and
//! EngineeredAt's is the usual shape for turning the gem's quiet
//! out-of-range page (an empty page, `page > last`) into a 404:
//!
//! ```ruby
//! module Pagination
//!   extend ActiveSupport::Concern
//!
//!   module BoundsCheck
//!     def pagy(collection, **vars)
//!       pagy, records = super
//!       raise ActiveRecord::RecordNotFound if pagy.page > pagy.last
//!       [pagy, records]
//!     end
//!   end
//!
//!   included do
//!     include Pagy::Method
//!     prepend BoundsCheck
//!     rescue_from Pagy::OptionError do
//!       raise ActiveRecord::RecordNotFound
//!     end
//!   end
//! end
//! ```
//!
//! No target replays an `included do` block of a module (the include is
//! kept, the block is inert, and the ledger says so), so without this pass
//! the guard is defined and never in the lookup chain: every page past the
//! end would render empty with a 200, where the app answers 404. This pass
//! reads the block for the two statements that matter:
//!
//! * `prepend M`, where `M` is a module that defines `pagy`: becomes a
//!   `prepend M` in the body of every controller that includes the
//!   concern, which is the form the controller concern splice already
//!   reads (it copies `M#pagy` into the controller, `super` and all, so
//!   `super` reaches `Base#pagy`). A controller that defines `pagy`
//!   itself is refused: the splice would keep its method over the
//!   wrapper, where `prepend` runs the wrapper first.
//! * `include Pagy::Method`: consumed. `pagy` is on every controller of an
//!   app that locks the gem (see the runtime file's header), so the
//!   include has nothing left to do.
//!
//! The rest of the block -- the `rescue_from Pagy::OptionError` -- answers
//! for every includer, as any concern's `rescue_from` does. Dynamic `limit:`
//! and `page:` values can raise `Pagy::OptionError` at runtime, which that
//! handler turns into a 404.
//!
//! Gated on the lockfile (`pagy`), like the other gem models.

use crate::dialect::{ControllerBodyItem, LibraryClass, MethodReceiver};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol};

fn const_path(expr: &Expr) -> Option<Vec<String>> {
    let ExprNode::Const { path } = &*expr.node else { return None };
    Some(path.iter().map(|s| s.as_str().to_string()).filter(|s| !s.is_empty()).collect())
}

/// Statements of the concern's `included do … end` blocks, with the
/// owning `LibraryClass::calls` index and the statement index.
fn included_statements(lc: &LibraryClass) -> Vec<(usize, usize, &Expr)> {
    let mut out = Vec::new();
    for (ci, call) in lc.calls().enumerate() {
        let ExprNode::Send { recv: None, method, block: Some(block), .. } = &*call.node else { continue };
        if method.as_str() != "included" {
            continue;
        }
        let ExprNode::Lambda { body, .. } = &*block.node else { continue };
        match &*body.node {
            ExprNode::Seq { exprs } => out.extend(exprs.iter().enumerate().map(|(si, e)| (ci, si, e))),
            _ => out.push((ci, 0, body)),
        }
    }
    out
}

/// `pagy, records = super` ... `[pagy, records]`: a `pagy` that hands back
/// the pair the gem's gave it (guards and raises in between are fine).
/// That is the only override the analysis can type like the gem's own
/// (`analyze::body::pagy`): one that returns something else, or never
/// asks the gem, is a different method.
fn passes_through(body: &Expr) -> bool {
    use crate::expr::LValue;
    let stmts: Vec<&Expr> = match &*body.node {
        ExprNode::Seq { exprs } => exprs.iter().collect(),
        _ => vec![body],
    };
    let (Some(first), Some(last)) = (stmts.first(), stmts.last()) else { return false };
    let ExprNode::MultiAssign { targets, value } = &*first.node else { return false };
    // Require strict zsuper (`super` with no explicit arguments or block):
    // an explicit `super(args.last, **vars)` can alter arguments in ways the
    // call-site analysis does not trace.
    if !matches!(&*value.node, ExprNode::Super { args: None, block: None }) {
        return false;
    }
    let names: Vec<&Symbol> = targets
        .iter()
        .filter_map(|t| match t {
            LValue::Var { name, .. } => Some(name),
            _ => None,
        })
        .collect();
    if names.len() != 2 || targets.len() != 2 {
        return false;
    }
    let ExprNode::Array { elements, .. } = &*last.node else { return false };
    elements.len() == 2
        && elements.iter().zip(&names).all(|(e, n)| matches!(&*e.node, ExprNode::Var { name, .. } if name == *n))
        // Nothing in between may rebind either name, however nested
        // (`pagy = other if cond`, `||=`, a block, a `rescue => pagy`).
        && !stmts[1..stmts.len() - 1].iter().any(|st| writes_any(st, &names))
        // Nor may an early `return` / method-level `next` hand back anything
        // but the pair itself.
        && !stmts.iter().any(|st| leaves_other_than_pair(st, &names, false))
}

/// Does a `case/in` / `=>` / `in` pattern bind one of `names`?
fn binds_any(pattern: &crate::expr::MatchPattern, names: &[&Symbol]) -> bool {
    let mut bound = Vec::new();
    pattern.bound_names(&mut bound);
    bound.iter().any(|b| names.contains(&b))
}

/// Does `e`, or anything under it, `return` (or `next` out of the method
/// body itself, not out of a block) something other than `[a, b]` in the
/// names' order?
fn leaves_other_than_pair(e: &Expr, names: &[&Symbol], in_block: bool) -> bool {
    let is_pair = |v: &Expr| {
        matches!(&*v.node, ExprNode::Array { elements, .. } if elements.len() == 2
            && elements.iter().zip(names).all(|(x, n)| matches!(&*x.node, ExprNode::Var { name, .. } if name == *n)))
    };
    let here = match &*e.node {
        ExprNode::Return { value } => !is_pair(value),
        ExprNode::Next { value } if !in_block => !value.as_ref().is_some_and(is_pair),
        _ => false,
    };
    let in_block = in_block || matches!(&*e.node, ExprNode::Lambda { .. });
    let mut nested = false;
    e.node.for_each_child(&mut |c| nested = nested || leaves_other_than_pair(c, names, in_block));
    here || nested
}

/// Does `e`, or anything under it, write one of `names` as a local?
fn writes_any(e: &Expr, names: &[&Symbol]) -> bool {
    use crate::expr::LValue;
    let hits = |t: &LValue| matches!(t, LValue::Var { name, .. } if names.contains(&name));
    let here = match &*e.node {
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => hits(target),
        ExprNode::MultiAssign { targets, .. } => targets.iter().any(hits),
        ExprNode::BeginRescue { rescues, .. } => rescues.iter().any(|r| r.binding.as_ref().is_some_and(|b| names.contains(&b))),
        ExprNode::CaseMatch { arms, .. } => arms.iter().any(|a| binds_any(&a.pattern, names)),
        ExprNode::MatchPredicate { pattern, .. } | ExprNode::MatchRequired { pattern, .. } => binds_any(pattern, names),
        _ => false,
    };
    let mut nested = false;
    e.node.for_each_child(&mut |c| nested = nested || writes_any(c, names));
    here || nested
}

pub(super) fn lower_pagy(app: &mut crate::App) -> super::IngestResult<()> {
    if !app.gem_lock.as_ref().is_some_and(|lock| lock.has("pagy")) {
        return Ok(());
    }
    let defines_pagy = |app: &crate::App, name: &str| {
        app.library_classes.iter().any(|lc| {
            lc.name.0.as_str() == name
                && lc.methods().any(|m| m.name.as_str() == "pagy" && m.receiver == MethodReceiver::Instance)
        })
    };

    // (module index, [(call index, statement index)] to consume, wrapper, concern)
    let mut found: Vec<(usize, Vec<(usize, usize)>, Vec<String>, ClassId)> = Vec::new();
    for (li, lc) in app.library_classes.iter().enumerate() {
        if !lc.is_module {
            continue;
        }
        let mut consume = Vec::new();
        let mut wrappers = Vec::new();
        for (ci, si, stmt) in included_statements(lc) {
            let ExprNode::Send { recv: None, method, args, block: None, .. } = &*stmt.node else { continue };
            let [arg] = args.as_slice() else { continue };
            let Some(path) = const_path(arg) else { continue };
            match method.as_str() {
                "include" if path == ["Pagy", "Method"] => consume.push((ci, si)),
                "prepend" => {
                    // Lexically nearest first: `BoundsCheck` inside
                    // `Pagination` is `Pagination::BoundsCheck`.
                    let nested = format!("{}::{}", lc.name.0.as_str(), path.join("::"));
                    let plain = path.join("::");
                    let target = [nested, plain].into_iter().find(|n| defines_pagy(app, n));
                    if let Some(target) = target {
                        consume.push((ci, si));
                        wrappers.push(target);
                    }
                }
                _ => {}
            }
        }
        if !consume.is_empty() || !wrappers.is_empty() {
            found.push((li, consume, wrappers, lc.name.clone()));
        }
    }

    // Every `pagy` the app defines for a controller must wrap the gem's.
    let mut included: Vec<ClassId> = Vec::new();
    for controller in &app.controllers {
        for inc in crate::analyze::controller_includes(controller) {
            if !included.contains(&inc) {
                included.push(inc);
            }
        }
    }
    let prepended: Vec<String> = found.iter().flat_map(|(_, _, w, _)| w.iter().cloned()).collect();
    // `pagy_array` too: the analysis types a call to it as the gem's pair whatever the app's own returns.
    let array_extra = locked_before_43(app) && app.pagy.array;
    let gem_method = |name: &str| name == "pagy" || (array_extra && name == "pagy_array");
    let mut refusals: Vec<(String, String, String)> = Vec::new();
    for controller in &app.controllers {
        for action in controller.actions().filter(|a| gem_method(a.name.as_str())) {
            if !passes_through(&action.body) {
                refusals.push((controller.name.0.as_str().to_string(), controller.name.0.as_str().to_string(), action.name.as_str().to_string()));
            }
        }
    }
    for lc in &app.library_classes {
        let defines = lc.methods().filter(|m| gem_method(m.name.as_str()) && m.receiver == MethodReceiver::Instance);
        for method in defines {
            let wrapped = included.contains(&lc.name) || prepended.contains(&lc.name.0.as_str().to_string());
            if wrapped && !passes_through(&method.body) {
                refusals.push((lc.name.0.as_str().to_string(), lc.name.0.as_str().to_string(), method.name.as_str().to_string()));
            }
        }
    }
    for (file, owner, method) in refusals {
        super::survey::continue_or_fail(super::IngestError::Unsupported {
            file,
            message: format!(
                "`{owner}#{method}` overrides the pagy gem's `{method}` without handing back the `[pagy, records]` pair \
                 `super` returned (`pagy, records = super` ... `[pagy, records]`): not modeled"
            ),
        })?;
    }
    for (li, consume, wrappers, concern) in found {
        for wrapper in &wrappers {
            for ci in 0..app.controllers.len() {
                if !crate::analyze::controller_includes(&app.controllers[ci]).contains(&concern) {
                    continue;
                }
                let name = app.controllers[ci].name.0.as_str().to_string();
                // The splice keeps a controller's own definition over the
                // module's, which is the opposite of `prepend`: the
                // wrapper would be silently skipped. Refuse that shape.
                if app.controllers[ci].actions().any(|a| a.name.as_str() == "pagy") {
                    super::survey::continue_or_fail(super::IngestError::Unsupported {
                        file: name.clone(),
                        message: format!(
                            "`{name}` defines `pagy` itself and also gets `prepend {wrapper}` from `{}`: a prepended wrapper would run ahead of it, which is not modeled",
                            concern.0.as_str()
                        ),
                    })?;
                    continue;
                }
                let span = crate::span::Span::synthetic();
                let target = Expr::new(
                    span,
                    ExprNode::Const { path: wrapper.split("::").map(Symbol::from).collect() },
                );
                let prepend = Expr::new(
                    span,
                    ExprNode::Send {
                        recv: None,
                        method: Symbol::from("prepend"),
                        args: vec![target],
                        block: None,
                        parenthesized: false,
                    },
                );
                app.controllers[ci].body.push(ControllerBodyItem::Unknown {
                    expr: prepend,
                    leading_comments: Vec::new(),
                    leading_blank_line: false,
                });
            }
        }
        // Drop what was consumed from the blocks, highest index first;
        // an emptied block goes whole.
        let lc = &mut app.library_classes[li];
        let mut by_call: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for (ci, si) in consume {
            by_call.entry(ci).or_default().push(si);
        }
        let mut emptied = Vec::new();
        for (ci, mut stmts) in by_call {
            stmts.sort_unstable();
            let Some(call) = lc.calls_mut().nth(ci) else { continue };
            let ExprNode::Send { block: Some(block), .. } = &mut *call.node else { continue };
            let ExprNode::Lambda { body, .. } = &mut *block.node else { continue };
            let mut exprs: Vec<Expr> = match &*body.node {
                ExprNode::Seq { exprs } => exprs.clone(),
                _ => vec![body.clone()],
            };
            for si in stmts.into_iter().rev() {
                exprs.remove(si);
            }
            if exprs.is_empty() {
                emptied.push(ci);
            } else {
                *body = Expr::new(body.span, ExprNode::Seq { exprs });
            }
        }
        lc.remove_calls(&emptied);
    }
    Ok(())
}

/// Whether the app locks a pagy 9, whose API (`runtime/ruby/action_controller/pagy9.rb`) is another one than 43's.
/// Not every major before 43: 8 and earlier read `items:` as the page size, which pagy9.rb does not.
pub fn locked_before_43(app: &crate::App) -> bool {
    locked_major(app) == Some(9)
}

/// The locked pagy's major version.
pub fn locked_major(app: &crate::App) -> Option<u32> {
    app.gem_lock.as_ref().and_then(|lock| lock.version_of("pagy")).and_then(|v| v.split('.').next()?.parse::<u32>().ok())
}

fn parse_semver(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Locked Pagy 43 `(43, minor, patch)` version, if the lockfile pins a 43.x release.
pub fn locked_v43_version(app: &crate::App) -> Option<(u32, u32, u32)> {
    let version = app.gem_lock.as_ref()?.version_of("pagy")?;
    let parsed = parse_semver(version)?;
    (parsed.0 == 43).then_some(parsed)
}

/// Whether the locked pagy version is in the closed modeled set:
/// `9.x` (`pagy9.rb`) or `43.6.2..=43.8.13` (`pagy.rb`).
pub fn locked_version_supported(app: &crate::App) -> bool {
    if locked_before_43(app) {
        return true;
    }
    locked_v43_version(app).is_some_and(|(_, minor, patch)| (minor, patch) >= (6, 2) && (minor, patch) <= (8, 13))
}

/// Whether Pagy 43 clamps `@offset` at `MAX_OFFSET` (and sets out-of-range
/// `:offset` `@offset` to `[count, MAX_OFFSET].min`): introduced in `43.7.1`.
pub fn clamp_offset(app: &crate::App) -> bool {
    locked_v43_version(app).is_some_and(|(_, minor, patch)| (minor, patch) >= (7, 1))
}

/// Whether Pagy 43 `:countless` floors non-positive parsed String `page`
/// values to `1` (`[page.to_i, 1].max`) instead of raising `Pagy::OptionError`:
/// introduced in `43.8.4`.
pub fn floor_countless_page(app: &crate::App) -> bool {
    locked_v43_version(app).is_some_and(|(_, minor, patch)| (minor, patch) >= (8, 4))
}

/// Load Pagy 9 (`Pagy::DEFAULT` / `pagy/extras/*`) and Pagy 43 (`Pagy::OPTIONS`)
/// settings across host initializers, `config/environments/*.rb`,
/// `config/application.rb`, and engine initializers.
pub(super) fn load_settings<V: crate::vfs::Vfs + ?Sized>(
    vfs: &V,
    dir: &std::path::Path,
    path_gems: &[std::path::PathBuf],
) -> super::IngestResult<crate::app::PagyConfig> {
    let mut state = Settings::default();
    let init_dir = dir.join("config/initializers");
    if vfs.is_dir(&init_dir) {
        for entry in super::app::read_rb_files(vfs, &init_dir)? {
            if let Ok(bytes) = vfs.read(&entry) {
                let file = entry.display().to_string();
                read_settings(&bytes, &file, &mut state);
            }
        }
    }
    let env_dir = dir.join("config/environments");
    if vfs.is_dir(&env_dir) {
        for entry in super::app::read_rb_files(vfs, &env_dir)? {
            if let Ok(bytes) = vfs.read(&entry) {
                let file = entry.display().to_string();
                let rel = entry
                    .strip_prefix(dir)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| file.clone());
                read_boot_file_options(&bytes, &file, &rel, &mut state);
            }
        }
    }
    for rel in ["config/application.rb", "config/environment.rb"] {
        let path = dir.join(rel);
        if let Ok(bytes) = vfs.read(&path) {
            let file = path.display().to_string();
            read_boot_file_options(&bytes, &file, rel, &mut state);
        }
    }
    for engine_dir in path_gems {
        if !super::app::declares_rails_engine(vfs, &engine_dir.join("lib")) {
            continue;
        }
        let initializers = engine_dir.join("config/initializers");
        if !vfs.is_dir(&initializers)
            || super::app::path_has_symlink_component(vfs, engine_dir, &initializers)
        {
            continue;
        }
        for entry in super::app::read_rb_files(vfs, &initializers).unwrap_or_default() {
            if let Ok(bytes) = vfs.read(&entry) {
                let file = entry.display().to_string();
                let rel = entry
                    .strip_prefix(dir)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| file.clone());
                read_boot_file_options(&bytes, &file, &rel, &mut state);
            }
        }
    }
    Ok(crate::app::PagyConfig {
        overflow: state.overflow_extra.then(|| state.overflow.unwrap_or_else(|| "empty_page".into())),
        array: state.array,
        default_limit: state.default_limit,
        default_writes: state.default_writes,
        extra_requires: state.extra_requires,
        unmodeled_v9: state.unmodeled_v9,
        options_limit: state.options_limit,
        options_frozen: state.options_frozen,
        options_writes: state.options_writes,
        unmodeled_v43: state.unmodeled_v43,
    })
}

#[derive(Default)]
pub(super) struct Settings {
    overflow_extra: bool,
    overflow: Option<String>,
    array: bool,
    default_limit: Option<i64>,
    default_writes: Vec<(crate::span::Span, String)>,
    extra_requires: Vec<(crate::span::Span, String)>,
    unmodeled_v9: Vec<(crate::span::Span, String)>,
    options_limit: Option<i64>,
    options_frozen: bool,
    options_writes: Vec<(crate::span::Span, String)>,
    unmodeled_v43: Vec<(crate::span::Span, String)>,
    /// Whether any statement was a recognized Pagy setting (the initializer ledger's "consumed").
    pub(super) recognized: bool,
}

fn is_pagy_const(parent: Option<ruby_prism::Node<'_>>) -> bool {
    let Some(parent) = parent else { return false };
    if let Some(read) = parent.as_constant_read_node() {
        return super::util::constant_id_str(&read.name()) == "Pagy";
    }
    if let Some(path) = parent.as_constant_path_node() {
        return path.parent().is_none()
            && path.name().is_some_and(|n| super::util::constant_id_str(&n) == "Pagy");
    }
    false
}

fn is_pagy_options(node: &ruby_prism::Node<'_>) -> bool {
    node.as_constant_path_node().is_some_and(|cp| {
        cp.name().is_some_and(|n| super::util::constant_id_str(&n) == "OPTIONS")
            && is_pagy_const(cp.parent())
    })
}

fn top_level_options_limit(stmt: &ruby_prism::Node<'_>) -> Option<i64> {
    let call = stmt.as_call_node()?;
    if super::util::constant_id_str(&call.name()) != "[]=" || call.block().is_some() {
        return None;
    }
    if !call.receiver().is_some_and(|r| is_pagy_options(&r)) {
        return None;
    }
    let args: Vec<ruby_prism::Node<'_>> = call.arguments()?.arguments().iter().collect();
    if args.len() != 2 {
        return None;
    }
    let key = args[0].as_symbol_node()?;
    if key.unescaped() != b"limit" {
        return None;
    }
    let int = args[1].as_integer_node()?;
    super::util::integer_i64(&int.value()).filter(|n| *n >= 1)
}

fn is_top_level_options_freeze(stmt: &ruby_prism::Node<'_>) -> bool {
    let Some(call) = stmt.as_call_node() else { return false };
    if super::util::constant_id_str(&call.name()) != "freeze"
        || call.block().is_some()
        || call.arguments().is_some()
    {
        return false;
    }
    if !call.call_operator_loc().is_none_or(|op| op.as_slice() == b".") {
        return false;
    }
    call.receiver().is_some_and(|r| is_pagy_options(&r))
}

struct OptionsVisitor<'a> {
    file_id: crate::span::FileId,
    boot_location: Option<&'a str>,
    state: &'a mut Settings,
}

impl<'a> OptionsVisitor<'a> {
    fn record(&mut self, loc: &ruby_prism::Location<'_>, desc: String) {
        let (start, end) = super::prism_api::span_offsets(loc);
        let span = crate::span::Span { file: self.file_id, start, end };
        let msg = match self.boot_location {
            Some(loc_name) => format!("{desc} in `{loc_name}`"),
            None => desc,
        };
        self.state.recognized = true;
        self.state.options_writes.push((span, msg.clone()));
        self.state.unmodeled_v43.push((span, msg));
    }
}

impl<'pr> ruby_prism::Visit<'pr> for OptionsVisitor<'_> {
    fn visit_call_node(&mut self, node: &ruby_prism::CallNode<'pr>) {
        if node.receiver().is_some_and(|r| is_pagy_options(&r)) {
            let method = super::util::constant_id_str(&node.name());
            let desc = if method == "[]=" {
                let key = node
                    .arguments()
                    .and_then(|a| a.arguments().iter().next())
                    .and_then(|k| k.as_symbol_node())
                    .map(|k| String::from_utf8_lossy(k.unescaped()).into_owned());
                match key.as_deref() {
                    Some("limit") if self.boot_location.is_none() => {
                        "`Pagy::OPTIONS[:limit] =` (only an unconditional top-level literal Integer >= 1 is modeled)".into()
                    }
                    Some(k) => format!("`Pagy::OPTIONS[:{k}] =`"),
                    None => "`Pagy::OPTIONS[...] =`".into(),
                }
            } else {
                format!("`Pagy::OPTIONS.{method}`")
            };
            self.record(&node.location(), desc);
            // Still visit arguments and block (skip receiver to avoid double-reporting).
            if let Some(args) = node.arguments() {
                self.visit_arguments_node(&args);
            }
            if let Some(block) = node.block() {
                self.visit(&block);
            }
            return;
        }
        ruby_prism::visit_call_node(self, node);
    }

    fn visit_constant_path_node(&mut self, node: &ruby_prism::ConstantPathNode<'pr>) {
        if node.name().is_some_and(|n| super::util::constant_id_str(&n) == "OPTIONS")
            && is_pagy_const(node.parent())
        {
            self.record(&node.location(), "`Pagy::OPTIONS`".into());
            return;
        }
        ruby_prism::visit_constant_path_node(self, node);
    }

    fn visit_constant_path_target_node(&mut self, node: &ruby_prism::ConstantPathTargetNode<'pr>) {
        if node.name().is_some_and(|n| super::util::constant_id_str(&n) == "OPTIONS")
            && is_pagy_const(node.parent())
        {
            self.record(&node.location(), "`Pagy::OPTIONS`".into());
            return;
        }
        ruby_prism::visit_constant_path_target_node(self, node);
    }
}

/// Scan a non-host-initializer Rails boot file (`config/environments/*.rb`,
/// `config/application.rb`, or engine initializer) for ANY occurrence of
/// `Pagy::OPTIONS`, recording it for both Pagy 43 and Pagy 9 diagnostics.
fn read_boot_file_options(source: &[u8], file: &str, rel_label: &str, state: &mut Settings) {
    let text = String::from_utf8_lossy(source);
    if !text.contains("OPTIONS") || !text.contains("Pagy") {
        return;
    }
    let file_id = match super::sources::file_id(file) {
        id if id.0 != 0 => id,
        _ => super::sources::register(file, &text),
    };
    let result = super::prism::parse(source, file);
    let root = result.node();
    let Some(program) = root.as_program_node() else { return };
    let mut visitor = OptionsVisitor {
        file_id,
        boot_location: Some(rel_label),
        state,
    };
    ruby_prism::Visit::visit_program_node(&mut visitor, &program);
}

/// Whether `node` contains a `return` that exits the enclosing initializer file
/// (skipping nested `def`, `class`, `module`, singleton-class, and lambda bodies,
/// whose `return` exits only themselves).
fn contains_top_level_return(node: &ruby_prism::Node<'_>) -> bool {
    struct ReturnFinder {
        found: bool,
    }
    impl<'pr> ruby_prism::Visit<'pr> for ReturnFinder {
        fn visit_return_node(&mut self, _node: &ruby_prism::ReturnNode<'pr>) {
            self.found = true;
        }
        fn visit_def_node(&mut self, _node: &ruby_prism::DefNode<'pr>) {}
        fn visit_class_node(&mut self, _node: &ruby_prism::ClassNode<'pr>) {}
        fn visit_module_node(&mut self, _node: &ruby_prism::ModuleNode<'pr>) {}
        fn visit_singleton_class_node(&mut self, _node: &ruby_prism::SingletonClassNode<'pr>) {}
        fn visit_lambda_node(&mut self, _node: &ruby_prism::LambdaNode<'pr>) {}
    }
    let mut finder = ReturnFinder { found: false };
    ruby_prism::Visit::visit(&mut finder, node);
    finder.found
}

pub(super) fn read_settings(source: &[u8], file: &str, state: &mut Settings) {
    let text = String::from_utf8_lossy(source);
    if !text.contains("agy") {
        return;
    }
    let result = super::prism::parse(source, file);
    let root = result.node();
    let Some(program) = root.as_program_node() else { return };
    let file_id = super::sources::file_id(file);
    let span = |node: &ruby_prism::Node<'_>| {
        let (start, end) = super::prism_api::span_offsets(&node.location());
        crate::span::Span { file: file_id, start, end }
    };
    // 1. Pagy 9 `require "pagy/extras/..."` and `Pagy::DEFAULT[...] =` statements.
    for stmt in super::app::initializer_statements(&program) {
        let Some(call) = stmt.as_call_node() else { continue };
        let name = super::util::constant_id_str(&call.name());
        let args: Vec<ruby_prism::Node<'_>> = call.arguments().map(|a| a.arguments().iter().collect()).unwrap_or_default();
        if name == "require" && call.receiver().is_none() {
            let Some(path) = args.first().and_then(|a| a.as_string_node()) else { continue };
            let path = String::from_utf8_lossy(path.unescaped()).into_owned();
            let Some(extra) = path.strip_prefix("pagy/extras/") else { continue };
            state.extra_requires.push((span(&stmt), format!("`require \"pagy/extras/{extra}\"`")));
            match extra {
                // Not on a second `require`: Ruby loads a feature once, so its `DEFAULT[:overflow] = :empty_page` runs once.
                "overflow" if !state.overflow_extra => {
                    state.overflow_extra = true;
                    state.overflow = Some("empty_page".into());
                }
                "overflow" => {}
                "array" => state.array = true,
                _ => state.unmodeled_v9.push((span(&stmt), format!("the `pagy/extras/{extra}` extra"))),
            }
            continue;
        }
        if name != "[]=" {
            continue;
        }
        let on_default = call.receiver().is_some_and(|r| {
            matches!(String::from_utf8_lossy(r.location().as_slice()).trim_start_matches("::"), "Pagy::DEFAULT")
        });
        if !on_default {
            continue;
        }
        state.recognized = true;
        let key = args.first().and_then(|k| k.as_symbol_node()).map(|k| String::from_utf8_lossy(k.unescaped()).into_owned());
        let default_desc = match key.as_deref() {
            Some(k) => format!("`Pagy::DEFAULT[:{k}] =`"),
            None => "`Pagy::DEFAULT[...] =`".into(),
        };
        state.default_writes.push((span(&stmt), default_desc));
        let value = args.get(1).and_then(|v| v.as_symbol_node()).map(|v| String::from_utf8_lossy(v.unescaped()).into_owned());
        let limit = args.get(1).and_then(|v| v.as_integer_node()).and_then(|i| super::util::integer_i64(&i.value())).filter(|n| *n >= 1);
        match (key.as_deref(), value) {
            (Some("overflow"), Some(mode)) if matches!(mode.as_str(), "last_page" | "empty_page" | "exception") => state.overflow = Some(mode),
            (Some("limit"), _) if limit.is_some() => state.default_limit = limit,
            (Some(key), _) => state.unmodeled_v9.push((span(&stmt), format!("`Pagy::DEFAULT[:{key}] =` with this value"))),
            (None, _) => state.unmodeled_v9.push((span(&stmt), "`Pagy::DEFAULT[...] =` with a key that is not a Symbol".into())),
        }
    }
    // 2. Pagy 43 whole-AST `Pagy::OPTIONS` scan.
    if text.contains("OPTIONS") {
        let mut seen_early_return = false;
        for stmt in program.statements().body().iter() {
            if !seen_early_return
                && let Some(limit) = top_level_options_limit(&stmt)
            {
                state.recognized = true;
                state.options_writes.push((span(&stmt), "`Pagy::OPTIONS[:limit] =`".into()));
                if state.options_frozen {
                    state.unmodeled_v43.push((span(&stmt), "`Pagy::OPTIONS[:limit] =` after `Pagy::OPTIONS.freeze`".into()));
                } else {
                    state.options_limit = Some(limit);
                }
            } else if !seen_early_return && is_top_level_options_freeze(&stmt) {
                state.recognized = true;
                state.options_writes.push((span(&stmt), "`Pagy::OPTIONS.freeze`".into()));
                state.options_frozen = true;
            } else {
                let mut visitor = OptionsVisitor {
                    file_id,
                    boot_location: None,
                    state,
                };
                ruby_prism::Visit::visit(&mut visitor, &stmt);
            }
            if contains_top_level_return(&stmt) {
                seen_early_return = true;
            }
        }
    }
}
