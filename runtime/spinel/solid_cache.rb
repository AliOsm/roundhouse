# frozen_string_literal: true

# `Rails.cache` of an app whose `config.cache_store` is `:solid_cache_store`: solid_cache 1.0's store over its own table, so what one
# process keeps another reads, and a restart loses nothing. The rows are Rails' (`ActiveSupport::Cache::Coder`'s format, 7.1 and
# later): a Rails process and this one can share the database. `Rails.cache` is written below it from config/cache.yml.
require "digest"
require "fileutils"
require "zlib"
require_relative "sqlite3_database"

module SolidCache
  # A database of the cache's own, over a connection of its own: what a request keeps stays when its transaction is rolled back.
  class Connection
    SCHEMA = [
      "CREATE TABLE IF NOT EXISTS \"solid_cache_entries\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, " \
        "\"key\" blob(1024) NOT NULL, \"value\" blob(536870912) NOT NULL, \"created_at\" datetime(6) NOT NULL, " \
        "\"key_hash\" integer(8) NOT NULL, \"byte_size\" integer(4) NOT NULL)",
      "CREATE INDEX IF NOT EXISTS \"index_solid_cache_entries_on_byte_size\" ON \"solid_cache_entries\" (\"byte_size\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_cache_entries_on_key_hash_and_byte_size\" ON \"solid_cache_entries\" (\"key_hash\", \"byte_size\")",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_cache_entries_on_key_hash\" ON \"solid_cache_entries\" (\"key_hash\")",
    ].freeze

    def initialize(path)
      @path = path
      @lock = Mutex.new
      @held = []
      @pid = 0
    end

    def rows(sql)
      @lock.synchronize { connection.execute(sql) }
    end

    def run(sql)
      rows(sql)
      nil
    end

    def delete(sql)
      rows("#{sql} RETURNING \"id\"").size
    end

    # Each row's key and value, as bytes.
    def held(where)
      rows("SELECT \"key\", \"value\" FROM \"solid_cache_entries\" WHERE #{where}").map { |row| [row[0].to_s.b, row[1].to_s.b] }
    end

    # The block is given the rows held, and answers the statement to run, `""` for none.
    def change(where)
      @lock.synchronize do
        db = connection
        begin
          db.execute("BEGIN IMMEDIATE")
          rows = db.execute("SELECT \"key\", \"value\" FROM \"solid_cache_entries\" WHERE #{where}").map { |row| [row[0].to_s.b, row[1].to_s.b] }
          sql = yield(rows)
          db.execute(sql) unless sql.empty?
          db.execute("COMMIT")
        ensure
          # Left by a `throw` too, which no rescue sees.
          db.execute("ROLLBACK") if db.transaction_active?
        end
      end
      nil
    end

    # Opened at first use, and again in a forked process.
    def connection
      if @pid != Process.pid
        @held.clear
        @pid = Process.pid
      end
      if @held.empty?
        dir = File.dirname(@path)
        FileUtils.mkdir_p(dir) unless File.directory?(dir)
        db = SQLite3::Database.new(@path)
        db.busy_timeout = 5000
        db.execute("PRAGMA journal_mode = WAL")
        db.execute("PRAGMA synchronous = NORMAL")
        SCHEMA.each { |statement| db.execute(statement) }
        @held.push(db)
      end
      @held[0]
    end
  end

  # The app's own database, as Rails shares its connection: a second one would wait for the transaction the request has open.
  class AppConnection
    def rows(sql)
      out = []
      stmt = Db.prepare(sql)
      while Db.step?(stmt)
        out.push([Db.column_text(stmt, 0), Db.column_text(stmt, 1)])
      end
      Db.finalize(stmt)
      out
    end

    def run(sql)
      Db.exec(sql)
      nil
    end

    def delete(sql)
      Db.exec(sql)
      Db.changes
    end

    # Through `hex`: what a shim answers for a BLOB is text to some drivers.
    def held(where)
      rows("SELECT hex(\"key\"), hex(\"value\") FROM \"solid_cache_entries\" WHERE #{where}").map { |row| [[row[0]].pack("H*"), [row[1]].pack("H*")] }
    end

    def change(where)
      ActiveRecord::Base.transaction do
        sql = yield(held(where))
        Db.exec(sql) unless sql.empty?
      end
      nil
    end
  end

  # What a row's `value` holds.
  class Entry
    SIGNATURE = "\x00\x11".b.freeze
    HEADER_BYTES = 15
    OBJECT = 1
    UTF8 = 2
    BINARY = 3
    ASCII = 4
    COMPRESSED = 128

    attr_reader :value, :expires_at, :version

    def initialize(value, expires_at, version)
      @value = value
      @expires_at = expires_at
      @version = version
    end

    def expired?
      @expires_at > 0.0 && @expires_at <= Time.now.to_f
    end

    # Whether it was kept for another version than the one asked for.
    def mismatched?(version)
      !version.empty? && !@version.empty? && @version != version
    end

    def dump
      type = OBJECT
      value = @value
      if value.instance_of?(String)
        text = value.to_s
        type = kind_of_text(text)
        payload = type == OBJECT ? Marshal.dump(text) : text.b
      else
        payload = Marshal.dump(value)
      end
      if payload.bytesize >= 1024
        smaller = Zlib::Deflate.deflate(payload)
        if smaller.bytesize < payload.bytesize
          payload = smaller
          type |= COMPRESSED
        end
      end
      out = SIGNATURE + [type].pack("C") + [@expires_at > 0.0 ? @expires_at : -1.0].pack("E") + [@version.empty? ? -1 : @version.bytesize].pack("l<")
      out + @version.b + payload
    end

    def kind_of_text(text)
      return UTF8 if text.encoding == Encoding::UTF_8
      return BINARY if text.encoding == Encoding::BINARY
      text.encoding == Encoding::US_ASCII ? ASCII : OBJECT
    end

    # nil for a row that is not of this format, as Rails answers a miss for what it cannot read.
    def self.load(bytes)
      return nil unless bytes.bytesize >= HEADER_BYTES && bytes.byteslice(0, 2) == SIGNATURE
      type = bytes.getbyte(2)
      expires_at = bytes.byteslice(3, 8).unpack1("E")
      length = bytes.byteslice(11, 4).unpack1("l<")
      version = ""
      if length > 0
        given = bytes.byteslice(HEADER_BYTES, length)
        version = given.start_with?("\x04\x08".b) ? Marshal.load(given).to_s : given.force_encoding(Encoding::UTF_8)
      end
      start = HEADER_BYTES + (length > 0 ? length : 0)
      payload = bytes.byteslice(start, bytes.bytesize - start)
      payload = Zlib::Inflate.inflate(payload) if type >= COMPRESSED
      kind = type % COMPRESSED
      if kind == OBJECT
        Entry.new(Marshal.load(payload), expires_at, version)
      elsif kind == BINARY
        Entry.new(payload.b, expires_at, version)
      elsif kind == ASCII
        Entry.new(payload.force_encoding(Encoding::US_ASCII), expires_at, version)
      else
        Entry.new(payload.force_encoding(Encoding::UTF_8), expires_at, version)
      end
    rescue TypeError, ArgumentError, Zlib::Error
      nil
    end
  end

  class Store < Rails::Cache
    MAX_KEY_BYTES = 1024
    ROW_OVERHEAD = 140
    SAMPLES = 10_000

    def initialize(connection, namespace: "", max_age: 1_209_600, max_size: -1, max_entries: -1, batch: 100)
      super()
      @connection = connection
      @namespace = namespace
      @max_age = max_age
      @max_size = max_size
      @max_entries = max_entries
      @batch = batch
    end

    def read(name, options = nil)
      entry = live(row_key(name, options), version_of(name, options))
      entry.nil? ? nil : entry.value
    end

    def exist?(name, options = nil)
      !live(row_key(name, options), version_of(name, options)).nil?
    end

    def write(name, value, options = nil)
      key = row_key(name, options)
      entry = Entry.new(value, expiry(options), version_of(name, options))
      return put([[key, entry.dump]]) unless option(options, :unless_exist)
      stored = false
      locked(key) do |held|
        stored = held.nil? || held.expired?
        stored ? entry.dump : ""
      end && stored
    end

    def fetch(name, options = nil)
      force = option(options, :force)
      unless block_given?
        raise ArgumentError, "Missing block: Calling `Cache#fetch` with `force: true` requires a block." if force
        return read(name, options)
      end
      unless force
        entry = live(row_key(name, options), version_of(name, options))
        return entry.value unless entry.nil?
      end
      value = yield(name)
      write(name, value, options) unless value.nil? && option(options, :skip_nil)
      value
    end

    def delete(name, options = nil)
      delete_rows([row_key(name, options)]) > 0
    end

    def delete_multi(names, options = nil)
      names.empty? ? 0 : delete_rows(names.map { |name| row_key(name, options) })
    end

    def delete_matched(_matcher, _options = nil)
      raise NotImplementedError, "SolidCache::Store does not support delete_matched"
    end

    def cleanup(_options = nil)
      raise NotImplementedError, "SolidCache::Store does not support cleanup"
    end

    def clear(_options = nil)
      @connection.run("DELETE FROM \"solid_cache_entries\"")
      nil
    end

    def increment(name, amount = 1, options = nil)
      adjust(row_key(name, options), amount, expiry(options))
    end

    def decrement(name, amount = 1, options = nil)
      adjust(row_key(name, options), -amount, expiry(options))
    end

    def read_multi(*names)
      options = names.last.is_a?(Hash) ? names.pop : nil
      out = {}
      return out if names.empty?
      held = entries(names.map { |name| row_key(name, options) })
      names.each do |name|
        entry = held[row_key(name, options)]
        out[name] = entry.value unless entry.nil? || entry.expired? || entry.mismatched?(version_of(name, options))
      end
      out
    end

    def write_multi(values, options = nil)
      pairs = []
      values.each { |name, value| pairs.push([row_key(name, options), Entry.new(value, expiry(options), version_of(name, options)).dump]) }
      put(pairs) unless pairs.empty?
      true
    end

    def fetch_multi(*names)
      options = names.last.is_a?(Hash) ? names.pop : nil
      # `force:` is nothing to it: Rails reads first all the same.
      held = options.nil? ? read_multi(*names) : read_multi(*names, options)
      out = {}
      made = {}
      names.each do |name|
        if held.key?(name)
          out[name] = held[name]
        else
          value = yield(name)
          out[name] = value
          made[name] = value unless value.nil? && option(options, :skip_nil)
        end
      end
      write_multi(made, options)
      out
    end

    # The halves the compiled views and `Rails.cache.fetch { <String> }` call, whose `ttl` of 0 never expires.
    def read_str(key)
      entry = live(row_key(key, nil), "")
      return nil if entry.nil?
      value = entry.value
      value.is_a?(String) ? value.to_s : nil
    end

    def write_str(key, value, ttl)
      put([[row_key(key, nil), Entry.new(value, due(ttl), "").dump]])
      value
    end

    def fetch_str(key, ttl)
      hit = read_str(key)
      hit.nil? ? write_str(key, yield, ttl) : hit
    end

    def increment_str(key, amount, ttl)
      adjust(row_key(key, nil), amount, due(ttl)).to_i
    end

    # `SolidCache::Entry.expire`: the oldest rows, where they are past `max_age` or the cache is over its size.
    def expire
      full = full?
      return nil if !full && @max_age < 0
      oldest = @connection.rows("SELECT \"id\", \"created_at\" FROM \"solid_cache_entries\" ORDER BY \"id\" LIMIT #{@batch * 3}")
      cutoff = (Time.now.utc - @max_age).strftime("%Y-%m-%d %H:%M:%S.%6N")
      ids = []
      oldest.each { |row| ids.push(row[0].to_i) if full || row[1].to_s < cutoff }
      # Not the oldest `@batch`: two processes at it at once would then take the same rows.
      ids = ids.shuffle.first(@batch)
      @connection.run("DELETE FROM \"solid_cache_entries\" WHERE \"id\" IN (#{ids.join(", ")})") unless ids.empty?
      nil
    end

    def full?
      return true if @max_entries >= 0 && @max_entries < count_of("SELECT max(id) - min(id) + 1, 0 FROM \"solid_cache_entries\"")
      @max_size >= 0 && @max_size < estimated_size
    end

    # The largest rows, and a sample of the others by their hash: a sum over every row costs too much to run as the app writes.
    def estimated_size
      records = count_of("SELECT max(id) - min(id) + 1, 0 FROM \"solid_cache_entries\"")
      largest = @connection.rows("SELECT sum(byte_size), min(byte_size) FROM (SELECT byte_size FROM \"solid_cache_entries\" ORDER BY byte_size DESC LIMIT #{SAMPLES})")[0]
      size = largest[0].to_i
      return size if records <= SAMPLES
      fraction = SAMPLES.to_f / (records - SAMPLES)
      fraction = 1.0 if fraction > 1.0
      low = -(2**62) * 2
      width = ((2**62) * fraction).to_i * 2
      low += (rand * (1.0 - fraction) * (2**62)).to_i * 2
      high = fraction == 1.0 ? (2**62 - 1) * 2 + 1 : low + width
      sampled = count_of("SELECT sum(byte_size), 0 FROM \"solid_cache_entries\" WHERE \"key_hash\" BETWEEN #{low} AND #{high} AND byte_size <= #{largest[1].to_i}")
      size + (sampled / fraction).round
    end

    private

    def count_of(sql)
      @connection.rows(sql)[0][0].to_i
    end

    def option(options, name)
      options.is_a?(Hash) ? options[name] : nil
    end

    def row_key(name, options)
      given = option(options, :namespace)
      given = given.call if given.is_a?(Proc)
      namespace = given.nil? ? @namespace : given.to_s
      key = ActiveSupport::Cache.expanded_key(name)
      key = "#{namespace}:#{key}" unless namespace.empty?
      return key.b if key.bytesize <= MAX_KEY_BYTES
      suffix = ":hash:#{Digest::SHA256.hexdigest(key)[0, 32]}"
      key.b.byteslice(0, MAX_KEY_BYTES - suffix.bytesize) + suffix.b
    end

    def version_of(name, options)
      given = option(options, :version)
      given.nil? ? expanded_version(name) : given.to_s
    end

    def expanded_version(name)
      return name.cache_version.to_s if name.respond_to?(:cache_version)
      return "" unless name.is_a?(Array)
      versions = name.map { |part| expanded_version(part) }
      versions.reject { |version| version.empty? }.join("/")
    end

    def expiry(options)
      at = option(options, :expires_at)
      return at.to_f unless at.nil?
      # Rails takes all three names.
      within = option(options, :expires_in) || option(options, :expire_in) || option(options, :expired_in)
      within.nil? ? 0.0 : Time.now.to_f + within.to_f
    end

    def due(ttl)
      ttl.to_f > 0.0 ? Time.now.to_f + ttl.to_f : 0.0
    end

    def key_hash(key)
      Digest::SHA256.digest(key).unpack1("q>")
    end

    def blob(bytes)
      "X'#{bytes.unpack1("H*")}'"
    end

    def live(key, version)
      entry = entries([key])[key]
      return nil if entry.nil? || entry.mismatched?(version)
      return entry unless entry.expired?
      delete_rows([key])
      nil
    end

    def entries(keys)
      held = {}
      @connection.held("\"key_hash\" IN (#{keys.map { |key| key_hash(key) }.join(", ")})").each do |row|
        entry = Entry.load(row[1])
        held[row[0]] = entry unless entry.nil?
      end
      held
    rescue SQLite3::BusyException, ActiveRecord::StatementTimeout => e
      busy("read", e)
      {}
    end

    # A cache that another process holds is a miss, not the request's error.
    def busy(method, error)
      $stderr.puts("SolidCacheStore: #{method} failed: #{error.class}: #{error.message}")
    end

    def upsert(pairs)
      now = Time.now.utc.strftime("%Y-%m-%d %H:%M:%S.%6N")
      rows = pairs.map { |key, value| "(#{blob(key)}, #{blob(value)}, '#{now}', #{key_hash(key)}, #{key.bytesize + value.bytesize + ROW_OVERHEAD})" }
      "INSERT INTO \"solid_cache_entries\" (\"key\", \"value\", \"created_at\", \"key_hash\", \"byte_size\") VALUES #{rows.join(", ")} " \
        "ON CONFLICT (\"key_hash\") DO UPDATE SET \"key\" = excluded.\"key\", \"value\" = excluded.\"value\", \"byte_size\" = excluded.\"byte_size\""
    end

    def put(pairs)
      @connection.run(upsert(pairs))
      track(pairs.size)
      true
    rescue SQLite3::BusyException, ActiveRecord::StatementTimeout => e
      busy("write", e)
      false
    end

    def delete_rows(keys)
      hashes = keys.map { |key| key_hash(key) }.join(", ")
      @connection.delete("DELETE FROM \"solid_cache_entries\" WHERE \"key_hash\" IN (#{hashes})")
    rescue SQLite3::BusyException, ActiveRecord::StatementTimeout => e
      busy("delete", e)
      0
    end

    # The block is given the entry held, and answers the bytes to keep, `""` for none.
    def locked(key)
      @connection.change("\"key_hash\" = #{key_hash(key)}") do |rows|
        held = rows.empty? || rows[0][0] != key ? nil : Entry.load(rows[0][1])
        bytes = yield(held)
        bytes.empty? ? "" : upsert([[key, bytes]])
      end
      track(1)
      true
    rescue SQLite3::BusyException, ActiveRecord::StatementTimeout => e
      busy("write", e)
      false
    end

    # A count keeps the expiry it began with.
    def adjust(key, amount, expires_at)
      count = amount
      kept = locked(key) do |held|
        if held.nil? || held.expired?
          Entry.new(count, expires_at, "").dump
        else
          count = held.value.to_i + amount
          Entry.new(count, held.expires_at, "").dump
        end
      end
      kept ? count : nil
    end

    # Twice as many rows are looked at as are written, a batch at a time, so the cache shrinks while there is something to delete.
    def track(writes)
      chance = writes * 2.0 / @batch
      batches = chance.floor
      batches += 1 if rand < chance - batches
      return nil if batches == 0
      return batches.times { expire_quietly } if @connection.is_a?(AppConnection)
      # Not a thread for each: they would wait for the one connection, and a write of many rows asks for many.
      Thread.new { batches.times { expire_quietly } }
      nil
    end

    def expire_quietly
      expire
    rescue StandardError => e
      $stderr.puts("solid_cache: expiry failed: #{e.class}: #{e.message}")
    end
  end
end
