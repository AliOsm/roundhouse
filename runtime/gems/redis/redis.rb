# frozen_string_literal: true
# redis-rb 5's `Redis` for Spinel, over the spinel-redis package's socket, protocol and pub/sub.
require "redis"

# A reply read as the command's caller expects it.
module RedisReply
  def self.any(r)
    return nil if r.nil_reply?
    return r.int if r.kind == RespValue::INT
    return r.items.map { |item| any(item) } if r.kind == RespValue::ARRAY
    return Redis::CommandError.new(r.str) if r.kind == RespValue::ERROR
    text(r.str)
  end

  # Bulk replies are UTF-8 in redis-rb whatever their bytes are.
  def self.text(s)
    s.dup.force_encoding("UTF-8")
  end

  def self.int(r)
    r.int
  end

  def self.int_or_nil(r)
    r.nil_reply? ? nil : r.int
  end

  def self.bool(r)
    r.int > 0
  end

  def self.str(r)
    text(r.str)
  end

  def self.str_or_nil(r)
    r.nil_reply? ? nil : text(r.str)
  end

  # `SET … NX`: whether it was set.
  def self.stored(r)
    !r.nil_reply?
  end

  def self.number(s)
    return Float::INFINITY if s == "inf" || s == "+inf"
    return -Float::INFINITY if s == "-inf"
    s.to_f
  end

  def self.float(r)
    number(r.str)
  end

  def self.float_or_nil(r)
    r.nil_reply? ? nil : number(r.str)
  end

  def self.strings(r)
    r.items.map { |item| text(item.str) }
  end

  def self.strings_or_nil(r)
    r.nil_reply? ? nil : strings(r)
  end

  def self.maybes(r)
    r.items.map { |item| str_or_nil(item) }
  end

  def self.bools(r)
    r.items.map { |item| item.int > 0 }
  end

  def self.floats(r)
    r.items.map { |item| float_or_nil(item) }
  end

  def self.hash(r)
    out = {}
    items = r.items
    i = 0
    while i + 1 < items.length
      out[text(items[i].str)] = text(items[i + 1].str)
      i += 2
    end
    out
  end

  def self.scores(r)
    out = []
    items = r.items
    i = 0
    while i + 1 < items.length
      out << [text(items[i].str), number(items[i + 1].str)]
      i += 2
    end
    out
  end

  def self.score_or_nil(r)
    scores(r).first
  end

  def self.info(r)
    out = {}
    r.str.split("\r\n").each do |line|
      next if line == "" || line.start_with?("#")
      at = line.index(":")
      out[line[0, at]] = line[(at + 1)..] unless at.nil?
    end
    out
  end

  # `INFO commandstats`: a Hash for each command.
  def self.stats(r)
    out = {}
    info(r).each do |name, line|
      out[name.delete_prefix("cmdstat_")] = line.split(",").to_h { |pair| [pair[0, pair.index("=").to_i], pair[(pair.index("=").to_i + 1)..]] }
    end
    out
  end

  def self.read(r, kind)
    case kind
    when :int then int(r)
    when :int_or_nil then int_or_nil(r)
    when :bool then bool(r)
    when :str then str(r)
    when :str_or_nil then str_or_nil(r)
    when :stored then stored(r)
    when :float then float(r)
    when :float_or_nil then float_or_nil(r)
    when :strings then strings(r)
    when :strings_or_nil then strings_or_nil(r)
    when :maybes then maybes(r)
    when :bools then bools(r)
    when :floats then floats(r)
    when :hash then hash(r)
    when :scores then scores(r)
    when :score_or_nil then score_or_nil(r)
    when :info then info(r)
    when :stats then stats(r)
    else any(r)
    end
  end
end

# A command's arguments, as redis-rb flattens and writes them.
module RedisArgs
  # As `Integer(value)`, which refuses "oops" and nil: EXPIRE with 0 would delete the key.
  def self.int(value)
    raise TypeError, "can't convert nil into Integer" if value.nil?
    return Integer(value).to_s if value.is_a?(String)
    value.to_i.to_s
  end

  def self.float(value)
    raise TypeError, "can't convert nil into Float" if value.nil?
    return Float(value).to_s if value.is_a?(String)
    value.to_f.to_s
  end

  def self.add(argv, value)
    if value.is_a?(Array)
      value.each { |one| add(argv, one) }
    elsif value.is_a?(Hash)
      value.each do |key, one|
        argv << key.to_s
        argv << one.to_s
      end
    else
      argv << value.to_s
    end
    argv
  end

  def self.of(name, rest)
    add([name], rest)
  end

  def self.set(key, value, ex, px, exat, pxat, nx, xx, keepttl, get)
    argv = ["SET", key.to_s, value.to_s]
    argv << "EX" << RedisArgs.int(ex) if ex
    argv << "PX" << RedisArgs.int(px) if px
    argv << "EXAT" << RedisArgs.int(exat) if exat
    argv << "PXAT" << RedisArgs.int(pxat) if pxat
    argv << "NX" if nx
    argv << "XX" if xx
    argv << "KEEPTTL" if keepttl
    argv << "GET" if get
    argv
  end

  def self.expire(name, key, time, nx, xx, gt, lt)
    argv = [name, key.to_s, RedisArgs.int(time)]
    argv << "NX" if nx
    argv << "XX" if xx
    argv << "GT" if gt
    argv << "LT" if lt
    argv
  end

  # A score and a member, or pairs of them.
  def self.zadd(key, args, nx, xx, lt, gt, ch, incr)
    argv = ["ZADD", key.to_s]
    argv << "NX" if nx
    argv << "XX" if xx
    argv << "LT" if lt
    argv << "GT" if gt
    argv << "CH" if ch
    argv << "INCR" if incr
    add(argv, args)
  end

  def self.store(name, destination, keys, weights, aggregate)
    list = add([], keys)
    argv = [name, destination.to_s, list.length.to_s] + list
    unless weights.nil?
      argv << "WEIGHTS"
      add(argv, weights)
    end
    argv << "AGGREGATE" << aggregate.to_s unless aggregate.nil?
    argv
  end

  def self.scan(argv, match, count, type)
    argv << "MATCH" << match.to_s unless match.nil?
    argv << "COUNT" << count.to_s unless count.nil?
    argv << "TYPE" << type.to_s unless type.nil?
    argv
  end

  def self.by_score(name, key, first, last, with_scores, limit)
    argv = [name, key.to_s, first.to_s, last.to_s]
    argv << "WITHSCORES" if with_scores
    unless limit.nil?
      argv << "LIMIT"
      add(argv, limit)
    end
    argv
  end

  def self.script(name, script, args, keys, argv)
    given_keys = keys.nil? ? (args.length > 0 ? args[0] : []) : keys
    given_args = argv.nil? ? (args.length > 1 ? args[1] : []) : argv
    list = add([], given_keys)
    add([name, script.to_s, list.length.to_s] + list, given_args)
  end
end

# The commands, for the client and for a pipeline: `reply(argv, kind)` runs one, or queues it.
module RedisCommands
  def call(*command)
    reply(RedisArgs.add([], command), :any)
  end

  def ping(message = nil)
    reply(message.nil? ? ["PING"] : ["PING", message.to_s], :str)
  end

  def echo(value)
    reply(["ECHO", value.to_s], :str)
  end

  def select(db)
    reply(["SELECT", db.to_s], :str)
  end

  def flushdb(options = nil)
    reply(options && options[:async] ? ["FLUSHDB", "ASYNC"] : ["FLUSHDB"], :str)
  end

  def flushall(options = nil)
    reply(options && options[:async] ? ["FLUSHALL", "ASYNC"] : ["FLUSHALL"], :str)
  end

  def dbsize
    reply(["DBSIZE"], :int)
  end

  def info(section = nil)
    return reply(["INFO"], :info) if section.nil?
    reply(["INFO", section.to_s], section.to_s == "commandstats" ? :stats : :info)
  end

  def set(key, value, ex: nil, px: nil, exat: nil, pxat: nil, nx: nil, xx: nil, keepttl: nil, get: nil)
    argv = RedisArgs.set(key, value, ex, px, exat, pxat, nx, xx, keepttl, get)
    return reply(argv, :str_or_nil) if get
    reply(argv, nx || xx ? :stored : :str)
  end

  def get(key)
    reply(["GET", key.to_s], :str_or_nil)
  end

  def setex(key, ttl, value)
    reply(["SETEX", key.to_s, RedisArgs.int(ttl), value.to_s], :str)
  end

  def psetex(key, ttl, value)
    reply(["PSETEX", key.to_s, RedisArgs.int(ttl), value.to_s], :str)
  end

  def setnx(key, value)
    reply(["SETNX", key.to_s, value.to_s], :bool)
  end

  def getset(key, value)
    reply(["GETSET", key.to_s, value.to_s], :str_or_nil)
  end

  def getdel(key)
    reply(["GETDEL", key.to_s], :str_or_nil)
  end

  def getex(key, ex: nil, px: nil, exat: nil, pxat: nil, persist: false)
    argv = ["GETEX", key.to_s]
    argv << "EX" << RedisArgs.int(ex) if ex
    argv << "PX" << RedisArgs.int(px) if px
    argv << "EXAT" << RedisArgs.int(exat) if exat
    argv << "PXAT" << RedisArgs.int(pxat) if pxat
    argv << "PERSIST" if persist
    reply(argv, :str_or_nil)
  end

  def incr(key)
    reply(["INCR", key.to_s], :int)
  end

  def incrby(key, by)
    reply(["INCRBY", key.to_s, RedisArgs.int(by)], :int)
  end

  def incrbyfloat(key, by)
    reply(["INCRBYFLOAT", key.to_s, RedisArgs.float(by)], :float)
  end

  def decr(key)
    reply(["DECR", key.to_s], :int)
  end

  def decrby(key, by)
    reply(["DECRBY", key.to_s, RedisArgs.int(by)], :int)
  end

  def append(key, value)
    reply(["APPEND", key.to_s, value.to_s], :int)
  end

  def strlen(key)
    reply(["STRLEN", key.to_s], :int)
  end

  def getrange(key, first, last)
    reply(["GETRANGE", key.to_s, RedisArgs.int(first), RedisArgs.int(last)], :str)
  end

  def setrange(key, offset, value)
    reply(["SETRANGE", key.to_s, RedisArgs.int(offset), value.to_s], :int)
  end

  def mset(*args)
    reply(RedisArgs.of("MSET", args), :str)
  end

  def mapped_mset(hash)
    reply(RedisArgs.of("MSET", hash), :str)
  end

  def msetnx(*args)
    reply(RedisArgs.of("MSETNX", args), :bool)
  end

  def mget(*keys)
    reply(RedisArgs.of("MGET", keys), :maybes)
  end

  def setbit(key, offset, value)
    reply(["SETBIT", key.to_s, RedisArgs.int(offset), RedisArgs.int(value)], :int)
  end

  def getbit(key, offset)
    reply(["GETBIT", key.to_s, RedisArgs.int(offset)], :int)
  end

  def bitcount(key, first = 0, last = -1)
    reply(["BITCOUNT", key.to_s, first.to_s, last.to_s], :int)
  end

  def del(*keys)
    argv = RedisArgs.of("DEL", keys)
    return 0 if argv.length == 1
    reply(argv, :int)
  end

  def unlink(*keys)
    reply(RedisArgs.of("UNLINK", keys), :int)
  end

  def exists(*keys)
    reply(RedisArgs.of("EXISTS", keys), :int)
  end

  def exists?(*keys)
    reply(RedisArgs.of("EXISTS", keys), :bool)
  end

  def expire(key, seconds, nx: nil, xx: nil, gt: nil, lt: nil)
    reply(RedisArgs.expire("EXPIRE", key, seconds, nx, xx, gt, lt), :bool)
  end

  def pexpire(key, milliseconds, nx: nil, xx: nil, gt: nil, lt: nil)
    reply(RedisArgs.expire("PEXPIRE", key, milliseconds, nx, xx, gt, lt), :bool)
  end

  def expireat(key, time, nx: nil, xx: nil, gt: nil, lt: nil)
    reply(RedisArgs.expire("EXPIREAT", key, time, nx, xx, gt, lt), :bool)
  end

  def persist(key)
    reply(["PERSIST", key.to_s], :bool)
  end

  def ttl(key)
    reply(["TTL", key.to_s], :int)
  end

  def pttl(key)
    reply(["PTTL", key.to_s], :int)
  end

  def type(key)
    reply(["TYPE", key.to_s], :str)
  end

  def rename(from, to)
    reply(["RENAME", from.to_s, to.to_s], :str)
  end

  def renamenx(from, to)
    reply(["RENAMENX", from.to_s, to.to_s], :bool)
  end

  def keys(pattern = "*")
    reply(["KEYS", pattern.to_s], :strings)
  end

  def randomkey
    reply(["RANDOMKEY"], :str_or_nil)
  end

  def lpush(key, value)
    reply(RedisArgs.of("LPUSH", [key, value]), :int)
  end

  def rpush(key, value)
    reply(RedisArgs.of("RPUSH", [key, value]), :int)
  end

  def lpushx(key, value)
    reply(RedisArgs.of("LPUSHX", [key, value]), :int)
  end

  def rpushx(key, value)
    reply(RedisArgs.of("RPUSHX", [key, value]), :int)
  end

  def lpop(key, count = nil)
    return reply(["LPOP", key.to_s], :str_or_nil) if count.nil?
    reply(["LPOP", key.to_s, RedisArgs.int(count)], :strings_or_nil)
  end

  def rpop(key, count = nil)
    return reply(["RPOP", key.to_s], :str_or_nil) if count.nil?
    reply(["RPOP", key.to_s, RedisArgs.int(count)], :strings_or_nil)
  end

  def llen(key)
    reply(["LLEN", key.to_s], :int)
  end

  def lindex(key, index)
    reply(["LINDEX", key.to_s, RedisArgs.int(index)], :str_or_nil)
  end

  def lrange(key, first, last)
    reply(["LRANGE", key.to_s, RedisArgs.int(first), RedisArgs.int(last)], :strings)
  end

  def ltrim(key, first, last)
    reply(["LTRIM", key.to_s, RedisArgs.int(first), RedisArgs.int(last)], :str)
  end

  def lrem(key, count, value)
    reply(["LREM", key.to_s, RedisArgs.int(count), value.to_s], :int)
  end

  def lset(key, index, value)
    reply(["LSET", key.to_s, RedisArgs.int(index), value.to_s], :str)
  end

  def linsert(key, where, pivot, value)
    reply(["LINSERT", key.to_s, where.to_s, pivot.to_s, value.to_s], :int)
  end

  def rpoplpush(from, to)
    reply(["RPOPLPUSH", from.to_s, to.to_s], :str_or_nil)
  end

  def lmove(from, to, where_from, where_to)
    reply(["LMOVE", from.to_s, to.to_s, where_from.to_s.upcase, where_to.to_s.upcase], :str_or_nil)
  end

  def sadd(key, *members)
    reply(RedisArgs.of("SADD", [key, members]), :int)
  end

  def sadd?(key, *members)
    reply(RedisArgs.of("SADD", [key, members]), :bool)
  end

  def srem(key, *members)
    reply(RedisArgs.of("SREM", [key, members]), :int)
  end

  def srem?(key, *members)
    reply(RedisArgs.of("SREM", [key, members]), :bool)
  end

  def smembers(key)
    reply(["SMEMBERS", key.to_s], :strings)
  end

  def sismember(key, member)
    reply(["SISMEMBER", key.to_s, member.to_s], :bool)
  end

  def smismember(key, *members)
    reply(RedisArgs.of("SMISMEMBER", [key, members]), :bools)
  end

  def scard(key)
    reply(["SCARD", key.to_s], :int)
  end

  def spop(key, count = nil)
    return reply(["SPOP", key.to_s], :str_or_nil) if count.nil?
    reply(["SPOP", key.to_s, RedisArgs.int(count)], :strings)
  end

  def srandmember(key, count = nil)
    return reply(["SRANDMEMBER", key.to_s], :str_or_nil) if count.nil?
    reply(["SRANDMEMBER", key.to_s, RedisArgs.int(count)], :strings)
  end

  def smove(from, to, member)
    reply(["SMOVE", from.to_s, to.to_s, member.to_s], :bool)
  end

  def sinter(*keys)
    reply(RedisArgs.of("SINTER", keys), :strings)
  end

  def sunion(*keys)
    reply(RedisArgs.of("SUNION", keys), :strings)
  end

  def sdiff(*keys)
    reply(RedisArgs.of("SDIFF", keys), :strings)
  end

  def sinterstore(destination, *keys)
    reply(RedisArgs.of("SINTERSTORE", [destination, keys]), :int)
  end

  def sunionstore(destination, *keys)
    reply(RedisArgs.of("SUNIONSTORE", [destination, keys]), :int)
  end

  def sdiffstore(destination, *keys)
    reply(RedisArgs.of("SDIFFSTORE", [destination, keys]), :int)
  end

  def hset(key, *attrs)
    reply(RedisArgs.of("HSET", [key, attrs]), :int)
  end

  def hsetnx(key, field, value)
    reply(["HSETNX", key.to_s, field.to_s, value.to_s], :bool)
  end

  def hmset(key, *attrs)
    reply(RedisArgs.of("HMSET", [key, attrs]), :str)
  end

  def mapped_hmset(key, hash)
    reply(RedisArgs.of("HMSET", [key, hash]), :str)
  end

  def hget(key, field)
    reply(["HGET", key.to_s, field.to_s], :str_or_nil)
  end

  def hmget(key, *fields)
    reply(RedisArgs.of("HMGET", [key, fields]), :maybes)
  end

  def hgetall(key)
    reply(["HGETALL", key.to_s], :hash)
  end

  def hdel(key, *fields)
    reply(RedisArgs.of("HDEL", [key, fields]), :int)
  end

  def hlen(key)
    reply(["HLEN", key.to_s], :int)
  end

  def hkeys(key)
    reply(["HKEYS", key.to_s], :strings)
  end

  def hvals(key)
    reply(["HVALS", key.to_s], :strings)
  end

  def hexists(key, field)
    reply(["HEXISTS", key.to_s, field.to_s], :bool)
  end

  def hincrby(key, field, by)
    reply(["HINCRBY", key.to_s, field.to_s, RedisArgs.int(by)], :int)
  end

  def hincrbyfloat(key, field, by)
    reply(["HINCRBYFLOAT", key.to_s, field.to_s, RedisArgs.float(by)], :float)
  end

  def zadd(key, *args, nx: nil, xx: nil, lt: nil, gt: nil, ch: nil, incr: nil)
    return 0 if args.length == 1 && args[0].is_a?(Array) && args[0].empty?
    argv = RedisArgs.zadd(key, args, nx, xx, lt, gt, ch, incr)
    return reply(argv, :float_or_nil) if incr
    reply(argv, args.length == 1 && args[0].is_a?(Array) ? :int : :bool)
  end

  def zincrby(key, by, member)
    reply(["ZINCRBY", key.to_s, by.to_s, member.to_s], :float)
  end

  def zrem(key, member)
    return 0 if member.is_a?(Array) && member.empty?
    return reply(RedisArgs.of("ZREM", [key, member]), :int) if member.is_a?(Array)
    reply(["ZREM", key.to_s, member.to_s], :bool)
  end

  def zscore(key, member)
    reply(["ZSCORE", key.to_s, member.to_s], :float_or_nil)
  end

  def zmscore(key, *members)
    reply(RedisArgs.of("ZMSCORE", [key, members]), :floats)
  end

  def zcard(key)
    reply(["ZCARD", key.to_s], :int)
  end

  def zcount(key, min, max)
    reply(["ZCOUNT", key.to_s, min.to_s, max.to_s], :int)
  end

  def zrank(key, member)
    reply(["ZRANK", key.to_s, member.to_s], :int_or_nil)
  end

  def zrevrank(key, member)
    reply(["ZREVRANK", key.to_s, member.to_s], :int_or_nil)
  end

  def zrange(key, first, last, byscore: false, by_score: byscore, bylex: false, by_lex: bylex, rev: false, limit: nil, withscores: false, with_scores: withscores)
    argv = ["ZRANGE", key.to_s, first.to_s, last.to_s]
    argv << "BYSCORE" if by_score
    argv << "BYLEX" if by_lex
    argv << "REV" if rev
    unless limit.nil?
      argv << "LIMIT"
      RedisArgs.add(argv, limit)
    end
    argv << "WITHSCORES" if with_scores
    reply(argv, with_scores ? :scores : :strings)
  end

  def zrevrange(key, first, last, withscores: false, with_scores: withscores)
    argv = ["ZREVRANGE", key.to_s, first.to_s, last.to_s]
    argv << "WITHSCORES" if with_scores
    reply(argv, with_scores ? :scores : :strings)
  end

  def zrangebyscore(key, min, max, withscores: false, with_scores: withscores, limit: nil)
    reply(RedisArgs.by_score("ZRANGEBYSCORE", key, min, max, with_scores, limit), with_scores ? :scores : :strings)
  end

  def zrevrangebyscore(key, max, min, withscores: false, with_scores: withscores, limit: nil)
    reply(RedisArgs.by_score("ZREVRANGEBYSCORE", key, max, min, with_scores, limit), with_scores ? :scores : :strings)
  end

  def zremrangebyscore(key, min, max)
    reply(["ZREMRANGEBYSCORE", key.to_s, min.to_s, max.to_s], :int)
  end

  def zremrangebyrank(key, first, last)
    reply(["ZREMRANGEBYRANK", key.to_s, first.to_s, last.to_s], :int)
  end

  def zpopmin(key, count = nil)
    return reply(["ZPOPMIN", key.to_s], :score_or_nil) if count.nil?
    times = RedisArgs.int(count)
    reply(["ZPOPMIN", key.to_s, times], times == "1" ? :score_or_nil : :scores)
  end

  def zpopmax(key, count = nil)
    return reply(["ZPOPMAX", key.to_s], :score_or_nil) if count.nil?
    times = RedisArgs.int(count)
    reply(["ZPOPMAX", key.to_s, times], times == "1" ? :score_or_nil : :scores)
  end

  def zunionstore(destination, keys, weights: nil, aggregate: nil)
    reply(RedisArgs.store("ZUNIONSTORE", destination, keys, weights, aggregate), :int)
  end

  def zinterstore(destination, keys, weights: nil, aggregate: nil)
    reply(RedisArgs.store("ZINTERSTORE", destination, keys, weights, aggregate), :int)
  end

  def pfadd(key, member)
    reply(RedisArgs.of("PFADD", [key, member]), :bool)
  end

  def pfcount(*keys)
    reply(RedisArgs.of("PFCOUNT", keys), :int)
  end

  def publish(channel, message)
    reply(["PUBLISH", channel.to_s, message.to_s], :int)
  end

  def eval(script, *args, keys: nil, argv: nil)
    reply(RedisArgs.script("EVAL", script, args, keys, argv), :any)
  end

  def evalsha(sha, *args, keys: nil, argv: nil)
    reply(RedisArgs.script("EVALSHA", sha, args, keys, argv), :any)
  end
end

class Redis
  class FutureNotReady < RuntimeError
    def initialize
      super("Value will be available once the pipeline executes.")
    end
  end

  class SubscriptionError < BaseError
  end

  # What a command queued in a pipeline answers once the pipeline has run.
  class Future
    attr_reader :argv, :kind

    def initialize(argv, kind)
      @argv = argv
      @kind = kind
      @ready = false
      @value = nil
    end

    def _set(value)
      @value = value
      @ready = true
    end

    def value
      raise FutureNotReady.new unless @ready
      @value
    end
  end

  # EXEC inside a pipeline: its answer is that of each command queued since MULTI.
  class MultiFuture < Future
    attr_reader :inner

    def initialize(inner)
      super(["EXEC"], :any)
      @inner = inner
    end
  end

  class PipelinedConnection
    include RedisCommands

    attr_reader :futures

    def initialize
      @futures = []
    end

    def reply(argv, kind)
      future = Future.new(argv, kind)
      @futures << future
      future
    end

    def pipelined
      yield self
    end

    def multi
      tx = MultiConnection.new
      yield tx
      reply(["MULTI"], :str)
      tx.futures.each { |future| reply(future.argv, :str) }
      done = MultiFuture.new(tx.futures)
      @futures << done
      done
    end
  end

  class MultiConnection < PipelinedConnection
    def multi
      raise BaseError, "Can't nest multi transaction"
    end
  end

  include RedisCommands

  attr_reader :id

  # The package's own takes a host and a port in place, and connects at once.
  def initialize(options = nil, url: nil, host: nil, port: nil, username: nil, password: nil, db: nil, timeout: nil, connect_timeout: nil, read_timeout: nil, write_timeout: nil, reconnect_attempts: 1, id: nil, driver: nil, ssl: false, ssl_params: nil, custom: nil, inherit_socket: false, protocol: 2)
    unless options.nil?
      url = options[:url] if url.nil?
      host = options[:host] if host.nil?
      port = options[:port] if port.nil?
      username = options[:username] if username.nil?
      password = options[:password] if password.nil?
      db = options[:db] if db.nil?
      timeout = options[:timeout] if timeout.nil?
      connect_timeout = options[:connect_timeout] if connect_timeout.nil?
      read_timeout = options[:read_timeout] if read_timeout.nil?
      reconnect_attempts = options[:reconnect_attempts] if options.key?(:reconnect_attempts)
      ssl = options[:ssl] if options.key?(:ssl)
    end
    raise ArgumentError, "redis: TLS is not supported on Spinel" if ssl
    url = ENV["REDIS_URL"] if url.nil? && host.nil? && port.nil?
    from = url.nil? ? RedisURL.new("localhost", 6379, "", "", 0) : RedisURL.parse(url.to_s)
    @host = host.nil? ? from.host : host.to_s
    @port = port.nil? ? from.port : port.to_i
    @username = username.nil? ? from.username : username.to_s
    @password = password.nil? ? from.password : password.to_s
    @db = db.nil? ? from.db : db.to_i
    @timeout = timeout.nil? ? 1.0 : timeout.to_f
    @connect_timeout = connect_timeout.nil? ? @timeout : connect_timeout.to_f
    @read_timeout = read_timeout.nil? ? @timeout : read_timeout.to_f
    @delays = Redis.delays(reconnect_attempts)
    @id = "redis://#{@host}:#{@port}#{"/#{@db}" if @db != 0}"
    @wire = nil
    @watching = false
    @pid = 0
    @subscription = nil
    @lock = Mutex.new
    @holder = nil
  end

  # A count of attempts, or the seconds to wait before each.
  def self.delays(attempts)
    return attempts.map { |delay| delay.to_f } if attempts.is_a?(Array)
    return [] if attempts.nil? || attempts == false
    Array.new(attempts.to_i, 0.0)
  end

  # Held through the block of `watch`, `multi` and `pipelined`, in which the same thread sends more.
  def synchronize
    return yield if @holder.equal?(Thread.current)
    @lock.synchronize do
      @holder = Thread.current
      begin
        yield
      ensure
        @holder = nil
      end
    end
  end

  def reply(argv, kind)
    RedisReply.read(exchange([argv], @read_timeout)[0], kind)
  end

  # Sends the commands in one write and answers what came back, or raises the first refusal.
  def exchange(commands, wait, blocking = false)
    replies = synchronize { attempt(commands, wait, blocking) }
    refused = replies.find { |r| r.kind == RespValue::ERROR }
    raise refusal(refused.str) unless refused.nil?
    replies
  end

  def attempt(commands, wait, blocking = false)
    tried = 0
    begin
      wire = connected
      wire.set_read_timeout(wait)
      wire.round_trip(commands)
    rescue BaseConnectionError => e
      watched = @watching
      drop
      # Never again under WATCH, which the new connection is not, nor for a pop that may have popped.
      if tried >= @delays.length || watched || (blocking && e.is_a?(TimeoutError))
        raise e.class, located(e.is_a?(TimeoutError) ? "Waited #{wait} seconds" : e.message)
      end
      sleep(@delays[tried]) if @delays[tried] > 0
      tried += 1
      retry
    end
  end

  def located(message)
    message.include?("(redis://") ? message : "#{message} (#{@id})"
  end

  def refusal(message)
    text = located(message)
    return WrongTypeError.new(text) if message.start_with?("WRONGTYPE")
    return PermissionError.new(text) if message.start_with?("NOPERM")
    return OutOfMemoryError.new(text) if message.start_with?("OOM")
    return NoScriptError.new(text) if message.start_with?("NOSCRIPT")
    CommandError.new(text)
  end

  # A forked child must not read the replies to its parent's commands.
  def connected
    drop if @pid != Process.pid
    wire = @wire
    # A thread killed between its command and the reply left that reply to be read.
    return wire unless wire.nil? || wire.pending?
    drop
    wire = open_wire
    @wire = wire
    @pid = Process.pid
    wire
  end

  def open_wire
    wire = RedisWire.new(RedisTransport.new(@host, @port, @read_timeout, @connect_timeout))
    hello = []
    hello << (@username == "" ? ["AUTH", @password] : ["AUTH", @username, @password]) if @password != ""
    hello << ["SELECT", @db.to_s] if @db != 0
    begin
      refused = wire.round_trip(hello).find { |r| r.kind == RespValue::ERROR }
      raise CannotConnectError, refused.str unless refused.nil?
    rescue BaseConnectionError
      wire.close
      raise
    end
    wire
  end

  def drop
    wire = @wire
    wire.close unless wire.nil?
    @wire = nil
    @watching = false
  end

  def close
    drop
    active = @subscription
    unless active.nil?
      active.unsubscribe_all
      active.punsubscribe_all
    end
    nil
  end

  def disconnect!
    close
  end

  def connected?
    !@wire.nil?
  end

  def connection
    { host: @host, port: @port, db: @db, id: @id, location: "#{@host}:#{@port}" }
  end

  def inspect
    "#<Redis client v5.4.1 for #{@id}>"
  end

  def with
    yield self
  end

  def dup
    Redis.new(host: @host, port: @port, username: @username, password: @password, db: @db, connect_timeout: @connect_timeout, read_timeout: @read_timeout, timeout: @timeout, reconnect_attempts: @delays)
  end

  def pipelined(exception: true)
    synchronize do
      pipe = PipelinedConnection.new
      yield pipe
      futures = pipe.futures
      futures.empty? ? [] : settle(futures, attempt(futures.map { |future| future.argv }, @read_timeout), exception)
    end
  end

  def multi
    synchronize do
      tx = MultiConnection.new
      yield tx
      tx.futures.empty? ? [] : transact(tx.futures)
    end
  end

  def transact(futures)
    commands = [["MULTI"]]
    futures.each { |future| commands << future.argv }
    commands << ["EXEC"]
    replies = attempt(commands, @read_timeout)
    @watching = false
    queued = replies[0, replies.length - 1].find { |r| r.kind == RespValue::ERROR }
    raise refusal(queued.str) unless queued.nil?
    done = replies[replies.length - 1]
    raise refusal(done.str) if done.kind == RespValue::ERROR
    return nil if done.nil_reply?
    items = done.items
    # Those before the refused one have their values, as redis-rb reads them in turn.
    at = items.index { |r| r.kind == RespValue::ERROR }
    settle(futures[0, at], items[0, at], true) unless at.nil?
    settle(futures, items, true)
  end

  def settle(futures, replies, exception)
    refused = replies.find { |r| r.kind == RespValue::ERROR }
    raise refusal(refused.str) if exception && !refused.nil?
    values = []
    futures.each_with_index do |future, i|
      r = replies[i]
      if r.kind == RespValue::ERROR
        value = refusal(r.str)
      elsif future.is_a?(MultiFuture)
        value = r.nil_reply? ? nil : settle(future.inner, r.items, exception)
      else
        value = RedisReply.read(r, future.kind)
      end
      future._set(value)
      values << value
    end
    values
  end

  def watch(*keys)
    synchronize do
      answer = reply(RedisArgs.of("WATCH", keys), :str)
      @watching = true
      block_given? ? watching { yield self } : answer
    end
  end

  def watching
    yield
  rescue ConnectionError
    raise
  rescue StandardError
    unwatch
    raise
  end

  def unwatch
    synchronize do
      @watching = false
      reply(["UNWATCH"], :str)
    end
  end

  def script(subcommand, *args)
    name = subcommand.to_s.downcase
    given = args[0]
    return reply(["SCRIPT", "LOAD", given.to_s], :str) if name == "load"
    return reply(RedisArgs.add(["SCRIPT", name.upcase], args), :str) unless name == "exists"
    found = reply(RedisArgs.add(["SCRIPT", "EXISTS"], given), :bools)
    given.is_a?(Array) ? found : found[0]
  end

  def mapped_mget(*keys)
    names = keys.flatten
    names.zip(mget(names)).to_h
  end

  def mapped_hmget(key, *fields)
    names = fields.flatten
    names.zip(hmget(key, names)).to_h
  end

  def blpop(*keys, timeout: 0)
    blocking("BLPOP", keys, timeout)
  end

  def brpop(*keys, timeout: 0)
    blocking("BRPOP", keys, timeout)
  end

  def blocking(name, keys, timeout)
    last = keys.last
    if last.is_a?(Hash)
      timeout = last[:timeout] || 0
      keys = keys[0, keys.length - 1]
    end
    argv = RedisArgs.of(name, keys)
    argv << timeout.to_s
    # The server answers once its own time is up, or never for 0.
    wait = timeout == 0 ? -1.0 : timeout.to_f + @read_timeout
    RedisReply.strings_or_nil(exchange([argv], wait, true)[0])
  end

  def scan(cursor, match: nil, count: nil, type: nil)
    page(RedisArgs.scan(["SCAN", cursor.to_s], match, count, type))
  end

  def sscan(key, cursor, match: nil, count: nil)
    page(RedisArgs.scan(["SSCAN", key.to_s, cursor.to_s], match, count, nil))
  end

  def page(argv)
    items = exchange([argv], @read_timeout)[0].items
    [RedisReply.str(items[0]), RedisReply.strings(items[1])]
  end

  def hscan(key, cursor, match: nil, count: nil)
    items = exchange([RedisArgs.scan(["HSCAN", key.to_s, cursor.to_s], match, count, nil)], @read_timeout)[0].items
    [RedisReply.str(items[0]), RedisReply.hash(items[1]).to_a]
  end

  def zscan(key, cursor, match: nil, count: nil)
    items = exchange([RedisArgs.scan(["ZSCAN", key.to_s, cursor.to_s], match, count, nil)], @read_timeout)[0].items
    [RedisReply.str(items[0]), RedisReply.scores(items[1])]
  end

  # Without a block, an Array: all of them are read first, where redis-rb's Enumerator reads as it goes.
  def scan_each(match: nil, count: nil, type: nil, &block)
    each_page(block) { |cursor| scan(cursor, match: match, count: count, type: type) }
  end

  def sscan_each(key, match: nil, count: nil, &block)
    each_page(block) { |cursor| sscan(key, cursor, match: match, count: count) }
  end

  def hscan_each(key, match: nil, count: nil, &block)
    each_page(block) { |cursor| hscan(key, cursor, match: match, count: count) }
  end

  def zscan_each(key, match: nil, count: nil, &block)
    each_page(block) { |cursor| zscan(key, cursor, match: match, count: count) }
  end

  def each_page(block)
    all = []
    cursor = "0"
    loop do
      cursor, found = yield(cursor)
      if block.nil?
        all.concat(found)
      else
        found.each { |one| block.call(one) }
      end
      break if cursor == "0"
    end
    block.nil? ? all : nil
  end

  # Subscribing has a connection of its own, which the block's `unsubscribe` ends.
  def subscribe(*channels, &block)
    listen { |pubsub| pubsub.subscribe_many(RedisArgs.add([], channels), &block) }
  end

  def psubscribe(*patterns, &block)
    names = RedisArgs.add([], patterns)
    listen do |pubsub|
      names[1..].each { |name| pubsub.psubscribe_start(name) }
      pubsub.psubscribe(names[0], &block)
    end
  end

  def listen
    raise SubscriptionError, "This client is already subscribed" unless @subscription.nil?
    wire = open_wire
    transport = wire.transport
    transport.set_read_timeout(-1.0)
    pubsub = RedisPubSub.new(transport)
    @subscription = pubsub
    begin
      yield pubsub
    ensure
      @subscription = nil
      pubsub.close
    end
    nil
  end

  def subscribed?
    !@subscription.nil?
  end

  def unsubscribe(*channels)
    active = @subscription
    raise SubscriptionError, "This client is not subscribed" if active.nil?
    names = channels.flatten
    names.empty? ? active.unsubscribe_all : names.each { |name| active.unsubscribe(name.to_s) }
    nil
  end

  def punsubscribe(*patterns)
    active = @subscription
    raise SubscriptionError, "This client is not subscribed" if active.nil?
    names = patterns.flatten
    names.empty? ? active.punsubscribe_all : names.each { |name| active.punsubscribe(name.to_s) }
    nil
  end
end

# One socket: commands out in one write, as many replies back.
class RedisWire
  attr_reader :transport

  def initialize(transport)
    @transport = transport
    @parser = RespParser.new
    @pending = false
  end

  def pending?
    @pending
  end

  def set_read_timeout(seconds)
    @transport.set_read_timeout(seconds)
  end

  def close
    @transport.close
  end

  def round_trip(commands)
    replies = []
    return replies if commands.empty?
    data = commands.map { |argv| Resp.encode_command(argv) }.join
    @pending = true
    raise Redis::ConnectionError, "redis: connection lost" if @transport.write(data) < 0
    while replies.length < commands.length
      if @parser.try_next
        replies << @parser.reply
      else
        chunk = @transport.read_some(65536)
        raise Redis::ConnectionError, "redis: connection lost" if chunk.bytesize == 0
        @parser.feed(chunk)
      end
    end
    @pending = false
    replies
  end
end
