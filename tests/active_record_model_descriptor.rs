//! On Ruby the descriptor is the generated model class itself. Exercise
//! both row readers without supplying a second implementation in the test.
#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn the_model_class_hydrates_named_and_positional_rows() {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema.define(version: 1) do
  create_table :entries do |t|
    t.string :title, null: false
    t.string :subtitle
    t.boolean :published, null: false
    t.integer :rank, null: false
  end
end
"#,
        )
        .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\nend\n")
        .write("app/models/article.rb", "class Article < ApplicationRecord\n  self.table_name = 'entries'\nend\n")
        .run_ruby(r#"
rows = ActiveRecord::Relation.new(Article)
model = rows.model
raise "model identity" unless model.equal?(Article) && rows.klass.equal?(model)
raise "table or key" unless model.table_name == "entries" && model.primary_key == "id"
raise "column order" unless model.schema_columns == [:id, :title, :subtitle, :published, :rank]
raise "fresh record" unless model.new.new_record?

def fields(record)
  raise "wrong model" unless record.class == Article
  raise "persistence" unless record.persisted? && !record.new_record?
  [record.id, record.title, record.subtitle, record.published, record.rank]
end

# A named row may arrive in a different order from the schema.
draft = [7, "draft", nil, false, 0]
record = model.instantiate({
  "rank" => 0, "published" => false, "subtitle" => nil, "title" => "draft", "id" => 7
})
raise "named row" unless fields(record) == draft

Db.exec("INSERT INTO entries (id, title, subtitle, published, rank)
         VALUES (7, 'draft', NULL, 0, 0), (8, 'post', 'sub', 1, 2)")
loaded = model._hydrate_all("SELECT #{model._columns_sql} FROM #{model._table_sql} ORDER BY id")
raise "statement rows" unless loaded.map { |r| fields(r) } == [draft, [8, "post", "sub", true, 2]]
raise "first" unless fields(rows.where(id: 7).first) == draft
raise "miss" unless rows.where(id: 9).first.nil?
"#)
        .assert_passes();
}
