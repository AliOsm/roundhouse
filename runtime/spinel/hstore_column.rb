# frozen_string_literal: true
# A PostgreSQL `hstore` column: `RoundhouseJsonColumn`'s held value over the text PostgreSQL prints for one
# (`"a"=>"1", "b"=>NULL`) where a json column has JSON. Shipped only with an app that has such a column.

module RoundhouseJsonColumn
  # Rails' `OID::Hstore#deserialize`: a Hash of Strings, NULL a nil.
  def self.load_hstore(serialized)
    return nil if serialized.nil?
    HstoreText.new(serialized).to_hash
  end

  # Rails' `OID::Hstore#serialize`: each key and value its `to_s`. What is not a Hash is written as it is, and
  # is an error where it is read or saved, as in Rails.
  def self.dump_hstore(value)
    return nil if value.nil?
    return value.to_s unless value.is_a?(Hash)
    value.map { |key, held| HstoreText.quote(key) + "=>" + HstoreText.quote(held) }.join(", ")
  end

  def self.hold_hstore(serialized, held)
    return held if held && held.from.equal?(serialized)
    Held.new(serialized, load_hstore(serialized))
  end

  # Rails' `changed_in_place?` compares the Hashes: another order of the same keys is no change.
  def self.settle_hstore(serialized, held)
    return serialized unless held && held.from.equal?(serialized)
    return serialized if load_hstore(serialized) == held.value
    held.from = dump_hstore(held.value)
  end

  # A saved record's held value: Rails reads the attribute anew from what it wrote, so `false` set in place is
  # "false" and a Symbol key a String. nil has the next read load it.
  def self.reread_hstore(serialized, held)
    return held unless held && held.from.equal?(serialized)
    load_hstore(serialized) == held.value ? held : nil
  end

  class HstoreText
    # `"` and `\` are escaped by a `\`; nil is a bare NULL.
    def self.quote(value)
      return "NULL" if value.nil?
      quoted = +"\""
      value.to_s.each_char do |char|
        quoted << "\\" if char == "\"" || char == "\\"
        quoted << char
      end
      quoted << "\""
      quoted
    end

    def initialize(text)
      @text = text
      @chars = text.chars
      @at = 0
    end

    def to_hash
      pairs = {}
      while @at < @chars.length
        key = quoted
        skip("=>")
        if @chars[@at] == "N"
          skip("NULL")
          pairs[key] = nil
        else
          pairs[key] = quoted
        end
        skip(", ") if @at < @chars.length
      end
      pairs
    end

    def quoted
      skip("\"")
      read = +""
      while @at < @chars.length && @chars[@at] != "\""
        @at += 1 if @chars[@at] == "\\"
        read << @chars[@at].to_s
        @at += 1
      end
      skip("\"")
      read
    end

    def skip(expected)
      expected.each_char do |char|
        raise ArgumentError, "Invalid Hstore document: #{@text.inspect}" unless @chars[@at] == char
        @at += 1
      end
      nil
    end
  end
end

# `runtime/active_record`'s, with the type this file adds: Rails' `type_for_attribute("col").serialize`.
module ActiveRecord
  module Type
    class Value
      def serialize(value)
        return RoundhouseJsonColumn.dump_hstore(value) if @type == :hstore
        return value unless @json_coder || @type == :json
        return nil if value.nil?
        ActiveSupport::JSON.encode_without_escape(value)
      end
    end
  end
end
