//! `(record.options ||= {})["k"] = "v"` on a column that holds a decoded value (`json`, `hstore`, `serialize`, `store`):
//! `record.options || (given = {}; record.options = given; given)`.
//!
//! Ruby's `||=` answers the `{}` it assigned, which the column holds until its first read or save
//! (`RoundhouseJsonColumn::Held#given`). Written out since Spinel answers what the writer returns for the assignment.
//! Only for a Hash or Array literal, and only where the value is used. A receiver that may answer another record the
//! second time (`Lamp.first`, an ivar a writer sets) is held in a local.

use crate::app::App;
use crate::det::HashSet;
use crate::expr::{BoolOpKind, BoolOpSurface, Expr, ExprNode, LValue, Literal, OpAssignOp};
use crate::ident::{Symbol, VarId};
use crate::ty::Ty;

pub(crate) fn apply(app: &mut App) {
    let mut columns: HashSet<Symbol> = HashSet::default();
    for model in &app.models {
        let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
        let json = table.columns.iter().filter(|c| super::column_slot::ColumnSlot::classify(c, model).is_json());
        columns.extend(json.map(|c| c.name.clone()));
    }
    if columns.is_empty() {
        return;
    }
    let mut pass = Pass { columns, locals: HashSet::default() };
    super::for_each_hook_body(app, &mut |body| pass.body(body));
    for view in &mut app.views {
        pass.body(&mut view.body);
    }
    super::for_each_test_body(app, &mut |body| pass.body(body));
}

struct Pass {
    columns: HashSet<Symbol>,
    /// The names the body has for its locals.
    locals: HashSet<String>,
}

impl Pass {
    fn body(&mut self, body: &mut Expr) {
        self.locals = super::assoc_attr_key::collect_local_names(body);
        self.visit(body, true);
    }

    fn visit(&mut self, e: &mut Expr, used: bool) {
        match &mut *e.node {
            ExprNode::Seq { exprs } => {
                let last = exprs.len().saturating_sub(1);
                exprs.iter_mut().enumerate().for_each(|(i, x)| self.visit(x, used && i == last));
            }
            ExprNode::If { cond, then_branch, else_branch } => {
                self.visit(cond, true);
                self.visit(then_branch, used);
                self.visit(else_branch, used);
            }
            node => node.for_each_child_mut(&mut |c| self.visit(c, true)),
        }
        if used && self.takes(e) {
            self.read_back(e);
        }
    }

    /// By the attribute's name alone: a record's class is not always known (a concern, an abstract class, a delegate), and
    /// an attribute of another class answers what was assigned to it, or the value itself where that is another.
    fn takes(&self, e: &Expr) -> bool {
        matches!(&*e.node, ExprNode::OpAssign { target: LValue::Attr { name, .. }, op: OpAssignOp::OrOr, value }
            if matches!(&*value.node, ExprNode::Hash { .. } | ExprNode::Array { .. }) && self.columns.contains(name))
    }

    fn fresh_local(&mut self) -> Symbol {
        let name = (1..).map(|n| format!("__rh_filled_{n}")).find(|name| !self.locals.contains(name)).expect("a free name");
        self.locals.insert(name.clone());
        Symbol::from(name)
    }

    fn read_back(&mut self, e: &mut Expr) {
        let ExprNode::OpAssign { target: LValue::Attr { recv, name }, value, .. } = &*e.node else { return };
        let node = |node| {
            let mut made = Expr::new(e.span, node);
            made.ty = Some(Ty::Untyped);
            made
        };
        let local = |name: &Symbol| LValue::Var { id: VarId(0), name: name.clone() };
        let read_of = |recv: Expr| node(ExprNode::Send { recv: Some(recv), method: name.clone(), args: vec![], block: None, parenthesized: false });
        let both = |left, right| node(ExprNode::BoolOp { op: BoolOpKind::Or, surface: BoolOpSurface::Symbol, left, right });
        // A local the value may set (`{ "a" => (lamp = other).id }`, a lambda it calls) is another record afterwards.
        let stays = match &*recv.node {
            ExprNode::SelfRef | ExprNode::Const { .. } => true,
            ExprNode::Var { .. } => sets_nothing(value),
            _ => false,
        };
        let (first, again) = if stays {
            (recv.clone(), recv.clone())
        } else {
            let holder = self.fresh_local();
            let typed = |node| {
                let mut made = Expr::new(e.span, node);
                made.ty = recv.ty.clone();
                made
            };
            (
                typed(ExprNode::Assign { target: local(&holder), value: recv.clone() }),
                typed(ExprNode::Var { id: VarId(0), name: holder }),
            )
        };
        let given = self.fresh_local();
        let of_value = |node| {
            let mut made = Expr::new(e.span, node);
            made.ty = value.ty.clone();
            made
        };
        let give = of_value(ExprNode::Assign { target: local(&given), value: value.clone() });
        let given = of_value(ExprNode::Var { id: VarId(0), name: given });
        let assign = node(ExprNode::Assign { target: LValue::Attr { recv: again.clone(), name: name.clone() }, value: given.clone() });
        // Where a class body runs the statement stays where the rewrite runs it.
        let placement = e.decisions & (crate::expr::REPLAYED_CLASS_BODY | crate::expr::BODY_STATEMENT | crate::expr::SINGLETON_BODY);
        let mut filled = both(read_of(first), node(ExprNode::Seq { exprs: vec![give, assign, given] }));
        filled.ty = e.ty.clone();
        *e = filled;
        e.decisions |= placement;
    }
}

/// A literal of literals and locals: nothing in it runs code.
fn sets_nothing(value: &Expr) -> bool {
    match &*value.node {
        ExprNode::Lit { .. } | ExprNode::Var { .. } => true,
        ExprNode::Hash { entries, .. } => entries.iter().all(|(key, value)| sets_nothing(key) && sets_nothing(value)),
        ExprNode::Array { elements, .. } => elements.iter().all(sets_nothing),
        _ => false,
    }
}
