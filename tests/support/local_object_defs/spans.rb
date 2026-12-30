module Form
  # Its object has a method of the same name as `History`'s, and of another shape.
  class Span
    attr_reader :from, :to

    def initialize(given)
      params = given.dup

      def params.format_date!(key)
        parts = (1..3).map { |i| self.delete("#{key}(#{i}i)") }
        Date.new(*parts.map(&:to_i)) if parts.any?
      end

      @from = params.format_date!("from") || Date.new(2024, 1, 1)
      @to = params.format_date!("to") || Date.new(2024, 1, 2)
      @left = params.size
    end

    def label = "#{from}/#{to}/#{@left}"

    def self.again(given)
      left = given.dup
      def left.format_date!(key) = "#{key} #{size}"
      first = left.format_date!("a")
      "#{first} #{left.format_date!("b")}"
    end
  end
end
