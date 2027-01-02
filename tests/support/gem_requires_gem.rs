//! A gem whose entry file is an empty module, its files required by the gem that uses them, as google-apis-core's are by
//! google-apis-storage_v1, and a file of a gem only that gem depends on, as google-cloud-storage requires
//! google-cloud-errors' through google-cloud-core. The answers are Ruby 4.0.9's on the gems as written.

use super::emit_and_run;

const GEMS: &str = "vendor/bundle/ruby/3.4.0/gems";

pub fn app() -> emit_and_run::Overlay {
    let fixture = roundhouse::fixtures::real_blog();
    let lock = std::fs::read_to_string(fixture.join("Gemfile.lock")).unwrap();
    let lock = lock
        .replacen("\n    rack (", "\n    paper-base (1.0.0)\n      paper-errors (~> 1.0)\n    paper-cards (1.0.0)\n      paper-base (~> 1.0)\n    paper-errors (1.0.0)\n    rack (", 1)
        .replacen("DEPENDENCIES\n", "DEPENDENCIES\n  paper-cards\n", 1);
    assert!(lock.contains("paper-base (~> 1.0)") && lock.contains("  paper-cards\n"), "the fixture's Gemfile.lock changed shape");
    emit_and_run::real_blog()
        .write("Gemfile", &(std::fs::read_to_string(fixture.join("Gemfile")).unwrap() + "gem \"paper-cards\"\n"))
        .write("Gemfile.lock", &lock)
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write(&format!("{GEMS}/paper-base-1.0.0/lib/paper/base.rb"), BASE)
        .write(&format!("{GEMS}/paper-base-1.0.0/lib/paper/base/format.rb"), FORMAT)
        .write(&format!("{GEMS}/paper-base-1.0.0/lib/paper/base/trim.rb"), TRIM)
        .write(&format!("{GEMS}/paper-base-1.0.0/lib/paper/base/unused.rb"), UNUSED)
        .write(&format!("{GEMS}/paper-cards-1.0.0/lib/paper/cards.rb"), CARDS)
        .write(&format!("{GEMS}/paper-errors-1.0.0/lib/paper/errors.rb"), ERRORS)
        .write("app/models/reader_card.rb", READER_CARD)
}

const BASE: &str = "module Paper\n  module Base\n  end\nend\n";

const FORMAT: &str = r##"require "paper/base/trim"

module Paper
  module Base
    module Format
      def label = "<#{Trim.call(text)}>"
    end
  end
end
"##;

const TRIM: &str = "module Paper\n  module Base\n    module Trim\n      def self.call(text) = text.strip\n    end\n  end\nend\n";

const UNUSED: &str = "module Paper\n  module Base\n    module Unused\n    end\n  end\nend\n";

const ERRORS: &str = "module Paper\n  class BlankError < StandardError\n  end\nend\n";

const CARDS: &str = r##"require "paper/base/format"
require "paper/errors"

module Paper
  module Cards
    class Card
      include Paper::Base::Format

      attr_reader :text

      def initialize(text:)
        raise Paper::BlankError, "no text" if text.strip.empty?

        @text = text
      end
    end
  end
end
"##;

const READER_CARD: &str = "class ReaderCard\n  def self.label(name) = Paper::Cards::Card.new(text: name).label\nend\n";

pub const ASSERTIONS: &str = r##"got = ReaderCard.label(" Ann ")
raise "label #{got.inspect}" unless got == "<Ann>"
blank = begin
  ReaderCard.label(" ")
rescue Paper::BlankError => e
  e.message
end
raise "blank #{blank.inspect}" unless blank == "no text"
puts "gem requires gem OK"
"##;
