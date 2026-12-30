//! `room.lamps.build(prefs: given)`: Rails reads what the record it builds changes (`build_record`'s
//! `changed_attribute_names_to_save`), which casts a value a decoded column (`json`, `hstore`, `serialize`, `store`) was
//! given. A Hash given to two records is each one's own from there, where `Lamp.new(prefs: given)` keeps the object until
//! its first read or save (`RoundhouseJsonColumn::Held#given`).
//!
//! A `has_many` hands what it builds to the owner's `__hold_lamps` (`__own_lamps` with an add callback, `__build_lamps`
//! through another), which casts it. A record a nested attributes writer or `build_lamp` makes says so where it is built:
//! `Lamp.new(prefs: given)._cast_given`, as does one built with a block or in a narrowed list (`lower::scope_chain`). The
//! runtime's `build` and the generated `build_<name>` do it themselves.

use crate::App;
use crate::det::HashSet;
use crate::dialect::{Association, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol, VarId};
use crate::ty::Ty;

pub(crate) const CAST_GIVEN: &str = "_cast_given";

/// The models with a decoded column, or with a default run at its first read (which that is), and their subclasses.
pub(crate) fn holding_models(app: &App) -> HashSet<ClassId> {
    let mut models: HashSet<ClassId> = app
        .models
        .iter()
        .filter(|model| {
            app.schema.tables.get(&model.table.0).is_some_and(|table| {
                table.columns.iter().any(|c| super::column_slot::ColumnSlot::classify(c, model).is_json())
                    || !super::model_to_library::late_defaults::columns(model, table, super::model_to_library::RuntimeRelation::Present).is_empty()
            })
        })
        .map(|model| model.name.clone())
        .collect();
    if !models.is_empty() {
        let subclasses = super::sti_bases(app).into_iter().chain(super::plain_subclass_bases(app));
        let holding: Vec<ClassId> = subclasses.filter(|(_, base)| models.contains(base)).map(|(sub, _)| sub).collect();
        models.extend(holding);
    }
    models
}

/// `Lamp.new(…)`, as `Lamp.new(…)._cast_given` where a `Lamp` holds decoded values.
pub(crate) fn cast_given(built: &mut Expr, models: &HashSet<ClassId>) {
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
        ExprNode::Send { recv: Some(record), method: Symbol::from(CAST_GIVEN), args: vec![], block: None, parenthesized: false },
    );
    built.ty = ty;
}

pub(crate) fn apply(app: &mut App) {
    let holding = holding_models(app);
    if holding.is_empty() {
        return;
    }
    for model in &mut app.models {
        let built: Vec<String> = model
            .associations()
            .filter_map(|assoc| match assoc {
                Association::HasMany { name, target, .. } if holding.contains(target) => Some(name.as_str()),
                _ => None,
            })
            .flat_map(|name| ["__hold_", "__own_", "__build_"].map(|prefix| format!("{prefix}{name}")))
            .collect();
        let nested: Vec<String> = model
            .methods()
            .filter_map(|m| m.name.as_str().strip_prefix("__nested_")?.strip_suffix("_valid"))
            .map(|name| format!("{name}_attributes="))
            .collect();
        for item in &mut model.body {
            let ModelBodyItem::Method { method, .. } = item else { continue };
            let name = method.name.as_str();
            if nested.iter().any(|n| n == name) {
                cast_each(&mut method.body, &holding);
            } else if built.iter().any(|n| n == name)
                && let [record] = method.params.as_slice()
            {
                settle_first(&mut method.body, &record.name);
            }
        }
    }
}

fn cast_each(e: &mut Expr, models: &HashSet<ClassId>) {
    e.node.for_each_child_mut(&mut |c| cast_each(c, models));
    cast_given(e, models);
    // Rails finds the record among the association's, and a target it keeps is asked for its changes.
    if let ExprNode::Send { recv: Some(record), method, args, block: None, .. } = &*e.node
        && let ExprNode::Var { name, .. } = &*record.node
        && method.as_str() == "assign_attributes"
        && args.len() == 1
    {
        let settle = settled(name, e.span);
        let (span, ty) = (e.span, e.ty.clone());
        let assign = std::mem::replace(e, Expr::new(span, ExprNode::SelfRef));
        *e = Expr::new(span, ExprNode::Seq { exprs: vec![assign, settle] });
        e.ty = ty;
    }
}

/// `record._settle_held_columns`
fn settled(record: &Symbol, span: crate::span::Span) -> Expr {
    let record = Expr::new(span, ExprNode::Var { id: VarId(0), name: record.clone() });
    let mut settle = Expr::new(
        span,
        ExprNode::Send { recv: Some(record), method: Symbol::from("_settle_held_columns"), args: vec![], block: None, parenthesized: false },
    );
    settle.ty = Some(Ty::Nil);
    settle
}

/// The same, ahead of `body`.
fn settle_first(body: &mut Expr, record: &Symbol) {
    let ty = body.ty.clone();
    let span = body.span;
    let settle = settled(record, span);
    let rest = std::mem::replace(body, Expr::new(span, ExprNode::SelfRef));
    let exprs = match *rest.node {
        ExprNode::Seq { exprs } => std::iter::once(settle).chain(exprs).collect(),
        node => vec![settle, Expr { node: Box::new(node), ..rest }],
    };
    *body = Expr::new(span, ExprNode::Seq { exprs });
    body.ty = ty;
}
