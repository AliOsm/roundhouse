//! A controller and a plain class that call their delegated methods with and without an argument, with a keyword, and with
//! a block.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/services/card_printer.rb", "class CardPrinter\n  def label(size = 3)\n    \"card \" + size.to_s\n  end\n\n  def stamp(ink:)\n    \"stamp \" + ink\n  end\n\n  def fold(times)\n    yield(times)\n  end\nend\n")
        .edit("app/controllers/articles_controller.rb", "class ArticlesController < ApplicationController\n", "class ArticlesController < ApplicationController\n  delegate :label, :stamp, :fold, to: :printer\n")
        .edit("app/controllers/articles_controller.rb", "  def index\n", "  def printer = CardPrinter.new\n\n  def index\n    folded = fold(2) { |times| times * 2 }\n    response.headers[\"X-Cards\"] = [label, label(4), stamp(ink: \"red\"), folded.to_s].join(\", \")\n")
        .edit("test/controllers/articles_controller_test.rb", "    get articles_url\n    assert_response :success\n", "    get articles_url\n    assert_response :success\n    assert_equal \"card 3, card 4, stamp red, 4\", response.headers[\"X-Cards\"]\n")
}

pub fn class_app() -> emit_and_run::Overlay {
    app().write("app/services/card_shelf.rb", SHELF)
}

const SHELF: &str = r##"class CardShelf
  attr_reader :printer
  delegate :label, :stamp, :fold, to: :printer

  def initialize
    @printer = CardPrinter.new
  end

  def all
    folded = fold(2) { |times| times * 2 }
    [label, label(4), stamp(ink: "red"), folded.to_s].join(", ")
  end
end
"##;

pub const SCRIPT: &str = r##"got = CardShelf.new.all
raise got unless got == "card 3, card 4, stamp red, 4"
puts "class delegate shapes OK"
"##;
