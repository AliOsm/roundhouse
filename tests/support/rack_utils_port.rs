//! Run the same `Rack::Utils` + `Rack::QueryParser` error-hierarchy caller
//! against the Rack gem on Ruby and the shared port on Spinel.
use super::emit_and_run;

pub const PROBE_SOURCE: &str = r#"class RackUtilsProbe
  def self.status(value)
    Rack::Utils.status_code(value)
  rescue ArgumentError => e
    "arg_error:#{e.message}"
  end

  def self.roundtrip_escape(text)
    escaped = Rack::Utils.escape(text)
    [escaped, Rack::Utils.unescape(escaped)]
  end

  def self.unescape_checked(text)
    out = Rack::Utils.unescape(text)
    [:ok, out.bytes, out.valid_encoding?]
  rescue ArgumentError => e
    [:arg_error, e.is_a?(Rack::QueryParser::InvalidParameterError), e.message]
  end

  def self.parse_flat(qs, sep = nil)
    Rack::Utils.parse_query(qs, sep)
  rescue Rack::QueryParser::InvalidParameterError => e
    "invalid:#{e.is_a?(Rack::BadRequest)}:#{e.message}"
  rescue Rack::QueryParser::QueryLimitError => e
    "limit:#{e.is_a?(Rack::BadRequest)}:#{e.message}"
  end

  def self.parse_flat_upcase(qs)
    seen = []
    out = Rack::Utils.parse_query(qs) do |part|
      seen << part
      part.upcase
    end
    [out, seen]
  rescue Rack::Utils::InvalidParameterError => e
    "invalid:#{e.message}"
  end

  def self.parse_nested(qs, sep = nil)
    Rack::Utils.parse_nested_query(qs, sep)
  rescue Rack::QueryParser::ParameterTypeError => e
    "type:#{e.is_a?(Rack::Utils::ParameterTypeError)}:#{e.is_a?(Rack::BadRequest)}"
  rescue Rack::Utils::InvalidParameterError => e
    "invalid:#{e.is_a?(Rack::QueryParser::InvalidParameterError)}:#{e.is_a?(Rack::BadRequest)}:#{e.message}"
  rescue Rack::QueryParser::ParamsTooDeepError => e
    "limit:#{e.is_a?(Rack::Utils::ParamsTooDeepError)}:#{e.is_a?(Rack::BadRequest)}"
  end

  def self.build(params)
    Rack::Utils.build_query(params)
  end

  def self.compare(a, b)
    Rack::Utils.secure_compare(a, b)
  end

  def self.hierarchy_ok?
    Rack::QueryParser::ParamsTooDeepError.equal?(Rack::QueryParser::QueryLimitError) &&
      Rack::Utils::ParameterTypeError.equal?(Rack::QueryParser::ParameterTypeError) &&
      Rack::Utils::InvalidParameterError.equal?(Rack::QueryParser::InvalidParameterError) &&
      Rack::Utils::ParamsTooDeepError.equal?(Rack::QueryParser::ParamsTooDeepError)
  end
end
"#;

#[allow(dead_code)]
pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/models/rack_utils_probe.rb", PROBE_SOURCE)
}

pub const ASSERTIONS: &str = r#"
raise "status int" unless RackUtilsProbe.status(200) == 200
raise "status str" unless RackUtilsProbe.status("404") == 404
raise "status float" unless RackUtilsProbe.status(404.9) == 404
raise "status sym" unless RackUtilsProbe.status(:not_found) == 404
raise "status unproc" unless RackUtilsProbe.status(:unprocessable_content) == 422
raise "status nil" unless RackUtilsProbe.status(nil) == 0
raise "status non-num str" unless RackUtilsProbe.status("not_found") == 0
raise "status bogus" unless RackUtilsProbe.status(:bogus) == "arg_error:Unrecognized status code :bogus"

raise "escape roundtrip" unless RackUtilsProbe.roundtrip_escape("a b&c=é") == ["a+b%26c%3D%C3%A9", "a b&c=é"]

# Binary vs invalid UTF-8 `valid_encoding?` check (C2):
bin_res = RackUtilsProbe.unescape_checked("\xFF".b)
raise "binary unescape #{bin_res.inspect}" unless bin_res == [:ok, [255], false]

bad_utf8 = "\xFF".dup.force_encoding("UTF-8")
utf8_res = RackUtilsProbe.unescape_checked(bad_utf8)
raise "invalid utf8 unescape #{utf8_res.inspect}" unless utf8_res == [:arg_error, false, "invalid byte sequence in UTF-8"]

pct_bad = RackUtilsProbe.unescape_checked("%4")
raise "bad pct unescape #{pct_bad.inspect}" unless pct_bad == [:arg_error, false, "invalid %-encoding (%4)"]

raise "flat leading spaces" unless RackUtilsProbe.parse_flat(" a=1& b=2") == { "a" => "1", "b" => "2" }
raise "flat custom sep" unless RackUtilsProbe.parse_flat("a=1; b=2, c=3", ";,") == { "a" => "1", "b" => "2", "c" => "3" }
raise "flat invalid pct" unless RackUtilsProbe.parse_flat("a=%4") == "invalid:true:invalid %-encoding (%4)"
raise "flat invalid utf8" unless RackUtilsProbe.parse_flat("a=#{bad_utf8}") == "invalid:true:invalid byte sequence in UTF-8"

flat_bin = RackUtilsProbe.parse_flat("a=\xFF".b)
raise "flat binary #{flat_bin.inspect}" unless flat_bin.keys == ["a"] && flat_bin["a"].bytes == [255]

up_res = RackUtilsProbe.parse_flat_upcase("k&j=2")
raise "flat block #{up_res.inspect}" unless up_res == [{ "K" => nil, "J" => "2" }, ["k", "j", "2"]]

raise "nested basic" unless RackUtilsProbe.parse_nested("a[b][]=1&a[b][]=2") == { "a" => { "b" => ["1", "2"] } }
raise "nested hash array" unless RackUtilsProbe.parse_nested("a[][b]=1&a[][c]=2&a[][b]=3") == { "a" => [{ "b" => "1", "c" => "2" }, { "b" => "3" }] }
raise "nested nil elem" unless RackUtilsProbe.parse_nested("a[]") == { "a" => [nil] }
raise "nested custom sep" unless RackUtilsProbe.parse_nested("a[x]=1; a[y]=2, b[]=3", ";,") == { "a" => { "x" => "1", "y" => "2" }, "b" => ["3"] }
raise "nested %FF first" unless RackUtilsProbe.parse_nested("a[][%FF]=1") == { "a" => [{ "\xFF".dup.force_encoding("UTF-8") => "1" }] }
raise "nested %FF key_path" unless RackUtilsProbe.parse_nested("a[][b]=1&a[][%FF]=2") == "invalid:true:true:invalid byte sequence in UTF-8"
raise "nested type conflict" unless RackUtilsProbe.parse_nested("a=1&a[b]=2&c=%4") == "type:true:true"
raise "nested pct before type" unless RackUtilsProbe.parse_nested("c=%4&a=1&a[b]=2") == "invalid:true:true:invalid %-encoding (%4)"
raise "nested raw utf8 before type" unless RackUtilsProbe.parse_nested("a=1&a[b]=2&c=#{bad_utf8}") == "invalid:true:true:invalid byte sequence in UTF-8"
raise "nested depth 31 ok" unless RackUtilsProbe.parse_nested("a" + "[b]" * 31 + "=1").is_a?(Hash)
raise "nested depth 32 limit" unless RackUtilsProbe.parse_nested("a" + "[b]" * 32 + "=1") == "limit:true:true"

raise "build_query" unless RackUtilsProbe.build({ "a" => "1", "b" => nil }) == "a=1&b"
raise "secure_compare true" unless RackUtilsProbe.compare("tok", "tok") == true
raise "secure_compare false" unless RackUtilsProbe.compare("tok", "toK") == false
raise "hierarchy" unless Rack::QueryParser.is_a?(Class) && RackUtilsProbe.hierarchy_ok?
"#;
