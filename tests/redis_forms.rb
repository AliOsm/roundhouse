# frozen_string_literal: true
# What an app asks of `Redis`, form by form; `redis_forms.expected` is what redis-rb 5.4.1 answered over Redis 8.
# REDIS_URL names a scratch database, which is emptied.
require "redis"

$stdout.sync = true
URL = ENV.fetch("REDIS_URL")
PORT = (URL[/:(\d+)\//, 1] || 6379).to_i
DB = URL[/\d+\z/].to_i

def show(label, value)
  puts "#{label}: #{value.inspect}"
end

# What is left of a multiple of ten, however long the run took to ask.
def secs(ttl)
  ttl > 0 ? (ttl + 9) / 10 * 10 : ttl
end

def raised(label)
  yield
  puts "#{label}: nothing raised"
rescue Redis::BaseError => e
  puts "#{label}: #{e.class}: #{e.message.lines.first.to_s.chomp.sub(URL, "URL")}"
rescue ArgumentError, TypeError => e
  puts "#{label}: #{e.class}"
end

redis = Redis.new(url: URL)
show "ping", [redis.ping, redis.ping("hi"), redis.echo("there")]
show "flushdb", redis.flushdb

# Strings.
show "set", redis.set("a", "1")
show "set an Integer", [redis.set("n", 5), redis.get("n")]
show "set a Symbol", [redis.set(:sym, :value), redis.get("sym")]
show "set a Float", [redis.set("f", 1.5), redis.get(:f)]
show "get nothing", redis.get("none")
show "set ex", [redis.set("t", "x", ex: 100), secs(redis.ttl("t"))]
show "set px", [redis.set("tp", "x", px: 100_000), secs(redis.ttl("tp")), redis.pttl("tp") > 90_000]
show "set nx", [redis.set("nx", "1", nx: true), redis.set("nx", "2", nx: true), redis.get("nx")]
show "set nx ex", [redis.set("nxe", "1", nx: true, ex: 50), redis.set("nxe", "2", nx: true, ex: 50), secs(redis.ttl("nxe"))]
show "set xx", [redis.set("xx", "1", xx: true), redis.set("a", "2", xx: true), redis.get("a")]
show "set keepttl", [redis.set("t", "y", keepttl: true), secs(redis.ttl("t"))]
show "set get", redis.set("a", "3", get: true)
show "setex", [redis.setex("s", 60, "v"), secs(redis.ttl("s")), redis.psetex("ps", 60_000, "v")]
show "setnx", [redis.setnx("a", "9"), redis.setnx("fresh", "9")]
show "getset", [redis.getset("a", "4"), redis.getset("unset", "4")]
show "getdel", [redis.getdel("a"), redis.getdel("a")]
show "getex", [redis.getex("fresh", ex: 30), secs(redis.ttl("fresh"))]
show "incr", [redis.incr("i"), redis.incr("i"), redis.incrby("i", 10), redis.decr("i"), redis.decrby("i", 5)]
show "incrbyfloat", redis.incrbyfloat("fl", 1.25)
show "append", [redis.append("ap", "ab"), redis.append("ap", "cd"), redis.strlen("ap"), redis.getrange("ap", 1, 2)]
show "mset", [redis.mset("m1", 1, "m2", 2), redis.mget("m1", "m2", "m3"), redis.mget(["m1", "m2"])]
show "mapped", [redis.mapped_mset({ "k1" => 1, "k2" => 2 }), redis.mapped_mget("k1", "k3")]
show "bits", [redis.setbit("b", 7, 1), redis.getbit("b", 7), redis.bitcount("b")]

# Keys.
show "exists", [redis.exists("m1"), redis.exists("m1", "m2", "zz"), redis.exists?("m1"), redis.exists?("zz")]
show "del", [redis.del("m1"), redis.del("m2", "zz"), redis.del(["k1", "k2"]), redis.del([])]
show "unlink", redis.unlink("ap", "fl")
show "expire", [redis.expire("i", 100), redis.expire("zz", 100), secs(redis.ttl("i")), secs(redis.ttl("nx")), secs(redis.ttl("zz"))]
show "expire nx", [redis.expire("i", 50, nx: true), redis.expire("nx", 50, nx: true)]
show "persist", [redis.persist("i"), redis.persist("i")]
show "expireat", [redis.expireat("i", Time.now.to_i + 500), redis.ttl("i") > 400]
show "type", [redis.type("i"), redis.type("zz")]
show "rename", [redis.rename("i", "j"), redis.renamenx("j", "nx"), redis.get("j")]
redis.flushdb
redis.mset("user:1", "a", "user:2", "b", "post:1", "c")
show "keys", [redis.keys.sort, redis.keys("user:*").sort]
show "scan_each", [redis.scan_each(match: "user:*").to_a.sort, redis.scan_each.sort]
found = []
redis.scan_each(match: "post:*", count: 100) { |key| found << key }
show "scan_each with a block", found
cursor, some = redis.scan(0, match: "user:*", count: 1000)
show "scan", [cursor, some.sort]
show "dbsize", redis.dbsize

# Lists.
show "push", [redis.rpush("l", "a"), redis.rpush("l", %w[b c]), redis.lpush("l", "z"), redis.lpushx("nol", "a"), redis.rpushx("l", "d")]
show "lrange", [redis.lrange("l", 0, -1), redis.lrange("l", 1, 2), redis.lrange("nol", 0, -1)]
show "llen", [redis.llen("l"), redis.lindex("l", 0), redis.lindex("l", 50)]
show "pop", [redis.lpop("l"), redis.rpop("l"), redis.lpop("nol"), redis.lpop("l", 2)]
redis.rpush("l", %w[a b a c])
show "lrem", [redis.lrem("l", 0, "a"), redis.lset("l", 0, "B"), redis.linsert("l", :before, "c", "x"), redis.ltrim("l", 0, 1), redis.lrange("l", 0, -1)]
show "rpoplpush", [redis.rpoplpush("l", "l2"), redis.lmove("l", "l2", "LEFT", "RIGHT"), redis.lrange("l2", 0, -1)]
redis.rpush("bl", "x")
show "blpop", [redis.blpop("bl", timeout: 1), redis.brpop("bl", timeout: 0.1), redis.blpop(%w[e1 e2], timeout: 0.1)]

# Sets.
show "sadd", [redis.sadd("s", "a"), redis.sadd("s", "a"), redis.sadd("s", %w[b c]), redis.sadd?("s", "a"), redis.sadd?("s", "d"), redis.sadd("s", 5)]
show "smembers", [redis.smembers("s").sort, redis.smembers("nos")]
show "sismember", [redis.sismember("s", "a"), redis.sismember("s", 5), redis.sismember("s", "q"), redis.smismember("s", "a", "q")]
show "srem", [redis.srem("s", "a"), redis.srem("s", %w[b q]), redis.srem?("s", "q"), redis.srem?("s", 5), redis.scard("s")]
redis.sadd("s2", %w[c x])
show "set algebra", [redis.sinter("s", "s2"), redis.sunion("s", "s2").sort, redis.sdiff("s", "s2"), redis.sinterstore("s3", "s", "s2"), redis.sunionstore("s4", "s", "s2"), redis.sdiffstore("s5", "s", "s2")]
show "spop", [redis.spop("s3"), redis.spop("s3"), redis.srandmember("s5"), redis.srandmember("s4", 10).sort, redis.smove("s", "s2", "d")]
show "sscan_each", redis.sscan_each("s2").to_a.sort

# Hashes.
show "hset", [redis.hset("h", "a", 1), redis.hset("h", "a", 2), redis.hset("h", "b", 3, "c", 4), redis.hset("h", { "d" => 5, e: 6 }), redis.hset("h", f: 7)]
show "hget", [redis.hget("h", "a"), redis.hget("h", :e), redis.hget("h", "zz"), redis.hget("noh", "a")]
show "hgetall", [redis.hgetall("h"), redis.hgetall("noh")]
show "hmget", [redis.hmget("h", "a", "zz"), redis.hmset("h", "g", 8), redis.mapped_hmget("h", "a", "b"), redis.mapped_hmset("h", { "i" => 9 })]
show "hdel", [redis.hdel("h", "a"), redis.hdel("h", "b", "zz"), redis.hdel("h", %w[c d]), redis.hlen("h")]
show "hkeys", [redis.hkeys("h").sort, redis.hvals("h").sort, redis.hexists("h", "e"), redis.hexists("h", "zz"), redis.hsetnx("h", "e", 1)]
show "hincrby", [redis.hincrby("h", "n", 5), redis.hincrby("h", "n", -2), redis.hincrbyfloat("h", "fl", 0.5)]
show "hscan_each", redis.hscan_each("h", match: "n*").to_a

# Sorted sets.
show "zadd", [redis.zadd("z", 1, "a"), redis.zadd("z", 2, "a"), redis.zadd("z", [[3, "b"], [4.5, "c"]]), redis.zadd("z", 9, "d", nx: true), redis.zadd("z", 10, "d", nx: true), redis.zadd("z", 5, "q", xx: true)]
show "zincrby", [redis.zincrby("z", 2, "a"), redis.zadd("z", 1, "a", incr: true), redis.zscore("z", "a"), redis.zscore("z", "zz")]
show "zrange", [redis.zrange("z", 0, -1), redis.zrange("z", 0, 1, with_scores: true), redis.zrange("z", 0, -1, withscores: true).last]
show "zrevrange", [redis.zrevrange("z", 0, 1), redis.zrevrange("z", 0, 0, with_scores: true), redis.zrange("z", 0, 0, rev: true)]
show "zrangebyscore", [redis.zrangebyscore("z", 3, 5), redis.zrangebyscore("z", "-inf", "+inf", limit: [1, 2]), redis.zrangebyscore("z", "(3", "+inf", with_scores: true), redis.zrevrangebyscore("z", "+inf", "-inf", limit: [0, 1])]
show "zrank", [redis.zrank("z", "b"), redis.zrevrank("z", "b"), redis.zrank("z", "zz"), redis.zcard("z"), redis.zcount("z", 3, 5)]
show "zrem", [redis.zrem("z", "b"), redis.zrem("z", "zz"), redis.zrem("z", %w[c zz]), redis.zmscore("z", "a", "zz")]
redis.zadd("zs", [[1, "a"], [2, "b"], [3, "c"], [4, "d"]])
show "ztrim", [redis.zremrangebyscore("zs", "-inf", 1), redis.zremrangebyrank("zs", 0, 0), redis.zrange("zs", 0, -1)]
show "zunionstore", [redis.zunionstore("zu", %w[z zs], aggregate: "max"), redis.zinterstore("zi", %w[z zs]), redis.zrange("zu", 0, -1)]
show "zpop", [redis.zpopmin("zs"), redis.zpopmax("zs"), redis.zpopmin("zs"), redis.zpopmax("zu", 2)]
show "zscan_each", redis.zscan_each("z").to_a

show "pf", [redis.pfadd("pf", "a"), redis.pfadd("pf", %w[a b]), redis.pfcount("pf")]

# Many at once.
show "pipelined", redis.pipelined { |pipe|
  pipe.set("p", "1")
  pipe.incr("p")
  pipe.get("p")
  pipe.get("none")
  pipe.expire("p", 10)
  pipe.sadd("ps", %w[a b])
  pipe.smembers("nos")
  pipe.hset("ph", "a", 1)
  pipe.hgetall("ph")
  pipe.exists?("p")
  pipe.zadd("pz", 1, "a")
  pipe.zrange("pz", 0, -1, with_scores: true)
  pipe.setnx("p", 1)
}
show "nothing pipelined", redis.pipelined { |pipe| pipe }
show "multi", redis.multi { |tx|
  tx.incr("p")
  tx.del("ps", "ph")
  tx.zscore("pz", "a")
}
later = nil
redis.pipelined { |pipe| later = pipe.incr("fut") }
show "a future", later.value
show "nothing to add", [redis.zadd("zn", []), redis.zrem("zn", []), redis.pipelined { |pipe| pipe.zadd("zn", []) }]
redis.zadd("zn", [[1, "a"], [2, "b"]])
show "pop one", [redis.zpopmin("zn", 1), redis.zpopmax("zn", 1), redis.zpopmin("zn", 1), redis.zpopmin("zn", 2)]
show "an error within", redis.eval("return {1, redis.error_reply('ERR nested')}").map { |one| one.to_s }
show "commandstats", redis.info("commandstats")["get"].keys.first(2)
redis.rpush("lo", [1, 2])
show "options in place", [redis.blpop("lo", { timeout: 1 }), redis.blpop(["lo"], { timeout: 1 }), redis.blpop("lo", { timeout: 0.1 })]
before = nil
raised("refused in a transaction") do
  redis.multi do |tx|
    before = tx.incr("fut2")
    tx.lpush("fut2", "x")
  end
end
show "the future before it", before.value
got = nil
show "a transaction in a pipeline", redis.pipelined { |pipe|
  pipe.multi { |tx|
    got = tx.get("p")
    tx.incr("fut")
  }
  pipe.get("p")
}
show "its future", got.value
counted = Redis.new(url: URL)
counted.set("n", 0)
adders = 2.times.map do
  Thread.new do
    5.times do
      counted.watch("n") do
        n = counted.get("n").to_i
        sleep(0.001)
        counted.multi { |tx| tx.set("n", n + 1) }
      end
    end
  end
end
adders.each(&:join)
show "watched by two threads", counted.get("n")
watched = redis.watch("p") do
  redis.multi { |tx| tx.set("p", "w") }
end
show "watch", watched
show "call", [redis.call("SET", "c", 1), redis.call("GET", "c"), redis.call("LRANGE", "none", 0, -1)]
show "eval", [redis.eval("return {KEYS[1], ARGV[1], 3}", ["k"], ["a"]), redis.eval("return redis.call('get', KEYS[1])", keys: ["c"]), redis.eval("return nil")]
sha = redis.script(:load, "return ARGV[1]")
show "evalsha", [sha, redis.evalsha(sha, [], ["x"]), redis.script(:exists, sha)]
show "publish", redis.publish("nobody", "hi")
show "select", [redis.select(DB - 1), redis.get("c"), redis.select(DB), redis.get("c")]
show "bytes", [redis.set("bin", "\xFF\x00a".b), redis.get("bin").bytesize, redis.set("ja", "日本"), redis.get("ja"), redis.get("ja").encoding.to_s]
show "empty", [redis.set("e", ""), redis.get("e")]

# What goes wrong.
raised("a wrong kind") { redis.lpush("c", "x") }
raised("not a number") { redis.incr("ja") }
raised("no such field count") { redis.call("HSET", "h") }
raised("nil") { redis.set("nilv", nil) }
raised("true") { redis.set("truev", true) }
raised("in a pipeline") { redis.pipelined { |pipe| pipe.lpush("c", "x") } }
raised("no number of seconds") { redis.expire("c", "oops") }
raised("no seconds at all") { redis.expire("c", nil) }
raised("no count") { redis.incrby("c", "x") }
show "still there", [redis.expire("c", "100"), secs(redis.ttl("c")), redis.expire("c", 50.7), secs(redis.ttl("c"))]
show "no expiry asked", [redis.set("c", "1", ex: false, nx: false), secs(redis.ttl("c"))]
raised("no script") { redis.evalsha("0" * 40, [], []) }
begin
  Redis.new(url: "redis://localhost:1/0", reconnect_attempts: 0).ping
rescue Redis::CannotConnectError => e
  show "nobody there", [e.class, e.message.end_with?("(redis://localhost:1)")]
end
raised("no answer in time") { Redis.new(url: URL, timeout: 0.2, reconnect_attempts: 0).call("BLPOP", "nolist", 1) && nil }
show "errors", [Redis::CannotConnectError.ancestors.include?(Redis::BaseConnectionError), Redis::TimeoutError.ancestors.include?(Redis::BaseConnectionError), Redis::CommandError.superclass, Redis::BaseError.superclass]

# Connections.
show "db:", Redis.new(host: "127.0.0.1", port: PORT, db: DB).get("ja")
show "a url without a database", Redis.new(url: "redis://localhost:#{PORT}").get("ja")
show "with options", Redis.new(url: URL, timeout: 1, connect_timeout: 1, read_timeout: 1, write_timeout: 1, reconnect_attempts: 2, ssl_params: { verify_mode: 0 }).get("ja")
config = { url: URL, timeout: 2 }
show "a Hash of options", [Redis.new(config).get("ja"), Redis.new(**config).get("ja")]
show "with", redis.with { |conn| conn.get("ja") }
lazy = Redis.new(url: "redis://localhost:1")
show "made before it connects", lazy.class
redis.close
show "after close", redis.get("ja")
redis.select(DB - 1)
redis.close
show "the database it was made with", redis.get("ja")
ENV["REDIS_URL"] = "redis://localhost:1/3"
show "a port given", Redis.new(port: PORT, db: DB).get("ja")
ENV["REDIS_URL"] = URL
show "from the environment", Redis.new.get("ja")
stuck = Redis.new(url: URL)
popper = Thread.new { stuck.blpop("nolist", timeout: 5) }
sleep(0.2)
popper.kill
popper.join
show "after a killed thread", stuck.get("ja")
other = Redis.new(url: URL)
me = redis.call("CLIENT", "ID")
show "killed by the server", [other.call("CLIENT", "KILL", "ID", me), redis.get("ja"), redis.call("CLIENT", "ID") == me]

# Pub/sub.
heard = []
sender = Thread.new do
  tell = Redis.new(url: URL)
  sleep(0.01) until tell.publish("news", "one") > 0
  tell.publish("more", "two")
  tell.publish("news", "stop")
end
redis.subscribe("news", "more") do |on|
  on.subscribe { |channel, count| heard << [:on, channel, count] }
  on.message do |channel, message|
    heard << [channel, message]
    redis.unsubscribe if message == "stop"
  end
end
sender.join
show "subscribe", heard
show "after it", [redis.get("ja"), redis.subscribed?]
patterns = []
sender = Thread.new do
  tell = Redis.new(url: URL)
  sleep(0.01) until tell.publish("room:1", "hi") > 0
end
redis.psubscribe("nobody:*", "room:*") do |on|
  on.pmessage do |pattern, channel, message|
    patterns << [pattern, channel, message]
    redis.punsubscribe
  end
end
sender.join
show "psubscribe", patterns
raised("unsubscribe first") { redis.unsubscribe }

redis.flushdb
puts "done"
