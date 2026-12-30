//! importmap-rails' tag helpers, where they ask for more than every pin preloaded: each brought to a call that is given the paths it
//! preloads. The import map is read at ingest, so which pins an entry point preloads is known here.

use crate::App;
use crate::app::{ImportmapPin, Preload};
use crate::expr::{ArrayStyle, Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;
use crate::ty::Ty;

/// What `view_to_library` writes as `ActionView::ViewHelpers.<name>`, the underscore dropped. No app can have a helper of the name.
pub(crate) const SETTLED: [&str; 4] =
    ["_importmap_tags", "_importmap_inline_tag", "_importmap_preload_tags", "_importmap_module_tag"];

pub fn apply(app: &mut App) {
    let App { views, importmap, engine_importmaps, .. } = app;
    let own = importmap.as_ref().map(|m| m.pins.as_slice()).unwrap_or_default();
    let maps = Maps { own, engines: engine_importmaps.iter().map(|(module, map)| (module.as_str(), map.pins.as_slice())).collect() };
    views.iter_mut().for_each(|v| maps.rewrite(&mut v.body));
}

struct Maps<'a> {
    own: &'a [ImportmapPin],
    engines: Vec<(&'a str, &'a [ImportmapPin])>,
}

impl Maps<'_> {
    fn rewrite(&self, e: &mut Expr) {
        e.node.for_each_child_mut(&mut |c| self.rewrite(c));
        let settled = match &*e.node {
            ExprNode::Send { recv: None, method, args, block: None, .. } => self.settled(method.as_str(), args, e.span),
            _ => None,
        };
        if let Some((name, args)) = settled {
            *e.node = ExprNode::Send { recv: None, method: Symbol::from(name), args, block: None, parenthesized: true };
        }
    }

    fn settled(&self, method: &str, args: &[Expr], span: Span) -> Option<(&'static str, Vec<Expr>)> {
        let (positional, options) = match args.split_last() {
            Some((last, lead)) => match &*last.node {
                ExprNode::Hash { entries, .. } => (lead, entries.as_slice()),
                _ => (args, &[][..]),
            },
            None => (args, &[][..]),
        };
        let mut map = None;
        let mut entry = None;
        for (key, value) in options {
            match &*key.node {
                ExprNode::Lit { value: Literal::Sym { value: name } } if name.as_str() == "importmap" => map = Some(value),
                ExprNode::Lit { value: Literal::Sym { value: name } } if name.as_str() == "entry_point" => entry = Some(value.clone()),
                _ => return None,
            }
        }
        match (method, positional) {
            ("javascript_importmap_tags", [] | [_]) if entry.is_none() => {
                let (pins, read) = self.map(map, span)?;
                if pins.iter().all(|p| p.preload == Preload::Always && !p.path.contains(['&', '<', '>', '"', '\''])) {
                    return None;
                }
                let entry = positional.first().cloned().unwrap_or_else(|| text("application", span));
                Some(("_importmap_tags", vec![read, preloads(pins, &entry), entry]))
            }
            ("javascript_inline_importmap_tag", []) if options.is_empty() => Some(("_importmap_inline_tag", vec![self.map(None, span)?.1])),
            ("javascript_importmap_module_preload_tags", [] | [_]) if map.is_none() => {
                let (pins, _) = self.map(positional.first(), span)?;
                Some(("_importmap_preload_tags", vec![preloads(pins, &entry.unwrap_or_else(|| text("application", span)))]))
            }
            ("javascript_import_module_tag", [_, ..]) if options.is_empty() => {
                Some(("_importmap_module_tag", vec![strings(positional.to_vec(), span)]))
            }
            ("javascript_module_preload_tag", [_, ..]) if options.is_empty() => {
                Some(("_importmap_preload_tags", vec![strings(positional.to_vec(), span)]))
            }
            _ => None,
        }
    }

    /// The pins of `<Module>.importmap`, or of the app's own, and the call that reads them.
    fn map(&self, given: Option<&Expr>, span: Span) -> Option<(&[ImportmapPin], Expr)> {
        let module = match given.map(|g| &*g.node) {
            None => None,
            Some(ExprNode::Send { recv: Some(recv), method, args, block: None, .. }) if method.as_str() == "importmap" && args.is_empty() => {
                match &*recv.node {
                    ExprNode::Const { path } => Some(path.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("::")),
                    ExprNode::Send { recv: Some(rails), method, .. }
                        if method.as_str() == "application" && matches!(&*rails.node, ExprNode::Const { path } if path.last().is_some_and(|p| p.as_str() == "Rails")) =>
                    {
                        None
                    }
                    _ => return None,
                }
            }
            Some(_) => return None,
        };
        let (pins, reader) = match module {
            None => (self.own, "pins".to_string()),
            Some(module) => {
                let (_, pins) = self.engines.iter().find(|(name, _)| *name == module)?;
                (*pins, super::importmap_to_library::engine_pins_name(&module))
            }
        };
        if pins.is_empty() {
            return None;
        }
        let importmap = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Importmap")] });
        let read = ExprNode::Send { recv: Some(importmap), method: Symbol::from(reader), args: Vec::new(), block: None, parenthesized: true };
        Some((pins, Expr::new(span, read)))
    }
}

/// The paths `entry` preloads: a list where it is written out, else one chosen by each entry point a pin names.
fn preloads(pins: &[ImportmapPin], entry: &Expr) -> Expr {
    let span = entry.span;
    let list = |entries: &[&str]| {
        let mut paths: Vec<&str> = Vec::new();
        for pin in pins.iter().filter(|p| p.preloads(entries)) {
            // One link for two names of one file: the gem keys them by path.
            if !paths.contains(&pin.path.as_str()) {
                paths.push(&pin.path);
            }
        }
        strings(paths.into_iter().map(|p| text(p, span)).collect(), span)
    };
    if let Some(name) = literal(entry) {
        return list(&[name]);
    }
    if let ExprNode::Array { elements, .. } = &*entry.node
        && let Some(names) = elements.iter().map(literal).collect::<Option<Vec<_>>>()
    {
        return list(&names);
    }
    let mut named: Vec<&str> = pins.iter().flat_map(|p| if let Preload::For(names) = &p.preload { names.as_slice() } else { &[] }).map(String::as_str).collect();
    named.sort_unstable();
    named.dedup();
    named.into_iter().fold(list(&[]), |rest, name| {
        let is = ExprNode::Send { recv: Some(entry.clone()), method: Symbol::from("=="), args: vec![text(name, span)], block: None, parenthesized: false };
        let ty = rest.ty.clone();
        let mut chosen = Expr::new(span, ExprNode::If { cond: Expr::new(span, is), then_branch: list(&[name]), else_branch: rest });
        chosen.ty = ty;
        chosen
    })
}

fn literal(e: &Expr) -> Option<&str> {
    match &*e.node {
        ExprNode::Lit { value: Literal::Str { value } } => Some(value.as_str()),
        _ => None,
    }
}

fn text(value: &str, span: Span) -> Expr {
    let mut e = Expr::new(span, ExprNode::Lit { value: Literal::Str { value: value.into() } });
    e.ty = Some(Ty::Str);
    e
}

fn strings(elements: Vec<Expr>, span: Span) -> Expr {
    let mut e = Expr::new(span, ExprNode::Array { elements, style: ArrayStyle::Brackets });
    e.ty = Some(Ty::Array { elem: std::sync::Arc::new(Ty::Str) });
    e
}
