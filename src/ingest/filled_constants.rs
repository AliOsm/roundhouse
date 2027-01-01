//! A Hash constant of a source gem that its class or module body fills after it is written: `TABLE = {}`, then
//! `TABLE["a"] = 1`, or a local built up and stored (woothee's `obj = { … }; obj[:vendor] = "…"; DATASET[obj[:label]] =
//! obj`). The Spinel tree runs no statement of a class body, so the table would be empty there: the constant is written
//! with all its entries instead. Only literals and constants are read; anything else leaves the body as it is.

use std::collections::BTreeMap;

use ruby_prism::Node;

use super::prism_api::PrismLocation;
use super::util::{constant_id_str, flatten_statements};

/// `text` with each such constant written whole, or None when there is none. Every line stays where it is.
pub(super) fn written_whole(text: &str) -> Option<String> {
    if !text.contains("] =") && !text.contains("]=") {
        return None;
    }
    let result = ruby_prism::parse(text.as_bytes());
    if result.errors().next().is_some() {
        return None;
    }
    let root = result.node();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    bodies(
        root.as_program_node()?.statements().body().iter().collect(),
        text,
        &mut edits,
    );
    if edits.is_empty() {
        return None;
    }
    edits.sort_by_key(|(from, ..)| std::cmp::Reverse(*from));
    let mut out = text.to_string();
    for (from, to, with) in edits {
        let lines = "\n".repeat(
            text[from..to]
                .matches('\n')
                .count()
                .saturating_sub(with.matches('\n').count()),
        );
        out.replace_range(from..to, &format!("{with}{lines}"));
    }
    Some(out)
}

fn bodies(statements: Vec<Node<'_>>, text: &str, edits: &mut Vec<(usize, usize, String)>) {
    for stmt in statements {
        let body = if let Some(class) = stmt.as_class_node() {
            class.body()
        } else if let Some(module) = stmt.as_module_node() {
            module.body()
        } else {
            continue;
        };
        let inner = body.map(flatten_statements).unwrap_or_default();
        if let Some(found) = Body::default().read(&inner, text) {
            edits.extend(found);
        }
        bodies(inner, text, edits);
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Str(Vec<u8>),
    Sym(Vec<u8>),
    Int(String),
}

#[derive(Clone)]
enum Value {
    /// As the source writes it.
    Written(String),
    /// A Hash of `Body::hashes`, which each name for it shares.
    Hash(usize),
}

struct Entry {
    key: Key,
    written: String,
    value: Value,
}

#[derive(Default)]
struct Body {
    hashes: Vec<Vec<Entry>>,
    locals: BTreeMap<String, Value>,
    /// Each Hash constant, with the span of the literal it is written with.
    constants: BTreeMap<String, (usize, (usize, usize))>,
    filled: Vec<String>,
}

impl Body {
    fn read(mut self, statements: &[Node<'_>], text: &str) -> Option<Vec<(usize, usize, String)>> {
        let fills = |s: &Node<'_>| index_write(s).is_some_and(|(recv, ..)| table(recv).is_some());
        let first = statements.iter().position(fills)?;
        let last = statements.iter().rposition(fills)?;
        let mut consumed = Vec::new();
        for (i, stmt) in statements.iter().enumerate() {
            let span = (stmt.location().start_offset(), stmt.location().end_offset());
            if let Some(write) = stmt.as_constant_write_node() {
                let value = write.value();
                let name = constant_id_str(&write.name()).to_string();
                if self.constants.contains_key(&name) {
                    return None;
                }
                if value.as_hash_node().is_some()
                    && let Some(Value::Hash(at)) = self.value(&value, text)
                {
                    self.constants.insert(
                        name,
                        (
                            at,
                            (
                                value.location().start_offset(),
                                value.location().end_offset(),
                            ),
                        ),
                    );
                } else if self.names_one_of_these(&value) {
                    return None;
                }
            } else if let Some(write) = stmt.as_local_variable_write_node()
                && i <= last
            {
                let value = self.value(&write.value(), text)?;
                self.locals
                    .insert(constant_id_str(&write.name()).to_string(), value);
                consumed.push(span);
            } else if let Some((recv, key, value)) = index_write(stmt)
                && i <= last
            {
                let at = match self.value(&recv, text)? {
                    Value::Hash(at) => at,
                    Value::Written(_) => return None,
                };
                let (key, written) = self.key(&key, text)?;
                let value = self.value(&value, text)?;
                self.hashes[at].retain_mut(|e| {
                    if e.key == key {
                        e.value = value.clone();
                    }
                    true
                });
                if !self.hashes[at].iter().any(|e| e.key == key) {
                    self.hashes[at].push(Entry {
                        key,
                        written,
                        value,
                    });
                }
                if let Some(name) = table(recv)
                    && !self.filled.contains(&name)
                {
                    self.filled.push(name);
                }
                consumed.push(span);
            } else if stmt.as_def_node().is_some() || stmt.as_alias_method_node().is_some() {
                // A method's body runs later, and sees none of the body's locals.
            } else if (first..=last).contains(&i) || self.reads_a_local(stmt) {
                // What it does between two fills is not known here.
                return None;
            }
        }
        let mut shown = vec![0; self.hashes.len()];
        let mut edits = Vec::new();
        for name in &self.filled {
            let (at, (from, to)) = self.constants.get(name)?;
            edits.push((*from, *to, self.render(*at, &mut shown, 0)?));
        }
        // A Hash two entries share, or a constant and an entry, is one object: written twice it would be two.
        if shown.iter().any(|n| *n > 1)
            || self
                .constants
                .iter()
                .any(|(name, (at, _))| !self.filled.contains(name) && shown[*at] > 0)
        {
            return None;
        }
        edits.extend(
            consumed
                .into_iter()
                .map(|(from, to)| (from, to, String::new())),
        );
        Some(edits)
    }

    fn value(&mut self, node: &Node<'_>, text: &str) -> Option<Value> {
        if let Some(read) = node.as_local_variable_read_node() {
            return self
                .locals
                .get(constant_id_str(&read.name()))
                .cloned();
        }
        if let Some(read) = node.as_constant_read_node()
            && let Some((at, _)) = self.constants.get(constant_id_str(&read.name()))
        {
            return Some(Value::Hash(*at));
        }
        if let Some(hash) = node.as_hash_node() {
            let mut entries: Vec<Entry> = Vec::new();
            for element in hash.elements().iter() {
                let pair = element.as_assoc_node()?;
                let (key, written) = self.key(&pair.key(), text)?;
                let value = self.value(&pair.value(), text)?;
                match entries.iter_mut().find(|e| e.key == key) {
                    Some(earlier) => earlier.value = value,
                    None => entries.push(Entry {
                        key,
                        written,
                        value,
                    }),
                }
            }
            self.hashes.push(entries);
            return Some(Value::Hash(self.hashes.len() - 1));
        }
        if let Some((recv, key)) = index_read(node) {
            let Value::Hash(at) = self.value(&recv, text)? else {
                return None;
            };
            let (key, _) = self.key(&key, text)?;
            return self.hashes[at]
                .iter()
                .find(|e| e.key == key)
                .map(|e| e.value.clone());
        }
        plain(node).then(|| Value::Written(source(node, text)))
    }

    /// A key, and how the source writes it.
    fn key(&mut self, node: &Node<'_>, text: &str) -> Option<(Key, String)> {
        if let Some(s) = node.as_string_node() {
            return (!is_heredoc(node))
                .then(|| (Key::Str(s.unescaped().to_vec()), source(node, text)));
        }
        if let Some(s) = node.as_symbol_node() {
            // `label: 1` writes its key `label:`.
            let written = source(node, text);
            let written = written
                .strip_suffix(':')
                .map_or(written.clone(), |bare| format!(":{bare}"));
            return Some((Key::Sym(s.unescaped().to_vec()), written));
        }
        if node.as_integer_node().is_some() {
            let written = source(node, text);
            return written
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| (Key::Int(written.clone()), written));
        }
        match self.value(node, text)? {
            Value::Written(written) => {
                let parsed = ruby_prism::parse(written.as_bytes());
                let root = parsed.node();
                let only = root.as_program_node()?.statements().body().iter().next()?;
                // Not a local or an entry again: those were resolved on the way here.
                let literal = only.as_string_node().is_some()
                    || only.as_symbol_node().is_some()
                    || only.as_integer_node().is_some();
                if literal {
                    self.key(&only, &written)
                } else {
                    None
                }
            }
            Value::Hash(_) => None,
        }
    }

    fn render(&self, at: usize, shown: &mut [usize], depth: usize) -> Option<String> {
        shown[at] += 1;
        if depth > 8 {
            return None;
        }
        let mut entries = Vec::new();
        for e in &self.hashes[at] {
            let value = match &e.value {
                Value::Written(written) => written.clone(),
                Value::Hash(inner) => self.render(*inner, shown, depth + 1)?,
            };
            entries.push(format!("{} => {value}", e.written));
        }
        Some(if entries.is_empty() {
            "{}".to_string()
        } else {
            format!("{{ {} }}", entries.join(", "))
        })
    }

    fn names_one_of_these(&self, node: &Node<'_>) -> bool {
        let text = String::from_utf8_lossy(node.location().as_slice()).into_owned();
        self.constants
            .keys()
            .chain(self.locals.keys())
            .any(|name| has_word(&text, name))
    }

    fn reads_a_local(&self, node: &Node<'_>) -> bool {
        let text = String::from_utf8_lossy(node.location().as_slice()).into_owned();
        self.locals.keys().any(|name| has_word(&text, name))
    }
}

fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word)
        .any(|(at, _)| !text[..at].ends_with(part) && !text[at + word.len()..].starts_with(part))
}

fn source(node: &Node<'_>, text: &str) -> String {
    text[node.location().start_offset()..node.location().end_offset()].to_string()
}

/// `recv[key] = value`.
fn index_write<'pr>(stmt: &Node<'pr>) -> Option<(Node<'pr>, Node<'pr>, Node<'pr>)> {
    let call = stmt
        .as_call_node()
        .filter(|c| constant_id_str(&c.name()) == "[]=" && c.block().is_none())?;
    let args: Vec<Node<'pr>> = call.arguments()?.arguments().iter().collect();
    let [key, value] = <[Node<'pr>; 2]>::try_from(args).ok()?;
    Some((call.receiver()?, key, value))
}

fn index_read<'pr>(node: &Node<'pr>) -> Option<(Node<'pr>, Node<'pr>)> {
    let call = node
        .as_call_node()
        .filter(|c| constant_id_str(&c.name()) == "[]" && c.block().is_none())?;
    let args: Vec<Node<'pr>> = call.arguments()?.arguments().iter().collect();
    let [key] = <[Node<'pr>; 1]>::try_from(args).ok()?;
    Some((call.receiver()?, key))
}

/// The constant `TABLE` and `TABLE["a"]` start at.
fn table(mut node: Node<'_>) -> Option<String> {
    while let Some((recv, _)) = index_read(&node) {
        node = recv;
    }
    Some(constant_id_str(&node.as_constant_read_node()?.name()).to_string())
}

fn is_heredoc(node: &Node<'_>) -> bool {
    node.location().as_slice().starts_with(b"<<")
}

/// A literal that reads the same wherever it stands in the body. Not a constant: one written between the two places
/// would not be there yet.
fn plain(node: &Node<'_>) -> bool {
    if let Some(array) = node.as_array_node() {
        return array.elements().iter().all(|e| plain(&e));
    }
    (node.as_string_node().is_some() && !is_heredoc(node))
        || node.as_symbol_node().is_some()
        || node.as_integer_node().is_some()
        || node.as_float_node().is_some()
        || node.as_true_node().is_some()
        || node.as_false_node().is_some()
        || node.as_nil_node().is_some()
}

#[cfg(test)]
mod tests {
    use super::written_whole;

    #[test]
    fn a_table_filled_through_a_local_is_written_whole() {
        let text = "module Shelf\n  ROWS = {}\n  row = { :name => 'a', kind: :x }\n  row[:size] = 3\n  ROWS[row[:name]] = row\n  row = { name: \"b\" }\n  ROWS[row[:name]] = row\n  ROWS[\"a\"][:size] = 4\n  ROWS.freeze\n\n  def self.get(name) = ROWS[name]\nend\n";
        let out = written_whole(text).expect("folded");
        assert!(out.contains("ROWS = { 'a' => { :name => 'a', :kind => :x, :size => 4 }, \"b\" => { :name => \"b\" } }\n"), "{out}");
        assert!(!out.contains("row"), "{out}");
        assert_eq!(
            out.lines().position(|l| l.contains("def self.get")),
            text.lines().position(|l| l.contains("def self.get"))
        );
    }

    #[test]
    fn a_body_that_does_more_than_fill_is_left_alone() {
        for text in [
            // What `build` does to the table is not known.
            "module Shelf\n  ROWS = {}\n  ROWS[1] = 2\n  build\n  ROWS[2] = 3\nend\n",
            "module Shelf\n  ROWS = {}\n  ROWS[1] = size\nend\n",
            // One object under two keys.
            "module Shelf\n  ROWS = {}\n  row = {}\n  ROWS[1] = row\n  ROWS[2] = row\nend\n",
            "module Shelf\n  ROWS = {}\n  row = { a: 1 }\n  ROWS[1] = row\n  puts row\nend\n",
            "ROWS = {}\nROWS[1] = 2\n",
            "module Shelf\n  OTHER[1] = 2\nend\n",
        ] {
            assert_eq!(written_whole(text), None, "{text}");
        }
    }
}
