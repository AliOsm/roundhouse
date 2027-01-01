//! `Rails.cache` as solid_cache keeps it: rows of `solid_cache_entries`, in the app's database or in one of the cache's own. What it
//! answers is solid_cache 1.0.10's on Rails 8.1. Shared by `emit_and_run::solid_cache` (ruby) and `spinel_toolchain::solid_cache`.

use super::emit_and_run;

pub const TEST: &str = "test/controllers/caches_controller_test.rb";

const ENVIRONMENT: &str = "Rails.application.configure do\n  config.enable_reloading = false\n  config.eager_load = false\n  config.consider_all_requests_local = true\n  config.action_controller.perform_caching = true\n  config.cache_store = :solid_cache_store\nend\n";
const TABLE: &str = "  create_table \"solid_cache_entries\", force: :cascade do |t|\n    t.binary \"key\", limit: 1024, null: false\n    t.binary \"value\", limit: 536870912, null: false\n    t.datetime \"created_at\", null: false\n    t.integer \"key_hash\", limit: 8, null: false\n    t.integer \"byte_size\", limit: 4, null: false\n    t.index [\"byte_size\"], name: \"index_solid_cache_entries_on_byte_size\"\n    t.index [\"key_hash\", \"byte_size\"], name: \"index_solid_cache_entries_on_key_hash_and_byte_size\"\n    t.index [\"key_hash\"], name: \"index_solid_cache_entries_on_key_hash\", unique: true\n  end\n";

fn base(database: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("config/environments/test.rb", ENVIRONMENT)
        .write("config/cache.yml", &format!("default: &default\n  store_options:\n    max_age: <%= 60.days.to_i %>\n    max_size: <%= 256.megabytes %>\n    namespace: <%= Rails.env %>\n\ndevelopment:\n  <<: *default\ntest:\n{database}  <<: *default\nproduction:\n  <<: *default\n"))
        .write(
            "app/controllers/caches_controller.rb",
            r##"class CachesController < ActionController::Base
  layout false

  def values
    Rails.cache.write("text", "one")
    Rails.cache.write("list", { "a" => [1, nil] })
    Rails.cache.write("at", Time.utc(2026, 1, 2, 3, 4, 5))
    Rails.cache.write("gone", "x", expires_in: 0.01)
    sleep 0.05
    counts = [Rails.cache.increment("n"), Rails.cache.increment("n", 4), Rails.cache.decrement("n")]
    once = [Rails.cache.write("once", "a", unless_exist: true), Rails.cache.write("once", "b", unless_exist: true)]
    render plain: [Rails.cache.read("text"), Rails.cache.read("list").inspect, Rails.cache.read("at").inspect, Rails.cache.read("gone").inspect, counts.inspect, once.inspect].join("|")
  end

  def kept
    render plain: Rails.cache.fetch("kept") { params[:value].to_s }
  end

  def part
    @value = params[:value].to_s
  end
end
"##,
        )
        .write("app/views/caches/part.html.erb", "<% cache \"part\" do %><p><%= @value %></p><% end %>\n")
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            "Rails.application.routes.draw do\n  get \"/caches/values\", to: \"caches#values\"\n  get \"/caches/kept\", to: \"caches#kept\"\n  get \"/caches/part\", to: \"caches#part\"\n",
        )
}

const VALUES: &str = r##"  test "values" do
    get "/caches/values"
    assert_equal 'one|{"a" => [1, nil]}|2026-01-02 03:04:05 UTC|nil|[1, 5, 4]|[true, false]', response.body
  end

  test "what one request keeps another reads" do
    get "/caches/kept", params: { value: "first" }
    get "/caches/kept", params: { value: "second" }
    assert_equal "first", response.body
    get "/caches/part", params: { value: "first" }
    get "/caches/part", params: { value: "second" }
    assert_includes response.body, "<p>first</p>"
  end
"##;

/// The table in the app's own schema.
pub fn app() -> emit_and_run::Overlay {
    base("")
        .edit("db/schema.rb", "  create_table \"articles\"", &format!("{TABLE}\n  create_table \"articles\""))
        .write(
            TEST,
            &format!(
                "require \"test_helper\"\n\nclass CachesControllerTest < ActionDispatch::IntegrationTest\n{VALUES}\n  test \"a row for each key, under the namespace\" do\n    Rails.cache.write(\"row\", \"x\")\n    assert_equal 1, ActiveRecord::Base.connection.select_value(\"SELECT COUNT(*) FROM solid_cache_entries WHERE CAST(key AS TEXT) = 'test:row'\").to_i\n  end\nend\n"
            ),
        )
}

/// A database of the cache's own, which a transaction of the app's leaves alone.
pub fn own_database() -> emit_and_run::Overlay {
    base("  database: cache\n")
        .write("config/database.yml", "default: &default\n  adapter: sqlite3\n  timeout: 5000\n\ndevelopment:\n  <<: *default\n  database: storage/development.sqlite3\n\ntest:\n  primary:\n    <<: *default\n    database: storage/test.sqlite3\n  cache:\n    <<: *default\n    database: storage/test_cache.sqlite3\n    migrations_paths: db/cache_migrate\n")
        .write(
            TEST,
            &format!(
                "require \"test_helper\"\n\nclass CachesControllerTest < ActionDispatch::IntegrationTest\n  self.use_transactional_tests = false\n\n{VALUES}\n  test \"what a rolled back transaction kept stays\" do\n    ActiveRecord::Base.transaction do\n      Rails.cache.write(\"row\", \"x\")\n      raise ActiveRecord::Rollback\n    end\n    assert_equal \"x\", Rails.cache.read(\"row\")\n    db = SQLite3::Database.new(\"storage/test_cache.sqlite3\")\n    assert_equal 1, db.get_first_value(\"SELECT COUNT(*) FROM solid_cache_entries WHERE CAST(key AS TEXT) = 'test:row'\")\n    db.close\n  end\nend\n"
            ),
        )
}
