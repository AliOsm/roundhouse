//! `delegate_missing_to :@object` in a class: the two methods Rails writes for it
//! (active_support/delegation.rb, `generate_method_missing`). A `Data.define` block's is read in `data_factory`.

use crate::app::App;
use crate::build_target::BuildTarget;
use crate::dialect::{LibraryClass, MethodDef, MethodReceiver};
use crate::expr::{Expr, ExprNode, Literal};

/// Active Support's `Delegation::RESERVED_METHOD_NAMES`, and `__target`.
const RESERVED: &[&str] = &[
    "__ENCODING__", "__LINE__", "__FILE__", "alias", "and", "BEGIN", "begin", "break", "case", "class", "def", "defined?", "do", "else", "elsif", "END", "end",
    "ensure", "false", "for", "if", "in", "module", "next", "nil", "not", "or", "redo", "rescue", "retry", "return", "self", "super", "then", "true", "undef",
    "unless", "until", "when", "while", "yield", "_", "arg", "args", "block", "__target",
];

pub(super) fn expand(app: &mut App) {
    for lc in app.library_classes.iter_mut().filter(|lc| !lc.is_module) {
        let declared: Vec<&Expr> = lc.calls().filter(|call| is_declaration(call)).collect();
        // Two of them, or a `method_missing` of the class's own, depend on which was written last.
        let [call] = declared[..] else { continue };
        if defines_missing(lc) {
            continue;
        }
        let Some((target, allow_nil)) = read(call) else { continue };
        let span = call.span;
        let nil_target = if allow_nil {
            "nil".to_string()
        } else {
            // Rails qualifies, and so names with `self.`, only what its generated method would read as its own.
            let shown = target.strip_prefix("self.").filter(|name| !RESERVED.contains(name)).unwrap_or(&target);
            format!("::Kernel.raise ::ActiveSupport::DelegationError, \"#{{method}} delegated to {shown}, but {shown} is nil\"")
        };
        // Not `(method, ...)`: keywords are named apart, so that an empty set of them is not an argument.
        let source = format!(
            "class Holder\n  def respond_to_missing?(name, include_private = false)\n    return super if name == :marshal_dump || name == :_dump\n    {target}.respond_to?(name) || super\n  end\n\n  \
             def method_missing(method, *args, **options, &block)\n    __target = {target}\n    if __target.nil? && !nil.respond_to?(method)\n      {nil_target}\n    \
             elsif __target.respond_to?(method)\n      __target.public_send(method, *args, **options, &block)\n    else\n      super\n    end\n  end\nend\n"
        );
        let Ok(written) = super::library_class::ingest_library_classes(source.as_bytes(), "<delegate_missing_to>") else { continue };
        lc.add_methods(written.into_iter().flat_map(|c| c.into_methods()).map(|mut method| {
            method.name_span = crate::span::Span { file: span.file, start: span.start, end: span.start };
            method
        }));
    }
}

/// Ruby and JRuby run the two methods. Any other target drops them again, and reports the declaration it does not carry.
pub(crate) fn settle(app: &mut App, target: BuildTarget) {
    let runs = matches!(target, BuildTarget::Ruby | BuildTarget::Jruby);
    for lc in app.library_classes.iter_mut().filter(|lc| lc.calls().any(is_declaration)) {
        let Some(at) = lc.calls().find(|call| is_declaration(call)).map(|call| call.span) else { continue };
        // By its place: a plain `delegate :method_missing` has no name of its own in the source either.
        let written_here = |m: &MethodDef| {
            m.receiver == MethodReceiver::Instance
                && matches!(m.name.as_str(), "method_missing" | "respond_to_missing?")
                && (m.name_span.file, m.name_span.start, m.name_span.end) == (at.file, at.start, at.start)
        };
        if !lc.methods().any(written_here) {
            continue;
        }
        if runs {
            lc.retain_calls(|call| !is_declaration(call));
        } else {
            // Not left to Spinel, where `public_send` on whatever is held took its analysis from minutes to over 25.
            lc.retain_methods(|m| !written_here(m));
        }
    }
}

fn is_declaration(call: &Expr) -> bool {
    matches!(&*call.node, ExprNode::Send { recv: None, method, block: None, .. } if method.as_str() == "delegate_missing_to")
}

fn defines_missing(lc: &LibraryClass) -> bool {
    lc.methods().any(|m| m.receiver == MethodReceiver::Instance && matches!(m.name.as_str(), "method_missing" | "respond_to_missing?"))
}

/// What it delegates to, as Ruby text, and whether a nil there answers nil.
fn read(call: &Expr) -> Option<(String, bool)> {
    let ExprNode::Send { args, .. } = &*call.node else { return None };
    let (target, options) = args.split_first()?;
    let allow_nil = match options {
        [] => false,
        [options] => {
            let ExprNode::Hash { entries, .. } = &*options.node else { return None };
            let [(key, value)] = entries.as_slice() else { return None };
            match (&*key.node, &*value.node) {
                (ExprNode::Lit { value: Literal::Sym { value: key } }, ExprNode::Lit { value: Literal::Bool { value } }) if key.as_str() == "allow_nil" => *value,
                _ => return None,
            }
        }
        _ => return None,
    };
    let name = match &*target.node {
        ExprNode::Lit { value: Literal::Sym { value } } => value.as_str(),
        ExprNode::Lit { value: Literal::Str { value } } => value.as_str(),
        _ => return None,
    };
    let word = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if word(name) {
        // Not bare: the method's own `args` or `block` would hide one of that name, and a constant is no message to self.
        let constant = name.starts_with(|c: char| c.is_ascii_uppercase());
        return Some((if constant { name.to_string() } else { format!("self.{name}") }, allow_nil));
    }
    word(name.trim_start_matches('@')).then(|| (name.to_string(), allow_nil)).filter(|_| name.starts_with('@') && !name.starts_with("@@@"))
}
