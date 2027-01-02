//! A module holding only classes, read as a value. The test passes on Ruby 4.0.9.

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .write("app/models/press.rb", PRESS)
        .write("app/models/press/papers/bond.rb", "class Press::Papers::Bond\nend\n")
        .write("app/models/press/papers/thin.rb", "class Press::Papers::Thin\n  def sheets\n    5\n  end\nend\n")
        .write("app/models/press/maps/wall.rb", "class Press::Maps::Wall\n  def folds\n    7\n  end\nend\n")
        .write("app/models/press/papers/desk_pad.rb", "class Press::Papers::DeskPad\n  OWNER = Desk\nend\n")
        .write("app/models/press/inks/black.rb", "class Press::Inks::Black\nend\n")
        .write("app/models/desk/legs/oak.rb", "class Desk::Legs::Oak < ApplicationRecord\n  self.table_name = \"articles\"\nend\n")
        .write("app/models/desk.rb", DESK)
        .write("app/models/catalog/entry.rb", ENTRY)
        .write("app/models/shelf.rb", SHELF)
        .write("app/models/fittings/boards/plank.rb", PLANK)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/desk_test.rb";

const PRESS: &str = r##"module Press
  def self.label
    "press"
  end

  module Forms
    class Sheet
      attr_accessor :margin

      class Margin
        attr_accessor :width
      end
    end
  end
end
"##;

const ENTRY: &str =
    "class Catalog::Entry < ApplicationRecord\n  self.table_name = \"articles\"\nend\n";

/// The module's only class inherits from the class that reads the module.
const SHELF: &str = r##"class Shelf
  BOARDS = Fittings::Boards
  TITLE = Fittings::Boards.name
  LOOKUP = -> { Fittings::Boards.const_get(:Plank) }

  def plank
    BOARDS::Plank.new
  end

  def rows
    2
  end
end
"##;

const PLANK: &str = r##"module Fittings
  module Boards
    class Plank < Shelf
      def rows
        super + 1
      end
    end
  end
end
"##;

const DESK: &str = r##"class Desk
  KIT = Press::Forms
  LIST = Catalog
  ITEM = Press::Papers.const_get(:Thin)
  MAPS = Press::Maps.freeze
  INKS = Press::Inks
  TINT = proc { Press::Inks.const_get(:Black) }.call
  LEGS = Desk::Legs

  def self.kit
    Press::Forms
  end

  def sheet
    KIT::Sheet.new
  end

  def width
    one = sheet
    one.margin ||= KIT::Sheet::Margin.new
    one.margin.width = 3
    one.margin.width
  end
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class DeskTest < ActiveSupport::TestCase
  test "a module of classes is a value" do
    assert_equal 3, Desk.new.width
    assert_equal "Press::Forms", Desk::KIT.name
    assert_equal "Press::Forms", Desk.kit.name
    assert_equal "Catalog", Desk::LIST.name
    assert_equal "Press::Inks", Desk::INKS.name
    assert_equal "Desk::Legs", Desk::LEGS.name
    assert_equal "press", Press.label
  end

  test "a class of the module is asked for as the file loads" do
    assert_equal 5, Desk::ITEM.new.sheets
    assert_equal "Press::Inks::Black", Desk::TINT.name
    assert_equal "Desk", Press::Papers::DeskPad::OWNER.name
    assert_equal 7, Desk::MAPS::Wall.new.folds
  end

  test "a class of the module inherits from the class that reads it" do
    assert_equal "Fittings::Boards", Shelf::BOARDS.name
    assert_equal "Fittings::Boards", Shelf::TITLE
    assert_equal 3, Shelf::LOOKUP.call.new.rows
    assert_equal 3, Shelf.new.plank.rows
    assert_equal 3, Fittings::Boards::Plank.new.rows
  end
end
"##;
