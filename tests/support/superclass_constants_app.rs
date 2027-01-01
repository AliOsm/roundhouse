//! Classes whose constants extend their superclass's through `superclass::`, as hexapdf's form fields write. Run on
//! Ruby 4.0.9 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/services/room.rb", "module Room\nend\n")
        .write("app/services/room/shelf.rb", SHELF)
        .write("app/services/room/drawer.rb", DRAWER)
        .write(
            "app/services/shelf.rb",
            "class Shelf\n  FIELDS = [:wrong].freeze\nend\n",
        )
}

const SHELF: &str = r##"module Room
  class Shelf
    FIELDS = [:label, :width].freeze
    FLAGS = { open: 1 }.freeze
    WIDE = 9

    module Limits
      MOST = 4
    end
  end
end
"##;

// `Shelf` here is `Room::Shelf`, not the top-level one.
const DRAWER: &str = r##"module Room
  class Drawer < Shelf
    FIELDS = (superclass::FIELDS + [:depth]).freeze
    FLAGS = superclass::FLAGS.merge({ locked: 2 }).freeze
    MOST = superclass::Limits::MOST + 1
  end

  class Tray < Drawer
    FIELDS = (self.superclass::FIELDS + [:lid]).freeze
    # Drawer has none of its own: Shelf's.
    ROOMY = superclass::WIDE * 2
    @labels = superclass::FIELDS + [:tag]

    class << self
      attr_reader :labels
    end

    def self.all = [FIELDS, FLAGS, MOST, ROOMY]
  end

  # The top-level one, not Room's.
  class Crate < ::Shelf
    FIELDS = superclass::FIELDS + [:crate]
  end
end
"##;

pub const SCRIPT: &str = r##"got = Room::Tray.all
raise Room::Crate::FIELDS.inspect unless Room::Crate::FIELDS == [:wrong, :crate]
raise Room::Tray.labels.inspect unless Room::Tray.labels == [:label, :width, :depth, :tag]
raise got.inspect unless got == [[:label, :width, :depth, :lid], { open: 1, locked: 2 }, 5, 18]
puts "superclass constants OK"
"##;
