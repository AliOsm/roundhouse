//! Two forms a gem's class body runs as it loads, read as the plain Ruby they amount to, in the gems compiled for Spinel alone:
//!
//! - `module_eval { table = …; const_set(:TABLE, table) }` (rqrcode_core builds its Galois tables so that the locals do not
//!   leak): `TABLE = begin table = …; table end`, and `A, B = begin …; [a, b] end` for more than one.
//! - `extend Gem::Deprecate` with its `deprecate :old, :new, 2020, 1`: left out. The method stays; RubyGems' note on stderr,
//!   which names the caller's file and line, is not printed.
//!
//! Every line stays where the source has it.

use std::ops::Range;
use std::path::PathBuf;

use ruby_prism::{Node, Visit};

use super::module_factory::{FactoryVfs, collect_rb};
use super::prism_api::PrismLocation;
use super::util::{constant_id_str, constant_path_of, on_self, symbol_value};
use crate::vfs::Vfs;

pub(super) fn expand<'a, V: Vfs + ?Sized>(inner: &'a V, mounts: &[PathBuf]) -> FactoryVfs<'a, V> {
    let mut out = FactoryVfs { inner, files: Default::default(), hidden: Default::default() };
    let mut sources = Vec::new();
    for mount in mounts {
        collect_rb(inner, mount, &mut sources);
    }
    for (path, bytes) in sources {
        let hooked = super::gem_hooks::spinel_text(&path, &bytes);
        let read = read(hooked.as_deref().unwrap_or(&bytes));
        if let Some(text) = read.or(hooked) {
            out.files.insert(path, text);
        }
    }
    out
}

fn read(source: &[u8]) -> Option<Vec<u8>> {
    let holds = |needle: &[u8]| source.windows(needle.len()).any(|w| w == needle);
    if !holds(b"const_set") && !holds(b"Gem::Deprecate") {
        return None;
    }
    let parsed = ruby_prism::parse(source);
    let mut bodies = Bodies { source, edits: Vec::new() };
    bodies.visit(&parsed.node());
    if bodies.edits.is_empty() {
        return None;
    }
    bodies.edits.sort_by_key(|(at, _)| at.start);
    let mut out = Vec::with_capacity(source.len());
    let mut done = 0;
    for (at, text) in bodies.edits {
        out.extend_from_slice(&source[done..at.start]);
        out.extend_from_slice(text.as_bytes());
        out.extend(source[at.clone()].iter().filter(|b| **b == b'\n'));
        done = at.end;
    }
    out.extend_from_slice(&source[done..]);
    Some(out)
}

fn range(node: &Node<'_>) -> Range<usize> {
    node.location().start_offset()..node.location().end_offset()
}

struct Bodies<'a> {
    source: &'a [u8],
    /// Each part of the source, and what stands there; its line ends are kept after it.
    edits: Vec<(Range<usize>, String)>,
}

impl Bodies<'_> {
    fn body(&mut self, body: Option<Node<'_>>) {
        let Some(statements) = body.as_ref().and_then(|b| b.as_statements_node()) else { return };
        let statements: Vec<Node<'_>> = statements.body().iter().collect();
        for statement in &statements {
            self.constants(statement);
        }
        let deprecates = |s: &Node<'_>| {
            s.as_call_node().is_some_and(|call| {
                constant_id_str(&call.name()) == "extend"
                    && on_self(&call)
                    && call.arguments().is_some_and(|a| {
                        let args: Vec<Node<'_>> = a.arguments().iter().collect();
                        matches!(args.as_slice(), [module] if constant_path_of(module).is_some_and(|path| path.join("::").trim_start_matches("::") == "Gem::Deprecate"))
                    })
            })
        };
        let Some(extend) = statements.iter().position(deprecates) else { return };
        self.edits.push((range(&statements[extend]), String::new()));
        for statement in &statements[extend + 1..] {
            let Some(call) = statement.as_call_node() else { continue };
            if on_self(&call) && constant_id_str(&call.name()) == "deprecate" && call.arguments().is_some_and(|a| a.arguments().iter().count() == 4) {
                self.edits.push((range(statement), String::new()));
            }
        }
    }

    fn constants(&mut self, statement: &Node<'_>) {
        let Some(call) = statement.as_call_node() else { return };
        if !on_self(&call) || !matches!(constant_id_str(&call.name()), "module_eval" | "class_eval") || call.arguments().is_some() {
            return;
        }
        let Some(block) = call.block().and_then(|b| b.as_block_node()).filter(|b| b.parameters().is_none()) else { return };
        let Some(inner) = block.body().and_then(|b| b.as_statements_node()) else { return };
        let inner: Vec<Node<'_>> = inner.body().iter().collect();
        let sets: Vec<Option<(String, String)>> = inner.iter().map(|s| self.const_set(s)).collect();
        let Some(first) = sets.iter().position(Option::is_some) else { return };
        // Only where the constants come last, and nothing before them makes a method or reaches one of the class.
        if first == 0 || sets[first..].iter().any(Option::is_none) || inner[..first].iter().any(|s| !only_computes(s)) {
            return;
        }
        let (names, values): (Vec<String>, Vec<String>) = sets.into_iter().flatten().unzip();
        let value = if let [one] = values.as_slice() { one.clone() } else { format!("[{}]", values.join(", ")) };
        let whole = range(statement);
        self.edits.push((whole.start..range(&inner[0]).start, format!("{} = begin;", names.join(", "))));
        self.edits.push((range(&inner[first]).start..whole.end, format!("{value}; end")));
    }

    /// `const_set(:NAME, local)`, frozen or not, as the name and the value.
    fn const_set(&self, statement: &Node<'_>) -> Option<(String, String)> {
        let call = statement.as_call_node()?;
        if constant_id_str(&call.name()) == "freeze" && call.arguments().is_none() && call.block().is_none() {
            let (name, value) = self.const_set(&call.receiver()?)?;
            return Some((name, format!("{value}.freeze")));
        }
        if !on_self(&call) || constant_id_str(&call.name()) != "const_set" || call.block().is_some() {
            return None;
        }
        let args: Vec<Node<'_>> = call.arguments()?.arguments().iter().collect();
        let [name, value] = args.as_slice() else { return None };
        value.as_local_variable_read_node()?;
        Some((symbol_value(name)?, String::from_utf8_lossy(&self.source[range(value)]).into_owned()))
    }
}

/// Whether a statement defines nothing and calls nothing on the class.
fn only_computes(node: &Node<'_>) -> bool {
    struct Computes(bool);
    impl<'pr> Visit<'pr> for Computes {
        fn visit_def_node(&mut self, _: &ruby_prism::DefNode<'pr>) {
            self.0 = false;
        }
        fn visit_self_node(&mut self, _: &ruby_prism::SelfNode<'pr>) {
            self.0 = false;
        }
        fn visit_return_node(&mut self, _: &ruby_prism::ReturnNode<'pr>) {
            self.0 = false;
        }
        fn visit_call_node(&mut self, node: &ruby_prism::CallNode<'pr>) {
            self.0 &= node.receiver().is_some();
            ruby_prism::visit_call_node(self, node);
        }
    }
    // Not a `next` of the block itself, which would end it before its constants.
    if node.as_next_node().is_some() {
        return false;
    }
    let mut computes = Computes(true);
    computes.visit(node);
    computes.0
}

impl<'pr> Visit<'pr> for Bodies<'_> {
    fn visit_class_node(&mut self, node: &ruby_prism::ClassNode<'pr>) {
        self.body(node.body());
        ruby_prism::visit_class_node(self, node);
    }
    fn visit_module_node(&mut self, node: &ruby_prism::ModuleNode<'pr>) {
        self.body(node.body());
        ruby_prism::visit_module_node(self, node);
    }
}

#[cfg(test)]
mod tests {
    fn read(source: &str) -> Option<String> {
        super::read(source.as_bytes()).map(|out| String::from_utf8(out).unwrap())
    }

    #[test]
    fn constants_a_block_sets_last_are_assigned_from_it() {
        assert_eq!(
            read("class M\n  module_eval {\n    a = [1]\n    b = a.map { |n| n + 1 }\n\n    const_set(:A, a).freeze\n    const_set(:B, b)\n  }\n  def go = A\nend\n").unwrap(),
            "class M\n  A, B = begin;\na = [1]\n    b = a.map { |n| n + 1 }\n\n    [a.freeze, b]; end\n\n\n  def go = A\nend\n"
        );
        assert_eq!(read("module M\n  class_eval do\n    a = 1\n    const_set(:A, a)\n  end\nend\n").unwrap(), "module M\n  A = begin;\na = 1\n    a; end\n\nend\n");
    }

    #[test]
    fn a_block_that_does_more_is_left() {
        for block in [
            "a = 1\n    const_set(:A, a)\n    a += 1",
            "def go = 1\n    const_set(:A, a)",
            "a = name\n    const_set(:A, a)",
            "a = self\n    const_set(:A, a)",
            "a = 1\n    const_set(a, a)",
            "a = 1\n    next if a\n    const_set(:A, a)",
            "const_set(:A, 1)",
        ] {
            assert_eq!(read(&format!("class M\n  module_eval do\n    {block}\n  end\nend\n")), None, "{block}");
        }
        assert_eq!(read("class M\n  Other.module_eval do\n    a = 1\n    const_set(:A, a)\n  end\nend\n"), None);
    }

    #[test]
    fn rubygems_deprecations_leave_the_methods() {
        assert_eq!(
            read("class Q\n  def dark? = 1\n  extend Gem::Deprecate\n\n  deprecate :dark?, :checked?, 2020, 1\n  def checked? = 1\nend\n").unwrap(),
            "class Q\n  def dark? = 1\n  \n\n  \n  def checked? = 1\nend\n"
        );
        assert_eq!(read("class Q\n  # Gem::Deprecate\n  deprecate :a, :b, 2020, 1\nend\n"), None);
    }
}
