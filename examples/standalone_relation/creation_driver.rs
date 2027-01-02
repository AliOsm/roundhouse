use hash_ext::merge_attrs;

impl<M> ModelDescriptor<M> {
    fn build(&self, attrs: HashMap<String, Value>) -> M {
        (self.build.unwrap())(attrs)
    }

    fn persist(&self, record: M) -> M {
        (self.persist.unwrap())(record)
    }
}

#[test]
fn scoped_creation() {
    let mut entries = entries();
    let mut ranked = entries.filter_hash(HashMap::from([("rank".into(), json!(42))]), vec![]);
    let mut scoped = ranked.filter_hash(HashMap::from([("title".into(), json!("O'Hare"))]), vec![]);
    assert_eq!(scoped.scope_attributes()["title"], json!("O'Hare"));
    assert!(!ranked.scope_attributes().contains_key("title"));
    let created = scoped.first_or_create();
    assert_eq!(created.id, 9);
    assert_eq!(created.title, "O'Hare");
    let found = scoped.first_or_create();
    assert_eq!(found.id, created.id);
    assert_eq!(found.title, created.title);
    assert_eq!(found.rank, 42);
    assert_eq!(read("SELECT id FROM entries WHERE rank=42".into()), [9]);
}
