# frozen_string_literal: true
# CRuby/JRuby parity for Pagy 43's arbitrary-precision integer & Float coercion,
# unclamped offset math, `:countless` `limit + 1` fetch limit, and ActiveRecord
# `has_many` collection proxies (`UnloadedCollectionProxy` / `CollectionProxy`).
#
# The shared `pagy.rb` guards against 64-bit integer overflow and non-finite
# Floats so Spinel never feeds overflowing values to native `to_i` or wraps
# offsets / `limit + 1` to negative SQLite values. On CRuby/JRuby, those hooks
# delegate to Ruby's native `to_i` and Bignum arithmetic, matching the real
# `pagy` gem (43.6.2-43.8.13) for String Bignums, `1e20`, `FloatDomainError` on
# NaN/±Inf, SQLite `StatementInvalid` at `limit: 9223372036854775807`, and SQL
# pagination of `has_many` collection proxies via `#_relation`.
#
# Guarded so apps without pagy (or on pagy 9, which defines no
# `Pagy.parse_overflow_int`) are completely untouched.
if defined?(Pagy) && Pagy.respond_to?(:parse_overflow_int)
  class Pagy
    def self.parse_overflow_int(text)
      text.to_i
    end

    def self.parse_negative_overflow_int(text)
      text.to_i
    end

    def self.parse_overflow_float(val)
      val.to_i
    end

    def self.safe_offset_overflow(limit, steps)
      limit * steps
    end

    def self.countless_fetch_limit(limit)
      limit + 1
    end

    def self.coerce_collection(collection)
      if (defined?(ActiveRecord::Associations::UnloadedCollectionProxy) && collection.is_a?(ActiveRecord::Associations::UnloadedCollectionProxy)) ||
         (defined?(ActiveRecord::Associations::CollectionProxy) && collection.is_a?(ActiveRecord::Associations::CollectionProxy))
        return collection._relation
      end
      collection
    end
  end
end
