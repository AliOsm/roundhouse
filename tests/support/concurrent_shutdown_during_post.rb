# Run over the spinel port alone: `spawn_worker` is the port's own.
class ShutDuringPost < Concurrent::ThreadPoolExecutor
  private

  def spawn_worker
    shutdown
    super
  end
end

ran = Queue.new
pool = ShutDuringPost.new(max_threads: 1)
raise "post" unless pool.post { ran.push(1) }
raise "wait_for_termination" unless pool.wait_for_termination(5)
raise "the task did not run" unless ran.size == 1
