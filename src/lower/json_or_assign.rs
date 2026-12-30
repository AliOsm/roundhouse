//! `(record.options ||= {})["k"] = "v"` on a column that holds a decoded value (`json`, `hstore`, `serialize`, `store`):
//! where it assigns, its value is the column's, `record.options || (given = {}; record.options = given; record.options || given)`.
//!
//! Ruby's `||=` answers the `{}` it assigned. Rails keeps that object and casts it at the first read or save, so what is
//! put into it before then is saved. The emitted writer dumps it at once, and only the object its reader answers is
//! written back.
//!
//! Only a Hash or Array that is read back as it was given, so none with a Symbol, which is a String once cast. Only where
//! the value is used. A receiver that may answer another record the second time (`Lamp.first`, an ivar a writer sets) is
//! held in a local.

use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::expr::{BoolOpKind, BoolOpSurface, Expr, ExprNode, LValue, Literal, OpAssignOp};
use crate::ident::{ClassId, Symbol, VarId};
use crate::ty::Ty;

pub(crate) fn apply(app: &mut App) {
    let mut columns: HashSet<Symbol> = HashSet::default();
    let mut texts: HashSet<Symbol> = HashSet::default();
    let mut others: HashMap<ClassId, HashSet<Symbol>> = HashMap::default();
    for model in &app.models {
        let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
        for column in &table.columns {
            let slot = super::column_slot::ColumnSlot::classify(column, model);
            if slot.is_json() {
                columns.insert(column.name.clone());
                if slot.is_hstore() {
                    texts.insert(column.name.clone());
                }
            } else if !super::model_to_library::associations::model_defines_instance_method(model, &column.name) {
                others.entry(model.name.clone()).or_default().insert(column.name.clone());
            }
        }
    }
    if columns.is_empty() {
        return;
    }
    let reads = |c: &crate::dialect::LibraryClass| {
        let own = c.methods().filter(|m| m.receiver == crate::dialect::MethodReceiver::Instance && columns.contains(&m.name));
        (c.name.clone(), own.map(|m| m.name.clone()).collect())
    };
    let readers = app.library_classes.iter().map(reads).collect();
    let parents = app.library_classes.iter().filter_map(|c| Some((c.name.clone(), c.parent.clone()?)));
    let mut pass = Pass { columns, texts, others, readers, parents: parents.collect(), locals: HashSet::default() };
    super::for_each_owned_hook_body(app, &mut |owner, body| pass.body(body, owner));
    for view in &mut app.views {
        pass.body(&mut view.body, None);
    }
    super::for_each_test_body(app, &mut |body| pass.body(body, None));
}

struct Pass {
    columns: HashSet<Symbol>,
    /// Those a hstore column has, whose values are read back as Strings.
    texts: HashSet<Symbol>,
    /// A model's columns that hold no decoded value, read by the reader every column has.
    others: HashMap<ClassId, HashSet<Symbol>>,
    /// The readers of those names a class that is no such model (a subclass of one) defines.
    readers: HashMap<ClassId, HashSet<Symbol>>,
    parents: HashMap<ClassId, ClassId>,
    /// The names the body has for its locals.
    locals: HashSet<String>,
}

impl Pass {
    fn body(&mut self, body: &mut Expr, owner: Option<&ClassId>) {
        self.locals = super::assoc_attr_key::collect_local_names(body);
        self.visit(body, owner, true);
    }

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

    /// By the attribute's name alone: a record's class is not always known (a concern, an abstract class, a delegate), and
    /// an attribute of another class answers what was assigned to it, or the value itself where that is nil. Not where the
    /// class is a model whose own column of that name is of another type, and may answer a String.
    fn takes(&self, e: &Expr, owner: Option<&ClassId>) -> bool {
        let ExprNode::OpAssign { target: LValue::Attr { recv, name }, op: OpAssignOp::OrOr, value } = &*e.node else { return false };
        if !self.columns.contains(name) || !read_back_as_given(value, self.texts.contains(name)) {
            return false;
        }
        // Its type first: in the block of an `instance_eval` it is not the body's owner.
        let classes = match &recv.ty {
            Some(ty) => classes(ty),
            None if matches!(&*recv.node, ExprNode::SelfRef) => owner.into_iter().collect(),
            None => Vec::new(),
        };
        classes.is_empty() || !classes.iter().all(|class| self.of_another_type(class, name))
    }

    fn of_another_type(&self, class: &ClassId, name: &Symbol) -> bool {
        let mut seen = HashSet::default();
        std::iter::successors(Some(class), |class| self.parents.get(*class))
            .take_while(|class| seen.insert(*class) && !self.readers.get(*class).is_some_and(|own| own.contains(name)))
            .any(|class| self.others.get(class).is_some_and(|columns| columns.contains(name)))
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
        let (first, again) = if matches!(&*recv.node, ExprNode::SelfRef | ExprNode::Var { .. } | ExprNode::Const { .. }) {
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
        // A coder, a writer or a reader may have nil for an empty value.
        let held = both(read_of(again), given);
        // Where a class body runs the statement stays where the rewrite runs it.
        let placement = e.decisions & (crate::expr::REPLAYED_CLASS_BODY | crate::expr::BODY_STATEMENT | crate::expr::SINGLETON_BODY);
        // Not `assign && held`: Spinel answers what the writer returns for the assignment.
        let mut filled = both(read_of(first), node(ExprNode::Seq { exprs: vec![give, assign, held] }));
        filled.ty = e.ty.clone();
        *e = filled;
        e.decisions |= placement;
    }
}

/// The classes a record may be of, nil aside; none where one of them is not known.
fn classes(ty: &Ty) -> Vec<&ClassId> {
    match ty {
        Ty::Class { id, .. } => vec![id],
        Ty::Union { variants } => {
            let each: Vec<_> = variants.iter().filter(|ty| !matches!(ty, Ty::Nil)).map(classes).collect();
            if each.iter().any(Vec::is_empty) { Vec::new() } else { each.concat() }
        }
        _ => Vec::new(),
    }
}

/// A Hash or Array literal whose keys are Strings and whose values the column's cast leaves as they are.
fn read_back_as_given(value: &Expr, texts: bool) -> bool {
    let kept = |value: &Expr| match &*value.node {
        ExprNode::Lit { value: Literal::Str { .. } | Literal::Nil } => true,
        ExprNode::Lit { value: Literal::Int { .. } | Literal::Float { .. } | Literal::Bool { .. } } => !texts,
        ExprNode::Lit { .. } => false,
        ExprNode::Hash { .. } | ExprNode::Array { .. } => !texts && read_back_as_given(value, false),
        // One of a type not known here is read back too: that the value is saved comes before what it is cast to.
        _ => value.ty.as_ref().is_none_or(|ty| kept_type(ty, texts)),
    };
    match &*value.node {
        ExprNode::Hash { entries, .. } => {
            entries.iter().all(|(key, value)| matches!(&*key.node, ExprNode::Lit { value: Literal::Str { .. } }) && kept(value))
        }
        ExprNode::Array { elements, .. } => elements.iter().all(kept),
        _ => false,
    }
}

fn kept_type(ty: &Ty, texts: bool) -> bool {
    match ty {
        Ty::Union { variants } => variants.iter().all(|ty| kept_type(ty, texts)),
        Ty::Int | Ty::Float | Ty::Bool => !texts,
        Ty::Str | Ty::Nil | Ty::Untyped | Ty::Var { .. } => true,
        _ => false,
    }
}
