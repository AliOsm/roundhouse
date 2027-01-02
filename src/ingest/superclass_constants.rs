//! `superclass::FIELDS + [:note]` in a class body, as hexapdf's form fields extend their parent's lists: the class written
//! after `<` answers `superclass` there, so the constant is that class's.

use crate::App;
use crate::analyze::ConstResolver;
use crate::det::{HashMap, HashSet};
use crate::dialect::{LibraryClass, MethodReceiver};
use crate::expr::{CONST_PATH, Expr, ExprNode, GENERATED_CONST_REF, Literal};
use crate::ident::{ClassId, Symbol};

pub(super) fn resolve(app: &mut App, resolver: &ConstResolver) {
    let reads = |lc: &LibraryClass| !lc.is_module && lc.ran.expressions().any(|(e, _)| reads_through_superclass(e));
    if !app.library_classes.iter().any(reads) {
        return;
    }
    let mut line: HashMap<ClassId, Class> = HashMap::default();
    for lc in app.library_classes.iter().filter(|lc| !lc.is_module) {
        let class = line.entry(lc.name.clone()).or_default();
        class.names.extend(lc.constants().map(|(name, _)| name.as_str().to_string()));
        class.mixes_in |= lc.includes().next().is_some();
        class.prepends |= lc.calls().any(|call| matches!(&*call.node, ExprNode::Send { method, .. } if method.as_str() == "prepend"));
        class.answers_superclass |= lc.methods().any(|m| m.receiver == MethodReceiver::Class && m.name.as_str() == "superclass");
        if class.parent.is_none()
            && let Some(written) = &lc.parent
        {
            // Not by the name alone: `< ::Shelf` in `Room` is not `Room::Shelf`, and the parent here has lost its `::`.
            let path: Vec<Symbol> = written.0.as_str().split("::").filter(|part| !part.is_empty()).map(Symbol::from).collect();
            class.parent = resolver.namespace(lc.parent_span, &path).map(|id| ClassId(Symbol::from(id.0.as_str().trim_start_matches("::"))));
        }
    }
    for lc in &app.library_classes {
        if let Some((outer, name)) = lc.name.0.as_str().rsplit_once("::")
            && let Some(class) = line.get_mut(&ClassId(Symbol::from(outer)))
        {
            class.names.insert(name.to_string());
        }
    }
    for lc in app.library_classes.iter_mut().filter(|lc| !lc.is_module) {
        let name = lc.name.clone();
        let owner = |constant: &str| constant_owner(&line, &name, constant);
        for (_, value) in lc.ran.constants_mut() {
            rewrite(value, &owner);
        }
        for write in lc.ran.variables_mut() {
            rewrite(write, &owner);
        }
        for call in lc.ran.calls_mut() {
            rewrite(call, &owner);
        }
    }
}

/// What the openings of one class say together.
#[derive(Default)]
struct Class {
    parent: Option<ClassId>,
    /// The constants, classes and modules its own body holds.
    names: HashSet<String>,
    mixes_in: bool,
    prepends: bool,
    answers_superclass: bool,
}

/// The class whose body holds the `constant` that `superclass::constant` reads in `class`. None, and the read stays
/// reported, where the program does not show which one it is.
fn constant_owner(line: &HashMap<ClassId, Class>, class: &ClassId, constant: &str) -> Option<ClassId> {
    let mut at = line.get(class)?.parent.clone()?;
    let mut found = None;
    let mut settled = !line.get(class)?.answers_superclass;
    // Bounded: a class written as its own ancestor.
    for _ in 0..32 {
        let Some(ancestor) = line.get(&at) else { break };
        // An inherited `def self.superclass` answers here too, from above the constant's class as well.
        settled &= !ancestor.answers_superclass;
        if found.is_none() {
            // A prepended module's constant comes before the class's own, an included one's before its superclass's.
            settled &= !ancestor.prepends;
            if ancestor.names.contains(constant) {
                found = Some(at.clone());
            } else {
                settled &= !ancestor.mixes_in;
            }
        }
        let Some(parent) = ancestor.parent.clone() else { break };
        at = parent;
    }
    found.filter(|_| settled)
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
