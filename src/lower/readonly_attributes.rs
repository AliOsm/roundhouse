//! The writers of an `attr_readonly` column (`ingest::attr_readonly`): `pages=`, its arm of `[]=`, and the `reader=` that
//! sets `reader_id` each start with `_assigned_readonly("pages")`, which raises once the record is saved, as Rails' do
//! whatever the value. Where the model writes `pages=` itself, the guard is in the one its `super` reaches.

use super::missing_attribute::prepend;
use crate::app::App;
use crate::dialect::{Association, LibraryClass, MethodReceiver};
use crate::expr::{Expr, ExprNode, Literal, Pattern};
use crate::ident::Symbol;
use crate::span::Span;

pub fn apply(lcs: &mut [LibraryClass], app: &App) {
    for model in &app.models {
        let columns = crate::ingest::attr_readonly::columns(model);
        if columns.is_empty() {
            continue;
        }
        // A subclass has writers of its own where the emit gave it some.
        let family: Vec<_> = app.models.iter().filter(|other| descends(app, other, model)).collect();
        for lc in lcs.iter_mut().filter(|lc| family.iter().any(|other| other.name == lc.name)) {
            for column in &columns {
                let mut at = |name: String| {
                    let name = Symbol::from(name);
                    lc.methods().position(|m| m.receiver == MethodReceiver::Instance && m.name == name)
                };
                let (raw, public) = (at(format!("_write_{column}_raw")), at(format!("{column}=")));
                // An enum has both, and its `status=` does not go through the other. The model's own `status=` has a third
                // for its `super`.
                let own = family.iter().any(|other| other.methods().any(|m| m.name.as_str() == format!("{column}=")));
                let writer = if own { at(format!("_write_{column}_enum")).or(raw).or(public) } else { public.or(raw) };
                let mut writers: Vec<usize> = writer.into_iter().collect();
                for assoc in family.iter().flat_map(|other| other.associations()) {
                    let Association::BelongsTo { name, foreign_key, polymorphic, foreign_type, .. } = assoc else { continue };
                    if (foreign_key == column || *polymorphic && foreign_type.as_ref().map_or_else(|| format!("{name}_type"), |kind| kind.as_str().to_string()) == column.as_str())
                        && let Some(found) = at(format!("{name}="))
                        && !writers.contains(&found)
                    {
                        writers.push(found);
                    }
                }
                for writer in writers {
                    prepend(&mut lc.method_at_mut(writer).body, guard(column));
                }
            }
            let Some(index) = lc.methods_mut().find(|m| m.receiver == MethodReceiver::Instance && m.name.as_str() == "[]=") else { continue };
            // Not the arm of an alias: Rails asks by the name it was given, and leaves the column out of the UPDATE.
            for arms in cases(&mut index.body) {
                for arm in arms {
                    let name = match &arm.pattern {
                        Pattern::Lit { value: Literal::Sym { value } } => value.clone(),
                        Pattern::Lit { value: Literal::Str { value } } => Symbol::from(value.as_str()),
                        _ => continue,
                    };
                    if columns.contains(&name) {
                        prepend(&mut arm.body, guard(&name));
                    }
                }
            }
        }
    }
}

fn descends(app: &App, model: &crate::dialect::Model, from: &crate::dialect::Model) -> bool {
    let mut at = Some(model);
    for _ in 0..=app.models.len() {
        let Some(here) = at else { return false };
        if here.name == from.name {
            return true;
        }
        at = here.parent.as_ref().and_then(|parent| app.models.iter().find(|m| m.name == *parent));
    }
    false
}

fn cases(body: &mut Expr) -> Vec<&mut Vec<crate::expr::Arm>> {
    match &mut *body.node {
        ExprNode::Case { arms, .. } => vec![arms],
        ExprNode::Seq { exprs } => exprs.iter_mut().flat_map(cases).collect(),
        _ => vec![],
    }
}

fn guard(column: &Symbol) -> Expr {
    let s = Span::synthetic();
    let name = Expr::new(s, ExprNode::Lit { value: Literal::Str { value: column.as_str().to_string() } });
    Expr::new(s, ExprNode::Send { recv: None, method: Symbol::from("_assigned_readonly"), args: vec![name], block: None, parenthesized: true })
}
