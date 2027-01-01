# frozen_string_literal: true

# The jobs of an app on `queue_adapter = :solid_queue`, kept in solid_queue 1.x's own tables: a restart loses none, and a Rails process
# (`bin/jobs`, Mission Control) can share the database. `SolidQueueStore.configured` is written below it from the app's settings.
#
# Not solid_queue's models, which an app that names `SolidQueue::` carries (`solid_queue_runner.rb`): every other app would compile them
# for the same seven statements.
require "fileutils"
require "json"
require "securerandom"
require "socket"
require_relative "sqlite3_database"

module SolidQueueStore
  # A database of the queue's own, over a connection of its own: a job outlives the transaction that sends it, as on Rails.
  class Connection
    SCHEMA = [
      "CREATE TABLE IF NOT EXISTS \"solid_queue_jobs\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"queue_name\" varchar NOT NULL, " \
        "\"class_name\" varchar NOT NULL, \"arguments\" text, \"priority\" integer DEFAULT 0 NOT NULL, \"active_job_id\" varchar, " \
        "\"scheduled_at\" datetime(6), \"finished_at\" datetime(6), \"concurrency_key\" varchar, \"created_at\" datetime(6) NOT NULL, \"updated_at\" datetime(6) NOT NULL)",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_jobs_on_active_job_id\" ON \"solid_queue_jobs\" (\"active_job_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_jobs_on_class_name\" ON \"solid_queue_jobs\" (\"class_name\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_jobs_on_finished_at\" ON \"solid_queue_jobs\" (\"finished_at\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_jobs_for_filtering\" ON \"solid_queue_jobs\" (\"queue_name\", \"finished_at\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_jobs_for_alerting\" ON \"solid_queue_jobs\" (\"scheduled_at\", \"finished_at\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_ready_executions\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"job_id\" bigint NOT NULL, " \
        "\"queue_name\" varchar NOT NULL, \"priority\" integer DEFAULT 0 NOT NULL, \"created_at\" datetime(6) NOT NULL, " \
        "FOREIGN KEY (\"job_id\") REFERENCES \"solid_queue_jobs\" (\"id\") ON DELETE CASCADE)",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_ready_executions_on_job_id\" ON \"solid_queue_ready_executions\" (\"job_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_poll_all\" ON \"solid_queue_ready_executions\" (\"priority\", \"job_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_poll_by_queue\" ON \"solid_queue_ready_executions\" (\"queue_name\", \"priority\", \"job_id\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_scheduled_executions\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"job_id\" bigint NOT NULL, " \
        "\"queue_name\" varchar NOT NULL, \"priority\" integer DEFAULT 0 NOT NULL, \"scheduled_at\" datetime(6) NOT NULL, \"created_at\" datetime(6) NOT NULL, " \
        "FOREIGN KEY (\"job_id\") REFERENCES \"solid_queue_jobs\" (\"id\") ON DELETE CASCADE)",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_scheduled_executions_on_job_id\" ON \"solid_queue_scheduled_executions\" (\"job_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_dispatch_all\" ON \"solid_queue_scheduled_executions\" (\"scheduled_at\", \"priority\", \"job_id\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_claimed_executions\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"job_id\" bigint NOT NULL, " \
        "\"process_id\" bigint, \"created_at\" datetime(6) NOT NULL, FOREIGN KEY (\"job_id\") REFERENCES \"solid_queue_jobs\" (\"id\") ON DELETE CASCADE)",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_claimed_executions_on_job_id\" ON \"solid_queue_claimed_executions\" (\"job_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_claimed_executions_on_process_id_and_job_id\" ON \"solid_queue_claimed_executions\" (\"process_id\", \"job_id\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_failed_executions\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"job_id\" bigint NOT NULL, " \
        "\"error\" text, \"created_at\" datetime(6) NOT NULL, FOREIGN KEY (\"job_id\") REFERENCES \"solid_queue_jobs\" (\"id\") ON DELETE CASCADE)",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_failed_executions_on_job_id\" ON \"solid_queue_failed_executions\" (\"job_id\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_pauses\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"queue_name\" varchar NOT NULL, \"created_at\" datetime(6) NOT NULL)",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_pauses_on_queue_name\" ON \"solid_queue_pauses\" (\"queue_name\")",
      "CREATE TABLE IF NOT EXISTS \"solid_queue_processes\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \"kind\" varchar NOT NULL, " \
        "\"last_heartbeat_at\" datetime(6) NOT NULL, \"supervisor_id\" bigint, \"pid\" integer NOT NULL, \"hostname\" varchar, \"metadata\" text, " \
        "\"created_at\" datetime(6) NOT NULL, \"name\" varchar NOT NULL)",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_processes_on_last_heartbeat_at\" ON \"solid_queue_processes\" (\"last_heartbeat_at\")",
      "CREATE UNIQUE INDEX IF NOT EXISTS \"index_solid_queue_processes_on_name_and_supervisor_id\" ON \"solid_queue_processes\" (\"name\", \"supervisor_id\")",
      "CREATE INDEX IF NOT EXISTS \"index_solid_queue_processes_on_supervisor_id\" ON \"solid_queue_processes\" (\"supervisor_id\")",
    ].freeze

    def initialize(path)
      @path = path
      @lock = Mutex.new
      @held = []
      @pid = 0
    end

    # The block's statements, all kept or none.
    def transaction
      @lock.synchronize do
        db = connection
        begin
          db.execute("BEGIN IMMEDIATE")
          yield
          db.execute("COMMIT")
        ensure
          db.execute("ROLLBACK") if db.transaction_active?
        end
      end
      nil
    end

    # Within `transaction` alone, which holds the lock.
    def rows(sql, _columns = 1)
      connection.execute(sql)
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
        db.execute("PRAGMA foreign_keys = ON")
        SCHEMA.each { |statement| db.execute(statement) }
        @held.push(db)
      end
      @held[0]
    end
  end

  # The app's own database, over the connection of the request or the job: one sent in a transaction is kept or dropped with it, as on Rails.
  class AppConnection
    def transaction
      Db.with_connection do
        ActiveRecord::Base.transaction { yield }
      end
      nil
    end

    def rows(sql, columns = 1)
      out = []
      stmt = Db.prepare(sql)
      while Db.step?(stmt)
        # Not a second column always: JDBC raises for one the statement does not answer.
        out.push([Db.column_text(stmt, 0), columns > 1 ? Db.column_text(stmt, 1) : ""])
      end
      Db.finalize(stmt)
      out
    end
  end

  class ProcessPrunedError < RuntimeError
  end

  # solid_queue's own defaults.
  POLL = 1.0
  HEARTBEAT = 60.0
  ALIVE = 300.0
  BATCH = 500
  STOP = 5.0

  class Store
    # `clear_every` and `clear_offset` are when its recurring task clears what finished, 0.0 for no such task.
    def initialize(connection, threads, clear_every, clear_offset)
      @connection = connection
      @threads = threads
      @clear_every = clear_every
      @clear_offset = clear_offset
      @process_id = 0
      @owner = 0
      @running = 0
      @awake = false
      @stopping = false
      @lock = Mutex.new
    end

    # `SolidQueue::Job.enqueue`: the job, and where it waits; its id. `at` is epoch seconds, 0.0 for at once.
    def enqueue(at, queue, json)
      job = JSON.parse(json)
      now = Time.now
      time = at > 0.0 ? Time.at(at) : now
      job["queue_name"] = queue
      job["scheduled_at"] = time.utc.iso8601(9)
      priority = job["priority"].to_i
      columns = "#{quote(queue)}, #{priority}"
      id = 0
      @connection.transaction do
        id = @connection.rows(
          "INSERT INTO \"solid_queue_jobs\" (\"queue_name\", \"priority\", \"class_name\", \"arguments\", \"active_job_id\", \"scheduled_at\", \"created_at\", \"updated_at\") " \
          "VALUES (#{columns}, #{quote(job["job_class"].to_s)}, #{quote(JSON.generate(job))}, #{quote(job["job_id"].to_s)}, #{stamp(time)}, #{stamp(now)}, #{stamp(now)}) RETURNING \"id\""
        )[0][0].to_i
        if time > now
          @connection.rows("INSERT INTO \"solid_queue_scheduled_executions\" (\"job_id\", \"queue_name\", \"priority\", \"scheduled_at\", \"created_at\") VALUES (#{id}, #{columns}, #{stamp(time)}, #{stamp(now)})")
        else
          @connection.rows("INSERT INTO \"solid_queue_ready_executions\" (\"job_id\", \"queue_name\", \"priority\", \"created_at\") VALUES (#{id}, #{columns}, #{stamp(now)})")
        end
      end
      @awake = true
      id
    end

    # `ScheduledExecution.dispatch_next_batch`. Not a job with a concurrency key, which only a Rails process writes and can count.
    def dispatch_due
      now = stamp(Time.now)
      moved = 0
      @connection.transaction do
        due = @connection.rows(
          "SELECT \"e\".\"job_id\" FROM \"solid_queue_scheduled_executions\" \"e\" JOIN \"solid_queue_jobs\" \"j\" ON \"j\".\"id\" = \"e\".\"job_id\" " \
          "WHERE \"e\".\"scheduled_at\" <= #{now} AND \"j\".\"concurrency_key\" IS NULL ORDER BY \"e\".\"scheduled_at\", \"e\".\"priority\", \"e\".\"job_id\" LIMIT #{BATCH}"
        )
        moved = due.length
        if moved > 0
          ids = due.map { |row| row[0].to_i }.join(", ")
          ready(ids, now)
          @connection.rows("DELETE FROM \"solid_queue_scheduled_executions\" WHERE \"job_id\" IN (#{ids})")
        end
      end
      moved
    end

    def ready(ids, now)
      @connection.rows(
        "INSERT INTO \"solid_queue_ready_executions\" (\"job_id\", \"queue_name\", \"priority\", \"created_at\") " \
        "SELECT \"id\", \"queue_name\", \"priority\", #{now} FROM \"solid_queue_jobs\" WHERE \"id\" IN (#{ids}) ORDER BY \"id\""
      )
      nil
    end

    # `ReadyExecution.claim` of one: its id, 0 for none.
    def claim
      found = 0
      @connection.transaction do
        next_one = @connection.rows(
          "SELECT \"e\".\"job_id\" FROM \"solid_queue_ready_executions\" \"e\" JOIN \"solid_queue_jobs\" \"j\" ON \"j\".\"id\" = \"e\".\"job_id\" " \
          "WHERE \"j\".\"concurrency_key\" IS NULL AND \"e\".\"queue_name\" NOT IN (SELECT \"queue_name\" FROM \"solid_queue_pauses\") ORDER BY \"e\".\"priority\", \"e\".\"job_id\" LIMIT 1"
        )
        if next_one.length > 0
          found = next_one[0][0].to_i
          @connection.rows("INSERT INTO \"solid_queue_claimed_executions\" (\"job_id\", \"process_id\", \"created_at\") VALUES (#{found}, #{@process_id}, #{stamp(Time.now)})")
          @connection.rows("DELETE FROM \"solid_queue_ready_executions\" WHERE \"job_id\" = #{found}")
        end
      end
      found
    end

    # `ClaimedExecution#perform`: what the job raises is kept with it, for a person to retry.
    def perform(id)
      json = ""
      @connection.transaction do
        held = @connection.rows("SELECT \"arguments\" FROM \"solid_queue_jobs\" WHERE \"id\" = #{id}")
        json = held[0][0].to_s if held.length > 0
      end
      return nil if json == ""
      begin
        job = JSON.parse(json)
        job["provider_job_id"] = id
        Db.with_connection { ActiveJob::Base.execute(job) }
        finish(id)
      rescue Exception => e
        warn "[job] a queued job raised: " + e.message
        trace = e.backtrace
        fail_with(id, e.class.name.to_s, e.message, trace.nil? ? "[]" : JSON.generate(trace))
      end
      nil
    end

    def finish(id)
      now = stamp(Time.now)
      settle(id) { @connection.rows("UPDATE \"solid_queue_jobs\" SET \"finished_at\" = #{now}, \"updated_at\" = #{now} WHERE \"id\" = #{id}") }
    end

    # `trace` is JSON: an Array[String] and an empty Array are two types to Spinel.
    def fail_with(id, error_class, message, trace)
      error = "{\"exception_class\":" + JSON.generate(error_class) + ",\"message\":" + JSON.generate(message) + ",\"backtrace\":" + trace + "}"
      settle(id) { @connection.rows("INSERT INTO \"solid_queue_failed_executions\" (\"job_id\", \"error\", \"created_at\") VALUES (#{id}, #{quote(error)}, #{stamp(Time.now)})") }
    end

    # Once: a claim that another process has failed or released since is not this one's to settle.
    def settle(id)
      @connection.transaction do
        held = @connection.rows("DELETE FROM \"solid_queue_claimed_executions\" WHERE \"job_id\" = #{id} RETURNING \"id\"")
        yield if held.length > 0
      end
      nil
    end

    # This process among `solid_queue_processes`, entered again where another has pruned it.
    def beat
      now = stamp(Time.now)
      @connection.transaction do
        kept = @process_id > 0 && @connection.rows("UPDATE \"solid_queue_processes\" SET \"last_heartbeat_at\" = #{now} WHERE \"id\" = #{@process_id} RETURNING \"id\"").length > 0
        unless kept
          metadata = JSON.generate({ "polling_interval" => POLL, "queues" => "*", "thread_pool_size" => @threads })
          @process_id = @connection.rows(
            "INSERT INTO \"solid_queue_processes\" (\"kind\", \"last_heartbeat_at\", \"pid\", \"hostname\", \"metadata\", \"created_at\", \"name\") " \
            "VALUES ('Worker', #{now}, #{Process.pid}, #{quote(SolidQueueStore.hostname)}, #{quote(metadata)}, #{now}, #{quote("worker-" + SecureRandom.hex(10))}) RETURNING \"id\""
          )[0][0].to_i
        end
      end
      nil
    end

    # `Process.prune` and `ClaimedExecution.orphaned`: what a process that died had claimed is failed, not run again, since it may have run.
    def prune
      cutoff = stamp(Time.now - ALIVE)
      lost = []
      dead = []
      @connection.transaction do
        dead = @connection.rows("SELECT \"id\", \"last_heartbeat_at\" FROM \"solid_queue_processes\" WHERE \"last_heartbeat_at\" <= #{cutoff} AND \"id\" <> #{@process_id}", 2)
        dead.each do |row|
          @connection.rows("SELECT \"job_id\" FROM \"solid_queue_claimed_executions\" WHERE \"process_id\" = #{row[0].to_i}").each { |claimed| lost.push([claimed[0].to_i, row[1].to_s]) }
        end
      end
      lost.each { |claimed| fail_with(claimed[0].to_i, "SolidQueue::Processes::ProcessPrunedError", "Process was found dead and pruned (last heartbeat at: #{claimed[1]} UTC)", "[]") }
      # Not before its claims are failed: they are found through its row, and one that could not be written is left for the next prune.
      @connection.transaction { dead.each { |row| @connection.rows("DELETE FROM \"solid_queue_processes\" WHERE \"id\" = #{row[0].to_i}") } }
      lost.length
    end

    # A process that stops hands its claims back, and they run elsewhere.
    def release
      return nil if @process_id == 0 || @owner != Process.pid
      @stopping = true
      waited = 0.0
      while waited < STOP && @lock.synchronize { @running } > 0
        sleep(0.05)
        waited += 0.05
      end
      now = stamp(Time.now)
      @connection.transaction do
        held = @connection.rows("DELETE FROM \"solid_queue_claimed_executions\" WHERE \"process_id\" = #{@process_id} RETURNING \"job_id\"")
        ready(held.map { |row| row[0].to_i }.join(", "), now) if held.length > 0
        @connection.rows("DELETE FROM \"solid_queue_processes\" WHERE \"id\" = #{@process_id}")
      end
      @process_id = 0
      nil
    end

    # `SolidQueue::Job.clear_finished_in_batches`, for an app whose config/recurring.yml runs it.
    def clear_finished
      cutoff = stamp(Time.now - 86_400)
      cleared = BATCH
      while cleared == BATCH
        @connection.transaction do
          cleared = @connection.rows(
            "DELETE FROM \"solid_queue_jobs\" WHERE \"id\" IN (SELECT \"id\" FROM \"solid_queue_jobs\" WHERE \"finished_at\" < #{cutoff} ORDER BY \"id\" LIMIT #{BATCH}) RETURNING \"id\""
          ).length
        end
      end
      nil
    end

    # Runs every job that is ready, here, and answers how many.
    def drain
      beat
      dispatch_due
      ran = 0
      while (id = claim) > 0
        perform(id)
        ran += 1
      end
      ran
    end

    # One process of a server runs the jobs (`ActiveJob.start_recurring_tasks`), whichever of them sent one.
    def start
      @owner = Process.pid
      Thread.new { work_loop }
      nil
    end

    def work_loop
      next_poll = 0.0
      next_beat = 0.0
      next_clear = next_clearing
      until @stopping
        now = Process.clock_gettime(Process::CLOCK_MONOTONIC)
        begin
          if now >= next_beat
            beat
            prune
            next_beat = now + HEARTBEAT
          end
          if @clear_every > 0.0 && Time.now.to_f >= next_clear
            next_clear = next_clearing
            clear_finished
          end
          if @awake || now >= next_poll
            @awake = false
            next_poll = now + POLL
            dispatch_due
            hand_out
          end
        rescue StandardError => e
          warn "[job] the queue could not be read: " + e.message
          next_poll = now + POLL
        end
        sleep(0.05)
      end
    end

    def next_clearing
      return 0.0 unless @clear_every > 0.0
      ((Time.now.to_f - @clear_offset) / @clear_every).floor * @clear_every + @clear_offset + @clear_every
    end

    def hand_out
      while !@stopping && @lock.synchronize { @running } < @threads
        id = claim
        return nil if id == 0
        @lock.synchronize { @running += 1 }
        Thread.new(id) do |claimed|
          begin
            Broadcasts.reset_log!
            perform(claimed)
          rescue StandardError => e
            warn "[job] a job's outcome could not be kept: " + e.message
          end
          @lock.synchronize { @running -= 1 }
          # A slot is free, and more may wait.
          @awake = true
        end
      end
      # Every slot is taken: what waits is looked for as one comes free.
      nil
    end

    def quote(text)
      "'" + text.gsub("'", "''") + "'"
    end

    def stamp(time)
      "'" + time.getutc.strftime("%Y-%m-%d %H:%M:%S.%6N") + "'"
    end
  end

  HELD = []

  # Heroku's dyno name, else the host's.
  def self.hostname
    dyno = ENV["DYNO"].to_s
    dyno.empty? ? Socket.gethostname : dyno
  end

  # The environment's store, `nil` where its jobs stay in the process.
  def self.current
    HELD.push(configured) if HELD.empty?
    HELD[0]
  end

  def self.start
    store = current
    store.start unless store.nil?
    nil
  end
end

module ActiveJob
  # Not a server alone: what a script or a rake task sends, the next server runs, as on Rails.
  def self.takes_payloads
    drain_registered || !SolidQueueStore.current.nil?
  end

  # Not on the process's own list, where the app's environment is on solid_queue and this process is a server's.
  def self.enqueue_payload_on(queue, json)
    store = SolidQueueStore.current
    if store.nil?
      enqueue_on(queue, -> { perform_payload(json)
      nil })
    else
      store.enqueue(0.0, queue, json)
    end
    nil
  end

  def self.enqueue_payload_at_on(at, queue, json)
    store = SolidQueueStore.current
    if !store.nil?
      store.enqueue(at, queue, json)
    elsif at > clock
      schedule(at, queue, -> { enqueue_payload_on(queue, json)
      nil })
    else
      enqueue_payload_on(queue, json)
    end
    nil
  end

  class Base
    # Rails' `ActiveJob::Base.execute(job_data)`, which a claimed execution calls: what the job raises reaches the queue.
    def self.execute(job_data)
      name = job_data["job_class"].to_s
      begin
        raise NameError, "uninitialized constant #{name}" unless JobRegistry.perform(name, job_data["arguments"], job_data)
      rescue Exception => e
        gone = e.is_a?(ActiveJob::DeserializationError)
        handler = JobRegistry.handler_for(name, e)
        return nil if handler < 0 || (handler == 0 && gone && JobRegistry.discards_deserialization_error(name))
        raise e
      end
      nil
    end
  end
end
