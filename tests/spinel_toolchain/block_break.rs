use super::emit_and_run;

const MODEL: &str = r#"class Breaks
  def up(at) = 3.upto(5) { |i| break "s" if i == at }
  def times(at) = 3.times { |i| break "s" if i == at }
  def each(at) = [1, 2].each { |i| break "s" if i == at }
  def bare(at) = 3.upto(5) { |i| break if i == at }
end
"#;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_block_breaks_with_a_value_natively() {
    let run = emit_and_run::empty_app().write("app/models/breaks.rb", MODEL).run_spinel_slim(
        &[],
        r#"b = Breaks.new
got = [b.up(4), b.up(9), b.times(1), b.times(9), b.each(1), b.each(9), b.bare(4), b.bare(9)]
raise "got #{got.inspect}" unless got == ["s", 3, "s", 3, "s", [1, 2], nil, 3]
puts "breaks passed"
"#,
    );
    run.assert_passes();
    assert!(run.stdout.contains("breaks passed"), "{}", run.stdout);
}
