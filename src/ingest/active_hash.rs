//! active_hash 4.1's classes, whose rows are written in the class or in a YAML or JSON file, as the plain Ruby classes they
//! stand for: a method for each field, the rows, and a `Relation` of their own to search them ([`model_files`]).
//!
//! # Boundary
//!
//! * The rows are known as the app is read: `self.data =` of an array of hashes with literal keys, a `map` of a written
//!   range or list into them, `add`/`create` in the class's body, or a file without ERB. A class that writes them otherwise, or that is given a field no name can be, is
//!   left as it stands, so what it is asked stays reported.
//! * `find` takes one id. `find_by_a_and_b` is there where the app calls it.
//! * Not generated: `insert`, `create`, `delete_all` and `reload` at run time.
//! * An Active Record's `has_many … through:` one of these classes.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use ruby_prism::{ClassNode, Node, Visit};

use super::prism_api::PrismLocation;
use super::util::{constant_path_of, integer_value, symbol_or_string_value, symbol_value};
use super::{IngestError, IngestResult};

const GEM: &str = "active_hash";
const BASE: &str = include_str!("active_hash/base.rb");
// Its `where` has no chain of its own as the gem's has, a second type every `where(…)` would answer: `not` is the relation's.
const ROWS: &str = include_str!("active_hash/rows.rb");
const PARENTS: [(&str, Source); 3] = [
    ("ActiveHash::Base", Source::Class),
    ("ActiveYaml::Base", Source::File("yml")),
    ("ActiveJSON::Base", Source::File("json")),
];

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Class,
    File(&'static str),
}

/// A class as its file has it.
struct Class {
    file: usize,
    name: String,
    /// As written, and where, whose nesting its name is looked up in.
    parent: Option<String>,
    scope: Vec<String>,
    decl: Decl,
    /// Before its `end`.
    end: usize,
}

#[derive(Default, Clone)]
struct Decl {
    /// The gem's own calls, which the generated methods replace.
    cuts: Vec<Range<usize>>,
    fields: Vec<(String, Option<String>)>,
    rows: Option<Vec<Vec<(String, String)>>>,
    /// How many of the rows `data=` gave, which `data` answers: `add` gives it none.
    assigned: usize,
    /// How often the gem declares the rows' keys as fields: as it takes them, and as `enum_accessor` takes them again.
    taken: usize,
    scopes: Vec<(String, String, String)>,
    associations: Vec<Association>,
    predicates: Vec<(String, String, String)>,
    accessors: Vec<String>,
    root: Option<String>,
    filename: Option<String>,
    defined: Vec<String>,
    /// Its own methods that take nothing, which `pluck` may name.
    answers: Vec<String>,
    records: Vec<Association>,
    /// Where the class takes the gem's Active Record macros, and what else it takes there.
    extended: Option<(Range<usize>, String)>,
    /// The other modules named in the calls that are cut.
    mixed: String,
    /// `private` and the like on a line of its own, with where it is.
    visibility: Vec<(usize, String)>,
    /// The line of a call of the gem's that can't be read.
    refused: Option<usize>,
}

#[derive(Clone)]
struct Association {
    macro_name: String,
    name: String,
    options: BTreeMap<String, String>,
    shortcuts: Vec<String>,
    at: Range<usize>,
}

/// The files of the app that hold one of these classes, or a record that belongs to one, rewritten.
pub(super) fn model_files<V: crate::vfs::Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    lock: Option<&crate::gems::Lockfile>,
) -> IngestResult<Vec<(PathBuf, Vec<u8>)>> {
    if !lock.is_some_and(|lock| lock.has(GEM)) {
        return Ok(Vec::new());
    }
    // Not yet installed here, and a class's file is named by them.
    crate::naming::install_app_inflections(super::app::ingest_inflections(vfs, dir));
    let mut files = Vec::new();
    for root in ["app", "lib"] {
        super::module_factory::collect_rb(vfs, &dir.join(root), &mut files);
    }
    files.sort();
    let files: Vec<(PathBuf, String)> = files
        .into_iter()
        .filter_map(|(path, bytes)| Some((path, String::from_utf8(bytes).ok()?)))
        .collect();
    let mut classes = Vec::new();
    for (file, (_, text)) in files.iter().enumerate() {
        let mut found = Classes {
            text,
            file,
            scope: Vec::new(),
            out: &mut classes,
        };
        found.visit(&ruby_prism::parse(text.as_bytes()).node());
    }
    let by_name: BTreeMap<&str, usize> = classes
        .iter()
        .enumerate()
        .map(|(i, c)| (c.name.as_str(), i))
        .collect();
    // Each class's rows' source, by the chain of its parents.
    let kinds: Vec<Option<(Source, Vec<usize>)>> = (0..classes.len())
        .map(|i| kind(i, &classes, &by_name))
        .collect();
    if kinds.iter().all(Option::is_none) {
        return Ok(Vec::new());
    }
    let parents: Vec<usize> = kinds
        .iter()
        .flatten()
        .flat_map(|(_, chain)| chain.iter().copied())
        .collect();
    // Its tests may call a finder the app does not.
    let mut callers = Vec::new();
    for root in ["test", "spec"] {
        super::module_factory::collect_rb(vfs, &dir.join(root), &mut callers);
    }
    let callers: Vec<_> = callers
        .iter()
        .map(|(_, bytes)| String::from_utf8_lossy(bytes))
        .collect();
    let finders = combined(
        files
            .iter()
            .map(|(_, text)| text.as_str().into())
            .chain(callers.iter().cloned()),
    );
    // Generated only where the app names them.
    let asks = |of: &str| {
        files
            .iter()
            .map(|(_, text)| text.as_str())
            .chain(callers.iter().map(|text| &**text))
            .any(|text| text.contains(of))
    };
    let attributes = asks("attributes");
    let mut edits: Vec<Vec<(Range<usize>, String)>> = vec![Vec::new(); files.len()];
    let mut held: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, class) in classes.iter().enumerate() {
        let Some((source, chain)) = &kinds[i] else {
            continue;
        };
        let is_parent = parents.contains(&i);
        let refused = std::iter::once(&i)
            .chain(chain)
            .find_map(|c| classes[*c].decl.refused);
        let text = match refused {
            Some(line) => Err(format!(
                "line {line} is a call of the gem's that is not read here"
            )),
            // A parent's are not generated for its children.
            None if is_parent
                && (class.decl.rows.is_some()
                    || !class.decl.fields.is_empty()
                    || !class.decl.scopes.is_empty()
                    || !class.decl.associations.is_empty()
                    || !class.decl.predicates.is_empty()
                    || !class.decl.accessors.is_empty()) =>
            {
                Err(
                    "a class with rows, fields, scopes or associations of its own has classes below it"
                        .to_string(),
                )
            }
            None if class.decl.defined.iter().any(|name| name == "self.rows") => {
                Err("it has a `self.rows` of its own".to_string())
            }
            None if is_parent => Ok(String::new()),
            None => with_rows(vfs, dir, class, *source, chain, &classes)
                .and_then(|decl| {
                    let last = class.name.rsplit("::").next().unwrap_or(&class.name);
                    let asked = Asked {
                        attributes,
                        // A file's rows are not there for `data` until something else has read them.
                        data: matches!(source, Source::Class)
                            && (asks(&format!("{last}.data"))
                                || files[class.file].1.contains("data.")),
                    };
                    generated(&class.name, &decl, &finders, &asked)
                }),
        };
        let text = match text {
            Ok(text) => text,
            Err(why) => {
                super::survey::continue_or_fail(IngestError::Unsupported {
                    file: files[class.file].0.display().to_string(),
                    message: format!("active_hash's `{}` not read: {why}", class.name),
                })?;
                continue;
            }
        };
        held.insert(class.name.as_str(), i);
        // What the gem defines is public wherever the class has gone `private` above it.
        let from = (class.decl.cuts.first()).map_or(class.end, |cut| cut.start);
        let shown = (class.decl.visibility.iter())
            .rfind(|(at, _)| *at < from)
            .filter(|(_, shown)| shown != "public" && !text.is_empty());
        let text = match shown {
            Some((_, shown)) => format!("public\n{text}\n{shown}"),
            None => text,
        };
        replace(
            &mut edits[class.file],
            &files[class.file].1,
            &class.decl.cuts,
            class.end,
            format!("{}{text}", class.decl.mixed),
        );
    }
    for class in classes
        .iter()
        .filter(|c| !held.contains_key(c.name.as_str()))
    {
        records(class, &held, &mut edits[class.file]);
    }
    for (file, (_, text)) in files.iter().enumerate() {
        let mut sets = Sets {
            held: &held,
            edits: &mut edits[file],
            text,
            validating: false,
            scope: Vec::new(),
        };
        sets.visit(&ruby_prism::parse(text.as_bytes()).node());
    }
    let mut out: Vec<(PathBuf, Vec<u8>)> = files
        .iter()
        .zip(edits)
        .filter(|(_, edits)| !edits.is_empty())
        .map(|((path, text), mut edits)| {
            let mut text = text.clone();
            edits.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
            for (at, new) in edits {
                text.replace_range(at, &new);
            }
            (path.clone(), text.into_bytes())
        })
        .collect();
    let base = dir.join("app/models/active_hash.rb");
    if !vfs.exists(&base) {
        out.push((base, BASE.as_bytes().to_vec()));
    }
    Ok(out)
}

fn kind(
    mut i: usize,
    classes: &[Class],
    by_name: &BTreeMap<&str, usize>,
) -> Option<(Source, Vec<usize>)> {
    let mut chain = Vec::new();
    loop {
        let class = &classes[i];
        let parent = class.parent.as_deref()?;
        let next = (0..=class.scope.len()).rev().find_map(|n| {
            let name = class.scope[..n]
                .iter()
                .map(String::as_str)
                .chain([parent])
                .collect::<Vec<_>>()
                .join("::");
            by_name.get(name.as_str()).copied().filter(|p| *p != i)
        });
        let Some(next) = next else {
            return PARENTS
                .iter()
                .find(|(name, _)| *name == parent)
                .map(|(_, source)| (*source, chain));
        };
        if chain.contains(&next) {
            return None;
        }
        chain.push(next);
        i = next;
    }
}

struct Classes<'a> {
    text: &'a str,
    file: usize,
    scope: Vec<String>,
    out: &'a mut Vec<Class>,
}

impl<'pr> Visit<'pr> for Classes<'_> {
    fn visit_module_node(&mut self, node: &ruby_prism::ModuleNode<'pr>) {
        let path = constant_path_of(&node.constant_path()).unwrap_or_default();
        let known = self.scope.len();
        self.scope.push(path.join("::"));
        ruby_prism::visit_module_node(self, node);
        self.scope.truncate(known);
    }

    fn visit_class_node(&mut self, node: &ClassNode<'pr>) {
        let Some(path) = constant_path_of(&node.constant_path()) else {
            return;
        };
        let name = self
            .scope
            .iter()
            .cloned()
            .chain([path.join("::")])
            .collect::<Vec<_>>()
            .join("::");
        let parent = node
            .superclass()
            .and_then(|s| constant_path_of(&s))
            .map(|p| p.join("::").trim_start_matches("::").to_string());
        self.out.push(Class {
            file: self.file,
            name,
            parent,
            scope: self.scope.clone(),
            decl: Decl::of(node, self.text),
            end: node.end_keyword_loc().start_offset(),
        });
        self.scope.push(path.join("::"));
        ruby_prism::visit_class_node(self, node);
        self.scope.pop();
    }
}

fn source<'a>(node: &Node<'_>, text: &'a str) -> &'a str {
    &text[node.location().start_offset()..node.location().end_offset()]
}

/// The expression as the generated line can hold it, or none where it reads as something else there: a heredoc, a literal
/// with a line's end in it, a local of the class's body (all but `bound`), a statement whose lines are its syntax.
fn one_line(node: &Node<'_>, text: &str, bound: &[String]) -> Option<String> {
    let (start, end) = (node.location().start_offset(), node.location().end_offset());
    let mut lines = Lines {
        start,
        text: &text[start..end],
        bound: bound.to_vec(),
        read: Vec::new(),
        ends: Vec::new(),
        whole: true,
    };
    lines.visit(node);
    if !lines.whole || lines.read.iter().any(|name| !lines.bound.contains(name)) {
        return None;
    }
    let Lines { text, ends, .. } = lines;
    if !text.contains('\n') {
        return Some(text.to_string());
    }
    let parsed = ruby_prism::parse(text.as_bytes());
    let comments: Vec<Range<usize>> = parsed
        .comments()
        .map(|c| c.location().start_offset()..c.location().end_offset())
        .collect();
    let mut out = String::new();
    for (at, c) in text.char_indices() {
        if ends.contains(&at) {
            out.push(';');
        }
        if !comments.iter().any(|comment| comment.contains(&at)) {
            out.push(if c == '\n' { ' ' } else { c });
        }
    }
    let reads = ruby_prism::parse(out.as_bytes()).errors().next().is_none();
    reads.then_some(out)
}

struct Lines<'a> {
    start: usize,
    text: &'a str,
    bound: Vec<String>,
    read: Vec<String>,
    /// Where a statement with another after it ends.
    ends: Vec<usize>,
    whole: bool,
}

impl<'pr> Visit<'pr> for Lines<'_> {
    // Not in the hook below: a branch's statements are visited without it.
    fn visit_statements_node(&mut self, node: &ruby_prism::StatementsNode<'pr>) {
        let ends: Vec<usize> = node
            .body()
            .iter()
            .map(|s| s.location().end_offset() - self.start)
            .collect();
        self.ends
            .extend(ends.iter().take(ends.len().saturating_sub(1)));
        ruby_prism::visit_statements_node(self, node);
    }

    fn visit_branch_node_enter(&mut self, node: Node<'pr>) {
        let spans = source_in(&node, self.start, self.text).contains('\n');
        if let Some(block) = node.as_block_node() {
            self.bound.extend(
                block
                    .locals()
                    .iter()
                    .map(|l| super::util::constant_id_str(&l).to_string()),
            );
        } else if let Some(lambda) = node.as_lambda_node() {
            self.bound.extend(
                lambda
                    .locals()
                    .iter()
                    .map(|l| super::util::constant_id_str(&l).to_string()),
            );
        } else if spans
            && (node.as_for_node().is_some()
                || node.as_case_match_node().is_some()
                || node
                    .as_begin_node()
                    .is_some_and(|b| b.rescue_clause().is_some() || b.ensure_clause().is_some())
                || node.as_def_node().is_some()
                || node.as_interpolated_string_node().is_some()
                || node.as_interpolated_symbol_node().is_some()
                || node.as_interpolated_regular_expression_node().is_some()
                || node.as_interpolated_x_string_node().is_some())
        {
            self.whole = false;
        }
        // `if a` and `when a` end with their line, where no `then` is written.
        let test = (node.as_if_node())
            .filter(|n| n.if_keyword_loc().is_some())
            .map(|n| n.predicate())
            .or_else(|| node.as_unless_node().map(|n| n.predicate()))
            .or_else(|| node.as_while_node().map(|n| n.predicate()))
            .or_else(|| node.as_until_node().map(|n| n.predicate()))
            .or_else(|| {
                node.as_when_node()
                    .and_then(|n| n.conditions().iter().last())
            });
        if let Some(test) = test {
            let end = test.location().end_offset() - self.start;
            let after = self.text.get(end..).unwrap_or_default();
            if after.trim_start_matches(' ').starts_with(['\n', '#']) {
                self.ends.push(end);
            }
        }
        let heredoc = node
            .as_interpolated_string_node()
            .and_then(|s| s.opening_loc())
            .is_some_and(|o| o.as_slice().starts_with(b"<<"));
        self.whole &= !heredoc;
    }

    fn visit_leaf_node_enter(&mut self, node: Node<'pr>) {
        if let Some(read) = node.as_local_variable_read_node() {
            let name = super::util::constant_id_str(&read.name()).to_string();
            // `_1` is its block's.
            if !name.starts_with('_') || !name[1..].chars().all(|c| c.is_ascii_digit()) {
                self.read.push(name);
            }
            return;
        }
        let heredoc = node
            .as_string_node()
            .and_then(|s| s.opening_loc())
            .is_some_and(|o| o.as_slice().starts_with(b"<<"));
        let literal = node.as_string_node().is_some()
            || node.as_symbol_node().is_some()
            || node.as_regular_expression_node().is_some()
            || node.as_x_string_node().is_some();
        self.whole &=
            !heredoc && !(literal && source_in(&node, self.start, self.text).contains('\n'));
    }
}

/// The node's text, of the expression that starts at `start`.
fn source_in<'a>(node: &Node<'_>, start: usize, text: &'a str) -> &'a str {
    let at = node.location();
    // Not indexed: a heredoc's lines lie past the end of the node that opens it.
    text.get(at.start_offset() - start..at.end_offset() - start)
        .unwrap_or("\n")
}

/// The rows of a list as it is written: hashes, a list among them (`*[…]`), and `(1..5).map { |n| { id: n } }`, whose
/// values are written out with each `n`.
fn listed_rows(list: &Node<'_>, text: &str, out: &mut Vec<Vec<(String, String)>>) -> Option<()> {
    if let Some(array) = list.as_array_node() {
        for element in array.elements().iter() {
            match element.as_splat_node() {
                Some(splat) => listed_rows(&splat.expression()?, text, out)?,
                None => out.push(pairs(&element, text)?),
            }
        }
        return Some(());
    }
    if let Some(inner) = alone(list) {
        return listed_rows(&inner, text, out);
    }
    let call = list.as_call_node()?;
    if !matches!(call.name().as_slice(), b"map" | b"collect") || call.arguments().is_some() {
        return None;
    }
    let block = call.block()?.as_block_node()?;
    let params = block
        .parameters()?
        .as_block_parameters_node()?
        .parameters()?;
    let required: Vec<Node<'_>> = params.requireds().iter().collect();
    let [param] = &required[..] else { return None };
    let param = param.as_required_parameter_node()?;
    let name = super::util::constant_id_str(&param.name()).to_string();
    // A second local of the block is one the rows cannot be written without.
    if block.locals().iter().count() != 1 {
        return None;
    }
    let body: Vec<Node<'_>> = block.body()?.as_statements_node()?.body().iter().collect();
    let [row] = &body[..] else { return None };
    let from = call.receiver()?;
    let from = alone(&from).unwrap_or(from);
    let values: Vec<String> = if let Some(range) = from.as_range_node() {
        let (first, last) = (
            folded(&range.left()?, text)?.number()?,
            folded(&range.right()?, text)?.number()?,
        );
        let last = last - i64::from(range.is_exclude_end());
        if last.checked_sub(first)? > 1000 {
            return None;
        }
        (first..=last).map(|n| n.to_string()).collect()
    } else {
        from.as_array_node()?
            .elements()
            .iter()
            .map(|e| Some(folded(&e, text)?.written()))
            .collect::<Option<_>>()?
    };
    for value in values {
        out.push(pairs_with(row, text, Some((&name, &value)))?);
    }
    Some(())
}

/// What a pair of parentheses holds.
fn alone<'pr>(node: &Node<'pr>) -> Option<Node<'pr>> {
    let body = node.as_parentheses_node()?.body()?.as_statements_node()?;
    let mut inside = body.body().iter();
    let only = inside.next()?;
    inside.next().is_none().then_some(only)
}

/// A number or a text worked out as the rows are read, as an id has to be.
enum Folded {
    Number(i64),
    Text(String),
}

impl Folded {
    fn number(self) -> Option<i64> {
        match self {
            Folded::Number(n) => Some(n),
            Folded::Text(_) => None,
        }
    }

    fn written(&self) -> String {
        match self {
            Folded::Number(n) => n.to_string(),
            Folded::Text(text) => ruby_text(text),
        }
    }
}

fn folded(node: &Node<'_>, text: &str) -> Option<Folded> {
    if let Some(inner) = alone(node) {
        return folded(&inner, text);
    }
    if node.as_integer_node().is_some() {
        return source(node, text).parse().ok().map(Folded::Number);
    }
    if let Some(string) = node.as_string_node() {
        let value = String::from_utf8(string.unescaped().to_vec()).ok()?;
        return Some(Folded::Text(value));
    }
    if let Some(string) = node.as_interpolated_string_node() {
        let mut out = String::new();
        for part in string.parts().iter() {
            let part = match part.as_embedded_statements_node() {
                Some(embedded) => {
                    let mut inside = embedded.statements()?.body().iter();
                    let only = inside.next()?;
                    if inside.next().is_some() {
                        return None;
                    }
                    folded(&only, text)?
                }
                None => folded(&part, text)?,
            };
            match part {
                Folded::Number(n) => out.push_str(&n.to_string()),
                Folded::Text(text) => out.push_str(&text),
            }
        }
        return Some(Folded::Text(out));
    }
    let call = node.as_call_node()?;
    let left = folded(&call.receiver()?, text)?.number()?;
    let args: Vec<Node<'_>> = call.arguments()?.arguments().iter().collect();
    let [right] = &args[..] else { return None };
    let right = folded(right, text)?.number()?;
    let value = match call.name().as_slice() {
        b"+" => left.checked_add(right)?,
        b"-" => left.checked_sub(right)?,
        b"*" => left.checked_mul(right)?,
        _ => return None,
    };
    Some(Folded::Number(value))
}

/// The expression's text with `name` read as `value`. None where a block in it may take the name.
fn with_value(node: &Node<'_>, text: &str, name: &str, value: &str) -> Option<String> {
    struct Reads<'a> {
        name: &'a str,
        at: Vec<Range<usize>>,
        whole: bool,
    }
    impl<'pr> Visit<'pr> for Reads<'_> {
        fn visit_block_node(&mut self, _: &ruby_prism::BlockNode<'pr>) {
            self.whole = false;
        }
        fn visit_lambda_node(&mut self, _: &ruby_prism::LambdaNode<'pr>) {
            self.whole = false;
        }
        fn visit_local_variable_read_node(
            &mut self,
            node: &ruby_prism::LocalVariableReadNode<'pr>,
        ) {
            if super::util::constant_id_str(&node.name()) == self.name {
                self.at
                    .push(node.location().start_offset()..node.location().end_offset());
            }
        }
    }
    let mut reads = Reads {
        name,
        at: Vec::new(),
        whole: true,
    };
    reads.visit(node);
    if !reads.whole {
        return None;
    }
    let start = node.location().start_offset();
    let mut out = source(node, text).to_string();
    for at in reads.at.into_iter().rev() {
        out.replace_range(at.start - start..at.end - start, &format!("({value})"));
    }
    let parsed = ruby_prism::parse(out.as_bytes());
    let program = parsed.node();
    let only = program
        .as_program_node()?
        .statements()
        .body()
        .iter()
        .next()?;
    match folded(&only, &out) {
        Some(folded) => Some(folded.written()),
        None => one_line(&only, &out, &[]),
    }
}

/// A hash's pairs, each under a literal key a method can be named by.
fn pairs(node: &Node<'_>, text: &str) -> Option<Vec<(String, String)>> {
    pairs_with(node, text, None)
}

fn pairs_with(
    node: &Node<'_>,
    text: &str,
    local: Option<(&str, &str)>,
) -> Option<Vec<(String, String)>> {
    let elements = match (node.as_hash_node(), node.as_keyword_hash_node()) {
        (Some(hash), _) => hash.elements(),
        (_, Some(hash)) => hash.elements(),
        _ => return None,
    };
    let mut out: Vec<(String, String)> = Vec::new();
    for element in elements.iter() {
        let pair = element.as_assoc_node()?;
        let key = symbol_or_string_value(&pair.key())?;
        // `{ name: }` has no value of its own to copy.
        if pair.value().as_implicit_node().is_some() {
            return None;
        }
        out.retain(|(known, _)| *known != key);
        let value = match local {
            Some((name, value)) => with_value(&pair.value(), text, name, value)?,
            None => one_line(&pair.value(), text, &[])?,
        };
        out.push((key, value));
    }
    Some(out)
}

const KEYWORDS: [&str; 41] = [
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "defined?",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "false",
    "for",
    "if",
    "in",
    "module",
    "next",
    "nil",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "true",
    "undef",
    "unless",
    "until",
    "when",
    "while",
    "yield",
    "BEGIN",
    "END",
    "attributes",
    "hash",
    "object_id",
];

fn is_field(name: &str) -> bool {
    super::is_ident(name)
        && !name.starts_with(|c: char| c.is_ascii_uppercase())
        && !KEYWORDS.contains(&name)
}

impl Decl {
    fn of(node: &ClassNode<'_>, text: &str) -> Self {
        let mut decl = Decl::default();
        let Some(body) = node.body() else { return decl };
        for statement in super::util::flatten_statements(body) {
            let at = statement.location().start_offset()..statement.location().end_offset();
            if let Some(def) = statement.as_def_node() {
                let name = String::from_utf8_lossy(def.name().as_slice()).into_owned();
                if def.receiver().is_none() && def.parameters().is_none() && is_field(&name) {
                    decl.answers.push(name.clone());
                }
                decl.defined.push(if def.receiver().is_some() {
                    format!("self.{name}")
                } else {
                    name
                });
                continue;
            }
            let Some(call) = statement.as_call_node() else {
                continue;
            };
            let method = String::from_utf8_lossy(call.name().as_slice()).into_owned();
            let own = call.receiver().is_none_or(|r| r.as_self_node().is_some());
            let args: Vec<Node<'_>> = call
                .arguments()
                .map(|a| a.arguments().iter().collect())
                .unwrap_or_default();
            if !own {
                continue;
            }
            if args.is_empty() && matches!(&*method, "private" | "protected" | "public") {
                decl.visibility.push((at.start, method));
                continue;
            }
            match decl.read(&method, &args, call.block().is_some(), &at, text) {
                Some(true) => decl.cuts.push(at),
                Some(false) => {}
                None => {
                    decl.refused = decl
                        .refused
                        .or(Some(text[..at.start].matches('\n').count() + 1))
                }
            }
        }
        decl
    }

    /// Whether the call is the gem's, or none for one that can't be read.
    fn read(
        &mut self,
        method: &str,
        args: &[Node<'_>],
        block: bool,
        at: &Range<usize>,
        text: &str,
    ) -> Option<bool> {
        let options = args
            .last()
            .and_then(|last| last.as_keyword_hash_node().map(|_| pairs(last, text)));
        let named = &args[..args.len() - usize::from(options.is_some())];
        match method {
            "data=" => {
                let mut rows = Vec::new();
                listed_rows(args.first()?, text, &mut rows)?;
                self.assigned = rows.len();
                self.rows = Some(rows);
                self.taken += 1;
            }
            "add" | "create" | "create!" if !block => {
                let row = pairs(args.first()?, text)?;
                self.rows.get_or_insert_default().push(row);
            }
            "field" | "fields" => {
                let options = options.unwrap_or(Some(Vec::new()))?;
                // Not `find(…, default:)`: the gem reads no other option, and says nothing of one.
                let default = options
                    .into_iter()
                    .find(|(key, _)| key == "default")
                    .map(|(_, value)| value);
                for name in named {
                    let name = symbol_or_string_value(name)?;
                    self.fields.retain(|(known, _)| *known != name);
                    self.fields.push((name, default.clone()));
                }
            }
            "scope" => {
                let lambda = args.get(1)?.as_lambda_node()?;
                let params = lambda.parameters();
                let params = match &params {
                    None => String::new(),
                    Some(p) => {
                        let written = p.as_block_parameters_node()?.parameters()?.as_node();
                        let names: Vec<String> = lambda
                            .locals()
                            .iter()
                            .map(|l| super::util::constant_id_str(&l).to_string())
                            .collect();
                        one_line(&written, text, &names)?
                    }
                };
                let bound: Vec<String> = lambda
                    .locals()
                    .iter()
                    .map(|l| super::util::constant_id_str(&l).to_string())
                    .collect();
                let body = one_line(&lambda.body()?, text, &bound)?;
                self.scopes
                    .push((symbol_or_string_value(&args[0])?, params, body));
            }
            "enum" => {
                for pair in args.first()?.as_keyword_hash_node()?.elements().iter() {
                    let pair = pair.as_assoc_node()?;
                    let column = symbol_or_string_value(&pair.key())?;
                    if let Some(values) = pair.value().as_array_node() {
                        for value in values.elements().iter() {
                            let name = symbol_or_string_value(&value)?;
                            self.predicates.push((
                                name.clone(),
                                column.clone(),
                                format!("{name:?}"),
                            ));
                        }
                    } else {
                        self.predicates.extend(
                            pairs(&pair.value(), text)?
                                .into_iter()
                                .map(|(name, value)| (name, column.clone(), value)),
                        );
                    }
                }
            }
            "enum_accessor" => {
                self.accessors = args
                    .iter()
                    .map(symbol_or_string_value)
                    .collect::<Option<_>>()?;
                self.taken += usize::from(self.taken > 0);
            }
            "set_filename" => self.filename = Some(super::util::string_value(args.first()?)?),
            "set_root_path" => self.root = Some(folder(args.first()?)?),
            "include" | "extend" => {
                let path = |arg: &Node<'_>| {
                    let path = constant_path_of(arg).unwrap_or_default().join("::");
                    path.trim_start_matches("::").to_string()
                };
                let (gems, others): (Vec<&Node<'_>>, Vec<&Node<'_>>) = args
                    .iter()
                    .partition(|arg| path(arg).starts_with("ActiveHash::"));
                if gems.is_empty() {
                    return Some(false);
                }
                let others: Vec<&str> = others.iter().map(|arg| source(arg, text)).collect();
                let kept = if others.is_empty() {
                    String::new()
                } else {
                    format!("{method} {}", others.join(", "))
                };
                if gems
                    .iter()
                    .any(|arg| path(arg) == "ActiveHash::Associations::ActiveRecordExtensions")
                {
                    self.extended = Some((at.clone(), kept.clone()));
                }
                self.mixed.push_str(&kept);
                self.mixed.push('\n');
            }
            "belongs_to_active_hash" | "belongs_to" | "has_many" | "has_one" => {
                let shortcuts = options.is_some().then(|| shortcuts(args.last()?)).flatten();
                let readable = options.unwrap_or(Some(Vec::new()));
                let is_record = method == "belongs_to_active_hash";
                let Some(name) = named.first().and_then(symbol_value) else {
                    return if is_record { None } else { Some(false) };
                };
                // An Active Record's own may take what is not read here.
                let Some(options) = readable else {
                    return if is_record { None } else { Some(false) };
                };
                let association = Association {
                    macro_name: method.into(),
                    name,
                    options: options.into_iter().collect(),
                    shortcuts: shortcuts.unwrap_or_default(),
                    at: at.clone(),
                };
                if method == "belongs_to" {
                    let key = association
                        .option("foreign_key")
                        .unwrap_or_else(|| format!("{}_id", association.name));
                    self.fields.retain(|(known, _)| *known != key);
                    self.fields.push((key, None));
                }
                self.records.push(association.clone());
                self.associations.push(association);
            }
            "use_multiple_files" | "set_filenames" | "data" | "insert" | "delete_all"
            | "reload" => return None,
            _ => return Some(false),
        }
        Some(true)
    }
}

fn shortcuts(options: &Node<'_>) -> Option<Vec<String>> {
    let pair = options
        .as_keyword_hash_node()?
        .elements()
        .iter()
        .filter_map(|e| e.as_assoc_node())
        .find(|p| symbol_value(&p.key()).as_deref() == Some("shortcuts"))?;
    match pair.value().as_array_node() {
        Some(names) => names
            .elements()
            .iter()
            .map(|n| symbol_or_string_value(&n))
            .collect(),
        None => Some(vec![symbol_or_string_value(&pair.value())?]),
    }
}

/// `"db/rows"`, `Rails.root.join("db", "rows")` or `Rails.root`, below the app.
fn folder(node: &Node<'_>) -> Option<String> {
    if let Some(text) = super::util::string_value(node) {
        return (!text.starts_with('/')).then_some(text);
    }
    let call = node.as_call_node()?;
    let args: Vec<Node<'_>> = call
        .arguments()
        .map(|a| a.arguments().iter().collect())
        .unwrap_or_default();
    match (call.name().as_slice(), args.as_slice()) {
        (b"root", []) => call
            .receiver()
            .and_then(|r| constant_path_of(&r))
            .filter(|p| p.last().is_some_and(|n| n == "Rails"))
            .map(|_| String::new()),
        (b"to_s", []) => folder(&call.receiver()?),
        (b"join", names) => {
            let mut path = folder(&call.receiver()?)?;
            for name in names {
                let name = super::util::string_value(name)?;
                path = if path.is_empty() {
                    name
                } else {
                    format!("{path}/{name}")
                };
            }
            Some(path)
        }
        _ => None,
    }
}

/// What the class declares, with the rows of its file.
fn with_rows<V: crate::vfs::Vfs + ?Sized>(
    vfs: &V,
    dir: &Path,
    class: &Class,
    from: Source,
    chain: &[usize],
    classes: &[Class],
) -> Result<Decl, String> {
    let mut decl = class.decl.clone();
    // The gem defines no reader over a method the class has from above.
    for parent in chain {
        decl.defined
            .extend(classes[*parent].decl.defined.iter().cloned());
        decl.answers
            .extend(classes[*parent].decl.answers.iter().cloned());
    }
    let Source::File(extension) = from else {
        return Ok(decl);
    };
    if decl.rows.is_some() {
        return Err("it has rows beside its file's".into());
    }
    let inherited = |read: fn(&Decl) -> &Option<String>| {
        std::iter::once(&class.decl)
            .chain(chain.iter().map(|p| &classes[*p].decl))
            .find_map(|d| read(d).clone())
    };
    let folder = inherited(|d| &d.root).unwrap_or_default();
    let filename = inherited(|d| &d.filename)
        .unwrap_or_else(|| crate::naming::pluralize(&crate::naming::underscore(&class.name)));
    let Ok(text) = vfs.read_to_string(&dir.join(folder).join(format!("{filename}.{extension}")))
    else {
        return Err(format!("there is no {filename}.{extension}"));
    };
    if extension == "yml" && text.contains("<%") {
        return Err(format!("{filename}.{extension} has ERB"));
    }
    let rows = file_rows(&text, extension);
    decl.rows = Some(
        rows.ok_or_else(|| format!("{filename}.{extension} has a value or a key not read here"))?,
    );
    decl.taken = 1;
    Ok(decl)
}

fn file_rows(text: &str, extension: &str) -> Option<Vec<Vec<(String, String)>>> {
    let value: serde_yaml_ng::Value = if extension == "yml" {
        serde_yaml_ng::from_str(text).ok()?
    } else {
        serde_yaml_ng::to_value(serde_json::from_str::<serde_json::Value>(text).ok()?).ok()?
    };
    let yaml = (extension == "yml").then_some(text);
    if yaml.is_some() && !numbers_agree(text) {
        return None;
    }
    Some(match &value {
        serde_yaml_ng::Value::Sequence(rows) => rows
            .iter()
            .map(|row| row_of(row, yaml))
            .collect::<Option<_>>()?,
        serde_yaml_ng::Value::Mapping(rows) => rows
            .iter()
            .map(|(key, row)| {
                let mut row = row_of(row, yaml)?;
                if !row.iter().any(|(name, _)| name == "key") {
                    row.insert(0, ("key".into(), value_of(key, yaml)?));
                }
                Some(row)
            })
            .collect::<Option<_>>()?,
        // An empty file has no rows.
        serde_yaml_ng::Value::Null => Vec::new(),
        _ => return None,
    })
}

/// Whether each number here is one to Psych too, to which `0o7`, `1e3` and `1.5e3` are text.
fn numbers_agree(file: &str) -> bool {
    file.split(|c: char| c.is_whitespace() || ",[]{}".contains(c))
        .filter(|word| word.contains(|c: char| c.is_ascii_digit()))
        .filter(|word| {
            serde_yaml_ng::from_str::<serde_yaml_ng::Value>(word).is_ok_and(|v| v.is_number())
        })
        .all(|word| {
            let digits = word.trim_start_matches(['+', '-']);
            if digits.starts_with("0x") || digits.starts_with("0b") {
                return true;
            }
            match digits.split_once(['e', 'E']) {
                Some((value, power)) => value.contains('.') && power.starts_with(['+', '-']),
                None => digits.chars().all(|c| c.is_ascii_digit() || c == '.'),
            }
        })
}

fn row_of(row: &serde_yaml_ng::Value, yaml: Option<&str>) -> Option<Vec<(String, String)>> {
    row.as_mapping()?
        .iter()
        .map(|(key, value)| {
            Some((
                key.as_str().filter(|k| *k != "<<")?.to_string(),
                value_of(value, yaml)?,
            ))
        })
        .collect()
}

fn value_of(value: &serde_yaml_ng::Value, yaml: Option<&str>) -> Option<String> {
    use serde_yaml_ng::Value;
    Some(match value {
        Value::Null => "nil".into(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) if number.is_i64() || number.is_u64() => number.to_string(),
        Value::Number(number) => format!("{:?}", number.as_f64().filter(|n| n.is_finite())?),
        // Psych reads more of these than this parser: a date, a time, `yes`, `:name`, `1_000`, `0o7`, `1:30`.
        Value::String(text) if yaml.is_some() && psych_reads(text) => psych_value(text, yaml?)?,
        Value::String(text) => ruby_text(text),
        Value::Sequence(values) => format!(
            "[{}]",
            values
                .iter()
                .map(|v| value_of(v, yaml))
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        ),
        Value::Mapping(values) => format!(
            "{{{}}}",
            values
                .iter()
                .map(|(k, v)| Some(format!("{} => {}", value_of(k, yaml)?, value_of(v, yaml)?)))
                .collect::<Option<Vec<_>>>()?
                .join(", ")
        ),
        Value::Tagged(_) => return None,
    })
}

/// What Psych makes of `value`, which this parser gives as text whether or not the file has it in quotes.
fn psych_value(value: &str, file: &str) -> Option<String> {
    let quoted =
        file.matches(&format!("\"{value}\"")).count() + file.matches(&format!("'{value}'")).count();
    if quoted > 0 {
        return (!written_plain(value, file)).then(|| ruby_text(value));
    }
    if let Some(name) = value.strip_prefix(':') {
        return is_field(name).then(|| value.to_string());
    }
    let parts: Vec<&str> = value.split('-').collect();
    let [year, month, day] = parts[..] else {
        return None;
    };
    let digits = [(year, 4), (month, 2), (day, 2)]
        .iter()
        .all(|(part, size)| part.len() == *size && part.chars().all(|c| c.is_ascii_digit()));
    let date = |part: &str| part.parse::<u32>().ok();
    // A day no month has stays text in Psych.
    if !digits || !(1..=12).contains(&date(month)?) || !(1..=28).contains(&date(day)?) {
        return None;
    }
    Some(format!(
        "Date.new({}, {}, {})",
        date(year)?,
        date(month)?,
        date(day)?
    ))
}

/// Whether `value` stands somewhere in the file as a scalar without quotes.
// Not anywhere its letters do: `No` is in `Note` too.
fn written_plain(value: &str, file: &str) -> bool {
    file.match_indices(value).any(|(at, _)| {
        let before = file[..at].trim_end_matches([' ', '\t']);
        // An anchor or a tag may stand ahead of it.
        let word = before.rsplit(char::is_whitespace).next().unwrap_or_default();
        let opens = before.is_empty()
            || before.ends_with(['\n', '\r', ':', '-', '?', '[', '{', ','])
            || word.starts_with(['&', '!']);
        let after = file[at + value.len()..].trim_start_matches([' ', '\t']);
        opens && (after.is_empty() || after.starts_with(['\n', '\r', '#', ':', ',', ']', '}']))
    })
}

fn psych_reads(text: &str) -> bool {
    let first = text.trim_start_matches(['+', '-', '.']);
    matches!(
        text.to_ascii_lowercase().as_str(),
        "yes" | "no" | "on" | "off" | "y" | "n" | ".inf" | ".nan" | "~"
    ) || text.starts_with(':')
        || (first.starts_with(|c: char| c.is_ascii_digit())
            && first
                .chars()
                .all(|c| c.is_ascii_digit() || "_,.:-+eExXobTZ abcdefABCDEF".contains(c)))
}

fn ruby_text(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' | '#' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

/// `text` on the line of the first cut, which keeps every other line where it was.
fn replace(
    edits: &mut Vec<(Range<usize>, String)>,
    file: &str,
    cuts: &[Range<usize>],
    end: usize,
    text: String,
) {
    let one_line = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    for (n, cut) in cuts.iter().enumerate() {
        let lines = "\n".repeat(file[cut.clone()].matches('\n').count());
        edits.push((
            cut.clone(),
            if n == 0 {
                format!("{one_line}{lines}")
            } else {
                lines
            },
        ));
    }
    if cuts.is_empty() && !one_line.is_empty() {
        edits.push((end..end, format!("{one_line}; ")));
    }
}

/// What the app reads of the rows as Hashes.
struct Asked {
    attributes: bool,
    data: bool,
}

fn generated(
    name: &str,
    decl: &Decl,
    finders: &[(String, bool, Vec<String>, bool)],
    asked_for: &Asked,
) -> Result<String, String> {
    let mut fields: Vec<(String, Option<String>)> = decl.fields.clone();
    // The gem names a field each time it is declared.
    let mut listed: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
    let rows = numbered(decl.rows.clone().unwrap_or_default())
        .ok_or("two of its rows have one id, or an id is not written out")?;
    let mut keys: Vec<String> = Vec::new();
    rows.iter()
        .flatten()
        .filter(|(key, _)| key != "id")
        .for_each(|(key, _)| {
            if !keys.contains(key) {
                keys.push(key.clone())
            }
        });
    (0..decl.taken).for_each(|_| listed.extend(keys.iter().cloned()));
    let known: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
    fields.extend(
        keys.into_iter()
            .filter(|key| !known.contains(key))
            .map(|key| (key, None)),
    );
    fields.retain(|(name, _)| name != "id");
    if !fields.iter().all(|(name, _)| is_field(name)) {
        return Err("a field has a name no method can be called by".into());
    }
    // Whether a row leaves out a field with no default, a key its hash has not.
    let keyed = fields.iter().any(|(name, default)| {
        default.is_none() && !(rows.iter()).all(|row| row.iter().any(|(key, _)| key == name))
    });
    let mut out = String::new();
    let mut method = |name: &str, params: &str, body: &str| {
        if !decl.defined.iter().any(|known| known == name) {
            out.push_str(&format!(
                "def {name}{}\n{body}\nend\n",
                if params.is_empty() {
                    String::new()
                } else {
                    format!("({params})")
                }
            ));
        }
    };
    let params = std::iter::once("id: nil".to_string()).chain(
        fields
            .iter()
            .map(|(name, default)| format!("{name}: {}", default.as_deref().unwrap_or("nil"))),
    );
    let names = || std::iter::once("id").chain(fields.iter().map(|(name, _)| name.as_str()));
    // `new(room: room)`, as a row is given an association.
    let given: Vec<&str> = decl
        .associations
        .iter()
        .filter(|a| a.macro_name == "belongs_to")
        .map(|a| a.name.as_str())
        .collect();
    let params = params.chain(given.iter().map(|name| format!("{name}: nil")));
    let stored = names()
        .map(|n| format!("@{n} = {n}"))
        .chain(
            given
                .iter()
                .map(|name| format!("self.{name} = {name} unless {name}.nil?")),
        )
        .chain(["yield self if block_given?".to_string()]);
    method(
        "initialize",
        &params.collect::<Vec<_>>().join(", "),
        &stored.collect::<Vec<_>>().join("\n"),
    );
    method("id", "", "@id");
    for (field, default) in &fields {
        // One given as nil still reads the default, which `[]` does not.
        method(
            field,
            "",
            &default.as_deref().map_or_else(
                || format!("@{field}"),
                |default| format!("@{field}.nil? ? ({default}) : @{field}"),
            ),
        );
        method(&format!("{field}?"), "", &format!("{field}.present?"));
    }
    for field in names() {
        let held = if keyed && asked_for.attributes {
            format!("_held(:{field})\n")
        } else {
            String::new()
        };
        method(
            &format!("{field}="),
            "value",
            &format!("{held}@{field} = value"),
        );
        if field != "id" {
            method(
                &format!("self.find_by_{field}"),
                "value",
                &format!("rows.find {{ |row| row.{field} == value }}"),
            );
        }
        method(
            &format!("self.find_all_by_{field}"),
            "value",
            &format!("rows.select {{ |row| row.{field} == value }}"),
        );
        method(
            &format!("self.find_by_{field}!"),
            "value",
            &finder(name, &[field], &["value".into()], false, true),
        );
    }
    for (finder_name, all, asked, bang) in finders {
        if asked
            .iter()
            .all(|field| names().any(|known| known == field))
        {
            let params: Vec<String> = (0..asked.len()).map(|n| format!("value{n}")).collect();
            method(
                &format!("self.{finder_name}"),
                &params.join(", "),
                &finder(
                    name,
                    &asked.iter().map(String::as_str).collect::<Vec<_>>(),
                    &params,
                    *all,
                    *bang,
                ),
            );
        }
    }
    let reads = names()
        .map(|n| format!("when \"{n}\" then @{n}"))
        .collect::<Vec<_>>()
        .join("\n");
    method(
        "read_attribute",
        "name",
        &format!("case name.to_s\n{reads}\nend"),
    );
    // `pluck` calls the reader, where a condition reads what the row was given.
    let mut asked: Vec<&str> = names().collect();
    decl.answers.iter().for_each(|own| {
        if !asked.contains(&own.as_str()) {
            asked.push(own)
        }
    });
    let answers = asked
        .iter()
        .map(|n| format!("when \"{n}\" then self.{n}"))
        .collect::<Vec<_>>()
        .join("\n");
    method(
        "_answer_of",
        "name",
        &format!(
            "case name.to_s\n{answers}\nelse raise NoMethodError, \"undefined method '#{{name}}' for an instance of {name}\"\nend"
        ),
    );
    method(
        "self.field_names",
        "",
        &format!(
            "[{}]",
            listed
                .iter()
                .map(|n| format!(":{n}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    method(
        "self.column_names",
        "",
        &format!(
            "[{}]",
            listed
                .iter()
                .map(|n| format!("\"{n}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    if !keyed {
        method(
            "attributes",
            "",
            &format!(
                "{{ {} }}",
                names()
                    .map(|n| format!("{n}: @{n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    let pairs = |row: &[(String, String)]| {
        row.iter()
            .map(|(key, value)| format!("{key}: {value}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let written = rows.iter().map(|row| {
        if !keyed || !asked_for.attributes {
            return format!("new({})", pairs(row));
        }
        // The gem merges what a row was given over the defaults.
        let defaults = fields.iter().filter(|(_, default)| default.is_some());
        let mut held: Vec<&str> = defaults.map(|(name, _)| name.as_str()).collect();
        for (key, _) in row {
            if !held.contains(&key.as_str()) {
                held.push(key);
            }
        }
        let held: Vec<String> = held.iter().map(|key| format!(":{key}")).collect();
        format!("new({})._holding([{}])", pairs(row), held.join(", "))
    });
    if keyed && asked_for.attributes {
        method("_holding", "keys", "@_keys = keys\nself");
        method("_held", "key", "@_keys = @_keys | [key] unless @_keys.nil?");
        method(
            "attributes",
            "",
            "raise NotImplementedError, \"the attributes of a row made as the app runs\" if @_keys.nil?\nheld = {}\n@_keys.each { |key| held[key] = read_attribute(key) }\nheld",
        );
    }
    if asked_for.data {
        let given = rows.iter().take(decl.assigned);
        let given: Vec<String> = given.map(|row| format!("{{ {} }}", pairs(row))).collect();
        method(
            "self.data",
            "",
            &format!("@_data ||= [{}]", given.join(", ")),
        );
    }
    method(
        "self.rows",
        "",
        &format!("@rows ||= [{}]", written.collect::<Vec<_>>().join(", ")),
    );
    for (predicate, column, value) in &decl.predicates {
        method(
            &format!("{predicate}?"),
            "",
            &format!("{column} == {value}"),
        );
    }
    for association in &decl.associations {
        associated(name, association, &mut method);
    }
    let mut relation = String::new();
    for (scope, params, body) in &decl.scopes {
        method(&format!("self.{scope}"), params, body);
        relation.push_str(&format!(
            "def {scope}{}\n{body}\nend\n",
            if params.is_empty() {
                String::new()
            } else {
                format!("({params})")
            }
        ));
    }
    let mut constants = String::new();
    if !decl.accessors.is_empty() {
        for (n, row) in rows.iter().enumerate() {
            let text = decl
                .accessors
                .iter()
                .map(|field| {
                    literal_text(
                        row.iter()
                            .find(|(key, _)| key == field)
                            .map_or("nil", |(_, v)| v),
                    )
                })
                .collect::<Option<Vec<_>>>()
                .ok_or("a constant's name is not written out")?
                .join("_");
            let constant = constant(&text);
            if constants.lines().any(|line| {
                line.split_once(" = ")
                    .is_some_and(|(known, _)| known == constant)
            }) {
                return Err(format!("two of its rows are the constant {constant}"));
            }
            if !constant.is_empty() {
                constants.push_str(&format!("{constant} = rows[{n}]\n"));
            }
        }
    }
    let shared = ROWS.replace("__CLASS__", name);
    // A method the class writes itself is dropped to its `end`.
    let mut dropping = false;
    let kept = shared.lines().filter(|line| {
        if dropping {
            dropping = *line != "end";
            return false;
        }
        let own = line
            .strip_prefix("def ")
            .and_then(|l| l.split(['(', ' ']).next());
        let known = own.is_some_and(|own| decl.defined.iter().any(|known| known == own));
        let rest = own.map_or("", |own| &line[4 + own.len()..]);
        dropping = known && !rest.starts_with(" = ") && !rest.contains(") = ");
        !known
    });
    let shared = kept.collect::<Vec<_>>().join("\n").replacen(
        "class Relation\n",
        &format!("class Relation\n{relation}"),
        1,
    );
    Ok(format!("{shared}\n{out}{constants}"))
}

impl Association {
    fn option(&self, name: &str) -> Option<String> {
        self.options
            .get(name)
            .map(|v| v.trim_matches([':', '"', '\'']).to_string())
    }
}

/// The gem's own `has_many`, `has_one` and `belongs_to`.
fn associated(class: &str, association: &Association, method: &mut impl FnMut(&str, &str, &str)) {
    let name = association.name.as_str();
    let foreign_key = |default: String| association.option("foreign_key").unwrap_or(default);
    let own_key = || {
        foreign_key(format!(
            "{}_id",
            crate::naming::underscore(class.rsplit("::").next().unwrap_or(class))
        ))
    };
    let key = association
        .option("primary_key")
        .unwrap_or_else(|| "id".into());
    let target = |many: bool| {
        association.option("class_name").unwrap_or_else(|| {
            crate::naming::camelize(&if many {
                crate::naming::singularize(name)
            } else {
                name.to_string()
            })
        })
    };
    match association.macro_name.as_str() {
        "has_many" => {
            method(
                name,
                "",
                &format!("{}.where({}: {key})", target(true), own_key()),
            );
            method(
                &format!("{}_ids", crate::naming::singularize(name)),
                "",
                &format!("{name}.map {{ |row| row.id }}"),
            );
        }
        "has_one" => method(
            name,
            "",
            &format!("{}.find_by({}: {key})", target(true), own_key()),
        ),
        "belongs_to" => {
            let own = foreign_key(format!("{name}_id"));
            method(name, "", &format!("{}.find_by_{key}({own})", target(true)));
            method(
                &format!("{name}="),
                "row",
                &format!("@{own} = row.nil? ? nil : row.{key}"),
            );
        }
        _ => {}
    }
}

/// A finder of the name's fields, which compares them as text.
fn finder(class: &str, fields: &[&str], values: &[String], all: bool, bang: bool) -> String {
    let test = fields
        .iter()
        .zip(values)
        .map(|(field, value)| format!("row.{field}.to_s == {value}.to_s"))
        .collect::<Vec<_>>()
        .join(" && ");
    let found = format!(
        "rows.{} {{ |row| {test} }}",
        if all { "select" } else { "find" }
    );
    if !bang {
        return found;
    }
    let asked = fields
        .iter()
        .zip(values)
        .map(|(field, value)| format!("{field} = #{{{value}}}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{found} || raise(ActiveHash::RecordNotFound, \"Couldn't find {class} with {asked}\")")
}

/// `find_by_a_and_b`, `find_all_by_a_and_b` and `find_by_a_and_b!` as the app calls them.
fn combined<'a>(
    files: impl Iterator<Item = std::borrow::Cow<'a, str>>,
) -> Vec<(String, bool, Vec<String>, bool)> {
    let mut out: Vec<(String, bool, Vec<String>, bool)> = Vec::new();
    for text in files {
        for (at, _) in text.match_indices("find_") {
            if text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let called: String = text[at..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '!'))
                .collect();
            let (all, rest) = match (
                called.strip_prefix("find_all_by_"),
                called.strip_prefix("find_by_"),
            ) {
                (Some(rest), _) => (true, rest),
                (_, Some(rest)) => (false, rest),
                _ => continue,
            };
            let bang = rest.ends_with('!');
            let fields: Vec<String> = rest
                .trim_end_matches('!')
                .split("_and_")
                .map(str::to_string)
                .collect();
            if fields.len() > 1 && !(all && bang) && !out.iter().any(|(known, ..)| *known == called)
            {
                out.push((called, all, fields, bang));
            }
        }
    }
    out
}

/// The rows with the id the gem gives one written without: the next after the greatest before it.
fn numbered(rows: Vec<Vec<(String, String)>>) -> Option<Vec<Vec<(String, String)>>> {
    let known = |row: &Vec<(String, String)>| {
        row.iter()
            .find(|(key, value)| key == "id" && value != "nil")
            .map(|(_, value)| value.clone())
    };
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for mut row in rows {
        let id = match known(&row) {
            Some(id) => id,
            None => {
                let ids = out
                    .iter()
                    .map(|row| known(row)?.parse::<i64>().ok())
                    .collect::<Option<Vec<_>>>()?;
                let next = (ids.into_iter().max().unwrap_or(0) + 1).to_string();
                row.retain(|(key, _)| key != "id");
                row.push(("id".into(), next.clone()));
                next
            }
        };
        // Two of one id raise as the class loads, `1` and `"1"` among them.
        let id = literal_text(&id)?;
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        out.push(row);
    }
    Some(out)
}

fn literal_text(value: &str) -> Option<String> {
    if value == "nil" {
        return Some(String::new());
    }
    let result = ruby_prism::parse(value.as_bytes());
    let program = result.node();
    let node = program
        .as_program_node()?
        .statements()
        .body()
        .iter()
        .next()?;
    symbol_or_string_value(&node).or_else(|| integer_value(&node).map(|n| n.to_string()))
}

/// As the gem names it: `\W+` to `_`, one at the ends dropped, in capitals.
fn constant(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c.to_ascii_uppercase());
        } else if !out.ends_with('_') || out.is_empty() {
            out.push('_');
        }
    }
    let out = out.strip_prefix('_').unwrap_or(&out);
    out.strip_suffix('_').unwrap_or(out).to_string()
}

/// Whether `name` is one of these classes, looked up from inside `class`.
fn names_held(class: &Class, name: &str, held: &BTreeMap<&str, usize>) -> bool {
    held_from(&class.scope, name, held)
}

fn held_from(scope: &[String], name: &str, held: &BTreeMap<&str, usize>) -> bool {
    (0..=scope.len())
        .rev()
        .map(|n| {
            scope[..n]
                .iter()
                .map(String::as_str)
                .chain([name])
                .collect::<Vec<_>>()
                .join("::")
        })
        .any(|n| held.contains_key(n.as_str()))
}

/// An Active Record's `belongs_to_active_hash`, or its `belongs_to` one of these classes under the gem's extension.
fn records(class: &Class, held: &BTreeMap<&str, usize>, edits: &mut Vec<(Range<usize>, String)>) {
    for association in &class.decl.records {
        let name = association.name.as_str();
        let target = association
            .option("class_name")
            .unwrap_or_else(|| crate::naming::camelize(name));
        if !names_held(class, &target, held)
            || !matches!(
                association.macro_name.as_str(),
                "belongs_to_active_hash" | "belongs_to"
            )
            || (association.macro_name == "belongs_to" && class.decl.extended.is_none())
        {
            continue;
        }
        let key = association
            .option("primary_key")
            .unwrap_or_else(|| "id".into());
        let own = association
            .option("foreign_key")
            .unwrap_or_else(|| format!("{name}_id"));
        let mut methods = vec![
            format!("def {name} = {target}.find_by_{key}({own})"),
            format!("def {name}=(row); self.{own} = row.nil? ? nil : row.{key}; end"),
        ];
        for shortcut in &association.shortcuts {
            methods.push(format!("def {name}_{shortcut} = {name}&.{shortcut}"));
            methods.push(format!("def {name}_{shortcut}=(value); self.{name} = value.nil? ? nil : {target}.find_by_{shortcut}(value); end"));
        }
        edits.push((association.at.clone(), methods.join("; ")));
    }
    // Left where the gem would write a `has_many` through one of these itself.
    let through = |a: &Association| {
        let source = a
            .option("source")
            .unwrap_or_else(|| crate::naming::singularize(&a.name));
        a.macro_name == "has_many"
            && a.options.contains_key("through")
            && names_held(class, &crate::naming::camelize(&source), held)
    };
    if let Some((at, others)) = class
        .decl
        .extended
        .clone()
        .filter(|_| !class.decl.records.iter().any(through))
    {
        edits.push((at, others));
    }
}

/// `inclusion: { in: Genre.ids }`: the rows never change, so read as the record is validated it is the list Rails read once.
struct Sets<'a> {
    held: &'a BTreeMap<&'a str, usize>,
    edits: &'a mut Vec<(Range<usize>, String)>,
    text: &'a str,
    validating: bool,
    scope: Vec<String>,
}

impl<'pr> Visit<'pr> for Sets<'_> {
    fn visit_module_node(&mut self, node: &ruby_prism::ModuleNode<'pr>) {
        let path = constant_path_of(&node.constant_path()).unwrap_or_default();
        self.scope.push(path.join("::"));
        ruby_prism::visit_module_node(self, node);
        self.scope.pop();
    }

    fn visit_class_node(&mut self, node: &ClassNode<'pr>) {
        let path = constant_path_of(&node.constant_path()).unwrap_or_default();
        self.scope.push(path.join("::"));
        ruby_prism::visit_class_node(self, node);
        self.scope.pop();
    }

    fn visit_call_node(&mut self, node: &ruby_prism::CallNode<'pr>) {
        if self.validating {
            let at = node.location().start_offset()..node.location().end_offset();
            let written = &self.text[at.clone()];
            let before = self.text[..at.start].trim_end();
            let is_set = [" in:", "{in:", "within:"]
                .iter()
                .any(|key| before.ends_with(key));
            let class = written.split('.').next().unwrap_or_default();
            let is_held = match class.strip_prefix("::") {
                Some(rooted) => self.held.contains_key(rooted),
                None => held_from(&self.scope, class, self.held),
            };
            if is_set && is_held {
                self.edits.push((at, format!("-> {{ {written} }}")));
                return;
            }
        }
        let outer = self.validating;
        self.validating |= node.receiver().is_none()
            && matches!(
                node.name().as_slice(),
                b"validates" | b"validates_inclusion_of" | b"validates_exclusion_of"
            );
        ruby_prism::visit_call_node(self, node);
        self.validating = outer;
    }
}

#[cfg(test)]
mod tests {
    use super::written_plain;

    /// Psych 5 reads the second `No` as false and the first as text.
    #[test]
    fn a_value_is_found_unquoted_after_any_line_break() {
        for end in ["\n", "\r\n", "\r"] {
            let file = ["- id: 1", "  sign: \"No\"", "  note: Note", "- id: 2", "  sign:", "    No", ""].join(end);
            assert!(written_plain("No", &file), "{file:?}");
            assert!(!written_plain("No", &file.replace("    No", "    \"No\"")), "{file:?}");
        }
    }
}
