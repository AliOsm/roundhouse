//! Regressions for Pagy 43 `Pagy#in` / `Pagy::Countless#in` and CRuby polymorphic
//! `redirect_to(record)` / `redirect_to([parent, record])` resolution.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

#[test]
fn pagy43_in_method_and_polymorphic_record_redirect() {
    let fixture = roundhouse::fixtures::real_blog();
    let lock = std::fs::read_to_string(fixture.join("Gemfile.lock"))
        .unwrap()
        .replacen("\n    rack (", "\n    pagy (43.6.2)\n    rack (", 1)
        .replacen("DEPENDENCIES\n", "DEPENDENCIES\n  pagy\n", 1);

    let run = emit_and_run::real_blog()
        .write("Gemfile.lock", &lock)
        .edit(
            "config/routes.rb",
            "root \"articles#index\"",
            "root \"articles#index\"\n  get \"/paged\", to: \"paged#index\"\n  get \"/paged_countless\", to: \"paged#countless\"\n  get \"/jump/:id\", to: \"paged#jump\"",
        )
        .write(
            "app/controllers/paged_controller.rb",
            r##"class PagedController < ApplicationController
  include Pagy::Method

  def index
    @pagy, @rows = pagy(:offset, Article.order(:id), limit: 2)
    render plain: "#{@pagy.page}|#{@pagy.in}|#{@pagy.count}|#{@pagy.pages}|#{@rows.map(&:title).join(",")}"
  end

  def countless
    @pagy, @rows = pagy(:countless, Article.order(:id), limit: 2)
    render plain: "#{@pagy.page}|#{@pagy.in}|#{@rows.map(&:title).join(",")}"
  end

  def jump
    target = find_target(params[:id])
    redirect_to target, notice: "jumped"
  end

  private

  def find_target(id)
    Article.find(id)
  end
end
"##,
        )
        .run_ruby(
            r##"
5.times { |i| Article.create!(title: "Item #{i + 1}", body: "body content for article #{i + 1}") }

status, _headers, body = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/paged",
  "QUERY_STRING" => "page=2",
  "rack.input" => StringIO.new("")
})
text = body.each.to_a.join
raise "paged status=#{status} text=#{text.inspect}" unless status == 200
raise "expected page 2 with 2 items of 5: #{text.inspect}" unless text == "2|2|5|3|Item 3,Item 4"

status_last, _headers_last, body_last = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/paged",
  "QUERY_STRING" => "page=3",
  "rack.input" => StringIO.new("")
})
text_last = body_last.each.to_a.join
raise "paged last status=#{status_last} text=#{text_last.inspect}" unless status_last == 200 && text_last == "3|1|5|3|Item 5"

status_cl, _headers_cl, body_cl = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/paged_countless",
  "QUERY_STRING" => "page=3",
  "rack.input" => StringIO.new("")
})
text_cl = body_cl.each.to_a.join
raise "countless status=#{status_cl} text=#{text_cl.inspect}" unless status_cl == 200 && text_cl == "3|1|Item 5"

art = Article.order(:id).first
status2, headers2, _body2 = Main.run_rack({
  "REQUEST_METHOD" => "GET",
  "PATH_INFO" => "/jump/#{art.id}",
  "QUERY_STRING" => "",
  "rack.input" => StringIO.new("")
})
loc = headers2["location"] || headers2["Location"]
raise "redirect status=#{status2} loc=#{loc.inspect}" unless status2 == 302 && loc.to_s.end_with?("/articles/#{art.id}")

puts "wave10c_ok"
"##,
        );
    run.assert_passes();
    assert!(run.stdout.contains("wave10c_ok"), "{}", run.stdout);
}
