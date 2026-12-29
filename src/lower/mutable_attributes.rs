//! Not the reader's own work: what it answers is the frozen String the database row holds, and copying it at each read
//! would cost every read of every record for the few that change it in place (`self.email.downcase!`).

use std::collections::BTreeSet;

use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::dialect::{MethodDef, MethodReceiver, ModelBodyItem};
use crate::expr::{BoolOpKind, Expr, ExprNode, LValue};
use crate::ident::{ClassId, Symbol};
use crate::schema::ColumnType;
use crate::ty::Ty;

const CHANGES_ITSELF: &[&str] = &[
    "<<", "[]=", "append_as_bytes", "capitalize!", "chomp!", "chop!", "clear", "concat", "delete!", "delete_prefix!", "delete_suffix!",
    "downcase!", "encode!", "force_encoding", "gsub!", "insert", "lstrip!", "next!", "prepend", "remove!", "replace", "reverse!", "rstrip!",
    "scrub!", "setbyte", "slice!", "squeeze!", "squish!", "strip!", "sub!", "succ!", "swapcase!", "tr!", "tr_s!", "unicode_normalize!",
    "upcase!",
];

fn holder(column: &str) -> String {
    format!("__mutable_{column}")
}

struct Texts {
    models: HashMap<ClassId, ClassId>,
    /// The String columns of each model whose reader answers what its slot holds.
    columns: HashMap<ClassId, HashSet<Symbol>>,
}

impl Texts {
    fn new(app: &App) -> Self {
        let models = super::record_class_calls::models_by_class(app);
        // A class method of the name too: a scope reads it bare, and is walked as a callback is.
        let named = |d: &MethodDef| Symbol::from(d.name.as_str().trim_end_matches('='));
        // A module's may be the reader of whatever includes it, which this does not follow.
        let of_modules: HashSet<Symbol> = app.library_classes.iter().filter(|lc| lc.is_module).flat_map(|lc| lc.methods()).map(named).collect();
        let mut columns = HashMap::default();
        for model in &app.models {
            let Some(table) = app.schema.tables.get(&model.table.0) else { continue };
            let under = app.library_classes.iter().filter(|lc| !lc.is_module && models.get(&lc.name) == Some(&model.name));
            let defined: HashSet<Symbol> = model.methods().chain(under.flat_map(|lc| lc.methods())).map(named).collect();
            let aliased = |name: &Symbol| model.body.iter().any(|item| matches!(item, ModelBodyItem::Alias { new, .. } if new == name));
            let plain = table.columns.iter().filter(|c| {
                let slot = super::column_slot::ColumnSlot::classify(c, model);
                let kept = slot.is_temporal() || slot.is_coded() || slot.is_json() || slot.is_store() || slot.is_hstore() || slot.is_serialized() || slot.is_encrypted();
                matches!(c.col_type, ColumnType::String { .. } | ColumnType::Text)
                    && !kept
                    && !c.primary_key
                    && !c.array
                    && c.generated.is_none()
                    && !defined.contains(&c.name)
                    && !aliased(&c.name)
                    && !of_modules.contains(&c.name)
                    && !model.enums.iter().any(|(column, _)| *column == c.name)
                    && c.name.as_str().bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
            });
            columns.insert(model.name.clone(), plain.map(|c| c.name.clone()).collect());
        }
        Texts { models, columns }
    }

    fn model_of(&self, recv: Option<&Expr>, owner: Option<&ClassId>, side: Option<MethodReceiver>) -> Option<&ClassId> {
        let class = match recv {
            Some(r) if !matches!(&*r.node, ExprNode::SelfRef) => match r.ty.as_ref().map(Ty::peel_nilable) {
                Some(Ty::Class { id, .. }) if !matches!(&*r.node, ExprNode::Const { .. }) => id,
                _ => return None,
            },
            // A model's callback has no side, and runs on the record. Not a library class's body, which comes again with one.
            _ => owner.filter(|class| match side {
                Some(side) => side == MethodReceiver::Instance,
                None => self.columns.contains_key(*class),
            })?,
        };
        self.models.get(class)
    }
}

pub(crate) fn apply(app: &mut App) {
    let texts = Texts::new(app);
    let mut held: HashMap<ClassId, BTreeSet<Symbol>> = HashMap::default();
    super::for_each_sided_hook_body(app, &mut |owner, side, body| rewrite(body, &texts, owner, side, &mut held));
    for lc in &mut app.library_classes {
        let class = lc.name.clone();
        for method in lc.methods_mut() {
            let side = Some(method.receiver);
            rewrite(&mut method.body, &texts, Some(&class), side, &mut held);
        }
    }
    super::for_each_test_body(app, &mut |body| rewrite(body, &texts, None, None, &mut held));
    for model in &mut app.models {
        for column in held.remove(&model.name).into_iter().flatten() {
            let method = holder_method(&model.name, &column);
            model.body.push(ModelBodyItem::Method { method, leading_comments: vec![], leading_blank_line: true });
        }
    }
}

fn rewrite(e: &mut Expr, texts: &Texts, owner: Option<&ClassId>, side: Option<MethodReceiver>, held: &mut HashMap<ClassId, BTreeSet<Symbol>>) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, texts, owner, side, held));
    let read = match &mut *e.node {
        ExprNode::Send { recv: Some(read), method, .. } if CHANGES_ITSELF.contains(&method.as_str()) => read,
        ExprNode::Assign { target: LValue::Index { recv, .. }, .. } | ExprNode::OpAssign { target: LValue::Index { recv, .. }, .. } => recv,
        // `record.name&.strip!`: the read is the temporary's.
        ExprNode::BoolOp { op: BoolOpKind::And, left, right, .. } => {
            let ExprNode::Assign { target: LValue::Var { name: held, .. }, value } = &mut *left.node else { return };
            let changes = matches!(&*right.node, ExprNode::Send { recv: Some(r), method, .. }
                if CHANGES_ITSELF.contains(&method.as_str()) && matches!(&*r.node, ExprNode::Var { name, .. } if name == held));
            if !changes {
                return;
            }
            value
        }
        _ => return,
    };
    let ExprNode::Send { recv, method, args, block: None, .. } = &mut *read.node else { return };
    if !args.is_empty() {
        return;
    }
    let Some(model) = texts.model_of(recv.as_ref(), owner, side) else { return };
    if texts.columns.get(model).is_some_and(|columns| columns.contains(method)) {
        held.entry(model.clone()).or_default().insert(method.clone());
        *method = Symbol::from(holder(method.as_str()));
    }
}

fn holder_method(model: &ClassId, column: &Symbol) -> MethodDef {
    let name = column.as_str();
    // Not a saved record's own String either: what it was saved as is that object, and would change with it.
    let source = format!("def {0}\n  held = {name}\n  if !held.nil? && (held.frozen? || held.equal?(attribute_in_database({name:?})))\n    held = held.dup\n    @{name} = held\n  end\n  held\nend\n", holder(name));
    let mut method = crate::runtime_src::parse_methods(&source).expect("mutable attribute source parses").remove(0);
    method.enclosing_class = Some(model.0.clone());
    method.signature = Some(super::typing::fn_sig(vec![], Ty::Union { variants: vec![Ty::Str, Ty::Nil].into() }));
    method
}
