//! Scopes and class methods that query through `self`, called on a class below the one that writes them. What they answer is
//! Rails 8.1's. Shared by `emit_and_run::inherited_class_queries` (ruby) and `spinel_toolchain::inherited_class_queries`.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit("db/schema.rb", "create_table \"articles\", force: :cascade do |t|\n", "create_table \"articles\", force: :cascade do |t|\n    t.string \"type\"\n")
        .write(
            "app/models/application_record.rb",
            r##"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class

  scope :from_second, -> { where(id: 2..) }

  def self.up_to(last)
    where(id: ..last).count
  end

  def self.total
    count
  end

  def self.both(last)
    up_to(last) + total
  end

  def self.label
    "base:#{count}"
  end

  def self.layered
    count
  end

  def self.plus
    count + yield
  end

  def peers
    self.class.up_to(id)
  end
end
"##,
        )
        .write(
            "app/models/ledger/base.rb",
            r##"module Ledger
  class Base < ApplicationRecord
    self.abstract_class = true

    PAGE = 2

    scope :paged, -> { order(:id).limit(PAGE) }

    def self.named(title)
      where(title: Names.plain(title)).pluck(:id)
    end

    def self.label
      super + "!"
    end
  end
end
"##,
        )
        .write("app/models/ledger/names.rb", "module Ledger\n  module Names\n    def self.plain(title)\n      title.downcase\n    end\n  end\nend\n")
        .edit("app/models/article.rb", "class Article < ApplicationRecord\n", "class Article < Ledger::Base\n  def self.titled(title)\n    where(title: title).count\n  end\n\n  def self.span(low:, high: 100)\n    where(id: low..high).pluck(:id)\n  end\n\n  def self.late\n    where(\"id > 1\").pluck(:id)\n  end\n\n  def self.layered\n    super + 100\n  end\n\n  def self.plus\n    super * 2\n  end\n\n")
        .write("app/models/special.rb", "class Special < Article\n  def self.titled(title)\n    super + 10\n  end\n\n  def self.span(low:, high: 100)\n    super\n  end\n\n  def self.late\n    []\n  end\n\n  def self.layered\n    super + 1000\n  end\n\n  def self.plus\n    super + 7\n  end\nend\n\nclass Special\n  def self.late\n    super + [0]\n  end\nend\n")
        .write(
            "app/models/query_probe.rb",
            r##"class QueryProbe
  def self.abstract
    [Article.up_to(2), Comment.up_to(3), Article.total, Comment.total, Article.both(1), Comment.from_second.count].inspect
  end

  def self.named
    [Article.named("A"), Article.paged.pluck(:id), Article.label, Comment.label].inspect
  end

  def self.related
    [Article.where(id: 2..3).up_to(2), Article.find(1).comments.up_to(1), Article.find(2).peers].inspect
  end

  def self.forwarded
    [Special.span(low: 1), Special.span(low: 1, high: 3), Article.span(low: 3), Special.late].inspect
  end

  def self.layers
    [Special.layered, Article.layered, Comment.layered, Special.plus { 5 }, Article.plus { 5 }, Comment.plus { 5 }].inspect
  end

  def self.sti
    [Special.total, Special.up_to(9), Special.both(9), Special.from_second.pluck(:id), Special.titled("a"), Special.titled("s"), Special.named("S"), Special.label].inspect
  end
end
"##,
        )
}

pub const SCRIPT: &str = r##"
["a", "b", "c"].each { |title| Article.create!(title: title, body: "a body long enough") }
Special.create!(title: "s", body: "a body long enough")
[1, 1, 2, 2].each { |id| Comment.create!(article_id: id, commenter: "x", body: "y") }
def check(name, got, want)
  raise "#{name}: #{got}, not #{want}" unless got == want
end
check("abstract", QueryProbe.abstract, "[2, 3, 4, 4, 5, 3]")
check("named", QueryProbe.named, "[[1], [1, 2], \"base:4!\", \"base:4\"]")
check("related", QueryProbe.related, "[1, 1, 2]")
check("sti", QueryProbe.sti, "[1, 1, 2, [4], 10, 11, [4], \"base:1!\"]")
check("forwarded", QueryProbe.forwarded, "[[4], [], [3, 4], [4, 0]]")
check("layers", QueryProbe.layers, "[1101, 104, 4, 19, 18, 9]")
puts "inherited class queries passed"
"##;
