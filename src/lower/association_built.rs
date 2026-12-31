//! `room.lamps.build`: Rails reads what the record it builds changes (`build_record`'s `changed_attribute_names_to_save`),
//! which runs a computed default of an attribute not given (`attribute :pos, default: -> { Lamp.count }`). `Lamp.new`
//! leaves it to the first read or the save (`model_to_library::late_defaults`).
//!
//! A `has_many` hands what it builds to the owner's `__hold_lamps` (`__own_lamps` with an add callback, `__build_lamps`
//! through another), which runs it. `room.lamps << lamp` holds its record by `__keep_lamps`, which does not: Rails reads
//! nothing of a record it is only given. A record a nested attributes writer or `build_lamp` makes says so where it is built:
//! `Lamp.new(name: given)._with_defaults`, as does one built with a block or in a narrowed list (`lower::scope_chain`). The
//! runtime's `build` and the generated `build_<name>` do it themselves.

use crate::App;
use crate::det::HashSet;
use crate::dialect::{Association, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol, VarId};
use crate::ty::Ty;

pub(crate) const WITH_DEFAULTS: &str = "_with_defaults";

/// The models with a default run at its first read, and their subclasses.
pub(crate) fn models_with_late_defaults(app: &App) -> HashSet<ClassId> {
    let mut models: HashSet<ClassId> = app
        .models
        .iter()
        .filter(|model| {
            app.schema.tables.get(&model.table.0).is_some_and(|table| {
                !super::model_to_library::late_defaults::columns(model, table, super::model_to_library::RuntimeRelation::Present).is_empty()
            })
        })
        .map(|model| model.name.clone())
        .chain(super::sti_subclass_callbacks::bases_with_late_defaults(app))
        .collect();
    if !models.is_empty() {
        let subclasses = super::sti_bases(app).into_iter().chain(super::plain_subclass_bases(app));
        let waiting: Vec<ClassId> = subclasses.filter(|(_, base)| models.contains(base)).map(|(sub, _)| sub).collect();
        models.extend(waiting);
    }
    models
}

/// `Lamp.new(…)`, as `Lamp.new(…)._with_defaults` where a `Lamp` has such a default.
pub(crate) fn run_defaults(built: &mut Expr, models: &HashSet<ClassId>) {
    let ExprNode::Send { recv: Some(class), method, .. } = &*built.node else { return };
    let ExprNode::Const { path } = &*class.node else { return };
    let name = path.iter().map(Symbol::as_str).collect::<Vec<_>>().join("::");
    if method.as_str() != "new" || !models.contains(&ClassId(Symbol::from(name))) {
        return;
    }
    let (span, ty) = (built.span, built.ty.clone());
    let record = std::mem::replace(built, Expr::new(span, ExprNode::SelfRef));
    *built = Expr::new(
        span,
        ExprNode::Send { recv: Some(record), method: Symbol::from(WITH_DEFAULTS), args: vec![], block: None, parenthesized: false },
    );
    built.ty = ty;
}

pub(crate) fn apply(app: &mut App) {
    let waiting = models_with_late_defaults(app);
    if waiting.is_empty() {
        return;
    }
    for model in &mut app.models {
        let built: Vec<String> = model
            .associations()
            .filter_map(|assoc| match assoc {
                Association::HasMany { name, target, .. } if waiting.contains(target) => Some(name.as_str()),
                _ => None,
            })
            .flat_map(|name| ["__hold_", "__own_", "__build_"].map(|prefix| format!("{prefix}{name}")))
            .collect();
        let nested: Vec<String> = model
            .methods()
            .filter_map(|m| m.name.as_str().strip_prefix("__nested_")?.strip_suffix("_valid"))
            .map(|name| format!("{name}_attributes="))
            .collect();
        for name in model.associations().map(|assoc| assoc.name().clone()).collect::<Vec<_>>() {
            if built.contains(&format!("__hold_{name}")) {
                keep_what_is_pushed(model, &name, &mut app.rbs_signatures);
            }
        }
        for item in &mut model.body {
            let ModelBodyItem::Method { method, .. } = item else { continue };
            let name = method.name.as_str();
            if nested.iter().any(|n| n == name) {
                run_each(&mut method.body, &waiting);
            } else if built.iter().any(|n| n == name)
                && let [record] = method.params.as_slice()
            {
                take_first(&mut method.body, Some(&record.name));
            }
        }
    }
}

/// `__push_lamps` calls `__keep_lamps`, the list's `__hold_lamps` under a name of its own. A list with an add callback
/// has one already (`ingest::has_many_hold`).
fn keep_what_is_pushed(model: &mut Model, name: &Symbol, signatures: &mut crate::det::HashMap<ClassId, crate::det::HashMap<Symbol, Ty>>) {
    let (hold, keep) = (Symbol::from(format!("__hold_{name}")), Symbol::from(format!("__keep_{name}")));
    if model.methods().any(|m| m.name == keep) {
        return;
    }
    let Some(at) = model.body.iter().position(|item| matches!(item, ModelBodyItem::Method { method, .. } if method.name == hold)) else { return };
    let mut kept = model.body[at].clone();
    if let ModelBodyItem::Method { method, .. } = &mut kept {
        method.name = keep.clone();
    }
    let push = format!("__push_{name}");
    for item in &mut model.body {
        if let ModelBodyItem::Method { method, .. } = item
            && method.name.as_str() == push
        {
            rename_call(&mut method.body, &hold, &keep);
        }
    }
    model.body.insert(at, kept);
    if let Some(table) = signatures.get_mut(&model.name)
        && let Some(signature) = table.get(&hold).cloned()
    {
        table.insert(keep, signature);
    }
}

fn rename_call(e: &mut Expr, from: &Symbol, to: &Symbol) {
    e.node.for_each_child_mut(&mut |c| rename_call(c, from, to));
    if let ExprNode::Send { method, .. } = &mut *e.node
        && method == from
    {
        *method = to.clone();
    }
}

fn run_each(e: &mut Expr, models: &HashSet<ClassId>) {
    e.node.for_each_child_mut(&mut |c| run_each(c, models));
    run_defaults(e, models);
}

/// `record._take_late_defaults`, or the record's own.
fn taken(record: Option<&Symbol>, span: crate::span::Span) -> Expr {
    let record = record.map(|name| Expr::new(span, ExprNode::Var { id: VarId(0), name: name.clone() }));
    let mut take = Expr::new(
        span,
        ExprNode::Send { recv: record, method: Symbol::from("_take_late_defaults"), args: vec![], block: None, parenthesized: false },
    );
    take.ty = Some(Ty::Nil);
    take
}

/// The same, ahead of `body`.
pub(crate) fn take_first(body: &mut Expr, record: Option<&Symbol>) {
    let ty = body.ty.clone();
    let span = body.span;
    let take = taken(record, span);
    let rest = std::mem::replace(body, Expr::new(span, ExprNode::SelfRef));
    let exprs = match *rest.node {
        ExprNode::Seq { exprs } => std::iter::once(take).chain(exprs).collect(),
        node => vec![take, Expr { node: Box::new(node), ..rest }],
    };
    *body = Expr::new(span, ExprNode::Seq { exprs });
    body.ty = ty;
}
