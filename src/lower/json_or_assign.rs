//! `(record.options ||= {})["k"] = "v"` on a column that holds a decoded value (`json`, `hstore`, `serialize`, `store`):
//! the value of the assignment is the column's, `(record.options ||= {}) && record.options`.
//!
//! Ruby's `||=` answers the `{}` it assigned. Rails keeps that object and casts it at the first read or save, so what is
//! put into it before then is saved. The emitted writer dumps it at once, and only the object its reader answers is
//! written back.
//!
//! Only an empty Hash or Array: one with Symbol keys reads them as Strings once cast. Only where the value is used. A
//! receiver that may answer another record the second time (`Lamp.first`) is held in a local.

use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::expr::{BoolOpKind, BoolOpSurface, Expr, ExprNode, LValue, OpAssignOp};
use crate::ident::{ClassId, Symbol, VarId};
use crate::ty::Ty;

pub(crate) fn apply(app: &mut App) {
    let mut columns: HashMap<ClassId, HashSet<Symbol>> = HashMap::default();
    let mut coded: HashSet<Symbol> = HashSet::default();
    for model in &app.models {
        let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
        let own = columns.entry(model.name.clone()).or_default();
        for column in &table.columns {
            let slot = super::column_slot::ColumnSlot::classify(column, model);
            if slot.is_json() {
                own.insert(column.name.clone());
            }
            if slot.is_coded() {
                coded.insert(column.name.clone());
            }
        }
    }
    let all: HashSet<Symbol> = columns.values().flatten().cloned().collect();
    if all.is_empty() {
        return;
    }
    let mut pass = Pass { columns, all, coded, held: 0 };
    super::for_each_owned_hook_body(app, &mut |owner, body| pass.visit(body, owner, true));
    for view in &mut app.views {
        pass.visit(&mut view.body, None, false);
    }
    super::for_each_test_body(app, &mut |body| pass.visit(body, None, false));
}

struct Pass {
    columns: HashMap<ClassId, HashSet<Symbol>>,
    all: HashSet<Symbol>,
    /// Those whose coder may read an empty value back as nil.
    coded: HashSet<Symbol>,
    held: usize,
}

impl Pass {
    fn visit(&mut self, e: &mut Expr, owner: Option<&ClassId>, used: bool) {
        match &mut *e.node {
            ExprNode::Seq { exprs } => {
                let last = exprs.len().saturating_sub(1);
                exprs.iter_mut().enumerate().for_each(|(i, x)| self.visit(x, owner, used && i == last));
            }
            ExprNode::If { cond, then_branch, else_branch } => {
                self.visit(cond, owner, true);
                self.visit(then_branch, owner, used);
                self.visit(else_branch, owner, used);
            }
            node => node.for_each_child_mut(&mut |c| self.visit(c, owner, true)),
        }
        if used && self.takes(e, owner) {
            self.read_back(e);
        }
    }

    fn takes(&self, e: &Expr, owner: Option<&ClassId>) -> bool {
        let ExprNode::OpAssign { target: LValue::Attr { recv, name }, op: OpAssignOp::OrOr, value } = &*e.node else { return false };
        if !empty_collection(value) {
            return false;
        }
        // Not known to be a model's record, an attribute of the same name still reads what was assigned to it.
        let class = match (&*recv.node, &recv.ty) {
            (ExprNode::SelfRef, _) => owner.filter(|o| self.columns.contains_key(*o)),
            (_, Some(Ty::Class { id, .. })) => Some(id),
            _ => None,
        };
        match class {
            Some(class) => self.columns.get(class).is_some_and(|json| json.contains(name)),
            None => self.all.contains(name),
        }
    }

    fn read_back(&mut self, e: &mut Expr) {
        let ExprNode::OpAssign { target: LValue::Attr { recv, name }, value, .. } = &*e.node else { return };
        let node = |node| {
            let mut made = Expr::new(e.span, node);
            made.ty = Some(Ty::Untyped);
            made
        };
        let read_of = |recv: Expr| node(ExprNode::Send { recv: Some(recv), method: name.clone(), args: vec![], block: None, parenthesized: false });
        let both = |op, left, right| node(ExprNode::BoolOp { op, surface: BoolOpSurface::Symbol, left, right });
        let (write, mut read) = if matches!(&*recv.node, ExprNode::SelfRef | ExprNode::Var { .. } | ExprNode::Ivar { .. }) {
            let mut write = e.clone();
            write.decisions = Default::default();
            (write, read_of(recv.clone()))
        } else {
            self.held += 1;
            let local = Symbol::from(format!("__rh_filled_{}", self.held));
            let mut held = Expr::new(e.span, ExprNode::Var { id: VarId(0), name: local.clone() });
            held.ty = recv.ty.clone();
            let mut hold = Expr::new(e.span, ExprNode::Assign { target: LValue::Var { id: VarId(0), name: local }, value: recv.clone() });
            hold.ty = recv.ty.clone();
            let assign = node(ExprNode::Assign { target: LValue::Attr { recv: held.clone(), name: name.clone() }, value: value.clone() });
            (both(BoolOpKind::Or, read_of(hold), assign), read_of(held))
        };
        if self.coded.contains(name) {
            read = both(BoolOpKind::Or, read, value.clone());
        }
        *e.node = ExprNode::BoolOp { op: BoolOpKind::And, surface: BoolOpSurface::Symbol, left: write, right: read };
        e.ty = Some(Ty::Untyped);
    }
}

fn empty_collection(value: &Expr) -> bool {
    match &*value.node {
        ExprNode::Hash { entries, .. } => entries.is_empty(),
        ExprNode::Array { elements, .. } => elements.is_empty(),
        _ => false,
    }
}
