//! The Ruby lane of `support/importmap_map_app.rs`, and what `Importmap::Map` does on CRuby alone.

use super::importmap_map_app::{TEST, app};

#[test]
fn an_import_map_built_at_run_time() {
    app().run_test(TEST).assert_passes();
}

const FILE: &str = "test/models/script_file_test.rb";

/// Not on Spinel, which evaluates no file and has no object to hand a map as its resolver.
#[test]
fn an_import_map_reads_a_file_and_asks_its_resolver() {
    app()
        .write("lib/scripts.rb", "pin \"far\", to: \"https://x.dev/far.js\"\n")
        .write("lib/broken.rb", "typo \"far\"\n")
        .write(
            FILE,
            r##"require "test_helper"
require "minitest/mock"

class ScriptFileTest < ActiveSupport::TestCase
  class Cdn
    def path_to_asset(path) = "/assets/#{path}"
    def asset_integrity(path) = "sha384-#{path.length}"
  end

  test "a file is drawn" do
    map = Importmap::Map.new.draw("lib/scripts.rb")
    assert_equal ["far"], map.packages.keys
    assert_raises(Importmap::Map::InvalidFile) { Importmap::Map.new.draw("lib/broken.rb") }
  end

  test "the resolver answers" do
    map = Importmap::Map.new
    map.enable_integrity!
    map.pin "x"
    json = JSON.parse(map.to_json(resolver: Cdn.new))
    assert_equal({ "x" => "/assets/x.js" }, json["imports"])
    assert_equal({ "/assets/x.js" => "sha384-4" }, json["integrity"])
  end

  test "a mock without hashes answers no integrity" do
    mock = Minitest::Mock.new
    2.times { mock.expect(:path_to_asset, "/assets/x-1.js", ["x.js"]) }
    map = Importmap::Map.new
    map.pin "x"
    assert_equal({ "imports" => { "x" => "/assets/x-1.js" } }, JSON.parse(map.to_json(resolver: mock)))
  end
end
"##,
        )
        .run_test(FILE)
        .assert_passes();
}
