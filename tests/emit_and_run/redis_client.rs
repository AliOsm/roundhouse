//! An app's own `Redis`: the gem on the Ruby family, `runtime/gems/redis` over spinel-redis on Spinel.

use super::emit_and_run::{Overlay, real_blog};
use roundhouse::project::BuildTarget;

fn read(tree: &std::path::Path, path: &str) -> String {
    std::fs::read_to_string(tree.join(path)).expect(path)
}

fn locked() -> Overlay {
    real_blog()
        .edit("Gemfile.lock", "  specs:\n", "  specs:\n    redis (5.4.1)\n      redis-client (>= 0.22.0)\n    redis-client (0.25.2)\n      connection_pool\n")
}

fn app(body: &str) -> Overlay {
    locked()
        .write("app/models/counter.rb", &format!("class Counter\n  def self.redis\n    @redis ||= Redis.new(url: ENV.fetch(\"REDIS_URL\", \"redis://localhost:1/1\"), reconnect_attempts: 0)\n  end\n\n{body}end\n"))
}

const FORMS: &str = r#"  def self.hit(key)
    count = redis.incr(key)
    redis.expire(key, 1.minute) if count == 1
    count > 5
  end

  def self.recent(key)
    redis.zrevrange(key, 0, 9, with_scores: true).map { |id, at| [id.to_i, at.to_i] }
  end

  def self.batch(key)
    redis.pipelined do |pipeline|
      pipeline.hset(key, { "a" => 1 })
      pipeline.hgetall(key)
    end
  end

  def self.listed
    redis.scan_each(match: "user:*").map(&:upcase) + redis.smembers("ids").map(&:to_s)
  end

  def self.up?
    redis.ping == "PONG"
  rescue Redis::CannotConnectError => e
    Rails.logger.error(e.message)
    false
  end
"#;

#[test]
fn an_apps_redis_calls_are_typed_and_ship_what_runs_them() {
    let (spinel, errors) = app(FORMS).emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(read(&spinel, "spin.toml").contains("spinel-redis"));
    assert!(read(&spinel, "runtime/active_record.rb").contains("gems/redis/redis"));
    let (ruby, errors) = app(FORMS).emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(read(&ruby, "Gemfile").contains("gem \"redis\""));
    assert!(read(&ruby, "runtime/gem_facades.rb").contains("redis"), "nothing requires the gem");
    assert!(!ruby.join("runtime/gems/redis/redis.rb").exists(), "the gem itself answers there");
}

#[test]
fn seeds_alone_may_name_redis() {
    let (spinel, errors) = locked().write("db/seeds.rb", "Redis.new(reconnect_attempts: 0).set(\"a\", 1)\n").emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(spinel.join("runtime/gems/redis/redis.rb").exists());
}

#[test]
fn an_app_that_never_names_redis_ships_none_of_it() {
    let (spinel, _) = real_blog().emit(BuildTarget::Spinel);
    assert!(!spinel.join("runtime/gems/redis/redis.rb").exists());
    assert!(!read(&spinel, "spin.toml").contains("spinel-redis"));
    let (ruby, _) = real_blog().emit(BuildTarget::Ruby);
    assert!(!read(&ruby, "runtime/gem_facades.rb").contains("\"redis\""));
}

#[test]
fn a_command_the_port_lacks_is_reported_on_spinel_and_the_constant_on_another_target() {
    let odd = || app("  def self.odd\n    redis.xadd(\"s\", { a: 1 })\n  end\n\n  def self.fine\n    redis.pipelined { |p| p.incr(\"a\") }.first\n  end\n");
    let (_, errors) = odd().emit(BuildTarget::Spinel);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("`Redis` has no `xadd`"), "{errors:#?}");
    let (_, errors) = odd().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "the gem answers it: {errors:#?}");
    let (_, errors) = app("  def self.odd\n    Redis.incr(\"a\")\n  end\n").emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("has no `incr`")), "a command is an object's: {errors:#?}");
    let (_, errors) = app(FORMS).emit(BuildTarget::Rust);
    assert!(errors.iter().any(|e| e.contains("Redis")), "{errors:#?}");
}

#[test]
fn a_client_an_initializer_makes_is_read_by_the_apps_code() {
    let held = || {
        app("  def self.hit\n    REDIS.incr(\"a\") + $redis.incr(\"b\")\n  end\n")
            .write("config/initializers/redis.rb", "REDIS = Redis.new(url: ENV[\"REDIS_URL\"])\n$redis = Redis.new(url: ENV.fetch(\"REDIS_URL\", \"redis://localhost:6379/1\"))\n")
    };
    for target in [BuildTarget::Ruby, BuildTarget::Jruby, BuildTarget::Spinel] {
        let (_, errors) = held().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:#?}");
    }
}

#[test]
fn a_pool_types_its_block_by_what_it_holds() {
    let pooled = || {
        real_blog()
            .edit("Gemfile.lock", "  specs:\n", "  specs:\n    redis (5.4.1)\n      redis-client (>= 0.22.0)\n    redis-client (0.25.2)\n      connection_pool\n    redis-namespace (1.11.0)\n      redis (>= 4)\n")
            .write("config/initializers/redis.rb", "$store = ConnectionPool.new(size: 5, timeout: 1) do\n  redis = Redis.new(url: ENV.fetch(\"REDIS_URL\", \"redis://localhost:6379/1\"))\n  Redis::Namespace.new(\"store\", redis: redis)\nend\n")
    };
    let store = "class Store\n  def self.get(key)\n    $store.with { |conn| conn.get(key) }\n  end\n\n  def self.pool\n    @pool ||= ConnectionPool.new(size: 2) { Redis.new }\n  end\n\n  def self.odd\n    pool.with { |conn| conn.xadd(\"s\", { a: 1 }) }\n  end\nend\n";
    let fine = store.replace("conn.xadd(\"s\", { a: 1 })", "conn.incr(\"s\")");
    let (spinel, errors) = pooled().write("app/models/store.rb", &fine).emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(read(&spinel, "runtime/active_record.rb").contains("gems/connection_pool/connection_pool"));
    assert!(read(&spinel, "runtime/active_record.rb").contains("gems/redis/namespace"));
    let (ruby, errors) = pooled().write("app/models/store.rb", store).emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let facades = read(&ruby, "runtime/gem_facades.rb");
    assert!(facades.contains("\"redis-namespace\"") && facades.contains("\"connection_pool\""), "{facades}");
    let (_, errors) = pooled().write("app/models/store.rb", store).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("`Redis` has no `xadd`")), "the block's own object is known: {errors:#?}");
}

#[test]
fn a_module_of_the_apps_under_the_gems_class_reopens_it_as_one() {
    let (ruby, errors) = locked()
        .write("lib/redis/keys.rb", "module Redis::Keys\n  LOCK = \"LOCK\".freeze\nend\n")
        .write("app/models/lock.rb", "class Lock\n  def self.key = Redis::Keys::LOCK\nend\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let keys = read(&ruby, "app/models/redis/keys.rb");
    assert!(keys.contains("class Redis\n  module Keys"), "`module Redis` is a TypeError once the gem is loaded:\n{keys}");
}

#[test]
fn a_constant_through_an_include_is_read_under_a_namespace_no_file_declares() {
    real_blog()
        .write("app/models/conv/names.rb", "module Conv::Names\n  LOCK = \"LOCK\".freeze\nend\n")
        .write("app/models/conv/store.rb", "module Conv::Store\n  include Conv::Names\nend\n")
        .write("app/models/conv/keys.rb", "class Conv::Keys\n  def lock = Conv::Store::LOCK\nend\n")
        .write("test/models/conv_keys_test.rb", "require \"test_helper\"\n\nclass ConvKeysTest < ActiveSupport::TestCase\n  test \"the key\" do\n    assert_equal \"LOCK\", Conv::Keys.new.lock\n  end\nend\n")
        .run_test("test/models/conv_keys_test.rb")
        .assert_passes();
}

#[test]
fn an_apps_own_module_of_the_gems_name_stays_a_module() {
    let own = || {
        real_blog()
            .write("app/models/redis.rb", "module Redis\n  def self.fetch = Redis::Keys::LOCK\nend\n")
            .write("app/models/redis/keys.rb", "module Redis::Keys\n  LOCK = \"LOCK\".freeze\nend\n")
    };
    let (spinel, errors) = own().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(!spinel.join("runtime/gems/redis/redis.rb").exists());
    own().run_ruby("puts Redis.fetch\n").assert_passes();
}
