//! turbo-rails' helpers called bare in an `ActionView::TestCase`: `turbo_frame_tag(record) { … }`. A template's call is written
//! out as markup where it stands, so here each becomes a partial of its own and the test calls that: Spinel has no helper to
//! call, and the overlay's answers fewer forms than a template's.

use std::collections::BTreeMap;

use crate::App;
use crate::build_target::BuildTarget;
use crate::dialect::{Param, TestModule, View};
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{Symbol, VarId};
use crate::span::Span;
use crate::ty::Ty;

const DIR: &str = "test_calls";
const HELPERS: [&str; 2] = ["turbo_frame_tag", "turbo_stream_from"];

pub fn lower_for_target(app: &App, target: BuildTarget) -> Option<App> {
    let called = |tm: &TestModule| in_view_test(tm) && bodies(tm).any(contains_call);
    if !matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) || !app.test_modules.iter().any(called) {
        return None;
    }
    let mut lowered = app.clone();
    let forms = crate::lower::turbo_stream_forms::Forms::of(app, target);
    let mut modules = std::mem::take(&mut lowered.test_modules);
    let mut count = 0;
    for tm in modules.iter_mut().filter(|tm| called(tm)) {
        let own: Vec<Symbol> = tm.helpers.iter().map(|m| m.name.clone()).collect();
        let constants: Vec<Symbol> =
            tm.constants.iter().map(|(n, _)| n.clone()).chain(tm.inner_classes.iter().map(|c| c.name.0.clone())).collect();
        let mut place = |body: &mut Expr| extract(body, &own, &constants, &forms, &mut lowered, &mut count);
        tm.setup.iter_mut().for_each(&mut place);
        tm.tests.iter_mut().for_each(|t| place(&mut t.body));
        tm.helpers.iter_mut().for_each(|m| place(&mut m.body));
    }
    lowered.test_modules = modules;
    Some(lowered)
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

fn extract(
    e: &mut Expr, own: &[Symbol], constants: &[Symbol], forms: &crate::lower::turbo_stream_forms::Forms, app: &mut App, count: &mut usize,
) {
    if !is_call(e) {
        e.node.for_each_child_mut(&mut |c| extract(c, own, constants, forms, app, count));
        return;
    }
    let span = e.span;
    let mut call = e.clone();
    channel_by_name(&mut call);
    let mut given = Given { own, constants, values: BTreeMap::new(), refused: false };
    given.take(&mut call, &mut Vec::new());
    if given.refused || matches!(&*call.node, ExprNode::Send { method, .. } if own.contains(method)) {
        return;
    }
    let stem = format!("call_{count}");
    let name = Symbol::from(format!("{DIR}/_{stem}"));
    let subject = Symbol::from("subject");
    let keywords = given.values.keys().map(|name| Param::keyword(Symbol::from(name.as_str()), None));
    let mut view = View {
        name: name.clone(),
        format: Symbol::from("html"),
        locals: crate::ty::Row::default(),
        body: crate::lower::turbo_stream_forms::appended(call, span),
        strict_locals: Some(std::iter::once(Param::keyword(subject, None)).chain(keywords).collect()),
        analysis_only: false,
        broadcast_locals: Vec::new(),
        any_record: false,
        jbuilder: false,
    };
    forms.rewrite_view(&mut view);
    let types = given.values.iter().filter_map(|(name, value)| Some((Symbol::from(name.as_str()), value.ty.clone()?))).collect();
    app.partial_local_types.insert(name.clone(), types);
    app.views.push(view);
    // Left in the test where the template would not answer it either: in the app's tree it would refuse every build.
    let (written, _) = crate::emit::diagnostics::scope(|| crate::lower::lower_view_to_library_class(app.views.last().expect("just pushed"), app));
    if written.methods().any(|m| contains_call(&m.body)) {
        app.views.pop();
        app.partial_local_types.remove(&name);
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
    let module = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Views"), Symbol::from(crate::naming::camelize(DIR))] });
    e.node = Box::new(ExprNode::Send { recv: Some(module), method: Symbol::from(stem), args, block: None, parenthesized: true });
    e.ty = Some(Ty::Str);
}

/// What the call reads of its test, each of which its partial takes as a local.
struct Given<'a> {
    own: &'a [Symbol],
    constants: &'a [Symbol],
    values: BTreeMap<String, Expr>,
    refused: bool,
}

impl Given<'_> {
    fn take(&mut self, e: &mut Expr, bound: &mut Vec<Symbol>) {
        let (name, held) = match &*e.node {
            ExprNode::Var { name, .. } if !bound.contains(name) => (name.as_str().to_string(), e.clone()),
            ExprNode::Ivar { name } => (format!("held_{}", name.as_str()), e.clone()),
            ExprNode::Send { recv: None, method, args, block: None, .. } if self.own.contains(method) && args.is_empty() => {
                (format!("own_{}", method.as_str().trim_end_matches(['?', '!'])), e.clone())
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
            ExprNode::Lambda { params, extra_params, block_locals, .. } => {
                let before = bound.len();
                bound.extend(params.iter().cloned().chain(extra_params.iter().map(|p| p.name.clone())).chain(block_locals.iter().cloned()));
                e.node.for_each_child_mut(&mut |c| self.take(c, bound));
                bound.truncate(before);
                return;
            }
            _ => {
                e.node.for_each_child_mut(&mut |c| self.take(c, bound));
                return;
            }
        };
        // A method of the test's may answer another value each time.
        if name.starts_with("own_") && self.values.contains_key(&name) {
            self.refused = true;
            return;
        }
        *e.node = ExprNode::Var { id: VarId(0), name: Symbol::from(name.as_str()) };
        self.values.entry(name).or_insert(held);
    }
}
