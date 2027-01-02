# frozen_string_literal: true
# redis-namespace 1.11's `Redis::Namespace` for Spinel, over the port of redis-rb: it writes the prefix into the command.

class Redis
  class Namespace
    include RedisCommands

    # Every argument is a key.
    KEYS_ONLY = ["DEL", "UNLINK", "EXISTS", "MGET", "RENAME", "RENAMENX", "RPOPLPUSH", "SINTER", "SUNION", "SDIFF", "SINTERSTORE", "SUNIONSTORE", "SDIFFSTORE", "PFCOUNT", "WATCH"].freeze
    KEY_AND_VALUE = ["MSET", "MSETNX"].freeze
    # The count of keys is the third.
    COUNTED = ["EVAL", "EVALSHA", "ZUNIONSTORE", "ZINTERSTORE"].freeze
    KEYLESS = ["PING", "ECHO", "UNWATCH"].freeze
    # Sent as they are, which the gem warns of.
    UNPREFIXED = ["SELECT", "FLUSHDB", "FLUSHALL", "DBSIZE", "INFO", "RANDOMKEY", "SCRIPT", "GETDEL", "LMOVE", "ZMSCORE"].freeze

    attr_reader :redis
    attr_writer :namespace
    attr_accessor :warning

    def initialize(namespace, redis: nil, warning: nil, deprecations: nil)
      @namespace = namespace
      @redis = redis.nil? ? Redis.new : redis
      @deprecations = deprecations.nil? ? !ENV["REDIS_NAMESPACE_DEPRECATIONS"].nil? : !!deprecations
      @warning = warning.nil? ? ENV["REDIS_NAMESPACE_QUIET"].nil? : !!warning
    end

    def deprecations?
      @deprecations
    end

    def warning?
      @warning
    end

    def namespace(desired = nil)
      yield Namespace.new(desired, redis: @redis) unless desired.nil?
      @namespace.respond_to?(:call) ? @namespace.call : @namespace
    end

    def full_namespace
      inner = @redis
      inner.is_a?(Namespace) ? "#{inner.full_namespace}:#{namespace}" : namespace.to_s
    end

    def add_namespace(key)
      space = namespace
      space.nil? ? key.to_s : "#{space}:#{key}"
    end

    def rem_namespace(key)
      key.delete_prefix("#{namespace}:")
    end

    def reply(argv, kind)
      got = @redis.reply(prefixed(argv), kind)
      return got unless argv[0] == "KEYS" && got.is_a?(Array)
      got.map { |key| rem_namespace(key) }
    end

    # A command of the app's own is sent as it is.
    def call(*command)
      passed("call")
      @redis.call(*command)
    end

    def prefixed(argv)
      name = argv[0]
      if UNPREFIXED.include?(name)
        passed(name.downcase)
        return argv
      end
      return argv if argv.length == 1 || KEYLESS.include?(name)
      out = argv.dup
      if KEYS_ONLY.include?(name)
        (1...argv.length).each { |i| out[i] = add_namespace(argv[i]) }
      elsif KEY_AND_VALUE.include?(name)
        (1...argv.length).step(2) { |i| out[i] = add_namespace(argv[i]) }
      elsif COUNTED.include?(name)
        out[1] = add_namespace(argv[1]) if name.start_with?("Z")
        (3...(3 + argv[2].to_i)).each { |i| out[i] = add_namespace(argv[i]) }
      else
        out[1] = add_namespace(argv[1])
        out[2] = add_namespace(argv[2]) if name == "SMOVE"
      end
      out
    end

    def passed(name)
      raise NoMethodError, "undefined method '#{name}' for an instance of Redis::Namespace" if @deprecations
      return unless @warning
      warn("Passing '#{name}' command to redis as is; it cannot be effectively namespaced and should be called on the redis connection directly")
    end

    def keys(pattern = nil)
      reply(["KEYS", pattern.nil? ? "*" : pattern.to_s], :strings)
    end

    def multi
      @redis.multi { |tx| yield NamespacedPipeline.new(@namespace, redis: tx, warning: @warning, deprecations: @deprecations) }
    end

    def pipelined
      @redis.pipelined { |pipe| yield NamespacedPipeline.new(@namespace, redis: pipe, warning: @warning, deprecations: @deprecations) }
    end

    def watch(*keys)
      names = keys.flatten.map { |key| add_namespace(key) }
      return @redis.watch(*names) unless block_given?
      @redis.watch(*names) { yield @redis }
    end

    def unwatch
      @redis.unwatch
    end

    def script(subcommand, *args)
      passed("script")
      @redis.script(subcommand, *args)
    end

    def mapped_mget(*keys)
      names = keys.flatten
      names.map { |key| key.to_s }.zip(mget(names)).to_h
    end

    def mapped_hmget(key, *fields)
      names = fields.flatten
      names.zip(hmget(key, names)).to_h
    end

    def blpop(*keys, timeout: 0)
      last = keys.last
      if last.is_a?(Hash)
        timeout = last[:timeout] || 0
        keys = keys[0..-2]
      end
      popped(@redis.blpop(*keys.flatten.map { |key| add_namespace(key) }, timeout: timeout))
    end

    def brpop(*keys, timeout: 0)
      last = keys.last
      if last.is_a?(Hash)
        timeout = last[:timeout] || 0
        keys = keys[0..-2]
      end
      popped(@redis.brpop(*keys.flatten.map { |key| add_namespace(key) }, timeout: timeout))
    end

    def popped(pair)
      pair.nil? ? nil : [rem_namespace(pair[0]), pair[1]]
    end

    def scan(cursor, match: "*", count: nil, type: nil)
      cursor, found = @redis.scan(cursor, match: add_namespace(match), count: count, type: type)
      [cursor, found.map { |key| rem_namespace(key) }]
    end

    def scan_each(match: "*", count: nil, type: nil, &block)
      pattern = add_namespace(match)
      return @redis.scan_each(match: pattern, count: count, type: type).map { |key| rem_namespace(key) } if block.nil?
      @redis.scan_each(match: pattern, count: count, type: type) { |key| block.call(rem_namespace(key)) }
    end

    def sscan(key, cursor, match: nil, count: nil)
      @redis.sscan(add_namespace(key), cursor, match: match, count: count)
    end

    def hscan(key, cursor, match: nil, count: nil)
      @redis.hscan(add_namespace(key), cursor, match: match, count: count)
    end

    def zscan(key, cursor, match: nil, count: nil)
      @redis.zscan(add_namespace(key), cursor, match: match, count: count)
    end

    def sscan_each(key, match: nil, count: nil, &block)
      @redis.sscan_each(add_namespace(key), match: match, count: count, &block)
    end

    def hscan_each(key, match: nil, count: nil, &block)
      @redis.hscan_each(add_namespace(key), match: match, count: count, &block)
    end

    def zscan_each(key, match: nil, count: nil, &block)
      @redis.zscan_each(add_namespace(key), match: match, count: count, &block)
    end

    def subscribe(*channels, &block)
      @redis.subscribe(*channels.flatten.map { |name| add_namespace(name) }, &block)
    end

    def psubscribe(*patterns, &block)
      @redis.psubscribe(*patterns.flatten.map { |name| add_namespace(name) }, &block)
    end

    def unsubscribe(*channels)
      @redis.unsubscribe(*channels.flatten.map { |name| add_namespace(name) })
    end

    def punsubscribe(*patterns)
      @redis.punsubscribe(*patterns.flatten.map { |name| add_namespace(name) })
    end

    def subscribed?
      @redis.subscribed?
    end

    def connected?
      @redis.connected?
    end

    def close
      @redis.close
    end

    def disconnect!
      @redis.disconnect!
    end

    def id
      @redis.id
    end

    def connection
      @redis.connection.merge(namespace: namespace)
    end

    def with
      yield @redis
    end

    def clear
      warn("This operation can run for a very long time if the namespace contains lots of keys! It should be used in tests, or when the namespace is small enough and you are sure you know what you are doing.") if @warning
      cursor = "0"
      loop do
        cursor, found = scan(cursor, count: 1000)
        del(*found) unless found.empty?
        break if cursor == "0"
      end
      nil
    end

    def inspect
      "<Redis::Namespace v1.11.0 with client v5.4.1 for #{id}/#{full_namespace}>"
    end
  end

  # What a namespace's `multi` and `pipelined` give their block: its commands answer futures.
  class NamespacedPipeline < Namespace
  end
end
