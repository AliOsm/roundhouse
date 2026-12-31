# A standalone Ruby Relation in Rust

Run `cargo test --test rust_standalone_relation`. The test compiles emitted
Rust with a recording adapter, then compares it to Ruby on two fresh SQLite
databases. The comparison needs Ruby and the sqlite3 command. Set
`ROUNDHOUSE_REQUIRE_PREREQUISITES=1` to fail if either is missing.

To inspect just the library, run `cargo run --example standalone_relation`.
The host in [driver.rs](driver.rs) supplies the descriptor, integer escaping,
identifier quoting and a reader for a fixed five-column fixture. The demo uses
the SQLite command with controlled input and delimiter-free text.

The example specializes the checked-in Ruby class for one unscoped model.
It reads the normal sidecar, the public read contract and [read.rbs](read.rbs)
in order. The last file narrows the predicate to a trusted SQL string and
positional integers. The Ruby methods still handle substitution, chaining,
query construction and caching.

```ruby
rows = ActiveRecord::Relation.new(Article, false)
rows.where("id = ?", 7).where("rank >= ? AND rank < ?", -1, 1).first
```

The example explicitly selects methods and folds branches for this fixture.
It assumes a plain model with no STI, default scope, associations or custom
projection. The Rust constructor fixes the second argument to false. Only
`where`, `first` and `to_a` are exercised as public operations. Ruby TracePoint
checks the method list against the actual read. The test compares statements
and checks row values, lazy construction, cache reuse and a fresh read.

The original Ruby runtime rereads on a second `first` if `to_a` has not loaded
the relation. Rails 8.0.4 memoizes that call. The example preserves the Ruby
runtime's behavior. It does not enable this path for generated applications.
