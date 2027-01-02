//! `attribute :code, default: -> { … }` over a column: Rails runs the lambda at the attribute's first read (its reader,
//! `attributes`, `inspect`, `changed?`, the save), never for a record that was given the attribute or assigned it
//! before, and never in `new` itself.
//!
//! `new` leaves the column at what it starts from and sets `@__late_code`. Every read of the column's ivar in the
//! model's methods goes through `_late_code`, which runs the default (`_take_late_code`) while the flag stands, and every
//! write of the ivar takes the flag down. `_settle_held_columns`, which the save and `attributes` call, takes them all
//! in column order; `_take_late_defaults` does that alone, for a record an association builds (`lower::association_built`),
//! one frozen or marshalled, and one a save refused. An STI subclass's default overrides `_declares_late_code` and
//! `_take_late_code` (`lower::sti_subclass_callbacks`).
//!
//! Only where a runtime Relation is (Ruby, JRuby, Spinel): a strict target's constructor computes it still. A column that
//! holds a decoded value, a `has_json` one and an enum keep the default their constructor writes.

use super::schema::{col_storage_name, col_storage_setter};
use super::{HashMap, RuntimeRelation, fn_sig, nil_lit, seq, with_ty};
use crate::dialect::{MethodDef, MethodReceiver, Model};
use crate::expr::{Expr, ExprNode, LValue, Literal};
use crate::ident::{ClassId, Symbol};
use crate::lower::column_slot::ColumnSlot;
use crate::schema::{Column, Table};
use crate::span::Span;
use crate::ty::Ty;

pub(crate) fn flag_name(column: &Symbol) -> Symbol {
    Symbol::from(format!("__late_{}", column.as_str()))
}

pub(crate) fn take_name(column: &Symbol) -> Symbol {
    Symbol::from(format!("_take_late_{}", column.as_str()))
}

pub(crate) fn declares_name(column: &Symbol) -> Symbol {
    Symbol::from(format!("_declares_late_{}", column.as_str()))
}

/// Whether `method` is a column's `_late_code`.
pub(crate) fn is_read(method: &Symbol) -> bool {
    method.as_str().starts_with("_late_")
}

fn read_name(column: &Symbol) -> Symbol {
    Symbol::from(format!("_late_{}", column.as_str()))
}

/// Whether a default of `col` that is not a literal can wait for the first read.
pub(crate) fn waits(model: &Model, col: &Column) -> bool {
    !ColumnSlot::classify(col, model).is_json()
        && !crate::lower::has_json::declares(model, &col.name)
        && !model.enums.contains_key(&col.name)
}

/// The columns with a default run at the first read, in the table's order: the model's own and its subclasses'.
pub(crate) fn columns<'t>(model: &Model, table: &'t Table, runtime_relation: RuntimeRelation) -> Vec<&'t Column> {
    if runtime_relation != RuntimeRelation::Present || (model.attribute_defaults.is_empty() && model.subclass_late_defaults.is_empty()) {
        return Vec::new();
    }
    table.columns.iter().filter(|col| model.subclass_late_defaults.contains(&col.name) || own_default(model, col).is_some()).collect()
}

fn own_default<'m>(model: &'m Model, col: &Column) -> Option<&'m Expr> {
    let default = model.attribute_defaults.get(&col.name)?;
    // A static `default_scope`'s value is what Rails seeds `new` with, over the default.
    let scoped = || crate::lower::default_scope::static_default_scope(model).unwrap_or_default().iter().any(|(name, _)| *name == col.name);
    (!matches!(&*default.node, ExprNode::Lit { .. }) && waits(model, col) && !scoped()).then_some(default)
}

/// `model` as its constructor sees it: without the defaults that wait.
pub(super) fn without_late(model: &Model, late: &[&Column]) -> Model {
    let mut model = model.clone();
    model.attribute_defaults.retain(|name, default| matches!(&*default.node, ExprNode::Lit { .. }) || !late.iter().any(|col| col.name == *name));
    model
}

fn send(method: Symbol, args: Vec<Expr>, ty: Ty) -> Expr {
    with_ty(Expr::new(Span::synthetic(), ExprNode::Send { recv: None, method, args, block: None, parenthesized: false }), ty)
}

fn ivar(name: Symbol, ty: Ty) -> Expr {
    with_ty(Expr::new(Span::synthetic(), ExprNode::Ivar { name }), ty)
}

fn assign(name: Symbol, value: Expr) -> Expr {
    let ty = value.ty.clone().unwrap_or(Ty::Untyped);
    with_ty(Expr::new(Span::synthetic(), ExprNode::Assign { target: LValue::Ivar { name }, value }), ty)
}

fn set_flag(column: &Symbol, value: bool) -> Expr {
    assign(flag_name(column), crate::lower::typing::lit_bool(value))
}

/// `_take_late_code if @__late_code`
fn take(column: &Symbol) -> Expr {
    with_ty(
        Expr::new(
            Span::synthetic(),
            ExprNode::If {
                cond: ivar(flag_name(column), Ty::Bool),
                then_branch: send(take_name(column), Vec::new(), Ty::Nil),
                else_branch: with_ty(nil_lit(), Ty::Nil),
            },
        ),
        Ty::Nil,
    )
}

/// Each default not taken yet, ahead of what reads the whole record.
pub(super) fn settle(model: &Model, table: &Table, runtime_relation: RuntimeRelation) -> Vec<Expr> {
    columns(model, table, runtime_relation).into_iter().map(|col| take(&col.name)).collect()
}

/// The constructor's `@__late_code = !(attrs.key?(:code) || attrs.equal?(HYDRATE_ATTRS)) && _declares_late_code`.
pub(super) fn raise_flag(col: &Column, given_or_loaded: Expr) -> Expr {
    let cond = with_ty(
        Expr::new(
            Span::synthetic(),
            ExprNode::If {
                cond: given_or_loaded,
                then_branch: crate::lower::typing::lit_bool(false),
                else_branch: send(declares_name(&col.name), Vec::new(), Ty::Bool),
            },
        ),
        Ty::Bool,
    );
    assign(flag_name(&col.name), cond)
}

/// The statements that write the default as the column stores it.
fn default_writes(model: &Model, col: &Column, default: &Expr) -> Vec<Expr> {
    // A block of several statements: its last one is the value, and no argument holds the ones before it.
    let (before, default) = match &*default.node {
        ExprNode::Seq { exprs } if !exprs.is_empty() => (&exprs[..exprs.len() - 1], &exprs[exprs.len() - 1]),
        _ => (&[][..], default),
    };
    let mut writes = before.to_vec();
    if ColumnSlot::classify(col, model).is_temporal() {
        writes.push(default_write(model, col, default.clone()));
        return writes;
    }
    // In a local, whose cast keeps the nil a lambda answers (`&.to_s`).
    let value = Symbol::from("__rh_value");
    writes.push(Expr::new(Span::synthetic(), ExprNode::Assign { target: LValue::Var { id: crate::ident::VarId(0), name: value.clone() }, value: default.clone() }));
    let value = with_ty(Expr::new(Span::synthetic(), ExprNode::Var { id: crate::ident::VarId(0), name: value }), Ty::Untyped);
    writes.push(default_write(model, col, value));
    writes
}

fn default_write(model: &Model, col: &Column, mut default: Expr) -> Expr {
    let slot = ColumnSlot::classify(col, model);
    let by_setter = |value: Expr| {
        Expr::new(
            Span::synthetic(),
            ExprNode::Send {
                recv: Some(with_ty(Expr::new(Span::synthetic(), ExprNode::SelfRef), Ty::Class { id: model.name.clone(), args: vec![].into() })),
                method: col_storage_setter(col),
                args: vec![value],
                block: None,
                parenthesized: false,
            },
        )
    };
    if slot.is_temporal() {
        // Lifted from the class body before the post-analyze lowerings ran: the calendar reads (`Date.current`,
        // `Time.zone.now`) and `Time.current` are grounded here (`ActiveSupport.now`, the zoned, travelled clock these
        // targets carry), as they are in a method body. No app `to_fs` formats are in reach.
        crate::lower::fused::walk_postorder(&mut default, &mut |e| {
            crate::lower::time_calendar::rewrite_string_to_date(e);
            crate::lower::time_calendar::rewrite_node(e);
        });
        crate::lower::time_current::rewrite_time_current(&mut default, &Default::default(), true);
        return by_setter(slot.format_cast(default).expect("temporal format"));
    }
    if col.array_stored || slot.is_encrypted() {
        return by_setter(default);
    }
    // By no writer: a subclass may have its own, which Rails does not call with a default. Rails casts it by the
    // attribute's type, which normalizes.
    let cast = super::schema::slot_cast(col, default);
    let value = crate::lower::normalizes::normalized_write(model, &col.name, cast.clone()).unwrap_or(cast);
    assign(col_storage_name(col), with_ty(value, super::ty_of_column_slot(col)))
}

pub(super) fn apply(methods: &mut Vec<MethodDef>, model: &Model, table: Option<&Table>, runtime_relation: RuntimeRelation, classes: &mut HashMap<ClassId, crate::analyze::ClassInfo>) {
    let Some(table) = table else { return };
    let late = columns(model, table, runtime_relation);
    if late.is_empty() {
        return;
    }
    let mut add = |name: Symbol, stmts: Vec<Expr>, ty: Ty, writes: bool| {
        let signature = fn_sig(vec![], ty.clone());
        if let Some(info) = classes.get_mut(&model.name) {
            info.instance_methods.insert(name.clone(), signature.clone());
        }
        methods.push(MethodDef {
            visibility: crate::dialect::MethodVisibility::Public,
            unsupported_formals: None,
            has_anonymous_block: false,
            name_span: Span::synthetic(),
            name,
            receiver: MethodReceiver::Instance,
            params: Vec::new(),
            body: with_ty(seq(stmts), ty),
            signature: Some(signature),
            effects: crate::effect::EffectSet::default(),
            enclosing_class: Some(model.name.0.clone()),
            kind: crate::dialect::AccessorKind::Method,
            is_async: false,
            mutates_self: writes,
            block_param: None,
        });
    };
    for col in &late {
        let own = own_default(model, col);
        // The flag last: a default that raises is run again at the next read, as Rails runs it.
        let mut stmts: Vec<Expr> = own.map(|default| default_writes(model, col, default)).unwrap_or_default();
        stmts.push(set_flag(&col.name, false));
        stmts.push(with_ty(nil_lit(), Ty::Nil));
        add(take_name(&col.name), stmts, Ty::Nil, true);
        add(declares_name(&col.name), vec![crate::lower::typing::lit_bool(own.is_some())], Ty::Bool, false);
        let slot_ty = super::ty_of_column_slot(col);
        add(read_name(&col.name), vec![take(&col.name), ivar(col_storage_name(col), slot_ty.clone())], slot_ty, true);
    }
    // For the record a new one's changes are read against (`_new_record_defaults_snapshot`): it has none of its own.
    let mut drop: Vec<Expr> = late.iter().map(|col| set_flag(&col.name, false)).collect();
    drop.push(with_ty(nil_lit(), Ty::Nil));
    add(Symbol::from("_drop_late_defaults"), drop, Ty::Nil, true);
    let mut all: Vec<Expr> = late.iter().map(|col| take(&col.name)).collect();
    all.push(with_ty(nil_lit(), Ty::Nil));
    add(Symbol::from("_take_late_defaults"), all, Ty::Nil, true);
}

/// Every read and write of a waiting column's ivar in the model's methods, once all the passes that know a reader, a
/// writer or a row's assignment by its shape have run, and those that write another (a `has_one :through` reader).
pub(crate) fn guard_ivars(lcs: &mut [crate::dialect::LibraryClass], app: &crate::App) {
    let mut lowered: crate::det::HashSet<(ClassId, String, Symbol)> = crate::det::HashSet::default();
    for model in &app.models {
        let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
        let late = columns(model, table, RuntimeRelation::Present);
        if late.is_empty() {
            continue;
        }
        let Some(lc) = lcs.iter_mut().find(|lc| lc.name == model.name) else { continue };
        let slots: Vec<(Symbol, &Column)> = late
            .iter()
            .filter(|col| lc.methods().any(|m| m.name == read_name(&col.name)))
            .map(|col| (col_storage_name(col), *col))
            .collect();
        for method in lc.methods_mut().filter(|m| m.receiver == MethodReceiver::Instance) {
            // `_take_late_code` takes the flag down itself. `__share_columns` hands a clone the flag with the column, and
            // `__adopt_columns` takes both.
            let name = method.name.as_str();
            if is_read(&method.name) || name.starts_with("_take_late_") || matches!(name, "__share_columns" | "__adopt_columns") {
                continue;
            }
            let constructor = method.name.as_str() == "initialize";
            rewrite(&mut method.body, &slots, constructor);
        }
        // The writer of an association a class above declares writes the key there.
        for ancestor in super::schema::ancestors(&app.models, model) {
            let Some(lc) = lcs.iter_mut().find(|lc| lc.name == ancestor.name) else { continue };
            for assoc in ancestor.associations() {
                let writer = format!("{}=", assoc.name().as_str());
                for slot in slots.iter().filter(|(_, col)| super::schema::belongs_to_writes(assoc, &col.name)) {
                    if lowered.insert((ancestor.name.clone(), writer.clone(), slot.0.clone()))
                        && let Some(method) = lc.methods_mut().find(|m| m.receiver == MethodReceiver::Instance && m.name.as_str() == writer)
                    {
                        rewrite(&mut method.body, std::slice::from_ref(slot), false);
                    }
                }
            }
        }
    }
}

fn rewrite(e: &mut Expr, slots: &[(Symbol, &Column)], constructor: bool) {
    let column = |name: &Symbol| {
        let name = name.as_str().trim_start_matches('@');
        slots.iter().find(|(slot, _)| slot.as_str().trim_start_matches('@') == name).map(|(_, col)| *col)
    };
    e.node.for_each_child_mut(&mut |child| rewrite(child, slots, constructor));
    match &*e.node {
        ExprNode::Ivar { name } => {
            if let Some(col) = column(name) {
                let ty = super::ty_of_column_slot(col);
                *e = Expr { span: e.span, ..send(read_name(&col.name), Vec::new(), ty) };
            }
        }
        // `__rh_room_id_was = self.room_id` in a key's writer, which asks whether the record loaded is still the key's:
        // loading it has run the default, and a write alone runs none.
        ExprNode::Assign { target: LValue::Var { name, .. }, .. } => {
            let was = |col: &Column| name.as_str() == format!("__rh_{}_was", col.name.as_str());
            if let Some((slot, col)) = slots.iter().find(|(_, col)| was(col))
                && let ExprNode::Assign { value, .. } = &mut *e.node
            {
                *value = ivar(slot.clone(), super::ty_of_column_slot(col));
            }
        }
        // In the constructor the flag is raised after the column's own statements, and what is given goes to its writer.
        _ if constructor => {}
        ExprNode::Assign { target: LValue::Ivar { name }, .. } => {
            if let Some(col) = column(name) {
                // The flag after the value, which may read the column (`@n = @n + 1`), and the value again as the last one.
                let slot = ivar(name.clone(), super::ty_of_column_slot(col));
                around(e, None, vec![set_flag(&col.name, false), slot]);
            }
        }
        ExprNode::OpAssign { target: LValue::Ivar { name }, .. } => {
            if let Some(col) = column(name) {
                around(e, Some(take(&col.name)), Vec::new());
            }
        }
        ExprNode::MultiAssign { targets, .. } => {
            let written: Vec<Symbol> = targets
                .iter()
                .filter_map(|target| match target {
                    LValue::Ivar { name } => column(name).map(|col| col.name.clone()),
                    _ => None,
                })
                .collect();
            for name in written {
                around(e, Some(take(&name)), Vec::new());
            }
        }
        _ => {}
    }
}

fn around(e: &mut Expr, before: Option<Expr>, after: Vec<Expr>) {
    let (span, ty) = (e.span, e.ty.clone());
    let write = std::mem::replace(e, Expr::new(span, ExprNode::Lit { value: Literal::Nil }));
    *e = Expr::new(span, ExprNode::Seq { exprs: before.into_iter().chain([write]).chain(after).collect() });
    e.ty = ty;
}
