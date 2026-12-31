# frozen_string_literal: true
# CRuby-only Arel predicates, comparisons, aggregates, CASE expressions,
# subquery aliases, and ordering nodes (`attr.eq(v)`, `attr.gt(other)`,
# `attr.matches(pattern)`, `attr.in([ids])`, `Arel.star.count.eq(1)`,
# `Arel::Nodes::Case.new(col).when(v).then(r)`, `rel.arel.as("alias")`,
# `Arel::Nodes::Ascending.new(attr).nulls_first`).
#
# Lives on the CRuby overlay, not shared runtime/ruby/active_record/
# arel.rb: these nodes hand their SQL text on as Strings other nodes
# interpolate, and in Spinel's runtime that sharing stops `Arel.sql`'s
# bind substitution from compiling. Spinel's String handles are being
# redesigned; this moves there once they land.
module Arel
  # `Arel.star` returns an `Arel::Nodes::SqlLiteral` so callers can both
  # project `arel_table[Arel.star]` (`table.*`) and aggregate `Arel.star.count`.
  def self.star
    Nodes::SqlLiteral.new("*")
  end

  def self._quote_ident(name)
    s = name.to_s
    if defined?(ActiveRecord) && ActiveRecord.respond_to?(:adapter) && ActiveRecord.adapter.respond_to?(:quote_column_name)
      ActiveRecord.adapter.quote_column_name(s)
    else
      %("#{s.gsub('"', '""')}")
    end
  end

  class Table
    # Rails' `Arel::Table#[]` dynamic alias for `attribute(name)` (e.g.
    # `model.arel_table[col].sum` or `arel_table[Arel.star]`).
    def [](name)
      attribute(name.to_s)
    end

    def attribute(column)
      Attribute.new("#{Arel._quote_ident(@name)}.#{column}")
    end

    def to_sql
      Arel._quote_ident(@name)
    end

    def to_s
      to_sql
    end
  end

  class SelectManager
    def initialize(source = nil)
      if source.is_a?(String)
        @sql = source
        @from = nil
      else
        @sql = nil
        @from = source
      end
      @projections = []
      @wheres = []
      @groups = []
      @havings = []
      @orders = []
      @distinct = false
      @limit = nil
      @offset = nil
    end

    def from(source)
      @from = source
      self
    end

    def project(*exprs)
      @projections.concat(exprs.flatten)
      self
    end

    def where(expr)
      @wheres << expr
      self
    end

    def group(*exprs)
      @groups.concat(exprs.flatten)
      self
    end

    def having(expr)
      @havings << expr
      self
    end

    def order(*exprs)
      @orders.concat(exprs.flatten)
      self
    end

    def distinct(val = true)
      @distinct = val ? true : false
      self
    end

    def take(limit)
      @limit = limit
      self
    end

    def skip(offset)
      @offset = offset
      self
    end

    def _has_builder_clauses?
      !@from.nil? || !@projections.empty? || !@wheres.empty? || !@groups.empty? ||
        !@havings.empty? || !@orders.empty? || @distinct || !@limit.nil? || !@offset.nil?
    end

    def to_sql
      if !@sql.nil? && !_has_builder_clauses?
        return ActiveRecord::Relation.inline_sql(@sql)
      end
      cols = @projections.empty? ? "*" : @projections.map { |p| p.respond_to?(:to_sql) ? p.to_sql : p.to_s }.join(", ")
      sql = @distinct ? +"SELECT DISTINCT #{cols}" : +"SELECT #{cols}"
      if !@from.nil?
        from_sql = @from.respond_to?(:to_sql) ? @from.to_sql : @from.to_s
        sql << " FROM #{from_sql}"
      elsif !@sql.nil?
        base_sql = ActiveRecord::Relation.inline_sql(@sql)
        sql << " FROM (#{base_sql}) AS __rh_arel_base"
      end
      unless @wheres.empty?
        sql << " WHERE " << @wheres.map { |w| w.respond_to?(:to_sql) ? w.to_sql : w.to_s }.join(" AND ")
      end
      unless @groups.empty?
        sql << " GROUP BY " << @groups.map { |g| g.respond_to?(:to_sql) ? g.to_sql : g.to_s }.join(", ")
      end
      unless @havings.empty?
        sql << " HAVING " << @havings.map { |h| h.respond_to?(:to_sql) ? h.to_sql : h.to_s }.join(" AND ")
      end
      unless @orders.empty?
        sql << " ORDER BY " << @orders.map { |o| o.respond_to?(:to_sql) ? o.to_sql : o.to_s }.join(", ")
      end
      if !@limit.nil?
        sql << " LIMIT #{@limit}"
      elsif !@offset.nil?
        # SQLite requires LIMIT with OFFSET and PostgreSQL rejects LIMIT -1.
        sql << " LIMIT 9223372036854775807"
      end
      sql << " OFFSET #{@offset}" unless @offset.nil?
      sql
    end

    def to_s
      to_sql
    end

    def exists
      Nodes::Predicate.new("EXISTS (#{to_sql})")
    end

    def as(alias_name)
      Nodes::SqlLiteral.new("(#{to_sql}) AS #{alias_name}")
    end
  end

  class Attribute
    def to_sql
      @qualified
    end

    # A subquery (anything with `to_sql`), or a list of values, which an
    # empty list makes match nothing, as Rails renders it.
    def in(subquery)
      return Nodes::Predicate.new("#{@qualified} IN (#{subquery.to_sql})") unless subquery.is_a?(Array)
      return Nodes::Predicate.new("1=0") if subquery.empty?
      Nodes::Predicate.new("#{@qualified} IN (#{subquery.map { |v| Nodes.embed(v) }.join(", ")})")
    end

    def not_in(subquery)
      return Nodes::Predicate.new("#{@qualified} NOT IN (#{subquery.to_sql})") unless subquery.is_a?(Array)
      return Nodes::Predicate.new("1=1") if subquery.empty?
      Nodes::Predicate.new("#{@qualified} NOT IN (#{subquery.map { |v| Nodes.embed(v) }.join(", ")})")
    end

    def eq(value)
      return Nodes::Predicate.new("#{@qualified} IS NULL") if value.nil?
      Nodes::Predicate.new("#{@qualified} = #{Nodes.embed(value)}")
    end

    def not_eq(value)
      return Nodes::Predicate.new("#{@qualified} IS NOT NULL") if value.nil?
      Nodes::Predicate.new("#{@qualified} != #{Nodes.embed(value)}")
    end

    def gt(value)
      Nodes::Predicate.new("#{@qualified} > #{Nodes.embed(value)}")
    end

    def gteq(value)
      Nodes::Predicate.new("#{@qualified} >= #{Nodes.embed(value)}")
    end

    def lt(value)
      Nodes::Predicate.new("#{@qualified} < #{Nodes.embed(value)}")
    end

    def lteq(value)
      Nodes::Predicate.new("#{@qualified} <= #{Nodes.embed(value)}")
    end

    # Rails' SQLite and MySQL visitors render LIKE whatever
    # `case_sensitive` says; only PostgreSQL's turns it into ILIKE.
    def matches(pattern, escape = nil, _case_sensitive = false)
      sql = "#{@qualified} LIKE #{Nodes.embed(pattern)}"
      sql = "#{sql} ESCAPE #{Nodes.embed(escape)}" unless escape.nil?
      Nodes::Predicate.new(sql)
    end

    def as(alias_name)
      Nodes::SqlLiteral.new("#{@qualified} AS #{alias_name}")
    end

    # The column, without its table, as Rails' Attribute struct holds it.
    def name
      @qualified.rpartition(".").last
    end

    def asc
      Nodes::Ascending.new(self)
    end

    def desc
      Nodes::Descending.new(self)
    end

    def sum
      Nodes::NamedFunction.new("SUM", [self])
    end

    def count(distinct = false)
      Nodes::NamedFunction.new("COUNT", [self], distinct: distinct)
    end

    def minimum
      Nodes::NamedFunction.new("MIN", [self])
    end

    def maximum
      Nodes::NamedFunction.new("MAX", [self])
    end

    def average
      Nodes::NamedFunction.new("AVG", [self])
    end
  end

  module Nodes
    # Recognize `Arel::Attribute` and `Arel::SelectManager` alongside `Nodes::Node`
    # so `arel_table[:ends_at].gt(arel_table[:starts_at])` embeds the column
    # reference rather than quoting it as a string literal.
    def self.embed(value)
      if value.is_a?(Node) || value.is_a?(Arel::Attribute)
        value.to_sql
      elsif value.is_a?(Arel::SelectManager)
        "(#{value.to_sql})"
      else
        quote_scalar(value)
      end
    end

    # Define comparison and alias helpers directly on `Nodes::Node` so every
    # node subclass inherits them without altering its ancestor chain.
    class Node
      def in(subquery)
        lhs = to_sql
        return Predicate.new("#{lhs} IN (#{subquery.to_sql})") unless subquery.is_a?(Array)
        return Predicate.new("1=0") if subquery.empty?
        Predicate.new("#{lhs} IN (#{subquery.map { |v| Nodes.embed(v) }.join(", ")})")
      end

      def not_in(subquery)
        lhs = to_sql
        return Predicate.new("#{lhs} NOT IN (#{subquery.to_sql})") unless subquery.is_a?(Array)
        return Predicate.new("1=1") if subquery.empty?
        Predicate.new("#{lhs} NOT IN (#{subquery.map { |v| Nodes.embed(v) }.join(", ")})")
      end

      def eq(value)
        lhs = to_sql
        return Predicate.new("#{lhs} IS NULL") if value.nil?
        Predicate.new("#{lhs} = #{Nodes.embed(value)}")
      end

      def not_eq(value)
        lhs = to_sql
        return Predicate.new("#{lhs} IS NOT NULL") if value.nil?
        Predicate.new("#{lhs} != #{Nodes.embed(value)}")
      end

      def gt(value)
        Predicate.new("#{to_sql} > #{Nodes.embed(value)}")
      end

      def gteq(value)
        Predicate.new("#{to_sql} >= #{Nodes.embed(value)}")
      end

      def lt(value)
        Predicate.new("#{to_sql} < #{Nodes.embed(value)}")
      end

      def lteq(value)
        Predicate.new("#{to_sql} <= #{Nodes.embed(value)}")
      end

      def matches(pattern, escape = nil, _case_sensitive = false)
        sql = "#{to_sql} LIKE #{Nodes.embed(pattern)}"
        sql = "#{sql} ESCAPE #{Nodes.embed(escape)}" unless escape.nil?
        Predicate.new(sql)
      end

      def as(alias_name)
        SqlLiteral.new("#{to_sql} AS #{alias_name}")
      end

      def not
        Not.new(self)
      end
    end

    class SqlLiteral
      def count(distinct = false)
        NamedFunction.new("COUNT", [self], distinct: distinct)
      end

      def sum
        NamedFunction.new("SUM", [self])
      end

      def minimum
        NamedFunction.new("MIN", [self])
      end

      def maximum
        NamedFunction.new("MAX", [self])
      end

      def average
        NamedFunction.new("AVG", [self])
      end
    end

    # A WHERE predicate (`attr.eq(v)`) that combines with another.
    class Predicate < Node
      def initialize(sql)
        @sql = sql
      end

      def to_s
        @sql
      end

      def or(other)
        Predicate.new("(#{@sql} OR #{other})")
      end

      def and(other)
        Predicate.new("(#{@sql} AND #{other})")
      end
    end

    # Parenthesised SQL expression (`Arel::Nodes::Grouping.new(expr)`).
    class Grouping < Predicate
      attr_reader :expr

      def initialize(expr)
        @expr = expr
        inner = expr.respond_to?(:to_sql) ? expr.to_sql : expr.to_s
        super("(#{inner})")
      end
    end

    # Extend `Arel::Nodes::Case` to support the simple form
    # `Arel::Nodes::Case.new(col).when(val).then(res)` alongside searched
    # `Arel::Nodes::Case.new.when(pred).then(res)`.
    class Case
      def initialize(case_expr = nil)
        @case = case_expr
        @predicates = []
        @results = []
        @pending = nil
        @fallback = nil
      end

      def self.fragment(value)
        return value.to_sql if value.is_a?(Node) || value.is_a?(Arel::Attribute)
        return "(#{value.to_sql})" if value.is_a?(Arel::SelectManager)
        Nodes.quote_scalar(value)
      end

      def to_s
        text = @case.nil? ? "CASE" : "CASE #{Case.fragment(@case)}"
        i = 0
        while i < @predicates.length
          text = "#{text} WHEN #{@predicates[i]} THEN #{@results[i]}"
          i += 1
        end
        text = "#{text} ELSE #{@fallback}" unless @fallback.nil?
        "#{text} END"
      end
    end

    # `Ascending.new(attr).nulls_first` — an ORDER BY term. `expr` is the
    # node it orders by, as in Rails' Arel::Nodes::Unary, so a reader of
    # `relation.order_values` can ask which column a term sorts on.
    class Ordering < Node
      attr_reader :expr

      def initialize(expr)
        @expr = expr
        @nulls = ""
      end

      def nulls_first
        @nulls = " NULLS FIRST"
        self
      end

      def nulls_last
        @nulls = " NULLS LAST"
        self
      end
    end

    class Ascending < Ordering
      def to_s
        "#{@expr} ASC#{@nulls}"
      end
    end

    class Descending < Ordering
      def to_s
        "#{@expr} DESC#{@nulls}"
      end
    end

    # SQL aggregate / named function (`attr.sum`, `attr.sum.as("total")`, `Arel.star.count.eq(1)`).
    class NamedFunction < Node
      attr_reader :name, :expressions, :alias_name

      def initialize(name, expressions, alias_name = nil, distinct: false)
        @name = name
        @expressions = expressions
        @alias_name = alias_name
        @distinct = distinct
      end

      def as(alias_name)
        NamedFunction.new(@name, @expressions, alias_name.to_s, distinct: @distinct)
      end

      def to_sql
        args = @expressions.map(&:to_s).join(", ")
        inner = @distinct ? "DISTINCT #{args}" : args
        sql = "#{@name}(#{inner})"
        @alias_name ? "#{sql} AS #{@alias_name}" : sql
      end

      def to_s
        to_sql
      end
    end

    class As < Node
      attr_reader :left, :right

      def initialize(left, right)
        @left = left
        @right = right
      end

      def to_sql
        l = @left.respond_to?(:to_sql) ? @left.to_sql : @left.to_s
        r = @right.respond_to?(:to_sql) ? @right.to_sql : @right.to_s
        "#{l} AS #{r}"
      end

      def to_s
        to_sql
      end
    end

    class In < Predicate
      attr_reader :left, :right

      def initialize(left, right)
        @left = left
        @right = right
        l = left.respond_to?(:to_sql) ? left.to_sql : left.to_s
        sql = if right.is_a?(Array)
          right.empty? ? "1=0" : "#{l} IN (#{right.map { |v| Nodes.embed(v) }.join(", ")})"
        elsif right.respond_to?(:to_sql)
          "#{l} IN (#{right.to_sql})"
        else
          "#{l} IN (#{Nodes.embed(right)})"
        end
        super(sql)
      end
    end

    class NotIn < Predicate
      attr_reader :left, :right

      def initialize(left, right)
        @left = left
        @right = right
        l = left.respond_to?(:to_sql) ? left.to_sql : left.to_s
        sql = if right.is_a?(Array)
          right.empty? ? "1=1" : "#{l} NOT IN (#{right.map { |v| Nodes.embed(v) }.join(", ")})"
        elsif right.respond_to?(:to_sql)
          "#{l} NOT IN (#{right.to_sql})"
        else
          "#{l} NOT IN (#{Nodes.embed(right)})"
        end
        super(sql)
      end
    end

    class Union < Node
      attr_reader :left, :right

      def initialize(left, right)
        @left = left
        @right = right
      end

      def _flat_operands
        l = @left.is_a?(Union) ? @left._flat_operands : [@left]
        r = @right.is_a?(Union) ? @right._flat_operands : [@right]
        l + r
      end

      def _render_operand(op)
        sql = op.respond_to?(:to_sql) ? op.to_sql : op.to_s
        op.is_a?(UnionAll) ? "SELECT * FROM (#{sql}) AS __rh_u" : sql
      end

      def to_sql
        _flat_operands.map { |op| _render_operand(op) }.join(" UNION ")
      end

      def to_s
        to_sql
      end
    end

    class UnionAll < Node
      attr_reader :left, :right

      def initialize(left, right)
        @left = left
        @right = right
      end

      def _flat_operands
        l = @left.is_a?(UnionAll) ? @left._flat_operands : [@left]
        r = @right.is_a?(UnionAll) ? @right._flat_operands : [@right]
        l + r
      end

      def _render_operand(op)
        sql = op.respond_to?(:to_sql) ? op.to_sql : op.to_s
        op.is_a?(Union) ? "SELECT * FROM (#{sql}) AS __rh_ua" : sql
      end

      def to_sql
        _flat_operands.map { |op| _render_operand(op) }.join(" UNION ALL ")
      end

      def to_s
        to_sql
      end
    end

    class TableAlias < Node
      attr_reader :relation, :name

      def initialize(relation, name)
        @relation = relation
        @name = name.to_s
      end

      def [](column)
        Arel::Attribute.new("#{Arel._quote_ident(@name)}.#{column}")
      end

      def attribute(column)
        self[column]
      end

      def to_sql
        rel = @relation.respond_to?(:to_sql) ? @relation.to_sql : @relation.to_s
        "#{rel} #{Arel._quote_ident(@name)}"
      end

      def to_s
        to_sql
      end
    end
  end
end
