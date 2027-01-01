# frozen_string_literal: true
# The `pagy` gem (43.6.2–43.8.13): `Pagy::Method#pagy`, the `:offset`
# paginator (`Pagy`), and the `:countless` paginator (`Pagy::Countless`).
#
# The gem hands a controller `pagy([:offset | :countless,] collection, **opts)`,
# answering `[pagy, records]`; views read the `pagy` object (`@pagy.last`,
# `@pagy.page`, `@pagy.count`, `@pagy.next`, ...) and render `@pagy.series_nav`
# / `@pagy.info_tag`. Its markup and paginator state match the real gems
# byte for byte across all three behavioral boundaries (`43.6.2`, `43.7.1`,
# `43.8.8` — see `tests/pagy_oracle/`).
#
# Ruby-family and Spinel runtime (typed via `pagy.rbs`; strict non-Ruby targets
# ledger `pagy` as unsupported): `project.rs` ships this file only when the
# app's Gemfile.lock locks a Pagy 43 release, and appends
# `Pagy.default_limit = ...` (from `Pagy::OPTIONS[:limit]`),
# `Pagy.clamp_offset = true` (`>= 43.7.1`), and `Pagy.floor_countless_page = true`
# (`>= 43.8.4`). `Pagy::Method` is an empty marker so `include Pagy::Method`
# resolves; `ActionController::Base#pagy` provides the implementation.
#
# WHAT IS MODELED
#
# - `pagy(collection, **opts)` and `pagy(:offset, collection, **opts)` on an
#   `ActiveRecord::Relation` (including `has_many` proxies coerced via
#   `Pagy.coerce_collection`) or an `Array` (`collection.instance_of?(Array)`),
#   with `limit:`, `page:`, and `count_over:` (on grouped relations without
#   `limit`/`offset`/`distinct`).
# - `pagy(:countless, relation, **opts)` on an `ActiveRecord::Relation` (zero
#   `COUNT(*)` query; fetches `limit + 1` rows and slices `[0, limit]`),
#   returning `[Pagy::Countless, records]`.
# - `Pagy::OPTIONS[:limit] = <int >= 1>` and `Pagy::OPTIONS.freeze` in
#   `config/initializers/`: omitted `limit:` reads `Pagy.default_limit`, while
#   explicit `limit: nil` / `false` / `""` resets to `Pagy::DEFAULT_LIMIT` (20).
# - Readers `page limit count offset last pages from to previous next`,
#   `series_nav` (7 slots, default `pagy` style, English) and `info_tag` with
#   no arguments (`Pagy::Countless` emits `page=N+LAST` links and `"Page X of Y"`
#   / `"No items found"`).
# - Guarded integer parsing (`Pagy.parse_int`), `Pagy.safe_offset`, and
#   `Pagy.countless_fetch_limit` never feed overflowing strings/floats or
#   NaN/±Infinity to native `to_i` and never wrap offsets or `limit + 1` on
#   Spinel; CRuby/JRuby reopens those hooks in `runtime/pagy_cruby.rb` for
#   exact Bignum / `FloatDomainError` / `CollectionProxy` parity.
#
# WHAT IS NOT, and how each is refused
#
# - Other paginators (`:searchkick`, `:keyset`, `:calendar`, ...), other
#   options (`count:`, `max_limit:`, `client_limit:`, `jsonapi:`, ...),
#   keyword splats (`**options`), positional hash literals, and `:countless` on
#   an `Array` or with `count_over:`: refused at analysis (`analyze/body/pagy`).
# - Methods/arguments not modeled (`page_url`, `series_nav(id: ...)`,
#   `info_tag(item_name: ...)`, `in`, `options`, `series_nav_js`, ...): refused
#   at analysis for both `Pagy` and `Pagy::Countless`.
# - `count_over: true` on a grouped relation that also has `limit`, `offset`,
#   or `distinct`: raises `NotImplementedError`.
# - Nested query keys (`[` / `]`): raises `NotImplementedError`. Malformed `%`
#   escapes raise `ArgumentError` (Rack answers 400).

# `Pagy::Method` for `include Pagy::Method`: see the header.
class Pagy
  module Method
  end

  # The gem's argument error (`expected :limit >= 1; got 0`).
  class OptionError < ArgumentError
  end

  SERIES_SLOTS = 7
  HEX = "0123456789ABCDEF"
  DEFAULT_LIMIT = 20
  MAX_OFFSET = 9223372036854775807
  MAX_INT64_DIGITS = "9223372036854775807"
  MIN_INT64_DIGITS = "9223372036854775808"

  @default_limit = 20
  @clamp_offset = false
  @floor_countless_page = false

  def self.default_limit
    @default_limit
  end

  def self.default_limit=(limit)
    @default_limit = limit
  end

  def self.clamp_offset
    @clamp_offset
  end

  def self.clamp_offset=(enabled)
    @clamp_offset = enabled
  end

  def self.floor_countless_page
    @floor_countless_page
  end

  def self.floor_countless_page=(enabled)
    @floor_countless_page = enabled
  end

  # Overflow and collection coercion hooks: Spinel raises `RangeError` cleanly
  # (never feeding overflowing values to native `to_i` or wrapping offsets /
  # `limit + 1` to negative SQLite values), saturates negative integer-string
  # overflow to MIN_INT64, and keeps collections as-is; `runtime/pagy_cruby.rb`
  # reopens these on CRuby/JRuby for exact Bignum / `FloatDomainError` /
  # `CollectionProxy` parity with the gem.
  def self.parse_overflow_int(_text)
    raise RangeError, "pagy: integer out of 64-bit range"
  end

  def self.parse_negative_overflow_int(_text)
    -9223372036854775807 - 1
  end

  def self.parse_overflow_float(_val)
    raise RangeError, "pagy: integer out of 64-bit range"
  end

  def self.safe_offset_overflow(_limit, _steps)
    raise RangeError, "pagy offset exceeds 64-bit signed integer range"
  end

  def self.countless_fetch_limit(limit)
    raise RangeError, "pagy: limit + 1 exceeds 64-bit integer range" if limit >= MAX_OFFSET
    limit + 1
  end

  def self.coerce_collection(collection)
    collection
  end

  def self.exceeds_digits(digits, bound)
    return true if digits.bytesize > bound.bytesize
    return false if digits.bytesize < bound.bytesize
    i = 0
    n = digits.bytesize
    while i < n
      d = digits.getbyte(i).to_i
      b = bound.getbyte(i).to_i
      return true if d > b
      return false if d < b
      i += 1
    end
    false
  end

  # Ruby's `String#to_i` decimal-prefix parse, guarded against 64-bit overflow.
  def self.parse_int_string(text)
    n = text.bytesize
    i = 0
    while i < n
      b = text.getbyte(i).to_i
      break unless b == 32 || b == 9 || b == 10 || b == 13 || b == 11 || b == 12
      i += 1
    end
    negative = false
    if i < n
      b = text.getbyte(i).to_i
      if b == 45
        negative = true
        i += 1
      elsif b == 43
        i += 1
      end
    end
    digits = +""
    found = false
    while i < n
      b = text.getbyte(i).to_i
      if b >= 48 && b <= 57
        digits << b.chr unless digits.empty? && b == 48
        if digits.bytesize > 19
          return negative ? parse_negative_overflow_int(text) : parse_overflow_int(text)
        end
        found = true
        i += 1
      elsif b == 95 && found && i + 1 < n
        nxt = text.getbyte(i + 1).to_i
        break unless nxt >= 48 && nxt <= 57
        i += 1
      else
        break
      end
    end
    return 0 unless found
    return 0 if digits.empty?
    bound = negative ? MIN_INT64_DIGITS : MAX_INT64_DIGITS
    if exceeds_digits(digits, bound)
      return negative ? parse_negative_overflow_int(text) : parse_overflow_int(text)
    end
    signed = negative ? "-" + digits : digits
    signed.to_i
  end

  # Coerce an Integer, Float, or String to an Integer using guarded 64-bit
  # checks; returns `nil` for types that do not respond to `to_i` (e.g. `true`,
  # nested `ParamValue` arrays/hashes).
  def self.parse_int(val)
    if val.is_a?(Integer)
      val
    elsif val.is_a?(Float)
      if val >= -9223372036854775808.0 && val < 9223372036854775808.0
        val.to_i
      else
        parse_overflow_float(val)
      end
    elsif val.is_a?(String)
      parse_int_string(val)
    else
      nil
    end
  end

  def self.safe_offset(limit, page)
    steps = page - 1
    return 0 if steps <= 0
    if steps > MAX_OFFSET / limit
      return MAX_OFFSET if clamp_offset
      return safe_offset_overflow(limit, steps)
    end
    limit * steps
  end

  # Page numbers with -1 for a gap: the gem's `series` for 7 slots,
  # `compact` unset, e.g. `[1, -1, 7, 8, 9, 10, 11, -1, 36]`.
  def self.compute_series_items(current, last_page)
    items = []
    if SERIES_SLOTS >= last_page
      n = 1
      while n <= last_page
        items << n
        n += 1
      end
    else
      half = (SERIES_SLOTS - 1) / 2
      start = current - half
      if current <= half
        start = 1
      elsif current > last_page - SERIES_SLOTS + half
        start = last_page - SERIES_SLOTS + 1
      end
      n = 0
      while n < SERIES_SLOTS
        items << start + n
        n += 1
      end
      items[0] = 1
      items[1] = -1 unless items[1] == 2
      items[SERIES_SLOTS - 2] = -1 unless items[SERIES_SLOTS - 2] == last_page - 1
      items[SERIES_SLOTS - 1] = last_page
    end
    items
  end

  # The fields are computed through LOCALS and stored once, and the
  # derived methods read through the declared READERS, for the reason
  # pagination.rb gives: an ivar's body type is nullable, a reader's is
  # not.
  def initialize(count, page, limit, path, query)
    raise OptionError, "expected :limit >= 1; got #{limit}" if limit < 1
    raise OptionError, "expected :count >= 0; got #{count}" if count < 0
    raise OptionError, "expected :page >= 1; got #{page}" if page < 1
    last_page = count == 0 ? 1 : ((count - 1) / limit) + 1
    first_row = Pagy.safe_offset(limit, page)
    from_row = 0
    to_row = 0
    in_page = 0
    before = nil
    after = nil
    if page <= last_page
      if count > 0
        from_row = first_row + 1
        remaining = count - first_row
        to_row = limit < remaining ? first_row + limit : count
        in_page = to_row - from_row + 1
      end
      before = page - 1 unless page == 1
      after = page + 1 unless page == last_page
    else
      first_row = count < MAX_OFFSET ? count : MAX_OFFSET if Pagy.clamp_offset
      before = last_page
    end
    @page = page
    @limit = limit
    @count = count
    @offset = first_row
    @last = last_page
    @from = from_row
    @to = to_row
    @in_page = in_page
    @previous = before
    @next = after
    split = Pagy.split_query(query)
    head = split[0].join("&")
    tail = split[1].join("&")
    left = path + "?" + head + (head.empty? ? "" : "&") + "page="
    right = tail.empty? ? "" : "&" + tail
    @url_left = Pagy.escape_html(left)
    @url_right = Pagy.escape_html(right)
  end

  def page
    @page
  end

  def limit
    @limit
  end

  def count
    @count
  end

  def offset
    @offset
  end

  def last
    @last
  end

  def pages
    last
  end

  def from
    @from
  end

  def to
    @to
  end

  def previous
    @previous
  end

  def next
    @next
  end

  def in_page
    @in_page
  end

  def in
    @in_page
  end

  # The gem's `info_tag` with no arguments (English dictionary).
  def info_tag
    total = count
    name = total == 1 ? "item" : "items"
    text = if total == 0
      "No items found"
    elsif in_page == total
      "Displaying #{total} #{name}"
    else
      "Displaying #{name} #{from}-#{to} of #{total} in total"
    end
    %(<span class="pagy info">#{text}</span>)
  end

  # The gem's `series_nav` with no arguments: the `pagy` style, 7 slots.
  def series_nav
    html = +""
    html << previous_tag
    series_items.each do |item|
      if item == -1
        html << %(<a role="separator" aria-disabled="true">&hellip;</a>)
      elsif item == page
        html << %(<a role="link" aria-disabled="true" aria-current="page">#{item}</a>)
      else
        html << anchor(item, item.to_s, "")
      end
    end
    html << next_tag
    label = last == 1 ? "Page" : "Pages"
    %(<nav class="pagy series-nav" aria-label="#{label}">#{html}</nav>)
  end

  def series_items
    Pagy.compute_series_items(page, last)
  end

  def previous_tag
    target = previous
    return %(<a role="link" aria-disabled="true" aria-label="Previous">&lt;</a>) if target.nil?
    anchor(target, "&lt;", "Previous")
  end

  def next_tag
    target = self.next
    return %(<a role="link" aria-disabled="true" aria-label="Next">&gt;</a>) if target.nil?
    anchor(target, "&gt;", "Next")
  end

  # One `<a>`: `rel` is prev/next when the target is the previous/next
  # page, then the aria-label when there is one -- the gem's attribute
  # order.
  def anchor(target, text, aria_label)
    rel = ""
    rel = %( rel="prev") if target == previous
    rel = %( rel="next") if target == self.next
    aria = aria_label.empty? ? "" : %( aria-label="#{aria_label}")
    %(<a href="#{@url_left}#{target}#{@url_right}"#{rel}#{aria}>#{text}</a>)
  end

  # `CGI.escapeHTML`.
  def self.escape_html(text)
    text.gsub("&", "&amp;").gsub("<", "&lt;").gsub(">", "&gt;").gsub("\"", "&quot;").gsub("'", "&#39;")
  end

  # One byte, as `URI.encode_www_form_component` writes it: the
  # unreserved set `* - . _ 0-9 A-Z a-z` as is, a space as `+`, the rest
  # as `%XX`.
  def self.encode_byte(b)
    if (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 42 || b == 45 || b == 46 || b == 95
      b.chr
    elsif b == 32
      "+"
    else
      "%" + HEX[b / 16].to_s + HEX[b % 16].to_s
    end
  end

  def self.hex_digit(b)
    return b - 48 if b >= 48 && b <= 57
    return b - 55 if b >= 65 && b <= 70
    return b - 87 if b >= 97 && b <= 102
    -1
  end

  # The byte one query-string byte, or the `%XX` run starting at `i`,
  # stands for (`+` is a space); -1 for a malformed escape.
  def self.decoded_byte(raw, i)
    b = raw.getbyte(i).to_i
    return 32 if b == 43
    return b unless b == 37
    return -1 if i + 2 >= raw.bytesize
    hi = hex_digit(raw.getbyte(i + 1).to_i)
    lo = hex_digit(raw.getbyte(i + 2).to_i)
    return -1 if hi < 0 || lo < 0
    hi * 16 + lo
  end

  # Decode then re-encode (`encode_www_form_component(decode_www_form_
  # component(raw))`), byte by byte.
  def self.canonical(raw)
    out = +""
    i = 0
    n = raw.bytesize
    while i < n
      d = decoded_byte(raw, i)
      raise ArgumentError, "invalid %-encoding (#{raw})" if d < 0
      out << encode_byte(d)
      i += raw.getbyte(i).to_i == 37 ? 3 : 1
    end
    out
  end

  # The decoded text of a value, for `String#to_i` and space splitting:
  # ASCII bytes as themselves, anything else as `?` (a non-digit either way).
  def self.decoded_text(raw)
    out = +""
    i = 0
    n = raw.bytesize
    while i < n
      d = decoded_byte(raw, i)
      raise ArgumentError, "invalid %-encoding (#{raw})" if d < 0
      out << (d < 128 ? d.chr : "?")
      i += raw.getbyte(i).to_i == 37 ? 3 : 1
    end
    out
  end

  # `request.GET` the way the gem reads it, for a flat query: the pairs
  # in first-seen order, a repeated key keeping its first position and
  # its LAST value, a bare `k` staying `k` and `k=` staying `k=`, empty
  # segments and empty keys dropped. Returns
  # `[pairs before page, pairs after page]` with the `page` pair
  # removed (the link writes its own) and any `limit` pair dropped.
  def self.split_query(query)
    keys = []
    pairs = []
    query.split("&").each do |segment|
      next if segment.empty?
      eq = segment.index("=")
      raw_key = eq.nil? ? segment : segment[0, eq].to_s
      key = canonical(raw_key)
      next if key.empty?
      if key.include?("%5B") || key.include?("%5D")
        raise NotImplementedError, "pagy: a query key with [ or ] is a nested parameter; links for it are not modeled (#{raw_key})"
      end
      pair = eq.nil? ? key : key + "=" + canonical(segment[eq + 1, segment.length].to_s)
      at = keys.index(key)
      if at.nil?
        keys << key
        pairs << pair
      else
        pairs[at] = pair
      end
    end
    head = []
    tail = []
    seen_page = false
    keys.each_with_index do |key, i|
      next if key == "limit"
      if key == "page"
        seen_page = true
        next
      end
      if seen_page
        tail << pairs[i].to_s
      else
        head << pairs[i].to_s
      end
    end
    [head, tail]
  end

  # Raw decoded value of the last `page` query pair (`nil` if absent or bare
  # `page` without `=`, `""` for `page=`, decoded String otherwise).
  def self.raw_page_param(query)
    found = false
    has_value = false
    raw_value = ""
    query.split("&").each do |segment|
      next if segment.empty?
      eq = segment.index("=")
      raw_key = eq.nil? ? segment : segment[0, eq].to_s
      next unless canonical(raw_key) == "page"
      found = true
      if eq.nil?
        has_value = false
        raw_value = ""
      else
        has_value = true
        raw_value = segment[eq + 1, segment.length].to_s
      end
    end
    return nil unless found && has_value
    decoded_text(raw_value)
  end

  # `Pagy::Request#resolve_page(force_integer: true)`:
  # `params["page"].to_s.to_i`, floored at 1.
  def self.page_param(query)
    raw = raw_page_param(query)
    return 1 if raw.nil?
    n = parse_int_string(raw)
    n < 1 ? 1 : n
  end

  # `Pagy::Method` + `Pagy::Request#resolve_limit`:
  # omitted `:limit` uses `Pagy.default_limit` (`Pagy::OPTIONS[:limit]`, default
  # 20); explicit `limit: nil` / `false` / `""` resets to `DEFAULT_LIMIT` (20).
  def self.resolve_limit(options)
    return default_limit if options.nil? || !options.key?(:limit)
    raw = options[:limit]
    return DEFAULT_LIMIT if raw.nil? || raw == false || raw == ""
    val = parse_int(raw)
    raise OptionError, "expected :limit >= 1; got #{raw.inspect}" if val.nil? || val < 1
    val
  end

  # `Pagy::OffsetPaginator` + `Pagy#assign_options` / `assign_and_check`:
  # `nil`/`false` falls back to query param; `""` becomes 1 (no query fallback);
  # other values parse via `parse_int` and must be >= 1.
  def self.resolve_offset_page(options, query)
    raw = options.nil? ? nil : options[:page]
    return page_param(query) if raw.nil? || raw == false
    return 1 if raw == ""
    val = parse_int(raw)
    raise OptionError, "expected :page >= 1; got #{raw.inspect}" if val.nil? || val < 1
    val
  end

  # `Pagy::CountlessPaginator`: builds a `Pagy::Countless` from options + query.
  def self.build_countless(options, path, query)
    limit = resolve_limit(options)
    raw = options.nil? ? nil : options[:page]
    page = 1
    known_last = nil
    if raw.nil? || raw == false
      q = raw_page_param(query)
      if !q.nil? && !q.empty?
        parts = q.split
        unless parts.empty?
          raw_p = parse_int_string(parts[0].to_s)
          if floor_countless_page
            page = raw_p < 1 ? 1 : raw_p
          else
            raise OptionError, "expected :page >= 1; got #{raw_p}" if raw_p < 1
            page = raw_p
          end
          if parts.length > 1
            raw_l = parse_int_string(parts[1].to_s)
            known_last = raw_l if raw_l > 0
          end
        end
      end
    elsif raw.is_a?(String)
      parts = raw.split
      unless parts.empty?
        raw_p = parse_int_string(parts[0].to_s)
        if floor_countless_page
          page = raw_p < 1 ? 1 : raw_p
        else
          raise OptionError, "expected :page >= 1; got #{raw_p}" if raw_p < 1
          page = raw_p
        end
        if parts.length > 1
          raw_l = parse_int_string(parts[1].to_s)
          known_last = raw_l if raw_l > 0
        end
      end
    else
      val = parse_int(raw)
      raise OptionError, "expected :page >= 1; got #{raw.inspect}" if val.nil? || val < 1
      page = val
    end
    Countless.new(page, limit, known_last, path, query)
  end

  # Standalone class (not `< Pagy`) so `count -> Integer?` does not widen
  # `Pagy#count -> Integer` under static override checking on Spinel.
  class Countless
    def initialize(page, limit, known_last, path, query)
      raise OptionError, "expected :limit >= 1; got #{limit}" if limit < 1
      raise OptionError, "expected :page >= 1; got #{page}" if page < 1
      @page = page
      @limit = limit
      @has_count = false
      @known_last = known_last
      @offset = Pagy.safe_offset(limit, page)
      @last = known_last.nil? ? 1 : known_last
      @from = 0
      @to = 0
      @in_page = 0
      @previous = nil
      @next = nil
      split = Pagy.split_query(query)
      head = split[0].join("&")
      tail = split[1].join("&")
      left = path + "?" + head + (head.empty? ? "" : "&") + "page="
      right = tail.empty? ? "" : "&" + tail
      @url_left = Pagy.escape_html(left)
      @url_right = Pagy.escape_html(right)
    end

    def finalize(fetched_size)
      current = page
      lim = limit
      off = offset
      known = @known_last
      if fetched_size == 0 && current == 1
        @has_count = true
      end
      unless fetched_size > 0 || current == 1
        @in_page = 0
        @from = 0
        @to = 0
        target_last = current - 1
        target_last = 1 if target_last < 1
        @last = !known.nil? && known < target_last ? known : target_last
        @previous = @last
        @next = nil
        return self
      end
      past = !known.nil? && current < known
      more = fetched_size > lim
      unless past && more
        @last = more ? current + 1 : current
      end
      in_p = fetched_size < lim ? fetched_size : lim
      @in_page = in_p
      @from = in_p == 0 ? 0 : off + 1
      @to = off + in_p
      @previous = current == 1 ? nil : current - 1
      @next = current == @last ? nil : current + 1
      self
    end

    def page
      @page
    end

    def limit
      @limit
    end

    def count
      @has_count ? 0 : nil
    end

    def offset
      @offset
    end

    def last
      @last
    end

    def pages
      last
    end

    def from
      @from
    end

    def to
      @to
    end

    def previous
      @previous
    end

    def next
      @next
    end

    def in_page
      @in_page
    end

    def in
      @in_page
    end

    def info_tag
      return %(<span class="pagy info">No items found</span>) if @has_count
      %(<span class="pagy info">Page #{page} of #{last}</span>)
    end

    def series_nav
      html = +""
      html << previous_tag
      series_items.each do |item|
        if item == -1
          html << %(<a role="separator" aria-disabled="true">&hellip;</a>)
        elsif item == page
          html << %(<a role="link" aria-disabled="true" aria-current="page">#{item}</a>)
        else
          html << anchor(item, item.to_s, "")
        end
      end
      html << next_tag
      label = last == 1 ? "Page" : "Pages"
      %(<nav class="pagy series-nav" aria-label="#{label}">#{html}</nav>)
    end

    def series_items
      Pagy.compute_series_items(page, last)
    end

    def previous_tag
      target = previous
      return %(<a role="link" aria-disabled="true" aria-label="Previous">&lt;</a>) if target.nil?
      anchor(target, "&lt;", "Previous")
    end

    def next_tag
      target = self.next
      return %(<a role="link" aria-disabled="true" aria-label="Next">&gt;</a>) if target.nil?
      anchor(target, "&gt;", "Next")
    end

    def anchor(target, text, aria_label)
      rel = ""
      rel = %( rel="prev") if target == previous
      rel = %( rel="next") if target == self.next
      aria = aria_label.empty? ? "" : %( aria-label="#{aria_label}")
      %(<a href="#{@url_left}#{target}+#{last}#{@url_right}"#{rel}#{aria}>#{text}</a>)
    end
  end
end

module ActionController
  class Base
    # `Pagy::Method#pagy` for `:offset` (default) and `:countless`:
    # `[pagy, records]`. Uses positional optional parameters (not keywords) so
    # that a prepended wrapper's zsuper (`def pagy(collection, **vars)`,
    # `def pagy(*args, **vars)`, `def pagy(*, **)`, `def pagy(...)`) forwards
    # trailing kwargs into the final hash slot.
    def pagy(first, second = nil, third = nil)
      if first.is_a?(Symbol)
        pagy_dispatch(first, second, third)
      else
        pagy_dispatch(:offset, first, second)
      end
    end

    def pagy_dispatch(paginator_kind, raw_collection, raw_options)
      options = raw_options.is_a?(Hash) ? raw_options : nil
      collection = Pagy.coerce_collection(raw_collection)
      current = request
      path = current.nil? ? request_path.split("?", 2)[0].to_s : current.script_name + current.path
      query = current.nil? ? query_string : current.query_string
      if paginator_kind == :countless
        raise ArgumentError, "pagy: :countless requires an ActiveRecord::Relation" unless collection.is_a?(ActiveRecord::Relation)
        paginator = Pagy.build_countless(options, path, query)
        fetched = collection.offset(paginator.offset).limit(Pagy.countless_fetch_limit(paginator.limit)).to_a
        paginator.finalize(fetched.length)
        return [paginator, fetched[0, paginator.limit] || []]
      end
      raise Pagy::OptionError, "unsupported paginator #{paginator_kind.inspect}" unless paginator_kind == :offset
      limit = Pagy.resolve_limit(options)
      page = Pagy.resolve_offset_page(options, query)
      if collection.instance_of?(Array)
        paginator = Pagy.new(collection.length, page, limit, path, query)
        return [paginator, collection[paginator.offset, paginator.limit] || []]
      end
      raise ArgumentError, "pagy: collection must be an ActiveRecord::Relation or Array" unless collection.is_a?(ActiveRecord::Relation)
      if !options.nil? && options[:count_over]
        if !collection.group_clauses.empty? && (!collection.limit_value.nil? || !collection.offset_value.nil? || collection.distinct_value)
          raise NotImplementedError, "pagy: count_over: true on a grouped relation with limit, offset, or distinct is not modeled"
        end
      end
      total = collection.count
      paginator = Pagy.new(total, page, limit, path, query)
      [paginator, collection.offset(paginator.offset).limit(paginator.limit)]
    end
  end
end
