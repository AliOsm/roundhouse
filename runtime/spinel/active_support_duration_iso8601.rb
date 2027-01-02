# frozen_string_literal: true
require_relative "active_support_duration"

# ActiveSupport::Duration.parse and ActiveSupport::Duration::ISO8601Parser::ParsingError.
#
# One shared implementation for CRuby, JRuby, and Spinel: delegates only
# part-representation construction (`from_iso8601_parts`) and input coercion
# (`coerce_iso8601_input`) to the per-tree `ActiveSupport::Duration` file.
#
# Recorded Spinel differences (honestly bounded):
# 1. Signed 64-bit Integer ceiling: integer parts or totals exceeding 64-bit
#    signed range become Bignums on CRuby/Rails but stay within 64-bit ints
#    on Spinel.
# 2. No implicit `#to_str` coercion on Spinel: CRuby/JRuby coerces custom
#    objects responding to `#to_str` via `String.try_convert`; Spinel accepts
#    `String` instances only and raises `TypeError` otherwise.
# 3. Multibyte indexing and `String#inspect` escaping of NUL/non-ASCII bytes
#    follow each target's string runtime; native Spinel tests assert
#    `ParsingError` class for non-ASCII/NUL inputs.
# 4. Fractional years/months truncate with `.to_i` in `Duration.move` on both
#    trees; calendar movement parity applies to whole-unit durations.
module ActiveSupport
  class Duration
    def self.parse(iso8601duration)
      str = coerce_iso8601_input(iso8601duration)
      if !str.empty? && !str.valid_encoding?
        raise ::ArgumentError, "invalid byte sequence in #{str.encoding.name}"
      end
      ISO8601Scanner.parse_duration(str)
    end

    # Pure exception owner (`# :nodoc:` internal parser surface in Rails is
    # intentionally omitted so app code reopening ISO8601Parser cannot collide
    # with Duration.parse).
    class ISO8601Parser
      class ParsingError < ::ArgumentError
      end
    end

    class ISO8601Scanner
      def self.parse_duration(str)
        new(str).run
      end

      def initialize(str)
        @str = str
        @len = str.length
        @pos = 0
        @sign = 1
        @mode = :start
        @units = []
        @counts = []
      end

      def run
        if @pos < @len
          first = @str[0, 1]
          if first == "-"
            @sign = -1
            @pos = 1
          elsif first == "+"
            @sign = 1
            @pos = 1
          end
        end
        @mode = :sign
        if @pos < @len
          if @str[@pos, 1] != "P"
            raise ISO8601Parser::ParsingError, parsing_error_message
          end
          @pos = @pos + 1
          @mode = :date
          while @pos < @len
            if @mode == :date
              if @str[@pos, 1] == "T"
                @pos = @pos + 1
                @mode = :time
                next
              end
              parse_component(false)
            else
              parse_component(true)
            end
          end
        end
        validate!
        build_duration
      end

      def parse_component(is_time)
        start = @pos
        if @pos < @len && @str[@pos, 1] == "-"
          @pos = @pos + 1
        end
        digits = 0
        while @pos < @len
          ch = @str[@pos, 1]
          break if ch.nil? || ch < "0" || ch > "9"
          digits = digits + 1
          @pos = @pos + 1
        end
        if digits == 0
          raise ISO8601Parser::ParsingError, parsing_error_message
        end
        has_frac = false
        if @pos < @len
          sep = @str[@pos, 1]
          if sep == "." || sep == ","
            has_frac = true
            @pos = @pos + 1
            frac_digits = 0
            while @pos < @len
              ch = @str[@pos, 1]
              break if ch.nil? || ch < "0" || ch > "9"
              frac_digits = frac_digits + 1
              @pos = @pos + 1
            end
            if frac_digits == 0
              raise ISO8601Parser::ParsingError, parsing_error_message
            end
          end
        end
        num_end = @pos
        if @pos >= @len
          raise ISO8601Parser::ParsingError, parsing_error_message
        end
        designator = @str[@pos, 1]
        if designator.nil?
          raise ISO8601Parser::ParsingError, parsing_error_message
        end
        unit = is_time ? time_unit(designator) : date_unit(designator)
        if unit.nil?
          raise ISO8601Parser::ParsingError, parsing_error_message
        end
        @pos = @pos + 1
        raw = @str[start, num_end - start]
        if raw.nil?
          raise ISO8601Parser::ParsingError, parsing_error_message
        end
        if has_frac
          record_part(unit, raw.tr(",", ".").to_f * @sign)
        else
          record_part(unit, raw.to_i * @sign)
        end
        nil
      end

      def record_part(unit, amount)
        at = @units.index(unit)
        if at.nil?
          @units << unit
          @counts << amount
        else
          @counts[at] = amount
        end
        nil
      end

      def date_unit(designator)
        return :years if designator == "Y"
        return :months if designator == "M"
        return :days if designator == "D"
        return :weeks if designator == "W"
        nil
      end

      def time_unit(designator)
        return :hours if designator == "H"
        return :minutes if designator == "M"
        return :seconds if designator == "S"
        nil
      end

      def unit_seconds(unit)
        return Duration::SECONDS_PER_YEAR if unit == :years
        return Duration::SECONDS_PER_MONTH if unit == :months
        return Duration::SECONDS_PER_WEEK if unit == :weeks
        return Duration::SECONDS_PER_DAY if unit == :days
        return Duration::SECONDS_PER_HOUR if unit == :hours
        return Duration::SECONDS_PER_MINUTE if unit == :minutes
        1
      end

      def validate!
        if @units.empty?
          raise ISO8601Parser::ParsingError, parsing_error_message("is empty duration")
        end
        if @units.include?(:weeks) &&
            (@units.include?(:years) || @units.include?(:months) || @units.include?(:days))
          raise ISO8601Parser::ParsingError,
            parsing_error_message("mixing weeks with other date parts not allowed")
        end
        if @mode == :time &&
            !(@units.include?(:hours) || @units.include?(:minutes) || @units.include?(:seconds))
          raise ISO8601Parser::ParsingError,
            parsing_error_message("time part marker is present but time part is empty")
        end
        fraction_count = 0
        last_is_fraction = false
        i = 0
        while i < @counts.length
          v = @counts[i]
          if v != 0
            is_frac = v.is_a?(Float) && (v % 1) != 0
            fraction_count = fraction_count + 1 if is_frac
            last_is_fraction = is_frac
          end
          i = i + 1
        end
        unless fraction_count == 0 || (fraction_count == 1 && last_is_fraction)
          raise ISO8601Parser::ParsingError,
            parsing_error_message("(only last part can be fractional)")
        end
        nil
      end

      def build_duration
        total = 0
        i = 0
        while i < @units.length
          total = total + @counts[i] * unit_seconds(@units[i])
          i = i + 1
        end
        if total == 0
          return Duration.from_iso8601_parts(total, @units, @counts)
        end
        kept_units = []
        kept_counts = []
        @units.each_with_index do |unit, idx|
          count = @counts[idx]
          next if count == 0

          kept_units << unit
          kept_counts << count
        end
        Duration.from_iso8601_parts(total, kept_units, kept_counts)
      end

      def parsing_error_message(reason = nil)
        if reason.nil? || reason.empty?
          "Invalid ISO 8601 duration: #{@str.inspect}"
        else
          "Invalid ISO 8601 duration: #{@str.inspect} #{reason}"
        end
      end
    end
  end
end
