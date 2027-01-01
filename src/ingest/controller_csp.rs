//! Controller & concern `content_security_policy` declarations: Rails' helper registers a `before_action` that clones
//! `request.content_security_policy` (or starts a new one), runs the block on it with `instance_exec`, assigns the
//! modified copy back, and clears `request.content_security_policy = nil` when `enabled` is `false`. Direct 0-param
//! lambda directive sources (`-> { @story ? "https:" : "" }`) are hoisted into `content_security_policy_source(index)`
//! and replaced with `ActionDispatch::ContentSecurityPolicy.dynamic_source(index)` so they execute in the controller
//! when the middleware/header writer builds the header. Any declaration this pass cannot safely lower stays as an
//! `Unknown` controller body item and is reported honestly by `report_unrecognized_controller_macros`.

use crate::det::{HashMap, HashSet};
use crate::dialect::{Action, Controller, ControllerBodyItem, Filter, FilterKind, LibraryClass, RenderTarget};
use crate::effect::EffectSet;
use crate::expr::{
    Arm, Expr, ExprNode, InterpPart, LValue, Literal, OpAssignOp, Pattern,
};
use crate::ident::{Symbol, VarId};
use crate::span::Span;
use crate::ty::{Row, Ty};

use super::controller::{FilterGuards, restructure_next_in_block};

const TEMP_CSP: &str = "__rh_csp";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CspSupport {
    True,
    False,
    Unknown,
}

fn compute_csp_support(app: &crate::App) -> Vec<CspSupport> {
    let controllers: HashMap<&str, &Controller> = app
        .controllers
        .iter()
        .map(|c| (c.name.0.as_str().trim_start_matches("::"), c))
        .collect();
    let mut libraries: HashMap<&str, Vec<&LibraryClass>> = HashMap::default();
    for lc in &app.library_classes {
        libraries
            .entry(lc.name.0.as_str().trim_start_matches("::"))
            .or_default()
            .push(lc);
    }

    let modules_include_csp = |initial: Vec<String>| -> bool {
        let mut seen: HashSet<String> = HashSet::default();
        let mut work = initial;
        while let Some(name) = work.pop() {
            let norm = name.trim_start_matches("::");
            if norm == "ActionController::ContentSecurityPolicy" {
                return true;
            }
            if !seen.insert(norm.to_string()) {
                continue;
            }
            if let Some(parts) = libraries.get(norm) {
                for lc in parts {
                    for inc in lc.include_entries() {
                        work.push(inc.module.0.as_str().to_string());
                    }
                }
            }
        }
        false
    };

    let controller_direct_includes = |c: &Controller| -> Vec<String> {
        let mut out = Vec::new();
        for item in &c.body {
            let ControllerBodyItem::Unknown { expr, .. } = item else { continue };
            let ExprNode::Send { recv: None, method, args, .. } = &*expr.node else { continue };
            if method.as_str() != "include" {
                continue;
            }
            for arg in args {
                if let ExprNode::Const { path } = &*arg.node {
                    out.push(crate::analyze::mixin_path_id(path).0.as_str().to_string());
                }
            }
        }
        out
    };

    app.controllers
        .iter()
        .map(|controller| {
            let mut cur: Option<&str> = Some(controller.name.0.as_str().trim_start_matches("::"));
            let mut seen: HashSet<&str> = HashSet::default();
            while let Some(name) = cur {
                if !seen.insert(name) {
                    return CspSupport::Unknown;
                }
                match name {
                    "ActionController::Base" | "Rails::ApplicationController" => {
                        return CspSupport::True;
                    }
                    "ActionController::API" | "ActionController::Metal" => {
                        return CspSupport::False;
                    }
                    _ => {}
                }
                let ctrl = controllers.get(name).copied();
                let parts = libraries.get(name);
                if ctrl.is_none() && parts.is_none() {
                    return CspSupport::Unknown;
                }
                let mut direct_includes = Vec::new();
                if let Some(c) = ctrl {
                    direct_includes.extend(controller_direct_includes(c));
                }
                if let Some(parts) = parts {
                    for lc in parts {
                        for inc in lc.include_entries() {
                            direct_includes.push(inc.module.0.as_str().to_string());
                        }
                    }
                }
                if modules_include_csp(direct_includes) {
                    return CspSupport::True;
                }
                cur = ctrl
                    .and_then(|c| c.parent.as_ref().map(|p| p.0.as_str().trim_start_matches("::")))
                    .or_else(|| {
                        parts.and_then(|ps| {
                            ps.iter().find_map(|lc| {
                                lc.parent.as_ref().map(|p| p.0.as_str().trim_start_matches("::"))
                            })
                        })
                    });
            }
            CspSupport::Unknown
        })
        .collect()
}

/// Matches `content_security_policy(...) if respond_to?(:content_security_policy)`
/// (modifier or block form, with no `else`/`elsif`).
fn extract_guarded_csp_call(expr: &Expr) -> Option<&Expr> {
    let ExprNode::If { cond, then_branch, else_branch } = &*expr.node else {
        return None;
    };
    let no_else = match &*else_branch.node {
        ExprNode::Lit { value: Literal::Nil } => else_branch.span.is_synthetic(),
        ExprNode::Seq { exprs } => exprs.is_empty() && else_branch.span.is_synthetic(),
        _ => false,
    };
    if !no_else {
        return None;
    }
    let ExprNode::Send { recv, method, args, block: None, .. } = &*cond.node else {
        return None;
    };
    if method.as_str() != "respond_to?" {
        return None;
    }
    if recv.as_ref().is_some_and(|r| !matches!(&*r.node, ExprNode::SelfRef)) {
        return None;
    }
    let [arg] = args.as_slice() else { return None };
    let ExprNode::Lit { value: Literal::Sym { value } } = &*arg.node else {
        return None;
    };
    if value.as_str() != "content_security_policy" {
        return None;
    }
    let inner = match &*then_branch.node {
        ExprNode::Seq { exprs } if exprs.len() == 1 => &exprs[0],
        _ => then_branch,
    };
    match &*inner.node {
        ExprNode::Send { recv: None, method, .. } if method.as_str() == "content_security_policy" => {
            Some(inner)
        }
        _ => None,
    }
}

pub(super) fn expand(app: &mut crate::App) {
    let supports = compute_csp_support(app);
    let mut next_source = 0usize;
    let mut next_method = 0usize;
    let mut any = false;
    for (controller, support) in app.controllers.iter_mut().zip(supports) {
        any |= expand_controller(controller, support, &mut next_source, &mut next_method);
    }
    // Rails' middleware writes the header on every response of a request with a policy. Every controller is marked,
    // not only those a block names: the header write is a no-op where the request has none.
    let app_policy = app
        .rails_application
        .as_ref()
        .is_some_and(|lc| lc.methods().any(|m| m.name.as_str() == "content_security_policy"));
    if any || app_policy {
        for controller in &mut app.controllers {
            controller.csp_header = true;
        }
    }
}

struct ParsedCsp {
    at: usize,
    span: Span,
    method: String,
    enabled: bool,
    only: Vec<Symbol>,
    except: Vec<Symbol>,
    only_present: bool,
    guards: FilterGuards,
    body: Option<Expr>,
}

/// Whether the controller declares any expanded `content_security_policy`.
fn expand_controller(
    controller: &mut Controller,
    csp_support: CspSupport,
    next_source: &mut usize,
    next_method: &mut usize,
) -> bool {
    let mut blocks: Vec<ParsedCsp> = Vec::new();
    let mut removals: Vec<usize> = Vec::new();
    let mut arms: Vec<(usize, Expr)> = Vec::new();
    for (at, item) in controller.body.iter().enumerate() {
        let ControllerBodyItem::Unknown { expr, .. } = item else { continue };
        let target_expr = if let Some(inner) = extract_guarded_csp_call(expr) {
            match csp_support {
                CspSupport::True => inner,
                CspSupport::False => {
                    removals.push(at);
                    continue;
                }
                CspSupport::Unknown => continue,
            }
        } else {
            expr
        };
        let mut local_arms = Vec::new();
        let mut source_index = *next_source;
        let Some(mut parsed) = read(target_expr, &mut source_index, &mut local_arms) else { continue };
        *next_source = source_index;
        arms.extend(local_arms);
        parsed.at = at;
        parsed.method = format!("content_security_policy_{}", *next_method);
        *next_method += 1;
        blocks.push(parsed);
    }

    let had_blocks = !blocks.is_empty();
    let mut synthesized_actions: Vec<Action> = if had_blocks {
        Vec::with_capacity(blocks.len() + usize::from(!arms.is_empty()))
    } else {
        Vec::new()
    };
    let first_span = blocks.first().map(|b| b.span);

    for block in blocks {
        let filter = build_filter(&block);
        let mut method_body = build_csp_method_body(&block);
        method_body.inherit_span(block.span);
        synthesized_actions.push(private_action(block.method, Row::closed(), method_body));
        if let ControllerBodyItem::Unknown { leading_comments, leading_blank_line, .. } =
            &mut controller.body[block.at]
        {
            let item = ControllerBodyItem::Filter {
                filter,
                leading_comments: std::mem::take(leading_comments),
                leading_blank_line: *leading_blank_line,
            };
            controller.body[block.at] = item;
        }
    }

    for at in removals.into_iter().rev() {
        controller.body.remove(at);
    }

    if !had_blocks {
        return false;
    }

    if let Some(first_span) = first_span
        && !arms.is_empty()
    {
        let mut source_body = build_source_dispatch_body(arms);
        source_body.inherit_span(first_span);
        let mut params = Row::closed();
        params.fields.insert(Symbol::from("index"), Ty::Untyped);
        synthesized_actions.push(private_action(
            "content_security_policy_source".to_string(),
            params,
            source_body,
        ));
    }

    if !controller
        .body
        .iter()
        .any(|item| matches!(item, ControllerBodyItem::PrivateMarker { .. }))
    {
        controller.body.push(ControllerBodyItem::PrivateMarker {
            leading_comments: Vec::new(),
            leading_blank_line: true,
        });
    }
    for action in synthesized_actions {
        controller.body.push(ControllerBodyItem::Action {
            action,
            leading_comments: Vec::new(),
            leading_blank_line: true,
        });
    }
    true
}

fn read(expr: &Expr, next: &mut usize, arms: &mut Vec<(usize, Expr)>) -> Option<ParsedCsp> {
    let ExprNode::Send { recv: None, method, args, block, .. } = &*expr.node else {
        return None;
    };
    if method.as_str() != "content_security_policy" {
        return None;
    }

    let (enabled, options_expr) = match args.as_slice() {
        [] => (true, None),
        [arg] => match &*arg.node {
            ExprNode::Lit { value: Literal::Bool { value } } => (*value, None),
            ExprNode::Hash { .. } => (true, Some(arg)),
            _ => return None,
        },
        [first, second] => {
            let ExprNode::Lit { value: Literal::Bool { value } } = &*first.node else {
                return None;
            };
            if !matches!(&*second.node, ExprNode::Hash { .. }) {
                return None;
            }
            (*value, Some(second))
        }
        _ => return None,
    };

    let mut only = Vec::new();
    let mut except = Vec::new();
    let mut only_present = false;
    let mut guards = FilterGuards::default();

    if let Some(options) = options_expr {
        let ExprNode::Hash { entries, .. } = &*options.node else { return None };
        for (k, v) in entries {
            let ExprNode::Lit { value: Literal::Sym { value: key } } = &*k.node else {
                return None;
            };
            match key.as_str() {
                "only" => {
                    only = symbols(v)?;
                    only_present = true;
                }
                "except" => {
                    except = symbols(v)?;
                }
                "if" | "unless" => {
                    guards.read(key.as_str(), v, false).ok()?;
                }
                _ => return None,
            }
        }
    }

    let Some(block) = block else {
        return Some(ParsedCsp {
            at: 0,
            span: expr.span,
            method: String::new(),
            enabled,
            only,
            except,
            only_present,
            guards,
            body: None,
        });
    };

    let ExprNode::Lambda {
        params,
        rest_param: None,
        block_param: None,
        extra_params,
        block_locals,
        body,
        ..
    } = &*block.node
    else {
        return None;
    };
    if !extra_params.is_empty() || !block_locals.is_empty() || params.len() > 1 {
        return None;
    }
    let param = params.first().cloned();

    if has_uncontained_return_break_or_redo(body) {
        return None;
    }
    let mut rewritten = restructure_next_in_block(body)?;
    if csp_body_shadows(&rewritten, param.as_ref()) {
        return None;
    }

    let mut initial_bound = HashSet::default();
    if let Some(p) = &param {
        initial_bound.insert(p.clone());
    }
    if !check_free_vars(&rewritten, &mut initial_bound) {
        return None;
    }

    if !hoist_directive_lambdas(&mut rewritten, param.as_ref(), next, arms) {
        return None;
    }
    if contains_unhoisted_proc(&rewritten) {
        return None;
    }

    if let Some(p) = &param {
        rewrite_var(&mut rewritten, p, &Symbol::from(TEMP_CSP));
    }

    Some(ParsedCsp {
        at: 0,
        span: expr.span,
        method: String::new(),
        enabled,
        only,
        except,
        only_present,
        guards,
        body: Some(rewritten),
    })
}

fn symbols(v: &Expr) -> Option<Vec<Symbol>> {
    match &*v.node {
        ExprNode::Lit { value: Literal::Sym { value } } => Some(vec![value.clone()]),
        ExprNode::Lit { value: Literal::Str { value } } => Some(vec![Symbol::from(value.as_str())]),
        ExprNode::Array { elements, .. } => elements
            .iter()
            .map(|e| match &*e.node {
                ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
                ExprNode::Lit { value: Literal::Str { value } } => {
                    Some(Symbol::from(value.as_str()))
                }
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn is_hoistable_csp_directive(method: &str) -> bool {
    super::app::CSP_DIRECTIVES.contains(&method)
        && !matches!(method, "block_all_mixed_content" | "upgrade_insecure_requests")
}

/// Replace direct 0-param directive lambda arguments (`-> { ... }` or `lambda { ... }`)
/// on `<param>.<directive>(...)` with `ActionDispatch::ContentSecurityPolicy.dynamic_source(index)`,
/// recording each lambda body into `arms`. Returns `false` if a directive lambda captures
/// locals or contains escaping `break`/`next`/`redo`.
fn hoist_directive_lambdas(
    expr: &mut Expr,
    param: Option<&Symbol>,
    next: &mut usize,
    arms: &mut Vec<(usize, Expr)>,
) -> bool {
    let is_target_directive = matches!(
        &*expr.node,
        ExprNode::Send { recv: Some(r), method, block: None, .. }
            if param.is_some_and(|p| matches!(&*r.node, ExprNode::Var { name, .. } if name == p))
                && is_hoistable_csp_directive(method.as_str())
    );
    if is_target_directive {
        let ExprNode::Send { args, .. } = &mut *expr.node else { unreachable!() };
        for arg in args.iter_mut() {
            if let Some(lambda_body) = extract_zero_param_lambda_body(arg) {
                if has_escaping_break_next_or_redo(lambda_body)
                    || !check_free_vars(lambda_body, &mut HashSet::default())
                    || contains_unhoisted_proc(lambda_body)
                {
                    return false;
                }
                let index = *next;
                *next += 1;
                arms.push((index, lambda_body.clone()));
                *arg = dynamic_source_call(arg.span, index);
            } else if !hoist_directive_lambdas(arg, param, next, arms) {
                return false;
            }
        }
        return true;
    }

    let mut ok = true;
    expr.node.for_each_child_mut(&mut |child| {
        if ok && !hoist_directive_lambdas(child, param, next, arms) {
            ok = false;
        }
    });
    ok
}

fn extract_zero_param_lambda_body(arg: &Expr) -> Option<&Expr> {
    let lambda = match &*arg.node {
        ExprNode::Lambda { .. } => arg,
        ExprNode::Send { recv: None, method, args, block: Some(b), .. }
            if method.as_str() == "lambda" && args.is_empty() =>
        {
            b
        }
        _ => return None,
    };
    let ExprNode::Lambda {
        params,
        rest_param: None,
        block_param: None,
        extra_params,
        block_locals,
        body,
        ..
    } = &*lambda.node
    else {
        return None;
    };
    (params.is_empty() && extra_params.is_empty() && block_locals.is_empty()).then_some(body)
}

fn is_proc_constructor_send(recv: &Option<Expr>, method: &Symbol, block: &Option<Expr>) -> bool {
    if block.is_none() {
        return false;
    }
    match (recv, method.as_str()) {
        (None, "proc" | "lambda") => true,
        (Some(r), "proc" | "lambda") => is_const_named(r, "Kernel"),
        (Some(r), "new") => is_const_named(r, "Proc"),
        _ => false,
    }
}

fn is_const_named(expr: &Expr, target: &str) -> bool {
    matches!(
        &*expr.node,
        ExprNode::Const { path }
            if (path.len() == 1 && path[0].as_str() == target)
                || (path.len() == 2 && path[0].as_str().is_empty() && path[1].as_str() == target)
    )
}

/// True if `expr` contains any standalone `Lambda` (outside a `Send`'s `block` slot)
/// or any `proc { ... }` / `lambda { ... }` / `Proc.new { ... }` call. Normal iterator
/// blocks such as `urls.map { |u| u }` are permitted.
fn contains_unhoisted_proc(expr: &Expr) -> bool {
    match &*expr.node {
        ExprNode::Lambda { .. } => true,
        ExprNode::Send { recv, method, args, block, .. } => {
            if is_proc_constructor_send(recv, method, block) {
                return true;
            }
            if recv.as_ref().is_some_and(contains_unhoisted_proc)
                || args.iter().any(contains_unhoisted_proc)
            {
                return true;
            }
            if let Some(b) = block {
                if let ExprNode::Lambda { extra_params, body, .. } = &*b.node {
                    if extra_params
                        .iter()
                        .any(|p| p.default.as_ref().is_some_and(contains_unhoisted_proc))
                        || contains_unhoisted_proc(body)
                    {
                        return true;
                    }
                } else if contains_unhoisted_proc(b) {
                    return true;
                }
            }
            false
        }
        ExprNode::Defined { operand } => contains_unhoisted_proc(operand),
        _ => {
            let mut found = false;
            expr.node.for_each_child(&mut |c| {
                if !found && contains_unhoisted_proc(c) {
                    found = true;
                }
            });
            found
        }
    }
}

fn has_uncontained_return_break_or_redo(body: &Expr) -> bool {
    fn returns(e: &Expr) -> bool {
        if matches!(&*e.node, ExprNode::Return { .. }) {
            return true;
        }
        let is_non_lambda_call_block = |c: &Expr| match &*e.node {
            ExprNode::Send { block: Some(b), method, .. } => {
                std::ptr::eq(b, c) && method.as_str() != "lambda"
            }
            _ => false,
        };
        let mut found = false;
        e.node.for_each_child(&mut |c| {
            if found {
                return;
            }
            match &*c.node {
                ExprNode::Lambda { extra_params, body, .. } if is_non_lambda_call_block(c) => {
                    found = extra_params
                        .iter()
                        .any(|p| p.default.as_ref().is_some_and(returns))
                        || returns(body);
                }
                ExprNode::Lambda { .. } => {}
                _ => found = returns(c),
            }
        });
        found
    }

    fn breaks_or_redos(e: &Expr) -> bool {
        if matches!(&*e.node, ExprNode::Break { .. } | ExprNode::Redo) {
            return true;
        }
        if matches!(&*e.node, ExprNode::Lambda { .. } | ExprNode::While { .. }) {
            return false;
        }
        let mut found = false;
        e.node.for_each_child(&mut |c| {
            if !found && breaks_or_redos(c) {
                found = true;
            }
        });
        found
    }

    returns(body) || breaks_or_redos(body)
}

fn has_escaping_break_next_or_redo(expr: &Expr) -> bool {
    match &*expr.node {
        ExprNode::Break { .. } | ExprNode::Next { .. } | ExprNode::Redo => true,
        ExprNode::Lambda { .. } | ExprNode::While { .. } => false,
        _ => {
            let mut found = false;
            expr.node.for_each_child(&mut |c| {
                if !found && has_escaping_break_next_or_redo(c) {
                    found = true;
                }
            });
            found
        }
    }
}

/// Refuse any binding or write to `param` (when present), `"request"`, or `"__rh_csp"`
/// in any IR binding position, as well as any read of `"__rh_csp"`.
fn csp_body_shadows(expr: &Expr, param: Option<&Symbol>) -> bool {
    let forbidden = |name: &Symbol| -> bool {
        name.as_str() == "request"
            || name.as_str() == TEMP_CSP
            || param.is_some_and(|p| p == name)
    };
    fn case_pattern_binds_forbidden(
        pat: &Pattern,
        forbidden: &impl Fn(&Symbol) -> bool,
    ) -> bool {
        match pat {
            Pattern::Wildcard | Pattern::Lit { .. } | Pattern::Expr { .. } => false,
            Pattern::Bind { name } => forbidden(name),
            Pattern::Array { elems, rest } => {
                rest.as_ref().is_some_and(forbidden)
                    || elems.iter().any(|e| case_pattern_binds_forbidden(e, forbidden))
            }
            Pattern::Record { fields, .. } => {
                fields.iter().any(|(_, p)| case_pattern_binds_forbidden(p, forbidden))
            }
        }
    }
    fn walk(expr: &Expr, forbidden: &impl Fn(&Symbol) -> bool) -> bool {
        match &*expr.node {
            ExprNode::Var { name, .. } if name.as_str() == TEMP_CSP => return true,
            ExprNode::Assign { target: LValue::Var { name, .. }, .. }
            | ExprNode::OpAssign { target: LValue::Var { name, .. }, .. }
                if forbidden(name) =>
            {
                return true;
            }
            ExprNode::MultiAssign { targets, .. }
                if targets
                    .iter()
                    .any(|t| matches!(t, LValue::Var { name, .. } if forbidden(name))) =>
            {
                return true;
            }
            ExprNode::Lambda {
                params,
                rest_param,
                extra_params,
                block_param,
                block_locals,
                ..
            } => {
                if params.iter().any(forbidden)
                    || rest_param.as_ref().is_some_and(forbidden)
                    || extra_params.iter().any(|p| forbidden(&p.name))
                    || block_param.as_ref().is_some_and(forbidden)
                    || block_locals.iter().any(forbidden)
                {
                    return true;
                }
            }
            ExprNode::BeginRescue { rescues, .. } => {
                if rescues.iter().any(|r| r.binding.as_ref().is_some_and(forbidden)) {
                    return true;
                }
            }
            ExprNode::Let { name, .. } if forbidden(name) => return true,
            ExprNode::Case { arms, .. } => {
                if arms.iter().any(|a| case_pattern_binds_forbidden(&a.pattern, forbidden)) {
                    return true;
                }
            }
            ExprNode::CaseMatch { arms, .. } => {
                let mut names = Vec::new();
                for arm in arms {
                    names.clear();
                    arm.pattern.bound_names(&mut names);
                    if names.iter().any(forbidden) {
                        return true;
                    }
                }
            }
            ExprNode::MatchPredicate { pattern, .. } | ExprNode::MatchRequired { pattern, .. } => {
                let mut names = Vec::new();
                pattern.bound_names(&mut names);
                if names.iter().any(forbidden) {
                    return true;
                }
            }
            ExprNode::Defined { operand } => {
                if walk(operand, forbidden) {
                    return true;
                }
            }
            _ => {}
        }
        let mut found = false;
        expr.node.for_each_child(&mut |c| {
            if !found && walk(c, forbidden) {
                found = true;
            }
        });
        found
    }
    walk(expr, &forbidden)
}

/// Evaluation-order free-variable check covering every `ExprNode` variant.
/// Returns `true` iff every `ExprNode::Var` read (and `OpAssign` target local) is
/// guaranteed to be in `bound` before it is evaluated. Threads definitely-bound
/// assignments forward in Ruby evaluation order so patterns like
/// `if sources = policy.directives["script-src"]` pass cleanly while class-body
/// local captures are refused.
pub(super) fn check_free_vars(expr: &Expr, bound: &mut HashSet<Symbol>) -> bool {
    fn check_lvalue_subexprs(lv: &LValue, bound: &mut HashSet<Symbol>) -> bool {
        match lv {
            LValue::Var { .. } | LValue::Ivar { .. } | LValue::Const { .. } => true,
            LValue::Attr { recv, .. } => check_free_vars(recv, bound),
            LValue::Index { recv, index } => {
                check_free_vars(recv, bound) && check_free_vars(index, bound)
            }
        }
    }

    fn check_case_pattern(pat: &Pattern, bound: &mut HashSet<Symbol>) -> bool {
        match pat {
            Pattern::Wildcard | Pattern::Lit { .. } => true,
            Pattern::Bind { name } => {
                bound.insert(name.clone());
                true
            }
            Pattern::Array { elems, rest } => {
                for e in elems {
                    if !check_case_pattern(e, bound) {
                        return false;
                    }
                }
                if let Some(r) = rest {
                    bound.insert(r.clone());
                }
                true
            }
            Pattern::Record { fields, .. } => {
                fields.iter().all(|(_, p)| check_case_pattern(p, bound))
            }
            Pattern::Expr { expr } => check_free_vars(expr, bound),
        }
    }

    fn is_non_local_var(name: &Symbol) -> bool {
        // Ingest encodes globals (`$rollout`, `$1`, `$~`, `$&`) and class
        // variables (`@@flag`) as `ExprNode::Var` with their sigil intact.
        // None of these can be a Ruby local variable, so they are never
        // captured outer locals.
        let s = name.as_str();
        s.starts_with('$') || s.starts_with("@@")
    }

    fn intersect(a: &HashSet<Symbol>, b: &HashSet<Symbol>) -> HashSet<Symbol> {
        a.iter().filter(|k| b.contains(*k)).cloned().collect()
    }

    match &*expr.node {
        ExprNode::Lit { .. }
        | ExprNode::Ivar { .. }
        | ExprNode::Const { .. }
        | ExprNode::SelfRef
        | ExprNode::Retry
        | ExprNode::Redo
        | ExprNode::ForwardArgs
        | ExprNode::ForwardKeywords => true,
        ExprNode::Var { name, .. } => is_non_local_var(name) || bound.contains(name),
        ExprNode::Seq { exprs } => exprs.iter().all(|e| check_free_vars(e, bound)),
        ExprNode::Assign { target, value } => {
            if !check_lvalue_subexprs(target, bound) || !check_free_vars(value, bound) {
                return false;
            }
            if let LValue::Var { name, .. } = target {
                bound.insert(name.clone());
            }
            true
        }
        ExprNode::OpAssign { target, op, value } => {
            if let LValue::Var { name, .. } = target
                && !is_non_local_var(name)
                && !bound.contains(name)
            {
                return false;
            }
            if !check_lvalue_subexprs(target, bound) {
                return false;
            }
            match op {
                OpAssignOp::OrOr | OpAssignOp::AndAnd => {
                    let mut vb = bound.clone();
                    check_free_vars(value, &mut vb)
                }
                _ => check_free_vars(value, bound),
            }
        }
        ExprNode::MultiAssign { targets, value } => {
            for t in targets {
                if !check_lvalue_subexprs(t, bound) {
                    return false;
                }
            }
            if !check_free_vars(value, bound) {
                return false;
            }
            for t in targets {
                if let LValue::Var { name, .. } = t {
                    bound.insert(name.clone());
                }
            }
            true
        }
        ExprNode::If { cond, then_branch, else_branch } => {
            if !check_free_vars(cond, bound) {
                return false;
            }
            let mut tb = bound.clone();
            let mut eb = bound.clone();
            if !check_free_vars(then_branch, &mut tb) || !check_free_vars(else_branch, &mut eb) {
                return false;
            }
            *bound = intersect(&tb, &eb);
            true
        }
        ExprNode::BoolOp { left, right, .. } => {
            if !check_free_vars(left, bound) {
                return false;
            }
            let mut rb = bound.clone();
            check_free_vars(right, &mut rb)
        }
        ExprNode::Case { scrutinee, arms } => {
            if !check_free_vars(scrutinee, bound) {
                return false;
            }
            let mut has_else = false;
            let mut post_sets: Vec<HashSet<Symbol>> = Vec::with_capacity(arms.len());
            for arm in arms {
                if arm.guard.is_none() && matches!(arm.pattern, Pattern::Wildcard) {
                    has_else = true;
                }
                let mut ab = bound.clone();
                if !check_case_pattern(&arm.pattern, &mut ab) {
                    return false;
                }
                if let Some(g) = &arm.guard
                    && !check_free_vars(g, &mut ab)
                {
                    return false;
                }
                if !check_free_vars(&arm.body, &mut ab) {
                    return false;
                }
                post_sets.push(ab);
            }
            if has_else
                && let Some(first) = post_sets.first()
            {
                let mut merged = first.clone();
                for s in &post_sets[1..] {
                    merged = intersect(&merged, s);
                }
                *bound = merged;
            }
            true
        }
        ExprNode::CaseMatch { scrutinee, arms, else_body } => {
            if !check_free_vars(scrutinee, bound) {
                return false;
            }
            let mut post_sets: Vec<HashSet<Symbol>> =
                Vec::with_capacity(arms.len() + usize::from(else_body.is_some()));
            for arm in arms {
                let mut ab = bound.clone();
                let mut pat_ok = true;
                arm.pattern.for_each_expr(&mut |e| {
                    if pat_ok && !check_free_vars(e, &mut ab) {
                        pat_ok = false;
                    }
                });
                if !pat_ok {
                    return false;
                }
                let mut names = Vec::new();
                arm.pattern.bound_names(&mut names);
                for n in names {
                    ab.insert(n);
                }
                if let Some((_, g)) = &arm.guard
                    && !check_free_vars(g, &mut ab)
                {
                    return false;
                }
                if !check_free_vars(&arm.body, &mut ab) {
                    return false;
                }
                post_sets.push(ab);
            }
            if let Some(eb) = else_body {
                let mut ebound = bound.clone();
                if !check_free_vars(eb, &mut ebound) {
                    return false;
                }
                post_sets.push(ebound);
            }
            if let Some(first) = post_sets.first() {
                let mut merged = first.clone();
                for s in &post_sets[1..] {
                    merged = intersect(&merged, s);
                }
                *bound = merged;
            }
            true
        }
        ExprNode::MatchPredicate { value, pattern } => {
            if !check_free_vars(value, bound) {
                return false;
            }
            let mut pb = bound.clone();
            let mut pat_ok = true;
            pattern.for_each_expr(&mut |e| {
                if pat_ok && !check_free_vars(e, &mut pb) {
                    pat_ok = false;
                }
            });
            pat_ok
        }
        ExprNode::MatchRequired { value, pattern } => {
            if !check_free_vars(value, bound) {
                return false;
            }
            let mut pat_ok = true;
            pattern.for_each_expr(&mut |e| {
                if pat_ok && !check_free_vars(e, bound) {
                    pat_ok = false;
                }
            });
            if !pat_ok {
                return false;
            }
            let mut names = Vec::new();
            pattern.bound_names(&mut names);
            for n in names {
                bound.insert(n);
            }
            true
        }
        ExprNode::While { cond, body, .. } => {
            if !check_free_vars(cond, bound) {
                return false;
            }
            let mut wb = bound.clone();
            check_free_vars(body, &mut wb)
        }
        ExprNode::RescueModifier { expr, fallback } => {
            let mut eb = bound.clone();
            let mut fb = bound.clone();
            if !check_free_vars(expr, &mut eb) || !check_free_vars(fallback, &mut fb) {
                return false;
            }
            *bound = intersect(&eb, &fb);
            true
        }
        ExprNode::BeginRescue { body, rescues, else_branch, ensure, .. } => {
            let pre = bound.clone();
            let mut bb = pre.clone();
            if !check_free_vars(body, &mut bb) {
                return false;
            }
            if let Some(el) = else_branch
                && !check_free_vars(el, &mut bb)
            {
                return false;
            }
            let mut post_sets = vec![bb];
            for clause in rescues {
                let mut rb = pre.clone();
                for c in &clause.classes {
                    if !check_free_vars(c, &mut rb) {
                        return false;
                    }
                }
                if let Some(binding) = &clause.binding {
                    rb.insert(binding.clone());
                }
                if !check_free_vars(&clause.body, &mut rb) {
                    return false;
                }
                post_sets.push(rb);
            }
            if let Some(ens) = ensure {
                let mut eb = pre.clone();
                if !check_free_vars(ens, &mut eb) {
                    return false;
                }
            }
            let mut merged = post_sets[0].clone();
            for s in &post_sets[1..] {
                merged = intersect(&merged, s);
            }
            *bound = merged;
            true
        }
        ExprNode::Let { name, value, body, .. } => {
            if !check_free_vars(value, bound) {
                return false;
            }
            let mut lb = bound.clone();
            lb.insert(name.clone());
            check_free_vars(body, &mut lb)
        }
        ExprNode::Lambda {
            params,
            rest_param,
            extra_params,
            block_param,
            block_locals,
            body,
            ..
        } => {
            let mut lb = bound.clone();
            for p in params {
                lb.insert(p.clone());
            }
            for p in extra_params {
                if let Some(d) = &p.default
                    && !check_free_vars(d, &mut lb)
                {
                    return false;
                }
                lb.insert(p.name.clone());
            }
            if let Some(r) = rest_param {
                lb.insert(r.clone());
            }
            if let Some(bp) = block_param {
                lb.insert(bp.clone());
            }
            for bl in block_locals {
                lb.insert(bl.clone());
            }
            // Ruby's numbered block parameters (`_1`..`_9`) are kept out of
            // `Lambda.params` (since `|_1|` is invalid Ruby syntax) and are
            // implicitly bound inside any nested block with no declared
            // parameters or block-locals.
            if params.is_empty()
                && rest_param.is_none()
                && extra_params.is_empty()
                && block_param.is_none()
                && block_locals.is_empty()
            {
                for n in ["_1", "_2", "_3", "_4", "_5", "_6", "_7", "_8", "_9"] {
                    lb.insert(Symbol::from(n));
                }
            }
            check_free_vars(body, &mut lb)
        }
        ExprNode::Defined { operand } => {
            let mut db = bound.clone();
            check_free_vars(operand, &mut db)
        }
        ExprNode::Send { recv, args, block, .. } => {
            if let Some(r) = recv
                && !check_free_vars(r, bound)
            {
                return false;
            }
            for a in args {
                if !check_free_vars(a, bound) {
                    return false;
                }
            }
            if let Some(b) = block
                && !check_free_vars(b, bound)
            {
                return false;
            }
            true
        }
        ExprNode::Apply { fun, args, block } => {
            if !check_free_vars(fun, bound) {
                return false;
            }
            for a in args {
                if !check_free_vars(a, bound) {
                    return false;
                }
            }
            if let Some(b) = block
                && !check_free_vars(b, bound)
            {
                return false;
            }
            true
        }
        ExprNode::MethodRef { recv, .. } => {
            recv.as_ref().is_none_or(|r| check_free_vars(r, bound))
        }
        ExprNode::Hash { entries, .. } | ExprNode::ForwardKeywordsWithPairs { entries } => {
            entries
                .iter()
                .all(|(k, v)| check_free_vars(k, bound) && check_free_vars(v, bound))
        }
        ExprNode::Array { elements, .. } => elements.iter().all(|e| check_free_vars(e, bound)),
        ExprNode::Yield { args } => args.iter().all(|a| check_free_vars(a, bound)),
        ExprNode::StringInterp { parts } => parts.iter().all(|part| match part {
            InterpPart::Text { .. } => true,
            InterpPart::Expr { expr } => check_free_vars(expr, bound),
        }),
        ExprNode::Super { args, block } => {
            if let Some(args) = args {
                for a in args {
                    if !check_free_vars(a, bound) {
                        return false;
                    }
                }
            }
            if let Some(b) = block
                && !check_free_vars(b, bound)
            {
                return false;
            }
            true
        }
        ExprNode::Raise { value }
        | ExprNode::Return { value }
        | ExprNode::Splat { value }
        | ExprNode::KeywordSplat { value }
        | ExprNode::Cast { value, .. } => check_free_vars(value, bound),
        ExprNode::Next { value } | ExprNode::Break { value } => {
            value.as_ref().is_none_or(|v| check_free_vars(v, bound))
        }
        ExprNode::Range { begin, end, .. } => {
            begin.as_ref().is_none_or(|b| check_free_vars(b, bound))
                && end.as_ref().is_none_or(|e| check_free_vars(e, bound))
        }
    }
}

fn rewrite_var(expr: &mut Expr, from: &Symbol, to: &Symbol) {
    match &mut *expr.node {
        ExprNode::Var { name, .. } if name == from => {
            *name = to.clone();
            return;
        }
        ExprNode::Defined { operand } => {
            rewrite_var(operand, from, to);
            return;
        }
        _ => {}
    }
    expr.node.for_each_child_mut(&mut |c| rewrite_var(c, from, to));
}

fn build_csp_method_body(parsed: &ParsedCsp) -> Expr {
    let Some(body) = &parsed.body else {
        return if parsed.enabled {
            syn(ExprNode::Lit { value: Literal::Nil })
        } else {
            syn(ExprNode::Seq {
                exprs: vec![
                    assign_request_csp(syn(ExprNode::Lit { value: Literal::Nil })),
                    syn(ExprNode::Lit { value: Literal::Nil }),
                ],
            })
        };
    };

    let mut stmts = Vec::with_capacity(6);
    // __rh_csp = request.content_security_policy
    stmts.push(syn(ExprNode::Assign {
        target: LValue::Var { id: VarId(0), name: Symbol::from(TEMP_CSP) },
        value: syn(ExprNode::Send {
            recv: Some(request_send()),
            method: Symbol::from("content_security_policy"),
            args: Vec::new(),
            block: None,
            parenthesized: false,
        }),
    }));
    // __rh_csp = __rh_csp.nil? ? ActionDispatch::ContentSecurityPolicy.new : __rh_csp.dup
    stmts.push(syn(ExprNode::Assign {
        target: LValue::Var { id: VarId(0), name: Symbol::from(TEMP_CSP) },
        value: syn(ExprNode::If {
            cond: syn(ExprNode::Send {
                recv: Some(var_ref(TEMP_CSP)),
                method: Symbol::from("nil?"),
                args: Vec::new(),
                block: None,
                parenthesized: false,
            }),
            then_branch: syn(ExprNode::Send {
                recv: Some(csp_const()),
                method: Symbol::from("new"),
                args: Vec::new(),
                block: None,
                parenthesized: false,
            }),
            else_branch: syn(ExprNode::Send {
                recv: Some(var_ref(TEMP_CSP)),
                method: Symbol::from("dup"),
                args: Vec::new(),
                block: None,
                parenthesized: false,
            }),
        }),
    }));
    // <body>
    stmts.push(body.clone());
    // request.content_security_policy = __rh_csp
    stmts.push(assign_request_csp(var_ref(TEMP_CSP)));
    if !parsed.enabled {
        // request.content_security_policy = nil
        stmts.push(assign_request_csp(syn(ExprNode::Lit { value: Literal::Nil })));
    }
    stmts.push(syn(ExprNode::Lit { value: Literal::Nil }));
    syn(ExprNode::Seq { exprs: stmts })
}

fn build_source_dispatch_body(arms: Vec<(usize, Expr)>) -> Expr {
    let mut case_arms: Vec<Arm> = arms
        .into_iter()
        .map(|(index, body)| Arm {
            pattern: Pattern::Lit { value: Literal::Int { value: index as i64 } },
            guard: None,
            body,
        })
        .collect();
    case_arms.push(Arm {
        pattern: Pattern::Wildcard,
        guard: None,
        body: syn(ExprNode::Super { args: None, block: None }),
    });
    syn(ExprNode::Case { scrutinee: var_ref("index"), arms: case_arms })
}

fn private_action(name: String, params: Row, body: Expr) -> Action {
    Action {
        name: Symbol::from(name),
        params,
        opt_params: Vec::new(),
        kw_params: Vec::new(),
        kwrest_param: None,
        block_param: None,
        rest_param: None,
        anonymous_formal: None,
        name_span: Span::synthetic(),
        body,
        renders: RenderTarget::Inferred,
        effects: EffectSet::pure(),
    }
}

fn build_filter(parsed: &ParsedCsp) -> Filter {
    Filter {
        target_span: Span::synthetic(),
        kind: FilterKind::Before,
        target: Symbol::from(parsed.method.as_str()),
        from_concern: None,
        only: parsed.only.clone(),
        except: parsed.except.clone(),
        only_style: Default::default(),
        except_style: Default::default(),
        if_cond: parsed.guards.if_cond.clone(),
        unless_cond: parsed.guards.unless_cond.clone(),
        if_cond_expr: parsed.guards.if_cond_expr.clone(),
        unless_cond_expr: parsed.guards.unless_cond_expr.clone(),
        unread_guard: false,
        unread_options: false,
        only_present: parsed.only_present,
        block: None,
        prepend: false,
        forgery_strategy: None,
    }
}

fn syn(node: ExprNode) -> Expr {
    Expr::new(Span::synthetic(), node)
}

fn var_ref(name: &str) -> Expr {
    syn(ExprNode::Var { id: VarId(0), name: Symbol::from(name) })
}

fn request_send() -> Expr {
    syn(ExprNode::Send {
        recv: None,
        method: Symbol::from("request"),
        args: Vec::new(),
        block: None,
        parenthesized: false,
    })
}

fn assign_request_csp(value: Expr) -> Expr {
    syn(ExprNode::Assign {
        target: LValue::Attr {
            recv: request_send(),
            name: Symbol::from("content_security_policy"),
        },
        value,
    })
}

fn csp_const() -> Expr {
    syn(ExprNode::Const {
        path: vec![Symbol::from("ActionDispatch"), Symbol::from("ContentSecurityPolicy")],
    })
}

fn dynamic_source_call(span: Span, index: usize) -> Expr {
    Expr::new(
        span,
        ExprNode::Send {
            recv: Some(csp_const()),
            method: Symbol::from("dynamic_source"),
            args: vec![Expr::new(span, ExprNode::Lit { value: Literal::Int { value: index as i64 } })],
            block: None,
            parenthesized: true,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_method_body(src: &str) -> Expr {
        let wrapped = format!("class ProbeController < ApplicationController\n  def run(policy)\n{src}\n  end\nend\n");
        let (res, diags) = crate::ingest::prism::scope(|| {
            super::super::controller::ingest_controller(wrapped.as_bytes(), "<csp_unit>")
        });
        assert!(diags.is_empty(), "diags: {diags:?}");
        let ctrl = res.unwrap().unwrap();
        ctrl.body
            .into_iter()
            .find_map(|item| match item {
                ControllerBodyItem::Action { action, .. } if action.name.as_str() == "run" => {
                    Some(action.body)
                }
                _ => None,
            })
            .expect("action body")
    }

    fn parse_with_outer_local(outer: &str, inner: &str) -> Expr {
        let wrapped = format!(
            "class ProbeController < ApplicationController\n  {outer}\n  content_security_policy do |policy|\n{inner}\n  end\nend\n"
        );
        let (res, diags) = crate::ingest::prism::scope(|| {
            super::super::controller::ingest_controller(wrapped.as_bytes(), "<csp_unit>")
        });
        assert!(diags.is_empty(), "diags: {diags:?}");
        let ctrl = res.unwrap().unwrap();
        ctrl.body
            .into_iter()
            .find_map(|item| match item {
                ControllerBodyItem::Unknown { expr, .. } => match *expr.node {
                    ExprNode::Send { block: Some(blk), .. } => match *blk.node {
                        ExprNode::Lambda { body, .. } => Some(body),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            })
            .expect("csp block body")
    }

    fn bound_policy() -> HashSet<Symbol> {
        let mut s = HashSet::default();
        s.insert(Symbol::from("policy"));
        s
    }

    #[test]
    fn check_free_vars_handles_condition_assign_and_non_escaping_branches() {
        let ok = parse_method_body(
            r#"
            if sources = policy.directives["script-src"]
              policy.directives["script-src"] = sources - ["'self'"]
            end
            "#,
        );
        assert!(check_free_vars(&ok, &mut bound_policy()));

        let bool_leak = parse_with_outer_local(
            "x = 1",
            "true && (x = 2)\npolicy.default_src x",
        );
        assert!(!check_free_vars(&bool_leak, &mut bound_policy()));

        let while_leak = parse_with_outer_local(
            "x = 1",
            "while false\n  x = 2\nend\npolicy.default_src x",
        );
        assert!(!check_free_vars(&while_leak, &mut bound_policy()));

        let op_assign_outer = parse_with_outer_local("flag = true", "flag ||= false");
        assert!(!check_free_vars(&op_assign_outer, &mut bound_policy()));

        let defined_outer = parse_with_outer_local("flag = true", "defined?(flag)");
        assert!(!check_free_vars(&defined_outer, &mut bound_policy()));
    }

    #[test]
    fn check_free_vars_handles_begin_rescue_ensure_and_pattern_matching() {
        let begin_ok = parse_method_body(
            r#"
            x = "'self'"
            begin
              y = "https:"
            rescue => err
              y = err.message
            ensure
              policy.default_src x
            end
            policy.img_src y
            "#,
        );
        assert!(check_free_vars(&begin_ok, &mut bound_policy()));

        let ensure_reads_body_local = parse_with_outer_local(
            "y = 'a'",
            "begin\n  y = 'b'\nensure\n  policy.default_src y\nend",
        );
        assert!(!check_free_vars(&ensure_reads_body_local, &mut bound_policy()));

        let match_required_ok = parse_method_body(
            r#"
            ["https:"] => [host]
            policy.img_src :self, host
            "#,
        );
        assert!(check_free_vars(&match_required_ok, &mut bound_policy()));

        let match_pred_no_escape = parse_with_outer_local(
            "host = 'a'",
            "[\"https:\"] in [host]\npolicy.img_src host",
        );
        assert!(!check_free_vars(&match_pred_no_escape, &mut bound_policy()));
    }

    #[test]
    fn csp_body_shadows_catches_all_binding_forms() {
        let p = Symbol::from("policy");
        for snippet in [
            "policy = nil",
            "request = nil",
            "request ||= 1",
            "a, request = 1, 2",
            "begin; 1; rescue => request; end",
            "begin; 1; rescue => policy; end",
            "[1].each { |policy| policy }",
            "[1].each { |request: 1| request }",
            "[1] => [request]",
            "__rh_csp = 1",
        ] {
            let body = parse_method_body(snippet);
            assert!(csp_body_shadows(&body, Some(&p)), "should detect shadow in: {snippet}");
        }
        let clean = parse_method_body("policy.default_src :self\nrequest.content_security_policy");
        assert!(!csp_body_shadows(&clean, Some(&p)));
    }

    #[test]
    fn check_free_vars_allows_globals_cvars_and_nested_numbered_params_but_refuses_captures() {
        let globals_and_cvars = parse_method_body(
            r#"
            if $rollout.active?(:beta) && @@flag && ("a1" =~ /(\d+)/ && $1 == "1") && $~
              policy.img_src(*hosts.map { "https://#{_1}" })
            end
            "#,
        );
        assert!(check_free_vars(&globals_and_cvars, &mut bound_policy()));

        let guard_numbered = parse_method_body("roles.any? { _1.admin? }");
        assert!(check_free_vars(&guard_numbered, &mut HashSet::default()));

        let guard_globals = parse_method_body("$rollout.active?(:beta) && @@flag");
        assert!(check_free_vars(&guard_globals, &mut HashSet::default()));

        // Top-level `_1` outside any nested block must NOT pass (guard/CSP bodies are extracted
        // into method/if position where `_1` is unbound).
        let bare_numbered_wrapped = "class ProbeController < ApplicationController\n  content_security_policy do\n    _1.default_src :self\n  end\nend\n";
        let (bare_res, bare_diags) = crate::ingest::prism::scope(|| {
            super::super::controller::ingest_controller(bare_numbered_wrapped.as_bytes(), "<csp_unit>")
        });
        assert!(bare_diags.is_empty(), "diags: {bare_diags:?}");
        let bare_numbered = bare_res
            .unwrap()
            .unwrap()
            .body
            .into_iter()
            .find_map(|item| match item {
                ControllerBodyItem::Unknown { expr, .. } => match *expr.node {
                    ExprNode::Send { block: Some(blk), .. } => match *blk.node {
                        ExprNode::Lambda { body, .. } => Some(body),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            })
            .expect("0-param csp block body");
        assert!(!check_free_vars(&bare_numbered, &mut HashSet::default()));

        // Explicit param disables numbered params, and outer local capture inside a numbered block
        // is still refused.
        let numbered_captures_outer = parse_with_outer_local(
            "outer = 1",
            "roles.any? { _1.id == outer }",
        );
        assert!(!check_free_vars(&numbered_captures_outer, &mut HashSet::default()));
    }
}
