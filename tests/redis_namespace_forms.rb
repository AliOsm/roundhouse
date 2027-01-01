# frozen_string_literal: true
# What an app asks of `Redis::Namespace` and `ConnectionPool`; `redis_namespace_forms.expected` is what redis-namespace 1.11.0,
# connection_pool 3.0.3 and redis-rb 5.4.1 answered over Redis 8. REDIS_URL names a scratch database, which is emptied.
require "redis-namespace"
require "connection_pool"

$stdout.sync = true
URL = ENV.fetch("REDIS_URL")

def show(label, value)
  puts "#{label}: #{value.inspect}"
end

def raised(label)
  yield
  puts "#{label}: nothing raised"
rescue ConnectionPool::Error, ConnectionPool::TimeoutError, ArgumentError, RuntimeError, Redis::BaseError => e
  puts "#{label}: #{e.class}: #{e.message.sub(URL, "URL")}"
end

raw = Redis.new(url: URL)
raw.flushdb
raw.set("outside", "1")
ns = Redis::Namespace.new("ns", redis: raw, warning: false)

ns.set("a", 1)
ns.set("b", 2, ex: 100)
show "keys", [raw.keys.sort, ns.keys.sort, ns.keys("a*")]
show "many", [ns.mget("a", "b", "c"), ns.mapped_mget("a", "b"), ns.exists?("a"), ns.exists("a", "b", "c")]
show "mset", [ns.mset("p", 1, "q", 2), ns.mapped_mset("r" => 1), ns.msetnx("p", 1, "zz", 2), raw.mget("ns:p", "ns:q", "ns:r")]
show "rename", [ns.rename("r", "s"), raw.exists?("ns:s"), ns.renamenx("s", "p")]
show "expiry", [ns.setex("e", 100, "x"), ns.ttl("e") > 90, ns.expire("a", 50), ns.persist("a"), ns.ttl("a")]
show "counting", [ns.incr("n"), ns.incrby("n", 5), ns.decr("n"), ns.incrbyfloat("fl", 1.5)]
later = nil
show "multi", ns.multi { |tx|
  later = tx.get("a")
  tx.incr("b")
}
show "future", later.value
show "pipelined", ns.pipelined { |pipe|
  pipe.hset("h", { "x" => 1 })
  pipe.hgetall("h")
  pipe.del("h")
}
show "watch", ns.watch("a") { ns.multi { |tx| tx.set("a", 5) } }
show "compare and delete", ns.watch("a") { ns.get("a") == "5" ? ns.multi { |tx| tx.del("a") } : ns.unwatch }
show "watch alone", [ns.watch("b"), ns.unwatch]
show "scan", [ns.scan(0, count: 1000).then { |cursor, found| [cursor, found.sort] }, ns.scan_each.to_a.sort, ns.scan_each(match: "b*").to_a]
seen = []
ns.scan_each(match: "p*") { |key| seen << key }
show "scan with a block", seen
ns.rpush("l", [1, 2, 3])
show "lists", [ns.lrange("l", 0, -1), ns.blpop("l", timeout: 1), ns.brpop("none", "l", timeout: 1), ns.rpoplpush("l", "m"), ns.lpop("m"), ns.blpop("l", timeout: 0.1)]
ns.sadd("s1", [1, 2])
ns.sadd("s2", [2, 3])
show "sets", [ns.sinter("s1", "s2"), ns.sunion("s1", "s2").sort, ns.sunionstore("u", "s1", "s2"), raw.scard("ns:u"), ns.smove("s1", "s2", 1), ns.smembers("s2").sort, ns.sscan_each("u").to_a.sort]
ns.zadd("z", [[1, "m"], [2, "n"]])
show "scores", [ns.zunionstore("zu", ["z"], weights: [3]), ns.zinterstore("zi", ["z", "zu"]), raw.zscore("ns:zu", "m"), ns.zrange("z", 0, -1, with_scores: true), ns.zscan_each("z").to_a]
ns.mapped_hmset("mh", { "k" => 1 })
show "hashes", [ns.mapped_hmget("mh", "k", "j"), ns.hscan("mh", 0), ns.hscan_each("mh").to_a]
show "eval", [ns.eval("return {KEYS[1], ARGV[1]}", ["k"], ["v"]), ns.eval("return KEYS", keys: ["k", "j"]), ns.evalsha(ns.script(:load, "return KEYS[1]"), ["k"])]
show "publish", ns.publish("c", "m")
show "ping", [ns.ping, ns.echo("x"), ns.type("n"), ns.del("n", "nothing"), ns.del]
inner = Redis::Namespace.new("in", redis: ns)
inner.set("k", 1)
show "within another", [raw.get("ns:in:k"), inner.full_namespace, inner.keys, inner.multi { |tx| tx.get("k") }]
show "named", [ns.namespace, ns.full_namespace, ns.inspect.sub(URL, "URL"), ns.connection[:namespace], ns.warning?, ns.connected?]
tenant = "t1"
named = Redis::Namespace.new(-> { tenant }, redis: raw)
named.set("x", 1)
tenant = "t2"
named.set("x", 2)
show "a name that changes", raw.mget("t1:x", "t2:x")
show "a Symbol", [Redis::Namespace.new(:sym, redis: raw).set("k", 1), raw.get("sym:k")]
show "as it is", [ns.getdel("outside"), raw.get("outside"), ns.dbsize == raw.dbsize]
ns.rpush("popq", ["1", "2"])
show "a hash of options", [ns.blpop("popq", { timeout: 1 }), ns.brpop("popq", { timeout: 1 }), ns.blpop("popq", { timeout: 1 })]
class Tenant
  def call
    "t3"
  end
end
Redis::Namespace.new(Tenant.new, redis: raw).set("x", 3)
show "anything that answers call", raw.getdel("t3:x")
strict = Redis::Namespace.new("ns", redis: raw, deprecations: true)
begin
  strict.flushdb
rescue NoMethodError
  show "strict", raw.dbsize > 0
end
ns.clear
show "clear", [ns.keys, raw.keys.sort]

pool = ConnectionPool.new(size: 1, timeout: 0.1) { Redis::Namespace.new("pool", redis: Redis.new(url: URL)) }
show "pooled", pool.with { |conn| [conn.set("a", 1), conn.get("a"), conn.keys] }
show "the same one within", pool.with { |conn| pool.with { |again| again.equal?(conn) } }
show "counts", [pool.size, pool.available, pool.idle, pool.with { |_conn| [pool.available, pool.idle] }]
show "next", pool.with { |conn| next "early" if conn.get("a") == "1" && conn.exists?("a"); "late" }
def found(pool)
  pool.with { |conn| return conn.get("a") }
end
show "return", [found(pool), pool.available]
raised("a raise") { pool.with { |_conn| raise ArgumentError, "within" } }
show "after a raise", pool.available
show "none left", pool.with { |_conn|
  Thread.new do
    pool.with { |conn| conn.get("a") }
  rescue ConnectionPool::TimeoutError => e
    [e.class, e.message, e.is_a?(Timeout::Error)]
  end.value
}
shared = ConnectionPool.new(size: 2, timeout: 5) { Redis.new(url: URL) }
8.times.map { Thread.new { shared.with { |conn| conn.incr("shared") } } }.each(&:join)
show "threads", [shared.with { |conn| conn.get("shared") }, shared.idle <= 2]
show "by hand", [shared.checkout.get("shared"), shared.checkin]
gone = []
show "discarded", [shared.with { |_conn| shared.discard_current_connection { |conn| gone << conn.ping; raise IOError, "close failed" }; "kept" }, gone, shared.with { |conn| conn.ping }]
child = fork do
  shared.with { |conn| exit!(conn.ping == "PONG" ? 0 : 1) }
end
Process.wait(child)
show "a child", $?.exitstatus
raised("nothing to put back") { shared.checkin }
closed = 0
shared.reload { |conn| closed += 1 if conn.close.nil? }
show "reload", [closed > 0, shared.idle, shared.available, shared.with { |conn| conn.ping }]
shared.shutdown { |conn| conn.close }
raised("shut down") { shared.with { |conn| conn.ping } }
raised("no block") { ConnectionPool.new(size: 1) }
raised("size") { ConnectionPool.new(size: -1) { 1 } }
raised("a block that raises") { ConnectionPool.new(size: 1) { raise "boom" }.with { |_one| 1 } }
words = ConnectionPool.new(size: "2") { +"word" }
show "of anything", [words.size, words.with { |word| word.upcase }, words.then { |word| word.length }]
raw.flushdb
