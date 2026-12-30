//! Kaminari's `paginate` helper, written out: the call renders the app's `kaminari/_paginator`, or the gem's own, and the
//! tags in it render the partials beside it, over `runtime/gems/kaminari`'s `Paginator`.
//!
//! ```erb
//! <%= paginate @loans, theme: "short" %>
//! <%= render partial: "kaminari/short/paginator", locals: { paginator: Kaminari::Helpers::Paginator.new(@loans.total_pages, …) } %>
//! ```
//!
//! The links keep the request's own path, where Rails takes the first route of the action. Left as written, and so
//! reported: a call outside a template, a theme only known at run time, `views_prefix:`, `template:`, `paginator_class:`, a
//! `params:` that names another action, and a route with the page in its path.
//!
//! The templates are kaminari-core 1.2.2's, under the licence beside them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::App;
use crate::controller_layout::controller_path;
use crate::diagnostic::DiagnosticKind;
use crate::dialect::View;
use crate::expr::{Expr, ExprNode, Literal};
use crate::ident::Symbol;
use crate::span::Span;
use crate::vfs::Vfs;

pub(super) const LOCALE: &str = include_str!("kaminari_views/kaminari.yml");

const TEMPLATES: &[(&str, &str)] = &[
    ("first_page", include_str!("kaminari_views/first_page.erb")),
    ("gap", include_str!("kaminari_views/gap.erb")),
    ("last_page", include_str!("kaminari_views/last_page.erb")),
    ("next_page", include_str!("kaminari_views/next_page.erb")),
    ("page", include_str!("kaminari_views/page.erb")),
    ("paginator", include_str!("kaminari_views/paginator.erb")),
    ("prev_page", include_str!("kaminari_views/prev_page.erb")),
];

/// What a tag's link goes to, of the paginator `p`; none for the gap.
const TAGS: &[(&str, Option<&str>)] = &[
    ("first_page", Some("1")),
    ("prev_page", Some("paginator.number - 1")),
    ("page", Some("page.number")),
    ("next_page", Some("paginator.number + 1")),
    ("last_page", Some("paginator.total_pages")),
    ("gap", None),
];

/// The gem's settings read from the initializers, by its own defaults.
struct Config {
    window: String,
    outer_window: String,
    left: String,
    right: String,
    param_name: String,
    /// What the routes name in their paths, where Rails would put the page, with the view folders each one's controller shows.
    in_paths: BTreeMap<String, BTreeSet<String>>,
    controllers: BTreeSet<String>,
    /// The folder of the template being read.
    folder: String,
}

struct Call {
    theme: Option<String>,
    options: BTreeMap<String, Expr>,
}

pub(super) fn expand<V: Vfs + ?Sized>(app: &mut App, vfs: &V, dir: &Path) {
    let templated = |app: &App| {
        app.views
            .iter()
            .any(|v| !v.name.as_str().starts_with("kaminari/") && calls(&v.body))
    };
    if !crate::lower::kaminari::locked(app) || !templated(app) {
        return;
    }
    let own = Symbol::from("paginate");
    if app
        .library_classes
        .iter()
        .any(|lc| lc.is_module && lc.methods().any(|m| m.name == own))
    {
        return;
    }
    let Some(mut config) = Config::read(vfs, dir) else {
        for view in &mut app.views {
            decline(
                &mut view.body,
                "Kaminari's settings are not literals the emitted app can take",
            );
        }
        return;
    };
    config.controllers = app
        .controllers
        .iter()
        .map(|c| controller_path(c.name.0.as_str()))
        .collect();
    for route in crate::lower::routes::flatten_routes(app) {
        for param in route.path_params {
            let folders = config.in_paths.entry(param).or_default();
            if !folders.contains(&controller_path(route.controller.0.as_str())) {
                folders.extend(shown_folders(app, route.controller.0.as_str()));
            }
        }
    }
    // What the calls of one theme hand its templates beside the gem's own.
    let mut themes: BTreeMap<Option<String>, BTreeSet<String>> = BTreeMap::new();
    for view in &app.views {
        config.folder = folder_of(view);
        for_each_call(&view.body, &mut |e| {
            if let Some(call) = Call::read(e, &config) {
                let extra = call
                    .options
                    .keys()
                    .filter(|key| !OPTIONS.contains(&key.as_str()))
                    .cloned();
                themes.entry(call.theme).or_default().extend(extra);
            }
        });
    }
    themes.retain(|theme, extra| {
        let folder = folder(theme.as_deref());
        let mut wanted = vec!["paginator".to_string()];
        let mut seen = BTreeSet::new();
        while let Some(name) = wanted.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            let file = format!("{folder}/_{name}");
            if !app.views.iter().any(|v| v.name.as_str() == file) {
                let template = TEMPLATES
                    .iter()
                    .find(|(own, _)| *own == name)
                    .filter(|_| theme.is_none());
                let beside = app
                    .views
                    .iter()
                    .find(|v| v.name.as_str().starts_with(&format!("{file}.")))
                    .and_then(|v| super::sources::path_of(v.body.span.file))
                    .and_then(|path| path.rsplit_once('/').map(|(folder, _)| folder.to_string()));
                let Some(view) =
                    template.and_then(|(_, source)| gem_template(&file, source, beside))
                else {
                    return false;
                };
                app.views.push(view);
            }
            let Some(view) = app.views.iter().find(|v| v.name.as_str() == file) else {
                return false;
            };
            if name == "paginator" {
                wanted.extend(
                    TAGS.iter()
                        .filter(|(tag, _)| names(&view.body, &format!("{tag}_tag")))
                        .map(|(tag, _)| tag.to_string()),
                );
            }
        }
        // `_first_page.en`, a locale's own, too.
        for view in app.views.iter_mut().filter(|v| {
            seen.iter().any(|name| {
                v.name
                    .as_str()
                    .strip_prefix(&format!("{folder}/_{name}"))
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
        }) {
            write_template(&mut view.body, &folder, extra);
        }
        true
    });
    for view in &mut app.views {
        config.folder = folder_of(view);
        write_calls(&mut view.body, &themes, &config);
        decline(
            &mut view.body,
            "its theme, options or route give links the emitted app can't write the same",
        );
    }
}

fn folder_of(view: &View) -> String {
    let name = view.name.as_str();
    name.rsplit_once('/')
        .map_or("", |(folder, _)| folder)
        .to_string()
}

/// The view folders the controller `name` shows: its own, those of the classes above it, and those a string in any of
/// them names (`render template: "articles/index"`).
fn shown_folders(app: &App, name: &str) -> BTreeSet<String> {
    fn strings(e: &Expr, wanted: &mut Vec<String>) {
        if let ExprNode::Lit {
            value: Literal::Str { value },
        } = &*e.node
            && let Some((folder, _)) = value.rsplit_once('/')
        {
            wanted.push(folder.to_string());
        }
        e.node.for_each_child(&mut |c| strings(c, wanted));
    }
    let mut wanted = Vec::new();
    let mut at = Some(name.to_string());
    let mut above = 0;
    while let Some(class) = at.take_if(|_| above < 16) {
        wanted.push(controller_path(&class));
        if let Some(controller) = app.controllers.iter().find(|c| c.name.0.as_str() == class) {
            controller
                .actions()
                .for_each(|action| strings(&action.body, &mut wanted));
            at = controller
                .parent
                .as_ref()
                .map(|parent| parent.0.to_string());
        }
        above += 1;
    }
    let mut shown = BTreeSet::new();
    while let Some(folder) = wanted.pop() {
        if shown.insert(folder.clone()) {
            app.views
                .iter()
                .filter(|v| folder_of(v) == folder)
                .for_each(|v| strings(&v.body, &mut wanted));
        }
    }
    shown
}

/// Told here: a template's call of a helper nothing defines is emitted as written.
fn decline(e: &mut Expr, detail: &str) {
    if is_call(e) {
        let detail = detail.to_string();
        e.diagnostic_mut()
            .get_or_insert(DiagnosticKind::Unsupported {
                target: None,
                construct: Symbol::from("paginate"),
                detail,
            });
        return;
    }
    e.node.for_each_child_mut(&mut |c| decline(c, detail));
}

const OPTIONS: &[&str] = &[
    "total_pages",
    "current_page",
    "per_page",
    "remote",
    "theme",
    "param_name",
    "params",
    "window",
    "inner_window",
    "outer_window",
    "left",
    "right",
];

fn folder(theme: Option<&str>) -> String {
    match theme {
        Some(theme) => format!("kaminari/{theme}"),
        None => "kaminari".to_string(),
    }
}

/// `beside`: the folder of the app's template for one locale, which Rails looks for ahead of the gem's by locale alone.
fn gem_template(file: &str, source: &str, beside: Option<String>) -> Option<View> {
    let path = format!("{file}.html.erb");
    let shown = match beside {
        Some(folder) => format!("{folder}/{}", path.rsplit('/').next().unwrap_or(&path)),
        None => format!("app/views/{path}"),
    };
    super::view::ingest_template(
        source,
        Path::new(&path),
        &shown,
        super::view::ViewEngine::Erb.compile_fn(),
    )
    .ok()
}

fn is_call(e: &Expr) -> bool {
    matches!(&*e.node, ExprNode::Send { recv: None, method, args, block: None, .. } if method.as_str() == "paginate" && !args.is_empty())
}

fn calls(e: &Expr) -> bool {
    let mut found = false;
    for_each_call(e, &mut |_| found = true);
    found
}

fn for_each_call(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    if is_call(e) {
        f(e);
    }
    e.node.for_each_child(&mut |c| for_each_call(c, f));
}

/// Whether `name` is asked of the template itself.
fn names(e: &Expr, name: &str) -> bool {
    let mut found =
        matches!(&*e.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == name);
    e.node
        .for_each_child(&mut |c| found = found || names(c, name));
    found
}

/// Reads twice as once: the page asks it for three numbers.
fn plain(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Ivar { .. } | ExprNode::Var { .. } => true,
        ExprNode::Send {
            recv,
            args,
            block: None,
            ..
        } => args.is_empty() && recv.as_ref().is_none_or(plain),
        _ => false,
    }
}

impl Call {
    fn read(e: &Expr, config: &Config) -> Option<Call> {
        let ExprNode::Send { args, .. } = &*e.node else {
            return None;
        };
        let (scope, options) = args.split_first()?;
        if !plain(scope) {
            return None;
        }
        let mut read = BTreeMap::new();
        match options {
            [] => {}
            [options] => entries(options, &mut read)?,
            _ => return None,
        }
        if [
            "views_prefix",
            "template",
            "paginator_class",
            "paginator",
            "page",
            "url",
        ]
        .iter()
        .any(|key| read.contains_key(*key))
        {
            return None;
        }
        // Each goes to the templates as a local's name.
        let local = |key: &String| {
            key.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !crate::ruby_core::is_keyword(key)
        };
        if !read.keys().all(local) {
            return None;
        }
        if let Some(params) = read.get("params") {
            let ExprNode::Hash { entries, .. } = &*params.node else {
                return None;
            };
            // Options of `url_for`, not of the query.
            let query = |key: &Expr| {
                literal(key).is_some_and(|key| {
                    !matches!(
                        key.as_str(),
                        "controller"
                            | "action"
                            | "host"
                            | "port"
                            | "protocol"
                            | "only_path"
                            | "anchor"
                            | "script_name"
                            | "format"
                            | "trailing_slash"
                            | "use_route"
                            | "subdomain"
                            | "domain"
                            | "user"
                            | "password"
                            | "original_script_name"
                            | "params"
                    )
                })
            };
            if !entries.iter().all(|(key, _)| query(key)) {
                return None;
            }
        }
        let named = read.get("param_name").and_then(literal);
        if named.as_deref().is_some_and(|name| !gem_reads(name)) {
            return None;
        }
        let name = named
            .as_deref()
            .unwrap_or(config.param_name.trim_matches([':', '"', '\'']));
        if config
            .in_paths
            .get(name)
            .is_some_and(|folders| config.may_show(folders))
        {
            return None;
        }
        let theme = match read.get("theme") {
            None => None,
            Some(theme)
                if matches!(
                    &*theme.node,
                    ExprNode::Lit {
                        value: Literal::Nil
                    }
                ) =>
            {
                None
            }
            Some(theme) => Some(literal(theme)?),
        };
        Some(Call {
            theme,
            options: read,
        })
    }
}

fn literal(e: &Expr) -> Option<String> {
    match &*e.node {
        ExprNode::Lit {
            value: Literal::Str { value },
        } => Some(value.clone()),
        ExprNode::Lit {
            value: Literal::Sym { value },
        } => Some(value.as_str().to_string()),
        _ => None,
    }
}

/// The options of a call. One given only at times (`**(name ? { param_name: name } : {})`) is nil at others, as the helper
/// reads a nil one.
fn entries(e: &Expr, out: &mut BTreeMap<String, Expr>) -> Option<()> {
    match &*e.node {
        ExprNode::KeywordSplat { value } => entries(value, out),
        ExprNode::Hash { entries, .. } => {
            for (key, value) in entries {
                out.insert(literal(key)?, value.clone());
            }
            Some(())
        }
        ExprNode::Send {
            recv: Some(recv),
            method,
            args,
            block: None,
            ..
        } if method.as_str() == "merge" => {
            entries(recv, out)?;
            args.iter().try_for_each(|arg| entries(arg, out))
        }
        ExprNode::If {
            cond,
            then_branch,
            else_branch,
        } => {
            let (mut yes, mut no) = (BTreeMap::new(), BTreeMap::new());
            entries(then_branch, &mut yes)?;
            entries(else_branch, &mut no)?;
            if !no.is_empty() || !plain(cond) {
                return None;
            }
            for (key, value) in yes {
                // Not over one the call gave before: the splat would leave that one.
                if out.contains_key(&key) {
                    return None;
                }
                let nil = Expr::new(
                    e.span,
                    ExprNode::Lit {
                        value: Literal::Nil,
                    },
                );
                out.insert(
                    key,
                    Expr::new(
                        e.span,
                        ExprNode::If {
                            cond: cond.clone(),
                            then_branch: value,
                            else_branch: nil,
                        },
                    ),
                );
            }
            Some(())
        }
        _ => None,
    }
}

/// `source`, read as the template's own code at `span`, each `__given_N` the expression given.
fn code(source: &str, given: &[&Expr], span: Span) -> Expr {
    let mut e = super::expr::ingest_ruby_program(source, "<kaminari>")
        .expect("the pagination code is Ruby");
    fn place(e: &mut Expr, given: &[&Expr], span: Span) {
        e.span = span;
        if let ExprNode::Send {
            recv: None, method, ..
        } = &*e.node
            && let Some(n) = method
                .as_str()
                .strip_prefix("__given_")
                .and_then(|n| n.parse::<usize>().ok())
        {
            *e = given[n].clone();
            return;
        }
        e.node.for_each_child_mut(&mut |c| place(c, given, span));
    }
    place(&mut e, given, span);
    match *e.node {
        ExprNode::Seq { mut exprs } if exprs.len() == 1 => exprs.remove(0),
        node => Expr::new(span, node),
    }
}

fn write_calls(e: &mut Expr, themes: &BTreeMap<Option<String>, BTreeSet<String>>, config: &Config) {
    if is_call(e)
        && let Some(call) = Call::read(e, config)
        && let Some(extra) = themes.get(&call.theme)
        && let ExprNode::Send { args, .. } = &*e.node
    {
        let mut given: Vec<&Expr> = vec![&args[0]];
        let mut asked = |key: &str, default: &str| match call.options.get(key) {
            Some(value)
                if matches!(
                    &*value.node,
                    ExprNode::Lit {
                        value: Literal::Nil
                    }
                ) =>
            {
                default.to_string()
            }
            Some(value) => {
                given.push(value);
                let name = format!("__given_{}", given.len() - 1);
                let sure = matches!(&*value.node, ExprNode::Lit { .. } | ExprNode::Hash { .. });
                if sure || matches!(default, "nil" | "false") {
                    name
                } else {
                    format!("({name} || {default})")
                }
            }
            None => default.to_string(),
        };
        let outer = asked("outer_window", &config.outer_window);
        let inner = asked("inner_window", &config.window);
        // A side of no width takes the outer window's.
        let side = |side: String| match side.parse::<u32>() {
            Ok(0) => outer.clone(),
            Ok(_) => side,
            Err(_) => format!("({side} == 0 ? {outer} : {side})"),
        };
        let (left, right) = (
            side(asked("left", &config.left)),
            side(asked("right", &config.right)),
        );
        let numbers = [
            asked("total_pages", "__given_0.total_pages"),
            asked("current_page", "__given_0.current_page"),
            asked("per_page", "__given_0.limit_value"),
            asked("remote", "false"),
            "request.path".to_string(),
            "request.query_parameters".to_string(),
            asked("params", "{}"),
            asked("param_name", &config.param_name),
            asked("window", &inner),
            left,
            right,
        ];
        let extra: String = extra
            .iter()
            .map(|key| format!(", {key}: {}", asked(key, "nil")))
            .collect();
        let source = format!(
            "render(partial: \"{}/paginator\", locals: {{ paginator: Kaminari::Helpers::Paginator.new({}){extra} }})",
            folder(call.theme.as_deref()),
            numbers.join(", ")
        );
        *e = code(&source, &given, e.span);
        return;
    }
    e.node
        .for_each_child_mut(&mut |c| write_calls(c, themes, config));
}

/// A theme's template, its own names read from the paginator.
fn write_template(e: &mut Expr, folder: &str, extra: &BTreeSet<String>) {
    let span = e.span;
    // `_buf = _buf + paginator.render do … end`: the block writes the buffer itself.
    if let ExprNode::Assign { value, .. } = &*e.node
        && let Some(body) = rendered_block(value)
    {
        let mut body = body.clone();
        write_template(&mut body, folder, extra);
        let mut shown = code("if paginator.many?\n  __given_0\nend", &[&body], span);
        shown.leading_blank_line = e.leading_blank_line;
        *e = shown;
        return;
    }
    let ExprNode::Send {
        recv, method, args, ..
    } = &mut *e.node
    else {
        e.node
            .for_each_child_mut(&mut |c| write_template(c, folder, extra));
        return;
    };
    if recv.is_none() {
        let name = method.as_str().to_string();
        if matches!(name.as_str(), "each_page" | "each_relevant_page") {
            *method = Symbol::from("each_page");
            *recv = Some(code("paginator", &[], span));
        } else if args.is_empty() && matches!(name.as_str(), "current_page" | "total_pages" | "per_page" | "remote") {
            *e = code(&format!("paginator.{name}"), &[], span);
            return;
        } else if let Some((tag, page)) = name.strip_suffix("_tag").and_then(|tag| TAGS.iter().find(|(own, _)| *own == tag)) {
            let paginator = if page.is_none() { "paginator.gap" } else { "paginator" };
            let url = page.map(|page| format!(", url: paginator.url_of({page})")).unwrap_or_default();
            let shown = if *tag == "page" { ", page: __given_0" } else { "" };
            let extra: String = extra.iter().map(|key| format!(", {key}: {key}")).collect();
            let source = format!("render(partial: \"{folder}/{tag}\", locals: {{ paginator: {paginator}{shown}{url}{extra} }})");
            let mut of_page = args.first().cloned();
            if let Some(page) = &mut of_page {
                write_template(page, folder, extra_none());
            }
            if *tag == "page" && of_page.is_none() {
                return;
            }
            let source = source.replace("url_of(page.number)", "url_of(__given_0.number)");
            let given: Vec<&Expr> = of_page.iter().collect();
            *e = code(&source, &given, span);
            return;
        }
        // A page is shown by its number.
        if matches!(name.as_str(), "link_to" | "link_to_if" | "link_to_unless" | "content_tag" | "raw" | "safe_join") {
            args.iter_mut().filter(|arg| is_page(arg)).for_each(|arg| *arg = code("__given_0.to_s", &[&arg.clone()], span));
        }
    } else if recv.as_ref().is_some_and(|r| matches!(&*r.node, ExprNode::Send { recv: None, method, .. } if method.as_str() == "tag")) {
        args.iter_mut().filter(|arg| is_page(arg)).for_each(|arg| *arg = code("__given_0.to_s", &[&arg.clone()], span));
    }
    e.node
        .for_each_child_mut(&mut |c| write_template(c, folder, extra));
}

/// Kaminari raises on the first page's link for a name with anything else (`page-number`).
fn gem_reads(param_name: &str) -> bool {
    param_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_.[]".contains(c))
}

fn extra_none() -> &'static BTreeSet<String> {
    static NONE: BTreeSet<String> = BTreeSet::new();
    &NONE
}

fn is_page(e: &Expr) -> bool {
    match &*e.node {
        ExprNode::Send {
            recv: None,
            method,
            args,
            ..
        } => args.is_empty() && matches!(method.as_str(), "page" | "current_page"),
        ExprNode::Var { name, .. } => name.as_str() == "page",
        _ => false,
    }
}

fn rendered_block(e: &Expr) -> Option<&Expr> {
    let ExprNode::Send {
        recv,
        method,
        args,
        block,
        ..
    } = &*e.node
    else {
        return None;
    };
    let paginator = |r: &Expr| match &*r.node {
        ExprNode::Send {
            recv: None,
            method,
            args,
            ..
        } => args.is_empty() && method.as_str() == "paginator",
        ExprNode::Var { name, .. } => name.as_str() == "paginator",
        _ => false,
    };
    if method.as_str() == "render"
        && recv.as_ref().is_some_and(paginator)
        && let Some(block) = block
        && let ExprNode::Lambda { body, .. } = &*block.node
    {
        return Some(body);
    }
    recv.as_ref()
        .and_then(rendered_block)
        .or_else(|| args.iter().find_map(rendered_block))
}

impl Config {
    /// Whether the template being read is under one of `folders`, or under no controller's, which any may show.
    fn may_show(&self, folders: &BTreeSet<String>) -> bool {
        let mut above = Some(self.folder.as_str());
        let mut owned = false;
        while let Some(folder) = above {
            if folders.contains(folder) {
                return true;
            }
            owned = owned || self.controllers.contains(folder);
            above = folder.rsplit_once('/').map(|(up, _)| up);
        }
        !owned
    }

    /// None for a setting that is no literal here.
    fn read<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> Option<Config> {
        let mut config = Config {
            window: "4".into(),
            outer_window: "0".into(),
            left: "0".into(),
            right: "0".into(),
            param_name: ":page".into(),
            in_paths: BTreeMap::new(),
            controllers: BTreeSet::new(),
            folder: String::new(),
        };
        let folder = dir.join("config/initializers");
        if !vfs.is_dir(&folder) {
            return Some(config);
        }
        for file in super::app::read_rb_files(vfs, &folder).ok()? {
            let Ok(text) = vfs.read_to_string(&file) else {
                continue;
            };
            for (name, value) in
                super::app::kaminari_settings(text.as_bytes(), &file.display().to_string())
            {
                let number = super::app::integer_literal(&value).map(|n| n.to_string());
                let slot = match name.as_str() {
                    "window" => &mut config.window,
                    "outer_window" => &mut config.outer_window,
                    "left" => &mut config.left,
                    "right" => &mut config.right,
                    "param_name"
                        if value.starts_with([':', '"', '\''])
                            && gem_reads(value.trim_matches([':', '"', '\''])) =>
                    {
                        config.param_name = value;
                        continue;
                    }
                    "params_on_first_page" if value == "false" => continue,
                    "param_name" | "params_on_first_page" => return None,
                    _ => continue,
                };
                *slot = number?;
            }
        }
        Some(config)
    }
}
