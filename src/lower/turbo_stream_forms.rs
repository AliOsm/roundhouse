//! turbo-rails' `turbo_stream` builder in a view, brought to the forms `view_to_library` writes out: a target and its content, a
//! target and a block, and a target and `partial:`. The content is chosen as `Turbo::Streams::TagBuilder#render_template` does.

use crate::App;
use crate::build_target::BuildTarget;
use crate::det::HashMap;
use crate::dialect::View;
use crate::expr::{ArrayStyle, BlockStyle, Expr, ExprNode, LValue, Literal};
use crate::ident::{Symbol, VarId};
use crate::naming::{pluralize_snake, snake_case};
use crate::span::Span;
use crate::ty::Ty;

pub(crate) struct Forms {
    /// A model's partial by its class, and the local that takes the record.
    partials: HashMap<String, (String, String)>,
    by_name: HashMap<String, String>,
    /// The partials with a Turbo Stream template, which a block's `render` in such a view would take for the HTML one.
    streams: crate::det::HashSet<String>,
    ruby_family: bool,
}

pub fn apply(app: &mut App, target: BuildTarget) {
    if !app.views.iter().any(|v| builds(&v.body)) {
        return;
    }
    let forms = Forms::of(app, target);
    app.views.iter_mut().for_each(|v| forms.rewrite_view(v));
}

pub(crate) fn builds(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Send { recv: Some(r), .. } if is_builder(r));
    e.node.for_each_child(&mut |c| found = found || builds(c));
    found
}

pub(crate) fn is_builder(recv: &Expr) -> bool {
    matches!(&*recv.node, ExprNode::Send { recv: None, method, args, block: None, .. } if method.as_str() == "turbo_stream" && args.is_empty())
}

/// `Turbo::Streams::TagBuilder` plus every module (both app and source-gem)
/// directly or transitively included into `Turbo::Streams::TagBuilder`.
pub(crate) fn tag_builder_strict_classes(app: &App) -> crate::det::HashSet<crate::ident::ClassId> {
    let mut out = crate::det::HashSet::default();
    let tb_id = crate::ident::ClassId(Symbol::from(
        crate::ingest::load_hooks::TURBO_STREAMS_TAG_BUILDER_CLASS,
    ));
    let mut pending: Vec<crate::ident::ClassId> = Vec::new();
    for lc in app.library_classes.iter().filter(|c| c.name == tb_id) {
        out.insert(lc.name.clone());
        pending.extend(lc.includes().cloned());
    }
    while let Some(module) = pending.pop() {
        let normalized = module.0.as_str().trim_start_matches("::");
        for lc in app
            .library_classes
            .iter()
            .filter(|c| c.name.0.as_str().trim_start_matches("::") == normalized)
        {
            if out.insert(lc.name.clone()) {
                pending.extend(lc.includes().cloned());
            }
        }
    }
    out
}

/// Public non-reserved instance method names contributed to
/// `Turbo::Streams::TagBuilder` via `ActiveSupport.on_load(:turbo_streams_tag_builder)`
/// (either defined directly in the hook or defined on a module directly or
/// transitively included by it).
pub(crate) fn custom_turbo_stream_actions(
    library_classes: &[crate::dialect::LibraryClass],
) -> crate::det::HashSet<String> {
    use crate::dialect::{MethodReceiver, MethodVisibility};
    let mut out = crate::det::HashSet::default();
    let mut hidden = crate::det::HashSet::default();
    let mut pending: Vec<&crate::ident::ClassId> = Vec::new();
    for lc in library_classes
        .iter()
        .filter(|c| c.name.0.as_str() == crate::ingest::load_hooks::TURBO_STREAMS_TAG_BUILDER_CLASS)
    {
        for m in lc.methods().filter(|m| m.receiver == MethodReceiver::Instance) {
            if crate::ingest::load_hooks::is_reserved_tag_builder_method(m.name.as_str()) {
                continue;
            }
            if m.visibility == MethodVisibility::Public {
                hidden.remove(m.name.as_str());
                out.insert(m.name.as_str().to_string());
            } else {
                out.remove(m.name.as_str());
                hidden.insert(m.name.as_str().to_string());
            }
        }
        for call in lc.calls().filter(|c| c.decisions & crate::expr::INHERITED_VISIBILITY != 0) {
            if let ExprNode::Send { method: marker, args, .. } = &*call.node {
                let is_public = marker.as_str() == "public";
                for arg in args {
                    let name = match &*arg.node {
                        ExprNode::Lit { value: Literal::Sym { value } } => value.as_str(),
                        ExprNode::Lit { value: Literal::Str { value } } => value.as_str(),
                        _ => continue,
                    };
                    if crate::ingest::load_hooks::is_reserved_tag_builder_method(name) {
                        continue;
                    }
                    if is_public {
                        hidden.remove(name);
                    } else {
                        out.remove(name);
                        hidden.insert(name.to_string());
                    }
                }
            }
        }
        pending.extend(lc.includes());
    }
    let mut seen = crate::det::HashSet::default();
    while let Some(module) = pending.pop() {
        let normalized = module.0.as_str().trim_start_matches("::");
        if !seen.insert(normalized.to_string()) {
            continue;
        }
        for lc in library_classes
            .iter()
            .filter(|c| c.name.0.as_str().trim_start_matches("::") == normalized)
        {
            for m in lc
                .methods()
                .filter(|m| m.receiver == MethodReceiver::Instance && m.visibility == MethodVisibility::Public)
            {
                if !crate::ingest::load_hooks::is_reserved_tag_builder_method(m.name.as_str())
                    && !hidden.contains(m.name.as_str())
                {
                    out.insert(m.name.as_str().to_string());
                }
            }
            pending.extend(lc.includes());
        }
    }
    out
}

impl Forms {
    pub(crate) fn of(app: &App, target: BuildTarget) -> Self {
        let mut partials = HashMap::default();
        let mut by_name = HashMap::default();
        for model in &app.models {
            // Not one whose partial only the row or the app's own method tells.
            if !model.sti_subclass_names.is_empty() || model.methods().any(|m| m.name.as_str() == "to_partial_path") {
                continue;
            }
            let class = model.name.0.as_str();
            let mut dirs: Vec<String> = class.split("::").map(snake_case).collect();
            let Some(element) = dirs.pop() else { continue };
            dirs.push(pluralize_snake(&element));
            let path = format!("{}/{element}", dirs.join("/"));
            let written = format!("{}/_{element}", dirs.join("/"));
            if app.views.iter().any(|v| v.format.as_str() == "html" && v.name.as_str() == written) {
                by_name.insert(element.clone(), class.to_string());
                partials.insert(class.to_string(), (path, element));
            }
        }
        let streams = app.views.iter().filter(|v| v.format.as_str() == "turbo_stream").map(|v| v.name.as_str().to_string()).collect();
        Forms { partials, by_name, streams, ruby_family: matches!(target, BuildTarget::Ruby | BuildTarget::Jruby | BuildTarget::Spinel) }
    }

    pub(crate) fn rewrite_view(&self, view: &mut View) {
        let stream = view.format.as_str() == "turbo_stream";
        self.rewrite(&mut view.body, stream);
    }

    fn rewrite(&self, e: &mut Expr, stream: bool) {
        e.node.for_each_child_mut(&mut |c| self.rewrite(c, stream));
        let Some(settled) = self.settled(e, stream) else { return };
        *e.node = settled;
    }

    fn settled(&self, e: &Expr, stream: bool) -> Option<ExprNode> {
        let ExprNode::Send { recv: Some(recv), method, args, block, .. } = &*e.node else { return None };
        if !is_builder(recv) {
            return None;
        }
        let call = |args: Vec<Expr>, block: Option<Expr>| {
            Some(ExprNode::Send { recv: Some(recv.clone()), method: method.clone(), args, block, parenthesized: true })
        };
        if method.as_str() == "refresh" && self.ruby_family && block.is_none() {
            return refresh(args, e.span);
        }
        let (_, _, rest) = crate::lower::view::turbo_stream_action(method.as_str(), args)?;
        let lead = &args[..args.len() - rest.len()];
        let (positional, options) = match rest.split_last() {
            Some((last, lead)) if matches!(&*last.node, ExprNode::Hash { .. }) => (lead, Some(last)),
            _ => (rest, None),
        };
        let mut entries: Vec<(Expr, Expr)> = match options.map(|o| &*o.node) {
            Some(ExprNode::Hash { entries, .. }) => entries.clone(),
            _ => Vec::new(),
        };
        let named = |e: &Expr, name: &str| matches!(&*e.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == name);
        let mut take = |name: &str| entries.iter().position(|(k, _)| named(k, name)).map(|i| entries.remove(i).1);
        if take("allow_inferred_rendering").is_some() {
            return None;
        }
        let (target, content) = match positional {
            [target] => (target, None),
            [target, content] => (target, Some(content)),
            _ => return None,
        };
        let with = |entries: &[(Expr, Expr)], content: Option<Expr>, block: Option<Expr>| {
            let mut args = lead.to_vec();
            args.push(target.clone());
            args.extend(content);
            if !entries.is_empty() {
                args.push(Expr::new(e.span, ExprNode::Hash { entries: entries.to_vec(), kwargs: true }));
            }
            call(args, block)
        };
        let nil = |e: &Expr| matches!(&*e.node, ExprNode::Lit { value: Literal::Nil });
        if let Some(content) = content.filter(|c| !nil(c)) {
            // The other arms' options and block are not read where there is content.
            let turbo: Vec<(Expr, Expr)> = entries.iter().filter(|(k, _)| named(k, "method")).cloned().collect();
            if let Some(record) = self.typed(content) {
                return (!self.names_itself(content, record) || !turbo.is_empty())
                    .then(|| with(&turbo, None, Some(ruby_block(self.render(record, content, e.span), e.span))))
                    .flatten();
            }
            if entries.is_empty() || !id_text(content) {
                return None;
            }
            if turbo.is_empty() {
                return with(&[], Some(content.clone()), None);
            }
            let raw = Expr::new(e.span, ExprNode::Send { recv: None, method: Symbol::from("raw"), args: vec![content.clone()], block: None, parenthesized: true });
            return with(&turbo, None, Some(ruby_block(raw, e.span)));
        }
        if let Some(block) = block {
            let (Some(path), locals) = (take("partial").or_else(|| take("layout")), take("locals")) else { return None };
            let ExprNode::Lit { value: Literal::Str { value } } = &*path.node else { return None };
            if stream && value.rsplit_once('/').is_none_or(|(dir, base)| self.streams.contains(&format!("{dir}/_{base}"))) {
                return None;
            }
            let mut options = vec![(symbol("layout", e.span), path.clone())];
            options.extend(locals.map(|l| (symbol("locals", e.span), l)));
            let mut inner = block.clone();
            if let ExprNode::Lambda { body, .. } = &mut *inner.node
                && !writes_buffer(body)
            {
                *body = appended(body.clone(), e.span);
            }
            let hash = Expr::new(e.span, ExprNode::Hash { entries: options, kwargs: true });
            let render = Expr::new(e.span, ExprNode::Send { recv: None, method: Symbol::from("render"), args: vec![hash], block: Some(inner), parenthesized: true });
            return with(&entries, None, Some(lambda(appended(render, e.span), e.span)));
        }
        if let Some(html) = take("html") {
            return with(&entries, None, Some(ruby_block(html, e.span)));
        }
        if let Some(plain) = take("plain") {
            let text = Expr::new(e.span, ExprNode::Send { recv: Some(plain), method: Symbol::from("to_s"), args: Vec::new(), block: None, parenthesized: false });
            return with(&entries, Some(Expr { ty: Some(Ty::Str), ..text }), None);
        }
        // An action of the app's own, whose partial the render graph does not read off the call.
        if matches!(method.as_str(), "action" | "action_all") && entries.iter().any(|(k, _)| named(k, "partial")) {
            let (turbo, mut rendering): (Vec<_>, Vec<_>) = entries.into_iter().partition(|(k, _)| named(k, "method"));
            let html = Expr::new(e.span, ExprNode::Array { elements: vec![symbol("html", e.span)], style: ArrayStyle::Brackets });
            rendering.push((symbol("formats", e.span), html));
            let hash = Expr::new(e.span, ExprNode::Hash { entries: rendering, kwargs: true });
            let render = Expr::new(e.span, ExprNode::Send { recv: None, method: Symbol::from("render"), args: vec![hash], block: None, parenthesized: true });
            return with(&turbo, None, Some(ruby_block(render, e.span)));
        }
        // Rendering options of its own (`partial:`): `view_to_library`'s to read.
        if entries.iter().any(|(k, _)| !named(k, "method")) {
            return None;
        }
        if matches!(method.as_str(), "remove" | "remove_all") {
            return None;
        }
        let record = self.typed(target).or_else(|| self.by_convention(target));
        // Not one a call answers, which would be made again for the content.
        if record.is_some() && crate::lower::view_to_library::bare_record_name(target).is_none() {
            return None;
        }
        match record {
            Some(record) => with(&entries, None, Some(ruby_block(self.render(record, target, e.span), e.span))),
            // Not one of no known type, which may be a record.
            None if id_text(target) => with(&entries, Some(string("", e.span)), None),
            None => None,
        }
    }

    fn typed(&self, e: &Expr) -> Option<&(String, String)> {
        match e.ty.as_ref().map(Ty::peel_nilable) {
            Some(Ty::Class { id, .. }) => self.partials.get(id.0.as_str()),
            _ => None,
        }
    }

    fn by_convention(&self, e: &Expr) -> Option<&(String, String)> {
        let known = !matches!(e.ty, None | Some(Ty::Untyped) | Some(Ty::Var { .. }));
        crate::lower::view_to_library::bare_record_name(e).filter(|_| !known).and_then(|n| self.by_name.get(&n)).and_then(|class| self.partials.get(class))
    }

    /// Whether `view_to_library` finds the record's partial by the name it is held under.
    fn names_itself(&self, e: &Expr, record: &(String, String)) -> bool {
        let class = crate::lower::view_to_library::bare_record_name(e).and_then(|n| self.by_name.get(&n));
        class.and_then(|class| self.partials.get(class)) == Some(record)
    }

    fn render(&self, (path, local): &(String, String), record: &Expr, span: Span) -> Expr {
        let locals = Expr::new(span, ExprNode::Hash { entries: vec![(symbol(local, span), record.clone())], kwargs: false });
        let options = vec![
            (symbol("partial", span), string(path, span)),
            (symbol("formats", span), Expr::new(span, ExprNode::Array { elements: vec![symbol("html", span)], style: ArrayStyle::Brackets })),
            (symbol("locals", span), locals),
        ];
        let hash = Expr::new(span, ExprNode::Hash { entries: options, kwargs: true });
        Expr::new(span, ExprNode::Send { recv: None, method: Symbol::from("render"), args: vec![hash], block: None, parenthesized: true })
    }
}

fn id_text(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Lit { value: Literal::Str { .. } | Literal::Sym { .. } } | ExprNode::StringInterp { .. }) || matches!(e.ty, Some(Ty::Str | Ty::Sym))
}

/// `Turbo.refresh_stream(<request id>, <attributes>)`, whose default is the id of the request being served.
fn refresh(args: &[Expr], span: Span) -> Option<ExprNode> {
    let mut entries = match args {
        [] => Vec::new(),
        [only] => match &*only.node {
            ExprNode::Hash { entries, .. } => entries.clone(),
            _ => return None,
        },
        _ => return None,
    };
    // Nor the tag's own parts, of which Rails writes one each.
    let plain = |k: &Expr| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if !matches!(value.as_str(), "action" | "target" | "targets" | "template"));
    if !entries.iter().all(|(k, _)| plain(k)) {
        return None;
    }
    let turbo = || Expr::new(span, ExprNode::Const { path: vec![Symbol::from("Turbo")] });
    let send = |recv: Expr, method: &str, args: Vec<Expr>| {
        Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized: true })
    };
    let id = entries
        .iter()
        .position(|(k, _)| matches!(&*k.node, ExprNode::Lit { value: Literal::Sym { value } } if value.as_str() == "request_id"))
        .map(|i| entries.remove(i).1)
        .unwrap_or_else(|| send(turbo(), "current_request_id", Vec::new()));
    let helpers = Expr::new(span, ExprNode::Const { path: vec![Symbol::from("ActionView"), Symbol::from("ViewHelpers")] });
    let attributes = match entries.is_empty() {
        true => string("", span),
        false => send(helpers, "render_attrs", vec![Expr::new(span, ExprNode::Hash { entries, kwargs: false })]),
    };
    let mut tag = send(turbo(), "refresh_stream", vec![id, attributes]);
    tag.ty = Some(Ty::Str);
    Some(ExprNode::Send { recv: None, method: Symbol::from("raw"), args: vec![tag], block: None, parenthesized: true })
}

fn symbol(name: &str, span: Span) -> Expr {
    Expr::new(span, ExprNode::Lit { value: Literal::Sym { value: Symbol::from(name) } })
}

fn string(text: &str, span: Span) -> Expr {
    Expr { ty: Some(Ty::Str), ..Expr::new(span, ExprNode::Lit { value: Literal::Str { value: text.to_string() } }) }
}

fn lambda(body: Expr, span: Span) -> Expr {
    Expr::new(
        span,
        ExprNode::Lambda {
            params: Vec::new(),
            extra_params: Vec::new(),
            rest_param: None,
            block_param: None,
            block_locals: Vec::new(),
            body,
            block_style: BlockStyle::Do,
        },
    )
}

/// A block answering `value`, as a template's `<%= value %>` in it.
fn ruby_block(value: Expr, span: Span) -> Expr {
    lambda(appended(value, span), span)
}

/// `_buf = _buf + (value).to_s`, as compiled ERB writes `<%= value %>`.
pub(crate) fn appended(value: Expr, span: Span) -> Expr {
    let send = |recv: Expr, method: &str, args: Vec<Expr>| {
        Expr::new(span, ExprNode::Send { recv: Some(recv), method: Symbol::from(method), args, block: None, parenthesized: false })
    };
    let buffer = Symbol::from("_buf");
    let read = Expr::new(span, ExprNode::Var { id: VarId(0), name: buffer.clone() });
    let text = send(value, "to_s", Vec::new());
    let value = send(read, "+", vec![text]);
    Expr::new(span, ExprNode::Assign { target: LValue::Var { id: VarId(0), name: buffer }, value })
}

fn writes_buffer(e: &Expr) -> bool {
    let mut found = matches!(&*e.node, ExprNode::Assign { target: LValue::Var { name, .. }, .. } if name.as_str() == "_buf");
    e.node.for_each_child(&mut |c| found = found || writes_buffer(c));
    found
}
