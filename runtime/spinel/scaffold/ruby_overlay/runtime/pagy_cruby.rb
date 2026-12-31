# frozen_string_literal: true
# CRuby/JRuby parity for Pagy 43's arbitrary-precision integer & Float coercion
# and `:countless` `limit + 1` fetch limit (runtime/ruby/action_controller/pagy.rb).
#
# The shared `pagy.rb` guards against 64-bit integer overflow and non-finite
# Floats so Spinel never feeds overflowing values to native `to_i` or wraps
# `limit + 1` to a negative SQLite LIMIT. On CRuby/JRuby, those hooks delegate
# to Ruby's native `to_i` and Bignum arithmetic, matching the real `pagy` gem
# (43.6.2-43.8.13) for String Bignums, `1e20`, `FloatDomainError` on NaN/±Inf,
# and SQLite `StatementInvalid` at `limit: 9223372036854775807`.
#
# Guarded so apps without pagy (or on pagy 9, which defines no
# `Pagy.parse_overflow_int`) are completely untouched.
if defined?(Pagy) && Pagy.respond_to?(:parse_overflow_int)
  class Pagy
    def self.parse_overflow_int(text)
      text.to_i
    end

    def self.parse_overflow_float(val)
      val.to_i
    end

    def self.countless_fetch_limit(limit)
      limit + 1
    end
  end
end
