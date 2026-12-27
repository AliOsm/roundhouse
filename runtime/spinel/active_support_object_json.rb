# frozen_string_literal: true
# `ActiveSupport::JSON.jsonable` for a value that answers its own `as_json`, on Spinel; CRuby's is
# scaffold/ruby_overlay/runtime/active_support_json_cruby.rb, where every object has one.
module ActiveSupport
  module JSON
    def self.jsonable(value)
      case value
      when Array then value.map { |item| ActiveSupport::JSON.jsonable(item) }
      when Hash
        out = {}
        value.each { |key, item| out[key.to_s] = ActiveSupport::JSON.jsonable(item) }
        out
      when Float then value.finite? ? value : nil
      when Symbol then value.to_s
      when Time then ActiveSupport::JSON.time_json(value)
      when nil, true, false, Integer, String then value
      when Numeric then value.to_s
      else
        # Not an object's instance variables, which Rails writes where no `as_json` is defined: Spinel cannot list them.
        raise ArgumentError, "ActiveSupport::JSON.encode: #{value.class} values are not supported yet" unless value.respond_to?(:as_json)
        ActiveSupport::JSON.jsonable(value.as_json)
      end
    end
  end
end
