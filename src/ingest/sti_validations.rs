//! A subclass of a concrete model (`class Feature < Article`, Rails'
//! STI shape) runs its parent's validations and then its own
//! (activerecord 8.1.4, #1360). `ModelBases` keeps such a subclass a
//! library class, a model only under an abstract parent, and its class
//! body's `validate` / `validates` / `validates_with` were dropped
//! (reported), so only the parent's checks ran on it.
//!
//! The subclass's declarations are ingested as model DSL and appended to
//! the nearest model ancestor's body, each guarded by `is_a?(Feature)`,
//! so the parent's one synthesized `validate` runs them for a `Feature`
//! only, after its own. A deeper subclass's come after its parent's.
//! A `validates_with` is guarded where it expands
//! (`app.validates_with_guards`); one with its own `if:` / `unless:`, or
//! a declaration ingest can't hold, stays as it was: dropped and reported.
//!
//! A `with_options` whose every call is a validation goes there as the validations it stands for.
//!
//! A `belongs_to` goes there too, and the subclass inherits its reader and
//! writer. What it asks of a record is guarded: the parent has to exist for
//! a `Feature` only, as the presence validation Rails makes of it. One the
//! model or another subclass has by the same name, and one that writes when
//! its record is saved (`touch:`, `counter_cache:`, `default:`), stays reported.
//!
//! One the model has already, written again with the same class and key, changes nothing of it: Rails keeps the parent's
//! reader, `touch:` and check, and adds the check of a required `belongs_to` once more, for the subclass ([`keep_repeated`]).
//!
//! A `has_many` or `has_one` goes there with its key named after the subclass, as Rails names it, and its `dependent:` acts for
//! the subclass's records alone (`Model::dependent_guards`). One with any part that is not read whole ([`read_whole`]) stays
//! reported, as do one the subclass answers itself, a defaulted key under `inverse_of:`, a `has_one` that deletes or nullifies, and a `dependent:` with a scope or that a hook of
//! the subclass's precedes ([`hooked_before`]).
//!
//! So does a `scope`: called on the subclass, a model's scope is limited to the subclass's rows (`lower::sti_scope`).
//! An `accepts_nested_attributes_for` follows the subclass's `has_many` or `has_one` it names, for `nested_attributes::expand`
//! to write there; the subclass's own `<name>_attributes=` still answers first, and its `super` finds that one.
//! Neither for a table with no `type`, where a row does not say which class it is.
//! One that names a constant or a class method of the subclass's own stays reported, as the model has neither.

use crate::dialect::{Association, Dependent, ModelBodyItem};
use crate::expr::{BoolOpKind, Expr, ExprNode};
use crate::ident::{ClassId, Symbol};
use crate::App;
use crate::ingest::prism_api::PrismLocation;

use super::util::{class_name_path, constant_id_str, find_all_classes_with_scope, flatten_statements};

const DECLARATIONS: &[&str] = &["validate", "validates", "validates_with", "with_options", "belongs_to", "has_many", "has_one", "scope"];

/// One class's declarations: ingested, guarded, and the source offsets
/// of the calls they came from.
pub(super) struct Harvested {
    class: ClassId,
    items: Vec<ModelBodyItem>,
    /// The presence validation of each `belongs_to` among them, for one that is required.
    presence: Vec<(Symbol, crate::dialect::Validation)>,
    /// Each `scope`, and its call's source offsets.
    scopes: Vec<(ModelBodyItem, (u32, u32))>,
    /// Each `accepts_nested_attributes_for`, the associations it names, and its call's source offsets.
    nested: Vec<(ModelBodyItem, Vec<Symbol>, (u32, u32))>,
    guard: Expr,
    hooks: Hooks,
    calls: Vec<(u32, u32)>,
    /// The (file, start) of each `validates_with` among them.
    guards: Vec<(u32, u32)>,
}

/// The validation declarations of each class in `source` that has a
/// superclass. Which of them is under a model is known only once every
/// file is read (`apply`).
pub(super) fn harvest(source: &[u8], file: &str) -> Vec<Harvested> {
    let result = super::prism::parse_silent(source);
    let root = result.node();
    let mut out = Vec::new();
    for (scope, class) in find_all_classes_with_scope(&root) {
        let Some(path) = class_name_path(&class) else { continue };
        let mut full = scope.clone();
        full.extend(path);
        let id = ClassId(Symbol::from(full.join("::")));
        let Some(body) = class.body() else { continue };
        let stmts = flatten_statements(body);
        let consts = super::model::ClassConsts::collect(&stmts, file);
        let class_start = class.location().start_offset();
        let Some(guard) = guard(&full.join("::"), class_start, file, &id, &consts) else { continue };
        if class.superclass().is_none() {
            // Its declarations stay where they are, but a hook of a subclass's reopening runs with the others.
            let hooks = Hooks::of(&stmts, file);
            if !hooks.destroy.is_empty() || !hooks.mixins.is_empty() {
                out.push(Harvested { class: id, items: vec![], presence: vec![], scopes: vec![], nested: vec![], guard, hooks, calls: vec![], guards: vec![] });
            }
            continue;
        }
        let mut items = Vec::new();
        let mut presence = Vec::new();
        let mut scopes = Vec::new();
        let mut nested = Vec::new();
        let own = own_names(&stmts);
        let mut calls = Vec::new();
        let mut guards = Vec::new();
        for stmt in &stmts {
            let Some(call) = stmt.as_call_node() else { continue };
            let method = constant_id_str(&call.name());
            let (start, end) = (stmt.location().start_offset(), stmt.location().end_offset());
            if call.receiver().is_none() && method == "accepts_nested_attributes_for" {
                let read = super::model::ingest_model_body_items(stmt, &id, file, Vec::new(), None, &consts).ok();
                if let Some([item @ ModelBodyItem::Unknown { expr, .. }]) = read.as_deref()
                    && let Some(names) = super::nested_attributes::moved_names(expr)
                    && !names_any(expr, &own)
                    && !saves_ahead(&stmts, start)
                    && !answers_the_save(&stmts, start)
                {
                    nested.push((item.clone(), names, (start as u32, end as u32)));
                }
                continue;
            }
            if call.receiver().is_some() || !DECLARATIONS.contains(&method) {
                continue;
            }
            let got = if method == "validates_with" {
                if has_condition(&call) {
                    continue;
                }
                // Kept as written: `validates_with::expand` reads the
                // call's own source, and adds the guard it's given.
                guards.push(start as u32);
                super::model::ingest_model_body_items(stmt, &id, file, Vec::new(), None, &consts).ok()
            } else {
                super::model::ingest_model_body_items(stmt, &id, file, Vec::new(), None, &consts).ok()
            };
            let Some(got) = got.filter(|got: &Vec<ModelBodyItem>| !got.is_empty() && got.iter().all(is_declaration)) else {
                continue;
            };
            // An association or a scope is read from its own call, as below. Nor one whose calls may be the class's own.
            let answered = own.iter().any(|name| matches!(name.as_str(), "validate" | "validates" | "with_options"));
            if method == "with_options" && (answered || !got.iter().all(|item| matches!(item, ModelBodyItem::Validation { .. }))) {
                continue;
            }
            if let [ModelBodyItem::Scope { scope, .. }] = got.as_slice() {
                if !names_any(&scope.body, &own) && !scope.params.iter().any(|p| p.default.as_ref().is_some_and(|d| names_any(d, &own))) {
                    scopes.extend(got.into_iter().map(|item| (item, (start as u32, end as u32))));
                }
                continue;
            }
            if let [ModelBodyItem::Association { assoc: Association::HasMany { scope, .. } | Association::HasOne { scope, .. }, .. }] = got.as_slice() {
                // What is read of a call is not all it says: one with anything unread would fall back to a default, and delete by it.
                if !read_whole(&call, scope.as_ref()) || named_apart(&full, &stmts, &own) || scope.as_ref().is_some_and(|scope| names_any(scope, &own)) {
                    continue;
                }
            }
            if let [ModelBodyItem::Association { assoc: assoc @ Association::BelongsTo { .. }, .. }] = got.as_slice() {
                // Nor where the call, or the check it leaves, is a method of the class's own.
                if !belongs_plainly(&call) || own.iter().any(|name| matches!(name.as_str(), "belongs_to" | "validates" | "validate")) {
                    continue;
                }
                // `message: :required`, as Rails' builder writes it.
                let text = format!("{}validates :{}, presence: {{ message: :required }}", " ".repeat(start), assoc.name().as_str());
                let Some(ModelBodyItem::Validation { validation, .. }) =
                    ingest_text(&text, file, &id, &consts).and_then(|items| items.into_iter().next())
                else {
                    continue;
                };
                presence.push((assoc.name().clone(), validation));
            }
            items.extend(got);
            calls.push((start as u32, end as u32));
        }
        let hooks = Hooks::of(&stmts, file);
        if !items.is_empty() || !scopes.is_empty() || !hooks.destroy.is_empty() || !hooks.mixins.is_empty() {
            crate::dialect::replace_validation_callbacks(&mut items);
            let items = items.into_iter().map(|item| guarded(item, &guard)).collect();
            let file_id = super::sources::file_id(file).0;
            let guards = guards.into_iter().filter(|g| calls.iter().any(|(s, _)| s == g)).map(|g| (file_id, g)).collect();
            out.push(Harvested { class: id, items, presence, scopes, nested, guard, hooks: hooks.clone(), calls, guards });
        }
    }
    out
}

/// The guard `is_a?(<class>)`, as `if: -> { … }` builds it.
fn guard(class: &str, at: usize, file: &str, owner: &ClassId, consts: &super::model::ClassConsts) -> Option<Expr> {
    let text = format!("{}validates :__sti, presence: true, if: -> {{ is_a?({class}) }}", " ".repeat(at));
    match ingest_text(&text, file, owner, consts)?.into_iter().next()? {
        ModelBodyItem::Validation { validation, .. } => validation.if_cond,
        _ => None,
    }
}

fn ingest_text(text: &str, file: &str, owner: &ClassId, consts: &super::model::ClassConsts) -> Option<Vec<ModelBodyItem>> {
    let result = super::prism::parse_silent(text.as_bytes());
    let root = result.node();
    let stmt = root.as_program_node()?.statements().body().iter().next()?;
    super::model::ingest_model_body_items(&stmt, owner, file, Vec::new(), None, consts).ok()
}

fn has_condition(call: &ruby_prism::CallNode<'_>) -> bool {
    call.arguments().is_some_and(|args| {
        args.arguments().iter().any(|arg| {
            arg.as_keyword_hash_node().is_some_and(|hash| {
                hash.elements().iter().any(|el| {
                    el.as_assoc_node()
                        .and_then(|a| super::util::symbol_value(&a.key()))
                        .is_some_and(|k| k == "if" || k == "unless")
                })
            })
        })
    })
}

fn is_declaration(item: &ModelBodyItem) -> bool {
    match item {
        ModelBodyItem::Validation { .. } => true,
        ModelBodyItem::Association {
            assoc: Association::BelongsTo { polymorphic: false, touch: None, counter_cache: None, default: None, .. }, ..
        } => true,
        ModelBodyItem::Association {
            assoc: Association::HasMany { through: None, dependent, scope, inverse_of, foreign_key_explicit, .. }, ..
        } => {
            // Not with a scope: one the lowering cannot attach would delete the rows it leaves out.
            keyed(inverse_of, *foreign_key_explicit) && (matches!(dependent, Dependent::None) || (scope.is_none() && !matches!(dependent, Dependent::DestroyAsync)))
        }
        // Not one that deletes or nullifies: Rails does that to the one record, and the model's own takes every row of the key.
        ModelBodyItem::Association { assoc: Association::HasOne { through: None, dependent, scope, inverse_of, foreign_key_explicit, .. }, .. } => {
            keyed(inverse_of, *foreign_key_explicit)
                && match dependent {
                    Dependent::None => true,
                    Dependent::Destroy | Dependent::RestrictWithError | Dependent::RestrictWithException => scope.is_none(),
                    _ => false,
                }
        }
        ModelBodyItem::Scope { .. } => true,
        ModelBodyItem::Unknown { expr, .. } => {
            matches!(&*expr.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "validates_with")
        }
        _ => false,
    }
}

/// Gives a defaulted key the subclass's name for good, and each `dependent:` the subclass's guard.
fn limit_dependents(h: &mut Harvested, model: &mut crate::dialect::Model) {
    for item in &mut h.items {
        let ModelBodyItem::Association { assoc, .. } = item else { continue };
        if let Association::HasMany { name, foreign_key_explicit, dependent, .. } | Association::HasOne { name, foreign_key_explicit, dependent, .. } = assoc {
            // Or a later pass names it after the model.
            *foreign_key_explicit = true;
            if !matches!(dependent, Dependent::None) {
                model.dependent_guards.insert(name.clone(), h.guard.clone());
            }
        }
    }
}

/// Whether a hook of the subclass, or of a class between it and the model, runs before the `dependent:` at `start` in Rails:
/// it would run after it here, on rows that are gone.
fn hooked_before(app: &App, hooks: &[(String, Hooks)], class: &ClassId, model: &ClassId, (file, start): (u32, u32)) -> bool {
    let carries = |module: &String| {
        app.concern_model_items.iter().chain(&app.concern_prepended_items).any(|(id, items)| {
            let named = id.0.as_str() == module || id.0.as_str().ends_with(&format!("::{module}")) || module.ends_with(&format!("::{}", id.0.as_str()));
            named && items.iter().any(|item| match item {
                ModelBodyItem::Callback { callback, .. } => matches!(callback.hook, crate::dialect::CallbackHook::BeforeDestroy),
                ModelBodyItem::Method { method, .. } => method.name.as_str() == "before_destroy",
                // A block's hook is still the call here.
                ModelBodyItem::Unknown { expr, .. } => {
                    matches!(&*expr.node, ExprNode::Send { recv: None, method, .. } if matches!(method.as_str(), "before_destroy" | "around_destroy" | "set_callback"))
                }
                _ => false,
            })
        })
    };
    let mut at = class.0.as_str().to_string();
    for _ in 0..32 {
        // Each opening's: which of two files loads first is not known.
        for hooks in hooks.iter().filter(|(name, _)| *name == at).map(|(_, hooks)| hooks) {
            let first = at != class.0.as_str() || hooks.file != file;
            if hooks.destroy.iter().any(|hook| first || *hook < start) || hooks.mixins.iter().any(|(hook, module)| (first || *hook < start) && carries(module)) {
                return true;
            }
        }
        let parent = app.library_classes.iter().find(|c| c.name.0.as_str() == at).and_then(|c| c.parent.as_ref());
        match parent.map(|p| p.0.as_str().trim_start_matches("::").to_string()) {
            Some(parent) if parent != model.0.as_str() => at = parent,
            _ => return false,
        }
    }
    true
}

/// Where a class body declares what may run before a `dependent:`, a `prepend: true` counted from its start.
#[derive(Clone, Default)]
struct Hooks {
    file: u32,
    destroy: Vec<u32>,
    mixins: Vec<(u32, String)>,
}

impl Hooks {
    fn of(stmts: &[ruby_prism::Node<'_>], file: &str) -> Self {
        let mut hooks = Hooks { file: super::sources::file_id(file).0, ..Hooks::default() };
        for call in stmts.iter().filter_map(|stmt| stmt.as_call_node()).filter(|call| call.receiver().is_none()) {
            let start = call.location().start_offset() as u32;
            let args: Vec<_> = call.arguments().map(|args| args.arguments().iter().collect()).unwrap_or_default();
            match constant_id_str(&call.name()) {
                "before_destroy" | "around_destroy" => {
                    let first = args.iter().any(|arg| String::from_utf8_lossy(arg.location().as_slice()).contains("prepend"));
                    hooks.destroy.push(if first { 0 } else { start });
                }
                // `set_callback :destroy, …` too, whichever kind it is.
                "set_callback" => hooks.destroy.push(0),
                "include" | "prepend" => hooks.mixins.extend(args.iter().filter_map(super::util::constant_path_of).map(|path| (start, path.join("::")))),
                _ => {}
            }
        }
        hooks
    }
}

/// Whether every part of a `has_many` or `has_one` is one read here as Rails reads it: a name, a scope that is a query, and
/// these options with literal values.
fn read_whole(call: &ruby_prism::CallNode<'_>, scope: Option<&Expr>) -> bool {
    use super::util::{string_value, symbol_value};
    let args: Vec<_> = call.arguments().map(|args| args.arguments().iter().collect()).unwrap_or_default();
    let Some((name, rest)) = args.split_first() else { return false };
    let mut scopes = 0;
    call.block().is_none()
        && symbol_value(name).is_some()
        && rest.iter().all(|arg| match arg.as_keyword_hash_node() {
            None => {
                scopes += 1;
                scopes == 1 && scope.is_some_and(super::model::is_implicit_call_chain)
            }
            Some(hash) => hash.elements().iter().all(|el| {
                let Some(option) = el.as_assoc_node() else { return false };
                let value = option.value();
                match symbol_value(&option.key()).as_deref() {
                    Some("class_name") => string_value(&value).is_some(),
                    Some("foreign_key" | "primary_key") => symbol_value(&value).or_else(|| string_value(&value)).is_some(),
                    Some("as" | "inverse_of" | "dependent") => symbol_value(&value).is_some(),
                    _ => false,
                }
            }),
        })
}

/// Whether a `belongs_to` has none but the options its model holds, each a value the parser reads: `dependent:` would be
/// dropped, and `foreign_key: KEY` would fall back to the default.
fn belongs_plainly(call: &ruby_prism::CallNode<'_>) -> bool {
    use super::util::{bool_value, string_value, symbol_value};
    let args: Vec<_> = call.arguments().map(|args| args.arguments().iter().collect()).unwrap_or_default();
    args.iter().skip(1).all(|arg| match arg.as_keyword_hash_node() {
        None => arg.as_lambda_node().is_some(),
        Some(hash) => hash.elements().iter().all(|el| {
            let Some(option) = el.as_assoc_node() else { return false };
            let value = option.value();
            match symbol_value(&option.key()).as_deref() {
                Some("class_name") => string_value(&value).is_some(),
                Some("foreign_key" | "primary_key" | "inverse_of") => symbol_value(&value).or_else(|| string_value(&value)).is_some(),
                Some("optional" | "required") => bool_value(&value).is_some(),
                _ => false,
            }
        }),
    })
}

/// Whether the class's keys may not be named after it as `snake_case` names them: `APIItem` is `api_item`, and the app's
/// acronyms change others, and a `model_name` or a `query_constraints` of its own says otherwise.
fn named_apart(path: &[String], stmts: &[ruby_prism::Node<'_>], own: &[String]) -> bool {
    let name = path.last().and_then(|last| last.rsplit("::").next()).unwrap_or("");
    crate::naming::snake_case(name) != crate::naming::underscore(name)
        || own.iter().any(|name| matches!(name.as_str(), "model_name" | "has_many" | "has_one" | "before_destroy"))
        || stmts.iter().filter_map(|stmt| stmt.as_call_node()).any(|call| constant_id_str(&call.name()) == "query_constraints")
}

/// Whether a class from the model down through `class` says how it is named or keyed, which its associations' keys follow.
fn keyed_apart(app: &App, class: &ClassId, model: &crate::dialect::Model) -> bool {
    let constrains = |expr: &Expr| matches!(&*expr.node, ExprNode::Send { method, .. } if method.as_str() == "query_constraints");
    // Or its own `has_many`, which may do anything with the call.
    let names = |m: &crate::dialect::MethodDef| {
        m.receiver == crate::dialect::MethodReceiver::Class && matches!(m.name.as_str(), "model_name" | "has_many" | "has_one" | "before_destroy")
    };
    model.methods().any(names)
        || model.body.iter().any(|item| matches!(item, ModelBodyItem::Unknown { expr, .. } if constrains(expr)))
        || app.library_classes.iter().filter(|lc| lc.name == *class || descends(app, class, &lc.name)).any(|lc| lc.methods().any(names) || lc.calls().any(constrains))
}

/// Whether a callback of the class's own, or a module that may bring one, stands ahead of `at`: the model runs all of its
/// callbacks before a subclass's, and Rails would run this one's save after that.
fn saves_ahead(stmts: &[ruby_prism::Node<'_>], at: usize) -> bool {
    stmts.iter().filter(|stmt| stmt.location().start_offset() < at).filter_map(|stmt| stmt.as_call_node()).any(|call| {
        let name = constant_id_str(&call.name());
        matches!(name, "include" | "extend" | "prepend" | "set_callback")
            || ["before_", "after_", "around_"].iter().any(|when| name.starts_with(when)) && !name.ends_with("_destroy")
    })
}

/// Whether what stands after `at` may run between this one's save and the model's `after_save`, where the moved one saves.
fn answers_the_save(stmts: &[ruby_prism::Node<'_>], at: usize) -> bool {
    stmts.iter().filter(|stmt| stmt.location().start_offset() > at).filter_map(|stmt| stmt.as_call_node()).any(|call| {
        let name = constant_id_str(&call.name());
        matches!(name, "include" | "extend" | "prepend") || runs_before_after_save(name)
    })
}

fn runs_before_after_save(callback: &str) -> bool {
    matches!(callback, "set_callback" | "after_create" | "after_update" | "around_create" | "around_update" | "around_save")
}

/// Whether the model has a callback around its save that is not one plain `after_save`, which could be put after the moved one's.
fn wraps_the_save(model: &crate::dialect::Model) -> bool {
    model.body.iter().any(|item| {
        matches!(item, ModelBodyItem::Unknown { expr, .. }
            if matches!(&*expr.node, ExprNode::Send { recv: None, method, .. } if matches!(method.as_str(), "around_save" | "after_save" | "set_callback")))
    })
}

/// Puts the model's `after_save` callbacks after the moved declarations: Rails saves a `has_many`'s records before any of them.
fn save_records_first(model: &mut crate::dialect::Model) {
    let (after, mut body): (Vec<_>, Vec<_>) = std::mem::take(&mut model.body)
        .into_iter()
        .partition(|item| matches!(item, ModelBodyItem::Callback { callback, .. } if matches!(callback.hook, crate::dialect::CallbackHook::AfterSave)));
    body.extend(after);
    model.body = body;
}

/// Whether `class` has `ancestor` above it.
fn descends(app: &App, class: &ClassId, ancestor: &ClassId) -> bool {
    let mut at = class.0.to_string();
    for _ in 0..32 {
        let Some(parent) = app.library_classes.iter().filter(|c| c.name.0.as_str() == at).find_map(|c| c.parent.as_ref()) else { return false };
        at = parent.0.as_str().trim_start_matches("::").to_string();
        if at == ancestor.0.as_str() {
            return true;
        }
    }
    true
}

/// Whether the subclass, one between it and the model or one under it answers `name` with a method of its own: Rails'
/// `dependent:` does not ask it, and the model's would. Any module of the app with one counts, however it is mixed in.
fn answered_apart(app: &App, class: &ClassId, name: &Symbol) -> bool {
    let writer = format!("{name}=");
    app.library_classes.iter().any(|lc| {
        (lc.is_module || lc.name == *class || descends(app, class, &lc.name) || descends(app, &lc.name, class))
            && lc.methods().any(|m| m.receiver == crate::dialect::MethodReceiver::Instance && (m.name == *name || m.name.as_str() == writer))
    })
}

/// Whether the key is known here: a defaulted one under `inverse_of:` is the inverse's, which another file may name.
fn keyed(inverse_of: &Option<Symbol>, explicit: bool) -> bool {
    explicit || inverse_of.is_none()
}

/// `item`, run only when `guard` holds (and its own `if:` too).
fn guarded(item: ModelBodyItem, guard: &Expr) -> ModelBodyItem {
    match item {
        ModelBodyItem::Validation { mut validation, span, leading_comments, leading_blank_line } => {
            validation.if_cond = Some(match validation.if_cond.take() {
                None => guard.clone(),
                Some(own) => Expr::new(
                    own.span,
                    ExprNode::BoolOp { op: BoolOpKind::And, surface: Default::default(), left: guard.clone(), right: own },
                ),
            });
            ModelBodyItem::Validation { validation, span, leading_comments, leading_blank_line }
        }
        other => other,
    }
}

/// Each harvested class under a model: its declarations go on the
/// nearest model ancestor, a nearer subclass's first, and its calls
/// leave the library class's dropped list.
pub(super) fn apply(
    app: &mut App,
    harvested: Vec<Harvested>,
    owned: &crate::det::HashSet<(ClassId, crate::span::Span)>,
    required_by_default: bool,
) {
    let parent_of = |app: &App, name: &str| -> Option<String> {
        let lc = app.library_classes.iter().find(|c| c.name.0.as_str() == name)?;
        Some(lc.parent.as_ref()?.0.as_str().trim_start_matches("::").to_string())
    };
    // (depth below the model, model index, harvest)
    let mut placed: Vec<(usize, usize, Harvested)> = Vec::new();
    for mut h in harvested {
        let declined: Vec<_> = h.items.iter().filter(|item| owned.contains(&(h.class.clone(), item.span()))).map(ModelBodyItem::span).collect();
        h.items.retain(|item| !declined.contains(&item.span()));
        h.calls.retain(|(start, end)| !declined.iter().any(|span| (span.start, span.end) == (*start, *end)));
        let mut cur = h.class.0.as_str().to_string();
        let mut depth = 0;
        let model = loop {
            let Some(parent) = parent_of(app, &cur) else { break None };
            depth += 1;
            if let Some(i) = app.models.iter().position(|m| m.name.0.as_str() == parent) {
                break Some(i);
            }
            if depth > 32 {
                break None;
            }
            cur = parent;
        };
        if let Some(i) = model {
            placed.push((depth, i, h));
        }
    }
    placed.sort_by_key(|(depth, ..)| *depth);
    // From the class that declares it, and rooted: the model it moves to may see another class by that name.
    for (_, _, h) in &mut placed {
        for item in &mut h.items {
            if let ModelBodyItem::Association { assoc: Association::HasMany { target, .. } | Association::HasOne { target, .. }, .. } = item {
                // Any class, not a model alone: Rails takes the nearest by the name, and one that is no model here is declined.
                let known = |name: &str| app.models.iter().any(|m| m.name.0.as_str() == name) || app.library_classes.iter().any(|c| c.name.0.as_str() == name);
                let found = super::app::namespaced_target(h.class.0.as_str(), target, known);
                *target = ClassId(Symbol::from(format!("::{}", found.0)));
            }
            if let ModelBodyItem::Validation { validation, .. } = item
                && let Some(path) = &mut validation.strict
                && path.first().is_some_and(|first| !first.as_str().is_empty())
            {
                let known = |name: &str| app.library_classes.iter().any(|c| c.name.0.as_str() == name);
                let name = path.iter().map(Symbol::as_str).collect::<Vec<_>>().join("::");
                let found = super::app::namespaced_target(h.class.0.as_str(), &ClassId(Symbol::from(name.as_str())), known);
                if known(found.0.as_str()) {
                    *path = std::iter::once("").chain(found.0.as_str().split("::")).map(Symbol::from).collect();
                }
            }
        }
    }
    keep_repeated(app, &mut placed, required_by_default);
    decline_shared_names(app, &mut placed);
    for (_, i, h) in &mut placed {
        // Rails' generated writer of the subclass stands below one the model writes; moved, the two would be one method.
        let written = |name: &Symbol| app.models[*i].methods().any(|m| m.name.as_str() == format!("{name}_attributes="));
        let moved = |name: &Symbol| h.items.iter().any(|item| matches!(item, ModelBodyItem::Association { assoc: assoc @ (Association::HasMany { .. } | Association::HasOne { .. }), .. } if assoc.name() == name));
        // One of a class between the two, or of a module, would be found ahead of the moved one.
        let written_between = |name: &Symbol| {
            let writer = format!("{name}_attributes=");
            app.library_classes.iter().any(|lc| (lc.is_module || descends(app, &h.class, &lc.name)) && lc.methods().any(|m| m.name.as_str() == writer))
        };
        // A callback of a class under it, or of another opening of its own, as one after the call in its own body.
        let below = app.library_classes.iter().any(|lc| {
            (lc.name == h.class || descends(app, &lc.name, &h.class))
                && lc.calls().any(|call| matches!(&*call.node, ExprNode::Send { recv: None, method, .. } if runs_before_after_save(method.as_str())))
        });
        let keep: Vec<bool> = h.nested.iter().map(|(_, names, _)| !below && !wraps_the_save(&app.models[*i]) && names.iter().all(|name| moved(name) && !written(name) && !written_between(name))).collect();
        let mut keep = keep.into_iter();
        h.nested.retain(|_| keep.next().unwrap_or(false));
    }
    let nesting: crate::det::HashSet<usize> = placed.iter().filter(|(_, _, h)| !h.nested.is_empty()).map(|(_, i, _)| *i).collect();
    for (_, i, mut h) in placed {
        require_parents(&mut h, required_by_default);
        limit_dependents(&mut h, &mut app.models[i]);
        // Replacing a callback in one STI subclass must leave its parent's
        // callback intact for the parent and sibling records.
        let methods: Vec<_> = h.items.iter().filter_map(|item| match item {
            ModelBodyItem::Validation { validation, .. } => match validation.rules.first() {
                Some(crate::dialect::ValidationRule::Custom { method, .. }) => Some(method),
                _ => None,
            },
            _ => None,
        }).collect();
        for item in &mut app.models[i].body {
            if let ModelBodyItem::Validation { validation, .. } = item
                && validation.rules.iter().any(|r| matches!(r, crate::dialect::ValidationRule::Custom { method, .. } if methods.contains(&method)))
            {
                let outside = Expr::new(h.guard.span, ExprNode::Send {
                    recv: Some(h.guard.clone()), method: Symbol::from("!"), args: vec![], block: None, parenthesized: false,
                });
                validation.if_cond = Some(match validation.if_cond.take() {
                    Some(own) => Expr::new(own.span, ExprNode::BoolOp { op: BoolOpKind::And, surface: Default::default(), left: outside, right: own }),
                    None => outside,
                });
            }
        }
        // In its place among the subclass's own: errors are told in that order.
        for (item, _, call) in h.nested {
            let at = h.items.iter().position(|other| other.span().start > item.span().start).unwrap_or(h.items.len());
            h.items.insert(at, item);
            h.calls.push(call);
        }
        app.models[i].body.extend(h.items);
        for (scope, call) in h.scopes {
            app.models[i].body.push(scope);
            h.calls.push(call);
        }
        for key in h.guards {
            let (file, start) = key;
            app.validates_with_guards.push(crate::app::ValidatesWithGuard { file, start, class: h.class.0.as_str().to_string() });
        }
        if let Some(lc) = app.library_classes.iter_mut().find(|c| c.name == h.class) {
            lc.retain_calls(|call| !h.calls.contains(&(call.span.start, call.span.end)));
        }
    }
    for i in nesting {
        save_records_first(&mut app.models[i]);
    }
}

/// Leaves reported each `belongs_to` whose name the model, or another of its subclasses, gives something else, and one
/// whose target a class in another module would find elsewhere, or whose key is no column of the table.
fn decline_shared_names(app: &App, placed: &mut [(usize, usize, Harvested)]) {
    let module = |class: &ClassId| class.0.as_str().rsplit_once("::").map(|(module, _)| module.to_string());
    let associations = |h: &Harvested| -> Vec<Association> {
        h.items.iter().filter_map(|item| match item { ModelBodyItem::Association { assoc, .. } => Some(assoc.clone()), _ => None }).collect()
    };
    let all: Vec<(usize, ClassId, Association)> =
        placed.iter().flat_map(|(_, i, h)| associations(h).into_iter().map(|a| (*i, h.class.clone(), a))).collect();
    let scope_name = |item: &ModelBodyItem| match item { ModelBodyItem::Scope { scope, .. } => Some(scope.name.clone()), _ => None };
    let scopes: Vec<(usize, ClassId, Symbol)> = placed
        .iter()
        .flat_map(|(_, i, h)| h.scopes.iter().filter_map(|(item, _)| Some((*i, h.class.clone(), scope_name(item)?))).collect::<Vec<_>>())
        .collect();
    let sti = crate::lower::sti_scope::sti_bases_during_ingest(app);
    let hooks: Vec<(String, Hooks)> = placed.iter().map(|(_, _, h)| (h.class.0.to_string(), h.hooks.clone())).collect();
    for (_, i, h) in placed.iter_mut() {
        let model = &app.models[*i];
        let class = h.class.clone();
        let typed = sti.contains_key(&class);
        h.scopes.retain(|(item, _)| {
            let Some(name) = scope_name(item) else { return false };
            // Not one the subclass, or a class under the same model, writes as a class method: that one answers there.
            let written = app.library_classes.iter().any(|lc| {
                sti.get(&lc.name) == Some(&model.name)
                    && lc.methods().any(|m| m.receiver == crate::dialect::MethodReceiver::Class && m.name == name)
            });
            typed
                && !written
                && module(&class) == module(&model.name)
                && model.scopes().all(|own| own.name != name)
                && model.methods().all(|m| m.name != name)
                && !scopes.iter().any(|(at, other, taken)| at == i && *other != class && *taken == name)
        });
        let table = app.schema.tables.get(&model.table.0);
        let keyless = |target: &ClassId, key: &Symbol| {
            let table = app.models.iter().find(|m| m.name.0.as_str() == target.0.as_str().trim_start_matches("::")).and_then(|m| app.schema.tables.get(&m.table.0));
            table.is_none_or(|t| t.columns.iter().all(|c| c.name != *key))
        };
        let taken = |assoc: &Association| {
            // Rails looks for the target inside the class that declares it first.
            let inside = |class: &ClassId, target: &ClassId| {
                let name = format!("{}::{}", class.0.as_str(), target.0.as_str());
                app.models.iter().any(|m| m.name.0.as_str() == name)
            };
            !typed
                || module(&h.class) != module(&model.name)
                || matches!(assoc, Association::BelongsTo { target, .. } if inside(&class, target) || inside(&model.name, target))
                || (matches!(assoc, Association::HasMany { .. } | Association::HasOne { .. })
                    && (answered_apart(app, &class, assoc.name()) || keyed_apart(app, &class, model)))
                || matches!(assoc, Association::HasMany { target, foreign_key, .. } | Association::HasOne { target, foreign_key, .. } if keyless(target, foreign_key))
                || matches!(assoc, Association::BelongsTo { foreign_key, .. } if table.is_some_and(|t| t.columns.iter().all(|c| c.name != *foreign_key)))
                || model.associations().any(|own| own.name() == assoc.name())
                || model.methods().any(|m| m.name == *assoc.name())
                || all.iter().any(|(at, class, other)| at == i && *class != h.class && other.name() == assoc.name())
        };
        let file = h.hooks.file;
        let late = |assoc: &Association, at: (u32, u32)| {
            matches!(assoc, Association::HasMany { dependent, .. } | Association::HasOne { dependent, .. } if !matches!(dependent, Dependent::None))
                && hooked_before(app, &hooks, &class, &model.name, at)
        };
        let declined: Vec<_> = h
            .items
            .iter()
            .filter(|item| matches!(item, ModelBodyItem::Association { assoc, .. } if taken(assoc) || late(assoc, (file, item.span().start))))
            .map(ModelBodyItem::span)
            .collect();
        h.items.retain(|item| !declined.contains(&item.span()));
        h.calls.retain(|(start, end)| !declined.iter().any(|span| (span.start, span.end) == (*start, *end)));
    }
}

/// Makes each `belongs_to` optional on the model, and a required one's presence the subclass's own validation.
fn require_parents(h: &mut Harvested, required_by_default: bool) {
    let mut items = Vec::new();
    for mut item in std::mem::take(&mut h.items) {
        let mut required = None;
        if let ModelBodyItem::Association { assoc: Association::BelongsTo { name, optional, optional_unwritten, .. }, span, .. } = &mut item {
            if if *optional_unwritten { required_by_default } else { !*optional } {
                required = h.presence.iter().find(|(of, _)| of == name).map(|(_, validation)| (validation.clone(), *span));
            }
            (*optional, *optional_unwritten) = (true, false);
        }
        items.push(item);
        if let Some((validation, span)) = required {
            items.push(guarded(ModelBodyItem::Validation { validation, span, leading_comments: Vec::new(), leading_blank_line: false }, &h.guard));
        }
    }
    h.items = items;
}

/// Leaves of each association the model already has as written what it adds: the check of a required parent, or nothing.
///
/// Beside a `has_many` the second of two equal errors is dropped (Rails' `_ensure_no_duplicate_errors`), so a check a class
/// above has already made adds nothing there.
fn keep_repeated(app: &App, placed: &mut [(usize, usize, Harvested)], required_by_default: bool) {
    let known = |name: &str| app.models.iter().any(|m| m.name.0.as_str() == name) || app.library_classes.iter().any(|c| c.name.0.as_str() == name);
    let class_of = |from: &ClassId, target: &ClassId| {
        let name = target.0.as_str();
        match name.strip_prefix("::") {
            Some(rooted) => rooted.to_string(),
            None => super::app::namespaced_target(from.0.as_str(), target, known).0.as_str().trim_start_matches("::").to_string(),
        }
    };
    let many = |assoc: &Association| matches!(assoc, Association::HasMany { .. } | Association::HasAndBelongsToMany { .. });
    let holds_many: Vec<ClassId> = placed
        .iter()
        .filter(|(_, _, h)| h.items.iter().any(|item| matches!(item, ModelBodyItem::Association { assoc, .. } if many(assoc))))
        .map(|(_, _, h)| h.class.clone())
        .collect();
    let mut checked: Vec<(ClassId, Symbol)> = Vec::new();
    for (_, i, h) in placed.iter_mut() {
        let model = &app.models[*i];
        let above = |class: &ClassId| *class == h.class || descends(app, &h.class, class);
        let once = model.associations().any(many) || holds_many.iter().any(above);
        let required = |optional: bool, unwritten: bool| if unwritten { required_by_default } else { !optional };
        let repeats = |assoc: &Association| model.associations().any(|own| match (own, assoc) {
            (
                Association::BelongsTo { name, target, foreign_key, polymorphic: false, scope: None, primary_key: None, counter_cache: None, default: None, .. },
                Association::BelongsTo { name: again, target: to, foreign_key: key, scope: None, primary_key: None, .. },
            ) => name == again && foreign_key == key && class_of(&model.name, target) == class_of(&h.class, to),
            // Its key follows the class that declares it, unless the other side names it.
            (
                Association::HasMany { name, target, foreign_key, as_interface: Some(side), scope: None, through: None, primary_key: None, dependent, inverse_of, extension, callbacks, .. },
                Association::HasMany { name: again, target: to, foreign_key: key, as_interface: Some(other), scope: None, primary_key: None, dependent: then, inverse_of: back, .. },
            ) => name == again && side == other && foreign_key == key && dependent == then && inverse_of == back && extension.is_empty() && callbacks.is_empty() && class_of(&model.name, target) == class_of(&h.class, to),
            _ => false,
        });
        let mut items = Vec::new();
        for item in std::mem::take(&mut h.items) {
            let ModelBodyItem::Association { assoc, span, .. } = &item else {
                items.push(item);
                continue;
            };
            if !repeats(assoc) {
                items.push(item);
                continue;
            }
            if let Association::BelongsTo { name, optional, optional_unwritten, .. } = assoc
                && required(*optional, *optional_unwritten)
                && !(once
                    && (checked.iter().any(|(class, of)| of == name && above(class))
                        || model.associations().any(|own| matches!(own, Association::BelongsTo { name: of, optional, optional_unwritten, .. }
                            if of == name && required(*optional, *optional_unwritten)))))
                && let Some((_, validation)) = h.presence.iter().find(|(of, _)| of == name)
            {
                let check = ModelBodyItem::Validation { validation: validation.clone(), span: *span, leading_comments: Vec::new(), leading_blank_line: false };
                items.push(guarded(check, &h.guard));
                checked.push((h.class.clone(), name.clone()));
            }
        }
        h.items = items;
    }
}

/// The constants, classes and class methods a class body gives the class itself.
fn own_names(stmts: &[ruby_prism::Node<'_>]) -> Vec<String> {
    let mut names = Vec::new();
    for stmt in stmts {
        if let Some(write) = stmt.as_constant_write_node() {
            names.push(constant_id_str(&write.name()).to_string());
        } else if let Some(path) = stmt.as_class_node().and_then(|c| class_name_path(&c)) {
            names.extend(path);
        } else if let Some(def) = stmt.as_def_node().filter(|d| d.receiver().is_some()) {
            names.push(constant_id_str(&def.name()).to_string());
        } else if let Some(body) = stmt.as_singleton_class_node().and_then(|c| c.body()) {
            for inner in flatten_statements(body) {
                if let Some(def) = inner.as_def_node() {
                    names.push(constant_id_str(&def.name()).to_string());
                } else if let Some(call) = inner.as_call_node().filter(|c| c.name().as_slice().starts_with(b"attr")) {
                    names.extend(call.arguments().iter().flat_map(|a| a.arguments().iter().collect::<Vec<_>>()).filter_map(|a| super::util::symbol_value(&a)));
                }
            }
        }
    }
    names
}

/// Whether `expr` reads one of `names` as the class body does: bare, or on `self`.
fn names_any(expr: &Expr, names: &[String]) -> bool {
    let has = |name: &Symbol| names.iter().any(|n| n == name.as_str());
    let here = match &*expr.node {
        ExprNode::Const { path } => path.first().is_some_and(has),
        ExprNode::Send { recv, method, .. } => recv.as_ref().is_none_or(|r| matches!(&*r.node, ExprNode::SelfRef)) && has(method),
        ExprNode::MethodRef { name, .. } => has(name),
        _ => false,
    };
    let mut found = here;
    expr.node.for_each_child(&mut |child| found = found || names_any(child, names));
    found
}
