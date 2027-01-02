//! A call on an object of a gem that Spinel runs a port of, where the port has no such method.
//!
//! The analyzer leaves a method it does not know on a gem's class unchecked: the real gem may answer it, and does on the
//! Ruby family. The port does not, so there it would be a NoMethodError once the program runs.

use std::sync::LazyLock;

use crate::App;
use crate::det::{HashMap, HashSet};
use crate::diagnostic::Diagnostic;
use crate::expr::{Expr, ExprNode};
use crate::ty::Ty;

/// (root constant, gem, the port).
const PORTS: [(&str, &str, &str); 3] = [
    ("Redis", "redis", concat!(include_str!("../../runtime/gems/redis/redis.rb"), include_str!("../../runtime/gems/redis/namespace.rb"))),
    ("ConnectionPool", "connection_pool", include_str!("../../runtime/gems/connection_pool/connection_pool.rb")),
    ("Zip", "rubyzip", include_str!("../../runtime/spinel/rubyzip.rb")),
];

/// What any object answers, as an app calls it.
const OBJECT: &[&str] = &[
    "!", "!=", "==", "===", "!~", "blank?", "class", "clone", "display", "dup", "enum_for", "eql?", "equal?", "extend", "freeze", "frozen?",
    "hash", "in?", "inspect", "instance_of?", "instance_variable_get", "instance_variable_set", "is_a?", "itself", "kind_of?", "method",
    "methods", "name", "new", "nil?", "object_id", "presence", "present?", "public_send", "raise", "respond_to?", "send", "tap", "then",
    "to_enum", "to_s", "try", "try!", "yield_self", "__send__", "ancestors", "superclass", "instance_methods", "instance_method", "exception",
    "message", "full_message", "backtrace", "set_backtrace", "cause", "with_options",
];

#[derive(Default)]
struct Class {
    methods: HashSet<String>,
    /// Of the class itself.
    own: HashSet<String>,
    from: Vec<String>,
}

/// The port's classes by their last name. Read by its indentation, which is this repository's own.
fn classes(source: &str) -> HashMap<String, Class> {
    let mut out: HashMap<String, Class> = HashMap::default();
    let mut open: Vec<(usize, String)> = Vec::new();
    let last = |name: &str| name.rsplit("::").next().unwrap_or(name).to_string();
    for line in source.lines() {
        let text = line.trim_start();
        let indent = line.len() - text.len();
        if let Some(rest) = text.strip_prefix("class ").or_else(|| text.strip_prefix("module ")).filter(|r| !r.starts_with("<<")) {
            let (name, parent) = rest.split_once(" < ").map_or((rest, None), |(n, p)| (n, Some(p)));
            let name = last(name.split([';', ' ']).next().unwrap_or(name));
            let class = out.entry(name.clone()).or_default();
            class.from.extend(parent.map(|p| last(p.split([';', ' ']).next().unwrap_or(p))));
            if !text.ends_with("end") {
                open.push((indent, name));
            }
            continue;
        }
        if text == "end" && open.last().is_some_and(|(at, _)| *at == indent) {
            open.pop();
            continue;
        }
        let Some((_, name)) = open.last() else { continue };
        let class = out.get_mut(name).expect("opened above");
        if let Some(rest) = text.strip_prefix("def ") {
            let (names, rest) = match rest.strip_prefix("self.") {
                Some(rest) => (&mut class.own, rest),
                None => (&mut class.methods, rest),
            };
            names.insert(rest.split(['(', ' ', ';']).next().unwrap_or(rest).to_string());
        } else if let Some(rest) = text.strip_prefix("include ") {
            class.from.push(last(rest.trim()));
        } else if let Some(rest) = text.strip_prefix("alias_method ").or_else(|| text.strip_prefix("alias ")) {
            class.methods.insert(rest.trim_start_matches(':').split([',', ' ']).next().unwrap_or(rest).to_string());
        } else if let Some((kind, names)) = text.split_once(' ').filter(|(kind, _)| matches!(*kind, "attr_reader" | "attr_writer" | "attr_accessor")) {
            for name in names.split(',').map(|n| n.trim().trim_start_matches(':')) {
                if kind != "attr_writer" {
                    class.methods.insert(name.to_string());
                }
                if kind != "attr_reader" {
                    class.methods.insert(format!("{name}="));
                }
            }
        }
    }
    out
}

static CLASSES: LazyLock<Vec<HashMap<String, Class>>> = LazyLock::new(|| PORTS.iter().map(|(_, _, source)| classes(source)).collect());

/// `None` where the port is not what answers: another class, or one the port does not define.
fn answers(port: usize, class: &str, on_class: bool, method: &str) -> Option<bool> {
    let classes = &CLASSES[port];
    let mut open = vec![class.rsplit("::").next().unwrap_or(class)];
    classes.get(open[0])?;
    let mut seen = HashSet::default();
    while let Some(name) = open.pop() {
        if name == "Enumerable" && crate::analyze::ENUMERABLE_METHODS.contains(&method) {
            return Some(true);
        }
        if name == "Comparable" && ["<", "<=", ">", ">=", "between?", "clamp"].contains(&method) {
            return Some(true);
        }
        if !seen.insert(name) {
            continue;
        }
        if let Some(class) = classes.get(name) {
            if (if on_class { &class.own } else { &class.methods }).contains(method) {
                return Some(true);
            }
            open.extend(class.from.iter().map(String::as_str));
        }
    }
    Some(OBJECT.contains(&method))
}

fn class_of(recv: &Expr) -> Option<String> {
    fn named(ty: &Ty) -> Option<String> {
        match ty {
            Ty::Class { id, .. } => Some(id.0.as_str().to_string()),
            Ty::Union { variants } => {
                let mut classes = variants.iter().filter(|v| !matches!(v, Ty::Nil));
                let only = classes.next()?;
                classes.next().is_none().then(|| named(only)).flatten()
            }
            _ => None,
        }
    }
    if let ExprNode::Const { path } = &*recv.node {
        return Some(path.iter().map(|p| p.as_str()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("::"));
    }
    recv.ty.as_ref().and_then(named)
}

pub fn unported_calls(app: &App) -> Vec<Diagnostic> {
    let ported: Vec<usize> = (0..PORTS.len()).filter(|i| !app.defines_root(PORTS[*i].0)).collect();
    fn walk(e: &Expr, ported: &[usize], out: &mut Vec<Diagnostic>) {
        if let ExprNode::Send { recv: Some(recv), method, .. } = &*e.node
            && let Some(class) = class_of(recv)
            && let Some(port) = ported.iter().find(|i| class == PORTS[**i].0 || class.strip_prefix(PORTS[**i].0).is_some_and(|r| r.starts_with("::")))
            && answers(*port, &class, matches!(&*recv.node, ExprNode::Const { .. }), method.as_str()) == Some(false)
        {
            out.push(Diagnostic::unsupported(
                e.span,
                Some(crate::ident::Symbol::from("spinel")),
                PORTS[*port].1,
                format!("`{class}` has no `{method}` in the port of the gem that Spinel runs; Ruby and JRuby run the gem itself"),
            ));
        }
        e.node.for_each_child(&mut |c| walk(c, ported, out));
    }
    let mut out = Vec::new();
    super::for_each_emit_body_ref(app, &mut |body| walk(body, &ported, &mut out));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_analyzer_types_is_what_the_port_defines() {
        let signatures = crate::rbs::parse_app_signatures(include_str!("../analyze/registry/redis.rbs")).expect("redis.rbs");
        // Not the object a subscribe's block is given: that is the driver's, no class of the port.
        for (class, methods) in signatures.into_iter().filter(|(c, _)| c.0.as_str() != "Redis::Subscription") {
            for method in methods.keys().filter(|m| m.as_str() != "initialize") {
                assert_eq!(answers(0, class.0.as_str(), false, method.as_str()), Some(true), "{class:?}#{method}");
            }
        }
        for (port, class, signatures) in [
            (0, "Redis::Namespace", include_str!("../analyze/registry/redis.rbs")),
            (0, "Redis::Namespace", include_str!("../analyze/registry/redis_namespace.rbs")),
            (1, "ConnectionPool", include_str!("../analyze/registry/connection_pool.rbs")),
        ] {
            for (_, methods) in crate::rbs::parse_app_signatures(signatures).expect("signatures").into_iter().filter(|(c, _)| ["Redis", class].contains(&c.0.as_str())) {
                for method in methods.keys().filter(|m| !["initialize", "dup"].contains(&m.as_str())) {
                    assert_eq!(answers(port, class, false, method.as_str()), Some(true), "{class}#{method}");
                }
            }
        }
        assert_eq!(answers(1, "ConnectionPool", true, "wrap"), Some(false));
        assert_eq!(answers(0, "Redis", false, "xadd"), Some(false));
        assert_eq!(answers(0, "Redis::PipelinedConnection", false, "incr"), Some(true));
        assert_eq!(answers(2, "Zip::File", false, "map"), Some(true));
        assert_eq!(answers(2, "Zip::File", false, "get_output_stream"), Some(true));
        assert_eq!(answers(0, "Redis", true, "incr"), Some(false));
        assert_eq!(answers(2, "Zip::File", true, "open"), Some(true));
        assert_eq!(answers(2, "Zip::Entry", false, "between?"), Some(true));
        assert_eq!(answers(2, "Zip::File", false, "nope"), Some(false));
    }
}
