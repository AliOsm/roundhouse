//! What a send on the receiver of `inherited(child)` runs.
//!
//! The hook runs before `child`'s own body, so `child.label` is answered by the class `child` was made from: the hook's
//! owner or a class under it, then their ancestors. A `label` outside that family never runs there.

use crate::App;
use crate::app::MixinKind;
use crate::det::HashSet;
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver, MethodVisibility};
use crate::expr::{Expr, ExprNode, LValue, SINGLETON_BODY};
use crate::ident::{ClassId, Symbol};

use super::SourceContractIndex;
use super::constructor::{ConstructorMutationContext, changes_lookup, leaves_constructors, literal_method_name, local_writes, lookup_primitive};

/// What every class answers with `Module`'s own method, which reads.
const CLASS_READS: &[&str] = &["name", "to_s", "superclass", "ancestors", "instance_methods"];

/// Subset of `CLASS_READS` (plus `inspect` / `object_id`) whose built-in
/// `Module`/`Kernel` definitions always return a scalar (`String`/`nil`/`Integer`),
/// never the class object itself. Passing the result of one to an outer call
/// (`ActiveSupport.underscore(child.name)`) never hands over `child`.
const CLASS_SCALAR_READS: &[&str] = &["name", "to_s", "inspect", "object_id"];

/// What a class is an instance of.
const CLASS_ANCESTORS: &[&str] = &["Class", "Module", "Object", "Kernel", "BasicObject"];

/// Classes of scalar values returned by `CLASS_SCALAR_READS` (`String`, `nil`, `Integer`)
/// and their shared ancestors.
const SCALAR_RESULT_CLASSES: &[&str] = &["String", "Integer", "Numeric", "NilClass", "Object", "Kernel", "BasicObject"];

/// Subset of `context.app_methods` (lookup-changing app methods) that could
/// dispatch on a scalar result of `CLASS_SCALAR_READS` (`String`/`nil`/`Integer`).
/// If any scalar/root class is dynamically opened with unknown mixins or
/// lookup-changing calls (e.g. `String.define_method`, `String.include Unknown`),
/// conservatively returns all of `context.app_methods`.
pub(super) fn scalar_lookup_changing_methods(
    app: &App,
    context: &ConstructorMutationContext<'_>,
) -> HashSet<Symbol> {
    if context.app_methods.is_empty() {
        return HashSet::default();
    }
    let is_scalar = |name: &str| SCALAR_RESULT_CLASSES.contains(&name.trim_start_matches("::"));
    let mut dynamic_scalar = false;
    let mut out = HashSet::default();
    for mixin in &app.module_mixins {
        if !is_scalar(mixin.target.as_str()) {
            continue;
        }
        let op = match mixin.kind {
            MixinKind::Prepend => "prepend",
            MixinKind::Include => "include",
        };
        if !includer_meta_op_unmodified(app, Some(mixin.target.as_str()), op) {
            dynamic_scalar = true;
            break;
        }
        match known_mixin_methods(app, mixin.module.as_str(), mixin.kind == MixinKind::Prepend, false) {
            Some(defined) => {
                for m in defined {
                    if context.app_methods.contains(&m) {
                        out.insert(m);
                    }
                }
            }
            None => {
                dynamic_scalar = true;
                break;
            }
        }
    }
    if !dynamic_scalar {
        for class in super::classes(app) {
            if is_scalar(class.name.0.as_str()) {
                if !class.conditional_definitions.is_empty() {
                    dynamic_scalar = true;
                    break;
                }
                if class.includes().next().is_some()
                    && !includer_meta_op_unmodified(app, Some(class.name.0.as_str()), "include")
                {
                    dynamic_scalar = true;
                    break;
                }
                for inc in class.includes() {
                    match known_mixin_methods(app, inc.0.as_str(), false, false) {
                        Some(defined) => {
                            for m in defined {
                                if context.app_methods.contains(&m) {
                                    out.insert(m);
                                }
                            }
                        }
                        None => {
                            dynamic_scalar = true;
                            break;
                        }
                    }
                }
                if dynamic_scalar {
                    break;
                }
                for call in class.calls() {
                    if !record_safe_class_body_call(app, call, &mut out, Some(&context.app_methods)) {
                        dynamic_scalar = true;
                        break;
                    }
                }
                if dynamic_scalar {
                    break;
                }
                for method in class.methods() {
                    if is_core_lifecycle_callback(method.name.as_str())
                        || method.name.as_str() == "method_missing"
                        || is_core_meta_op(method.name.as_str())
                    {
                        dynamic_scalar = true;
                        break;
                    }
                    if method.receiver == MethodReceiver::Instance && context.app_methods.contains(&method.name) {
                        out.insert(method.name.clone());
                    }
                }
                if dynamic_scalar {
                    break;
                }
            }
        }
    }
    if !dynamic_scalar {
        for class in super::classes(app) {
            for (_, value) in class.constants() {
                if spelling(value).is_some_and(|name| is_scalar(&name)) {
                    dynamic_scalar = true;
                    break;
                }
                if !check_acts_on_classes_for_scalar(app, value, value, SCALAR_RESULT_CLASSES, &context.app_methods, &mut out) {
                    dynamic_scalar = true;
                    break;
                }
            }
            if dynamic_scalar {
                break;
            }
        }
        if !dynamic_scalar {
            crate::lower::for_each_owned_hook_body_ref(app, &mut |_, body| {
                if !dynamic_scalar
                    && !check_acts_on_classes_for_scalar(app, body, body, SCALAR_RESULT_CLASSES, &context.app_methods, &mut out)
                {
                    dynamic_scalar = true;
                }
            });
        }
        if !dynamic_scalar {
            fn in_program_scalar(
                app: &App,
                items: &[crate::app::ProgramItem],
                app_methods: &HashSet<Symbol>,
                out: &mut HashSet<Symbol>,
            ) -> bool {
                items.iter().all(|item| match item {
                    crate::app::ProgramItem::Statement(expr) => {
                        check_acts_on_classes_for_scalar(app, expr, expr, SCALAR_RESULT_CLASSES, app_methods, out)
                    }
                    crate::app::ProgramItem::Branch { condition, then_items, else_items, .. } => {
                        check_acts_on_classes_for_scalar(app, condition, condition, SCALAR_RESULT_CLASSES, app_methods, out)
                            && in_program_scalar(app, then_items, app_methods, out)
                            && in_program_scalar(app, else_items, app_methods, out)
                    }
                    _ => true,
                })
            }
            let boot_ok = app.boot_program.iter().all(|e| {
                check_acts_on_classes_for_scalar(app, e, e, SCALAR_RESULT_CLASSES, &context.app_methods, &mut out)
            });
            let files_ok = boot_ok
                && app.file_programs.iter().all(|p| in_program_scalar(app, &p.items, &context.app_methods, &mut out));
            if !files_ok {
                dynamic_scalar = true;
            }
        }
    }
    if dynamic_scalar {
        return context.app_methods.clone();
    }
    out
}

pub(super) struct ReceiverMethods {
    /// Methods sent directly to `child` that leave constructor lookup alone.
    pub(super) harmless: HashSet<Symbol>,
    /// Zero-arg built-in scalar queries on `child` (`child.name`, etc.) that
    /// are guaranteed to dispatch to `Module`/`Kernel` rather than any app
    /// override and therefore never pass `child` itself into an enclosing call.
    pub(super) scalar: HashSet<Symbol>,
}

/// Of the methods `hook` calls on its receiver, the ones the owner's family answers with definitions that all leave
/// constructor lookup alone, plus proven built-in scalar queries. Empty where that cannot be told.
pub(super) fn harmless_methods(
    app: &App,
    index: &SourceContractIndex<'_>,
    context: &ConstructorMutationContext<'_>,
    owner: &ClassId,
    hook: &MethodDef,
) -> ReceiverMethods {
    let (mut called, mut given_code, mut has_args_or_block) = (HashSet::default(), HashSet::default(), HashSet::default());
    if let Some(receiver) = hook.params.first().map(|param| &param.name) {
        // `child = Other`: what it is called on is no longer the new class.
        let (written, bound) = local_writes(hook, receiver);
        if !written.is_empty() || bound {
            return ReceiverMethods { harmless: HashSet::default(), scalar: HashSet::default() };
        }
        for expr in hook.params.iter().filter_map(|param| param.default.as_ref()).chain([&hook.body]) {
            called_on(expr, receiver, &mut called, &mut given_code, &mut has_args_or_block);
        }
    }
    let scalar_candidates: HashSet<Symbol> = called
        .iter()
        .filter(|name| CLASS_SCALAR_READS.contains(&name.as_str()) && !has_args_or_block.contains(*name))
        .cloned()
        .collect();
    called.retain(|name| context.app_methods.contains(name) && !given_code.contains(name));
    if called.is_empty() && scalar_candidates.is_empty() {
        return ReceiverMethods { harmless: called, scalar: HashSet::default() };
    }
    let family = Family::of(index, owner);
    let mut query_names = called.clone();
    query_names.extend(scalar_candidates.iter().cloned());
    let Some(extended) = family.extended_modules(app, index, context, &query_names) else {
        return ReceiverMethods { harmless: HashSet::default(), scalar: HashSet::default() };
    };
    let hook_given_class = given_the_class(app, hook);
    let mut scalar = HashSet::default();
    if hook_given_class {
        for name in &scalar_candidates {
            let overridden_in_family = super::methods(app).any(|(class, method)| {
                method.name == *name
                    && match method.receiver {
                        MethodReceiver::Class => family.classes.contains(class) || family.modules.contains(class),
                        MethodReceiver::Instance => extended.contains(class),
                    }
            });
            if !overridden_in_family && core_answers(app, index, context, name) {
                scalar.insert(name.clone());
            }
        }
    }
    called.retain(|name| {
        let mut answered = false;
        let harmless = super::methods(app).filter(|(_, method)| method.name == *name).all(|(class, method)| {
            let runs = match method.receiver {
                MethodReceiver::Class => family.classes.contains(class) || family.modules.contains(class),
                MethodReceiver::Instance => extended.contains(class),
            };
            answered |= runs && method.receiver == MethodReceiver::Class && family.line.contains(class);
            // A private one isn't what an explicit receiver runs: `method_missing` is.
            let mut code = method.params.iter().filter_map(|param| param.default.as_ref()).chain([&method.body]);
            !runs || (method.visibility == MethodVisibility::Public && !code.any(hands_over_self) && !changes_lookup(method, context))
        });
        // Ruby's own answers where the family defines none: another class's `name` is not what `child.name` runs.
        harmless && (answered || (CLASS_READS.contains(&name.as_str()) && hook_given_class && core_answers(app, index, context, name)))
    });
    called.extend(scalar.iter().cloned());
    ReceiverMethods { harmless: called, scalar }
}

/// Whether `Module`'s own `name` is what a class answers with. Not once the app touches a class every class is an instance of
/// in a way that could alter `name` or `method_missing` (unknown mixins, dynamic definitions, visibility changes naming it, or
/// aliasing the class where the alias may mutate or escape). Known source mixins whose full closure leaves `name` and
/// `method_missing` untouched, literal visibility changes naming unrelated methods, and strictly read-only local aliases
/// (`owner ||= Object` used only for truthiness / `const_get`) keep `Module`'s own answer intact.
fn core_answers(app: &App, index: &SourceContractIndex<'_>, context: &ConstructorMutationContext<'_>, name: &Symbol) -> bool {
    let core = |target: &str| CLASS_ANCESTORS.contains(&target.trim_start_matches("::"));
    let mut touched = app.module_mixins.iter().any(|mixin| {
        if !core(mixin.target.as_str()) {
            return false;
        }
        let op = match mixin.kind {
            MixinKind::Prepend => "prepend",
            MixinKind::Include => "include",
        };
        !core_meta_op_unmodified(app, op)
            || !known_mixin_methods(app, mixin.module.as_str(), mixin.kind == MixinKind::Prepend, true)
                .is_some_and(|defined| !defined.contains(name))
    }) || super::classes(app).any(|class| {
        class
            .constants()
            .any(|(_, value)| acts_on_core_method(app, value, value, name) || spelling(value).is_some_and(|n| core(&n)))
            || (core(class.name.0.as_str()) && !core_reopening_preserves_method(app, class, name))
    });
    if !touched {
        crate::lower::for_each_owned_hook_body_ref(app, &mut |_, body| {
            touched = touched || acts_on_core_method(app, body, body, name);
        });
    }
    if !touched {
        fn in_program(app: &App, items: &[crate::app::ProgramItem], name: &Symbol) -> bool {
            items.iter().any(|item| match item {
                crate::app::ProgramItem::Statement(expr) => acts_on_core_method(app, expr, expr, name),
                crate::app::ProgramItem::Branch { condition, then_items, else_items, .. } => {
                    acts_on_core_method(app, condition, condition, name)
                        || in_program(app, then_items, name)
                        || in_program(app, else_items, name)
                }
                _ => false,
            })
        }
        touched = app.boot_program.iter().any(|e| acts_on_core_method(app, e, e, name))
            || app.file_programs.iter().any(|program| in_program(app, &program.items, name));
    }
    !touched
        && !super::methods(app).any(|(class, method)| {
            method.name == *name
                && method.receiver == MethodReceiver::Instance
                && index.modules.contains(class)
                // A private one is not what `child.name` runs: `method_missing` is.
                && (method.visibility != MethodVisibility::Public
                    || method.params.iter().filter_map(|param| param.default.as_ref()).chain([&method.body]).any(hands_over_self)
                    || changes_lookup(method, context))
        })
}

/// Ruby lifecycle hooks whose definition on a reopened core/scalar class or a
/// mixin applied to `CLASS_ANCESTORS` can trigger arbitrary method definitions
/// whenever another method is added, aliased, or mixed in.
fn is_core_lifecycle_callback(name: &str) -> bool {
    matches!(
        name,
        "method_added" | "singleton_method_added"
            | "method_removed" | "singleton_method_removed"
            | "method_undefined" | "singleton_method_undefined"
            | "included" | "extended" | "prepended"
            | "append_features" | "prepend_features" | "extend_object"
            | "inherited"
    )
}

/// Ruby meta-operations that this analysis accepts as built-in primitives
/// (`include`, `prepend`, `extend`, visibility modifiers, `attr_*`, `alias_method`,
/// `send`, constructors). Overriding any of these on `CLASS_ANCESTORS` invalidates
/// reasoning that assumes their built-in behavior.
fn is_core_meta_op(name: &str) -> bool {
    matches!(
        name,
        "include"
            | "prepend"
            | "extend"
            | "private"
            | "public"
            | "protected"
            | "module_function"
            | "private_class_method"
            | "public_class_method"
            | "undef_method"
            | "remove_method"
            | "alias_method"
            | "define_method"
            | "define_singleton_method"
            | "attr"
            | "attr_reader"
            | "attr_writer"
            | "attr_accessor"
            | "mattr_reader"
            | "mattr_writer"
            | "mattr_accessor"
            | "cattr_reader"
            | "cattr_writer"
            | "cattr_accessor"
            | "thread_mattr_reader"
            | "thread_mattr_writer"
            | "thread_mattr_accessor"
            | "thread_cattr_reader"
            | "thread_cattr_writer"
            | "thread_cattr_accessor"
            | "send"
            | "public_send"
            | "__send__"
            | "class_eval"
            | "module_eval"
            | "instance_eval"
            | "eval"
            | "new"
            | "allocate"
    )
}

/// Whether `op` has not been overridden, aliased, or mixed in on any of
/// `CLASS_ANCESTORS` (`Object`, `Module`, `Class`, `Kernel`, `BasicObject`).
fn core_meta_op_unmodified(app: &App, op: &str) -> bool {
    let mut visited: HashSet<String> = HashSet::default();
    let mut queue: Vec<String> = CLASS_ANCESTORS.iter().map(|s| (*s).to_string()).collect();

    while let Some(cur) = queue.pop() {
        if !visited.insert(cur.clone()) {
            continue;
        }
        let is_core = CLASS_ANCESTORS.contains(&cur.as_str());
        let matches_cur = |k: &ClassId| k.0.as_str().trim_start_matches("::") == cur;
        for (owner, pruned) in &app.pruned_concern_methods {
            if !matches_cur(owner) {
                continue;
            }
            if pruned.iter().any(|(_, m)| {
                m.as_str() == op || m.as_str() == "method_missing" || is_core_lifecycle_callback(m.as_str())
            }) {
                return false;
            }
        }
        let decls: Vec<&LibraryClass> = app
            .library_classes
            .iter()
            .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == cur)
            .collect();
        if !is_core && decls.is_empty() {
            return false;
        }
        for lc in decls {
            if !lc.conditional_definitions.is_empty() {
                return false;
            }
            if lc.methods().any(|m| {
                m.name.as_str() == op
                    || m.name.as_str() == "method_missing"
                    || (is_core && is_core_lifecycle_callback(m.name.as_str()))
            }) {
                return false;
            }
            for inc in lc.includes() {
                let Some(targets) = resolve_module_candidates(app, Some(lc), inc.0.as_str(), true) else {
                    return false;
                };
                queue.extend(targets);
            }
            for call in lc.calls() {
                if let ExprNode::Send { recv, method, args, block, .. } = &*call.node {
                    if block.is_some() {
                        return false;
                    }
                    let cname = method.as_str();
                    if recv.is_none() && matches!(cname, "include" | "prepend" | "extend") {
                        for arg in args {
                            if matches!(&*arg.node, ExprNode::SelfRef) {
                                continue;
                            }
                            let Some(raw) = spelling(arg) else { return false };
                            let Some(targets) = resolve_module_candidates(app, Some(lc), &raw, false) else {
                                return false;
                            };
                            queue.extend(targets);
                        }
                    } else if recv.is_none() && cname == "alias_method" {
                        let Some(lit) = args.first().and_then(literal_method_name) else {
                            return false;
                        };
                        if lit == op || lit == "method_missing" || is_core_lifecycle_callback(lit) {
                            return false;
                        }
                    } else if recv.is_none()
                        && matches!(cname, "private" | "public" | "protected" | "module_function" | "undef_method" | "remove_method")
                    {
                        if args.iter().any(|a| literal_method_name(a).is_none_or(|lit| lit == op || lit == "method_missing")) {
                            return false;
                        }
                    } else if recv.is_none() && matches!(cname, "freeze") && args.is_empty() {
                        // benign
                    } else if is_core {
                        return false;
                    }
                } else if is_core {
                    return false;
                }
            }
        }
        for mixin in &app.module_mixins {
            if mixin.target.as_str().trim_start_matches("::") == cur {
                queue.push(mixin.module.as_str().trim_start_matches("::").to_string());
            }
        }
    }
    true
}

/// Whether calling meta-operation `op` (e.g. `attr_reader`, `extend`, `include`,
/// `prepend`, visibility) on `includer_name` (or on a `CLASS_ANCESTORS` receiver when
/// `includer_name` is `None`) provably dispatches to Ruby's built-in operation.
fn includer_meta_op_unmodified(app: &App, includer_name: Option<&str>, op: &str) -> bool {
    if !core_meta_op_unmodified(app, op) {
        return false;
    }
    let Some(target) = includer_name.map(|s| s.trim_start_matches("::")) else {
        return true;
    };
    let matches_target = |k: &ClassId| k.0.as_str().trim_start_matches("::") == target;
    for (owner, pruned) in &app.pruned_concern_methods {
        if matches_target(owner)
            && pruned.iter().any(|(r, m)| {
                *r == MethodReceiver::Class && (m.as_str() == op || m.as_str() == "method_missing")
            })
        {
            return false;
        }
    }
    let is_builtin = CLASS_ANCESTORS.contains(&target) || SCALAR_RESULT_CLASSES.contains(&target);
    let decls: Vec<&LibraryClass> = app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == target)
        .collect();
    if decls.is_empty() {
        return is_builtin;
    }
    let mut extended_mods: Vec<String> = Vec::new();
    for lc in &decls {
        if !lc.conditional_definitions.is_empty() {
            return false;
        }
        if lc.methods().any(|m| {
            m.receiver == MethodReceiver::Class
                && (m.name.as_str() == op || m.name.as_str() == "method_missing")
        }) {
            return false;
        }
        for call in lc.calls() {
            if let ExprNode::Send { recv, method, args, block, .. } = &*call.node {
                if block.is_some() {
                    return false;
                }
                let cname = method.as_str();
                if recv.is_none() && cname == "extend" {
                    for arg in args {
                        if matches!(&*arg.node, ExprNode::SelfRef) {
                            extended_mods.push(target.to_string());
                            continue;
                        }
                        let Some(raw) = spelling(arg) else { return false };
                        if raw.trim_start_matches("::") == "ActiveSupport::Concern" {
                            continue;
                        }
                        let Some(targets) = resolve_module_candidates(app, Some(lc), &raw, false) else {
                            return false;
                        };
                        if targets.is_empty() {
                            return false;
                        }
                        extended_mods.extend(targets);
                    }
                } else if recv.is_none()
                    && matches!(cname, "define_singleton_method" | "class_eval" | "module_eval" | "instance_eval" | "eval" | "send" | "public_send" | "__send__")
                {
                    return false;
                }
            }
        }
    }
    let cm = format!("{target}::ClassMethods");
    if app.library_classes.iter().any(|lc| lc.name.0.as_str().trim_start_matches("::") == cm) {
        extended_mods.push(cm);
    }
    let mut ext_visited: HashSet<String> = HashSet::default();
    while let Some(em) = extended_mods.pop() {
        if !ext_visited.insert(em.clone()) {
            continue;
        }
        let em_decls: Vec<&LibraryClass> = app
            .library_classes
            .iter()
            .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == em)
            .collect();
        if em_decls.is_empty() {
            return false;
        }
        for lc in em_decls {
            if !lc.conditional_definitions.is_empty() {
                return false;
            }
            if lc.methods().any(|m| {
                m.receiver == MethodReceiver::Instance
                    && (m.name.as_str() == op || m.name.as_str() == "method_missing")
            }) {
                return false;
            }
            for inc in lc.includes() {
                let Some(targets) = resolve_module_candidates(app, Some(lc), inc.0.as_str(), true) else {
                    return false;
                };
                extended_mods.extend(targets);
            }
        }
    }
    true
}

/// Whether reopening a core class (`Object`, `Module`, `Class`, `Kernel`, `BasicObject`)
/// directly in source provably leaves `name` and `method_missing` intact.
fn core_reopening_preserves_method(app: &App, class: &LibraryClass, name: &Symbol) -> bool {
    if !class.conditional_definitions.is_empty() {
        return false;
    }
    if class.methods().any(|m| {
        m.name == *name
            || m.name.as_str() == "method_missing"
            || is_core_lifecycle_callback(m.name.as_str())
            || is_core_meta_op(m.name.as_str())
    }) {
        return false;
    }
    if class.includes().next().is_some() && !core_meta_op_unmodified(app, "include") {
        return false;
    }
    for inc in class.includes() {
        if !known_mixin_methods(app, inc.0.as_str(), false, true)
            .is_some_and(|defined| !defined.contains(name))
        {
            return false;
        }
    }
    let mut touched_names = HashSet::default();
    for call in class.calls() {
        if !record_safe_class_body_call(app, call, &mut touched_names, None) {
            return false;
        }
    }
    !touched_names.contains(name)
}

/// Compute the enclosing namespace prefixes actually opened by `lc`, matching Ruby's
/// lexical lookup (`LexicalScope::for_library_class`): `module Scope::Outer` opens
/// `Scope::Outer` without opening `Scope`. Returns `None` if duplicate segments make
/// `unopened_name_segments` ambiguous so callers inspect all prefixes conservatively.
fn opened_prefixes(lc: &LibraryClass) -> Option<Vec<String>> {
    let full = lc.name.0.as_str().trim_start_matches("::");
    if full.is_empty() {
        return Some(Vec::new());
    }
    let segs: Vec<&str> = full.split("::").collect();
    if segs.len() == 1 {
        return Some(vec![full.to_string()]);
    }
    let mut distinct = HashSet::default();
    if segs.iter().any(|s| !distinct.insert(*s)) {
        return None;
    }
    let mut opened = Vec::with_capacity(segs.len());
    for i in 1..segs.len() {
        if !lc.unopened_name_segments.iter().any(|u| u.as_str() == segs[i]) {
            opened.push(segs[..i].join("::"));
        }
    }
    opened.push(full.to_string());
    Some(opened)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CollectionKind {
    Array,
    Set,
}

/// Whether an expression is strictly side-effect-free (no method calls,
/// no diagnostics, no nested defs, and Hash keys restricted to scalar literals
/// so Hash construction cannot invoke a custom `#hash` / `#eql?`).
fn is_pure_value_expr(expr: &Expr) -> bool {
    if expr.diagnostic().is_some() || expr.nested_def().is_some() {
        return false;
    }
    match &*expr.node {
        ExprNode::Lit { .. }
        | ExprNode::Const { .. }
        | ExprNode::Var { .. }
        | ExprNode::Ivar { .. }
        | ExprNode::SelfRef => true,
        ExprNode::Array { elements, .. } => elements.iter().all(is_pure_value_expr),
        ExprNode::Hash { entries, .. } => entries
            .iter()
            .all(|(k, v)| matches!(&*k.node, ExprNode::Lit { .. }) && is_pure_value_expr(v)),
        _ => false,
    }
}

/// Whether `name` (`"Array"` or `"Set"`) resolves unshadowed to the top-level
/// built-in class inside `enclosing_lc` (no lexical, ancestor, or top-level
/// constant/class shadows it).
fn unshadowed_builtin_collection_const(app: &App, enclosing_lc: &LibraryClass, name: &str) -> bool {
    // Reject if any top-level hosted constant shadows `Array`/`Set`.
    if app
        .library_classes
        .iter()
        .any(|lc| lc.hosted_constants().any(|(sym, _)| sym.as_str() == name))
    {
        return false;
    }
    // Check lexical prefixes and ancestors via `resolve_module_candidates`:
    // if `resolve_module_candidates` returns `None` or any scoped candidate
    // other than bare `name`, a lexical/ancestor constant or class shadows it.
    let Some(candidates) = resolve_module_candidates(app, Some(enclosing_lc), name, false) else {
        return false;
    };
    if candidates.len() != 1 || candidates[0] != name {
        return false;
    }
    // Also reject if any lexical prefix of `enclosing_lc` defines a non-module
    // class/model/controller or constant named `name`.
    let mut scope = enclosing_lc.name.0.as_str().trim_start_matches("::");
    while !scope.is_empty() {
        let nested = format!("{scope}::{name}");
        if app.library_classes.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == nested)
            || app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == nested)
            || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == nested)
            || app
                .library_classes
                .iter()
                .filter(|c| c.name.0.as_str().trim_start_matches("::") == scope)
                .any(|c| c.own_constants().any(|(s, _)| s.as_str() == name))
        {
            return false;
        }
        scope = scope.rsplit_once("::").map_or("", |(prefix, _)| prefix);
    }
    true
}

/// Whether calling `<class_name>.new` on built-in `Array` or `Set` provably
/// invokes Ruby's built-in constructor (not a custom `def self.new`, `allocate`,
/// or `initialize` override on `Array`/`Set` or `CLASS_ANCESTORS`).
fn builtin_collection_constructor_unmodified(app: &App, class_name: &str) -> bool {
    if !core_meta_op_unmodified(app, "new") || !core_meta_op_unmodified(app, "allocate") {
        return false;
    }
    if app
        .module_mixins
        .iter()
        .any(|m| m.target.as_str().trim_start_matches("::") == class_name)
    {
        return false;
    }
    for lc in &app.library_classes {
        if lc.name.0.as_str().trim_start_matches("::") != class_name {
            continue;
        }
        if !lc.conditional_definitions.is_empty()
            || lc.includes().next().is_some()
            || lc.calls().next().is_some()
        {
            return false;
        }
        if lc.methods().any(|m| {
            matches!(m.name.as_str(), "new" | "allocate" | "initialize" | "method_missing")
                || is_core_lifecycle_callback(m.name.as_str())
        }) {
            return false;
        }
    }
    true
}

/// Whether an expression directly constructs an unshadowed built-in `Array` or
/// `Set` (`[]`, `Array.new`, `Set.new`) without side effects.
fn builtin_collection_init_kind(
    app: &App,
    enclosing_lc: &LibraryClass,
    expr: &Expr,
) -> Option<CollectionKind> {
    if expr.diagnostic().is_some() || expr.nested_def().is_some() {
        return None;
    }
    match &*expr.node {
        ExprNode::Array { elements, .. } => {
            elements.iter().all(is_pure_value_expr).then_some(CollectionKind::Array)
        }
        ExprNode::Send { recv: Some(r), method, args, block: None, .. }
            if method.as_str() == "new" && args.is_empty() =>
        {
            let raw = spelling(r)?;
            let kind = if let Some(rooted) = raw.strip_prefix("::") {
                match rooted {
                    "Array" => Some((CollectionKind::Array, "Array")),
                    "Set" => Some((CollectionKind::Set, "Set")),
                    _ => None,
                }
            } else {
                match raw.as_str() {
                    "Array" if unshadowed_builtin_collection_const(app, enclosing_lc, "Array") => {
                        Some((CollectionKind::Array, "Array"))
                    }
                    "Set" if unshadowed_builtin_collection_const(app, enclosing_lc, "Set") => {
                        Some((CollectionKind::Set, "Set"))
                    }
                    _ => None,
                }
            };
            kind.and_then(|(k, name)| builtin_collection_constructor_unmodified(app, name).then_some(k))
        }
        _ => None,
    }
}

/// Whether `Array` and `Set` have not been reopened or mutated via standalone
/// mixins / runtime sends that could turn `<<`/`push`/`add` into arbitrary code execution.
fn builtin_collections_unmodified(app: &App) -> bool {
    if app
        .module_mixins
        .iter()
        .any(|m| matches!(m.target.as_str().trim_start_matches("::"), "Array" | "Set"))
    {
        return false;
    }
    let mut mutates_collection = false;
    fn scan_collection_mutation(expr: &Expr, hit: &mut bool) {
        if *hit {
            return;
        }
        if let ExprNode::Send { recv: Some(r), method, .. } = &*expr.node
            && spelling(r).is_some_and(|s| matches!(s.trim_start_matches("::"), "Array" | "Set"))
            && matches!(
                method.as_str(),
                "include"
                    | "prepend"
                    | "extend"
                    | "define_method"
                    | "alias_method"
                    | "class_eval"
                    | "module_eval"
                    | "instance_eval"
                    | "send"
                    | "__send__"
                    | "public_send"
            )
        {
            *hit = true;
            return;
        }
        expr.node.for_each_child(&mut |c| scan_collection_mutation(c, hit));
    }
    for stmt in &app.boot_program {
        scan_collection_mutation(stmt, &mut mutates_collection);
    }
    for lc in &app.library_classes {
        let name = lc.name.0.as_str().trim_start_matches("::");
        if matches!(name, "Array" | "Set") {
            if !lc.conditional_definitions.is_empty() || lc.includes().next().is_some() {
                return false;
            }
            for m in lc.methods() {
                if matches!(m.name.as_str(), "<<" | "push" | "add" | "method_missing")
                    || is_core_lifecycle_callback(m.name.as_str())
                {
                    return false;
                }
            }
            if lc.calls().next().is_some() {
                return false;
            }
        }
        for call in lc.calls() {
            scan_collection_mutation(call, &mut mutates_collection);
        }
        for m in lc.methods() {
            for p in &m.params {
                if let Some(d) = &p.default {
                    scan_collection_mutation(d, &mut mutates_collection);
                }
            }
            scan_collection_mutation(&m.body, &mut mutates_collection);
        }
    }
    crate::lower::for_each_emit_body_ref(app, &mut |e| {
        scan_collection_mutation(e, &mut mutates_collection);
    });
    !mutates_collection
}

/// Verify that `ivar_name` on `decls` is initialized to a built-in `Array`/`Set`
/// and never assigned a non-collection value in class-body writes or methods.
/// Returns `Some(CollectionKind)` (yielding `Set` if any initializer is `Set.new`).
fn ivar_builtin_collection_kind(
    app: &App,
    decls: &[&LibraryClass],
    ivar_name: &str,
) -> Option<CollectionKind> {
    fn check_writes(
        app: &App,
        lc: &LibraryClass,
        expr: &Expr,
        ivar_name: &str,
        kind: &mut Option<CollectionKind>,
        bad: &mut bool,
    ) {
        if *bad {
            return;
        }
        match &*expr.node {
            ExprNode::Assign { target: LValue::Ivar { name }, value }
            | ExprNode::OpAssign { target: LValue::Ivar { name }, value, .. }
                if name.as_str() == ivar_name =>
            {
                if let Some(k) = builtin_collection_init_kind(app, lc, value) {
                    *kind = match (*kind, k) {
                        (_, CollectionKind::Set) | (Some(CollectionKind::Set), _) => {
                            Some(CollectionKind::Set)
                        }
                        _ => Some(CollectionKind::Array),
                    };
                } else {
                    *bad = true;
                }
            }
            _ => {}
        }
        expr.node
            .for_each_child(&mut |c| check_writes(app, lc, c, ivar_name, kind, bad));
    }

    let mut kind: Option<CollectionKind> = None;
    let mut bad = false;
    for lc in decls {
        for var_expr in lc.ran.variables() {
            check_writes(app, lc, var_expr, ivar_name, &mut kind, &mut bad);
        }
        for call in lc.calls() {
            check_writes(app, lc, call, ivar_name, &mut kind, &mut bad);
        }
        for m in lc.methods() {
            if m.receiver == MethodReceiver::Class {
                for p in &m.params {
                    if let Some(default) = &p.default {
                        check_writes(app, lc, default, ivar_name, &mut kind, &mut bad);
                    }
                }
                check_writes(app, lc, &m.body, ivar_name, &mut kind, &mut bad);
            }
        }
    }
    if bad { None } else { kind }
}

/// Resolve a constant spelling `raw` lexically and through included/prepended
/// ancestors of `enclosing_lc` against known `app.library_classes` module names.
/// Returns `None` when constant resolution cannot be established safely (e.g.,
/// an unknown ancestor module or a shadowing non-module constant/alias).
/// When `may_be_rooted` is true (used for `lc.includes()`, where ingest strips a
/// leading `::` from `include ::Helper`), includes any distinct top-level `::raw`
/// module alongside lexical/ancestor candidates so neither can slip past inspection.
fn resolve_module_candidates(
    app: &App,
    enclosing_lc: Option<&LibraryClass>,
    raw: &str,
    may_be_rooted: bool,
) -> Option<Vec<String>> {
    if let Some(rooted) = raw.strip_prefix("::") {
        return Some(vec![rooted.to_string()]);
    }
    let first_seg = raw.split("::").next().unwrap_or(raw);
    let has_module = |name: &str| {
        app.library_classes
            .iter()
            .any(|lc| lc.is_module && lc.name.0.as_str().trim_start_matches("::") == name)
    };
    let has_any_type = |name: &str| {
        app.library_classes
            .iter()
            .any(|lc| lc.name.0.as_str().trim_start_matches("::") == name)
            || app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == name)
            || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == name)
    };
    let prefix_defines_own_const = |prefix: &str, seg: &str| {
        app.library_classes
            .iter()
            .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == prefix)
            .any(|lc| lc.own_constants().any(|(sym, _)| sym.as_str() == seg))
    };

    let mut out = Vec::new();
    let mut found_lexical = false;
    let mut ambiguous_lexical = false;
    if let Some(lc) = enclosing_lc {
        match opened_prefixes(lc) {
            Some(prefixes) => {
                for prefix in prefixes.into_iter().rev() {
                    if prefix_defines_own_const(&prefix, first_seg) {
                        return None;
                    }
                    let candidate = format!("{prefix}::{raw}");
                    if has_module(&candidate) {
                        out.push(candidate);
                        found_lexical = true;
                        break;
                    }
                    let first_cand = format!("{prefix}::{first_seg}");
                    if has_any_type(&first_cand) {
                        return None;
                    }
                }
            }
            None => {
                ambiguous_lexical = true;
                // Duplicate segment names in `lc.name`: conservatively include every
                // matching prefix candidate so we cannot pick the wrong sibling.
                let mut scope = lc.name.0.as_str().trim_start_matches("::");
                while !scope.is_empty() {
                    if prefix_defines_own_const(scope, first_seg) {
                        return None;
                    }
                    let candidate = format!("{scope}::{raw}");
                    if has_module(&candidate) && !out.iter().any(|c| c == &candidate) {
                        out.push(candidate);
                    } else if has_any_type(&format!("{scope}::{first_seg}")) && !has_module(&candidate) {
                        return None;
                    }
                    scope = scope.rsplit_once("::").map_or("", |(prefix, _)| prefix);
                }
            }
        }

        // Ruby checks included/prepended ancestors before top-level `Object`.
        if !found_lexical || ambiguous_lexical {
            let cur_name = lc.name.0.as_str().trim_start_matches("::");
            let mut anc_visited: HashSet<String> = HashSet::default();
            let mut anc_queue: Vec<String> = Vec::new();
            let enqueue_ancestors = |owner_name: &str, owner_lc: &LibraryClass, skip_raw: Option<&str>, q: &mut Vec<String>| {
                for inc in owner_lc.includes() {
                    let s = inc.0.as_str().trim_start_matches("::");
                    if skip_raw != Some(s) && s != owner_name {
                        q.push(s.to_string());
                    }
                }
                for call in owner_lc.calls() {
                    if let ExprNode::Send { recv: None, method, args, block: None, .. } = &*call.node
                        && matches!(method.as_str(), "include" | "prepend")
                    {
                        for arg in args {
                            if let Some(sp) = spelling(arg) {
                                let s = sp.trim_start_matches("::");
                                if skip_raw != Some(s) && s != owner_name {
                                    q.push(s.to_string());
                                }
                            }
                        }
                    }
                }
                for mixin in &app.module_mixins {
                    if mixin.target.as_str().trim_start_matches("::") == owner_name {
                        let s = mixin.module.as_str().trim_start_matches("::");
                        if skip_raw != Some(s) && s != owner_name {
                            q.push(s.to_string());
                        }
                    }
                }
            };

            // Seed from all openings of `enclosing_lc`.
            for decl in app
                .library_classes
                .iter()
                .filter(|c| c.name.0.as_str().trim_start_matches("::") == cur_name)
            {
                enqueue_ancestors(cur_name, decl, Some(raw), &mut anc_queue);
            }

            while let Some(anc) = anc_queue.pop() {
                if !anc_visited.insert(anc.clone()) {
                    continue;
                }
                let anc_decls: Vec<&LibraryClass> = app
                    .library_classes
                    .iter()
                    .filter(|c| c.name.0.as_str().trim_start_matches("::") == anc)
                    .collect();
                if anc_decls.is_empty()
                    || anc_decls.iter().any(|c| !c.is_module || !c.conditional_definitions.is_empty())
                {
                    // Unknown ancestor: cannot rule out `anc::<raw>` shadowing top-level.
                    return None;
                }
                if prefix_defines_own_const(&anc, first_seg) {
                    return None;
                }
                let candidate = format!("{anc}::{raw}");
                if has_module(&candidate) {
                    if !out.iter().any(|c| c == &candidate) {
                        out.push(candidate);
                    }
                } else if has_any_type(&format!("{anc}::{first_seg}")) {
                    return None;
                }
                for anc_lc in anc_decls {
                    enqueue_ancestors(&anc, anc_lc, None, &mut anc_queue);
                }
            }
        }
    }
    if out.is_empty() || (may_be_rooted && has_module(raw) && !out.iter().any(|c| c == raw)) {
        out.push(raw.to_string());
    }
    Some(out)
}

/// Returns `Some(defined_methods)` iff mixing `module_name` (via `include` or `prepend`)
/// is provably free of `method_missing`, conditional definitions, dynamic/eval primitives,
/// unknown transitive mixins, and unmodeled hooks, and every method name the mixin could
/// define or alter visibility of is captured in `defined_methods`.
fn known_mixin_methods(
    app: &App,
    module_name: &str,
    is_prepend: bool,
    check_class_methods: bool,
) -> Option<HashSet<Symbol>> {
    let mut visited: HashSet<String> = HashSet::default();
    let mut visited_edges: HashSet<(String, Option<String>)> = HashSet::default();
    let mut queue: Vec<(String, bool, Option<String>)> =
        vec![(module_name.trim_start_matches("::").to_string(), true, None)];
    let mut defined: HashSet<Symbol> = HashSet::default();
    let mut uses_set_insert = false;
    let mut extended_targets: HashSet<String> = HashSet::default();

    while let Some((cur, is_direct, includer)) = queue.pop() {
        if !visited_edges.insert((cur.clone(), includer.clone())) {
            continue;
        }
        let first_visit = visited.insert(cur.clone());
        if app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == cur)
            || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == cur)
        {
            return None;
        }
        let decls: Vec<&LibraryClass> = app
            .library_classes
            .iter()
            .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == cur)
            .collect();
        if decls.is_empty() || decls.iter().any(|lc| !lc.is_module || !lc.conditional_definitions.is_empty()) {
            return None;
        }
        // Any recorded ActiveSupport::Concern `included`/`prepended` hook could run
        // arbitrary statements on the receiver class.
        let matches_cur = |k: &ClassId| k.0.as_str().trim_start_matches("::") == cur;
        if app.concern_model_items.keys().any(matches_cur)
            || app.concern_guarded_items.keys().any(matches_cur)
            || app.concern_prepended_items.keys().any(matches_cur)
            || app.concern_hook_aliases.keys().any(matches_cur)
            || app.concern_hook_definers.keys().any(matches_cur)
            || app.concern_dropped.keys().any(matches_cur)
            || app.included_blocks.keys().any(matches_cur)
            || app.concern_filters.keys().any(matches_cur)
            || app.concern_included_redefs.keys().any(matches_cur)
        {
            return None;
        }

        if first_visit {
            for (owner, pruned) in &app.pruned_concern_methods {
                if !matches_cur(owner) {
                    continue;
                }
                for (receiver, name) in pruned {
                    match receiver {
                        MethodReceiver::Instance => {
                            if name.as_str() == "method_missing"
                                || (check_class_methods && is_core_lifecycle_callback(name.as_str()))
                            {
                                return None;
                            }
                            defined.insert(name.clone());
                        }
                        MethodReceiver::Class => {
                            if name.as_str() == "method_missing" || is_core_lifecycle_callback(name.as_str()) {
                                return None;
                            }
                            if check_class_methods {
                                defined.insert(name.clone());
                            }
                        }
                    }
                }
            }
        }

        for lc in decls {
            for method in lc.methods() {
                match method.receiver {
                    MethodReceiver::Instance => {
                        if method.name.as_str() == "method_missing"
                            || (check_class_methods && is_core_lifecycle_callback(method.name.as_str()))
                        {
                            return None;
                        }
                        defined.insert(method.name.clone());
                    }
                    MethodReceiver::Class => {
                        let mname = method.name.as_str();
                        if is_direct {
                            if (!is_prepend && matches!(mname, "included" | "append_features"))
                                || (is_prepend && matches!(mname, "prepended" | "prepend_features"))
                            {
                                return None;
                            }
                        } else if matches!(mname, "included" | "append_features" | "prepended" | "prepend_features") {
                            // A transitively included module's `self.included(base)` already ran on its
                            // immediate includer `M` when `M` was defined; verify neither its parameter
                            // defaults nor its body can define arbitrary instance methods on `M` (and
                            // verify any modules it extends or macros it invokes on `base` resolve to
                            // unmodified built-in operations).
                            let hook_ok = method
                                .params
                                .iter()
                                .filter_map(|p| p.default.as_ref())
                                .chain(std::iter::once(&method.body))
                                .all(|expr| {
                                    hook_body_preserves_instance_methods(
                                        app,
                                        lc,
                                        includer.as_deref(),
                                        expr,
                                        check_class_methods,
                                        &mut queue,
                                        &mut defined,
                                        &mut uses_set_insert,
                                        &mut extended_targets,
                                    )
                                });
                            if !hook_ok {
                                return None;
                            }
                        }
                        if mname == "method_missing"
                            || (is_core_lifecycle_callback(mname)
                                && !matches!(mname, "included" | "append_features" | "prepended" | "prepend_features"))
                        {
                            return None;
                        }
                        if check_class_methods {
                            defined.insert(method.name.clone());
                        }
                    }
                }
            }
            if first_visit {
                if lc.includes().next().is_some()
                    && (!includer_meta_op_unmodified(app, Some(cur.as_str()), "include")
                        || !includer_meta_op_unmodified(app, Some(cur.as_str()), "extend"))
                {
                    return None;
                }
                for inc in lc.includes() {
                    let Some(targets) = resolve_module_candidates(app, Some(lc), inc.0.as_str(), true) else {
                        return None;
                    };
                    for target in targets {
                        queue.push((target, false, Some(cur.clone())));
                    }
                }
                for call in lc.calls() {
                    if !check_module_body_call(app, lc, call, &mut queue, &mut defined) {
                        return None;
                    }
                }
            }
        }
        if first_visit {
            for mixin in &app.module_mixins {
                if mixin.target.as_str().trim_start_matches("::") == cur {
                    if !includer_meta_op_unmodified(app, Some(cur.as_str()), "include")
                        || !includer_meta_op_unmodified(app, Some(cur.as_str()), "prepend")
                        || !includer_meta_op_unmodified(app, Some(cur.as_str()), "extend")
                    {
                        return None;
                    }
                    queue.push((
                        mixin.module.as_str().trim_start_matches("::").to_string(),
                        false,
                        Some(cur.clone()),
                    ));
                }
            }
            if check_class_methods {
                let class_methods_mod = format!("{cur}::ClassMethods");
                if app
                    .library_classes
                    .iter()
                    .any(|lc| lc.name.0.as_str().trim_start_matches("::") == class_methods_mod)
                {
                    queue.push((class_methods_mod, false, Some(cur.clone())));
                }
            }
        }
    }
    if uses_set_insert && !set_element_callbacks_unmodified(app, &visited, &extended_targets) {
        return None;
    }
    Some(defined)
}

/// When a transitive `self.included(base)` hook inserts `base` into a built-in
/// `Set`, `Set#<<` / `Set#add` invokes `base.hash` (and potentially `base.eql?`).
/// Refuse if any visited module, its `ClassMethods`, an extended module, or any
/// reopened `CLASS_ANCESTORS` defines or aliases `hash` or `eql?`.
fn set_element_callbacks_unmodified(
    app: &App,
    visited: &HashSet<String>,
    extended_targets: &HashSet<String>,
) -> bool {
    let is_hash_cb = |name: &str| matches!(name, "hash" | "eql?");
    for lc in &app.library_classes {
        let cname = lc.name.0.as_str().trim_start_matches("::");
        let in_class_ancestors = CLASS_ANCESTORS.contains(&cname);
        let in_visited = visited.contains(cname);
        let in_extended = extended_targets.contains(cname);
        let is_visited_cm = cname
            .strip_suffix("::ClassMethods")
            .is_some_and(|base| visited.contains(base));
        if !(in_class_ancestors || in_visited || in_extended || is_visited_cm) {
            continue;
        }
        for m in lc.methods() {
            if is_hash_cb(m.name.as_str())
                && (in_class_ancestors
                    || m.receiver == MethodReceiver::Class
                    || in_extended
                    || is_visited_cm)
            {
                return false;
            }
        }
        for call in lc.calls() {
            if let ExprNode::Send { recv: None, method, args, .. } = &*call.node
                && method.as_str() == "alias_method"
                && args.first().and_then(literal_method_name).is_some_and(is_hash_cb)
            {
                return false;
            }
        }
    }
    for (owner, pruned) in &app.pruned_concern_methods {
        let cname = owner.0.as_str().trim_start_matches("::");
        if visited.contains(cname) || extended_targets.contains(cname) || CLASS_ANCESTORS.contains(&cname) {
            if pruned.iter().any(|(_, name)| is_hash_cb(name.as_str())) {
                return false;
            }
        }
    }
    true
}

/// Whether a class-method setter body only writes an ivar/var or returns a pure value.
fn is_pure_setter_body(expr: &Expr) -> bool {
    if expr.diagnostic().is_some() || expr.nested_def().is_some() {
        return false;
    }
    match &*expr.node {
        ExprNode::Assign { target: LValue::Ivar { .. } | LValue::Var { .. }, value } => {
            is_pure_value_expr(value)
        }
        ExprNode::Seq { exprs } => exprs.iter().all(is_pure_setter_body),
        _ => is_pure_value_expr(expr),
    }
}

/// Whether a module-body call registers a class-level writer/accessor for `attr_name`.
fn call_declares_class_writer(call: &Expr, attr_name: &str, allow_recv_var: bool) -> bool {
    let ExprNode::Send { recv, method, args, block: None, .. } = &*call.node else {
        return false;
    };
    let recv_ok = match recv {
        None => !allow_recv_var,
        Some(r) => allow_recv_var && matches!(&*r.node, ExprNode::Var { .. } | ExprNode::SelfRef),
    };
    if !recv_ok {
        return false;
    }
    let m = method.as_str();
    let is_writer_macro = matches!(
        m,
        "mattr_writer"
            | "mattr_accessor"
            | "cattr_writer"
            | "cattr_accessor"
            | "thread_mattr_writer"
            | "thread_mattr_accessor"
            | "thread_cattr_writer"
            | "thread_cattr_accessor"
            | "class_attribute"
    );
    if !is_writer_macro {
        return false;
    }
    args.iter().enumerate().any(|(idx, arg)| {
        if idx + 1 == args.len() && matches!(&*arg.node, ExprNode::Hash { .. }) {
            return false;
        }
        literal_method_name(arg) == Some(attr_name)
    })
}

/// Verify that `self.<setter_name> = <value_expr>` inside `enclosing_lc`'s body
/// has a side-effect-free RHS and dispatches to either a pure ivar setter or a
/// verified class-level accessor macro (never an arbitrary custom setter that
/// could call `class_eval`/`define_method`).
fn is_verified_self_setter(
    app: &App,
    enclosing_lc: &LibraryClass,
    setter_name: &str,
    value_expr: &Expr,
) -> bool {
    if !setter_name.ends_with('=')
        || lookup_primitive(setter_name)
        || is_core_lifecycle_callback(setter_name)
        || !is_pure_value_expr(value_expr)
    {
        return false;
    }
    let Some(attr_name) = setter_name.strip_suffix('=') else {
        return false;
    };
    let cur_name = enclosing_lc.name.0.as_str().trim_start_matches("::");
    let decls: Vec<&LibraryClass> = app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == cur_name)
        .collect();
    if decls.is_empty() {
        return false;
    }

    // Check explicit `def self.<setter_name>` definitions on `enclosing_lc`.
    let mut saw_explicit_setter = false;
    for lc in &decls {
        for m in lc.methods() {
            if m.receiver == MethodReceiver::Class && m.name.as_str() == setter_name {
                saw_explicit_setter = true;
                let defaults_ok = m
                    .params
                    .iter()
                    .filter_map(|p| p.default.as_ref())
                    .all(is_pure_value_expr);
                if !defaults_ok || !is_pure_setter_body(&m.body) {
                    return false;
                }
            }
        }
    }
    // Also check `ClassMethods` if present on `enclosing_lc`.
    let cm_name = format!("{cur_name}::ClassMethods");
    for lc in app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == cm_name)
    {
        for m in lc.methods() {
            if m.receiver == MethodReceiver::Instance && m.name.as_str() == setter_name {
                saw_explicit_setter = true;
                let defaults_ok = m
                    .params
                    .iter()
                    .filter_map(|p| p.default.as_ref())
                    .all(is_pure_value_expr);
                if !defaults_ok || !is_pure_setter_body(&m.body) {
                    return false;
                }
            }
        }
    }
    if saw_explicit_setter {
        return true;
    }

    // Otherwise require a verified generated class-level writer macro directly
    // on `enclosing_lc` or installed by an included module's `self.included(base)`.
    for lc in &decls {
        if lc.calls().any(|c| call_declares_class_writer(c, attr_name, false)) {
            return true;
        }
    }

    let hook_defines_writer = |expr: &Expr| -> bool {
        let mut found = false;
        fn scan(e: &Expr, attr_name: &str, found: &mut bool) {
            if *found {
                return;
            }
            if call_declares_class_writer(e, attr_name, true) {
                *found = true;
                return;
            }
            e.node.for_each_child(&mut |c| scan(c, attr_name, found));
        }
        scan(expr, attr_name, &mut found);
        found
    };

    for lc in &decls {
        for inc in lc.includes() {
            let Some(targets) = resolve_module_candidates(app, Some(lc), inc.0.as_str(), true) else {
                return false;
            };
            for target in targets {
                for inc_lc in app
                    .library_classes
                    .iter()
                    .filter(|c| c.name.0.as_str().trim_start_matches("::") == target)
                {
                    for m in inc_lc.methods() {
                        if m.receiver == MethodReceiver::Class
                            && matches!(m.name.as_str(), "included" | "append_features")
                            && hook_defines_writer(&m.body)
                        {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

/// Inspect a single class-body call inside a candidate mixin module.
fn check_module_body_call(
    app: &App,
    enclosing_lc: &LibraryClass,
    call: &Expr,
    queue: &mut Vec<(String, bool, Option<String>)>,
    defined: &mut HashSet<Symbol>,
) -> bool {
    let enclosing_name = enclosing_lc.name.0.as_str().trim_start_matches("::");
    match &*call.node {
        ExprNode::Assign { target: LValue::Attr { recv, name }, value }
            if matches!(&*recv.node, ExprNode::SelfRef) =>
        {
            is_verified_self_setter(app, enclosing_lc, &format!("{}=", name.as_str()), value)
        }
        ExprNode::Send { recv, method, args, block, .. } => {
            let m = method.as_str();
            if block.is_some() {
                return false;
            }
            if let Some(r) = recv {
                // `self.some_flag = false` inside a concern body: verify both the
                // setter target and the RHS expression.
                return matches!(&*r.node, ExprNode::SelfRef)
                    && args.len() == 1
                    && is_verified_self_setter(app, enclosing_lc, m, &args[0]);
            }
            match m {
                "include" | "prepend" => {
                    if args.is_empty()
                        || !includer_meta_op_unmodified(app, Some(enclosing_name), m)
                        || !includer_meta_op_unmodified(app, Some(enclosing_name), "extend")
                    {
                        return false;
                    }
                    for arg in args {
                        let Some(raw) = spelling(arg) else { return false };
                        let Some(targets) = resolve_module_candidates(app, Some(enclosing_lc), &raw, false) else {
                            return false;
                        };
                        for target in targets {
                            queue.push((target, false, Some(enclosing_name.to_string())));
                        }
                    }
                    true
                }
                "extend" => {
                    !args.is_empty()
                        && includer_meta_op_unmodified(app, Some(enclosing_name), "extend")
                        && args.iter().all(|arg| {
                            matches!(&*arg.node, ExprNode::SelfRef)
                                || spelling(arg).is_some_and(|s| s.trim_start_matches("::") == "ActiveSupport::Concern")
                        })
                }
                "alias_method" => {
                    if !includer_meta_op_unmodified(app, Some(enclosing_name), "alias_method") {
                        return false;
                    }
                    let Some(new_name) = args.first().and_then(literal_method_name) else { return false };
                    if new_name == "method_missing" {
                        return false;
                    }
                    defined.insert(Symbol::from(new_name));
                    true
                }
                "private" | "public" | "protected" | "module_function" | "undef_method" | "remove_method" => {
                    if !includer_meta_op_unmodified(app, Some(enclosing_name), m) {
                        return false;
                    }
                    for arg in args {
                        let Some(lit) = literal_method_name(arg) else { return false };
                        if lit == "method_missing" {
                            return false;
                        }
                        defined.insert(Symbol::from(lit));
                    }
                    true
                }
                "attr" | "attr_reader" | "attr_writer" | "attr_accessor"
                | "mattr_reader" | "mattr_writer" | "mattr_accessor"
                | "cattr_reader" | "cattr_writer" | "cattr_accessor"
                | "thread_mattr_reader" | "thread_mattr_writer" | "thread_mattr_accessor"
                | "thread_cattr_reader" | "thread_cattr_writer" | "thread_cattr_accessor" => {
                    includer_meta_op_unmodified(app, Some(enclosing_name), m)
                        && record_attr_names(m, args, defined)
                }
                "freeze" if args.is_empty() => true,
                _ => false,
            }
        }
        _ => false,
    }
}

/// Record literal attribute names declared by `attr_*`/`mattr_*`/`cattr_*`/`thread_*`.
fn record_attr_names(method: &str, args: &[Expr], defined: &mut HashSet<Symbol>) -> bool {
    let has_writer = method.ends_with("writer") || method.ends_with("accessor") || method == "attr";
    let mut saw_name = false;
    for (idx, arg) in args.iter().enumerate() {
        if idx + 1 == args.len() && matches!(&*arg.node, ExprNode::Hash { .. }) {
            continue;
        }
        let Some(lit) = literal_method_name(arg) else { return false };
        if lit == "method_missing" {
            return false;
        }
        saw_name = true;
        defined.insert(Symbol::from(lit));
        if has_writer {
            defined.insert(Symbol::from(format!("{lit}=")));
        }
    }
    saw_name
}

/// Verify a module passed to `base.extend SomeMod` inside a transitive `self.included`
/// hook has no `extended` / `extend_object` callback (or dynamic/conditional body) that
/// could define instance methods on `base`.
fn extended_target_has_no_hook(app: &App, module_name: &str) -> bool {
    let target = module_name.trim_start_matches("::");
    if app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == target)
        || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == target)
    {
        return false;
    }
    let matches_target = |k: &ClassId| k.0.as_str().trim_start_matches("::") == target;
    if app.concern_model_items.keys().any(matches_target)
        || app.concern_guarded_items.keys().any(matches_target)
        || app.concern_prepended_items.keys().any(matches_target)
        || app.concern_hook_aliases.keys().any(matches_target)
        || app.concern_hook_definers.keys().any(matches_target)
        || app.concern_dropped.keys().any(matches_target)
        || app.included_blocks.keys().any(matches_target)
        || app.concern_filters.keys().any(matches_target)
        || app.concern_included_redefs.keys().any(matches_target)
    {
        return false;
    }
    let decls: Vec<&LibraryClass> = app
        .library_classes
        .iter()
        .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == target)
        .collect();
    if decls.is_empty() || decls.iter().any(|lc| !lc.is_module || !lc.conditional_definitions.is_empty()) {
        return false;
    }
    if app.module_mixins.iter().any(|m| m.target.as_str().trim_start_matches("::") == target) {
        return false;
    }
    for (owner, pruned) in &app.pruned_concern_methods {
        if !matches_target(owner) {
            continue;
        }
        if pruned.iter().any(|(_, name)| {
            matches!(name.as_str(), "extended" | "extend_object" | "method_missing")
                || is_core_lifecycle_callback(name.as_str())
        }) {
            return false;
        }
    }
    for lc in decls {
        if lc.includes().next().is_some() {
            return false;
        }
        for method in lc.methods() {
            let mname = method.name.as_str();
            if mname == "method_missing" || is_core_lifecycle_callback(mname) {
                return false;
            }
        }
        for call in lc.calls() {
            let mut dummy_queue = Vec::new();
            let mut dummy_defined = HashSet::default();
            if !check_module_body_call(app, lc, call, &mut dummy_queue, &mut dummy_defined)
                || !dummy_queue.is_empty()
                || dummy_defined
                    .iter()
                    .any(|n| n.as_str() == "method_missing" || is_core_lifecycle_callback(n.as_str()))
            {
                return false;
            }
        }
    }
    true
}

/// Whether `expr` provably evaluates to an unmodified built-in `Array` or `Set`
/// so `expr << base` / `expr.push(base)` / `expr.add(base)` inside a transitive
/// `self.included` hook cannot invoke a custom `<<`/`push`/`add` method.
/// Returns `Some(CollectionKind)` distinguishing `Array` from `Set`.
fn verified_collection_kind(
    app: &App,
    enclosing_lc: &LibraryClass,
    expr: &Expr,
) -> Option<CollectionKind> {
    if !builtin_collections_unmodified(app) || expr.diagnostic().is_some() || expr.nested_def().is_some() {
        return None;
    }
    let merge_kind = |acc: Option<CollectionKind>, k: CollectionKind| -> Option<CollectionKind> {
        match (acc, k) {
            (_, CollectionKind::Set) | (Some(CollectionKind::Set), _) => Some(CollectionKind::Set),
            _ => Some(CollectionKind::Array),
        }
    };
    let const_collection_kind = |target_name: &str, const_seg: &str| -> Option<CollectionKind> {
        let full = format!("{target_name}::{const_seg}");
        if app.library_classes.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == full)
            || app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == full)
            || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == full)
        {
            return None;
        }
        let decls: Vec<&LibraryClass> = app
            .library_classes
            .iter()
            .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == target_name)
            .collect();
        let mut acc: Option<CollectionKind> = None;
        for lc in decls {
            for (sym, val) in lc.own_constants() {
                if sym.as_str() == const_seg {
                    let k = builtin_collection_init_kind(app, lc, val)?;
                    acc = merge_kind(acc, k);
                }
            }
        }
        acc
    };

    match &*expr.node {
        ExprNode::Const { .. } => {
            let raw = spelling(expr)?;
            let trimmed = raw.trim_start_matches("::");
            if app.library_classes.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == trimmed)
                || app.models.iter().any(|m| m.name.0.as_str().trim_start_matches("::") == trimmed)
                || app.controllers.iter().any(|c| c.name.0.as_str().trim_start_matches("::") == trimmed)
            {
                return None;
            }
            if let Some((owner_raw, seg)) = raw.rsplit_once("::") {
                if owner_raw.is_empty() {
                    // Single-segment rooted constant (`::REG`): top-level on Object,
                    // never lexical on `enclosing_lc`.
                    return const_collection_kind("Object", seg);
                }
                let targets = resolve_module_candidates(app, Some(enclosing_lc), owner_raw, false)?;
                if targets.is_empty() {
                    return None;
                }
                let mut acc = None;
                for t in &targets {
                    let k = const_collection_kind(t, seg)?;
                    acc = merge_kind(acc, k);
                }
                acc
            } else {
                const_collection_kind(enclosing_lc.name.0.as_str().trim_start_matches("::"), trimmed)
            }
        }
        ExprNode::Ivar { name } => {
            let cur = enclosing_lc.name.0.as_str().trim_start_matches("::");
            let decls: Vec<&LibraryClass> = app
                .library_classes
                .iter()
                .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == cur)
                .collect();
            if decls.is_empty() {
                return None;
            }
            ivar_builtin_collection_kind(app, &decls, name.as_str())
        }
        ExprNode::Send { recv: Some(r), method, args, block: None, .. } if args.is_empty() => {
            let targets: Vec<String> = if matches!(&*r.node, ExprNode::SelfRef) {
                vec![enclosing_lc.name.0.as_str().trim_start_matches("::").to_string()]
            } else if let Some(raw) = spelling(r) {
                resolve_module_candidates(app, Some(enclosing_lc), &raw, false)?
            } else {
                return None;
            };
            if targets.is_empty() {
                return None;
            }
            let reader_name = method.as_str();
            let writer_name = format!("{reader_name}=");
            let mut overall: Option<CollectionKind> = None;
            for target in &targets {
                let decls: Vec<&LibraryClass> = app
                    .library_classes
                    .iter()
                    .filter(|lc| lc.name.0.as_str().trim_start_matches("::") == target.as_str())
                    .collect();
                if decls.is_empty() || decls.iter().any(|lc| !lc.conditional_definitions.is_empty()) {
                    return None;
                }
                for lc in &decls {
                    if lc.methods().any(|m| m.receiver == MethodReceiver::Class && m.name.as_str() == writer_name) {
                        return None;
                    }
                    if lc.calls().any(|c| call_declares_class_writer(c, reader_name, false)) {
                        return None;
                    }
                }
                let mut target_kind: Option<CollectionKind> = None;
                for lc in &decls {
                    for m in lc.methods() {
                        if m.receiver == MethodReceiver::Class && m.name.as_str() == reader_name {
                            if !m.params.is_empty() {
                                return None;
                            }
                            let k = match &*m.body.node {
                                ExprNode::Ivar { name } => {
                                    ivar_builtin_collection_kind(app, &decls, name.as_str())?
                                }
                                ExprNode::Const { .. } => {
                                    let sp = spelling(&m.body)?;
                                    let seg = sp.trim_start_matches("::");
                                    if seg.contains("::") {
                                        return None;
                                    }
                                    const_collection_kind(target, seg)?
                                }
                                _ => return None,
                            };
                            target_kind = merge_kind(target_kind, k);
                        }
                    }
                    for call in lc.calls() {
                        if let ExprNode::Send { recv: None, method: cm, args: cargs, block: None, .. } = &*call.node
                            && matches!(
                                cm.as_str(),
                                "mattr_reader" | "cattr_reader" | "thread_mattr_reader" | "thread_cattr_reader"
                            )
                            && cargs.iter().any(|a| literal_method_name(a) == Some(reader_name))
                            && let Some(ExprNode::Hash { entries, .. }) = cargs.last().map(|a| &*a.node)
                            && let Some((_, v)) = entries
                                .iter()
                                .find(|(k, _)| literal_method_name(k) == Some("default"))
                        {
                            let k = builtin_collection_init_kind(app, lc, v)?;
                            target_kind = merge_kind(target_kind, k);
                        }
                    }
                }
                let k = target_kind?;
                overall = merge_kind(overall, k);
            }
            overall
        }
        _ => None,
    }
}

/// Strictly allowlist-verify a transitively included module's `self.included(base)` /
/// `self.prepended(base)` hook expression. Accepts only side-effect-free values,
/// literal `attr_*`/`mattr_*`/`thread_mattr_*` declarations (recorded into `defined`),
/// `base.extend KnownModule` (with `extended_target_has_no_hook` checked), and
/// verified built-in collection registration (`Module.to_freeze << base`). Any unresolved
/// or helper call (e.g. `install(base)`) is refused.
fn hook_body_preserves_instance_methods(
    app: &App,
    enclosing_lc: &LibraryClass,
    includer_name: Option<&str>,
    expr: &Expr,
    check_class_methods: bool,
    queue: &mut Vec<(String, bool, Option<String>)>,
    defined: &mut HashSet<Symbol>,
    uses_set_insert: &mut bool,
    extended_targets: &mut HashSet<String>,
) -> bool {
    if expr.diagnostic().is_some() || expr.nested_def().is_some() {
        return false;
    }
    match &*expr.node {
        ExprNode::Lit { .. } | ExprNode::Const { .. } | ExprNode::Var { .. } | ExprNode::Ivar { .. } | ExprNode::SelfRef => true,
        ExprNode::Array { elements, .. } => elements.iter().all(|e| {
            hook_body_preserves_instance_methods(
                app,
                enclosing_lc,
                includer_name,
                e,
                check_class_methods,
                queue,
                defined,
                uses_set_insert,
                extended_targets,
            )
        }),
        ExprNode::Hash { entries, .. } => entries.iter().all(|(k, v)| {
            matches!(&*k.node, ExprNode::Lit { .. })
                && hook_body_preserves_instance_methods(
                    app,
                    enclosing_lc,
                    includer_name,
                    v,
                    check_class_methods,
                    queue,
                    defined,
                    uses_set_insert,
                    extended_targets,
                )
        }),
        ExprNode::Seq { exprs } => exprs.iter().all(|e| {
            hook_body_preserves_instance_methods(
                app,
                enclosing_lc,
                includer_name,
                e,
                check_class_methods,
                queue,
                defined,
                uses_set_insert,
                extended_targets,
            )
        }),
        ExprNode::If { cond, then_branch, else_branch } => {
            hook_body_preserves_instance_methods(app, enclosing_lc, includer_name, cond, check_class_methods, queue, defined, uses_set_insert, extended_targets)
                && hook_body_preserves_instance_methods(app, enclosing_lc, includer_name, then_branch, check_class_methods, queue, defined, uses_set_insert, extended_targets)
                && hook_body_preserves_instance_methods(app, enclosing_lc, includer_name, else_branch, check_class_methods, queue, defined, uses_set_insert, extended_targets)
        }
        ExprNode::BoolOp { left, right, .. } => {
            hook_body_preserves_instance_methods(app, enclosing_lc, includer_name, left, check_class_methods, queue, defined, uses_set_insert, extended_targets)
                && hook_body_preserves_instance_methods(app, enclosing_lc, includer_name, right, check_class_methods, queue, defined, uses_set_insert, extended_targets)
        }
        ExprNode::Send { recv, method, args, block: None, .. } => {
            let m = method.as_str();
            let target_owner = |r: &Option<Expr>| -> Option<Option<&str>> {
                match r.as_ref().map(|e| &*e.node) {
                    None | Some(ExprNode::SelfRef) => {
                        Some(Some(enclosing_lc.name.0.as_str().trim_start_matches("::")))
                    }
                    Some(ExprNode::Var { .. }) => Some(includer_name),
                    _ => None,
                }
            };
            if matches!(
                m,
                "attr" | "attr_reader" | "attr_writer" | "attr_accessor"
                    | "mattr_reader" | "mattr_writer" | "mattr_accessor"
                    | "cattr_reader" | "cattr_writer" | "cattr_accessor"
                    | "thread_mattr_reader" | "thread_mattr_writer" | "thread_mattr_accessor"
                    | "thread_cattr_reader" | "thread_cattr_writer" | "thread_cattr_accessor"
            ) {
                let Some(owner) = target_owner(recv) else { return false };
                includer_meta_op_unmodified(app, owner, m)
                    && record_attr_names(m, args, defined)
                    && args.iter().all(|a| {
                        hook_body_preserves_instance_methods(
                            app,
                            enclosing_lc,
                            includer_name,
                            a,
                            check_class_methods,
                            queue,
                            defined,
                            uses_set_insert,
                            extended_targets,
                        )
                    })
            } else if m == "extend" {
                let Some(owner) = target_owner(recv) else { return false };
                if args.is_empty() || !includer_meta_op_unmodified(app, owner, "extend") {
                    return false;
                }
                for arg in args {
                    let Some(raw) = spelling(arg) else { return false };
                    let Some(candidates) = resolve_module_candidates(app, Some(enclosing_lc), &raw, false) else {
                        return false;
                    };
                    if candidates.is_empty() {
                        return false;
                    }
                    for resolved in candidates {
                        if !extended_target_has_no_hook(app, &resolved) {
                            return false;
                        }
                        extended_targets.insert(resolved.clone());
                        if check_class_methods {
                            queue.push((resolved, false, owner.map(str::to_string)));
                        }
                    }
                }
                true
            } else if matches!(m, "<<" | "push" | "add") && args.len() == 1 {
                let Some(kind) = recv.as_ref().and_then(|r| verified_collection_kind(app, enclosing_lc, r)) else {
                    return false;
                };
                if kind == CollectionKind::Set {
                    *uses_set_insert = true;
                }
                hook_body_preserves_instance_methods(
                    app,
                    enclosing_lc,
                    includer_name,
                    &args[0],
                    check_class_methods,
                    queue,
                    defined,
                    uses_set_insert,
                    extended_targets,
                )
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Inspect a direct class-body call on an explicitly reopened core/scalar class
/// (`class Object ... end` / `class String ... end`).
fn record_safe_class_body_call(
    app: &App,
    call: &Expr,
    out: &mut HashSet<Symbol>,
    filter: Option<&HashSet<Symbol>>,
) -> bool {
    let ExprNode::Send { recv: None, method, args, block: None, .. } = &*call.node else {
        return false;
    };
    if !core_meta_op_unmodified(app, method.as_str()) {
        return false;
    }
    let mut emit_name = |sym: Symbol| {
        if filter.is_none_or(|f| f.contains(&sym)) {
            out.insert(sym);
        }
    };
    match method.as_str() {
        "include" | "prepend" => {
            if args.is_empty() {
                return false;
            }
            let is_prepend = method.as_str() == "prepend";
            for arg in args {
                let Some(raw) = spelling(arg) else { return false };
                let Some(defined) = known_mixin_methods(app, &raw, is_prepend, filter.is_none()) else {
                    return false;
                };
                for m in defined {
                    emit_name(m);
                }
            }
            true
        }
        "private" | "public" | "protected" | "module_function" | "undef_method" | "remove_method" => {
            for arg in args {
                let Some(lit) = literal_method_name(arg) else { return false };
                if lit == "method_missing" {
                    return false;
                }
                emit_name(Symbol::from(lit));
            }
            true
        }
        "alias_method" => {
            let Some(lit) = args.first().and_then(literal_method_name) else { return false };
            if lit == "method_missing" {
                return false;
            }
            emit_name(Symbol::from(lit));
            true
        }
        _ => false,
    }
}

/// Whether `method` is a scalar/boolean-returning `Module`/`Kernel` inspection call
/// with no block that neither mutates the class receiver nor returns a class object.
fn is_safe_scalar_class_query(method: &str) -> bool {
    matches!(
        method,
        "const_defined?" | "const_source_location" | "constants"
            | "name" | "nil?" | "!"
            | "is_a?" | "kind_of?" | "instance_of?" | "equal?" | "eql?"
            | "==" | "!=" | "===" | "<" | "<=" | ">" | ">="
            | "respond_to?" | "method_defined?" | "public_method_defined?"
            | "private_method_defined?" | "protected_method_defined?"
    )
}

/// Whether `expr` anywhere performs a class-mutating send, bound method reference,
/// or nested def (used to reject class-bearing `owner.const_get(...)` results inside
/// any root that also mutates classes).
fn expr_has_class_mutation(expr: &Expr) -> bool {
    if expr.nested_def().is_some() {
        return true;
    }
    let here = match &*expr.node {
        ExprNode::MethodRef { .. } => true,
        ExprNode::Send { method, .. } => mutates_class_method(method.as_str()),
        _ => false,
    };
    let mut found = here;
    expr.node.for_each_child(&mut |child| {
        if !found && expr_has_class_mutation(child) {
            found = true;
        }
    });
    found
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LocalUsage {
    Discarded,
    Truthiness,
    Value,
}

/// Returns `true` iff every occurrence of local `var` in `root` is strictly a
/// non-escaping truthiness test or receiver of a read-only class query (so
/// `owner ||= Object` cannot mutate `Object` or hand `Object` to another binding/caller).
/// Class-bearing `owner.const_get(...)` is only allowed when its target argument does not
/// literally name a core class (`Object`/`Module`/`Class`/`Kernel`/`BasicObject`) and the
/// enclosing `root` contains no class-mutating call or `MethodRef`.
fn local_alias_only_reads(root: &Expr, var: &Symbol) -> bool {
    let root_mutates = expr_has_class_mutation(root);
    fn walk(expr: &Expr, var: &Symbol, usage: LocalUsage, root_mutates: bool) -> bool {
        match &*expr.node {
            ExprNode::Var { name, .. } if name == var => matches!(usage, LocalUsage::Discarded | LocalUsage::Truthiness),
            ExprNode::Send { recv: Some(recv), method, args, block: None, .. }
                if matches!(&*recv.node, ExprNode::Var { name, .. } if name == var) =>
            {
                let m = method.as_str();
                let allowed_query = if is_safe_scalar_class_query(m) {
                    true
                } else if m == "const_get" && !root_mutates {
                    // Reject literal core-class lookups (`owner.const_get(:Module)`)
                    // as well as any `const_get` in a root that mutates classes.
                    !args.first().and_then(literal_method_name).is_some_and(|lit| {
                        CLASS_ANCESTORS.contains(&lit.trim_start_matches("::"))
                    })
                } else {
                    false
                };
                allowed_query && args.iter().all(|a| walk(a, var, LocalUsage::Value, root_mutates))
            }
            ExprNode::Assign { target: LValue::Var { name, .. }, value }
            | ExprNode::OpAssign { target: LValue::Var { name, .. }, value, .. }
                if name == var =>
            {
                // Writing to `var` evaluates to the assigned value in Ruby; allow only
                // when that result is discarded or used solely for truthiness.
                matches!(usage, LocalUsage::Discarded | LocalUsage::Truthiness)
                    && walk(value, var, LocalUsage::Value, root_mutates)
            }
            ExprNode::Seq { exprs } => {
                let Some((last, init)) = exprs.split_last() else { return true };
                init.iter().all(|e| walk(e, var, LocalUsage::Discarded, root_mutates))
                    && walk(last, var, usage, root_mutates)
            }
            ExprNode::If { cond, then_branch, else_branch } => {
                walk(cond, var, LocalUsage::Truthiness, root_mutates)
                    && walk(then_branch, var, usage, root_mutates)
                    && walk(else_branch, var, usage, root_mutates)
            }
            ExprNode::BoolOp { left, right, .. } => {
                let child_usage = match usage {
                    LocalUsage::Value => LocalUsage::Value,
                    LocalUsage::Discarded | LocalUsage::Truthiness => LocalUsage::Truthiness,
                };
                walk(left, var, child_usage, root_mutates) && walk(right, var, child_usage, root_mutates)
            }
            ExprNode::While { cond, body, .. } => {
                walk(cond, var, LocalUsage::Truthiness, root_mutates)
                    && walk(body, var, LocalUsage::Discarded, root_mutates)
            }
            ExprNode::Return { value } => walk(value, var, LocalUsage::Value, root_mutates),
            ExprNode::Let { name, value, body, .. } => {
                walk(value, var, LocalUsage::Value, root_mutates)
                    && (name == var || walk(body, var, usage, root_mutates))
            }
            ExprNode::Lambda { params, rest_param, extra_params, block_param, block_locals, body, .. } => {
                if params.iter().any(|p| p == var) {
                    return true;
                }
                for p in extra_params {
                    if let Some(default) = &p.default
                        && !walk(default, var, LocalUsage::Value, root_mutates)
                    {
                        return false;
                    }
                    if p.name == *var {
                        return true;
                    }
                }
                let shadowed = rest_param.as_ref() == Some(var)
                    || block_param.as_ref() == Some(var)
                    || block_locals.iter().any(|p| p == var);
                shadowed || walk(body, var, LocalUsage::Value, root_mutates)
            }
            _ => {
                let mut ok = true;
                expr.node.for_each_child(&mut |child| {
                    if ok && !walk(child, var, LocalUsage::Value, root_mutates) {
                        ok = false;
                    }
                });
                ok
            }
        }
    }
    walk(root, var, LocalUsage::Value, root_mutates)
}

/// Unwrap `recv.send(:m, *rest)` / `recv.public_send(:m, *rest)` / `recv.__send__(:m, *rest)`
/// when the first argument is a literal method name.
fn unwrap_send<'a>(method: &'a str, args: &'a [Expr]) -> Option<(&'a str, &'a [Expr])> {
    if matches!(method, "send" | "public_send" | "__send__") {
        let (first, rest) = args.split_first()?;
        Some((literal_method_name(first)?, rest))
    } else {
        Some((method, args))
    }
}

fn mutates_class_method(method: &str) -> bool {
    lookup_primitive(method)
        || method.starts_with("attr")
        || matches!(
            method,
            "private" | "public" | "protected" | "module_function" | "refine" | "using" | "singleton_class" | "private_class_method"
                | "public_class_method" | "method" | "public_method" | "tap" | "then" | "yield_self" | "instance_variable_set" | "eval"
        )
}

/// `Class.include(Names)`, `Object.class_eval { … }`, `Module.send(:alias_method, …)`, `&Class.method(:include)`, or another
/// name for such a class — returning `true` when `expr` could alter `protected_name` or `method_missing` on any of `CLASS_ANCESTORS`.
fn acts_on_core_method(app: &App, root: &Expr, expr: &Expr, protected_name: &Symbol) -> bool {
    let matches_target = |e: &Expr| spelling(e).is_some_and(|n| CLASS_ANCESTORS.contains(&n.trim_start_matches("::")));
    let here = match &*expr.node {
        ExprNode::Send { recv: Some(recv), method, args, block, .. } if matches_target(recv) && mutates_class_method(method.as_str()) => {
            if block.is_some() {
                true
            } else if let Some((eff_method, eff_args)) = unwrap_send(method.as_str(), args) {
                let dispatch_ok = core_meta_op_unmodified(app, eff_method)
                    && (method.as_str() == eff_method || core_meta_op_unmodified(app, method.as_str()));
                if !dispatch_ok {
                    true
                } else {
                    match eff_method {
                        "include" | "prepend" if !eff_args.is_empty() => {
                            let is_prepend = eff_method == "prepend";
                            !eff_args.iter().all(|arg| {
                                spelling(arg).is_some_and(|m| {
                                    known_mixin_methods(app, &m, is_prepend, true)
                                        .is_some_and(|defined| !defined.contains(protected_name))
                                })
                            })
                        }
                        "private" | "public" | "protected" | "private_class_method" | "public_class_method"
                            if !eff_args.is_empty() =>
                        {
                            !eff_args.iter().all(|arg| {
                                literal_method_name(arg).is_some_and(|lit| lit != protected_name.as_str() && lit != "method_missing")
                            })
                        }
                        _ => true,
                    }
                }
            } else {
                true
            }
        }
        ExprNode::MethodRef { recv: Some(recv), name } => matches_target(recv) && mutates_class_method(name.as_str()),
        ExprNode::Assign { target, value } | ExprNode::OpAssign { target, value, .. } if matches_target(value) => {
            !matches!(target, LValue::Var { name, .. } if local_alias_only_reads(root, name))
        }
        _ => false,
    };
    let mut found = here;
    expr.node.for_each_child(&mut |child| {
        if !found && acts_on_core_method(app, root, child, protected_name) {
            found = true;
        }
    });
    found
}

/// Returns `true` iff `expr` does NOT perform any dynamic/unknown mutation on `targets`,
/// recording any known mixin / visibility method names that overlap `app_methods` into `out`.
fn check_acts_on_classes_for_scalar(
    app: &App,
    root: &Expr,
    expr: &Expr,
    targets: &[&str],
    app_methods: &HashSet<Symbol>,
    out: &mut HashSet<Symbol>,
) -> bool {
    let matches_target = |e: &Expr| spelling(e).is_some_and(|n| targets.contains(&n.trim_start_matches("::")));
    let safe_here = match &*expr.node {
        ExprNode::Send { recv: Some(recv), method, args, block, .. } if matches_target(recv) && mutates_class_method(method.as_str()) => {
            if block.is_some() {
                false
            } else if let Some((eff_method, eff_args)) = unwrap_send(method.as_str(), args) {
                let dispatch_ok = core_meta_op_unmodified(app, eff_method)
                    && (method.as_str() == eff_method || core_meta_op_unmodified(app, method.as_str()));
                if !dispatch_ok {
                    false
                } else {
                    match eff_method {
                        "include" | "prepend" if !eff_args.is_empty() => {
                            let is_prepend = eff_method == "prepend";
                            let mut all_ok = true;
                            for arg in eff_args {
                                let Some(m) = spelling(arg) else {
                                    all_ok = false;
                                    break;
                                };
                                let Some(defined) = known_mixin_methods(app, &m, is_prepend, false) else {
                                    all_ok = false;
                                    break;
                                };
                                for sym in defined {
                                    if app_methods.contains(&sym) {
                                        out.insert(sym);
                                    }
                                }
                            }
                            all_ok
                        }
                        "private" | "public" | "protected" | "private_class_method" | "public_class_method"
                            if !eff_args.is_empty() =>
                        {
                            eff_args.iter().all(|arg| {
                                literal_method_name(arg).is_some_and(|lit| {
                                    lit != "method_missing" && !app_methods.contains(&Symbol::from(lit))
                                })
                            })
                        }
                        _ => false,
                    }
                }
            } else {
                false
            }
        }
        ExprNode::MethodRef { recv: Some(recv), name } if matches_target(recv) && mutates_class_method(name.as_str()) => false,
        ExprNode::Assign { target, value } | ExprNode::OpAssign { target, value, .. } if matches_target(value) => {
            matches!(target, LValue::Var { name, .. } if local_alias_only_reads(root, name))
        }
        _ => true,
    };
    if !safe_here {
        return false;
    }
    let mut ok = true;
    expr.node.for_each_child(&mut |child| {
        if ok && !check_acts_on_classes_for_scalar(app, root, child, targets, app_methods, out) {
            ok = false;
        }
    });
    ok
}

/// Whether `hook`'s one parameter is surely the new class: no `inherited`, a module's included, hands its ancestors' anything else.
fn given_the_class(app: &App, hook: &MethodDef) -> bool {
    fn other(expr: &Expr, given: Option<&Symbol>) -> bool {
        if let ExprNode::Super { args: Some(args), .. } = &*expr.node
            && !matches!(args.as_slice(), [only] if matches!(&*only.node, ExprNode::Var { name, .. } if Some(name) == given))
        {
            return true;
        }
        let mut found = false;
        expr.node.for_each_child(&mut |child| found = found || other(child, given));
        found
    }
    let [param] = hook.params.as_slice() else { return false };
    !param.rest
        && !param.keyword
        && !param.forwarding
        && !super::methods(app).filter(|(_, method)| method.name.as_str() == "inherited").any(|(_, method)| {
            let given = method.params.first().map(|param| &param.name);
            let rewritten = given.is_some_and(|given| {
                let (written, bound) = local_writes(method, given);
                !written.is_empty() || bound
            });
            rewritten || other(&method.body, given)
        })
}

/// The methods called by name on `receiver` itself, and those of them that some call may hand code to run: a block, or
/// an argument that isn't a literal. What that code does to the receiver isn't in the method's own body.
fn called_on(
    expr: &Expr,
    receiver: &Symbol,
    called: &mut HashSet<Symbol>,
    given_code: &mut HashSet<Symbol>,
    has_args_or_block: &mut HashSet<Symbol>,
) {
    if let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*expr.node
        && matches!(&*recv.node, ExprNode::Var { name, .. } if name == receiver)
    {
        called.insert(method.clone());
        if block.is_some() || !args.is_empty() {
            has_args_or_block.insert(method.clone());
        }
        if block.is_some() || !args.iter().all(|arg| matches!(&*arg.node, ExprNode::Lit { .. })) {
            given_code.insert(method.clone());
        }
    }
    expr.node.for_each_child(&mut |child| called_on(child, receiver, called, given_code, has_args_or_block));
}

/// `self` used as anything but the receiver of a call: passed, stored, yielded or returned, so that code the body doesn't
/// name may act on it (`CALLBACK.call(self)`, `"#{Label.new(self)}"`).
fn hands_over_self(expr: &Expr) -> bool {
    if matches!(&*expr.node, ExprNode::SelfRef) {
        return true;
    }
    if let ExprNode::Send { recv: Some(recv), args, block, .. } = &*expr.node
        && matches!(&*recv.node, ExprNode::SelfRef)
    {
        return args.iter().chain(block).any(hands_over_self);
    }
    let mut found = false;
    expr.node.for_each_child(&mut |child| found = found || hands_over_self(child));
    found
}

struct Family {
    /// The hook's owner and its ancestors: what answers unless something nearer does.
    line: HashSet<ClassId>,
    /// `line` and every class under the owner, each of which may be the one `child` was made from.
    classes: HashSet<ClassId>,
    /// The modules `classes` include: a concern's hook extends its includer, and its `class_methods` are the includer's.
    modules: HashSet<ClassId>,
}

impl Family {
    fn of(index: &SourceContractIndex<'_>, owner: &ClassId) -> Self {
        let mut line = HashSet::default();
        let mut next = Some(owner);
        while let Some(class) = next.filter(|class| line.insert((*class).clone())) {
            next = index.parent(class);
        }
        let mut classes = line.clone();
        let mut pending: Vec<&ClassId> = index.children.get(owner).into_iter().flatten().collect();
        while let Some(class) = pending.pop() {
            if classes.insert(class.clone()) {
                pending.extend(index.children.get(class).into_iter().flatten());
            }
        }
        let modules = with_included(index, classes.iter().flat_map(|class| index.includes(class)).cloned().collect());
        Self { line, classes, modules }
    }

    /// The app's modules some class of the family may be extended with, or `None` where one is not named, or where the
    /// family or such a module may get a method of a `called` name that the index doesn't record.
    fn extended_modules(
        &self,
        app: &App,
        index: &SourceContractIndex<'_>,
        context: &ConstructorMutationContext<'_>,
        called: &HashSet<Symbol>,
    ) -> Option<HashSet<ClassId>> {
        let mut added = Added {
            family: self,
            app,
            index,
            context,
            called,
            modules: HashSet::default(),
            to_instances_of: HashSet::default(),
            to_unknown_instances: false,
            unknown: false,
        };
        crate::lower::for_each_owned_hook_body_ref(app, &mut |owner, body| {
            added.visit(owner.map_or(Object::Other, |owner| Object::Classes(vec![owner.clone()])), false, body)
        });
        // An initializer's `Labels.prepend(Factory)`.
        for mixin in &app.module_mixins {
            added.to_instances_of.extend(added.resolve(mixin.target.as_str()));
        }
        let modules = with_included(index, added.modules);
        (!added.unknown
            && modules.is_disjoint(&added.to_instances_of)
            && (modules.is_empty() || !added.to_unknown_instances))
            .then_some(modules)
    }
}

/// `modules` and the modules they include.
fn with_included(index: &SourceContractIndex<'_>, modules: HashSet<ClassId>) -> HashSet<ClassId> {
    let mut all = HashSet::default();
    let mut pending: Vec<ClassId> = modules.into_iter().collect();
    while let Some(module) = pending.pop() {
        if all.insert(module.clone()) {
            pending.extend(index.includes(&module).iter().cloned());
        }
    }
    all
}

/// The object a call acts on.
#[derive(Clone)]
enum Object {
    Classes(Vec<ClassId>),
    /// None of the app's classes.
    Other,
    /// It may be any of them.
    Unknown,
}

/// The methods the app's calls add to classes, remove or hide, asked of the object each call acts on and not of where it is written.
struct Added<'a> {
    family: &'a Family,
    app: &'a App,
    index: &'a SourceContractIndex<'a>,
    context: &'a ConstructorMutationContext<'a>,
    called: &'a HashSet<Symbol>,
    /// The modules a class of the family may be extended with.
    modules: HashSet<ClassId>,
    /// The owners whose instances get methods the index doesn't record.
    to_instances_of: HashSet<ClassId>,
    to_unknown_instances: bool,
    /// The family may get a method nothing here can name, or lose one.
    unknown: bool,
}

impl Added<'_> {
    fn resolve(&self, spelling: &str) -> Vec<ClassId> {
        let name = spelling.trim_start_matches("::");
        self.context.owner_aliases.resolve(name, name.len() != spelling.len()).cloned().collect()
    }

    /// What `recv` is, and whether the call acts on its singleton class.
    fn object(&self, this: &Object, recv: Option<&Expr>) -> (Object, bool) {
        let Some(recv) = recv else { return (this.clone(), false) };
        match &*recv.node {
            ExprNode::SelfRef => (this.clone(), false),
            ExprNode::Send { recv, method, .. } if method.as_str() == "singleton_class" => (self.object(this, recv.as_ref()).0, true),
            ExprNode::Const { path } => {
                let classes = spelling(recv).map(|name| self.resolve(&name)).unwrap_or_default();
                // `Alias = Plugin; Alias.extend(Labels)`
                let named = |leaf: &Symbol| super::classes(self.app).any(|class| class.constants().any(|(name, _)| name == leaf));
                match classes.is_empty() {
                    false => (Object::Classes(classes), false),
                    true if path.last().is_some_and(named) => (Object::Unknown, false),
                    true => (Object::Other, false),
                }
            }
            _ => (Object::Unknown, false),
        }
    }

    fn visit(&mut self, this: Object, in_singleton: bool, expr: &Expr) {
        if let ExprNode::Send { recv, method, args, block, .. } = &*expr.node {
            self.call(&this, in_singleton || expr.decisions & SINGLETON_BODY != 0, recv.as_ref(), method.as_str(), args);
            if let Some(block) = block
                && matches!(method.as_str(), "class_eval" | "module_eval" | "instance_eval" | "class_exec" | "module_exec" | "instance_exec")
            {
                let (object, singleton) = self.object(&this, recv.as_ref());
                recv.iter().chain(args).for_each(|part| self.visit(this.clone(), in_singleton, part));
                return self.visit(object, singleton, block);
            }
        }
        expr.node.for_each_child(&mut |child| self.visit(this.clone(), in_singleton, child));
    }

    fn call(&mut self, this: &Object, in_singleton: bool, recv: Option<&Expr>, method: &str, args: &[Expr]) {
        if matches!(method, "send" | "public_send" | "__send__") {
            if let Some((name, rest)) = args.split_first().and_then(|(first, rest)| Some((literal_method_name(first)?, rest))) {
                self.call(this, in_singleton, recv, name, rest);
            }
            return;
        }
        let mixes_in = matches!(method, "extend" | "include" | "prepend");
        let defines = match method {
            "define_singleton_method" | "define_method" | "alias_method" => &args[..args.len().min(1)],
            "remove_method" | "undef_method" | "private" | "protected" | "private_class_method" => args,
            "attr" | "attr_reader" | "attr_writer" | "attr_accessor" => args,
            _ if mixes_in => &[],
            _ => return,
        };
        let called = |name: &str| self.called.iter().any(|called| called.as_str().trim_end_matches('=') == name.trim_end_matches('='));
        if !mixes_in && defines.iter().all(|name| literal_method_name(name).is_some_and(|name| !called(name))) {
            return;
        }
        let (object, singleton) = self.object(this, recv);
        let to_itself = matches!(method, "extend" | "define_singleton_method" | "private_class_method") || singleton || (recv.is_none() && in_singleton);
        match &object {
            Object::Other => return,
            Object::Unknown if !to_itself => {
                self.to_unknown_instances = true;
                return;
            }
            Object::Classes(classes) if !to_itself => {
                self.to_instances_of.extend(classes.iter().cloned());
                return;
            }
            Object::Classes(classes) if !classes.iter().any(|class| self.family.classes.contains(class) || self.family.modules.contains(class)) => {
                // In a method of a module, `self` is what the module is mixed into.
                self.to_instances_of.extend(classes.iter().filter(|class| self.index.modules.contains(*class)).cloned());
                return;
            }
            Object::Unknown | Object::Classes(_) => {}
        }
        self.unknown |= !mixes_in;
        for arg in args.iter().filter(|_| mixes_in) {
            match (&*arg.node, spelling(arg), this) {
                (_, Some(name), _) => {
                    let modules = self.resolve(&name);
                    // Another name for a module, or one with no method of its own (`module Labels; prepend Factory; end`),
                    // which isn't in the app.
                    self.unknown |= modules.is_empty() && !leaves_constructors(&name);
                    self.modules.extend(modules.into_iter().filter(|module| self.index.modules.contains(module)));
                }
                (ExprNode::SelfRef, _, Object::Classes(classes)) => self.modules.extend(classes.iter().cloned()),
                _ => self.unknown = true,
            }
        }
    }
}

/// A constant as written, with its leading `::`.
fn spelling(expr: &Expr) -> Option<String> {
    let ExprNode::Const { path } = &*expr.node else { return None };
    Some(path.iter().map(|part| part.as_str()).collect::<Vec<_>>().join("::"))
}
