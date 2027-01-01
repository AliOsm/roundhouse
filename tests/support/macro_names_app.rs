//! Class macros that name what they define by adding strings (`name + "="`) and end on the name they were given, as
//! httpclient's `attr_proxy` and `attr_config` do. Run on Ruby 4.0.9 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/services/drawer.rb", DRAWER).write("app/services/desk.rb", DESK)
}

const DRAWER: &str = r##"class Drawer
  class << self
    private

    def attr_noted(symbol)
      name = symbol.to_s
      ivar_name = "@#{name}"
      define_method(name) {
        instance_variable_get(ivar_name)
      }
      define_method("#{name}=") { |rhs|
        if instance_variable_get(ivar_name) != rhs
          instance_variable_set(ivar_name, rhs)
          note
        end
      }
      symbol
    end
  end

  attr_noted :label
  attr_noted :depth
  attr_reader :notes

  def initialize
    @label = nil
    @depth = 1
    @notes = 0
  end

  private

  def note
    @notes += 1
  end
end
"##;

const DESK: &str = r##"class Desk
  class << self
    private

    def attr_proxy(symbol, assignable = false)
      name = symbol.to_s
      define_method(name) {
        @drawer.__send__(name)
      }
      if assignable
        aname = name + '='
        define_method(aname) { |rhs|
          @drawer.__send__(aname, rhs)
        }
      end
    end

    def attr_asked(symbol)
      define_method(symbol.to_s + "_" + "set" + "?") { !@drawer.__send__(symbol).nil? }
    end
  end

  attr_proxy(:label, true)
  attr_proxy :depth, true
  attr_proxy(:notes)
  attr_asked :label

  def initialize
    @drawer = Drawer.new
  end

  def self.run
    desk = new
    got = [desk.label, desk.label_set?, desk.depth, desk.notes]
    desk.label = "pens"
    desk.label = "pens"
    desk.depth = 3
    got + [desk.label, desk.label_set?, desk.depth, desk.notes, desk.respond_to?(:notes=)]
  end
end
"##;

pub const SCRIPT: &str = r##"got = Desk.run
raise got.inspect unless got == [nil, false, 1, 0, "pens", true, 3, 2, false]
puts "macro names OK"
"##;
