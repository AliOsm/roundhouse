//! `Turbo::Native::Navigation` (turbo-rails 2.0.23), which the gem's engine includes in every controller: written out where the
//! app calls it, so an action's own `redirect_to` answers it on every target. The page a native app is sent to, and its
//! routes, come with the first such call.

use crate::app::App;
use crate::det::HashSet;
use crate::dialect::{Controller, ControllerBodyItem, Filter, MethodReceiver};
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{ClassId, Symbol, VarId};
use crate::span::Span;

const PAGES: &str = "Turbo::Native::NavigationController";

/// Before the views are read: the controllers, their concerns, and what the calls need.
pub(super) fn expand_controllers(app: &mut App) {
    if !mentioned(app) {
        return;
    }
    // A `…_url` the app defines may do anything; a route's only names a page.
    let made: HashSet<String> = app
        .controllers
        .iter()
        .flat_map(|c| c.actions())
        .map(|a| a.name.as_str().to_string())
        .chain(app.library_classes.iter().flat_map(|c| c.methods()).map(|m| m.name.as_str().to_string()))
        .collect();
    let own: Vec<Own> = app.controllers.iter().map(|c| Own::of_controller(app, c)).collect();
    let mut sent = false;
    for (controller, own) in app.controllers.iter_mut().zip(&own) {
        for item in &mut controller.body {
            match item {
                ControllerBodyItem::Action { action, .. } => own.redirects(&mut action.body, &made, &mut sent),
                ControllerBodyItem::Unknown { expr, .. } => own.redirects(expr, &made, &mut sent),
                _ => {}
            }
        }
    }
    // Only concerns are read so far; a helper has no action to redirect.
    for module in app.library_classes.iter_mut().filter(|c| c.is_module) {
        let own = Own::such(|name| module.methods().any(|m| m.name.as_str() == name));
        for method in module.methods_mut().filter(|m| m.receiver == MethodReceiver::Instance) {
            own.redirects(&mut method.body, &made, &mut sent);
        }
    }
    define_predicates(app);
    if sent || names_a_page(app) {
        add_pages(app);
    }
}

/// The predicates as methods of each controller no other one is above, where the gem's module has them: a filter's `if:`, a
/// concern and an app's own override all find them as they would there.
fn define_predicates(app: &mut App) {
    let names: Vec<ClassId> = app.controllers.iter().map(|c| c.name.clone()).collect();
    let roots: Vec<(usize, Own)> = app
        .controllers
        .iter()
        .enumerate()
        .filter(|(_, c)| c.parent.as_ref().is_none_or(|p| !names.contains(p)))
        .map(|(at, c)| (at, Own::of_controller(app, c)))
        .collect();
    for (at, own) in roots {
        let methods: String = PREDICATES
            .iter()
            .filter(|name| !own.0.contains(name))
            .map(|name| format!("  def {name}\n    request.user_agent.to_s.match?(/(Turbo|Hotwire) Native/)\n  end\n"))
            .collect();
        super::controller_macro_synth::append_private_actions(&mut app.controllers[at], "<turbo/native>", &methods);
    }
}

/// Whether a controller or a concern names any of the module's methods, a filter's `if: :turbo_native_app?` among them.
fn mentioned(app: &App) -> bool {
    fn within(e: &Expr) -> bool {
        let mut found = match &*e.node {
            ExprNode::Send { method, .. } => names(method.as_str()),
            ExprNode::Lit { value: Literal::Sym { value } } => names(value.as_str()),
            _ => false,
        };
        e.node.for_each_child(&mut |c| found = found || within(c));
        found
    }
    let guarded = |f: &Filter| {
        [&f.if_cond, &f.unless_cond].into_iter().flatten().any(|c| names(c.as_str()))
            || [&f.if_cond_expr, &f.unless_cond_expr].into_iter().flatten().any(within)
    };
    names_a_page(app)
        || app.library_classes.iter().filter(|c| c.is_module).flat_map(|c| c.methods()).any(|m| within(&m.body))
        || app.concern_filters.values().flatten().any(guarded)
        || app.controllers.iter().flat_map(|c| &c.body).any(|item| match item {
            ControllerBodyItem::Action { action, .. } => within(&action.body),
            ControllerBodyItem::Unknown { expr, .. } => within(expr),
            ControllerBodyItem::Filter { filter, .. } => guarded(filter),
            _ => false,
        })
}

/// The predicates in the views and the helpers, which the gem declares with `helper_method`: written out, as neither has the
/// controller's methods, but where the app declares its own for them.
pub(super) fn expand_views(app: &mut App) {
    let own = Own::such(|name| app.helper_method_declarers.contains_key(&Symbol::from(name)));
    let helpers = app.helper_modules.clone();
    for module in app.library_classes.iter_mut().filter(|c| helpers.contains(&c.name)) {
        let own = Own::such(|name| own.0.contains(&name) || module.methods().any(|m| m.name.as_str() == name));
        for method in module.methods_mut().filter(|m| m.receiver == MethodReceiver::Instance) {
            own.predicates(&mut method.body);
        }
    }
    for view in &mut app.views {
        own.predicates(&mut view.body);
    }
}

/// Whether a call of this name was one of the gem's, for the report of what is left (`lower::broadcast_calls`).
pub(crate) fn names(method: &str) -> bool {
    PREDICATES.contains(&method) || REDIRECTS.iter().any(|r| r.0 == method)
}

/// The names the app defines itself, whose calls are its own.
struct Own(Vec<&'static str>);

const PREDICATES: [&str; 2] = ["hotwire_native_app?", "turbo_native_app?"];
const REDIRECTS: [(&str, &str, bool); 6] = [
    ("recede_or_redirect_to", "recede", false),
    ("resume_or_redirect_to", "resume", false),
    ("refresh_or_redirect_to", "refresh", false),
    ("recede_or_redirect_back_or_to", "recede", true),
    ("resume_or_redirect_back_or_to", "resume", true),
    ("refresh_or_redirect_back_or_to", "refresh", true),
];

impl Own {
    fn such(defined: impl Fn(&str) -> bool) -> Self {
        Own(PREDICATES.into_iter().chain(REDIRECTS.map(|r| r.0)).filter(|n| defined(n)).collect())
    }

    /// Those of the controller, the ones above it and the modules they include: another controller's method is not this one's.
    fn of_controller(app: &App, controller: &Controller) -> Self {
        let mut line = vec![controller];
        while let Some(above) = line.last().and_then(|c| c.parent.as_ref()).and_then(|p| app.controllers.iter().find(|c| c.name == *p)) {
            if line.iter().any(|c| c.name == above.name) {
                break;
            }
            line.push(above);
        }
        let mut included = Vec::new();
        for item in line.iter().flat_map(|c| &c.body) {
            if let ControllerBodyItem::Unknown { expr, .. } = item
                && let ExprNode::Send { recv: None, method, args, .. } = &*expr.node
                && matches!(method.as_str(), "include" | "prepend")
            {
                included.extend(args.iter().filter_map(|a| match &*a.node {
                    ExprNode::Const { path } => path.last().map(|s| s.as_str()),
                    _ => None,
                }));
            }
        }
        let mut at = 0;
        while at < included.len() {
            let more: Vec<&str> = app
                .library_classes
                .iter()
                .filter(|c| c.is_module && crate::naming::demodulize(c.name.0.as_str()) == included[at])
                .flat_map(|c| c.includes())
                .map(|i| crate::naming::demodulize(i.0.as_str()))
                .filter(|i| !included.contains(i))
                .collect();
            included.extend(more);
            at += 1;
        }
        Own::such(|name| {
            line.iter().flat_map(|c| c.actions()).any(|a| a.name.as_str() == name)
                || app
                    .library_classes
                    .iter()
                    .filter(|c| included.contains(&crate::naming::demodulize(c.name.0.as_str())))
                    .flat_map(|c| c.methods())
                    .any(|m| m.name.as_str() == name)
        })
    }

    fn redirects(&self, e: &mut Expr, made: &HashSet<String>, sent: &mut bool) {
        e.node.for_each_child_mut(&mut |c| self.redirects(c, made, sent));
        let ExprNode::Send { recv, method, args, block: None, .. } = &*e.node else { return };
        if !itself(recv) || self.0.contains(&method.as_str()) {
            return;
        }
        if let Some((_, action, back)) = REDIRECTS.iter().find(|r| r.0 == method.as_str())
            && let Some(written) = redirect(args, action, *back, made, e.span)
        {
            *e = written;
            *sent = true;
        }
    }

    fn predicates(&self, e: &mut Expr) {
        e.node.for_each_child_mut(&mut |c| self.predicates(c));
        let ExprNode::Send { recv, method, args, block: None, .. } = &*e.node else { return };
        if itself(recv) && args.is_empty() && PREDICATES.contains(&method.as_str()) && !self.0.contains(&method.as_str()) {
            *e = native(e.span);
        }
    }
}

fn itself(recv: &Option<Expr>) -> bool {
    recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef))
}

/// `None` where an option is not written out: which of them are the page's is not known.
fn redirect(args: &[Expr], action: &str, back: bool, made: &HashSet<String>, span: Span) -> Option<Expr> {
    let (url, options) = match args {
        [url] => (url, Vec::new()),
        [url, options] => match &*options.node {
            ExprNode::Hash { entries, .. } => (url, entries.clone()),
            _ => return None,
        },
        _ => return None,
    };
    if matches!(&*url.node, ExprNode::Splat { .. }) {
        return None;
    }
    // Ruby works every argument out before the method chooses; one that only names a page or a value has nothing to do.
    let mut binds = Vec::new();
    let url = &settled(url, made, &mut binds);
    let options: Vec<(Expr, Expr)> = options.into_iter().map(|(k, v)| { let v = settled(&v, made, &mut binds); (k, v) }).collect();
    let mut query = Vec::new();
    let mut native_params = Vec::new();
    let mut rest = Vec::new();
    for (key, value) in options {
        let ExprNode::Lit { value: Literal::Sym { value: name } } = &*key.node else { return None };
        match name.as_str() {
            "native_params" => match &*value.node {
                ExprNode::Hash { entries, .. } => native_params = entries.clone(),
                ExprNode::Lit { value: Literal::Nil | Literal::Bool { value: false } } => {}
                _ => return None,
            },
            "notice" => {
                query.push((key.clone(), value.clone()));
                rest.push((key, value));
            }
            _ => rest.push((key, value)),
        }
    }
    for (key, value) in native_params {
        if !matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { .. } }) {
            return None;
        }
        query.retain(|(k, _)| !same_name(k, &key));
        query.push((key, value));
    }
    let page = send(None, &format!("turbo_{action}_historical_location_url"), kwargs(query, span), span);
    let to_page = send(None, "redirect_to", vec![page], span);
    let otherwise = if back {
        let mut options = vec![(symbol("fallback_location", span), url.clone())];
        options.extend(rest);
        send(None, "redirect_back", kwargs(options, span), span)
    } else {
        let mut args = vec![url.clone()];
        args.extend(kwargs(rest, span));
        send(None, "redirect_to", args, span)
    };
    let cond = send(None, "turbo_native_app?", Vec::new(), span);
    let chosen = Expr::new(span, ExprNode::If { cond, then_branch: to_page, else_branch: otherwise });
    if binds.is_empty() {
        return Some(chosen);
    }
    binds.push(chosen);
    Some(Expr::new(span, ExprNode::Seq { exprs: binds }))
}

/// `value`, or the local it is bound to where working it out may do something.
fn settled(value: &Expr, made: &HashSet<String>, binds: &mut Vec<Expr>) -> Expr {
    if plain(value, made) {
        return value.clone();
    }
    if let ExprNode::Hash { entries, kwargs } = &*value.node {
        let entries = entries.iter().map(|(k, v)| (k.clone(), settled(v, made, binds))).collect();
        return Expr::new(value.span, ExprNode::Hash { entries, kwargs: *kwargs });
    }
    let name = Symbol::from(format!("native_given_{}_{}", value.span.end, binds.len()));
    let target = LValue::Var { id: VarId(0), name: name.clone() };
    binds.push(Expr::new(value.span, ExprNode::Assign { target, value: value.clone() }));
    Expr::new(value.span, ExprNode::Var { id: VarId(0), name })
}

fn plain(e: &Expr, made: &HashSet<String>) -> bool {
    let known = match &*e.node {
        ExprNode::Lit { .. } | ExprNode::SelfRef | ExprNode::Var { .. } | ExprNode::Ivar { .. } | ExprNode::Const { .. } => true,
        ExprNode::Hash { .. } | ExprNode::Array { .. } | ExprNode::StringInterp { .. } => true,
        ExprNode::Send { recv, method, block: None, .. } => {
            let name = method.as_str();
            itself(recv) && !made.contains(name) && (name.ends_with("_url") || name.ends_with("_path") || name == "params")
                || name == "[]" && recv.as_ref().is_some_and(|r| matches!(&*r.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "params"))
        }
        _ => false,
    };
    let mut all = known;
    e.node.for_each_child(&mut |c| all = all && plain(c, made));
    all
}

fn same_name(a: &Expr, b: &Expr) -> bool {
    matches!((&*a.node, &*b.node), (ExprNode::Lit { value: Literal::Sym { value: a } }, ExprNode::Lit { value: Literal::Sym { value: b } }) if a == b)
}

/// `request.user_agent.to_s.match?(/(Turbo|Hotwire) Native/)`
fn native(span: Span) -> Expr {
    let request = send(None, "request", Vec::new(), span);
    let text = send(Some(send(Some(request), "user_agent", Vec::new(), span)), "to_s", Vec::new(), span);
    let names = Literal::Regex { pattern: "(Turbo|Hotwire) Native".to_string(), flags: String::new() };
    send(Some(text), "match?", vec![Expr::new(span, ExprNode::Lit { value: names })], span)
}

fn send(recv: Option<Expr>, method: &str, args: Vec<Expr>, span: Span) -> Expr {
    let parenthesized = !args.is_empty();
    Expr::new(span, ExprNode::Send { recv, method: Symbol::from(method), args, block: None, parenthesized })
}

fn symbol(name: &str, span: Span) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } })
}

fn kwargs(entries: Vec<(Expr, Expr)>, span: Span) -> Vec<Expr> {
    if entries.is_empty() { Vec::new() } else { vec![Expr::new(span, ExprNode::Hash { entries, kwargs: true })] }
}

/// A `turbo_recede_historical_location_url` of the app's own.
fn names_a_page(app: &App) -> bool {
    fn within(e: &Expr) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Send { recv: None, method, .. }
            if method.as_str().starts_with("turbo_") && method.as_str().contains("_historical_location_"));
        e.node.for_each_child(&mut |c| found = found || within(c));
        found
    }
    app.controllers.iter().flat_map(|c| c.actions()).any(|a| within(&a.body))
        || app.library_classes.iter().flat_map(|c| c.methods()).any(|m| within(&m.body))
}

fn add_pages(app: &mut App) {
    if app.controllers.iter().any(|c| c.name.0.as_str() == PAGES) {
        return;
    }
    let pages = format!(
        "class {PAGES} < ActionController::Base\n  def recede\n    render html: \"Going back…\"\n  end\n\n  def refresh\n    render html: \"Refreshing…\"\n  end\n\n  def resume\n    render html: \"Staying put…\"\n  end\nend\n"
    );
    let mut routes = String::from("Rails.application.routes.draw do\n");
    for action in ["recede", "resume", "refresh"] {
        routes.push_str(&format!("  get \"{action}_historical_location\", to: \"turbo/native/navigation#{action}\", as: :turbo_{action}_historical_location\n"));
    }
    routes.push_str("end\n");
    let (pages, _) = super::prism::scope(|| super::controller::ingest_controller(pages.as_bytes(), "<turbo/native>"));
    let (routes, _) = super::prism::scope(|| super::routes::ingest_routes(routes.as_bytes(), "<turbo/native>"));
    if let (Ok(Some(controller)), Ok(table)) = (pages, routes) {
        app.controllers.push(controller);
        // After the app's own, one of which may answer the path.
        app.routes.entries.extend(table.entries);
    }
}
