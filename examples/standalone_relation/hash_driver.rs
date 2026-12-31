// Fixed-schema SQLite host for the scalar read. The query methods above
// this driver are emitted from the original Relation class.
use serde_json::{Value, json};
use std::collections::HashMap;

struct ActiveRecord;
impl ActiveRecord {
    fn adapter() -> Self {
        Self
    }
    fn escape_value(&self, value: impl Into<Value>) -> String {
        match value.into() {
            Value::String(s) => format!("'{}'", s.replace('\'', "''")),
            Value::Bool(v) => i64::from(v).to_string(),
            Value::Number(v) => v.as_i64().unwrap().to_string(),
            other => panic!("unexpected scalar {other}"),
        }
    }
    fn quote_column_name(&self, name: String) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

#[derive(Clone, Default)]
pub struct ModelDescriptor<M>(Option<fn(String) -> Vec<M>>);

impl<M> ModelDescriptor<M> {
    fn primary_key(&self) -> String {
        "id".into()
    }
    fn _table_sql(&self) -> String {
        "entries".into()
    }
    fn _columns_sql(&self) -> String {
        "id".into()
    }
    fn _hydrate_all(&self, sql: String) -> Vec<M> {
        (self.0.unwrap())(sql)
    }
}

fn read(sql: String) -> Vec<i64> {
    let out = std::process::Command::new("sqlite3")
        .args(["-cmd", "PRAGMA reverse_unordered_selects=ON", "entries.db", &sql])
        .output()
        .unwrap();
    assert!(out.status.success(), "{sql}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().lines().map(|s| s.parse().unwrap()).collect()
}

fn main() {
    read("INSERT INTO entries VALUES (9, 'O''Hare', NULL, 1, 0)".into());
    let mut articles = Relation::new(ModelDescriptor(Some(read)));
    let filter = |pairs: &[(&str, Value)]| -> HashMap<String, Value> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
    };
    let mut published = articles.filter_hash(filter(&[("published", json!(true))]), vec![]);
    assert_eq!(published.first(), Some(8));
    let mut one = published.exclude_hash(filter(&[("subtitle", Value::Null)]), vec![]);
    assert_eq!(one.first(), Some(8));
    assert_eq!(one.to_a(), [8]);
    let mut named = articles.filter_hash(filter(&[("title", json!("O'Hare"))]), vec![]);
    assert_eq!(named.first(), Some(9));
    let mut grouped =
        articles.exclude_hash(filter(&[("rank", json!(0)), ("published", json!(true))]), vec![]);
    let mut ids = grouped.to_a();
    ids.sort();
    assert_eq!(ids, [7, 8]);
    let missing = filter(&[("subtitle", Value::Null), ("published", json!(false))]);
    assert_eq!(articles.filter_hash(missing, vec![]).to_a(), [7]);
    // Lists use the same methods as scalar equality. Check both the
    // normal list and the nullable arm under positive and negated filters.
    let mut listed = articles.filter_hash(filter(&[("id", json!([8, 7, 7]))]), vec![]);
    let mut ids = listed.to_a();
    ids.sort();
    assert_eq!(ids, [7, 8]);
    let quoted = filter(&[("title", json!(["O'Hare", "absent"]))]);
    assert_eq!(articles.filter_hash(quoted, vec![]).to_a(), [9]);
    let nullable = filter(&[("subtitle", json!(["sub", null]))]);
    assert!(articles.exclude_hash(nullable.clone(), vec![]).to_a().is_empty());
    assert_eq!(articles.filter_hash(nullable, vec![]).to_a().len(), 3);
    let empty = filter(&[("id", json!([]))]);
    assert!(articles.filter_hash(empty.clone(), vec![]).to_a().is_empty());
    assert_eq!(articles.exclude_hash(empty, vec![]).to_a().len(), 3);
    let mut ranked = articles.r#where("rank = ?", vec![0]);
    assert_eq!(ranked.exclude_hash(filter(&[("id", json!(7))]), vec![]).to_a(), [9]);
    assert_eq!(published.to_a().len(), 2);
    assert_eq!(articles.filter_hash(filter(&[("id", json!(13))]), vec![]).first(), None);
}
