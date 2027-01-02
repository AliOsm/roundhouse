//! Shared fixture for qualified `Regexp` literal constants written below a
//! custom `Data.define` factory, executed on CRuby in
//! `tests/emit_and_run/data_factory_qualified_constant.rs` and natively on
//! Spinel in `tests/spinel_toolchain/data_factory_qualified_regex.rs`.

use super::emit_and_run;

pub const SOURCE: &str = r#"module Storage
  Config = Data.define(:bucket, :endpoint) do
    class << self
      def valid_id?(id)
        Config::ID_PATTERN.match?(id)
      end

      def valid_url?(url)
        Config::URL_PATTERN.match?(url)
      end
    end

    def matches_any?(value)
      Config::PATTERNS.any? { |pattern| pattern.match?(value) }
    end

    def rule_matches?(key, value)
      pattern = Config::RULES[key]
      pattern ? pattern.match?(value) : false
    end
  end

  Config::ID_PATTERN = /\A[A-Za-z0-9_-]+\z/
  Config::MANIFEST = "index.m3u8".freeze
  Config::URL_PATTERN = %r{\Ahttps?://example\.com/[a-z0-9_-]+\z}i
  Config::FROZEN_RE = /\A\w+\z/.freeze
  Config::PATTERNS = [/\A[a-z]+\z/, /\A\d+\z/].freeze
  Config::RULES = { id: /\A[a-z]+_\d+\z/i, slug: /\A[a-z0-9-]+\z/ }.freeze
end
"#;

pub const SCRIPT: &str = r##"def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

check("valid_id? hit", Storage::Config.valid_id?("abc_123-Z"), true)
check("valid_id? miss", Storage::Config.valid_id?("bad id!"), false)
check("valid_url? hit", Storage::Config.valid_url?("HTTPS://example.com/item-1"), true)
check("valid_url? miss", Storage::Config.valid_url?("http://other.test/item-1"), false)
check("ID_PATTERN source", Storage::Config::ID_PATTERN.source, "\\A[A-Za-z0-9_-]+\\z")
check("FROZEN_RE match?", Storage::Config::FROZEN_RE.match?("ok_1"), true)
check("FROZEN_RE source", Storage::Config::FROZEN_RE.source, "\\A\\w+\\z")
check("sibling after regex", Storage::Config::MANIFEST, "index.m3u8")

cfg = Storage::Config.new(bucket: "media", endpoint: "https://example.com")
check("PATTERNS alpha", cfg.matches_any?("hello"), true)
check("PATTERNS digits", cfg.matches_any?("42"), true)
check("PATTERNS miss", cfg.matches_any?("a1"), false)
check("RULES id hit", cfg.rule_matches?(:id, "ITEM_9"), true)
check("RULES id miss", cfg.rule_matches?(:id, "99"), false)
check("RULES slug hit", cfg.rule_matches?(:slug, "my-post-1"), true)
check("RULES slug miss", cfg.rule_matches?(:slug, "MY_POST"), false)
puts "qualified regex constant passed"
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog().write("app/lib/storage.rb", SOURCE)
}
