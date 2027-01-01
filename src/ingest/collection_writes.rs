//! What app code takes out of a has_many: `delete(record)`, `destroy(record)`, `clear` and `delete_all`.
//!
//! Rails 8.1.4 removes per `dependent:`. A direct has_many destroys (`:destroy`, except for `delete_all` and `clear`,
//! which only delete), deletes (`:delete_all`) or else nulls the key of the records. A `through:` one removes the rows of
//! the join, and never the records themselves. The reader answers an Array or a relation of the records, whose own
//! `delete`, `clear` and `delete_all` mean something else: nothing in the table, or the records' rows deleted.
//!
//! Of a `through:` one only `delete` and `destroy` are here: its reader is a relation, which knows the list it is
//! (`Relation#joined_list?`) and empties it itself, by the same method of the owner (`emit::ruby::list_writes`).
//!
//! On the ruby family each has_many app code does this to, by name, gets the methods it calls, after its declaration;
//! `lower::scope_chain` routes the calls there.

use std::collections::BTreeSet;

use super::has_many_hold::{counter_column, plain_join};
use crate::app::App;
use crate::dialect::{Association, Dependent, Model, ModelBodyItem};
use crate::expr::{Expr, ExprNode};
use crate::ident::{ClassId, Symbol};
use crate::ty::{FnTy, Param, ParamKind, Ty};

/// The generated methods, each a prefix of the association's name.
pub(crate) const DELETE: &str = "__delete_from_";
pub(crate) const DESTROY: &str = "__destroy_from_";
pub(crate) const DELETE_ALL: &str = "__delete_all_from_";
pub(crate) const CLEAR: &str = "__clear_from_";
/// `delete` and `destroy` given ids, which Rails looks up in the association.
pub(crate) const DELETE_IDS: &str = "__delete_ids_from_";
pub(crate) const DESTROY_IDS: &str = "__destroy_ids_from_";
pub(crate) const ALL: [&str; 6] = [DELETE, DESTROY, DELETE_ALL, CLEAR, DELETE_IDS, DESTROY_IDS];

/// The generated method a call on an association goes to.
pub(crate) fn method_for(call: &str, args: usize) -> Option<&'static str> {
    match (call, args) {
        ("delete", 1..) => Some(DELETE),
        ("destroy", 1..) => Some(DESTROY),
        ("delete_all", 0) => Some(DELETE_ALL),
        ("clear", 0) => Some(CLEAR),
        _ => None,
    }
}

/// `(association name, generated method)` for every such call in app code.
fn called(app: &App) -> BTreeSet<(String, &'static str)> {
    fn walk(e: &Expr, out: &mut BTreeSet<(String, &'static str)>) {
        if let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &*e.node
            && let Some(prefix) = method_for(method.as_str(), args.len())
            && let ExprNode::Send { method: name, args, .. } = &*recv.node
            && args.is_empty()
        {
            out.insert((name.as_str().to_string(), prefix));
        }
        e.node.for_each_child(&mut |c| walk(c, out));
    }
    let mut out = BTreeSet::new();
    for model in &app.models {
        for item in &model.body {
            match item {
                ModelBodyItem::Method { method, .. } => walk(&method.body, &mut out),
                ModelBodyItem::Unknown { expr, .. } => walk(expr, &mut out),
                _ => {}
            }
        }
    }
    for controller in &app.controllers {
        controller.actions().for_each(|a| walk(&a.body, &mut out));
        controller.class_methods().for_each(|m| walk(&m.body, &mut out));
    }
    app.library_classes.iter().flat_map(|c| c.methods()).for_each(|m| walk(&m.body, &mut out));
    app.views.iter().for_each(|v| walk(&v.body, &mut out));
    app.seeds.iter().for_each(|s| walk(s, &mut out));
    for module in &app.test_modules {
        module.setup.iter().for_each(|s| walk(s, &mut out));
        module.tests.iter().for_each(|t| walk(&t.body, &mut out));
        module.helpers.iter().for_each(|h| walk(&h.body, &mut out));
    }
    out
}

/// The column of the owner that counts the records whose `foreign_key` names it.
fn counter(on: &Model, foreign_key: &Symbol) -> Option<Symbol> {
    let counts = on.associations().filter_map(|a| match a {
        Association::BelongsTo { foreign_key: fk, counter_cache, .. } if fk == foreign_key => Some(counter_column(on, counter_cache)),
        _ => None,
    });
    // One with no counter, on the same key, takes none away.
    counts.flatten().last()
}

/// The source of the methods of a direct has_many.
fn direct(model: &Model, assoc: &Association, target: &Model) -> Option<String> {
    let Association::HasMany { name: n, foreign_key: fk, through: None, as_interface, dependent, scope, .. } = assoc else { return None };
    let (owner, t, key) = (model.name.0.as_str(), target.name.0.as_str(), assoc.owner_key());
    let nulled = match as_interface {
        Some(i) => format!("update_all({fk}: nil, {i}_type: nil)"),
        None => format!("update_all({fk}: nil)"),
    };
    let count = match counter(target, fk) {
        Some(column) => format!("    increment!(:{column}, -removed) unless removed == 0\n"),
        None => String::new(),
    };
    let deletes = matches!(dependent, Dependent::Destroy | Dependent::Delete | Dependent::DeleteAll);
    let composite = crate::lower::composite_key::declared(target).is_some();
    let bulk = if deletes { "delete_all".to_string() } else { nulled };
    let remove = if matches!(dependent, Dependent::Destroy) {
        format!("      {owner}.transaction do\n        rows.each {{ |row| row.destroy! }}\n      end\n")
    } else {
        // A key of several columns is no `id` to list.
        if composite {
            format!("      removed = {n}.where({t}._key_condition_sql(rows.map {{ |row| row.id }})).{bulk}\n  {count}")
        } else {
            format!("      removed = {n}.where(id: rows.map {{ |row| row.id }}).{bulk}\n  {count}")
        }
    };
    // Not `{n}.delete_all`, which is routed here.
    let all = match (scope, as_interface) {
        (None, Some(i)) => format!("{t}.where({fk}: {key}, {i}_type: \"{owner}\")"),
        (None, None) => format!("{t}.where({fk}: {key})"),
        _ if composite => format!("{n}.where.not({fk}: nil)"),
        _ => format!("{n}.where.not(id: nil)"),
    };
    // An owner without its key has no rows: not those with no key either, which the reader leaves out too.
    let unkeyed = if key.as_str() == "id" { "new_record?".to_string() } else { format!("{key}.nil?") };
    // What the owner holds unsaved leaves it too.
    let held = model.methods().any(|m| m.name.as_str() == format!("__hold_{n}"));
    let (drop, drop_all) = if held {
        (
            format!("    kept = __held_{n}_list.reject {{ |one| records.any? {{ |record| record.equal?(one) || (!record.new_record? && record.id == one.id) }} }}\n    @__held_{n} = kept.empty? ? nil : kept\n"),
            format!("    @__held_{n} = nil\n"),
        )
    } else {
        (String::new(), String::new())
    };
    Some(format!(
        "  def {DELETE}{n}(records)\n    rows = records.reject {{ |record| record.new_record? }}\n    unless rows.empty?\n{remove}    end\n{drop}    @{n}_loaded = false\n    records\n  end\n\n  \
         def {DESTROY}{n}(records)\n    {owner}.transaction do\n      records.each {{ |record| record.destroy! unless record.new_record? }}\n    end\n{drop}    @{n}_loaded = false\n    records\n  end\n\n  \
         def {DELETE_ALL}{n}\n{drop_all}    @{n}_loaded = false\n    return 0 if {unkeyed}\n    removed = {all}.{bulk}\n{count}    removed\n  end\n\n  \
         def {CLEAR}{n}\n    {DELETE_ALL}{n}\n    {n}\n  end\n\n{}",
        by_ids(n)
    ))
}

/// The methods written over the others, for `delete` and `destroy` given ids. (`clear` answers the association, where
/// `delete_all` counts.)
fn by_ids(n: &Symbol) -> String {
    format!(
        "  def {DELETE_IDS}{n}(ids)\n    {DELETE}{n}({n}.find(ids))\n  end\n\n  \
         def {DESTROY_IDS}{n}(ids)\n    {DESTROY}{n}({n}.find(ids))\n  end\n"
    )
}

/// The source of the methods of a `through:` has_many: the rows that join the records to the owner go, as
/// `emit::ruby::list_writes` has the owner write them.
fn through(model: &Model, snapshot: &[Model], assoc: &Association) -> Option<String> {
    let Association::HasMany { name: n, .. } = assoc else { return None };
    plain_join(snapshot, model, assoc)?;
    let owner = model.name.0.as_str();
    let method = |prefix: &str, how: &str| {
        format!(
            "  def {prefix}{n}(records)\n    ids = records.reject {{ |record| record.new_record? }}.map {{ |record| record.id }}\n    {owner}.transaction {{ _leave_list(:{n}, records, ids, :{how}) }}\n    records\n  end\n\n"
        )
    };
    Some(format!("{}{}{}", method(DELETE, "delete"), method(DESTROY, "destroy"), by_ids(n)))
}

/// After `has_many_hold::expand`, whose held records leave with the others.
pub(crate) fn expand(app: &mut App) {
    let called = called(app);
    if called.is_empty() {
        return;
    }
    let snapshot = app.models.clone();
    let mut signatures: Vec<(ClassId, Symbol, Ty)> = Vec::new();
    for model in &mut app.models {
        let mut inserts: Vec<(usize, Vec<ModelBodyItem>)> = Vec::new();
        for (index, item) in model.body.iter().enumerate() {
            let ModelBodyItem::Association { assoc, .. } = item else { continue };
            let Association::HasMany { name, target, through: hop, .. } = assoc else { continue };
            let n = name.as_str();
            // Rails keeps the last declaration of a name.
            if !ALL.iter().any(|prefix| called.contains(&(n.to_string(), *prefix)))
                || model.body[index + 1..].iter().any(|later| matches!(later, ModelBodyItem::Association { assoc: a, .. } if a.name() == name))
            {
                continue;
            }
            // Only an app model: a gem's has no table this can name.
            let Some(target_model) = snapshot.iter().find(|m| &m.name == target) else { continue };
            let source = if hop.is_some() { through(model, &snapshot, assoc) } else { direct(model, assoc, target_model) };
            let Some(source) = source else { continue };
            let Some(mut items) = super::validates_with::ingest_source(&format!("class Generated\n{source}end\n"), &model.name) else { continue };
            // Not the ones nothing calls, except what those called call.
            let wanted = |method: &str| {
                let has = |prefix: &'static str| called.contains(&(n.to_string(), prefix));
                has_prefix(method, n).is_some_and(|prefix| {
                    has(prefix)
                        || (prefix == DELETE_IDS && has(DELETE))
                        || (prefix == DESTROY_IDS && has(DESTROY))
                        || (prefix == DELETE_ALL && has(CLEAR))
                })
            };
            items.retain(|item| matches!(item, ModelBodyItem::Method { method, .. } if wanted(method.name.as_str())));
            let record = Ty::Class { id: target.clone(), args: vec![].into() };
            let records = Ty::Array { elem: record.into() };
            for item in &items {
                let ModelBodyItem::Method { method, .. } = item else { continue };
                let ret = match has_prefix(method.name.as_str(), n) {
                    Some(DELETE_ALL) => Ty::Int,
                    // The reader's own.
                    Some(CLEAR) => Ty::Untyped,
                    _ => records.clone(),
                };
                let given = match has_prefix(method.name.as_str(), n) {
                    Some(DELETE_IDS | DESTROY_IDS) => Ty::Array { elem: Ty::Untyped.into() },
                    _ => records.clone(),
                };
                let params = method.params.iter().map(|p| Param { name: p.name.clone(), ty: given.clone().into(), kind: ParamKind::Required }).collect::<Vec<_>>();
                signatures.push((
                    model.name.clone(),
                    method.name.clone(),
                    Ty::Fn(Box::new(FnTy { params: params.into(), block: None, ret: ret.into(), effects: Default::default() })),
                ));
            }
            if hop.is_some() {
                // The runtime's (`connection.rb`), which the analyzer does not read. One for every list of the model.
                let several = || Ty::Array { elem: Ty::Untyped.into() };
                let given = [("name", Ty::Sym), ("records", several()), ("ids", several()), ("how", Ty::Sym)];
                let params = given.map(|(name, ty)| Param { name: Symbol::from(name), ty: ty.into(), kind: ParamKind::Required }).to_vec();
                signatures.push((
                    model.name.clone(),
                    Symbol::from("_leave_list"),
                    Ty::Fn(Box::new(FnTy { params: params.into(), block: None, ret: Ty::Int.into(), effects: Default::default() })),
                ));
            }
            inserts.push((index + 1, items));
        }
        for (at, items) in inserts.into_iter().rev() {
            for (k, item) in items.into_iter().enumerate() {
                model.body.insert(at + k, item);
            }
        }
    }
    for (model, method, ty) in signatures {
        app.rbs_signatures.entry(model).or_default().insert(method, ty);
    }
}

/// The prefix `method` is the association `name`'s with.
fn has_prefix(method: &str, name: &str) -> Option<&'static str> {
    ALL.into_iter().find(|prefix| method.strip_prefix(prefix) == Some(name))
}
