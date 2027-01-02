impl<M> ModelDescriptor<M> {
    fn preload_associations(&self, rows: Vec<M>, names: Vec<String>) -> Vec<M> {
        (self.preload.unwrap())(rows, names)
    }
}

#[derive(Clone, Default)]
struct Entry {
    id: i64,
    title: String,
    rank: i64,
    notes: Vec<i64>,
}

fn entries() -> Relation<Entry> {
    Relation::new(ModelDescriptor {
        key: "id",
        // Keep each row in one SQLite CLI cell even when the title contains a separator.
        columns: Some("json_array(id, title, rank)"),
        hydrate: Some(|sql| {
            cells(sql)
                .into_iter()
                .map(|row| {
                    let (id, title, rank) = serde_json::from_str(&row).unwrap();
                    Entry { id, title, rank, ..Default::default() }
                })
                .collect()
        }),
        preload: Some(|mut rows: Vec<Entry>, names| {
            assert_eq!(names, ["notes"]);
            assert_eq!(rows.len(), 1);
            let owner = &mut rows[0];
            owner.notes = read(format!(
                "SELECT id FROM notes WHERE entry_id = {}",
                owner.id
            ));
            rows
        }),
        build: Some(|attrs| Entry {
            title: attrs["title"].as_str().unwrap().to_owned(),
            rank: attrs["rank"].as_i64().unwrap(),
            ..Default::default()
        }),
        persist: Some(|mut row| {
            row.id = read(format!(
                "INSERT INTO entries(title, published, rank) VALUES ({}, 1, {}) RETURNING id",
                ActiveRecord::adapter().escape_value(row.title.as_str()),
                row.rank
            ))[0];
            row
        }),
    })
}

#[test]
fn collection_records() {
    read(
        "CREATE TABLE notes (id INTEGER PRIMARY KEY, entry_id INTEGER);
          INSERT INTO notes VALUES (1, 8), (2, 7)"
            .into(),
    );
    let mut entries = entries();
    let mut page = entries.order_sql("id DESC").limit(1);
    let mut loaded = page.includes(vec!["notes".into()]);
    assert_eq!(loaded.to_a()[0].notes, [1]);
    assert_eq!(page.preload(vec!["notes".into()]).to_a()[0].notes, [1]);
    read("DELETE FROM notes".into());
    assert_eq!(loaded.to_a()[0].notes, [1]);
    assert!(page.to_a()[0].notes.is_empty());

    assert!(
        page.limit(0)
            .includes(vec!["notes".into()])
            .to_a()
            .is_empty()
    );
}
