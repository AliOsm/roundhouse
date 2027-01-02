//! `Model.where(k: v, …).first_or_create` / `.first_or_initialize`
//! grounding: macro-inline the find-else-build at the call site,
//! seeding the built record from the where-clause equality pairs —
//! Rails' contract (lobsters builds `ReadRibbon.where(user:,
//! story:).first_or_create` and reads the ribbon back; a blank-built
//! record would drop the keys). The heterogeneous conditions hash is
//! exactly the shape the macro-inline line says to expand rather than
//! push through a runtime helper: inlined, each pair lands as a typed
//! setter send.
//!
//!   _rec = Model.where(k: v).first
//!   if _rec.nil?
//!     _rec = Model.new
//!     _rec.k = v
//!     _rec.save            # first_or_create only
//!   end
//!   <original consumer of the value>
//!
//! Fires on statement positions (`Seq` elements): a bare call gains a
//! trailing `_rec` read (value-preserving), an `x = …` statement
//! reassigns from `_rec`. Gated on: the receiver chain being
//! `Const.where(HashLit)` with symbol keys and pure-read values (each
//! value is evaluated twice — once querying, once seeding), since a
//! runtime without that `Relation` flattens conditions to SQL
//! immediately and can't recover the pairs later. Anything else keeps the runtime
//! `first_or_initialize` (blank-build residue) or fails resolution
//! honestly.
//!
//! Where the target has the runtime `Relation`, a class whose
//! `after_initialize` runs is given the pairs in `new`, which its
//! callback reads. There `where(..).first_or_*` is not expanded, on any
//! model, but for an association with its own `primary_key:`: that
//! relation keeps the pairs, and gives a new record what Rails does, the
//! key of an association and not its record, and nothing of a list of
//! several or of a range.
//!
//! Runs on the post-analyze hook (`apply_post_analyze_lowerings`)
//! with its siblings so every target consumes the grounded form.

use crate::app::App;
use crate::expr::{Expr, ExprNode, LValue, Literal, Pattern};
use crate::ident::{ClassId, Symbol, VarId};
use crate::ingest::has_many_hold::{create_scope_entries, lineage, plain_join};
use crate::ty::Ty;

// A model remains in the map for the unsupported-call diagnostic even
// when its constructor declares an initialization callback not yet lowered.
type ModelColumns = crate::det::HashMap<ClassId, CreationModel>;

struct CreationModel {
    fields: Option<crate::det::HashMap<Symbol, Ty>>,
    foreign_keys: crate::det::HashMap<Symbol, Symbol>,
    primary_key: Symbol,
    /// The has_many associations, its own and those it inherits, and the columns each gives its record: the owner's key and
    /// what its scope says. `None` where the runtime does not make the record so: a scope that says more than literal
    /// attributes, a `through:` that runs no plain join (`ingest::has_many_hold::plain_join`).
    lists: crate::det::HashMap<Symbol, Option<Vec<Symbol>>>,
    initialization_hook: bool,
    /// The hook is only this model's own callbacks, which its synthesized
    /// `initialize` lets a caller defer (`DEFER_INITIALIZE_CALLBACKS`).
    deferred_hook: bool,
}

fn hook_flags(models: &[crate::dialect::Model], model: &crate::dialect::Model) -> (bool, bool, bool) {
    let initialization_hook = std::iter::successors(Some(model), |model| {
        model.parent.as_ref().and_then(|parent| models.iter().find(|m| &m.name == parent))
    }).take(models.len()).any(|model| model.body.iter().any(|item| match item {
        crate::dialect::ModelBodyItem::Method { method, .. } =>
            method.receiver == crate::dialect::MethodReceiver::Instance
                && matches!(method.name.as_str(), "initialize" | "after_initialize"),
        crate::dialect::ModelBodyItem::Callback { callback, .. } =>
            callback.hook == crate::dialect::CallbackHook::AfterInitialize,
        crate::dialect::ModelBodyItem::Unknown { expr, .. } => matches!(&*expr.node,
            ExprNode::Send { recv: None, method, .. } if method.as_str() == "after_initialize"),
        _ => false,
    }));
    let own_hook = crate::lower::model_to_library::schema::model_declares_after_initialize(model);
    let defines = |model: &crate::dialect::Model, name: &str| model.body.iter().any(|item| matches!(item,
        crate::dialect::ModelBodyItem::Method { method, .. }
            if method.receiver == crate::dialect::MethodReceiver::Instance && method.name.as_str() == name));
    // Not a private or protected `def after_initialize`: the factory calls the hook on the record from the caller's scope, which both refuse.
    let private_hook = |model: &crate::dialect::Model| model.body.iter().any(|item| matches!(item,
        crate::dialect::ModelBodyItem::Method { method, .. }
            if method.receiver == crate::dialect::MethodReceiver::Instance && method.name.as_str() == "after_initialize"
                && method.visibility != crate::dialect::MethodVisibility::Public));
    // An abstract class's callback runs where the model's own does, and can wait as that one.
    let marked = model.runs_after_initialize;
    let other_hook = defines(model, "initialize") || private_hook(model)
        || crate::lower::model_to_library::schema::ancestors(models, model).any(|ancestor| defines(ancestor, "initialize")
            || if marked { private_hook(ancestor) } else { crate::lower::model_to_library::schema::model_declares_after_initialize(ancestor) });
    (initialization_hook, other_hook, own_hook)
}

/// Whether the callbacks the model runs on initialization are only its own, which its synthesized `initialize` lets a
/// caller run later ([`DEFER_INITIALIZE_CALLBACKS`](super::model_to_library::schema::DEFER_INITIALIZE_CALLBACKS)).
pub(crate) fn defers_initialize_callbacks(models: &[crate::dialect::Model], model: &crate::dialect::Model) -> bool {
    matches!(hook_flags(models, model), (_, false, true))
}

pub(crate) fn deferring_models(app: &App) -> crate::det::HashSet<ClassId> {
    app.models.iter().filter(|model| defers_initialize_callbacks(&app.models, model)).map(|model| model.name.clone()).collect()
}

/// What is known of a second argument to `new`, for the models that defer and the classes below them.
#[derive(Default)]
pub(crate) struct FlagTakers {
    /// The constructor is the one this compiler writes, and takes the flag.
    pub(crate) takes: crate::det::HashSet<ClassId>,
    /// It does not, or the app's `new` or `initialize` has no room for it.
    pub(crate) refuses: crate::det::HashSet<ClassId>,
}

pub(crate) fn flag_takers(app: &App) -> FlagTakers {
    use crate::analyze::forwarding::ConstructorContract;
    use crate::dialect::MethodReceiver;
    let mut out = FlagTakers { takes: deferring_models(app), refuses: Default::default() };
    if out.takes.is_empty() {
        return out;
    }
    let constructors = crate::analyze::forwarding::constructor_contracts(app);
    for model in &app.models {
        if matches!(constructors.get(&model.name), Some(ConstructorContract::CustomNew(Some(new))) if !takes_two(new)) {
            out.takes.remove(&model.name);
            out.refuses.insert(model.name.clone());
        }
    }
    loop {
        let known = out.takes.len() + out.refuses.len();
        for lc in &app.library_classes {
            if out.takes.contains(&lc.name) || out.refuses.contains(&lc.name) {
                continue;
            }
            let Some(parent) = &lc.parent else { continue };
            let own = |name: &str| lc.methods().find(|m| m.receiver == MethodReceiver::Instance && m.name.as_str() == name);
            // The constructor `sti_subclass_callbacks` wrote, in the class or one above it.
            let written = own("initialize").filter(|m| m.name_span.is_synthetic());
            let flagged = written.is_some_and(takes_the_flag)
                || matches!(constructors.get(&lc.name), Some(ConstructorContract::Initialize(m)) if takes_the_flag(m));
            let refuses = match (written, constructors.get(&lc.name)) {
                (Some(_), _) => !flagged,
                (None, Some(ConstructorContract::CustomNew(Some(m)) | ConstructorContract::Initialize(m))) => !takes_two(m),
                (None, _) => own("initialize").is_some_and(|m| !takes_two(m)),
            };
            let plain = flagged || (written.is_none() && !constructors.contains_key(&lc.name));
            if refuses && (out.takes.contains(parent) || out.refuses.contains(parent)) {
                out.refuses.insert(lc.name.clone());
            // Not a method of the subclass's in the hook's place, which Rails never calls.
            } else if plain && out.takes.contains(parent) && own("after_initialize").is_none() {
                out.takes.insert(lc.name.clone());
            }
        }
        if out.takes.len() + out.refuses.len() == known {
            return out;
        }
    }
}

/// Whether it is the constructor `sti_subclass_callbacks` writes, which takes `DEFER_INITIALIZE_CALLBACKS`.
fn takes_the_flag(method: &crate::dialect::MethodDef) -> bool {
    method.name.as_str() == "initialize"
        && method.name_span.is_synthetic()
        && method.params.iter().any(|p| p.name.as_str() == crate::lower::model_to_library::schema::DEFER_INITIALIZE_CALLBACKS)
}

/// Whether a `new` or `initialize` can be called with a second argument.
fn takes_two(method: &crate::dialect::MethodDef) -> bool {
    method.params.iter().any(|p| p.forwarding || (p.rest && !p.keyword)) || method.params.iter().filter(|p| !p.keyword).count() > 1
}

/// What the lookups are given where the target has the runtime `Relation`.
#[derive(Default)]
struct Callbacks {
    /// It has.
    relation: bool,
    /// The classes with such a callback: `new` is given the attributes, which it reads.
    classes: crate::det::HashSet<ClassId>,
    /// The `belongs_to` names, by class, a relation gives no new record as Rails does: another column than the primary key
    /// is the key.
    other_keys: crate::det::HashSet<(ClassId, Symbol)>,
}

impl Callbacks {
    /// Whether `model`'s class has such a callback.
    fn run_for(&self, model: &Expr) -> bool {
        named_class(model).is_some_and(|class| self.classes.contains(&class))
    }

    /// Whether the call is a `where(..).first_or_*` left to the runtime relation, which knows the conditions Rails does
    /// not give a new record: a list, a range.
    fn to_runtime(&self, e: &Expr) -> bool {
        let ExprNode::Send { recv: Some(relation), .. } = &*e.node else { return false };
        let ExprNode::Send { recv: Some(model), args, .. } = &*relation.node else { return false };
        let Some(ExprNode::Hash { entries, .. }) = args.first().map(|arg| &*arg.node) else { return false };
        let Some(class) = named_class(model) else { return false };
        self.relation
            && claims(e).is_some()
            && !entries.iter().any(|(key, _)| matches!(&*key.node, ExprNode::Lit { value: Literal::Sym { value } }
                if self.other_keys.contains(&(class.clone(), value.clone()))))
    }
}

fn named_class(model: &Expr) -> Option<ClassId> {
    let ExprNode::Const { path } = &*model.node else { return None };
    Some(ClassId(Symbol::from(path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"))))
}

/// Whether the association's key holds another column of the target than its primary key.
fn holds_another_column(app: &App, target: &ClassId, primary_key: Option<&Symbol>) -> bool {
    super::scope_chain::association_primary_key(&app.models, target, primary_key)
        != super::scope_chain::association_primary_key(&app.models, target, None)
}

/// `Callbacks::other_keys`: each class's own associations and those it inherits, the nearest of a name.
fn other_keys(app: &App) -> crate::det::HashSet<(ClassId, Symbol)> {
    let models: crate::det::HashMap<&ClassId, &crate::dialect::Model> = app.models.iter().map(|model| (&model.name, model)).collect();
    let parents: crate::det::HashMap<&ClassId, &ClassId> = app.library_classes.iter().map(|lc| (&lc.name, lc.parent.as_ref()))
        .chain(app.models.iter().map(|model| (&model.name, model.parent.as_ref())))
        .filter_map(|(name, parent)| Some((name, parent?)))
        .collect();
    let mut out = crate::det::HashSet::default();
    for class in app.models.iter().map(|model| &model.name).chain(app.library_classes.iter().map(|lc| &lc.name)) {
        let mut named = crate::det::HashSet::default();
        let associations = std::iter::successors(Some(class), |id| parents.get(id).copied())
            .take(parents.len() + 1)
            .filter_map(|id| models.get(&id).copied())
            .flat_map(|model| model.associations())
            .filter(|assoc| named.insert(assoc.name()));
        for assoc in associations {
            if let crate::dialect::Association::BelongsTo { name, target, polymorphic: false, primary_key: Some(primary_key), .. } = assoc
                && holds_another_column(app, target, Some(primary_key))
            {
                out.insert((class.clone(), name.clone()));
            }
        }
    }
    out
}

pub fn apply_first_or_create_lowering(app: &mut App, runtime_relation: bool) -> Vec<crate::diagnostic::Diagnostic> {
    let mut callbacks = Callbacks::default();
    if runtime_relation {
        let FlagTakers { takes, refuses } = flag_takers(app);
        callbacks.classes.extend(takes.into_iter().chain(refuses));
        callbacks.other_keys = other_keys(app);
        callbacks.relation = true;
    }
    let models = app.models.iter().map(|model| {
        let primary_key = model.primary_key.clone().unwrap_or_else(|| Symbol::from("id"));
        let mut fields: crate::det::HashMap<_, _> = model.attributes.fields.iter().filter(|(key, _)| **key != primary_key)
            .map(|(key, ty)| (key.clone(), ty.clone())).collect();
        let mut foreign_keys = crate::det::HashMap::default();
        for assoc in model.associations() {
            // Not one whose key holds another column of the target than its primary key: the lookup reads a record by that.
            if let crate::dialect::Association::BelongsTo { name, target, foreign_key, polymorphic: false, primary_key, .. } = assoc {
                if holds_another_column(app, target, primary_key.as_ref()) {
                    continue;
                }
                fields.insert(name.clone(), Ty::Class { id: target.clone(), args: vec![].into() });
                foreign_keys.insert(name.clone(), foreign_key.clone());
            }
        }
        let unsupported_initializer = model.body.iter().any(|item| matches!(item,
            crate::dialect::ModelBodyItem::Unknown { expr, .. }
                if matches!(&*expr.node, ExprNode::Send { recv: None, method, block: None, .. }
                    if method.as_str() == "after_initialize")
                    && !(model.runs_after_initialize && crate::lower::model_to_library::markers::block_callback_shape(expr).is_some())));
        let (initialization_hook, other_hook, own_hook) = hook_flags(&app.models, model);
        let mut lists = crate::det::HashMap::default();
        for class in lineage(&app.models, model).collect::<Vec<_>>().into_iter().rev() {
            for assoc in class.associations() {
                let crate::dialect::Association::HasMany { name, foreign_key, through, scope, as_interface, .. } = assoc else { continue };
                let named = |key: &Expr| match &*key.node {
                    ExprNode::Lit { value: Literal::Sym { value } } => Some(value.clone()),
                    _ => None,
                };
                let scoped: Option<Vec<Symbol>> = match scope {
                    Some(scope) => create_scope_entries(scope).and_then(|entries| entries.iter().map(|(key, _)| named(key)).collect()),
                    None => Some(Vec::new()),
                };
                let own = match through {
                    Some(_) => plain_join(&app.models, model, assoc).map(|_| Vec::new()),
                    None => {
                        let of_owner = as_interface.iter().map(|interface| Symbol::from(format!("{interface}_type")));
                        Some(of_owner.chain([foreign_key.clone()]).collect())
                    }
                };
                let keys = own.zip(scoped).map(|(own, scoped): (Vec<Symbol>, _)| own.into_iter().chain(scoped).collect());
                lists.insert(name.clone(), keys);
            }
        }
        (model.name.clone(), CreationModel {
            fields: (!unsupported_initializer).then_some(fields), foreign_keys, primary_key, lists, initialization_hook,
            deferred_hook: own_hook && !other_hook,
        })
    }).collect();
    let mut diagnostics = Vec::new();
    let claim = |owner: Option<&ClassId>, body: &mut Expr, diagnostics: &mut Vec<crate::diagnostic::Diagnostic>| {
        // A one-statement method body is not a Seq, so the statement
        // walk below never saw it — lobsters'
        // `def find_or_initialize_domain; @domain = Domain
        // .find_or_initialize_by(…); end`. Give it one to stand in.
        if is_claimable_stmt(body, &callbacks) || scoped_statement_model(body, &models).is_some() {
            let stmt = body.clone();
            *body = Expr::new(stmt.span, ExprNode::Seq { exprs: vec![stmt] });
        }
        rewrite(body, &models, &callbacks);
        ledger_scoped_creations(body, owner, &models, diagnostics);
    };
    super::for_each_owned_hook_body(app, &mut |owner, body| claim(owner, body, &mut diagnostics));
    let mut in_tests = Vec::new();
    super::for_each_test_body(app, &mut |body| claim(None, body, &mut in_tests));
    // A test's own call refuses no app.
    diagnostics.extend(in_tests.into_iter().map(|d| crate::diagnostic::Diagnostic { severity: crate::diagnostic::Severity::Warning, ..d }));
    diagnostics
}

fn is_claimable_stmt(e: &Expr, callbacks: &Callbacks) -> bool {
    match &*e.node {
        ExprNode::Send { .. } => claimed(e, callbacks).is_some(),
        ExprNode::Assign { value, .. } => claimed(value, callbacks).is_some(),
        _ => false,
    }
}

fn rewrite(expr: &mut Expr, models: &ModelColumns, callbacks: &Callbacks) {
    // A one-statement branch is a statement position too. Give the inline
    // statements a Seq just as a one-statement method body gets above.
    let wrap = |body: &mut Expr| {
        if is_claimable_stmt(body, callbacks) || scoped_statement_model(body, models).is_some() {
            let stmt = body.clone();
            *body = Expr::new(stmt.span, ExprNode::Seq { exprs: vec![stmt] });
        }
    };
    match &mut *expr.node {
        ExprNode::If { then_branch, else_branch, .. } => {
            wrap(then_branch);
            wrap(else_branch);
        }
        ExprNode::BeginRescue { body, rescues, else_branch, ensure, .. } => {
            for body in std::iter::once(body).chain(rescues.iter_mut().map(|r| &mut r.body))
                .chain(else_branch.as_deref_mut()).chain(ensure.as_deref_mut()) {
                wrap(body);
            }
        }
        _ => {}
    }
    expr.node.for_each_child_mut(&mut |child| rewrite(child, models, callbacks));
    let ExprNode::Seq { exprs } = &mut *expr.node else { return };
    for e in exprs {
        if let Some(model) = scoped_statement_model(e, models) {
            let (send, target) = match &*e.node {
                ExprNode::Assign { target, value } => (value, Some(target.clone())),
                _ => (&*e, None),
            };
            let mut statements = inline_scoped_creation(send, model.clone(), &models[&model].foreign_keys, models[&model].deferred_hook);
            if let Some(target) = target {
                let record = statements.pop().expect("record result");
                statements.push(Expr::new(e.span, ExprNode::Assign { target, value: record }));
            }
            *e.node = ExprNode::Seq { exprs: statements };
            e.ty = None;
            continue;
        }
        // A refused non-bang call must not reach the older first_or_create
        // expansion through as_where_first and lose the same predicates.
        let send = match &*e.node {
            ExprNode::Assign { value, .. } => value,
            _ => &*e,
        };
        if scoped_creation_refusal(send, models).is_some() {
            continue;
        }
        // A bare call keeps its value via a trailing `_rec` read; an
        // assign statement rebuilds as inline + `target = _rec` (the
        // whole STATEMENT becomes the Seq — a Seq must never land in
        // the assign's value slot, the emitter renders that broken).
        let (save, reassign, send_expr) = match &*e.node {
            ExprNode::Send { .. } => match claimed(e, callbacks) {
                Some((save, e)) => (save, None, e),
                None => continue,
            },
            ExprNode::Assign { target, value } => match claimed(value, callbacks) {
                Some((save, value)) => (save, Some(target.clone()), value),
                None => continue,
            },
            _ => continue,
        };
        let mut stmts = inline(&send_expr, save, callbacks);
        let span = send_expr.span;
        let rec_read = Expr::new(span, ExprNode::Var { id: VarId(0), name: Symbol::from("_rec") });
        stmts.push(match reassign {
            None => rec_read,
            Some(target) => Expr::new(span, ExprNode::Assign { target, value: rec_read }),
        });
        *e.node = ExprNode::Seq { exprs: stmts };
        e.ty = None;
    }
}

/// `Model.find_or_initialize_by(h)` IS `Model.where(h).first_or_initialize`
/// (and `find_or_create_by` the `_create` twin) — Rails defines them
/// that way. Restated in that shape so one inline serves all four;
/// anything else comes back unchanged. Const receivers only: an
/// association receiver keeps the runtime `Relation#find_or_create_by`,
/// whose scope merge is the point (campfire's `user.searches`).
fn as_where_first(e: &Expr) -> Expr {
    let ExprNode::Send { recv: Some(model), method, args, block: None, .. } = &*e.node else {
        return e.clone();
    };
    let first_or = match method.as_str() {
        "find_or_initialize_by" => "first_or_initialize",
        "find_or_create_by" => "first_or_create",
        _ => return e.clone(),
    };
    if args.len() != 1 || !matches!(&*model.node, ExprNode::Const { .. }) {
        return e.clone();
    }
    let mut where_send = Expr::new(
        e.span,
        ExprNode::Send {
            recv: Some(model.clone()),
            method: Symbol::from("where"),
            args: args.clone(),
            block: None,
            parenthesized: true,
        },
    );
    if let ExprNode::Const { path } = &*model.node {
        where_send.ty = Some(Ty::Relation {
            of: ClassId(Symbol::from(
                path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"),
            )),
        });
    }
    Expr::new(
        e.span,
        ExprNode::Send {
            recv: Some(where_send),
            method: Symbol::from(first_or),
            args: vec![],
            block: None,
            parenthesized: false,
        },
    )
}

/// A condition value is evaluated twice (query, then seed), so it must
/// be a pure read — or a literal-keyed index on one, the shape a
/// controller's `params[:id]` takes.
fn seedable(v: &Expr) -> bool {
    if super::case_lambda::is_pure_read(v) {
        return true;
    }
    matches!(
        &*v.node,
        ExprNode::Send { recv: Some(r), method, args, block: None, .. }
            if method.as_str() == "[]"
                && args.len() == 1
                && matches!(&*args[0].node, ExprNode::Lit { .. })
                && super::case_lambda::is_pure_read(r)
    )
}

/// Does this Send match the claimable shape? Returns `Some(save)` —
/// whether the built record saves (`first_or_create`) or stays
/// unsaved (`first_or_initialize`).
fn claims(e: &Expr) -> Option<bool> {
    let ExprNode::Send { recv: Some(r), method, args, block: None, .. } = &*e.node else {
        return None;
    };
    let save = match method.as_str() {
        "first_or_create" => true,
        "first_or_initialize" => false,
        _ => return None,
    };
    if !args.is_empty() {
        return None;
    }
    let ExprNode::Send { recv: Some(model), method: wm, args: wargs, block: None, .. } = &*r.node
    else {
        return None;
    };
    if wm.as_str() != "where" || wargs.len() != 1 || !matches!(&*model.node, ExprNode::Const { .. })
    {
        return None;
    }
    let ExprNode::Hash { entries, .. } = &*wargs[0].node else { return None };
    let ok = !entries.is_empty()
        && entries.iter().all(|(k, v)| {
            matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { .. } })
                && seedable(v)
        });
    ok.then_some(save)
}

/// The call as `inline` takes it, and whether the record saves.
fn claimed(e: &Expr, callbacks: &Callbacks) -> Option<(bool, Expr)> {
    if callbacks.to_runtime(e) {
        return None;
    }
    let e = as_where_first(e);
    claims(&e).map(|save| (save, e))
}

fn inline(e: &Expr, save: bool, callbacks: &Callbacks) -> Vec<Expr> {
    let span = e.span;
    let ExprNode::Send { recv: Some(r), .. } = &*e.node else { unreachable!() };
    let ExprNode::Send { recv: Some(model), args: wargs, .. } = &*r.node else { unreachable!() };
    let ExprNode::Hash { entries, .. } = &*wargs[0].node else { unreachable!() };

    // This runs after analysis, so the nodes it builds are typed here
    // or not at all — and an untyped send on a typed receiver is what
    // the diagnostics walk reports as a dispatch failure (`no known
    // method \`new\` on ReadRibbon`). The model is known by construction.
    let ExprNode::Const { path } = &*model.node else { unreachable!() };
    let record = Ty::Class {
        id: ClassId(Symbol::from(
            path.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("::"),
        )),
        args: vec![].into(),
    };
    let typed = |mut e: Expr, ty: Ty| {
        e.ty = Some(ty);
        e
    };
    let rec = |()| {
        typed(Expr::new(span, ExprNode::Var { id: VarId(0), name: Symbol::from("_rec") }), record.clone())
    };
    let send = |recv: Expr, m: &str| {
        let ty = match m {
            "first" => Ty::Union { variants: vec![record.clone(), Ty::Nil].into() },
            "new" => record.clone(),
            _ => Ty::Bool,
        };
        typed(
            Expr::new(
                span,
                ExprNode::Send {
                    recv: Some(recv),
                    method: Symbol::from(m),
                    args: vec![],
                    block: None,
                    parenthesized: false,
                },
            ),
            ty,
        )
    };

    let find = Expr::new(
        span,
        ExprNode::Assign {
            target: LValue::Var { id: VarId(0), name: Symbol::from("_rec") },
            value: send(r.clone(), "first"),
        },
    );

    let at_once = callbacks.run_for(model);
    let mut new = send(model.clone(), "new");
    if at_once && let ExprNode::Send { args, parenthesized, .. } = &mut *new.node {
        let mut attributes = wargs[0].clone();
        if let ExprNode::Hash { kwargs, .. } = &mut *attributes.node {
            *kwargs = false;
        }
        args.push(attributes);
        *parenthesized = true;
    }
    let mut build = vec![Expr::new(
        span,
        ExprNode::Assign {
            target: LValue::Var { id: VarId(0), name: Symbol::from("_rec") },
            value: new,
        },
    )];
    for (k, v) in entries.iter().filter(|_| !at_once) {
        let ExprNode::Lit { value: Literal::Sym { value: name } } = &*k.node else {
            unreachable!()
        };
        build.push(Expr::new(
            span,
            ExprNode::Assign {
                target: LValue::Attr { recv: rec(()), name: name.clone() },
                value: v.clone(),
            },
        ));
    }
    if save {
        build.push(send(rec(()), "save"));
    }

    let guard = Expr::new(
        span,
        ExprNode::If {
            cond: send(rec(()), "nil?"),
            then_branch: Expr::new(span, ExprNode::Seq { exprs: build }),
            else_branch: Expr::new(span, ExprNode::Lit { value: Literal::Nil }),
        },
    );
    vec![find, guard]
}

/// Find-or-create blocks follow the same concrete call-site rule as
/// `create_block`: a generic inherited yield would erase the model's type.
/// Query with literal or blockless variable conditions, initialize only the miss branch,
/// and return the record independently of the block's result.
fn scoped_creation_model(e: &Expr, models: &ModelColumns) -> Option<ClassId> {
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*e.node else {
        return None;
    };
    if !matches!(method.as_str(), "find_or_create_by" | "find_or_create_by!")
        || args.len() != 1 || creation_pairs(&args[0]).is_none()
        || scoped_creation_refusal(e, models).is_some()
        || !match block.as_ref().map(|block| &*block.node) {
            None => true,
            Some(ExprNode::Lambda { params, rest_param: None, extra_params, block_param: None, body, .. }) =>
                params.len() == 1 && extra_params.is_empty() && !has_block_control_flow(body) && !has_other_local_assignment(body, &params[0]),
            _ => false,
        }
    {
        return None;
    }
    let (id, scope) = scope_literals(recv)?;
    let columns = models.get(&id)?.fields.as_ref()?;
    let scope_fits = scope.iter()
        .all(|(key, value)| columns.get(key).is_some_and(|ty| literal_fits(value, ty)));
    let conditions_fit = creation_pairs(&args[0])?.iter().all(|(key, value)| {
        columns.get(key).is_some_and(|ty| match &*value.node {
            ExprNode::Lit { .. } => literal_fits(value, ty),
            _ => true, // creation_pairs admits only variable reads here
        })
    });
    (scope_fits && conditions_fit).then_some(id)
}

/// Renaming two keys to one Hash key would lose a lookup predicate. Keeping
/// both attributes also needs Rails' ordered assignment during construction.
/// A block must run inside initialize, before its callbacks, rather than
/// after the fully initialized record returned by this factory's `new`.
fn scoped_creation_refusal(e: &Expr, models: &ModelColumns) -> Option<String> {
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*e.node else { return None; };
    if !matches!(method.as_str(), "find_or_create_by" | "find_or_create_by!") { return None; }
    let (id, _) = scope_literals(recv)?;
    let model = models.get(&id)?;
    let conditions = creation_pairs(args.first()?)?;
    let mut columns = crate::det::HashSet::default();
    for (key, _) in conditions {
        let column = model.foreign_keys.get(&key).unwrap_or(&key);
        if !columns.insert(column.clone()) {
            return Some(format!("multiple conditions resolve to `{column}`; lookup predicates and constructor assignment order cannot be preserved by this factory"));
        }
    }
    // Variable conditions too: the inlined block runs after `new` and before `save`, where Rails' does, as long as no
    // initialization callback would run between them (below), and a block body assigns no local (admission).
    if block.is_some() {
        if model.initialization_hook && !model.deferred_hook {
            return Some("creation block must run inside initialize before initialization callbacks; this factory calls new before the block".to_string());
        }
    }
    None
}

/// A method call can have side effects even with no arguments. Only literals
/// and variable reads can be reused for the lookup and constructor. The
/// literal-only scope gate stays separate: arrays, ranges and arbitrary
/// relation predicates cannot become constructor attributes.
fn creation_pairs(hash: &Expr) -> Option<Vec<(Symbol, Expr)>> {
    let ExprNode::Hash { entries, .. } = &*hash.node else { return None; };
    entries.iter().map(|(key, value)| {
        let ExprNode::Lit { value: Literal::Sym { value: key } } = &*key.node else { return None; };
        matches!(&*value.node, ExprNode::Lit { .. } | ExprNode::Var { .. } | ExprNode::Ivar { .. })
            .then(|| (key.clone(), value.clone()))
    }).collect()
}

fn scalar_pairs(hash: &Expr) -> Option<Vec<(Symbol, Expr)>> {
    let ExprNode::Hash { entries, .. } = &*hash.node else { return None; };
    entries.iter().map(|(key, value)| {
        let ExprNode::Lit { value: Literal::Sym { value: key } } = &*key.node else { return None; };
        matches!(&*value.node, ExprNode::Lit { value: Literal::Nil | Literal::Bool { .. }
            | Literal::Int { .. } | Literal::Float { .. } | Literal::Str { .. } })
            .then(|| (key.clone(), value.clone()))
    }).collect()
}

// Only the syntactic scalar-equality subset is claimed here. A general
// relation loses its predicates when materialized, and a named scope or
// association needs scope metadata this pass does not have.
fn scope_literals(expr: &Expr) -> Option<(ClassId, Vec<(Symbol, Expr)>)> {
    match &*expr.node {
        ExprNode::Const { path } => Some((ClassId(Symbol::from(
            path.iter().map(|part| part.as_str()).collect::<Vec<_>>().join("::"))), vec![])),
        ExprNode::Send { recv: Some(recv), method, args, block: None, .. }
            if method.as_str() == "where" && args.len() == 1 => {
            let (model, mut pairs) = scope_literals(recv)?;
            pairs.extend(scalar_pairs(&args[0])?);
            Some((model, pairs))
        }
        _ => None,
    }
}

fn has_model_root(e: &Expr, models: &ModelColumns) -> bool {
    match &*e.node {
        ExprNode::Const { path } => models.contains_key(&ClassId(Symbol::from(
            path.iter()
                .map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join("::"),
        ))),
        ExprNode::Send { recv: Some(recv), method, .. }
            if matches!(method.as_str(), "where" | "not" | "order" | "limit" | "offset" | "includes" | "preload" | "distinct") => has_model_root(recv, models),
        _ => false,
    }
}

fn inline_scoped_creation(
    e: &Expr,
    model_id: ClassId,
    foreign_keys: &crate::det::HashMap<Symbol, Symbol>,
    deferred_hook: bool,
) -> Vec<Expr> {
    let span = e.span;
    let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*e.node else { unreachable!() };
    let record_ty = Ty::Class { id: model_id.clone(), args: vec![].into() };
    let relation_ty = Ty::Relation { of: model_id.clone() };
    let typed = |mut value: Expr, ty: Ty| { value.ty = Some(ty); value };
    let record = || typed(Expr::new(span, ExprNode::Var {
        id: VarId(0), name: Symbol::from(format!("_find_or_create_record_{}", span.start)),
    }), record_ty.clone());
    let assign = |target: Expr, value: Expr| {
        let ExprNode::Var { id, name } = *target.node else { unreachable!() };
        Expr::new(span, ExprNode::Assign { target: LValue::Var { id, name }, value })
    };
    let send = |receiver: Expr, name: &str, args: Vec<Expr>, ty: Ty| typed(Expr::new(span,
        ExprNode::Send { recv: Some(receiver), method: Symbol::from(name), args,
            block: None, parenthesized: true }), ty);
    let model = typed(Expr::new(span, ExprNode::Const {
        path: model_id.0.as_str().split("::").map(Symbol::from).collect(),
    }), record_ty.clone());
    let seed = typed(Expr::new(span, ExprNode::Send {
        recv: Some(Expr::new(span, ExprNode::Const {
            path: vec![Symbol::from("ActiveRecord"), Symbol::from("Relation")],
        })), method: Symbol::from("new"), args: vec![model.clone()],
        block: None, parenthesized: true,
    }), relation_ty.clone());
    let mut relation = recv.clone();
    seed_model_root(&mut relation, &model_id, &seed, &relation_ty);
    // The lookup reads foreign-key columns; construction keeps the public
    // association names so its writers and initialization callbacks run.
    // Admission rejects colliding resolved keys before constructing this Hash.
    let mut query_args = args.clone();
    let ExprNode::Hash { entries, .. } = &mut *query_args[0].node else { unreachable!() };
    for (key, _) in entries {
        let ExprNode::Lit { value: Literal::Sym { value: name } } = &mut *key.node else { unreachable!() };
        if let Some(foreign_key) = foreign_keys.get(name) {
            *name = foreign_key.clone();
        }
    }
    let find = send(relation, "find_by", query_args,
        Ty::Union { variants: vec![record_ty.clone(), Ty::Nil].into() });
    let (_, scope_pairs) = scope_literals(recv).expect("admitted literal scope");
    let mut pairs = Vec::new();
    for (key, value) in scope_pairs.into_iter().chain(creation_pairs(&args[0]).expect("admitted creation conditions")) {
        pairs.retain(|(existing, _)| existing != &key);
        pairs.push((key, value));
    }
    let value_ty = pairs.iter().filter_map(|(_, value)| value.ty.clone()).fold(Ty::Bottom, crate::analyze::union_of);
    let attributes = typed(Expr::new(span, ExprNode::Hash {
        entries: pairs.into_iter().map(|(key, value)| {
            (typed(Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: key } }), Ty::Sym), value)
        }).collect(), kwargs: false,
    }), Ty::Hash { key: std::sync::Arc::new(Ty::Sym), value: std::sync::Arc::new(value_ty) });
    // Not `new` with the block: Rails yields the record before its initialization callbacks, and a block cannot reach
    // `new` on every target, so the callbacks wait for the block and run after it.
    let defer = block.is_some() && deferred_hook;
    let mut new_args = vec![attributes];
    if defer {
        new_args.push(typed(Expr::new(span, ExprNode::Lit { value: Literal::Bool { value: true } }), Ty::Bool));
    }
    let mut initialize = vec![assign(record(), send(model, "new", new_args, record_ty.clone()))];
    if let Some(block) = block {
        let ExprNode::Lambda { extra_params, params, body, .. } = &*block.node else { unreachable!() };
        if !extra_params.is_empty() {
            unreachable!()
        }
        let block_id = super::create_block::find_var_id(body, &params[0]).unwrap_or(VarId(0));
        let block_name = Symbol::from(format!("_find_or_create_block_record_{}", span.start));
        let block_var = typed(Expr::new(span, ExprNode::Var { id: block_id, name: block_name.clone() }), record_ty.clone());
        let mut block_body = body.clone();
        rename_block_param(&mut block_body, block_id, &params[0], &block_name);
        initialize.push(assign(block_var, record()));
        initialize.push(block_body);
    }
    if defer {
        initialize.push(send(record(), "after_initialize", vec![], Ty::Nil));
    }
    initialize.push(send(record(), if method.as_str().ends_with('!') { "save!" } else { "save" }, vec![], Ty::Bool));
    let branch = Expr::new(span, ExprNode::If {
        cond: send(record(), "nil?", vec![], Ty::Bool),
        then_branch: Expr::new(span, ExprNode::Seq { exprs: initialize }),
        else_branch: Expr::new(span, ExprNode::Lit { value: Literal::Nil }),
    });
    vec![assign(record(), find), branch, record()]
}

fn scoped_statement_model(
    e: &Expr,
    models: &ModelColumns,
) -> Option<ClassId> {
    match &*e.node {
        ExprNode::Assign { target: LValue::Var { .. } | LValue::Ivar { .. }, value } => scoped_creation_model(value, models),
        ExprNode::Assign { .. } => None,
        _ => scoped_creation_model(e, models),
    }
}

/// Whether the call left as written is the runtime's `Relation#find_or_create_by(!)`, answering as Rails does: the
/// conditions evaluated once, an association key looked up by its column (`scope_chain::keyed_find_or`), the block handed
/// the record before it is saved.
fn runtime_answers(e: &Expr, owner: Option<&ClassId>, models: &ModelColumns) -> bool {
    let ExprNode::Send { recv: Some(recv), method: _, args, block, .. } = &*e.node else { return false };
    let mut owner_keys: Vec<Symbol> = Vec::new();
    let id = match (recv.ty.as_ref(), &*recv.node) {
        (_, ExprNode::Const { path }) => ClassId(Symbol::from(path.iter().map(|p| p.as_str()).collect::<Vec<_>>().join("::"))),
        (Some(Ty::Relation { of }), _) => {
            match list_keys(recv, owner, models) {
                Some(None) => return false,
                Some(Some(keys)) => owner_keys = keys,
                None => {}
            }
            of.clone()
        }
        // Not any Array of records: one that is no association's reader, nor a scope of one, has no such method.
        (Some(Ty::Array { elem }), _) => {
            let Ty::Class { id, .. } = &**elem else { return false };
            let Some(Some(keys)) = list_keys(recv, owner, models) else { return false };
            owner_keys = keys;
            id.clone()
        }
        _ => return false,
    };
    // `create_with` is the CRuby overlay's alone.
    if chain_calls(recv, "create_with") {
        return false;
    }
    let Some(model) = models.get(&id) else { return false };
    let Some(columns) = model.fields.as_ref() else { return false };
    let [arg] = args.as_slice() else { return false };
    let ExprNode::Hash { entries, .. } = &*arg.node else { return false };
    let mut seen = crate::det::HashSet::default();
    let keys_fit = entries.iter().all(|(key, _)| {
        let ExprNode::Lit { value: Literal::Sym { value: key } } = &*key.node else { return false };
        let column = model.foreign_keys.get(key).unwrap_or(key);
        // Not the owner's own key: Rails gives the record the list's owner whatever the condition says.
        (columns.contains_key(key) || *key == model.primary_key) && !owner_keys.contains(column) && seen.insert(column.clone())
    });
    keys_fit
        && match block.as_ref().map(|block| &*block.node) {
            None => true,
            // Rails yields before the initialization callbacks; the runtime's `new` has run them by then.
            Some(ExprNode::Lambda { params, rest_param: None, extra_params, block_param: None, body, .. }) =>
                params.len() <= 1 && extra_params.is_empty() && !model.initialization_hook && !leaves_block(body)
                    // Rails gives the record the list's owner again before it is saved, whatever the block wrote.
                    && !writes_attribute(body, &|name| owner_keys.contains(model.foreign_keys.get(name).unwrap_or(name)))
                    && !params.first().is_some_and(|param| rebinds(body, param)),
            _ => false,
        }
}

/// Of the calls `runtime_answers` leaves, those no strict target has been shown to compile.
pub(crate) fn needs_ruby_runtime(e: &Expr, is_model: &dyn Fn(&ClassId) -> bool) -> bool {
    let ExprNode::Send { recv: Some(recv), method, block, .. } = &*e.node else { return false };
    fn on_model_chain(e: &Expr) -> bool {
        matches!(&*e.node, ExprNode::Send { recv: Some(recv), .. } if matches!(&*recv.node, ExprNode::Const { .. }) || on_model_chain(recv))
    }
    matches!(method.as_str(), "find_or_create_by" | "find_or_create_by!")
        && (block.is_some() || method.as_str() == "find_or_create_by!" || on_model_chain(recv))
        && match (recv.ty.as_ref(), &*recv.node) {
            (_, ExprNode::Const { path }) => is_model(&ClassId(Symbol::from(path.iter().map(|p| p.as_str()).collect::<Vec<_>>().join("::")))),
            (Some(Ty::Relation { .. }), _) => true,
            (Some(Ty::Array { elem }), _) => matches!(&**elem, Ty::Class { id, .. } if is_model(id)),
            _ => false,
        }
}

/// The columns the has_many `e` reads, itself or under a scope, gives its record: of each it may be, where the owner's class
/// is not known. `Some(None)` for one whose record the runtime does not make, `None` where `e` reads no has_many.
/// `owner` is the class whose body `e` stands in.
fn list_keys(e: &Expr, owner: Option<&ClassId>, models: &ModelColumns) -> Option<Option<Vec<Symbol>>> {
    let ExprNode::Send { recv, method, args, block: None, .. } = &*e.node else { return None };
    if args.is_empty() {
        let of = |id: &ClassId| models.get(id).and_then(|m| m.lists.get(method));
        let each = || models.values().filter_map(|m| m.lists.get(method));
        let declared: Vec<Option<Vec<Symbol>>> = match recv.as_ref().filter(|r| !matches!(&*r.node, ExprNode::SelfRef)) {
            Some(r) => match r.ty.as_ref().map(Ty::peel_nilable) {
                Some(Ty::Class { id, .. }) => of(id).into_iter().cloned().collect(),
                None | Some(Ty::Untyped) => each().filter(|keys| keys.is_some()).cloned().collect(),
                _ => Vec::new(),
            },
            None => match owner.and_then(of) {
                Some(keys) => vec![keys.clone()],
                // In a module, any class that includes it.
                None => each().cloned().collect(),
            },
        };
        if !declared.is_empty() {
            return Some(declared.into_iter().collect::<Option<Vec<_>>>().map(|keys| keys.concat()));
        }
    }
    super::scope_chain::is_relation_chain_method(method.as_str()).then(|| recv.as_ref().and_then(|r| list_keys(r, owner, models))).flatten()
}

fn chain_calls(e: &Expr, name: &str) -> bool {
    match &*e.node {
        ExprNode::Send { recv: Some(recv), method, .. } => method.as_str() == name || chain_calls(recv, name),
        ExprNode::Send { recv: None, method, .. } => method.as_str() == name,
        _ => false,
    }
}

fn writes_attribute(e: &Expr, named: &dyn Fn(&Symbol) -> bool) -> bool {
    let written = |target: &LValue| matches!(target, LValue::Attr { name, .. } if named(name));
    let mut found = match &*e.node {
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => written(target),
        ExprNode::MultiAssign { targets, .. } => targets.iter().any(written),
        ExprNode::Send { recv: Some(_), method, .. } => method.as_str().strip_suffix('=').is_some_and(|name| named(&Symbol::from(name))),
        _ => false,
    };
    e.node.for_each_child(&mut |c| found |= writes_attribute(c, named));
    found
}

/// Whether the block's own name for the record comes to name something else, which has no type of its own in the block.
fn rebinds(e: &Expr, param: &Symbol) -> bool {
    let names = |target: &LValue| matches!(target, LValue::Var { name, .. } if name == param);
    let mut found = match &*e.node {
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => names(target),
        ExprNode::MultiAssign { targets, .. } => targets.iter().any(names),
        ExprNode::BeginRescue { rescues, .. } => rescues.iter().any(|clause| clause.binding.as_ref() == Some(param)),
        _ => false,
    };
    e.node.for_each_child(&mut |c| found |= rebinds(c, param));
    found
}

fn leaves_block(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Break { .. } | ExprNode::Next { .. } | ExprNode::Return { .. } | ExprNode::Redo | ExprNode::Retry);
    e.node.for_each_child(&mut |c| found |= leaves_block(c));
    found
}

fn ledger_scoped_creations(
    e: &Expr,
    owner: Option<&ClassId>,
    models: &ModelColumns,
    diagnostics: &mut Vec<crate::diagnostic::Diagnostic>,
) {
    if let ExprNode::Send { recv: Some(recv), method, block, .. } = &*e.node {
        if matches!(method.as_str(), "find_or_create_by" | "find_or_create_by!")
            && (block.is_some() || method.as_str() == "find_or_create_by!" || has_model_root(recv, models))
            && (has_model_root(recv, models)
                || matches!(recv.ty.as_ref(), Some(Ty::Relation { of }) if models.contains_key(of))
                || matches!(recv.ty.as_ref(), Some(Ty::Array { elem }) if matches!(&**elem, Ty::Class { id, .. } if models.contains_key(id))))
            && !runtime_answers(e, owner, models)
        {
            // Name the cause: the ledger entry is the unsupported list,
            // and the three gaps close in different places.
            let cause = if let Some(reason) = scoped_creation_refusal(e, models) {
                reason
            } else if block.is_some() {
                "an initialization block is inlined only in statement position with scalar literal conditions, no initialization hooks, and no control flow or new locals in its body".to_string()
            } else if method.as_str() == "find_or_create_by!" {
                "a bang call is inlined only in statement position with supported model attributes and scalar literal where predicates".to_string()
            } else {
                "a `where` scope materializes before the call; only scalar literal scope predicates and supported attributes on a concrete model are inlined".to_string()
            };
            let mut diagnostic = super::residue_diagnostic("first_or_create", "scoped-find-or-create", e.span,
                "requires statement position, supported Hash attributes, and a concrete model with literal where predicates",
                format!("scoped find-or-create cannot be lowered safely: {cause}"));
            diagnostic.severity = crate::diagnostic::Severity::Error;
            diagnostics.push(diagnostic);
        }
    }
    e.node.for_each_child(&mut |child| ledger_scoped_creations(child, owner, models, diagnostics));
}

fn rename_block_param(expr: &mut Expr, id: VarId, name: &Symbol, replacement: &Symbol) {
    match &mut *expr.node {
        ExprNode::Var {
            id: var_id,
            name: var_name,
        } if *var_id == id && var_name == name => {
            *var_name = replacement.clone();
        }
        ExprNode::Assign {
            target:
                LValue::Var {
                    id: var_id,
                    name: var_name,
                },
            ..
        } if *var_id == id && var_name == name => {
            *var_name = replacement.clone();
        }
        _ => {}
    }
    expr.node
        .for_each_child_mut(&mut |child| rename_block_param(child, id, name, replacement));
}

fn has_block_control_flow(expr: &Expr) -> bool {
    if matches!(&*expr.node, ExprNode::Break { .. } | ExprNode::Next { .. } | ExprNode::Return { .. }
        | ExprNode::Redo | ExprNode::Retry | ExprNode::OpAssign { .. } | ExprNode::MultiAssign { .. }
        | ExprNode::Let { .. } | ExprNode::Lambda { .. }) {
        return true;
    }
    if matches!(&*expr.node, ExprNode::BeginRescue { rescues, .. } if rescues.iter().any(|clause| clause.binding.is_some()))
        || matches!(&*expr.node, ExprNode::Case { arms, .. } if arms.iter().any(|arm| pattern_has_binding(&arm.pattern))) {
        return true;
    }
    let mut found = false;
    expr.node.for_each_child(&mut |child| { found |= has_block_control_flow(child); });
    found
}

// Keep the receiver lazy. A standalone model `where` otherwise emits an
// eagerly loaded Array, which cannot provide create defaults or find_by.
fn seed_model_root(expr: &mut Expr, model: &ClassId, seed: &Expr, relation_ty: &Ty) {
    match &mut *expr.node {
        ExprNode::Const { path } if path.iter().map(|p| p.as_str()).collect::<Vec<_>>().join("::") == model.0.as_str() => {
            *expr = seed.clone();
        }
        ExprNode::Send { recv: Some(recv), .. } => {
            seed_model_root(recv, model, seed, relation_ty);
            expr.ty = Some(relation_ty.clone());
        }
        _ => {}
    }
}

fn literal_fits(value: &Expr, ty: &Ty) -> bool {
    let ExprNode::Lit { value } = &*value.node else { return false; };
    literal_fits_node(value, ty)
}

fn literal_fits_node(value: &Literal, ty: &Ty) -> bool {
    match (value, ty) {
        (Literal::Nil, Ty::Nil) | (Literal::Bool { .. }, Ty::Bool)
        | (Literal::Int { .. }, Ty::Int) | (Literal::Float { .. }, Ty::Float)
        | (Literal::Str { .. }, Ty::Str) => true,
        (_, Ty::Union { variants }) => variants.iter().any(|ty| literal_fits_node(value, ty)),
        _ => false,
    }
}


// Inlining must not turn a block-local assignment into a method local,
// which can capture a later receiverless method call of the same name.
fn has_other_local_assignment(expr: &Expr, block_param: &Symbol) -> bool {
    if matches!(&*expr.node, ExprNode::Assign { target: LValue::Var { name, .. }, .. } if name != block_param) {
        return true;
    }
    let mut found = false;
    expr.node.for_each_child(&mut |child| { found |= has_other_local_assignment(child, block_param); });
    found
}

// Pattern and rescue binding names are not Expr children, so the
// recursive expression walk cannot preserve their lexical bindings.
fn pattern_has_binding(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind { .. } => true,
        Pattern::Array { elems, rest } => rest.is_some() || elems.iter().any(pattern_has_binding),
        Pattern::Record { fields, .. } => fields.iter().any(|(_, value)| pattern_has_binding(value)),
        _ => false,
    }
}
