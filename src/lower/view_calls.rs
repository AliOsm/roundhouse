//! turbo-rails' helpers called outside a template: bare in an `ActionView::TestCase` (`turbo_frame_tag(record) { … }`), and as
//! what a controller renders (`render turbo_stream: turbo_stream.update("list", "…")`). A template's call is written out as
//! markup where it stands, so here each becomes a partial of its own, which the test or the action calls: Spinel has no helper
//! to call, and the overlay's answers fewer forms than a template's.

use crate::App;
use crate::build_target::BuildTarget;
use crate::dialect::{ControllerBodyItem, Param, TestModule, View};
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{Symbol, VarId};
use crate::span::Span;
use crate::ty::Ty;

const TESTS: &str = "test_calls";
const STREAMS: &str = "stream_calls";
const HELPERS: [&str; 2] = ["turbo_frame_tag", "turbo_stream_from"];

pub fn lower_for_target(app: &App, target: BuildTarget) -> Option<App> {
    let called = |tm: &TestModule| in_view_test(tm) && bodies(tm).any(contains_call);
    if !matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) {
        return None;
    }
    let custom_actions = crate::lower::turbo_stream_forms::custom_turbo_stream_actions(&app.library_classes);
    let allow_custom = matches!(target, BuildTarget::Ruby | BuildTarget::Jruby);
    let rendering = app.controllers.iter().flat_map(|c| &c.body).any(|item| {
        body_of(item).is_some_and(|e| renders_stream(e, &custom_actions, allow_custom))
    });
    if !rendering && !app.test_modules.iter().any(called) {
        return None;
    }
    let mut lowered = app.clone();
    let forms = crate::lower::turbo_stream_forms::Forms::of(app, target);
    let mut modules = std::mem::take(&mut lowered.test_modules);
    let mut count = 0;
    for tm in modules.iter_mut().filter(|tm| called(tm)) {
        let own: Vec<Symbol> = tm.helpers.iter().map(|m| &m.name).chain(tm.included_module_methods()).cloned().collect();
        let constants: Vec<Symbol> =
            tm.constants.iter().map(|(n, _)| n.clone()).chain(tm.inner_classes.iter().map(|c| c.name.0.clone())).collect();
        let host = Host { dir: TESTS, own: &own, constants: &constants, views: None, custom_actions: None };
        let mut place = |body: &mut Expr| extract(body, &host, &forms, &mut lowered, &mut count);
        tm.setup.iter_mut().for_each(&mut place);
        tm.tests.iter_mut().for_each(|t| place(&mut t.body));
        tm.helpers.iter_mut().for_each(|m| place(&mut m.body));
    }
    lowered.test_modules = modules;
    let mut controllers = std::mem::take(&mut lowered.controllers);
    count = 0;
    for at in 0..controllers.len() {
        if !controllers[at]
            .body
            .iter()
            .any(|item| body_of(item).is_some_and(|e| renders_stream(e, &custom_actions, allow_custom)))
        {
            continue;
        }
        let (mut own, dirs) = lineage(&app.controllers, at);
        // `render_to_string` is a controller method (absent from lowered views), so hoist it into the controller call.
        own.push(Symbol::from("render_to_string"));
        // A concern's method is the controller's too, and no template's.
        let modules = app.library_classes.iter().filter(|lc| lc.is_module && !app.helper_modules.contains(&lc.name));
        own.extend(modules.flat_map(|lc| lc.methods()).map(|m| m.name.clone()).filter(|name| name.as_str() != "render" && !app.helper_method_index.contains_key(name)));
        let host = Host {
            dir: STREAMS,
            own: &own,
            constants: &[],
            views: Some(&dirs),
            custom_actions: allow_custom.then_some(&custom_actions),
        };
        for item in &mut controllers[at].body {
            let body = match item {
                ControllerBodyItem::Action { action, .. } => &mut action.body,
                ControllerBodyItem::Unknown { expr, .. } => expr,
                _ => continue,
            };
            each_stream_value(body, &mut |value| {
                let stream = |e: &mut Expr| {
                    if let ExprNode::Send { recv: Some(r), method, .. } = &*e.node
                        && crate::lower::turbo_stream_forms::is_builder(r)
                        && !written_by_controllers(e)
                        && (allow_custom || !custom_actions.contains(method.as_str()))
                    {
                        extract(e, &host, &forms, &mut lowered, &mut count);
                    }
                };
                match &mut *value.node {
                    ExprNode::Array { elements, .. } => elements.iter_mut().for_each(stream),
                    _ => std::iter::once(value).for_each(stream),
                }
            });
        }
    }
    lowered.controllers = controllers;
    Some(lowered)
}

fn body_of(item: &ControllerBodyItem) -> Option<&Expr> {
    match item {
        ControllerBodyItem::Action { action, .. } => Some(&action.body),
        ControllerBodyItem::Unknown { expr, .. } => Some(expr),
        _ => None,
    }
}

fn renders_stream(e: &Expr, custom_actions: &crate::det::HashSet<String>, allow_custom: bool) -> bool {
    let mut found = matches!(
        &*e.node,
        ExprNode::Send { recv: Some(r), method, .. }
            if crate::lower::turbo_stream_forms::is_builder(r)
                && (allow_custom || !custom_actions.contains(method.as_str()))
    ) && !written_by_controllers(e);
    e.node.for_each_child(&mut |c| found = found || renders_stream(c, custom_actions, allow_custom));
    found
}

/// The value of each `render turbo_stream: …`.
fn each_stream_value(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    if let ExprNode::Send { recv: None, method, args, .. } = &mut *e.node
        && method.as_str() == "render"
        && let Some(ExprNode::Hash { entries, .. }) = args.last_mut().map(|a| &mut *a.node)
    {
        for (k, v) in entries {
            if matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "turbo_stream") {
                f(v);
            }
        }
    }
    e.node.for_each_child_mut(&mut |c| each_stream_value(c, f));
}

/// A form `controller_to_library` writes out itself.
fn written_by_controllers(e: &Expr) -> bool {
    let ExprNode::Send { method, args, block: None, .. } = &*e.node else { return false };
    let Some((target, rest)) = args.split_first() else { return false };
    let named = match &*target.node {
        ExprNode::Lit { value: Literal::Str { .. } | Literal::Sym { .. } } | ExprNode::StringInterp { .. } => true,
        ExprNode::Send { method, args, .. } => method.as_str() == "dom_id" && (1..=2).contains(&args.len()),
        _ => false,
    };
    named
        && match (method.as_str(), rest) {
            ("remove", []) => true,
            ("append" | "prepend" | "replace" | "update" | "before" | "after", [options]) => match &*options.node {
                ExprNode::Hash { entries, .. } => {
                    let key = |k: &Expr, name: &str| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name);
                    entries.iter().any(|(k, _)| key(k, "partial")) && entries.iter().all(|(k, _)| key(k, "partial") || key(k, "locals") || key(k, "method"))
                }
                _ => false,
            },
            _ => false,
        }
}

/// Every method the controller at `at` answers of the app's, and the view directories a bare partial of it is looked for in.
fn lineage(controllers: &[crate::dialect::Controller], at: usize) -> (Vec<Symbol>, Vec<String>) {
    let (mut own, mut dirs, mut next) = (Vec::new(), Vec::new(), Some(&controllers[at]));
    while let Some(controller) = next {
        let dir = crate::naming::underscore(controller.name.0.as_str().trim_end_matches("Controller"));
        if dirs.contains(&dir) {
            break;
        }
        dirs.push(dir);
        own.extend(controller.actions().map(|a| a.name.clone()));
        next = controller.parent.as_ref().and_then(|p| controllers.iter().find(|c| &c.name == p));
    }
    (own, dirs)
}

struct Host<'a> {
    dir: &'static str,
    own: &'a [Symbol],
    constants: &'a [Symbol],
    /// A controller's view directories, nearest first: a partial it names bare is found in them.
    views: Option<&'a [String]>,
    /// Custom `Turbo::Streams::TagBuilder` actions lowered on this target; their
    /// bare `partial:` / `layout:` kwargs stay unresolved here so `ViewContext`
    /// resolves them against the live runtime controller's prefixes (supporting
    /// child controllers that inherit a parent action and override a partial).
    custom_actions: Option<&'a crate::det::HashSet<String>>,
}

/// The call as a template would write it: `helpers.dom_id(…)` bare, and a partial by its directory.
/// `rewrite_partials` applies only to `e` itself (never propagated to children) so a custom
/// Turbo Stream action's own kwargs Hash keeps bare `partial:` / `layout:` for runtime
/// `ViewContext` lookup while nested calls inside its argument values (such as
/// `render_to_string(partial: "bare")`) still qualify against the controller's `dirs`.
fn as_in_a_template(e: &mut Expr, dirs: &[String], app: &App, refused: &mut bool, rewrite_partials: bool) {
    if let ExprNode::Send { recv, .. } = &mut *e.node
        && recv.as_ref().is_some_and(|r| matches!(&*r.node, ExprNode::Send { recv: None, method, args, block: None, .. } if matches!(method.as_str(), "helpers" | "view_context") && args.is_empty()))
    {
        *recv = None;
    }
    if rewrite_partials
        && let ExprNode::Hash { entries, .. } = &mut *e.node
    {
        for (k, v) in entries {
            if matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if matches!(value.as_str(), "partial" | "layout"))
                && let ExprNode::Lit { value: Literal::Str { value } } = &mut *v.node
                && !value.contains('/')
            {
                let found = dirs.iter().map(|dir| format!("{dir}/_{value}")).find(|path| app.views.iter().any(|v| v.name.as_str() == path));
                match found {
                    Some(path) => *value = path.replacen("/_", "/", 1),
                    None => *refused = true,
                }
            }
        }
    }
    e.node.for_each_child_mut(&mut |c| as_in_a_template(c, dirs, app, refused, true));
}

fn in_view_test(tm: &TestModule) -> bool {
    tm.parent.as_ref().is_some_and(|p| p.0.as_str().trim_start_matches("::") == "ActionView::TestCase")
}

fn bodies(tm: &TestModule) -> impl Iterator<Item = &Expr> {
    tm.setup.iter().chain(tm.tests.iter().map(|t| &t.body)).chain(tm.helpers.iter().map(|m| &m.body))
}

fn is_call(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Send { recv: None, method, .. } => HELPERS.contains(&method.as_str()),
        ExprNode::Send { recv: Some(r), .. } => crate::lower::turbo_stream_forms::is_builder(r),
        _ => false,
    }
}

/// `channel: RoomChannel` as Rails writes it, the class's name: the test's own class is no constant of a template.
fn channel_by_name(call: &mut Expr) {
    let ExprNode::Send { method, args, .. } = &mut *call.node else { return };
    if method.as_str() != "turbo_stream_from" {
        return;
    }
    let Some(ExprNode::Hash { entries, .. }) = args.last_mut().map(|a| &mut *a.node) else { return };
    for (k, v) in entries {
        if matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "channel")
            && let ExprNode::Const { path } = &*v.node
        {
            let name = path.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("::");
            *v.node = ExprNode::Lit { value: Literal::Str { value: name } };
        }
    }
}

fn contains_call(e: &Expr) -> bool {
    let mut found = is_call(e);
    e.node.for_each_child(&mut |c| found = found || contains_call(c));
    found
}

fn extract(e: &mut Expr, host: &Host, forms: &crate::lower::turbo_stream_forms::Forms, app: &mut App, count: &mut usize) {
    if !is_call(e) {
        e.node.for_each_child_mut(&mut |c| extract(c, host, forms, app, count));
        return;
    }
    let span = e.span;
    let mut call = e.clone();
    channel_by_name(&mut call);
    let mut given = Given { own: host.own, constants: host.constants, values: Vec::new(), refused: false, always: true, taken: names_in(e) };
    if let Some(dirs) = host.views {
        let is_custom = host.custom_actions.is_some_and(|custom| {
            matches!(
                &*call.node,
                ExprNode::Send { recv: Some(r), method, .. }
                    if crate::lower::turbo_stream_forms::is_builder(r)
                        && custom.contains(method.as_str())
            )
        });
        if is_custom {
            // Custom actions dispatch at runtime through `ViewContext#render`,
            // which resolves bare `partial:` / `layout:` kwargs dynamically
            // using the live controller's prefixes. Keep those kwargs bare
            // while still stripping `helpers.` / `view_context.` receivers and
            // qualifying partials inside any template-lowered block body.
            if let ExprNode::Send { recv, args, block, .. } = &mut *call.node {
                if let Some(r) = recv {
                    as_in_a_template(r, dirs, app, &mut given.refused, true);
                }
                for a in args {
                    as_in_a_template(a, dirs, app, &mut given.refused, false);
                }
                if let Some(b) = block {
                    as_in_a_template(b, dirs, app, &mut given.refused, true);
                }
            }
        } else {
            as_in_a_template(&mut call, dirs, app, &mut given.refused, true);
        }
    }
    given.take(&mut call, &mut Vec::new());
    if given.refused || matches!(&*call.node, ExprNode::Send { recv: None, method, .. } if host.own.contains(method)) {
        return;
    }
    let stem = format!("call_{count}");
    let name = Symbol::from(format!("{}/_{stem}", host.dir));
    let subject = Symbol::from("unread_subject");
    let keywords = given.values.iter().map(|(name, _)| Param::keyword(Symbol::from(name.as_str()), None));
    let mut view = View {
        name: name.clone(),
        format: Symbol::from("html"),
        locals: crate::ty::Row::default(),
        body: crate::lower::turbo_stream_forms::appended(call, span),
        strict_locals: Some(std::iter::once(Param::keyword(subject, None)).chain(keywords).collect()),
        strict_kwrest: None,
        header_strict_locals: Vec::new(),
        analysis_only: false,
        broadcast_locals: Vec::new(),
        any_record: false,
        jbuilder: false,
        synthetic_view_call: true,
    };
    forms.rewrite_view(&mut view);
    let types = given.values.iter().filter_map(|(name, value)| Some((Symbol::from(name.as_str()), value.ty.clone()?))).collect();
    app.partial_local_types.insert(name.clone(), types);
    if let Some(dirs) = host.views
        && !dirs.is_empty()
    {
        app.view_lookup_prefixes.insert(name.clone(), dirs.to_vec());
    }
    app.views.push(view);
    // Left in the test where the template would not answer it either: in the app's tree it would refuse every build.
    let (written, _) = crate::emit::diagnostics::scope(|| crate::lower::lower_view_to_library_class(app.views.last().expect("just pushed"), app));
    if written.methods().any(|m| contains_call(&m.body)) {
        app.views.pop();
        app.partial_local_types.remove(&name);
        app.view_lookup_prefixes.remove(&name);
        return;
    }
    *count += 1;
    let mut args = vec![Expr::new(span, ExprNode::Lit { value: Literal::Nil })];
    if !given.values.is_empty() {
        let entries = given.values.into_iter().map(|(name, value)| {
            (Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } }), value)
        });
        args.push(Expr::new(span, ExprNode::Hash { entries: entries.collect(), kwargs: true }));
    }
    let module = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Views"), Symbol::from(crate::naming::camelize(host.dir))] });
    e.node = Box::new(ExprNode::Send { recv: Some(module), method: Symbol::from(stem), args, block: None, parenthesized: true });
    e.ty = Some(Ty::Str);
}

/// What the call reads of its test, each of which its partial takes as a local.
struct Given<'a> {
    own: &'a [Symbol],
    constants: &'a [Symbol],
    /// In the order Ruby would read them.
    values: Vec<(String, Expr)>,
    refused: bool,
    /// Whether what is read here is read once however the call runs: not in a block, nor in one arm of a choice.
    always: bool,
    /// The names the call itself holds, which one made here must not be.
    taken: crate::det::HashSet<String>,
}

impl Given<'_> {
    fn fresh(&mut self, name: &str) -> String {
        let mut name = name.to_string();
        while !self.taken.insert(name.clone()) {
            name.push('_');
        }
        name
    }

    fn take(&mut self, e: &mut Expr, bound: &mut Vec<Symbol>) {
        let (name, held) = match &*e.node {
            ExprNode::Var { name, .. } if !bound.contains(name) => (name.as_str().to_string(), e.clone()),
            ExprNode::Ivar { name } => {
                let given = self.values.iter().find(|(_, v)| matches!(&*v.node, ExprNode::Ivar { name: n } if n == name)).map(|(n, _)| n.clone());
                (given.unwrap_or_else(|| self.fresh(&format!("held_{}", name.as_str()))), e.clone())
            }
            // Each call its own: it may answer another value the next time.
            ExprNode::Send { recv: None, method, block: None, .. } if self.own.contains(method) => {
                self.refused = self.refused || !self.always || reads_any(e, bound);
                (self.fresh(&format!("own_{}_{}", method.as_str().trim_end_matches(['?', '!']), self.values.len())), e.clone())
            }
            ExprNode::Send { recv: None, method, .. } if self.own.contains(method) => {
                self.refused = true;
                return;
            }
            ExprNode::Const { path } if path.first().is_some_and(|s| self.constants.contains(s)) => {
                self.refused = true;
                return;
            }
            // Its value would not reach the test.
            ExprNode::Assign { target: LValue::Var { name, .. }, .. } | ExprNode::OpAssign { target: LValue::Var { name, .. }, .. }
                if !bound.contains(name) =>
            {
                self.refused = true;
                return;
            }
            ExprNode::Assign { target: LValue::Ivar { .. }, .. } | ExprNode::OpAssign { target: LValue::Ivar { .. }, .. } | ExprNode::SelfRef => {
                self.refused = true;
                return;
            }
            ExprNode::Lambda { params, extra_params, block_locals, rest_param, block_param, .. } => {
                let before = bound.len();
                bound.extend(rest_param.iter().chain(block_param.iter()).cloned());
                bound.extend(params.iter().cloned().chain(extra_params.iter().map(|p| p.name.clone())).chain(block_locals.iter().cloned()));
                let always = std::mem::replace(&mut self.always, false);
                e.node.for_each_child_mut(&mut |c| self.take(c, bound));
                self.always = always;
                bound.truncate(before);
                return;
            }
            ExprNode::If { .. } | ExprNode::BoolOp { .. } | ExprNode::Case { .. } => {
                let always = std::mem::replace(&mut self.always, false);
                e.node.for_each_child_mut(&mut |c| self.take(c, bound));
                self.always = always;
                return;
            }
            _ => {
                e.node.for_each_child_mut(&mut |c| self.take(c, bound));
                return;
            }
        };
        *e.node = ExprNode::Var { id: VarId(0), name: Symbol::from(name.as_str()) };
        if !self.values.iter().any(|(n, _)| *n == name) {
            self.values.push((name, held));
        }
    }
}

fn reads_any(e: &Expr, bound: &[Symbol]) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Var { name, .. } if bound.contains(name));
    e.node.for_each_child(&mut |c| found = found || reads_any(c, bound));
    found
}

fn names_in(e: &Expr) -> crate::det::HashSet<String> {
    fn walk(e: &Expr, out: &mut crate::det::HashSet<String>) {
        match &*e.node {
            ExprNode::Var { name, .. } => drop(out.insert(name.as_str().to_string())),
            ExprNode::Lambda { params, extra_params, block_locals, rest_param, block_param, .. } => {
                let names = params.iter().chain(extra_params.iter().map(|p| &p.name)).chain(block_locals).chain(rest_param).chain(block_param);
                out.extend(names.map(|n| n.as_str().to_string()));
            }
            _ => {}
        }
        e.node.for_each_child(&mut |c| walk(c, out));
    }
    let mut out = crate::det::HashSet::default();
    walk(e, &mut out);
    out
}
