//! `break value` answers the call whose block it leaves, in place of what the method returns.

use roundhouse::build_target::BuildTarget;

use super::emit_and_run;

const MODEL: &str = r#"class Breaks
  def up = 3.upto(5) { |i| break "s" if i == 4 }
  def times = 3.times { |i| break "s" if i == 1 }
  def each = [1, 2].each { |i| break "s" if i == 1 }
  def bare = 3.upto(5) { |i| break if i == 4 }
  def same = 3.times { |i| break i if i == 1 }
  def inner = 3.upto(5) { |i| [1].each { |j| break j.to_s } }
  def loops = [1, 2].each { |i| while true do break end }
  def mapped = [1, 2].map { |i| break :none if i == 3; i }
  def klass = 3.times { |i| break String if i == 1 }
  def self.install = Breaks.define_method(:late) { break "s" }
  def banged
    xs = [1, 2]
    xs.map! { |i| break :done if i == 2; i.to_s }
    xs
  end
end
"#;

#[test]
fn a_call_is_typed_with_what_its_block_breaks_with() {
    let (tree, errors) = emit_and_run::empty_app().write("app/models/breaks.rb", MODEL).emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let rbs = std::fs::read_to_string(tree.join("app/models/breaks.rbs")).unwrap();
    for line in [
        "def up: () -> (Integer | String)\n",
        "def times: () -> (Integer | String)\n",
        "def each: () -> (String | Array[Integer])\n",
        "def bare: () -> Integer?\n",
        "def same: () -> Integer\n",
        "def inner: () -> Integer\n",
        "def loops: () -> Array[Integer]\n",
        "def mapped: () -> (Symbol | Array[Integer])\n",
        "def klass: () -> (Integer | singleton(String))\n",
        "def self.install: () -> Symbol\n",
        "def banged: () -> Array[(Integer | String)]\n",
    ] {
        assert!(rbs.contains(line), "{line}{rbs}");
    }
}
