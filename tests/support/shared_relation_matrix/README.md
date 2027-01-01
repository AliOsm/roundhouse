# Active Record Relation examples

Run the Rails reference on its own with `cargo test --test shared_relation_matrix`.
It uses the repository's Rails oracle and SQLite (see `../rails_oracle.rb`).
The 77 synthetic applications include 188 calls. Each case has a fresh model
namespace and database. Each call starts with the same seed data and a new
Article receiver with ID 1. Expected records use class and primary key. Arrays
preserve order and duplicates. The test exercises model methods and services.
Controller source is compiler input only.

## Comparing an opt-in Rust binding

Use a CLI that implements `--with-ar-shared-runtime` for Rust. The Rails test
does not require the flag. From the repository root, run

```sh
cargo test --test shared_relation_matrix
ruby tests/support/shared_relation_matrix/rust.rb /path/to/roundhouse > results.json
```

The optional comparison disables SQL optimization. It emits each app in a
temporary directory, runs generated methods against SQLite and checks the same
expected values. Only a bound Article method calling the shared Relation with
observed SQL counts as shared. The initial Rust driver covers direct
`query_rows` calls with integer or string inputs and an optional Article
result. Extend it as more signatures reach emission.

The JSON report lists every case. A CLI rejection, a missing driver, a Cargo
failure, a different value or an ordinary model path counts as a gap. The
comparison exits nonzero while any gaps remain. Only `pluck-dynamic` expects
a specific `dynamic_pluck` error, since a runtime column has no fixed Rust
projection type. A generic unsupported chain does not satisfy this case.
The Rails reference executes both inputs for it.
