# Run over the spinel port alone: `spawn_worker` is the port's own.
class EndDuringPost < Concurrent::ThreadPoolExecutor
  attr_reader :worker

  def initialize(ending)
    super(max_threads: 1)
    @ending = ending
  end

  def ended?
    @ender.join
    wait_for_termination(5)
  end

  private

  def spawn_worker
    @worker = super
    Thread.pass until @worker.stop?
    @ender = Thread.new { @ending == :kill ? kill : shutdown }
    Thread.pass until @ender.stop?
    @worker
  end
end

ran = Queue.new
pool = EndDuringPost.new(:shutdown)
raise "post" unless pool.post { ran.push(1) }
raise "shutdown" unless pool.ended?
raise "the task did not run" unless ran.size == 1

gate = Queue.new
pool = EndDuringPost.new(:kill)
pool.post do
  gate.pop
  ran.push(2)
end
raise "kill" unless pool.ended?
gate.push(1)
pool.worker.join
raise "the task went on after kill" unless ran.size == 1
