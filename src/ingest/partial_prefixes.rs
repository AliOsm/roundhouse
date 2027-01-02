//! `render "inner"` in `books/parts/_outer`: a name without a directory is looked up in the directories of the controller
//! that runs, its own first and then its ancestors', wherever the template that names it is. The renders are followed from
//! each controller's templates, and the name is spelled with the directory they find it in (`books/inner`). One that
//! controllers find in different directories is reported, since a template is compiled once for all of them.

use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::diagnostic::Diagnostic;
use crate::dialect::ControllerBodyItem;
use crate::expr::{Expr, ExprNode, Literal};
use std::collections::BTreeSet;

/// The directory `template_renders` is given, so that a name without one shows.
const NONE: &str = ".";

pub(super) fn spell(app: &mut App) {
    let directories = directories(app);
    // By name, not by template: one name has a template for each format.
    let mut renders: HashMap<String, Vec<String>> = HashMap::default();
    for view in &app.views {
        let named = super::view_paths::template_renders(&view.body, NONE);
        renders
            .entry(bare_of_format(view.name.as_str()).to_string())
            .or_default()
            .extend(named.into_iter().map(|(name, _)| name));
    }
    let existing = |name: &str| renders.get_key_value(name).map(|(name, _)| name.as_str());
    let holding = |from: &str, file: &str| match directories.get(from) {
        Some(above) => above
            .iter()
            .find_map(|dir| existing(&format!("{dir}/{file}"))),
        None => existing(&format!("{from}/{file}")),
    };

    let mut work: Vec<(&str, &str)> = Vec::new();
    for name in renders.keys() {
        let (dir, file) = name.rsplit_once('/').unwrap_or(("", name));
        if file.starts_with('_') {
            continue;
        }
        if dir == "layouts" || dir.starts_with("layouts/") {
            work.extend(
                directories
                    .keys()
                    .map(|from| (name.as_str(), from.as_str())),
            );
        } else if !directories.contains_key(dir) {
            work.push((name, dir));
        }
        // An inherited action renders its ancestor's template where the controller has none.
        work.extend(
            directories
                .iter()
                .filter(|(from, above)| {
                    above.iter().any(|d| d == dir) && holding(from, file) == Some(name)
                })
                .map(|(from, _)| (name.as_str(), from.as_str())),
        );
    }
    for controller in &app.controllers {
        let Some((from, _)) =
            directory(controller.name.0.as_str()).and_then(|dir| directories.get_key_value(&dir))
        else {
            continue;
        };
        let mut named = Vec::new();
        for item in &controller.body {
            match item {
                ControllerBodyItem::Action { action, .. } => literals(&action.body, &mut named),
                ControllerBodyItem::Unknown { expr, .. } => literals(expr, &mut named),
                _ => {}
            }
        }
        for name in named {
            let (dir, file) = name.rsplit_once('/').unwrap_or((NONE, &name));
            for file in [file.to_string(), format!("_{file}")] {
                let target = match dir {
                    NONE => holding(from, &file),
                    _ => existing(&format!("{dir}/{file}")),
                };
                work.extend(target.map(|target| (target, from.as_str())));
            }
        }
    }

    let mut reached: HashSet<(&str, &str)> = HashSet::default();
    let mut found: HashMap<(String, String), BTreeSet<String>> = HashMap::default();
    while let Some((at, from)) = work.pop() {
        if !reached.insert((at, from)) {
            continue;
        }
        for name in &renders[at] {
            let target = match name.strip_prefix("./") {
                Some(file) => {
                    let target = holding(from, file);
                    if let (Some(target), Some(stem)) = (target, file.strip_prefix('_')) {
                        let dir = target.rsplit_once('/').map_or("", |(dir, _)| dir);
                        found
                            .entry((at.to_string(), stem.to_string()))
                            .or_default()
                            .insert(format!("{dir}/{stem}"));
                    }
                    target
                }
                None => existing(name),
            };
            work.extend(target.map(|target| (target, from)));
        }
    }
    for view in &mut app.views {
        let at = bare_of_format(view.name.as_str()).to_string();
        rewrite(&mut view.body, &|name| {
            found.get(&(at.clone(), name.to_string()))
        });
    }
}

/// A template's name without a format or variant of its own (`books/_card.html`).
fn bare_of_format(name: &str) -> &str {
    let file = name.rfind('/').map_or(0, |at| at + 1);
    name[file..]
        .find('.')
        .map_or(name, |dot| &name[..file + dot])
}

/// `Admin::BooksController` → `admin/books`.
fn directory(controller: &str) -> Option<String> {
    Some(crate::naming::underscore(
        controller
            .trim_start_matches("::")
            .strip_suffix("Controller")?,
    ))
}

/// Each controller's directory, with those it searches: its own and its ancestors', nearest first.
fn directories(app: &App) -> HashMap<String, Vec<String>> {
    let parents: HashMap<String, Option<String>> = app
        .controllers
        .iter()
        .filter_map(|c| {
            Some((
                directory(c.name.0.as_str())?,
                c.parent
                    .as_ref()
                    .and_then(|parent| directory(parent.0.as_str())),
            ))
        })
        .collect();
    parents
        .keys()
        .map(|own| {
            let mut above = vec![own.clone()];
            while let Some(Some(next)) = parents.get(&above[above.len() - 1]) {
                if above.contains(next) {
                    break;
                }
                above.push(next.clone());
            }
            (own.clone(), above)
        })
        .collect()
}

fn literal(e: &Expr) -> Option<&str> {
    match &*e.node {
        ExprNode::Lit {
            value: Literal::Str { value },
        } => Some(value),
        ExprNode::Lit {
            value: Literal::Sym { value },
        } => Some(value.as_str()),
        _ => None,
    }
}

/// Every name a controller's body gives a render as a literal.
fn literals(e: &Expr, out: &mut Vec<String>) {
    if let ExprNode::Send { method, args, .. } = &*e.node
        && matches!(method.as_str(), "render" | "render_to_string")
    {
        for arg in args {
            match &*arg.node {
                ExprNode::Hash { entries, .. } => out.extend(
                    entries
                        .iter()
                        .filter(|(key, _)| {
                            matches!(literal(key), Some("partial" | "template" | "action"))
                        })
                        .filter_map(|(_, value)| literal(value).map(str::to_string)),
                ),
                _ => out.extend(literal(arg).map(str::to_string)),
            }
        }
    }
    e.node.for_each_child(&mut |c| literals(c, out));
}

fn rewrite<'a>(e: &mut Expr, found: &dyn Fn(&str) -> Option<&'a BTreeSet<String>>) {
    e.node.for_each_child_mut(&mut |c| rewrite(c, found));
    let span = e.span;
    let ExprNode::Send {
        recv: None,
        method,
        args,
        ..
    } = &mut *e.node
    else {
        return;
    };
    if method.as_str() != "render" {
        return;
    }
    let Some(first) = args.first_mut() else {
        return;
    };
    let name = match &mut *first.node {
        ExprNode::Lit {
            value: Literal::Str { value },
        } => value,
        ExprNode::Hash { entries, .. } => {
            let Some((_, value)) = entries
                .iter_mut()
                .find(|(key, _)| literal(key) == Some("partial"))
            else {
                return;
            };
            let ExprNode::Lit {
                value: Literal::Str { value },
            } = &mut *value.node
            else {
                return;
            };
            value
        }
        _ => return,
    };
    let Some(paths) = found(name.as_str()) else {
        return;
    };
    if let (Some(path), 1) = (paths.first(), paths.len()) {
        *name = path.clone();
        return;
    }
    let several: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
    super::prism::push(Diagnostic::unsupported(
        span,
        None,
        "partial found by the controller",
        format!(
            "`{name}` is another file for each controller that renders this template ({}), and a template is compiled once for all of them",
            several.join(", ")
        ),
    ));
}
