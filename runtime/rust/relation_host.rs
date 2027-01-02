// SQLite host for the typed read. The model lowerer already supplies
// projection order, the table name and the matching statement reader.
use crate::db::Db;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub struct ModelDescriptor<M> {
    table: String,
    columns: String,
    read: Option<fn(&str) -> Vec<M>>,
}

impl<M> ModelDescriptor<M> {
    // RelationCalls only binds models with a single integer id key.
    fn primary_key(&self) -> String {
        "id".into()
    }
    fn _table_sql(&self) -> String {
        self.table.clone()
    }
    fn _columns_sql(&self) -> String {
        self.columns.clone()
    }
    fn _hydrate_all(&self, sql: String) -> Vec<M> {
        self.read.expect("missing model descriptor")(&sql)
    }
}

struct ActiveRecord;
impl ActiveRecord {
    fn adapter() -> Self {
        Self
    }
    fn escape_value(&self, value: impl Into<Value>) -> String {
        match value.into() {
            Value::String(s) => Db::escape_string(&s),
            Value::Bool(v) => Db::escape_bool(v),
            Value::Number(v) => Db::escape_int(v.as_i64().expect("expected an integer")),
            _ => panic!("expected a non-null scalar"),
        }
    }
    fn quote_column_name(&self, name: String) -> String {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

fn conditions<K: ToString, V: Into<Value>>(map: HashMap<K, V>) -> HashMap<String, Value> {
    map.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect()
}

impl<M: Clone> Relation<M> {
    pub fn r#where<K: ToString, V: Into<Value>>(&mut self, map: HashMap<K, V>) -> Self {
        self.filter_hash(conditions(map), vec![])
    }
    pub fn where_not<K: ToString, V: Into<Value>>(&mut self, map: HashMap<K, V>) -> Self {
        self.exclude_hash(conditions(map), vec![])
    }
}

macro_rules! bind_model {
    ($model:ty) => {
        impl $model {
            fn _shared_relation() -> Relation<Self> {
                Relation::new(ModelDescriptor {
                    table: Self::_table_sql(),
                    columns: Self::_columns_sql(),
                    read: Some(Self::_hydrate_all),
                })
            }
            pub fn where_sql(condition: &str, args: Vec<i64>) -> Relation<Self> {
                Self::_shared_relation().where_sql(condition, args)
            }
            pub fn r#where<K: ToString, V: Into<Value>>(map: HashMap<K, V>) -> Relation<Self> {
                Self::_shared_relation().r#where(map)
            }
            pub fn where_not<K: ToString, V: Into<Value>>(map: HashMap<K, V>) -> Relation<Self> {
                Self::_shared_relation().where_not(map)
            }
        }
    };
}
