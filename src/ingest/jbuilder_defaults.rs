//! jbuilder's settings for every template (`Jbuilder.key_format camelize: :lower`, `Jbuilder.ignore_nil`,
//! `Jbuilder.deep_format_keys true`), which an initializer makes: kept as the statements a template would write them with.

use std::path::Path;

use ruby_prism::{Node, Visit};

use super::expr::ingest_ruby_program;
use super::util::{constant_id_str, constant_path_of};
use super::prism_api::PrismLocation;
use super::{IngestError, IngestResult};
use crate::expr::Expr;
use crate::vfs::Vfs;

/// The template's own name of a setting of the class.
fn own_name(call: &ruby_prism::CallNode<'_>) -> Option<&'static str> {
    let owner = constant_path_of(&call.receiver()?)?;
    if owner != ["Jbuilder"] {
        return None;
    }
    match constant_id_str(&call.name()) {
        "key_format" => Some("key_format!"),
        "ignore_nil" => Some("ignore_nil!"),
        "deep_format_keys" => Some("deep_format_keys!"),
        _ => None,
    }
}

/// Whether `text` is one of these settings, for the ledger of what boot reads.
pub(super) fn reads(text: &str) -> bool {
    ["Jbuilder.key_format", "Jbuilder.ignore_nil", "Jbuilder.deep_format_keys"].iter().any(|s| text.trim_start().trim_start_matches("::").starts_with(s))
}

pub(super) fn read<V: Vfs + ?Sized>(vfs: &V, dir: &Path) -> IngestResult<Vec<Expr>> {
    struct Count(usize);
    impl<'pr> Visit<'pr> for Count {
        fn visit_call_node(&mut self, call: &ruby_prism::CallNode<'pr>) {
            self.0 += usize::from(own_name(call).is_some());
            ruby_prism::visit_call_node(self, call);
        }
    }
    struct Locals(bool);
    impl<'pr> Visit<'pr> for Locals {
        fn visit_local_variable_read_node(&mut self, _node: &ruby_prism::LocalVariableReadNode<'pr>) {
            self.0 = true;
        }
        // A lambda's own parameter is its own.
        fn visit_lambda_node(&mut self, _node: &ruby_prism::LambdaNode<'pr>) {}
    }
    let initializers = dir.join("config/initializers");
    let mut out = Vec::new();
    if !vfs.is_dir(&initializers) {
        return Ok(out);
    }
    for file in super::app::read_rb_files(vfs, &initializers)? {
        let source = vfs.read_to_string(&file)?;
        if !source.contains("Jbuilder.") {
            continue;
        }
        let parsed = super::prism::parse_silent(source.as_bytes());
        let mut named = Count(0);
        named.visit(&parsed.node());
        let mut read = 0;
        let top: Vec<Node<'_>> = parsed.node().as_program_node().map(|p| p.statements().body().iter().collect()).unwrap_or_default();
        for call in top.iter().filter_map(|n| n.as_call_node()) {
            let Some(name) = own_name(&call) else { continue };
            // Not an argument the initializer works out in a local, which the template would read as a method of its own.
            let mut locals = Locals(false);
            locals.visit_call_node(&call);
            if locals.0 {
                continue;
            }
            let arguments = call.arguments().map(|a| &source[a.location().start_offset()..a.location().end_offset()]).unwrap_or("");
            // A formatter that makes builders would be put into the builders it makes.
            if arguments.contains("Jbuilder") {
                continue;
            }
            let statement = format!("json.{name}({arguments})");
            out.push(ingest_ruby_program(&statement, "<jbuilder settings>")?);
            read += 1;
        }
        if named.0 > read {
            super::survey::continue_or_fail(IngestError::Unsupported {
                file: file.display().to_string(),
                message: "a setting of `Jbuilder` that is not a statement of its own in the initializer".to_string(),
            })?;
        }
    }
    Ok(out)
}
