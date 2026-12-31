//! `<%= render partial: "book", collection: @books %>` where `_book` reads `book_counter`, the element's place: read as
//! `safe_join(@books.each_with_index.map { |book, book_counter| render(partial: "book", locals: { … }) })`.

use crate::app::App;
use crate::det::{HashMap, HashSet};
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::{Symbol, VarId};

pub(super) fn rewrite(app: &mut App) {
    let mut readers: HashMap<String, HashSet<Symbol>> = HashMap::default();
    for view in app.views.iter().filter(|v| v.strict_locals.is_none()) {
        let mut names = HashSet::default();
        counters(&view.body, &mut names);
        if !names.is_empty() {
            readers.entry(view.name.as_str().to_string()).or_default().extend(names);
        }
    }
    if readers.is_empty() {
        return;
    }
    for view in &mut app.views {
        let dir = view.name.as_str().rsplit_once('/').map_or("", |(dir, _)| dir).to_string();
        write(&mut view.body, &dir, &readers);
    }
}

fn counters(e: &Expr, out: &mut HashSet<Symbol>) {
    match &*e.node {
        ExprNode::Var { name, .. } if name.as_str().ends_with("_counter") => _ = out.insert(name.clone()),
        ExprNode::Send { recv: None, method, args, block: None, .. } if args.is_empty() && method.as_str().ends_with("_counter") => {
            out.insert(method.clone());
        }
        _ => {}
    }
    e.node.for_each_child(&mut |c| counters(c, out));
}

fn key(k: &Expr) -> &str {
    match &*k.node {
        ExprNode::Lit { value: Literal::Sym { value } } => value.as_str(),
        _ => "",
    }
}

fn write(e: &mut Expr, dir: &str, readers: &HashMap<String, HashSet<Symbol>>) {
    if let ExprNode::BoolOp { left, right, .. } = &mut *e.node {
        // Not of an empty list's `render(…) || "none"`: Rails answers nil there, and a joined list "".
        write(right, dir, readers);
        left.node.for_each_child_mut(&mut |c| write(c, dir, readers));
        return;
    }
    e.node.for_each_child_mut(&mut |c| write(c, dir, readers));
    let span = e.span;
    let ExprNode::Send { recv: None, method, args, block: None, .. } = &mut *e.node else { return };
    let ("render", [options]) = (method.as_str(), args.as_mut_slice()) else { return };
    let ExprNode::Hash { entries, .. } = &mut *options.node else { return };
    let text = |name: &str| {
        entries.iter().find(|(k, _)| key(k) == name).and_then(|(_, v)| match &*v.node {
            ExprNode::Lit { value: Literal::Sym { value } } => Some(value.as_str().to_string()),
            ExprNode::Lit { value: Literal::Str { value } } => Some(value.clone()),
            _ => None,
        })
    };
    let Some(partial) = text("partial") else { return };
    let (folder, base) = partial.rsplit_once('/').unwrap_or((dir, partial.as_str()));
    let local = text("as").unwrap_or_else(|| base.to_string());
    let counter = Symbol::from(format!("{local}_counter"));
    if !readers.get(&format!("{folder}/_{base}")).is_some_and(|names| names.contains(&counter))
        || !entries.iter().all(|(k, _)| matches!(key(k), "partial" | "collection" | "as" | "locals"))
        || !entries.iter().all(|(k, v)| key(k) != "locals" || matches!(&*v.node, ExprNode::Hash { .. }))
    {
        return;
    }
    let Some(at) = entries.iter().position(|(k, _)| key(k) == "collection") else { return };
    let node = |node: ExprNode| Expr::new(span, node);
    let sym = |name: &str| node(ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } });
    let call = |recv: Option<Expr>, method: &str, args: Vec<Expr>, block: Option<Expr>| {
        node(ExprNode::Send { recv, method: Symbol::from(method), args, block, parenthesized: true })
    };
    let list = entries.remove(at).1;
    let mut locals = match entries.iter_mut().find(|(k, _)| key(k) == "locals").map(|(_, v)| &mut *v.node) {
        Some(ExprNode::Hash { entries, .. }) => std::mem::take(entries),
        _ => Vec::new(),
    };
    // Rails sets the element and its place over locals of their names.
    locals.retain(|(k, _)| key(k) != local && key(k) != counter.as_str());
    let var = |name: &str| node(ExprNode::Var { id: VarId(0), name: Symbol::from(name) });
    locals.push((sym(&local), var(&local)));
    locals.push((sym(counter.as_str()), var(counter.as_str())));
    let shown = call(
        None,
        "render",
        vec![node(ExprNode::Hash {
            entries: vec![
                (sym("partial"), node(ExprNode::Lit { value: Literal::Str { value: partial.clone() } })),
                (sym("locals"), node(ExprNode::Hash { entries: locals, kwargs: false })),
            ],
            kwargs: true,
        })],
        None,
    );
    let block = node(ExprNode::Lambda {
        params: vec![Symbol::from(local.as_str()), counter],
        rest_param: None,
        extra_params: vec![],
        block_param: None,
        block_locals: vec![],
        body: shown,
        block_style: Default::default(),
    });
    let rows = call(Some(call(Some(list), "each_with_index", vec![], None)), "map", vec![], Some(block));
    *e = call(None, "safe_join", vec![rows], None);
}
