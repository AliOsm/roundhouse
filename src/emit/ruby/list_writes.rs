//! What a record's has_many lists write. The runtime's Relation asks the owner it was built off (`_inversed_from`), as Rails
//! asks the association: a record added to a list that runs `through:` a join is saved with the row that joins it, or neither
//! is; one taken off it leaves that row deleted and stays; and one started on a list, or on a part of it, is held for the
//! owner's save (`ingest::has_many_hold`).
//!
//! ```ruby
//! def _save_in_list(name, record, bang)              # `tags << tag`, `tags.where(…).create(…)`, and what the owner held
//! def _own_in_list(name, record)                     # what any of them makes: it is this owner's, whatever key it was given
//! def _start_in_list(name, record, given)            # `tags.build(…)`, or `tags << tag` of a new owner: whether the list holds it
//! def _drop_started(name)                            # `tags.reload`: what was started on it is gone
//! def _waiting_in_list(name)                         # what the list holds unsaved, which its relation shows after the rows
//! def _joins_list?(name)
//! def _leave_list(name, records, ids, how)           # `tags.delete(tag)`, `tags.clear`: how many rows went
//! ```
//!
//! Its writer (`tags = […]`) is Rails' `replace`, over the same two: the rows of the records the list keeps stay as they are.
//!
//! Of a list with no join, the proxy of the Ruby target (`CollectionProxy`) writes the rows itself, by what the class says:
//!
//! ```ruby
//! def self._list_dependent(name)                     # `comments.delete(comment)`: destroyed, deleted or left without its owner
//! def self._list_key(name)                           # the column of a `primary_key:` list
//! ```
//!
//! Ruby family only, and an emit pass: the Relation that asks is the Ruby family's. The other targets keep the shared lowering's
//! writer (`lower::model_to_library::associations`).

use crate::App;
use crate::dialect::{Association, Dependent, LibraryClass, MethodReceiver, Model};
use crate::ident::{ClassId, Symbol};
use crate::ingest::has_many_hold::{lineage, plain_join, PlainJoin};

/// A has_many of a model, its own or one it inherits.
struct List<'a> {
    name: &'a Symbol,
    declared_by: &'a Model,
    /// Whether it holds what is started on it.
    holds: bool,
    /// Whether it gives what it makes its owner's key (`__own_<name>`).
    owns: bool,
    /// Whether an add runs its `before_add:` and `after_add:` (`ingest::has_many_hold`), which save the record between the two.
    called_back: bool,
    /// What makes a record a direct list's, where a class above has a join's list of the name: its `<<` gives the record as it is.
    given: Option<String>,
    kind: Kind,
}

enum Kind {
    Joined(PlainJoin, Rows),
    /// What `dependent:` makes of a record taken off it, and its `primary_key:`.
    Direct(&'static str, Option<Symbol>),
}

/// What `tags.delete(tag)` makes of the rows that join it, by the list's `dependent:`.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    Deleted,
    Destroyed,
    /// Left without the record.
    Unlinked,
    /// Deleted, whatever is asked: a row with no key of its own cannot be destroyed, and has no callbacks of the app's to run.
    Keyless,
}

/// A list that runs `through:` a join.
struct Joined<'a> {
    list: &'a List<'a>,
    join: &'a PlainJoin,
    rows: Rows,
}

pub(crate) fn apply(lcs: &mut [LibraryClass], app: &App) {
    for lc in lcs.iter_mut() {
        let Some(model) = app.models.iter().find(|m| m.name == lc.name) else { continue };
        let (lists, replaces) = lists(app, model);
        let joined: Vec<Joined> = lists
            .iter()
            .filter_map(|list| match &list.kind {
                Kind::Joined(join, rows) => Some(Joined { list, join, rows: *rows }),
                Kind::Direct(..) => None,
            })
            .collect();
        let mut sources = Vec::new();
        if !joined.is_empty() || replaces {
            sources.extend([joins_list(&joined), leave_list(&joined)]);
        }
        let holds = lists.iter().any(|list| list.holds);
        let owns = lists.iter().any(|list| list.owns);
        if !joined.is_empty() || holds || owns || replaces {
            sources.push(save_in_list(&lists));
        }
        if owns || replaces {
            sources.push(own_in_list(&lists));
        }
        if holds || replaces {
            sources.extend([start_in_list(&lists), drop_started(&lists)]);
        }
        if joined.iter().any(|j| j.list.holds) || replaces {
            sources.push(waiting_in_list(&joined));
        }
        sources.extend(list_dependent(&lists, replaces));
        sources.extend(list_key(&lists, replaces));
        for source in &sources {
            super::inverse_seating::push_parsed(lc, source);
        }
        for list in lists.iter().filter(|list| list.holds && std::ptr::eq(list.declared_by, model)) {
            rewrite(lc, model, &format!("reload_{}", list.name), &reload(list));
        }
        for Joined { list, join, .. } in &joined {
            let own = std::ptr::eq(list.declared_by, model);
            if own {
                for (method, source) in writer(list) {
                    rewrite(lc, model, &method, &source);
                }
            }
            if list.holds && !(own && join.marks.is_empty()) {
                let name = format!("__new_{}_row", list.name);
                lc.retain_methods(|m| m.name.as_str() != name);
                super::inverse_seating::push_parsed(lc, &new_row(&name, join));
            }
        }
    }
}

/// The lists of `model`'s records, and whether a class nearer to it declares one of its parent's again: the parent's methods
/// would still write that one.
fn lists<'a>(app: &'a App, model: &'a Model) -> (Vec<List<'a>>, bool) {
    let models = &app.models;
    let mut lists: Vec<List> = Vec::new();
    let mut own = Vec::new();
    let mut declared: Vec<&Symbol> = Vec::new();
    let mut replaces = false;
    for class in lineage(models, model) {
        let nearer = declared.len();
        // The last declaration of a name is the one Rails keeps.
        for assoc in class.associations().collect::<Vec<_>>().into_iter().rev() {
            let name = assoc.name();
            if declared[nearer..].contains(&name) {
                continue;
            }
            let replaced = declared.contains(&name);
            declared.push(name);
            let Association::HasMany { through, dependent, primary_key, foreign_key, .. } = assoc else { continue };
            let kind = match through {
                Some(_) => match plain_join(models, model, assoc).or_else(|| plain_join(models, class, assoc)) {
                    Some(join) => {
                        let rows = match dependent {
                            _ if keyless(app, &join.join) => Rows::Keyless,
                            Dependent::Destroy => Rows::Destroyed,
                            Dependent::Nullify => Rows::Unlinked,
                            _ => Rows::Deleted,
                        };
                        Kind::Joined(join, rows)
                    }
                    None => continue,
                },
                None => {
                    let dependent = match dependent {
                        Dependent::Destroy => "destroy",
                        Dependent::Delete | Dependent::DeleteAll => "delete_all",
                        _ => "nullify",
                    };
                    Kind::Direct(dependent, primary_key.clone())
                }
            };
            replaces |= replaced;
            if !replaced {
                let has = |prefix: &str| class.methods().any(|m| m.name.as_str() == format!("{prefix}{name}"));
                lists.push(List { name, declared_by: class, holds: has("__hold_"), owns: has("__own_"), called_back: has("__create_bang_"), given: None, kind });
                own.push(format!("record.{foreign_key} = {}\n", assoc.owner_key()));
            } else if matches!(kind, Kind::Joined(..))
                && let Some(at) = lists.iter().position(|list| list.name == name && matches!(list.kind, Kind::Direct(..)))
            {
                lists[at].given = Some(own[at].clone());
            }
        }
    }
    (lists, replaces)
}

/// Whether the rows of `join` have no key of their own: `has_and_belongs_to_many`'s, or those of a table without one.
fn keyless(app: &App, join: &ClassId) -> bool {
    if join.0.as_str().contains(crate::ingest::habtm::JOIN_MARK) {
        return true;
    }
    let Some(join) = app.models.iter().find(|m| &m.name == join) else { return false };
    let table = app.schema.tables.get(&join.table.0);
    join.primary_key.is_none()
        && crate::lower::composite_key::declared(join).is_none()
        && table.is_some_and(|t| t.known_keyless && !t.columns.iter().any(|c| c.primary_key))
}

/// `case name` over the lists, and what any other runs.
fn dispatch<'a>(arms: impl Iterator<Item = (&'a Symbol, String)>, other: &str) -> String {
    let arms: String = arms.map(|(name, arm)| format!("  when :{name}\n{}", indent(&arm, 4))).collect();
    match (arms.as_str(), other) {
        ("", other) => indent(other, 2),
        (arms, "") => format!("  case name\n{arms}  end\n"),
        (arms, other) => format!("  case name\n{arms}  else\n{}  end\n", indent(other, 4)),
    }
}

fn indent(source: &str, by: usize) -> String {
    source.lines().map(|line| format!("{:by$}{line}\n", "")).collect()
}

/// The row's marks as the Ruby that `write` makes of each.
fn marks(join: &PlainJoin, write: impl Fn(&Symbol, &str) -> String) -> String {
    join.marks.iter().map(|(column, value)| write(column, &super::expr::emit_expr(value))).collect()
}

/// The row a list builds for a record, with what its scope and its class give each.
fn new_row(name: &str, plain: &PlainJoin) -> String {
    format!("def {name}\n  row = {}.new\n{}  row\nend\n", plain.join, marks(plain, |column, value| format!("  row.{column} = {value}\n")))
}

/// Its rows are read at once while the list has some to write: a transaction rolled back leaves the list as it was read.
fn reload(list: &List) -> String {
    let name = list.name;
    match list.kind {
        Kind::Joined(..) => format!(
            "def write\n  __{name}_reset\n  unless new_record? || @__rows_{name}.nil? || @__rows_{name}.empty?\n    @{name}_cache = {name}.to_a\n    @{name}_loaded = true\n  end\n  {name}\nend\n"
        ),
        Kind::Direct(..) => format!("def write\n  _drop_started(:{name})\n  {name}\nend\n"),
    }
}

/// The row is given the records themselves: read by their keys, one outside its model's default scope would not be found.
fn save_in_list(lists: &[List]) -> String {
    // A list already loaded reads its rows again, unless one has changes to keep.
    let reread = |list: &Symbol, added: &str| {
        format!(
            "if @{list}_loaded && {list}_target.any? {{ |kept| kept.changed? }}\n  @{list}_cache = {list}_target + [{added}] unless {list}_target.any? {{ |kept| kept.equal?({added}) }}\nelse\n  @{list}_loaded = false\nend\n"
        )
    };
    let save = "record.save! if bang\nsaved = bang || record.save\n";
    let arm = |list: &List| {
        let plain = match &list.kind {
            Kind::Joined(plain, _) => plain,
            Kind::Direct(..) if list.called_back => {
                return format!(
                    "started = record.new_record?\n__own_{0}(record)\nif bang\n  __create_bang_{0}(record)\nelse\n  __create_{0}(record)\nend\nsaved = started ? record.persisted? : !record.has_changes_to_save?\n",
                    list.name
                )
            }
            // As in Rails, a list already loaded takes the record and keeps what it has.
            Kind::Direct(..) => {
                let own = if list.owns { format!("__own_{}(record)\n", list.name) } else { list.given.clone().unwrap_or_default() };
                if !list.holds && list.given.is_none() {
                    return format!("{own}{save}");
                }
                return format!(
                    "{own}{save}if saved && @{0}_loaded\n  @{0}_cache = {0}_target + [record] unless {0}_target.any? {{ |kept| kept.equal?(record) }}\nend\n",
                    list.name
                )
            }
        };
        if list.holds {
            return format!(
                "{}.transaction do\n  started = record.new_record?\n  record.save! if bang && (started || record.has_changes_to_save?)\n  saved = bang || record.save\n  raise ActiveRecord::Rollback unless saved\n  __add_{}(record, started)\nend\n",
                list.declared_by.name, list.name
            );
        }
        let PlainJoin { hop, join, owner_fk, owner, source, .. } = plain;
        let owned = owner.as_ref().map_or_else(|| format!("{owner_fk} = id"), |owner| format!("{owner} = self"));
        format!(
            "{}.transaction do\n  record.save! if bang && (record.new_record? || record.has_changes_to_save?)\n  saved = bang || record.save\n  if saved\n    row = {join}.new\n{}    row.{owned}\n    row.{source} = record\n    row.save!\n{}{}  end\n  raise ActiveRecord::Rollback unless saved\nend\n",
            list.declared_by.name,
            marks(plain, |column, value| format!("    row.{column} = {value}\n")),
            indent(&reread(list.name, "record"), 4),
            indent(&reread(hop, "row"), 4),
        )
    };
    let written = lists.iter().filter(|list| list.holds || list.owns || list.given.is_some() || matches!(list.kind, Kind::Joined(..)));
    let body = dispatch(written.map(|list| (list.name, arm(list))), save);
    format!("def _save_in_list(name, record, bang)\n  saved = false\n{body}  saved\nend\n")
}

/// The key and the type of a list of the target's own rows. One that runs `through:` a join gives its records neither.
fn own_in_list(lists: &[List]) -> String {
    let direct = lists.iter().filter(|list| list.owns && matches!(list.kind, Kind::Direct(..)));
    let body = dispatch(direct.map(|list| (list.name, format!("__own_{}(record)\n", list.name))), "");
    format!("def _own_in_list(name, record)\n{body}  nil\nend\n")
}

fn start_in_list(lists: &[List]) -> String {
    let arm = |list: &List| match &list.kind {
        Kind::Joined(..) => format!("if given\n  __give_{0}(record)\nelse\n  __hold_{0}(record)\nend\ntrue\n", list.name),
        Kind::Direct(..) => format!("__hold_{0}(record) unless __held_{0}_list.any? {{ |held| held.equal?(record) }}\ntrue\n", list.name),
    };
    let body = dispatch(lists.iter().filter(|list| list.holds).map(|list| (list.name, arm(list))), "false\n");
    format!("def _start_in_list(name, record, given)\n{body}end\n")
}

fn drop_started(lists: &[List]) -> String {
    let body = dispatch(lists.iter().filter(|list| list.holds).map(|list| (list.name, format!("__{}_reset\n", list.name))), "");
    format!("def _drop_started(name)\n{body}  nil\nend\n")
}

fn waiting_in_list(joined: &[Joined]) -> String {
    let held = joined.iter().filter(|j| j.list.holds);
    let body = dispatch(held.map(|j| (j.list.name, format!("__unsaved_{}\n", j.list.name))), "[]\n");
    format!("def _waiting_in_list(name)\n{body}end\n")
}

fn joins_list(joined: &[Joined]) -> String {
    let body = dispatch(joined.iter().map(|j| (j.list.name, "true\n".to_string())), "false\n");
    format!("def _joins_list?(name)\n{body}end\n")
}

fn list_dependent(lists: &[List], replaces: bool) -> Option<String> {
    let mut said = lists.iter().filter_map(|list| match &list.kind {
        Kind::Direct(dependent, _) if *dependent != "nullify" => Some((list.name, format!(":{dependent}\n"))),
        _ => None,
    }).peekable();
    if said.peek().is_none() && !replaces {
        return None;
    }
    Some(format!("def self._list_dependent(name)\n{}end\n", dispatch(said, ":nullify\n")))
}

fn list_key(lists: &[List], replaces: bool) -> Option<String> {
    let mut keyed = lists.iter().filter_map(|list| match &list.kind {
        Kind::Direct(_, Some(key)) => Some((list.name, format!(":{key}\n"))),
        _ => None,
    }).peekable();
    if keyed.peek().is_none() && !replaces {
        return None;
    }
    Some(format!("def self._list_key(name)\n{}end\n", dispatch(keyed, "nil\n")))
}

/// A record the list is loaded with, or that it holds, leaves those too, and so do the rows of the join. Rows deleted without
/// their callbacks take the counters those keep with them, as in Rails; one left without its record counts for the owner still.
/// Rows destroyed are given the owner in hand, as Rails' association gives it to those it reads.
fn leave_list(joined: &[Joined]) -> String {
    let arm = |Joined { list, join: plain, rows }: &Joined| {
        let PlainJoin { hop, join, owner_fk, owner, target, source_fk, owner_counter, source_counter, .. } = plain;
        let destroy = match rows {
            Rows::Destroyed => "how != :delete_all",
            Rows::Deleted | Rows::Unlinked => "how == :destroy || how == :destroy_all",
            Rows::Keyless => "false",
        };
        let owned = format!(
            "ActiveRecord::Relation.new({join}).where({{ {owner_fk}: id{} }})",
            marks(plain, |column, value| format!(", {column}: {value}")),
        );
        let seated = owner.as_ref().map(|owner| format!(" {{ |row| row.{owner} = self }}")).unwrap_or_default();
        let mut arm = format!("destroy = {destroy}\n");
        arm.push_str(&match rows {
            Rows::Unlinked => format!(
                "unless new_record?\n  if destroy\n    left = {owned}.leave_rows(:{source_fk}, ids, true){seated}\n  else\n    left = {owned}.where({{ {source_fk}: ids }}).update_all({{ {source_fk}: nil }})\n  end\nend\n"
            ),
            _ => format!("left = {owned}.leave_rows(:{source_fk}, ids, destroy){seated} unless new_record?\n"),
        });
        if let Some(counter) = owner_counter.as_ref().filter(|_| *rows != Rows::Unlinked) {
            arm.push_str(&format!("increment!(:{counter}, 0 - left) if left > 0 && !destroy && persisted?\n"));
        }
        if let Some(counter) = source_counter {
            // One UPDATE counts a record given twice once.
            arm.push_str(&format!("ids.uniq.each {{ |id| {target}.decrement_counter(:{counter}, id) }} unless destroy\n"));
        }
        arm.push_str(&format!("@{0}_cache = _without({0}_target, records) if @{0}_loaded\n", list.name));
        arm.push_str(&format!(
            "if @{hop}_loaded\n  off = {{}}\n  ids.each {{ |id| off[id] = true }}\n  @{hop}_cache = {hop}_target.reject {{ |row| off.key?(row.{source_fk}) }}\nend\n"
        ));
        if list.holds {
            // `clear` and `destroy_all` leave the list read, and empty. Of a saved owner they take the rows of the saved records
            // a rolled-back write left due, whether or not the list still had them.
            arm.push_str(&format!(
                "@__held_{0} = _without(@__held_{0}, records) unless @__held_{0}.nil?\n__let_go_{0}(records)\nif how == :delete_all || how == :destroy_all\n  __let_go_{0}(@__rowed_{0}.reject {{ |record| record.new_record? }}) unless new_record? || @__rowed_{0}.nil?\n  @__held_{0} = nil\n  @{0}_cache = []\n  @{0}_loaded = true\nend\n",
                list.name
            ));
        }
        arm
    };
    let body = dispatch(joined.iter().map(|j| (j.list.name, arm(j))), "");
    format!("def _leave_list(name, records, ids, how)\n  left = 0\n{body}  left\nend\n")
}

/// The list's writer, and the save of what a new owner was given, where the list does not hold it (`has_many_hold`). One that
/// holds it takes what is not in `values` off, and gives itself the rest; on a saved owner, no row stays due but for a record
/// that was in the list and stays there.
fn writer(list: &List) -> Vec<(String, String)> {
    let name = list.name;
    if list.holds {
        let source = format!(
            "def write(values)\n  records = values.to_a\n  if new_record?\n    known = __known_{name}\n    gone = _left_out(known, records)\n    __let_go_{name}(gone)\n    kept = _without(known, gone)\n    @{name}_cache = kept\n    @{name}_loaded = true\n    @__held_{name} = nil\n    _left_out(records, kept).each {{ |record| __give_{name}(record) }}\n  else\n    current = self.{name}.to_a\n    __let_go_{name}(_without(@__rowed_{name}, _without(records, _left_out(records, current)))) unless @__rowed_{name}.nil?\n    @{name}_cache = _replace_list(:{name}, current, records)\n    @{name}_loaded = true\n  end\n  nil\nend\n"
        );
        return vec![(format!("{name}="), source)];
    }
    vec![
        (
            format!("{name}="),
            format!(
                "def write(values)\n  records = values.to_a\n  if new_record?\n    @{name}_stale = true\n  else\n    records = _replace_list(:{name}, self.{name}.to_a, records)\n  end\n  @{name}_cache = records\n  @{name}_loaded = true\n  nil\nend\n"
            ),
        ),
        (
            format!("_sync_{name}"),
            format!(
                "def write\n  if @{name}_stale\n    @{name}_stale = false\n    records = {name}_target\n    records.each {{ |record| _save_in_list(:{name}, record, true) }}\n    @{name}_cache = records\n    @{name}_loaded = true\n  end\nend\n"
            ),
        ),
    ]
}

/// The body of the shared lowering's `name`, not the app's own, becomes `source`'s.
fn rewrite(lc: &mut LibraryClass, model: &Model, name: &str, source: &str) {
    let instance = |m: &crate::dialect::MethodDef| m.name.as_str() == name && m.receiver == MethodReceiver::Instance;
    if model.methods().any(instance) {
        return;
    }
    if let Some(method) = lc.methods_mut().find(|m| instance(m)) {
        method.body = crate::runtime_src::parse_methods(source)
            .unwrap_or_else(|e| panic!("list_writes: generated source failed to parse: {e}\n{source}"))
            .remove(0)
            .body;
    }
}
