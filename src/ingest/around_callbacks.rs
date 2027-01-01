//! `around_save :wrap`: the method around the write becomes two, of the callbacks Rails runs in the same places. What it
//! does ahead of its `yield` is a `before_save` where the `around_save` is written, so a `before_save` below it runs
//! inside; what follows the `yield` runs ahead of every `after_save`, the last declared first.
//!
//! ```ruby
//! def _around_save_wrap_in
//!   unless active?                                      # the `if:`
//!     (@__around_save_wrap ||= []).push(false)
//!     return
//!   end
//!   changed = will_save_change_to_name?
//!   (@__around_save_wrap_changed ||= []).push(changed)  # a local the second half reads
//!   (@__around_save_wrap ||= []).push(true)
//! end
//! ```
//!
//! On a stack, as a callback may save the record again before the first save comes back.
//!
//! Left as written, and reported: a `yield` that is no statement of its own at the top of the method (a condition's, a
//! `rescue`'s, `saved = yield`), more than one, a `return` ahead of it, which saves nothing, a local a `rescue` or a
//! pattern binds ahead of it, a closure made ahead of it, a `block_given?`, a condition whose lambda has a local or a
//! `next`, and any option but `if:` and `unless:`; and in a family of
//! models, one whose method a subclass overrides, and one beside a parent's own `around_*`, or `after_*` of the same write.
//!
//! Not kept apart: a save that raised past a `yield`, when the app rescues it and saves the same record again. Should a
//! `before_*` stop that one ahead of the callback, the second half still runs, for the first save.

use crate::dialect::{Callback, CallbackHook, MethodDef, MethodReceiver, Model, ModelBodyItem};
use crate::expr::{BoolOpKind, Expr, ExprNode, LValue, Literal, OpAssignOp};
use crate::ident::{ClassId, Symbol, VarId};

pub(super) fn lower_around_callbacks(app: &mut crate::App) {
    let families: Vec<Family> = app.models.iter().map(|model| family(app, model)).collect();
    for (model, family) in app.models.iter_mut().zip(families) {
        let mut after = Vec::new();
        let mut exits: Vec<(u8, Symbol)> = Vec::new();
        for at in 0..model.body.len() {
            let Some((name, hooks, target, condition)) = declared(&model.body[at]) else { continue };
            if family.overridden.contains(&target) || family.after.contains(name) {
                continue;
            }
            // Declared once more, it moves in Rails, and one name cannot hold both.
            if (0..model.body.len()).any(|other| other != at && declared(&model.body[other]).is_some_and(|(n, _, t, _)| n == name && t == target)) {
                continue;
            }
            let Some((first, second)) = split(model, name, &target, condition) else { continue };
            let callback = |hook: CallbackHook, method: &MethodDef| Callback {
                hook, targets: vec![method.name.clone()], on: None, also_on: Vec::new(), condition: None, prepend: false,
            };
            let (before_hook, after_hook) = hooks;
            let ModelBodyItem::Unknown { leading_comments, leading_blank_line, expr } = &model.body[at] else { continue };
            let span = expr.span;
            let written = ModelBodyItem::Callback {
                callback: callback(before_hook, &first),
                leading_comments: leading_comments.clone(),
                leading_blank_line: *leading_blank_line,
                span,
            };
            // A create or an update is inside its save.
            exits.insert(0, (u8::from(name == "save"), second.name.clone()));
            after.insert(0, ModelBodyItem::Callback { callback: callback(after_hook, &second), leading_comments: vec![], leading_blank_line: false, span });
            model.body[at] = written;
            for method in [first, second] {
                model.body.push(ModelBodyItem::Method { method, leading_comments: vec![], leading_blank_line: true });
            }
        }
        if !after.is_empty() {
            exits.sort_by_key(|(outer, _)| *outer);
            model.body.push(ModelBodyItem::Method { method: exits_method(model, &exits), leading_comments: vec![], leading_blank_line: true });
            model.body.splice(0..0, after);
        }
    }
}

/// What a model's relatives have that its own `around_*` cannot be split beside.
struct Family {
    /// The writes a parent has an `around_*` or an `after_*` for, whose order with the child's is not kept.
    after: std::collections::BTreeSet<&'static str>,
    /// The instance methods a subclass defines, which Rails would call in place of the model's.
    overridden: std::collections::BTreeSet<Symbol>,
}

fn family(app: &crate::App, model: &Model) -> Family {
    let mut family = Family { after: Default::default(), overridden: Default::default() };
    if !model.body.iter().any(|item| declared(item).is_some()) {
        return family;
    }
    let parent = |class: &ClassId| {
        app.models.iter().find(|m| m.name == *class).and_then(|m| m.parent.clone())
            .or_else(|| app.library_classes.iter().find(|lc| lc.name == *class).and_then(|lc| lc.parent.clone()))
    };
    // Bounded: a class written as its own ancestor would never end.
    let above = |class: &ClassId| std::iter::successors(parent(class), |c| parent(c)).take(64).collect::<Vec<_>>();
    let ancestors = above(&model.name);
    for item in app.models.iter().filter(|m| ancestors.contains(&m.name)).flat_map(|m| &m.body) {
        let called = match item {
            ModelBodyItem::Unknown { expr, .. } => match &*expr.node {
                ExprNode::Send { recv: None, method, .. } => method.as_str(),
                _ => continue,
            },
            ModelBodyItem::Callback { callback, .. } => match callback.hook {
                CallbackHook::AfterSave => "after_save",
                CallbackHook::AfterCreate => "after_create",
                CallbackHook::AfterUpdate => "after_update",
                CallbackHook::AfterDestroy => "after_destroy",
                _ => continue,
            },
            _ => continue,
        };
        for write in ["save", "create", "update", "destroy"] {
            // Any `around_*` of a parent's: `_around_exits` runs the child's whole list ahead of it, whichever is inside.
            if called == format!("after_{write}") || called.starts_with("around_") {
                family.after.insert(write);
            }
        }
    }
    let instance = |m: &&MethodDef| m.receiver == MethodReceiver::Instance;
    for other in app.models.iter().filter(|m| m.name != model.name && above(&m.name).contains(&model.name)) {
        family.overridden.extend(other.methods().filter(instance).map(|m| m.name.clone()));
    }
    for other in app.library_classes.iter().filter(|lc| above(&lc.name).contains(&model.name)) {
        family.overridden.extend(other.methods().filter(instance).map(|m| m.name.clone()));
    }
    family
}

/// `def _around_exits`: the second half of each, the innermost first, for a save a later callback stopped.
fn exits_method(model: &Model, exits: &[(u8, Symbol)]) -> MethodDef {
    let mut method = model.methods().find(|m| m.name == exits[0].1).expect("a half just written").clone();
    let span = method.body.span;
    let call = |name: &str, args: Option<Vec<Expr>>| match args {
        Some(args) => Expr::new(span, ExprNode::Super { args: Some(args), block: None }),
        None => Expr::new(span, ExprNode::Send { recv: None, method: Symbol::from(name), args: vec![], block: None, parenthesized: false }),
    };
    let mut exprs: Vec<Expr> = exits.iter().map(|(_, name)| call(name.as_str(), None)).collect();
    // A parent's, of another write.
    exprs.push(call("", Some(vec![])));
    exprs.push(Expr::new(span, ExprNode::Lit { value: Literal::Nil }));
    method.name = Symbol::from("_around_exits");
    method.body = Expr::new(span, ExprNode::Seq { exprs });
    method.visibility = crate::dialect::MethodVisibility::Public;
    method
}

type Declared = (&'static str, (CallbackHook, CallbackHook), Symbol, Option<Expr>);

fn declared(item: &ModelBodyItem) -> Option<Declared> {
    let ModelBodyItem::Unknown { expr, .. } = item else { return None };
    let ExprNode::Send { recv: None, method, args, block: None, .. } = &*expr.node else { return None };
    let (name, hooks) = match method.as_str() {
        "around_save" => ("save", (CallbackHook::BeforeSave, CallbackHook::AfterSave)),
        "around_create" => ("create", (CallbackHook::BeforeCreate, CallbackHook::AfterCreate)),
        "around_update" => ("update", (CallbackHook::BeforeUpdate, CallbackHook::AfterUpdate)),
        "around_destroy" => ("destroy", (CallbackHook::BeforeDestroy, CallbackHook::AfterDestroy)),
        _ => return None,
    };
    let (target, options) = args.split_first()?;
    let ExprNode::Lit { value: Literal::Sym { value: target } } = &*target.node else { return None };
    let condition = match options {
        [] => None,
        [options] => {
            let ExprNode::Hash { entries, .. } = &*options.node else { return None };
            let mut asked: Vec<(bool, Expr)> = Vec::new();
            for (key, value) in entries {
                let ExprNode::Lit { value: Literal::Sym { value: key } } = &*key.node else { return None };
                match key.as_str() {
                    "if" => asked.push((false, every(value, false)?)),
                    "unless" => asked.push((true, every(value, true)?)),
                    _ => return None,
                }
            }
            all_of(asked)
        }
        _ => return None,
    };
    Some((name, hooks, target.clone(), condition))
}

/// Every condition, the `if:` ones first whatever the order written, as Rails asks them.
pub(super) fn all_of(mut asked: Vec<(bool, Expr)>) -> Option<Expr> {
    asked.sort_by_key(|(negated, _)| *negated);
    asked.into_iter().map(|(_, one)| one).reduce(both)
}

pub(super) fn both(left: Expr, right: Expr) -> Expr {
    Expr::new(left.span, ExprNode::BoolOp { op: BoolOpKind::And, surface: Default::default(), left, right })
}

/// `:active?`, `-> { active? }` or a list of them, each of which must hold (or, for `unless:`, must not).
pub(super) fn every(value: &Expr, negated: bool) -> Option<Expr> {
    if let ExprNode::Array { elements, .. } = &*value.node {
        return elements.iter().map(|e| every(e, negated)).collect::<Option<Vec<_>>>()?.into_iter().reduce(both);
    }
    let asked = match &*value.node {
        ExprNode::Lit { value: Literal::Sym { value: name } } => {
            Expr::new(value.span, ExprNode::Send { recv: None, method: name.clone(), args: vec![], block: None, parenthesized: false })
        }
        ExprNode::Lambda { params, extra_params, rest_param: None, body, .. } if params.is_empty() && extra_params.is_empty() && !needs_its_scope(body) => body.clone(),
        _ => return None,
    };
    if !negated {
        return Some(asked);
    }
    Some(Expr::new(value.span, ExprNode::Send { recv: Some(asked), method: Symbol::from("!"), args: vec![], block: None, parenthesized: false }))
}

fn yields(e: &Expr) -> usize {
    let mut count = usize::from(matches!(&*e.node, ExprNode::Yield { .. }));
    e.node.for_each_child(&mut |c| count += yields(c));
    count
}

/// Whether a block's body means something else as part of a method: a `return` or a `next` would leave the method, and
/// a local would be the method's.
pub(super) fn needs_its_scope(body: &Expr) -> bool {
    fn jumps(e: &Expr) -> bool {
        let mut found = matches!(&*e.node, ExprNode::Next { .. } | ExprNode::Break { .. } | ExprNode::Redo);
        e.node.for_each_child(&mut |c| found = found || jumps(c));
        found
    }
    let mut own = Vec::new();
    locals_assigned(body, &mut own);
    leaves(body) || jumps(body) || binds_otherwise(body) || !own.is_empty()
}

/// Whether it asks for the block Rails gives the method, which neither half has.
fn asks_for_its_block(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "block_given?");
    e.node.for_each_child(&mut |c| found = found || asks_for_its_block(c));
    found
}

/// Whether it may leave the method, which here would leave one half of it.
pub(super) fn leaves(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Return { .. });
    e.node.for_each_child(&mut |c| found = found || leaves(c));
    found
}

fn split(model: &Model, name: &str, target: &Symbol, condition: Option<Expr>) -> Option<(MethodDef, MethodDef)> {
    let method = model.methods().find(|m| m.name == *target && m.receiver == MethodReceiver::Instance)?;
    if !method.params.is_empty() || method.block_param.is_some() || yields(&method.body) != 1 || asks_for_its_block(&method.body) {
        return None;
    }
    let statements = match &*method.body.node {
        ExprNode::Seq { exprs } => exprs.clone(),
        _ => vec![method.body.clone()],
    };
    let at = statements.iter().position(|e| matches!(&*e.node, ExprNode::Yield { args } if args.is_empty()))?;
    let (ahead, behind) = (&statements[..at], &statements[at + 1..]);
    if ahead.iter().any(leaves) || ahead.iter().any(binds_otherwise) || ahead.iter().any(makes_closure) {
        return None;
    }
    let span = method.body.span;
    let node = |n: ExprNode| Expr::new(span, n);
    let ivar = |name: String| (Symbol::from(name.as_str()), Expr::new(span, ExprNode::Ivar { name: Symbol::from(name.as_str()) }));
    let set = |to: LValue, value: Expr| Expr::new(span, ExprNode::Assign { target: to, value });
    let truth = |value: bool| Expr::new(span, ExprNode::Lit { value: Literal::Bool { value } });
    let nil = || Expr::new(span, ExprNode::Lit { value: Literal::Nil });
    let send = |recv: Expr, method: &str, args: Vec<Expr>| {
        Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized: true })
    };
    let var = |name: &Symbol| Expr::new(span, ExprNode::Var { id: VarId(0), name: name.clone() });
    let local = |name: &Symbol| LValue::Var { id: VarId(0), name: name.clone() };
    let unless = |cond: Expr| node(ExprNode::If { cond, then_branch: nil(), else_branch: node(ExprNode::Return { value: nil() }) });
    // `@held ||= []` and `@held.push(value)`.
    let hold = |name: &Symbol, held: &Expr, value: Expr| {
        let empty = node(ExprNode::Array { elements: vec![], style: Default::default() });
        [node(ExprNode::OpAssign { target: LValue::Ivar { name: name.clone() }, op: OpAssignOp::OrOr, value: empty }), send(held.clone(), "push", vec![value])]
    };
    let target = spelled(target);
    let (entered_name, entered) = ivar(format!("__around_{name}_{target}"));
    let entering = match condition {
        Some(cond) => node(ExprNode::If { cond, then_branch: truth(true), else_branch: truth(false) }),
        None => truth(true),
    };
    let mut now = Symbol::from("rh_around_entered");
    while statements.iter().any(|e| reads(e, &now)) {
        now = Symbol::from(format!("{}_", now.as_str()));
    }
    let mut stay = hold(&entered_name, &entered, truth(false)).to_vec();
    stay.push(node(ExprNode::Return { value: nil() }));
    let mut first = vec![
        set(local(&now), entering),
        node(ExprNode::If { cond: var(&now), then_branch: nil(), else_branch: node(ExprNode::Seq { exprs: stay }) }),
    ];
    first.extend(ahead.iter().cloned());
    // Nil where a save stopped before it got here, and false where the condition did not hold.
    let mut second = vec![
        node(ExprNode::If { cond: send(entered.clone(), "nil?", vec![]), then_branch: node(ExprNode::Return { value: nil() }), else_branch: nil() }),
        set(local(&now), send(entered.clone(), "pop", vec![])),
        unless(var(&now)),
    ];
    let mut assigned = Vec::new();
    ahead.iter().for_each(|e| locals_assigned(e, &mut assigned));
    for carried in assigned.into_iter().filter(|local| behind.iter().any(|e| reads(e, local))) {
        let (kept_name, kept) = ivar(format!("__around_{name}_{target}_{}", carried.as_str()));
        first.extend(hold(&kept_name, &kept, var(&carried)));
        second.push(set(local(&carried), send(kept, "pop", vec![])));
    }
    // Last, so that a half which stops the save itself has not entered: Rails never got to its `yield`.
    first.extend(hold(&entered_name, &entered, truth(true)));
    first.push(nil());
    second.extend(behind.iter().cloned());
    second.push(nil());
    let half = |part: &str, exprs: Vec<Expr>| {
        let mut half = method.clone();
        half.name = Symbol::from(format!("_around_{name}_{target}_{part}"));
        half.body = Expr::new(span, ExprNode::Seq { exprs });
        half
    };
    Some((half("in", first), half("out", second)))
}

/// A method's name as part of another's, `stamp!` apart from `stamp`.
fn spelled(name: &Symbol) -> String {
    name.as_str().replace('!', "_bang").replace('?', "_asked")
}

/// Whether a `rescue` or a pattern names a local in it, which is no assignment to carry.
pub(super) fn binds_otherwise(e: &Expr) -> bool {
    let mut found = match &*e.node {
        ExprNode::BeginRescue { rescues, .. } => rescues.iter().any(|clause| clause.binding.is_some()),
        ExprNode::CaseMatch { .. } | ExprNode::MatchPredicate { .. } | ExprNode::MatchRequired { .. } => true,
        _ => false,
    };
    e.node.for_each_child(&mut |c| found = found || binds_otherwise(c));
    found
}

/// Whether it makes a proc to call later, which shares its locals with the method and not with their copies.
fn makes_closure(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Lambda { .. } => true,
        ExprNode::Send { recv, method, args, block: Some(block), .. } => {
            let made = matches!(method.as_str(), "lambda" | "proc")
                || method.as_str() == "new" && matches!(recv.as_ref().map(|r| &*r.node), Some(ExprNode::Const { path }) if path.last().is_some_and(|name| name.as_str() == "Proc"));
            let body = match &*block.node {
                ExprNode::Lambda { body, .. } => makes_closure(body),
                _ => makes_closure(block),
            };
            made || body || recv.as_ref().is_some_and(makes_closure) || args.iter().any(makes_closure)
        }
        _ => {
            let mut found = false;
            e.node.for_each_child(&mut |c| found = found || makes_closure(c));
            found
        }
    }
}

/// The locals assigned outside any block, whose own do not outlive it.
fn locals_assigned(e: &Expr, out: &mut Vec<Symbol>) {
    if matches!(&*e.node, ExprNode::Lambda { .. }) {
        return;
    }
    let mut add = |target: &LValue| {
        if let LValue::Var { name, .. } = target
            && !out.contains(name)
        {
            out.push(name.clone());
        }
    };
    match &*e.node {
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => add(target),
        ExprNode::MultiAssign { targets, .. } => targets.iter().for_each(add),
        _ => {}
    }
    e.node.for_each_child(&mut |c| locals_assigned(c, out));
}

fn reads(e: &Expr, local: &Symbol) -> bool {
    // `n += 1` reads it as well.
    let mut found = matches!(&*e.node, ExprNode::Var { name, .. } | ExprNode::OpAssign { target: LValue::Var { name, .. }, .. } if name == local);
    e.node.for_each_child(&mut |c| found = found || reads(c, local));
    found
}
