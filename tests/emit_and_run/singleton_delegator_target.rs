//! A singleton `def_delegators` forwards with the parameters of the class of
//! the class body's last `Const.new` assignment to the ivar.

use super::emit_and_run;

#[test]
fn a_delegator_takes_its_parameters_from_the_last_assignment() {
    let holder = |name: &str, body: &str| {
        format!("require \"forwardable\"\n\nclass {name}\n  class << self\n    extend Forwardable\n    def_delegators :@target, :go\n  end\n\n{body}end\n")
    };
    let run = emit_and_run::empty_app()
        .write("app/services/old_target.rb", "class OldTarget\n  def go = \"old\"\nend\n")
        .write("app/services/new_target.rb", "class NewTarget\n  def go(x) = \"new #{x}\"\nend\n")
        .write("app/models/concerns/carries_old.rb", "module CarriesOld\n  extend ActiveSupport::Concern\n\n  included do\n    @target = OldTarget.new\n  end\nend\n")
        .write("app/services/concern_first.rb", &holder("ConcernFirst", "  include CarriesOld\n  @target = NewTarget.new\n"))
        .write("app/services/concern_last.rb", &holder("ConcernLast", "  @target = NewTarget.new\n  include CarriesOld\n"))
        .write("app/services/written_twice.rb", &holder("WrittenTwice", "  @target = OldTarget.new\n  @target = NewTarget.new\n"))
        .run_ruby(
            "got = [ConcernFirst.go(1), ConcernLast.go, WrittenTwice.go(2)]\nraise got.inspect unless got == [\"new 1\", \"old\", \"new 2\"]\nputs \"passed\"\n",
        );
    run.assert_passes();
}

#[test]
fn an_alias_of_a_delegator_forwards_as_it_does() {
    let run = emit_and_run::empty_app()
        .write("app/services/held.rb", "class Held\n  def go(x) = \"went #{x}\"\nend\n")
        .write(
            "app/services/holder.rb",
            "require \"forwardable\"\n\nclass Holder\n  extend Forwardable\n  def_delegators :@held, :go\n  alias run go\n\n  def initialize\n    @held = Held.new\n  end\nend\n",
        )
        .run_ruby("got = [Holder.new.go(1), Holder.new.run(2)]\nraise got.inspect unless got == [\"went 1\", \"went 2\"]\nputs \"passed\"\n");
    run.assert_passes();
}

#[test]
fn a_loop_of_the_class_body_registers_each() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/curve.rb",
            "class Curve\n  CURVES = { a: { name: \"P-1\" }, b: { name: \"P-2\" } }.freeze\n\n  def self.all\n    @all ||= []\n  end\n\n  def self.register(one)\n    all << one\n  end\n\n  attr_reader :name\n\n  def initialize(name)\n    @name = name\n  end\n\n  CURVES.each_value do |v|\n    register(new(v[:name]))\n  end\nend\n",
        )
        .run_ruby("got = Curve.all.map(&:name)\nraise got.inspect unless got == [\"P-1\", \"P-2\"]\nputs \"passed\"\n");
    run.assert_passes();
}

/// The class itself from the class body and an instance from a method: neither alone is what the parameter holds.
#[test]
fn a_class_body_call_types_the_parameters_it_passes() {
    let (tree, errors) = emit_and_run::real_blog()
        .write(
            "app/models/algo.rb",
            "class Algo\n  attr_reader :maker\n\n  def self.register(one)\n    (@all ||= []) << one\n  end\n\n  def self.from(name)\n    Algo.new(name, StringIO.new(name))\n  end\n\n  def initialize(name, maker)\n    @name = name\n    @maker = maker\n  end\n\n  register(new(\"a\", StringIO))\nend\n",
        )
        .emit(roundhouse::build_target::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let rbs = std::fs::read_to_string(tree.join("app/models/algo.rbs")).unwrap();
    assert!(rbs.contains("attr_reader maker: untyped"), "{rbs}");
}

#[test]
fn a_delegator_to_a_value_of_no_known_class_forwards_every_name() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/shelf.rb",
            "require \"forwardable\"\n\nclass Shelf\n  include Enumerable\n  extend Forwardable\n\n  def_delegators :@books, :each, :size, :dig, :[]\n  def_delegator :@books, :push, :add\n  def_delegators :pages, :fetch\n  alias length size\n\n  def initialize(books)\n    @books = case books\n             when nil then []\n             else books\n             end\n  end\n\n  def pages\n    { a: 1 }\n  end\nend\n",
        )
        .run_ruby(
            "s = Shelf.new([3, 1, 2])\ns.add(9)\ngot = [s.size, s.length, s.sort, s.dig(0), s[1], s.map { |n| n * 2 }, s.fetch(:a), s.fetch(:b, 7), s.fetch(:c) { |k| k.to_s }, Shelf.new(nil).to_a]\nraise got.inspect unless got == [4, 4, [1, 2, 3, 9], 3, 1, [6, 2, 4, 18], 1, 7, \"c\", []]\nputs \"passed\"\n",
        );
    run.assert_passes();
}

#[test]
fn a_later_declaration_wins_over_an_earlier_one() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/wrap.rb",
            "require \"forwardable\"\n\nclass Wrap\n  extend Forwardable\n\n  def empty? = :own\n  def_delegators :@a, :size, :empty?, :first\n  def_delegator :@b, :length, :size\n  alias count size\n\n  def first = :below\n\n  def initialize(a, b)\n    @a = a\n    @b = b\n  end\nend\n",
        )
        .run_ruby("w = Wrap.new([1], \"xx\")\ngot = [w.size, w.count, w.empty?, w.first]\nraise got.inspect unless got == [2, 2, false, :below]\nputs \"passed\"\n");
    run.assert_passes();
}

#[test]
fn a_target_set_beside_another_value_forwards() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/desk.rb",
            "require \"forwardable\"\n\nclass DeskConfig < Hash\n  def strategies(*names)\n    self[:names] = names unless names.empty?\n    self[:names]\n  end\nend\n\nclass DeskManager\n  attr_accessor :config\n\n  def initialize\n    @config = DeskConfig.new\n  end\nend\n\nclass Desk\n  extend Forwardable\n\n  attr_reader :manager, :config\n  def_delegators :config, :strategies\n\n  def initialize(manager)\n    @manager, @config = manager, manager.config.dup\n  end\nend\n",
        )
        .run_ruby("d = Desk.new(DeskManager.new)\nd.strategies(:a, :b)\nraise d.strategies.inspect unless d.strategies == [:a, :b] && d.manager.config.empty?\nputs \"passed\"\n");
    run.assert_passes();
}

#[test]
fn a_class_read_from_a_table_makes_an_instance_not_a_class() {
    let (tree, errors) = emit_and_run::empty_app()
        .write(
            "app/models/makers.rb",
            "class Makers\n  def self.kinds\n    @kinds ||= []\n  end\n\n  def self.table\n    kinds.each_with_object({}) do |kind, found|\n      next unless kind.is_a?(Class)\n\n      found[kind.name] = kind\n    end\n  end\n\n  def self.make(name)\n    table.fetch(name) { raise \"no\" }.new\n  end\n\n  def self.made(name)\n    kind = table[name]\n    kind.new(1)\n  end\nend\n",
        )
        .emit(roundhouse::build_target::BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let rbs = std::fs::read_to_string(tree.join("app/models/makers.rbs")).unwrap();
    assert!(rbs.contains("def self.table: () -> Hash[String, Class]") && !rbs.contains("-> Class"), "{rbs}");
}

#[test]
fn a_target_ivar_of_any_name_forwards() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/bin.rb",
            "require \"forwardable\"\n\nclass Bin\n  extend Forwardable\n\n  def_delegators :@Items, :size\n  def_delegator :@tête, :first, :head\n\n  def initialize(items)\n    @Items = items\n    @tête = items\n  end\nend\n",
        )
        .run_ruby("b = Bin.new([4, 5])\nraise unless b.size == 2 && b.head == 4\nputs \"passed\"\n");
    run.assert_passes();
}

#[test]
fn a_multiple_assignment_keeps_a_value_that_is_a_class_or_its_instance() {
    let run = emit_and_run::empty_app()
        .write(
            "app/services/kit.rb",
            "class Kit\n  def self.label = \"class\"\n  def label = \"instance\"\n\n  def self.pick(flag)\n    kit, count = (flag ? Kit : Kit.new), 1\n    \"#{kit.label} #{count}\"\n  end\nend\n",
        )
        .run_ruby("raise unless [Kit.pick(true), Kit.pick(false)] == [\"class 1\", \"instance 1\"]\nputs \"passed\"\n");
    run.assert_passes();
}
