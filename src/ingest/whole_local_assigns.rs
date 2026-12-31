//! `render partial: "cards/buttons", locals: local_assigns`: a partial that hands on, or reads as a Hash, every local
//! it was given. The partial's locals become parameters, which hold no Hash of what was passed, so the bare
//! `local_assigns` is written out as one:
//!
//! ```erb
//! <%= render partial: "cards/buttons", locals: { book: book, wide: wide } %>
//! ```
//!
//! Only where every render of the partial spells its locals and all of them pass the same names in the same order:
//! `local_assigns` has no key for a local a render leaves out, which one written-out Hash cannot say of two renders.
//! Any other partial is left as written, and the emit reports the call.

use crate::App;
use crate::expr::{Expr, ExprNode, InterpPart, LValue, Literal};
use crate::ident::Symbol;
use crate::span::Span;

pub(super) fn expand(app: &mut App) {
    // Not one pass: what a partial hands on is known once its own `local_assigns` is written out.
    while round(app) {}
}

fn round(app: &mut App) -> bool {
    let mut waiting: Vec<String> = Vec::new();
    for view in &app.views {
        let name = view.name.as_str();
        if name
            .rsplit('/')
            .next()
            .is_some_and(|leaf| leaf.starts_with('_'))
            && reads_whole(&view.body)
            && !waiting.iter().any(|w| w == name)
        {
            waiting.push(name.to_string());
        }
    }
    let mut changed = false;
    for partial in waiting {
        let Some(names) = passed_names(app, &partial) else {
            continue;
        };
        if (app.views.iter())
            .filter(|v| v.name.as_str() == partial)
            .any(|v| super::around_callbacks::binds_otherwise(&v.body) || changes_it(&v.body))
        {
            continue;
        }
        for view in app.views.iter_mut().filter(|v| v.name.as_str() == partial) {
            let mut assigned = Vec::new();
            assigned_locals(&view.body, &mut assigned);
            write_out(&mut view.body, &names, &assigned);
            changed = true;
        }
    }
    changed
}

fn is_local_assigns(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Send {
            recv: None,
            method,
            args,
            block: None,
            ..
        } => method.as_str() == "local_assigns" && args.is_empty(),
        ExprNode::Var { name, .. } => name.as_str() == "local_assigns",
        _ => false,
    }
}

/// `local_assigns[:x]` and the other reads of one named local, which the view lowering turns into that parameter.
fn reads_one(e: &Expr) -> bool {
    crate::lower::view_to_library::local_assigns_key(e).is_some()
}

fn reads_whole(e: &Expr) -> bool {
    if is_local_assigns(e) {
        return true;
    }
    let one = reads_one(e);
    let mut found = false;
    e.node
        .for_each_child(&mut |c| found |= !(one && is_local_assigns(c)) && reads_whole(c));
    found
}

/// Whether the partial changes the Hash, by that name or by a local's, which one written out at each read forgets.
fn changes_it(body: &Expr) -> bool {
    fn aliases(e: &Expr, out: &mut Vec<Symbol>) {
        if let ExprNode::Assign {
            target: LValue::Var { name, .. },
            value,
        } = &*e.node
            && is_local_assigns(value)
        {
            out.push(name.clone());
        }
        e.node.for_each_child(&mut |c| aliases(c, out));
    }
    fn changes(e: &Expr, named: &[Symbol]) -> bool {
        let it = |e: &Expr| {
            is_local_assigns(e)
                || match &*e.node {
                    ExprNode::Var { name, .. } => named.contains(name),
                    ExprNode::Send {
                        recv: None,
                        method,
                        args,
                        ..
                    } => args.is_empty() && named.contains(method),
                    _ => false,
                }
        };
        let stores = |target: &LValue| matches!(target, LValue::Index { recv, .. } if it(recv));
        let mut found = match &*e.node {
            ExprNode::Send {
                recv: Some(recv),
                method,
                ..
            } => {
                let method = method.as_str();
                it(recv)
                    && (method.ends_with('!')
                        || matches!(
                            method,
                            "[]="
                                | "store"
                                | "delete"
                                | "delete_if"
                                | "keep_if"
                                | "update"
                                | "replace"
                                | "clear"
                                | "shift"
                                | "default="
                                | "compare_by_identity"
                        ))
            }
            ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => stores(target),
            ExprNode::MultiAssign { targets, .. } => targets.iter().any(stores),
            _ => false,
        };
        e.node
            .for_each_child(&mut |c| found = found || changes(c, named));
        found
    }
    let mut named = Vec::new();
    aliases(body, &mut named);
    changes(body, &named)
}

fn write_out(e: &mut Expr, names: &[Symbol], assigned: &[Symbol]) {
    let one = reads_one(e);
    if is_local_assigns(e) {
        let span = e.span;
        let entries = names
            .iter()
            .map(|name| {
                let key = Expr::new(
                    span,
                    ExprNode::Lit {
                        value: Literal::Sym {
                            value: name.clone(),
                        },
                    },
                );
                (key.clone(), passed_value(name, key, span, assigned))
            })
            .collect();
        *e.node = ExprNode::Hash {
            entries,
            kwargs: false,
        };
        return;
    }
    // `render "cards/buttons", local_assigns`: the view lowering reads a render's locals from its keywords.
    let positional = matches!(&*e.node, ExprNode::Send { recv: None, method, args, .. } if method.as_str() == "render" && matches!(args.as_slice(), [_, locals] if is_local_assigns(locals)));
    e.node.for_each_child_mut(&mut |c| {
        if !(one && is_local_assigns(c)) {
            write_out(c, names, assigned);
        }
    });
    if positional
        && let ExprNode::Send { args, .. } = &mut *e.node
        && let ExprNode::Hash { kwargs, .. } = &mut *args[1].node
    {
        *kwargs = true;
    }
}

fn passed_value(name: &Symbol, key: Expr, span: Span, assigned: &[Symbol]) -> Expr {
    let send = |recv: Option<Expr>, method: Symbol, args: Vec<Expr>| {
        Expr::new(
            span,
            ExprNode::Send {
                recv,
                method,
                args,
                block: None,
                parenthesized: false,
            },
        )
    };
    // Not the bare name of a keyword, nor of a local the partial assigns or a block takes: `local_assigns` keeps the value passed.
    if crate::naming::safe_local(name.as_str()) != name.as_str() || assigned.contains(name) {
        return send(
            Some(send(None, Symbol::from("local_assigns"), Vec::new())),
            Symbol::from("[]"),
            vec![key],
        );
    }
    send(None, name.clone(), Vec::new())
}

fn assigned_locals(e: &Expr, out: &mut Vec<Symbol>) {
    match &*e.node {
        ExprNode::Assign {
            target: LValue::Var { name, .. },
            ..
        }
        | ExprNode::OpAssign {
            target: LValue::Var { name, .. },
            ..
        } => out.push(name.clone()),
        ExprNode::MultiAssign { targets, .. } => out.extend(targets.iter().filter_map(|t| {
            if let LValue::Var { name, .. } = t {
                Some(name.clone())
            } else {
                None
            }
        })),
        ExprNode::Lambda { .. } => crate::expr::lambda_names(e, |name| out.push(name.clone())),
        _ => {}
    }
    e.node.for_each_child(&mut |c| assigned_locals(c, out));
}

/// The locals every render of `partial` passes, when they all pass the same ones.
fn passed_names(app: &App, partial: &str) -> Option<Vec<Symbol>> {
    // `render @cards` reaches `cards/_card` with no name to find it by, and passes the record and its counters.
    let (dir, leaf) = partial.rsplit_once("/_")?;
    if crate::naming::singularize(dir.rsplit('/').next()?) == leaf {
        return None;
    }
    let mut sites = Sites {
        partial,
        agreed: None,
        readable: true,
    };
    for view in &app.views {
        let dir = view
            .name
            .as_str()
            .rsplit_once('/')
            .map(|(d, _)| d)
            .unwrap_or_default();
        sites.read(&view.body, dir);
    }
    for controller in &app.controllers {
        let dir = crate::controller_layout::controller_path(controller.name.0.as_str());
        let actions = controller.actions().map(|action| &action.body);
        for body in actions.chain(controller.class_methods().map(|method| &method.body)) {
            sites.read(body, &dir);
        }
    }
    for class in &app.library_classes {
        for method in class.methods() {
            sites.read(&method.body, "");
        }
    }
    for model in &app.models {
        for method in model.methods() {
            sites.read(&method.body, "");
        }
        for item in &model.body {
            if let crate::dialect::ModelBodyItem::Unknown { expr, .. } = item {
                sites.read(expr, "");
            }
        }
    }
    sites.agreed.filter(|_| sites.readable)
}

struct Sites<'a> {
    partial: &'a str,
    agreed: Option<Vec<Symbol>>,
    readable: bool,
}

impl Sites<'_> {
    /// `named` as this partial. One named with no folder where the folder is not known may be.
    fn is_it(&self, named: &str) -> bool {
        named == self.partial || named.starts_with("/_") && self.partial.ends_with(named)
    }

    fn read(&mut self, e: &Expr, dir: &str) {
        if !self.readable {
            return;
        }
        // `json.partial! "cards/card", card: card` too.
        let render = matches!(&*e.node, ExprNode::Send { method, .. } if method.as_str().starts_with("render") || method.as_str() == "partial!");
        if let ExprNode::Send { args, .. } = &*e.node
            && render
        {
            match named(args, dir) {
                Some((name, names)) if name == self.partial => match (names, &self.agreed) {
                    (Some(names), None) => self.agreed = Some(names),
                    (Some(names), Some(agreed)) if names == *agreed => {}
                    _ => self.readable = false,
                },
                Some((name, _)) => self.readable &= !self.is_it(&name),
                None => {
                    self.readable &=
                        !super::form_record_lists::names_partial(args, dir, self.partial)
                            && !computed(args, dir, self.partial)
                }
            }
            // `render partial: "row", layout: "cards/frame"` renders the layout as a partial too, with the locals given.
            let wraps = args.iter().any(|a| match &*a.node {
                ExprNode::Hash { entries, .. } => entries.iter().any(|(k, v)| {
                    symbol(k).is_some_and(|k| k.as_str() == "layout")
                        && (string(v).is_some_and(|path| self.is_it(&partial_name(path, dir)))
                            || may_spell(v, dir, self.partial))
                }),
                _ => false,
            });
            self.readable &= !wraps;
        }
        // Not only `render`: a broadcast or a form names a partial too (`broadcast_append_to …, partial: "cards/card"`).
        else if let ExprNode::Hash { entries, .. } = &*e.node
            && entries.iter().any(|(k, v)| {
                symbol(k).is_some_and(|k| k.as_str() == "partial")
                    && string(v).is_none_or(|path| self.is_it(&partial_name(path, dir)))
            })
        {
            self.readable = false;
        }
        e.node.for_each_child(&mut |c| {
            // A render's own options are read above.
            if render && let ExprNode::Hash { entries, .. } = &*c.node {
                entries.iter().for_each(|(_, v)| self.read(v, dir));
            } else {
                self.read(c, dir);
            }
        });
    }
}

/// A partial named by a value only the run has: it may be any of them. Not `render @card, …` or `render Row.new(…)`,
/// an object, which picks its own.
fn computed(args: &[Expr], dir: &str, partial: &str) -> bool {
    let unknown = |e: &Expr| match &*e.node {
        ExprNode::Var { .. } => true,
        ExprNode::Send { method, .. } => method.as_str() != "new",
        _ => may_spell(e, dir, partial),
    };
    match args {
        [options] => match &*options.node {
            ExprNode::Hash { entries, .. } => entries.iter().any(|(k, v)| {
                symbol(k).is_some_and(|k| k.as_str() == "partial")
                    && (unknown(v) || matches!(&*v.node, ExprNode::Ivar { .. }))
            }),
            _ => false,
        },
        [name, locals] => matches!(&*locals.node, ExprNode::Hash { .. }) && unknown(name),
        _ => false,
    }
}

/// `"books/#{kind}"`, which some `kind` makes this partial's name.
fn may_spell(e: &Expr, dir: &str, partial: &str) -> bool {
    let ExprNode::StringInterp { parts } = &*e.node else {
        return false;
    };
    let text = |part: Option<&InterpPart>| match part {
        Some(InterpPart::Text { value }) => value.clone(),
        _ => String::new(),
    };
    let (head, tail) = (text(parts.first()), text(parts.last()));
    let head = head.trim_start_matches('/');
    let Some((own, leaf)) = partial.rsplit_once("/_") else {
        return true;
    };
    let whole = format!("{own}/{leaf}");
    let spells = |name: &str| {
        name.len() >= head.len() + tail.len() && name.starts_with(head) && name.ends_with(&tail)
    };
    spells(&whole) || own == dir && spells(leaf)
}

fn string(e: &Expr) -> Option<&str> {
    match &*e.node {
        ExprNode::Lit {
            value: Literal::Str { value },
        } => Some(value),
        _ => None,
    }
}

fn symbol(e: &Expr) -> Option<&Symbol> {
    match &*e.node {
        ExprNode::Lit {
            value: Literal::Sym { value },
        } => Some(value),
        _ => None,
    }
}

fn partial_name(path: &str, own_dir: &str) -> String {
    let (dir, base) = path.rsplit_once('/').unwrap_or((own_dir, path));
    format!("{}/_{base}", dir.trim_start_matches('/'))
}

/// The partial a render names by a literal, with the locals it passes (`None` when some are not spelled out).
fn named(args: &[Expr], dir: &str) -> Option<(String, Option<Vec<Symbol>>)> {
    let keys = |e: &Expr| -> Option<Vec<Symbol>> {
        let ExprNode::Hash { entries, .. } = &*e.node else {
            return None;
        };
        let mut names = Vec::new();
        for (key, _) in entries {
            let key = symbol(key)?;
            if !names.contains(key) {
                names.push(key.clone());
            }
        }
        Some(names)
    };
    match args {
        [path] if string(path).is_some() => {
            Some((partial_name(string(path)?, dir), Some(Vec::new())))
        }
        [path, locals] if string(path).is_some() => {
            Some((partial_name(string(path)?, dir), keys(locals)))
        }
        [options] => {
            let ExprNode::Hash { entries, .. } = &*options.node else {
                return None;
            };
            let path = entries
                .iter()
                .find(|(k, _)| symbol(k).is_some_and(|k| k.as_str() == "partial"))
                .and_then(|(_, v)| string(v))?;
            let mut names = Some(Vec::new());
            for (key, value) in entries {
                match symbol(key).map(|k| k.as_str()) {
                    Some(
                        "partial" | "formats" | "layout" | "status" | "content_type" | "variants"
                        | "handlers",
                    ) => {}
                    Some("locals") => names = keys(value),
                    // `object:`, `collection:` and `as:` pass locals of their own.
                    _ => return Some((partial_name(path, dir), None)),
                }
            }
            Some((partial_name(path, dir), names))
        }
        _ => None,
    }
}
