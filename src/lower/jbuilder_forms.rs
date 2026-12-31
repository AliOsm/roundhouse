//! Forms of a jbuilder call brought to the ones `jbuilder_to_library` writes: an object that is no record handed to `partial!`, by the
//! partial its class names, and a collection's `cached:`, as a local no partial can read.

use crate::App;
use crate::build_target::BuildTarget;
use crate::det::{HashMap, HashSet};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;
use crate::ty::Ty;

/// The locals that carry `cached:`, a flag and a function of the element apart: one bound ahead of the loop is a variable by then, and
/// a function taken for a flag would keep every key it tells apart as one. `jbuilder_to_library` takes them out of the partial's call.
pub(crate) const CACHED: &str = "__jb_cached";
pub(crate) const CACHED_BY: &str = "__jb_cached_by";

pub(crate) fn is_cached(name: &str) -> bool {
    name == CACHED || name == CACHED_BY
}

pub fn apply(app: &mut App, target: BuildTarget) {
    let ruby_family = matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel);
    // The path a class's `to_partial_path` is written as (`ActiveModel::Conversion`'s is, by ingest); not one that is worked out.
    let mut plain: HashMap<String, Option<String>> = HashMap::default();
    for lc in &app.library_classes {
        let own = lc.methods().find(|m| m.name.as_str() == "to_partial_path").map(|m| match &*m.body.node {
            ExprNode::Lit { value: Literal::Str { value } } => Some(value.to_string()),
            _ => None,
        });
        match own {
            Some(None) => {}
            Some(path) => drop(plain.insert(lc.name.0.as_str().to_string(), path)),
            None => drop(plain.insert(lc.name.0.as_str().to_string(), None)),
        }
    }
    let partials: HashSet<String> = app.views.iter().filter(|v| v.jbuilder).map(|v| v.name.as_str().to_string()).collect();
    for view in app.views.iter_mut().filter(|v| v.jbuilder) {
        let dir = view.name.as_str().rsplit_once('/').map(|(dir, _)| dir.to_string()).unwrap_or_default();
        rewrite(&mut view.body, &(&plain, &partials), &dir, ruby_family);
    }
}

/// The app's classes that are no models, with the path each names itself, and the templates it has.
type Known<'a> = (&'a HashMap<String, Option<String>>, &'a HashSet<String>);

fn rewrite(e: &mut Expr, known: &Known<'_>, dir: &str, ruby_family: bool) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, known, dir, ruby_family));
    let ExprNode::Send { recv: Some(recv), method, args, block: None, .. } = &mut *e.node else { return };
    if !super::jbuilder_to_library::is_json_receiver(recv) {
        return;
    }
    if method.as_str() == "partial!" {
        by_name(args, known, dir);
    }
    if ruby_family && let Some(ExprNode::Hash { entries, .. }) = args.last_mut().map(|a| &mut *a.node) {
        let has = |name: &str| entries.iter().any(|(k, _)| is_key(k, name));
        // Not beside `locals:`, which is then not all the partial is given.
        if has("partial") && has("as") && !has("locals") && let Some((key, value)) = entries.iter_mut().find(|(k, _)| is_key(k, "cached")) {
            let flag = |t: &Ty| matches!(t, Ty::Bool | Ty::Nil);
            let name = match (&*value.node, &value.ty) {
                (ExprNode::Lit { value: Literal::Bool { value: true } }, _) => Some(CACHED),
                (ExprNode::Lit { .. }, _) => None,
                (ExprNode::Lambda { .. }, _) | (_, Some(Ty::Fn { .. })) => Some(CACHED_BY),
                (ExprNode::Send { recv: None, method, block: Some(_), .. }, _) if matches!(method.as_str(), "lambda" | "proc") => Some(CACHED_BY),
                (_, Some(Ty::Union { variants })) if variants.iter().all(flag) => Some(CACHED),
                (_, Some(ty)) if flag(ty) => Some(CACHED),
                // Rendered each time: which of the two it is, is not known.
                _ => None,
            };
            if let Some(name) = name {
                *key = symbol(name, key.span);
            }
        }
    }
}

/// `json.partial! @racer, x: 1` → `json.partial! "racers/racer", racer: @racer, x: 1`.
fn by_name(args: &mut Vec<Expr>, (plain, partials): &Known<'_>, dir: &str) {
    let Some(Ty::Class { id, .. }) = args.first().and_then(|a| a.ty.as_ref()) else { return };
    let class = id.0.as_str().to_string();
    let Some(named) = plain.get(&class).filter(|_| args.len() <= 2) else { return };
    let (mut path, mut element) = super::jbuilder_to_library::model_partial_path(&class, dir);
    let (conventional, _) = super::jbuilder_to_library::model_partial_path(&class, "");
    if let Some(named) = named.as_ref().filter(|named| **named != conventional) {
        element = Symbol::from(named.rsplit('/').next().unwrap_or(named));
        // Under the controller's namespace first, as Action View merges its prefix into the path.
        let own = dir.rsplit_once('/').map(|(namespace, _)| format!("{namespace}/{named}")).filter(|own| partials.contains(&partial_file(own)));
        path = own.unwrap_or_else(|| named.clone());
    }
    if !partials.contains(&partial_file(&path)) {
        return;
    }
    let span = args[0].span;
    let mut entries = match args.get(1).map(|a| &*a.node) {
        None => Vec::new(),
        Some(ExprNode::Hash { entries, .. }) if !entries.iter().any(|(k, _)| ["partial", "as", "locals", "object", "collection"].iter().any(|name| is_key(k, name))) => {
            entries.clone()
        }
        _ => return,
    };
    entries.insert(0, (symbol(element.as_str(), span), args[0].clone()));
    let name = Expr::new(span, ExprNode::Lit { value: Literal::Str { value: path.as_str().into() } });
    *args = vec![name, Expr::new(span, ExprNode::Hash { entries, kwargs: true })];
}

fn partial_file(path: &str) -> String {
    path.rsplit_once('/').map_or(format!("_{path}"), |(folder, name)| format!("{folder}/_{name}"))
}

fn is_key(e: &Expr, name: &str) -> bool {
    matches!(&*e.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name)
}

fn symbol(name: &str, span: Span) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } })
}
