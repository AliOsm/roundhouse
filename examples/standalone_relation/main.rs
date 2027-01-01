//! Print the typed Relation library.
fn main() -> Result<(), String> {
    roundhouse::stack::run(|| {
        print!("{}", roundhouse::emit::rust::emit_relation_library()?);
        Ok(())
    })
}
