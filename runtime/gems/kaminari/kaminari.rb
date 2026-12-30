# frozen_string_literal: true

# kaminari 1.2.2's `Kaminari.paginate_array`: a page of a loaded Array.
module Kaminari
  class ZeroPerPageOperation < ZeroDivisionError
  end

  def self.paginate_array(array, limit: nil, offset: nil, total_count: nil)
    size = limit.nil? ? Rails.application.default_per_page : limit.to_s.to_i
    PaginatableArray.new(array, size, offset.to_s.to_i, total_count, !limit.nil? && !offset.nil?)
  end

  # Not the gem's Array subclass: Spinel compiles no subclass of a built-in.
  class PaginatableArray
    include Enumerable

    attr_reader :limit_value, :offset_value

    def initialize(original, limit_value, offset_value, known_total, paged)
      @original = original
      @limit_value = limit_value
      @offset_value = offset_value
      @known_total = known_total
      @paged = paged
      @items = window(original, limit_value, offset_value, known_total)
    end

    def window(original, limit_value, offset_value, known_total)
      return original[offset_value, limit_value] || [] if known_total.nil?
      # A total larger than the Array says the app cut the page itself.
      return original if known_total > original.length
      original.first(known_total)[offset_value, limit_value] || []
    end

    def page(num = 1)
      before = num.to_s.to_i - 1
      before = 0 if before < 0
      offset(@limit_value * before)
    end

    def limit(num)
      PaginatableArray.new(@original, num.to_s.to_i, @offset_value, @known_total, true)
    end

    def offset(num)
      PaginatableArray.new(@original, @limit_value, num.to_s.to_i, @known_total, true)
    end

    def per(num)
      paged!("per")
      text = num.to_s
      return self unless text.match?(/^\d/)
      size = text.to_i
      return limit(size) if size == 0
      PaginatableArray.new(@original, size, @offset_value / @limit_value * size, @known_total, true)
    end

    def total_count
      known = @known_total
      known.nil? ? @original.length : known
    end

    def total_pages
      paged!("total_pages")
      if @limit_value == 0
        raise ZeroPerPageOperation, "The number of total pages was incalculable. Perhaps you called .per(0)?"
      end
      (total_count + @limit_value - 1) / @limit_value
    end

    def current_page
      paged!("current_page")
      raise ZeroPerPageOperation, "Current page was incalculable. Perhaps you called .per(0)?" if @limit_value == 0
      @offset_value / @limit_value + 1
    end

    def next_page
      last_page? || out_of_range? ? nil : current_page + 1
    end

    def prev_page
      first_page? || out_of_range? ? nil : current_page - 1
    end

    def first_page?
      current_page == 1
    end

    def last_page?
      current_page == total_pages
    end

    def out_of_range?
      current_page > total_pages
    end

    def each
      @items.each { |item| yield item }
      @items
    end

    def to_a
      @items
    end

    def to_ary
      @items
    end

    def as_json(_options = nil)
      @items
    end

    def size
      @items.length
    end

    def length
      @items.length
    end

    def empty?
      @items.empty?
    end

    def last
      @items.last
    end

    def [](index)
      @items[index]
    end

    def ==(other)
      other.is_a?(PaginatableArray) ? @items == other.to_a : @items == other
    end

    # The gem has these only once `page` or both options set the window.
    def paged!(name)
      raise NoMethodError, "undefined method '#{name}' for an instance of Kaminari::PaginatableArray" unless @paged
    end
  end
end
