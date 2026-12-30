//! The app `emit_and_run::accessor_without_default` and its native half run: `mattr_*` / `cattr_*` with no `default:`,
//! whose variable Rails sets to nil only where nothing has set it.

use super::emit_and_run;
use emit_and_run::Overlay;

pub fn app() -> Overlay {
    emit_and_run::real_blog()
        .write("app/services/gateway.rb", "class Gateway\n  mattr_accessor :api_key\n  cattr_writer :region\n\n  def self.region_seen\n    @@region\n  end\nend\n")
        .write(
            "app/services/tunable.rb",
            "module Tunable\n  extend ActiveSupport::Concern\n\n  included do\n    cattr_accessor :level\n    self.level = 5\n    mattr_accessor :mode\n  end\nend\n",
        )
        .write("app/services/engine.rb", "class Engine\n  include Tunable\nend\n")
        .write("app/services/base_limit.rb", "class BaseLimit\n  mattr_accessor :limit, default: 7\nend\n")
        .write("app/services/child_limit.rb", "class ChildLimit < BaseLimit\n  mattr_accessor :limit\nend\n")
        .write(
            "app/services/guarded.rb",
            "class Guarded\n  def self.fill\n    @@late = nil\n  end\n\n  def self.late\n    defined?(@@late) ? \"set\" : \"unset\"\n  end\nend\n",
        )
        .edit(
            "app/models/article.rb",
            "class Article < ApplicationRecord\n",
            "class Article < ApplicationRecord\n  cattr_accessor :banner\n",
        )
}

/// Every expected value is Rails 8.1's.
pub const CHECK: &str = r#"
raise "starts nil" unless Gateway.api_key.nil?
Gateway.api_key = "secret"
raise "written" unless Gateway.api_key == "secret" && Gateway.new.api_key == "secret"
raise "writer alone starts nil" unless Gateway.region_seen.nil?
Gateway.region = "eu"
raise "writer alone" unless Gateway.region_seen == "eu"
raise "the block's write stays" unless Engine.level == 5 && Engine.new.level == 5
raise "nothing set it" unless Engine.mode.nil?
raise "the parent's value stays" unless ChildLimit.limit == 7 && BaseLimit.limit == 7
before = Guarded.late
Guarded.fill
raise "set to nil is set" unless [before, Guarded.late] == ["unset", "set"]
raise "a model's" unless Article.banner.nil?
Article.banner = "hello"
raise "a model's write" unless Article.banner == "hello" && Article.new.banner == "hello"
puts "ALL OK"
"#;
