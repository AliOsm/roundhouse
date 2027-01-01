//! `superclass::FIELDS + [:note]` in a class body, as hexapdf's form fields extend their parent's lists: the class written
//! after `<` answers `superclass` there, so the constant is that class's.

use crate::App;
use crate::det::{HashMap, HashSet};
use crate::dialect::{LibraryClass, MethodReceiver};
use crate::expr::{CONST_PATH, Expr, ExprNode, GENERATED_CONST_REF, Literal};
use crate::ident::{ClassId, Symbol};

pub(super) fn resolve(app: &mut App) {
    let reads = |lc: &LibraryClass| !lc.is_module && lc.ran.expressions().any(|(e, _)| reads_through_superclass(e));
    if !app.library_classes.iter().any(reads) {
        return;
    }
    // Each class's superclass and the names a `::` finds in its own body.
    let mut line: HashMap<ClassId, (Option<ClassId>, HashSet<String>)> = HashMap::default();
    let known: HashMap<ClassId, ()> = app.library_classes.iter().filter(|lc| !lc.is_module).map(|lc| (lc.name.clone(), ())).collect();
    for lc in &app.library_classes {
        if !lc.is_module {
            let class = line.entry(lc.name.clone()).or_default();
            class.1.extend(lc.constants().map(|(name, _)| name.as_str().to_string()));
            class.0 = class.0.take().or_else(|| superclass_of(lc, &known));
        }
    }
    for lc in &app.library_classes {
        if let Some((outer, name)) = lc.name.0.as_str().rsplit_once("::")
            && let Some(class) = line.get_mut(&ClassId(Symbol::from(outer)))
        {
            class.1.insert(name.to_string());
        }
    }
    for lc in &mut app.library_classes {
        if lc.is_module || lc.methods().any(|m| m.receiver == MethodReceiver::Class && m.name.as_str() == "superclass") {
            continue;
        }
        // A parent this program does not define stays reported.
        let Some(parent) = superclass_of(lc, &known) else { continue };
        let owner = |name: &str| {
            let mut at = Some(parent.clone());
            // Bounded: a class written as its own ancestor.
            for _ in 0..32 {
                let class = at?;
                let (parent, names) = line.get(&class)?;
                if names.contains(name) {
                    return Some(class);
                }
                at = parent.clone();
            }
            None
        };
        for (_, value) in lc.ran.constants_mut() {
            rewrite(value, &owner);
        }
        for call in lc.ran.calls_mut() {
            rewrite(call, &owner);
        }
    }
}

// Not for `class Shelf::Box < Base`, whose `Base` is looked up outside `Shelf`.
fn superclass_of(lc: &LibraryClass, known: &HashMap<ClassId, ()>) -> Option<ClassId> {
    let scope = lc.name.0.as_str().rsplit_once("::").map_or("", |(outer, _)| outer);
    lc.parent.as_ref().filter(|_| lc.unopened_name_segments.is_empty()).and_then(|written| crate::analyze::lexical_class(written, scope, known))
}

/// The path `superclass::A::B` reads under the superclass.
fn read_through_superclass(e: &Expr) -> Option<&str> {
    let ExprNode::Send { recv: Some(recv), method, args, .. } = &*e.node else { return None };
    if e.decisions & CONST_PATH == 0 || method.as_str() != "const_get" {
        return None;
    }
    let ExprNode::Send { recv: on, method, args: none, block: None, .. } = &*recv.node else { return None };
    if method.as_str() != "superclass" || !none.is_empty() || on.as_ref().is_some_and(|on| !matches!(&*on.node, ExprNode::SelfRef)) {
        return None;
    }
    match args.as_slice() {
        [name] => match &*name.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str()),
            ExprNode::Lit { value: Literal::Str { value } } => Some(value.as_str()),
            _ => None,
        },
        _ => None,
    }
}

fn reads_through_superclass(e: &Expr) -> bool {
    let mut found = read_through_superclass(e).is_some();
    e.node.for_each_child(&mut |child| found |= reads_through_superclass(child));
    found
}

fn rewrite(e: &mut Expr, owner: &impl Fn(&str) -> Option<ClassId>) {
    // Not in a block, which `define_method` or `class_eval` runs on another `self`.
    if matches!(&*e.node, ExprNode::Lambda { .. }) {
        return;
    }
    if let Some(name) = read_through_superclass(e)
        && let Some(class) = owner(name.split("::").next().unwrap_or(name))
    {
        // Rooted: a namespace of this class may hold another constant of the parent's name.
        let path = std::iter::once("").chain(class.0.as_str().split("::")).chain(name.split("::")).map(Symbol::from).collect();
        // Not looked up by its span, where the source has no such constant.
        *e = Expr::new(e.span, ExprNode::Const { path });
        e.decisions |= GENERATED_CONST_REF;
        return;
    }
    e.node.for_each_child_mut(&mut |child| rewrite(child, owner));
}
