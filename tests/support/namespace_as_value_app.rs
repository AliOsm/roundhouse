//! A module holding only classes, read as a value. The test passes on Ruby 4.0.9.

use super::emit_and_run::{Overlay, real_blog};

pub fn app() -> Overlay {
    real_blog()
        .write("app/models/press.rb", PRESS)
        .write("app/models/desk.rb", DESK)
        .write(TEST, ANSWERS)
}

pub const TEST: &str = "test/models/desk_test.rb";

const PRESS: &str = r##"module Press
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

const DESK: &str = r##"class Desk
  KIT = Press::Forms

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
  end
end
"##;
