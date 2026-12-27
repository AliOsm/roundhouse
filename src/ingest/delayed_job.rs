//! delayed_job 4.2's `record.delay(options).message(args)` and `Klass.delay.message`: a row of `delayed_jobs` the gem's own
//! worker runs (`runtime/gems/delayed_job/delayed_job.rb`).
//!
//! The gem's `delay` answers a proxy whose `method_missing` takes the message, which no static target has. The two calls are
//! read as one, and the message stays in a block: it is typed as the call it is, so one the target lacks is reported, and it
//! is what runs where `delay_jobs` is off.
//!
//! # Boundary
//!
//! * The gem is in `Gemfile.lock` and the schema has its `delayed_jobs`, on which `Delayed::Job` is a model.
//! * An argument is nil, true, false, a number, a String, a Symbol, a saved record, or an Array or a Hash of these; the runtime
//!   raises ArgumentError for another.
//! * Left as written, so reported: `Mailer.delay` (the gem delivers what its message answers), keyword, splat and block
//!   arguments, an option other than `queue:`, `priority:` and `run_at:`, `handle_asynchronously`, and `Delayed::Job.enqueue`.
//! * The worker, its plugins and its hooks are the gem's.

use crate::App;
use crate::dialect::MethodReceiver;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{ClassId, Symbol};

const TABLE: &str = "delayed_jobs";

pub(crate) fn expand(app: &mut App) {
    if !app.gem_lock.as_ref().is_some_and(|lock| lock.has("delayed_job")) || !app.schema.tables.contains_key(&Symbol::from(TABLE)) {
        return;
    }
    if !app.models.iter().any(|m| m.name.0.as_str() == "Delayed::Job") {
        let source = format!("class Delayed::Job < ActiveRecord::Base\n  self.table_name = \"{TABLE}\"\nend\n");
        let Some(job) = super::acts_as_votable::synthesize(&source, "<delayed_job>", "Delayed::Job", app) else { return };
        app.models.push(job);
    }
    // An app's own `def delay` is what its calls reach.
    let own = app.library_classes.iter().flat_map(|c| c.methods.iter()).chain(app.models.iter().flat_map(|m| m.methods()));
    if own.into_iter().any(|m| m.name.as_str() == "delay") {
        return;
    }
    let mailers = mailers(app);
    let models: crate::det::HashSet<ClassId> = app.models.iter().map(|m| m.name.clone()).collect();
    crate::lower::for_each_sided_hook_body(app, &mut |owner, side, body| {
        let own = owner.filter(|o| models.contains(*o)).and_then(|o| match side {
            Some(MethodReceiver::Instance) => Some(expr(ExprNode::SelfRef)),
            Some(MethodReceiver::Class) => Some(constant(o.0.as_str())),
            None => None,
        });
        rewrite(body, own.as_ref(), &mailers);
    });
}

fn mailers(app: &App) -> crate::det::HashSet<String> {
    let parents: crate::det::HashMap<&str, &str> =
        app.library_classes.iter().filter_map(|c| Some((c.name.0.as_str(), c.parent.as_ref()?.0.as_str()))).collect();
    app.library_classes
        .iter()
        .map(|c| c.name.0.as_str())
        .filter(|name| {
            let mut at = Some(*name);
            (0..32).any(|_| {
                let parent = at.and_then(|name| parents.get(name).copied());
                at = parent;
                parent.is_some_and(|p| p.trim_start_matches("::") == "ActionMailer::Base")
            })
        })
        .map(str::to_string)
        .collect()
}

fn expr(node: ExprNode) -> Expr {
    Expr::new(crate::span::Span::synthetic(), node)
}

fn constant(name: &str) -> Expr {
    expr(ExprNode::Const { path: name.split("::").map(Symbol::from).collect() })
}

/// Read again without a second evaluation being seen.
fn repeats(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::SelfRef | ExprNode::Var { .. } | ExprNode::Ivar { .. } | ExprNode::Const { .. } => true,
        ExprNode::Lit { value } => !matches!(value, Literal::Str { .. }),
        _ => false,
    }
}

fn is_option(key: &Expr) -> bool {
    matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { value } } if ["queue", "priority", "run_at"].contains(&value.as_str()))
}

fn rewrite(e: &mut Expr, own: Option<&Expr>, mailers: &crate::det::HashSet<String>) {
    e.node.for_each_child_mut(&mut |child| rewrite(child, own, mailers));
    let Some(call) = delayed(e, own, mailers) else { return };
    let span = e.span;
    let ty = e.ty.take();
    *e = call;
    e.ty = ty;
    // Its own names are of this file's constants, not of the class the call is written in.
    fn place(e: &mut Expr, span: crate::span::Span) {
        if e.span.is_synthetic() {
            e.span = span;
        }
        e.node.for_each_child_mut(&mut |child| place(child, span));
    }
    place(e, span);
}

fn delayed(e: &Expr, own: Option<&Expr>, mailers: &crate::det::HashSet<String>) -> Option<Expr> {
    let ExprNode::Send { recv: Some(proxy), method: message, args, block: None, .. } = &*e.node else { return None };
    let ExprNode::Send { recv: target, method, args: options, block: None, .. } = &*proxy.node else { return None };
    if method.as_str() != "delay" {
        return None;
    }
    let target = target.as_ref().or(own)?.clone();
    let class = match &*target.node {
        ExprNode::Const { path } => Some(path.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("::")),
        _ => None,
    };
    if class.as_ref().is_some_and(|name| mailers.contains(name)) {
        return None;
    }
    let options = match options.as_slice() {
        [] => expr(ExprNode::Hash { entries: Vec::new(), kwargs: false }),
        [given] => match &*given.node {
            ExprNode::Hash { entries, .. } if entries.iter().all(|(key, _)| is_option(key)) => {
                expr(ExprNode::Hash { entries: entries.clone(), kwargs: false })
            }
            _ => return None,
        },
        _ => return None,
    };
    if args.iter().any(|arg| matches!(&*arg.node, ExprNode::Hash { kwargs: true, .. } | ExprNode::Splat { .. })) {
        return None;
    }
    let mut stmts = Vec::new();
    let mut once = |value: &Expr, what: String| {
        if repeats(value) {
            return value.clone();
        }
        let name = Symbol::from(format!("__delayed_{what}_{}", e.span.start));
        let var = |name: &Symbol| crate::expr::LValue::Var { id: crate::ident::VarId(0), name: name.clone() };
        stmts.push(expr(ExprNode::Assign { target: var(&name), value: value.clone() }));
        expr(ExprNode::Var { id: crate::ident::VarId(0), name })
    };
    let target = once(&target, "target".to_string());
    let args: Vec<Expr> = args.iter().enumerate().map(|(n, arg)| once(arg, format!("arg{n}"))).collect();
    let send = |recv: Expr, method: &str, args: Vec<Expr>, block: Option<Expr>| {
        expr(ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block, parenthesized: true })
    };
    let name = expr(ExprNode::Lit { value: Literal::Sym { value: message.clone() } });
    let list = expr(ExprNode::Array { elements: args.clone(), style: Default::default() });
    let handler = match &class {
        Some(class) => send(constant("Delayed::Handler"), "of_class", vec![expr(ExprNode::Lit { value: Literal::Str { value: class.clone() } }), name, list], None),
        None => send(constant("Delayed::Handler"), "of_record", vec![target.clone(), name, list], None),
    };
    let block = expr(ExprNode::Lambda {
        params: Vec::new(),
        block_param: None,
        body: Expr::new(e.span, ExprNode::Send { recv: Some(target), method: message.clone(), args, block: None, parenthesized: true }),
        block_style: crate::expr::BlockStyle::Brace,
    });
    let call = send(constant("Delayed"), "enqueue_call", vec![handler, options], Some(block));
    if stmts.is_empty() {
        return Some(call);
    }
    stmts.push(call);
    Some(expr(ExprNode::Seq { exprs: stmts }))
}
