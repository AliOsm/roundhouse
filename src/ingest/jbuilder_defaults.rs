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
    /// What the argument alone does not hold: a local of the file's own, and a builder, which would be given the settings it is part of.
    #[derive(Default)]
    struct Outside { blocks: u32, found: bool }
    impl<'pr> Visit<'pr> for Outside {
        fn visit_local_variable_read_node(&mut self, node: &ruby_prism::LocalVariableReadNode<'pr>) {
            self.found |= node.depth() >= self.blocks;
        }
        fn visit_constant_read_node(&mut self, node: &ruby_prism::ConstantReadNode<'pr>) {
            self.found |= constant_id_str(&node.name()) == "Jbuilder";
        }
        fn visit_constant_path_node(&mut self, node: &ruby_prism::ConstantPathNode<'pr>) {
            self.found |= constant_path_of(&node.as_node()).is_some_and(|path| path == ["Jbuilder"]);
        }
        fn visit_lambda_node(&mut self, node: &ruby_prism::LambdaNode<'pr>) {
            self.blocks += 1;
            ruby_prism::visit_lambda_node(self, node);
            self.blocks -= 1;
        }
        fn visit_block_node(&mut self, node: &ruby_prism::BlockNode<'pr>) {
            self.blocks += 1;
            ruby_prism::visit_block_node(self, node);
            self.blocks -= 1;
        }
    }
    let initializers = dir.join("config/initializers");
    let mut out = Vec::new();
    // As boot runs them. jbuilder's README writes its settings in `environment.rb`.
    let mut files = vec![dir.join("config/application.rb")];
    let environments = dir.join("config/environments");
    for folder in [&environments, &initializers] {
        if vfs.is_dir(folder) {
            files.extend(super::app::read_rb_files(vfs, folder)?);
        }
    }
    files.push(dir.join("config/environment.rb"));
    for file in files.into_iter().filter(|file| vfs.exists(file)) {
        let source = vfs.read_to_string(&file)?;
        if !source.contains("Jbuilder") {
            continue;
        }
        let parsed = super::prism::parse_silent(source.as_bytes());
        let mut named = Count(0);
        named.visit(&parsed.node());
        let mut read = 0;
        let top: Vec<Node<'_>> = parsed.node().as_program_node().map(|p| p.statements().body().iter().collect()).unwrap_or_default();
        // One environment's own setting is not every environment's.
        let every = !file.starts_with(&environments);
        for call in top.iter().filter(|_| every).filter_map(|n| n.as_call_node()) {
            let Some(name) = own_name(&call) else { continue };
            let mut outside = Outside::default();
            if let Some(arguments) = call.arguments() {
                outside.visit_arguments_node(&arguments);
            }
            if outside.found {
                continue;
            }
            let arguments = call.arguments().map(|a| &source[a.location().start_offset()..a.location().end_offset()]).unwrap_or("");
            let statement = format!("json.{name}({arguments})");
            out.push(ingest_ruby_program(&statement, "<jbuilder settings>")?);
            read += 1;
        }
        if named.0 > read {
            super::survey::continue_or_fail(IngestError::Unsupported {
                file: file.display().to_string(),
                message: "a setting of `Jbuilder` that is not a statement of its own, read the same in every environment".to_string(),
            })?;
        }
    }
    Ok(out)
}
