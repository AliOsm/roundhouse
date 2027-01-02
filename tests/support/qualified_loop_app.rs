//! A `define_method` loop over a constant another class body assigns, named by its qualified path
//! (mission_control-jobs' `ActiveJob::JobsRelation::STATUSES.each do |status| define_method "#{status}?"`).
//! Shared by `emit_and_run::qualified_loop_constant` (ruby) and `spinel_toolchain::qualified_loop_constant`.

use super::emit_and_run;

pub const LIST: &str = "class StatusList\n  STATUSES = %i[pending failed]\nend\n";
const PROXY: &str = "class StatusProxy\n  attr_accessor :status\n\n  StatusList::STATUSES.each do |status|\n    define_method \"#{status}?\" do\n      self.status == status\n    end\n  end\nend\n";
pub const SCRIPT: &str = "p = StatusProxy.new\np.status = :failed\ngot = [p.pending?, p.failed?]\nraise \"got #{got.inspect}\" unless got == [false, true]\nputs \"qualified loop passed\"\n";

pub fn app(list: &str) -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/status_list.rb", list).write("app/models/status_proxy.rb", PROXY)
}

const DATA_DEFINE_ARRAY: &str = r##"module Sync
  class Ownership
    STATES = %i[scheduled queued running].freeze

    Result = Data.define(:state_counts) do
      Ownership::STATES.each do |candidate|
        define_method("#{candidate}_count") { state_counts.fetch(candidate) }
      end
    end
  end
end
"##;

pub const DATA_DEFINE_ARRAY_SCRIPT: &str = r##"r = Sync::Ownership::Result.new(state_counts: { scheduled: 2, queued: 5, running: 1 })
got = [r.scheduled_count, r.queued_count, r.running_count]
raise "got #{got.inspect}" unless got == [2, 5, 1]
puts "data define array passed"
"##;

pub fn data_define_array_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/sync/ownership.rb", DATA_DEFINE_ARRAY)
}

const NESTED_SIBLING_LIST: &str = "module Nested\n  class StatusList\n    STATUSES = %i[pending failed].freeze\n  end\nend\n";
const NESTED_SIBLING_PROXY: &str = "module Nested\n  class Proxy\n    attr_accessor :status\n\n    StatusList::STATUSES.each do |status|\n      define_method \"#{status}?\" do\n        self.status == status\n      end\n    end\n  end\nend\n";

pub const NESTED_SIBLING_SCRIPT: &str = "p = Nested::Proxy.new\np.status = :failed\ngot = [p.pending?, p.failed?]\nraise \"got #{got.inspect}\" unless got == [false, true]\nputs \"nested sibling passed\"\n";

pub fn nested_sibling_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/nested/status_list.rb", NESTED_SIBLING_LIST)
        .write("app/models/nested/proxy.rb", NESTED_SIBLING_PROXY)
}

const DATA_DEFINE_HASH: &str = r##"module Sync
  class Ownership
    MAP = { ready: "ok", failed: "no" }.freeze

    Labeler = Data.define(:prefix) do
      Ownership::MAP.each do |k, v|
        define_method("#{k}_label") { "#{prefix}:#{v}" }
      end
    end
  end
end
"##;

pub const DATA_DEFINE_HASH_SCRIPT: &str = r##"l = Sync::Ownership::Labeler.new(prefix: "job")
got = [l.ready_label, l.failed_label]
raise "got #{got.inspect}" unless got == ["job:ok", "job:no"]
puts "data define hash passed"
"##;

pub fn data_define_hash_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/sync/ownership.rb", DATA_DEFINE_HASH)
}

const CONCERN_MAP_OWNER: &str = r##"module Sync
  class Ownership
    MAP = { ready: "ok", failed: "no" }.freeze
  end
end
"##;

const CONCERN_MAP_HELPER: &str = r##"module Sync
  module MapLabels
    extend ActiveSupport::Concern

    included do
      Ownership::MAP.each do |k, v|
        define_method("#{k}_label") { v }
      end
    end
  end
end
"##;

const CONCERN_MAP_INCLUDER: &str = r##"module Other
  module Sync
  end

  class Target < ApplicationRecord
    self.table_name = "articles"
    include ::Sync::MapLabels
  end
end
"##;

pub const CONCERN_HASH_SCRIPT: &str = r##"t = Other::Target.new
got = [t.ready_label, t.failed_label]
raise "got #{got.inspect}" unless got == ["ok", "no"]
puts "concern hash passed"
"##;

pub fn concern_hash_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/sync/ownership.rb", CONCERN_MAP_OWNER)
        .write("app/models/sync/map_labels.rb", CONCERN_MAP_HELPER)
        .write("app/models/other/target.rb", CONCERN_MAP_INCLUDER)
}

const ROOTED_MAP_OWNER: &str = r##"module Sync
  class Ownership
    MAP = { ready: "outer_ok", failed: "outer_no" }.freeze
  end
end
"##;

const ROOTED_MAP_READER: &str = r##"class RootedReader
  module Sync
  end

  ::Sync::Ownership::MAP.each do |k, v|
    define_method("#{k}_outer") { v }
  end
end
"##;

pub const ROOTED_HASH_SCRIPT: &str = r##"r = RootedReader.new
got = [r.ready_outer, r.failed_outer]
raise "got #{got.inspect}" unless got == ["outer_ok", "outer_no"]
puts "rooted hash passed"
"##;

pub fn rooted_hash_app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/models/sync/ownership.rb", ROOTED_MAP_OWNER)
        .write("app/models/rooted_reader.rb", ROOTED_MAP_READER)
}
