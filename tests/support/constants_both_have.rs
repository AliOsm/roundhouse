//! Constants of Ruby's and its bundled libraries that Spinel has as well: read, compared, rescued and matched in `case`.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("config/application.rb", "require \"rails\"\nrequire \"net/http\"\nrequire \"uri\"\nrequire \"json\"\nrequire \"date\"\nrequire \"zlib\"\nmodule Library\n  class Application < Rails::Application\n  end\nend\n")
        .write("app/services/desk.rb", DESK)
}

const DESK: &str = r##"class Desk
  GONE = [Errno::EHOSTDOWN, Errno::ESHUTDOWN, Errno::EPROTO].freeze

  def self.told(error)
    raise error, "shelf"
  rescue Errno::EHOSTDOWN => e
    "down #{e.message}"
  rescue *GONE => e
    "gone #{e.class}"
  rescue SystemCallError => e
    "other #{e.class}"
  end

  def self.kind(answer)
    case answer
    when Net::HTTPUnauthorized, Net::HTTPForbidden then "refused"
    when Net::HTTPNotFound then "missing"
    when Net::HTTPSuccess then "fine"
    else "unknown"
    end
  end

  def self.answers
    [Net::HTTPUnauthorized.new("1.1", "401", "a"), Net::HTTPForbidden.new("1.1", "403", "b"), Net::HTTPNotFound.new("1.1", "404", "c"),
     Net::HTTPNoContent.new("1.1", "204", "d"), Net::HTTPBadRequest.new("1.1", "400", "e")].map { |answer| kind(answer) }
  end

  def self.bad?(answer) = answer.is_a?(Net::HTTPBadRequest)

  def self.letter?(text) = URI.parse(text).is_a?(URI::MailTo)

  def self.unpacked(bytes)
    Zlib::Inflate.inflate(bytes)
  rescue Zlib::BufError => e
    "cut short: #{e.message}"
  end

  def self.written(number)
    JSON.generate(number)
  rescue JSON::GeneratorError => e
    e.class.name
  end

  def self.before_the_end?(day) = (day <=> Date::Infinity.new) == -1

  def self.errors = [Zlib::BufError, JSON::GeneratorError].map { |error| error.name }

  def self.released = RUBY_RELEASE_DATE.length
end
"##;

pub const SCRIPT: &str = r##"def check(what, got, want)
  raise "#{what}: #{got.inspect}, want #{want.inspect}" unless got == want
end
check "a host that is down", Desk.told(Errno::EHOSTDOWN), "down Host is down - shelf"
check "one of a list", [Desk.told(Errno::ESHUTDOWN), Desk.told(Errno::EPROTO)], ["gone Errno::ESHUTDOWN", "gone Errno::EPROTO"]
check "another", Desk.told(Errno::ETXTBSY), "other Errno::ETXTBSY"
check "answers", Desk.answers, ["refused", "refused", "missing", "fine", "unknown"]
check "one answer", [Desk.bad?(Net::HTTPBadRequest.new("1.1", "400", "e")), Desk.bad?(Net::HTTPConflict.new("1.1", "409", "f"))], [true, false]
check "a letter", [Desk.letter?("mailto:a@example.com"), Desk.letter?("https://example.com")], [true, false]
check "bytes cut short", Desk.unpacked("x\x9C\x03".b), "cut short: buffer error"
check "a number JSON has not", [Desk.written(Float::NAN), Desk.written(1)], ["JSON::GeneratorError", "1"]
check "a day", Desk.before_the_end?(Date.new(2020, 1, 1)), true
check "the errors' names", Desk.errors, ["Zlib::BufError", "JSON::GeneratorError"]
check "a date", Desk.released, 10
puts "constants passed"
"##;
