# frozen_string_literal: true
# connection_pool 3's `ConnectionPool` for Spinel, whose socket packages need no interrupt to be held back.

class ConnectionPool
  class Error < RuntimeError
  end

  class PoolShuttingDownError < Error
  end

  class TimeoutError < ::Timeout::Error
  end

  attr_reader :size

  def initialize(timeout: 5, size: 5, auto_reload_after_fork: true, name: nil, &block)
    raise ArgumentError, "Connection pool requires a block" if block.nil?
    @size = Integer(size)
    raise ArgumentError, "Connection pool size cannot be negative" if @size < 0
    @timeout = Float(timeout)
    @create = block
    @reloads = auto_reload_after_fork
    @held = :"pool-#{object_id}"
    @depth = :"pool-#{object_id}-count"
    @discarded = :"pool-#{object_id}-discard"
    @lock = Mutex.new
    @returned = ConditionVariable.new
    @idle = []
    @since = []
    @made = 0
    @closed = false
    @pid = Process.pid
  end

  def with(timeout: @timeout)
    one = checkout(timeout: timeout)
    begin
      yield one
    ensure
      checkin
    end
  end

  def then(timeout: @timeout)
    one = checkout(timeout: timeout)
    begin
      yield one
    ensure
      checkin
    end
  end

  def checkout(timeout: @timeout)
    here = Thread.current
    # A forked child's own: what its parent held when it forked is still the parent's.
    here[@held] = nil if @reloads && @pid != Process.pid
    one = here[@held]
    if one.nil?
      one = take(timeout)
      here[@held] = one
      here[@depth] = 1
    else
      here[@depth] = here[@depth] + 1
    end
    one
  end

  def checkin(force: false)
    here = Thread.current
    one = here[@held]
    if one.nil?
      raise Error, "no connections are checked out" unless force
      return nil
    end
    if here[@depth] > 1 && !force
      here[@depth] = here[@depth] - 1
      return nil
    end
    here[@held] = nil
    here[@depth] = nil
    discarded = here[@discarded]
    if discarded
      here[@discarded] = nil
      forget
      begin
        discarded.call(one)
      rescue StandardError
        nil
      end
    else
      give(one)
    end
    nil
  end

  # The one this thread holds is not put back; the block is given it then.
  def discard_current_connection(&block)
    Thread.current[@discarded] = block.nil? ? proc { |conn| conn } : block
  end

  def take(timeout)
    deadline = now + timeout
    @lock.synchronize do
      forked
      loop do
        raise PoolShuttingDownError, "ConnectionPool::PoolShuttingDownError" if @closed
        unless @idle.empty?
          @since.pop
          return @idle.pop
        end
        if @made < @size
          one = @create.call
          @made += 1
          return one
        end
        left = deadline - now
        raise TimeoutError, "Waited #{timeout} sec, #{available}/#{@size} available" if left <= 0
        @returned.wait(@lock, left)
      end
    end
  end

  def give(one)
    @lock.synchronize do
      if @closed
        @made -= 1 if @made > 0
        @shutdown.call(one)
      else
        @idle << one
        @since << now
      end
      @returned.broadcast
    end
  end

  def forget
    @lock.synchronize do
      @made -= 1 if @made > 0
      @returned.broadcast
    end
  end

  # A child makes its own: what its parent has open is the parent's.
  def forked
    return if @pid == Process.pid
    @pid = Process.pid
    return unless @reloads
    @made = 0
    @idle.clear
    @since.clear
  end

  def shutdown(&block)
    raise ArgumentError, "shutdown must receive a block" if block.nil?
    @lock.synchronize do
      @shutdown = block
      @closed = true
      @returned.broadcast
      empty_out(block)
    end
    nil
  end

  def reload(&block)
    raise ArgumentError, "shutdown must receive a block" if block.nil?
    @lock.synchronize { empty_out(block) }
    nil
  end

  def empty_out(block)
    until @idle.empty?
      @since.pop
      @made -= 1 if @made > 0
      block.call(@idle.pop)
    end
  end

  def reap(idle_seconds: 60)
    raise ArgumentError, "reap must receive a block" unless block_given?
    raise PoolShuttingDownError, "ConnectionPool::PoolShuttingDownError" if @closed
    @idle.length.times do
      old = []
      @lock.synchronize do
        if !@since.empty? && now - @since[0] > idle_seconds
          @since.shift
          @made -= 1 if @made > 0
          old << @idle.shift
        end
      end
      break if old.empty?
      yield old[0]
    end
    nil
  end

  def available
    @size - @made + @idle.length
  end

  def idle
    @idle.length
  end

  def now
    Process.clock_gettime(Process::CLOCK_MONOTONIC)
  end
end
