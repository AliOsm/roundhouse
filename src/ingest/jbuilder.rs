//! Jbuilder template ingestion — the source is plain Ruby (no template
//! wrapper to compile), so we feed it straight through the generic
//! expression ingester. The resulting `View` body is the raw Jbuilder
//! DSL call sequence; `jbuilder_to_library` walks it into a
//! string-accumulator method body.

use std::path::Path;

use crate::Symbol;
use crate::dialect::View;
use crate::expr::{Expr, ExprNode, LValue};
use crate::span::Span;
use crate::ty::Row;

use super::IngestResult;
use super::expr::ingest_ruby_program;

/// Ingest a single `.jbuilder` template. The path-extension shape
/// `articles/_article.json.jbuilder` yields name=`articles/_article`,
/// format=`json`. Mirrors `ingest_view` for ERB; the discriminator
/// downstream is `format == "json"`.
pub fn ingest_jbuilder(source: &str, rel_path: &Path, file: &str) -> IngestResult<View> {
    let path_str = rel_path.to_string_lossy();
    let no_jbuilder = path_str.strip_suffix(".jbuilder").unwrap_or(&path_str);
    let (name, format) = match no_jbuilder.rsplit_once('.') {
        Some((stem, fmt)) => (stem.to_string(), fmt.to_string()),
        None => (no_jbuilder.to_string(), "json".to_string()),
    };

    let mut body = ingest_ruby_program(source, file)?;
    // Not left synthetic, as a leading `return if …` makes it: the template's diagnostics are found by this span's file.
    if body.span.is_synthetic() {
        body.span = Span { file: super::sources::register(file, source), start: 0, end: source.len() as u32 };
    }

    name_the_builder(&mut body);
    super::jbuilder_names::spell_out(&mut body);

    Ok(View {
        name: Symbol::from(name),
        format: Symbol::from(format),
        locals: Row::closed(),
        body,
        strict_locals: None,
        strict_kwrest: None,
        header_strict_locals: Vec::new(),
        analysis_only: false,
        broadcast_locals: Vec::new(),
        any_record: false,
        jbuilder: true,
        synthetic_view_call: false,
    })
}

/// `json.data do |inner| inner.x 1 end` as `json.data do json.x 1 end`: the block of a key, of `child!` and of a lone
/// `set!` is handed the builder itself. Not of one with a value, whose block takes the element.
fn name_the_builder(e: &mut Expr) {
    if let ExprNode::Send { recv: Some(recv), method, args, block: Some(block), .. } = &mut *e.node
        && crate::lower::jbuilder_to_library::is_json_receiver(recv)
        && match method.as_str() {
            "set!" => args.len() == 1,
            "child!" => args.is_empty(),
            "call" | "[]" => false,
            key => args.is_empty() && !key.ends_with('!'),
        }
        && let ExprNode::Lambda { params, rest_param: None, extra_params, block_param: None, body, .. } = &mut *block.node
        && extra_params.is_empty()
        && let [name] = params.as_slice()
        && !assigns(body, name)
    {
        let name = name.clone();
        read_as(body, &name, recv);
        params.clear();
    }
    // The block's own calls name the builder by now.
    e.node.for_each_child_mut(&mut name_the_builder);
}

fn assigns(e: &Expr, local: &Symbol) -> bool {
    let is = |target: &LValue| matches!(target, LValue::Var { name, .. } if name == local);
    let mut found = match &*e.node {
        ExprNode::Assign { target, .. } | ExprNode::OpAssign { target, .. } => is(target),
        ExprNode::MultiAssign { targets, .. } => targets.iter().any(is),
        ExprNode::BeginRescue { rescues, .. } => rescues.iter().any(|r| r.binding.as_ref() == Some(local)),
        // What a pattern binds is not looked at: any may be this name.
        ExprNode::CaseMatch { .. } | ExprNode::MatchRequired { .. } | ExprNode::MatchPredicate { .. } => true,
        _ => false,
    };
    e.node.for_each_child(&mut |c| found = found || assigns(c, local));
    found
}

fn read_as(e: &mut Expr, local: &Symbol, builder: &Expr) {
    if matches!(&*e.node, ExprNode::Var { name, .. } if name == local) {
        *e.node = (*builder.node).clone();
        return;
    }
    let mut taken = false;
    crate::expr::lambda_names(e, |name| taken |= name == local);
    if !taken {
        e.node.for_each_child_mut(&mut |c| read_as(c, local, builder));
    }
}
