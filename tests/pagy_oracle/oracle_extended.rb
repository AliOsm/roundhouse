# frozen_string_literal: true
# Extended oracle generator for Pagy 43 across all 3 behavioral boundaries:
#   - 43.6.2 (clamp_offset=false, floor_countless_page=false):
#       ruby -I /tmp/pr2review_dl/pagy4362/pagy-43.6.2/lib tests/pagy_oracle/oracle_extended.rb > tests/pagy_oracle/cases_43_6_2_extra.jsonl
#   - 43.7.1 (clamp_offset=true, floor_countless_page=false):
#       ruby -I /tmp/pr2review_dl/versions/pagy-43.7.1/lib tests/pagy_oracle/oracle_extended.rb > tests/pagy_oracle/cases_43_7_1.jsonl
#   - 43.8.8 (clamp_offset=true, floor_countless_page=true):
#       ruby -e 'gem "pagy", "= 43.8.8"; load "tests/pagy_oracle/oracle_extended.rb"' > tests/pagy_oracle/cases_43_8_8.jsonl
#
# Drives the REAL pagy gem on ActiveRecord + SQLite + Rack and prints one JSON
# object per case. Never hand-edit the generated JSONL files.

require "json"
require "active_record"
require "rack"
require "pagy"

ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: ":memory:")
ActiveRecord::Schema.verbose = false
ActiveRecord::Schema.define do
  create_table(:items) do |t|
    t.string :name
    t.string :category
  end
end

class Item < ActiveRecord::Base; end

class FakeController
  include Pagy::Method

  def initialize(path, query)
    @path = path
    @query = query
  end

  def request
    q = @query
    path = @path
    Struct.new(:base_url, :path, :GET, :POST, :cookies)
          .new("http://example.org", path, Rack::Utils.parse_nested_query(q), {}, {})
  end

  public :pagy
end

def json_opts(opts)
  opts.each_with_object({}) do |(k, v), acc|
    acc[k.to_s] = if v.is_a?(Float) && v.nan?
      { "__special__" => "NaN" }
    elsif v.is_a?(Float) && v.infinite?
      { "__special__" => v.positive? ? "Infinity" : "-Infinity" }
    else
      v
    end
  end
end

def run_case(kind:, collection_kind:, count:, path:, query:, options_limit: nil, opts: {})
  Pagy::OPTIONS.clear
  Pagy::OPTIONS[:limit] = options_limit unless options_limit.nil?
  base = {
    "pagy_version" => Pagy::VERSION,
    "kind" => kind.to_s,
    "collection" => collection_kind,
    "count" => count,
    "path" => path,
    "query" => query,
    "options_limit" => options_limit,
    "opts" => json_opts(opts),
  }
  begin
    c = FakeController.new(path, query)
    collection = case collection_kind
    when "array"
      (1..count).to_a
    when "relation"
      Item.delete_all
      Item.insert_all((1..count).map { |i| { id: i, name: "n#{i}", category: "c#{i % 3}" } }) if count > 0
      Item.order(:id)
    when "grouped"
      Item.delete_all
      # 5 categories: c0 (3 rows), c1 (2 rows), c2 (1 row - filtered by HAVING >= 2), c3 (4 rows), c4 (2 rows)
      # Groups surviving HAVING COUNT(*) >= 2: c0 (max id 10), c1 (max id 8), c3 (max id 12), c4 (max id 11)
      # Ordered by latest_id DESC: c3, c4, c0, c1 (4 groups)
      rows = [
        { id: 1, name: "a1", category: "c0" },
        { id: 2, name: "a2", category: "c1" },
        { id: 3, name: "a3", category: "c2" },
        { id: 4, name: "a4", category: "c3" },
        { id: 5, name: "a5", category: "c4" },
        { id: 6, name: "a6", category: "c0" },
        { id: 7, name: "a7", category: "c3" },
        { id: 8, name: "a8", category: "c1" },
        { id: 9, name: "a9", category: "c3" },
        { id: 10, name: "a10", category: "c0" },
        { id: 11, name: "a11", category: "c4" },
        { id: 12, name: "a12", category: "c3" },
      ]
      Item.insert_all(rows)
      Item.select("category, MAX(id) AS latest_id")
          .group(:category)
          .having("COUNT(*) >= 2")
          .order("latest_id DESC")
    else
      raise "unknown collection_kind: #{collection_kind}"
    end

    pagy, records = case kind
    when :implicit
      c.pagy(collection, **opts)
    when :offset
      c.pagy(:offset, collection, **opts)
    when :countless
      c.pagy(:countless, collection, **opts)
    end

    ids = case collection_kind
    when "array"
      records
    when "grouped"
      records.map(&:category)
    else
      records.map(&:id)
    end

    puts JSON.generate(base.merge(
      "page" => pagy.page,
      "limit" => pagy.limit,
      "last" => pagy.last,
      "total" => pagy.count,
      "offset" => pagy.offset,
      "from" => pagy.from,
      "to" => pagy.to,
      "previous" => pagy.previous,
      "next" => pagy.next,
      "ids" => ids,
      "series_nav" => pagy.series_nav,
      "info_tag" => pagy.info_tag,
    ))
  rescue StandardError => e
    puts JSON.generate(base.merge("error" => e.class.name))
  ensure
    Pagy::OPTIONS.clear
  end
end

# 1. :countless over ActiveRecord relation
[0, 1, 2, 5, 7].each do |n|
  ["", "page=1", "page=2", "page=3", "page=4", "page=5"].each do |q|
    run_case(kind: :countless, collection_kind: "relation", count: n, path: "/articles", query: q, opts: { limit: 2 })
  end
end

# :countless composite `page=N+LAST`, whitespace, empty, malformed, huge page, query preservation
[
  "page=1+5",
  "page=2+5",
  "page=3+5",
  "page=4+5",
  "page=5+2",
  "page=5+10",
  "page=2+0",
  "page=2+-3",
  "page=2+abc",
  "page=2+5+99",
  "page=",
  "page",
  "page=+",
  "page=%20%20",
  "page=%09",
  "page=abc",
  "page=0+5",
  "page=-3",
  "page=2%205",
  "page=2%2B5",
  "sort=top&page=2+4",
  "page=2+4&sort=top",
  "page=9999",
  "page=99999999999999999999",
].each do |q|
  run_case(kind: :countless, collection_kind: "relation", count: 7, path: "/articles", query: q, opts: { limit: 2 })
end
# :countless empty table with known_last
run_case(kind: :countless, collection_kind: "relation", count: 0, path: "/articles", query: "page=1+5", opts: { limit: 2 })
run_case(kind: :countless, collection_kind: "relation", count: 0, path: "/articles", query: "page=2+5", opts: { limit: 2 })

# :countless option coercion (`page:` and `limit:`)
[
  { limit: 2, page: 1 },
  { limit: 2, page: 2 },
  { limit: 2, page: 0 },
  { limit: 2, page: -1 },
  { limit: 2, page: "" },
  { limit: 2, page: " " },
  { limit: 2, page: "2 5" },
  { limit: 2, page: "abc" },
  { limit: 2, page: "0 5" },
  { limit: 2, page: nil },
  { limit: 2, page: false },
  { limit: 2, page: true },
  { limit: 2, page: 2.9 },
  { limit: "3" },
  { limit: 3.7 },
  { limit: 0 },
  { limit: "abc" },
  { limit: true },
  { limit: 9223372036854775807 },
].each do |opts|
  run_case(kind: :countless, collection_kind: "relation", count: 7, path: "/articles", query: "page=3+5", opts: opts)
end

# 2. :offset (implicit and explicit) over Array
[0, 1, 7, 25].each do |n|
  ["", "page=1", "page=2", "page=4", "page=5", "page=9999"].each do |q|
    run_case(kind: :offset, collection_kind: "array", count: n, path: "/items", query: q, opts: { limit: 2 })
  end
end
run_case(kind: :implicit, collection_kind: "array", count: 7, path: "/items", query: "page=2", opts: { limit: 2 })
run_case(kind: :offset, collection_kind: "array", count: 7, path: "/items", query: "page=99999999999999999999", opts: { limit: 2 })

# Array + :offset option coercion (including Float overflow / NaN / Infinity)
[
  { limit: 2, page: 2 },
  { limit: 2, page: "" },
  { limit: 2, page: nil },
  { limit: 2, page: false },
  { limit: 2, page: "2" },
  { limit: 2, page: "2abc" },
  { limit: 2, page: 2.9 },
  { limit: 2, page: 0 },
  { limit: 2, page: "0" },
  { limit: 2, page: "abc" },
  { limit: 2, page: "   " },
  { limit: 2, page: true },
  { limit: 2, page: 1e20 },
  { limit: 2, page: Float::NAN },
  { limit: 2, page: Float::INFINITY },
  { limit: 2, page: -Float::INFINITY },
  { limit: "3" },
  { limit: 2.8 },
  { limit: nil },
  { limit: false },
  { limit: "" },
  { limit: 0 },
  { limit: "abc" },
  { limit: true },
].each do |opts|
  run_case(kind: :offset, collection_kind: "array", count: 7, path: "/items", query: "page=3", opts: opts)
end

# 3. :offset over ActiveRecord relation — offset clamping boundary + MAX_OFFSET limit
run_case(kind: :offset, collection_kind: "relation", count: 7, path: "/articles", query: "page=5", opts: { limit: 2 })
run_case(kind: :offset, collection_kind: "relation", count: 7, path: "/articles", query: "page=99999999999999999999", opts: { limit: 2 })
run_case(kind: :offset, collection_kind: "relation", count: 7, path: "/articles", query: "", opts: { limit: 9223372036854775807 })
run_case(kind: :offset, collection_kind: "relation", count: 7, path: "/articles", query: "page=2", opts: { limit: 9223372036854775807 })

# 4. Pagy::OPTIONS[:limit] = 10 — omitted vs limit: nil / false / "" / explicit int
[
  {},
  { limit: nil },
  { limit: false },
  { limit: "" },
  { limit: 3 },
].each do |opts|
  run_case(kind: :implicit, collection_kind: "relation", count: 25, path: "/articles", query: "", options_limit: 10, opts: opts)
  run_case(kind: :offset, collection_kind: "array", count: 25, path: "/items", query: "page=2", options_limit: 10, opts: opts)
  run_case(kind: :countless, collection_kind: "relation", count: 25, path: "/articles", query: "", options_limit: 10, opts: opts)
end

# 5. count_over: true on grouped relation with HAVING + aliased ORDER BY
["", "page=1", "page=2", "page=3"].each do |q|
  run_case(kind: :offset, collection_kind: "grouped", count: 12, path: "/grouped", query: q, opts: { limit: 2, count_over: true })
end
