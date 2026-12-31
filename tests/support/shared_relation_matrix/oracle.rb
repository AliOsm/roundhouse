require_relative "../rails_oracle"
require_relative "fixtures"

exit 77 unless RailsOracle.available?("activerecord", sqlite3: ">= 2.9")
RailsOracle.activate("activerecord", sqlite3: ">= 2.9")
require "active_record"
ActiveRecord::Schema.verbose = false

def canonical(value)
  case value
  when Array then value.map { |item| canonical(item) }
  when ActiveRecord::Base then "#{value.class.name.demodulize}##{value.id}"
  when String, Numeric, TrueClass, FalseClass, NilClass then value
  else raise "Unexpected #{value.class}"
  end
end

# Use a fresh namespace and database per app, without booting Rails 77 times.
def verify(c, index)
  key = c.fetch("key")
  app = RelationMatrix.const_set("App#{index}", Module.new)
  ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
  app.module_eval(RelationMatrix.schema(c), "#{key}/schema.rb")
  RelationMatrix.models(c).each { |name, source| app.module_eval(source, "#{key}/#{name}.rb") }
  app.module_eval(c["service"], "#{key}/article_filter.rb") if c["service"]
  ActiveRecord::Base.connection_pool.with_connection do |db|
    c.fetch("examples").each do |args, expected|
      RelationMatrix.seed(c).each { |sql| db.execute(sql) }
      receiver = app.const_get(:Article, false).new(id: 1)
      actual = canonical(receiver.public_send(c.fetch("name"), *args))
      unless actual.eql?(expected)
        raise "#{key} #{args.inspect}: expected #{expected.inspect}, got #{actual.inspect}"
      end
    end
  end
ensure
  ActiveRecord::Base.connection_pool.disconnect!
end

cases = RelationMatrix.cases
cases.each_with_index { |c, index| verify(c, index) }
puts "#{cases.size} cases, #{cases.sum { |c| c.fetch("examples").size }} inputs"
