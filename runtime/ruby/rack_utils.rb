# frozen_string_literal: true
require "cgi"

# `Rack::Utils.q_values`, `Rack::Utils.select_best_encoding`, `Rack::Utils.unescape_path`,
# `Rack::Utils.escape_html`, `Rack::Utils.escape`, `Rack::Utils.unescape`,
# `Rack::Utils.status_code`, `Rack::Utils.parse_query`, `Rack::Utils.parse_nested_query`,
# `Rack::Utils.build_query`, `Rack::Utils.secure_compare`, `Rack::Utils::HTTP_STATUS_CODES`,
# and the `Rack::QueryParser` error hierarchy, ported from rack 3.2
# (lib/rack/utils.rb and lib/rack/query_parser.rb) for the trees that have no rack gem to load. The
# ruby family swaps this file for `require "rack/utils"` (see
# `project::ruby_runtime_files`), so the gem's own code runs there —
# the registry types the constant the same way regardless
# (`analyze::registry::stdlib`), so it must match the real gem's table
# exactly here too.
#
# campfire's `CachedResponses#cache_read_response` negotiates the body's
# encoding with them before it reuses a cached page:
#
#     Rack::Utils.select_best_encoding(%w[ gzip identity ],
#       Rack::Utils.q_values(request.headers["Accept-Encoding"]))
#
# so the answer decides whether a client is sent gzip bytes, and has to
# be rack's exactly — including `identity` being acceptable unless a
# client refuses it with `q=0`, and a `*` standing for every available
# encoding the header did not name.
#
# The two methods are rack's, with its multiple assignments and
# `&:first` spelled as index reads and its sort written out. `q_values` answers a
# pair per comma-separated part: the media/encoding name (nil for an
# empty part, as rack's destructuring of `[]` gives) and its quality.
module Rack
  # rack 3.2's `lib/rack/constants.rb`, value for value: the env keys and header names a middleware reads
  # (message_bus's `env[Rack::RACK_SESSION_OPTIONS]`).
  HTTP_HOST = "HTTP_HOST"
  HTTP_PORT = "HTTP_PORT"
  HTTPS = "HTTPS"
  PATH_INFO = "PATH_INFO"
  REQUEST_METHOD = "REQUEST_METHOD"
  REQUEST_PATH = "REQUEST_PATH"
  SCRIPT_NAME = "SCRIPT_NAME"
  QUERY_STRING = "QUERY_STRING"
  SERVER_PROTOCOL = "SERVER_PROTOCOL"
  SERVER_NAME = "SERVER_NAME"
  SERVER_PORT = "SERVER_PORT"
  HTTP_COOKIE = "HTTP_COOKIE"
  CACHE_CONTROL = "cache-control"
  CONTENT_LENGTH = "content-length"
  CONTENT_TYPE = "content-type"
  ETAG = "etag"
  EXPIRES = "expires"
  SET_COOKIE = "set-cookie"
  TRANSFER_ENCODING = "transfer-encoding"
  GET = "GET"
  POST = "POST"
  PUT = "PUT"
  PATCH = "PATCH"
  DELETE = "DELETE"
  HEAD = "HEAD"
  OPTIONS = "OPTIONS"
  CONNECT = "CONNECT"
  LINK = "LINK"
  UNLINK = "UNLINK"
  TRACE = "TRACE"
  RACK_VERSION = "rack.version"
  RACK_TEMPFILES = "rack.tempfiles"
  RACK_EARLY_HINTS = "rack.early_hints"
  RACK_ERRORS = "rack.errors"
  RACK_LOGGER = "rack.logger"
  RACK_INPUT = "rack.input"
  RACK_SESSION = "rack.session"
  RACK_SESSION_OPTIONS = "rack.session.options"
  RACK_SHOWSTATUS_DETAIL = "rack.showstatus.detail"
  RACK_URL_SCHEME = "rack.url_scheme"
  RACK_HIJACK = "rack.hijack"
  RACK_IS_HIJACK = "rack.hijack?"
  RACK_RECURSIVE_INCLUDE = "rack.recursive.include"
  RACK_MULTIPART_BUFFER_SIZE = "rack.multipart.buffer_size"
  RACK_MULTIPART_TEMPFILE_FACTORY = "rack.multipart.tempfile_factory"
  RACK_RESPONSE_FINISHED = "rack.response_finished"
  RACK_PROTOCOL = "rack.protocol"
  RACK_REQUEST_FORM_INPUT = "rack.request.form_input"
  RACK_REQUEST_FORM_HASH = "rack.request.form_hash"
  RACK_REQUEST_FORM_PAIRS = "rack.request.form_pairs"
  RACK_REQUEST_FORM_VARS = "rack.request.form_vars"
  RACK_REQUEST_FORM_ERROR = "rack.request.form_error"
  RACK_REQUEST_COOKIE_HASH = "rack.request.cookie_hash"
  RACK_REQUEST_COOKIE_STRING = "rack.request.cookie_string"
  RACK_REQUEST_QUERY_HASH = "rack.request.query_hash"
  RACK_REQUEST_QUERY_STRING = "rack.request.query_string"
  RACK_METHODOVERRIDE_ORIGINAL_METHOD = "rack.methodoverride.original_method"

  # rack 3.2's `lib/rack/bad_request.rb` and `lib/rack/multipart/parser.rb`
  # error hierarchy for targets without the rack gem (the ruby family loads
  # rack itself under this file's require path).
  module BadRequest
  end

  module Multipart
    class BoundaryTooLongError < StandardError
      include BadRequest
    end

    Error = BoundaryTooLongError

    class MultipartPartLimitError < Errno::EMFILE
      include BadRequest
    end

    class MultipartTotalPartLimitError < StandardError
      include BadRequest
    end
  end

  # rack 3.2's `lib/rack/query_parser.rb` error hierarchy for targets without
  # the rack gem. Only the exception classes are ported here; constructing or
  # subclassing `Rack::QueryParser` is refused at analyze time.
  class QueryParser
    class ParameterTypeError < TypeError
      include BadRequest
    end

    class InvalidParameterError < ArgumentError
      include BadRequest
    end

    class QueryLimitError < RangeError
      include BadRequest
    end

    ParamsTooDeepError = QueryLimitError
  end

  module Utils
    ParameterTypeError = QueryParser::ParameterTypeError
    InvalidParameterError = QueryParser::InvalidParameterError
    ParamsTooDeepError = QueryParser::ParamsTooDeepError

    # Status code => reason phrase. An app's error-response helpers
    # read this directly (`HTTP_STATUS_CODES[code]`), never through a
    # method, so there is no `self.` wrapper to write — just the table.
    HTTP_STATUS_CODES = {
      100 => "Continue",
      101 => "Switching Protocols",
      102 => "Processing",
      103 => "Early Hints",
      200 => "OK",
      201 => "Created",
      202 => "Accepted",
      203 => "Non-Authoritative Information",
      204 => "No Content",
      205 => "Reset Content",
      206 => "Partial Content",
      207 => "Multi-Status",
      208 => "Already Reported",
      226 => "IM Used",
      300 => "Multiple Choices",
      301 => "Moved Permanently",
      302 => "Found",
      303 => "See Other",
      304 => "Not Modified",
      305 => "Use Proxy",
      307 => "Temporary Redirect",
      308 => "Permanent Redirect",
      400 => "Bad Request",
      401 => "Unauthorized",
      402 => "Payment Required",
      403 => "Forbidden",
      404 => "Not Found",
      405 => "Method Not Allowed",
      406 => "Not Acceptable",
      407 => "Proxy Authentication Required",
      408 => "Request Timeout",
      409 => "Conflict",
      410 => "Gone",
      411 => "Length Required",
      412 => "Precondition Failed",
      413 => "Content Too Large",
      414 => "URI Too Long",
      415 => "Unsupported Media Type",
      416 => "Range Not Satisfiable",
      417 => "Expectation Failed",
      421 => "Misdirected Request",
      422 => "Unprocessable Content",
      423 => "Locked",
      424 => "Failed Dependency",
      425 => "Too Early",
      426 => "Upgrade Required",
      428 => "Precondition Required",
      429 => "Too Many Requests",
      431 => "Request Header Fields Too Large",
      451 => "Unavailable For Legal Reasons",
      500 => "Internal Server Error",
      501 => "Not Implemented",
      502 => "Bad Gateway",
      503 => "Service Unavailable",
      504 => "Gateway Timeout",
      505 => "HTTP Version Not Supported",
      506 => "Variant Also Negotiates",
      507 => "Insufficient Storage",
      508 => "Loop Detected",
      511 => "Network Authentication Required",
    }.freeze

    # Rack's `status_code`: Symbol lookup via ActionController's table (which
    # carries Rack 3.2's 60 current + 4 obsolete names), and `to_i` for every
    # other value (Integer, String, Float, nil).
    def self.status_code(status)
      if status.is_a?(Symbol)
        code = ActionController.symbol_status_code(status)
        raise ArgumentError, "Unrecognized status code #{status.inspect}" if code.nil?
        code
      else
        status.to_i
      end
    end

    def self.q_values(q_value_header)
      out = []
      q_value_header.to_s.split(",").each do |part|
        pieces = part.split(";", 2)
        value = pieces.empty? ? nil : pieces[0].strip
        quality = 1.0
        if pieces.length > 1
          md = /\Aq=([\d.]+)/.match(pieces[1].strip)
          quality = md[1].to_f unless md.nil?
        end
        out.push([value, quality])
      end
      out
    end

    # Only the first 16 encodings are considered, as rack does.
    def self.select_best_encoding(available_encodings, accept_encoding)
      accept = accept_encoding.take(16)
      expanded = []
      wildcard_seen = false
      accept.each do |pair|
        m = pair[0]
        q = pair[1]
        preference = available_encodings.index(m) || available_encodings.size
        if m == "*"
          unless wildcard_seen
            named = accept.map { |named_pair| named_pair[0] }
            (available_encodings - named).each do |m2|
              expanded.push([m2, q, preference])
            end
            wildcard_seen = true
          end
        else
          expanded.push([m, q, preference])
        end
      end
      # Rack sorts by quality, highest first, then by the server's
      # preference. A stable insertion sort with that order: entries that
      # tie on both are the same name, or names not on offer, so the
      # answer does not depend on how a tie is broken.
      # `take(0)`, not `[]`: an empty Array of `expanded`'s own entry type.
      sorted = expanded.take(0)
      expanded.each do |entry|
        i = 0
        while i < sorted.length && (sorted[i][1] > entry[1] || (sorted[i][1] == entry[1] && sorted[i][2] <= entry[2]))
          i += 1
        end
        sorted.insert(i, entry)
      end
      candidates = sorted.map { |entry| entry[0] }
      candidates.push("identity") unless candidates.include?("identity")
      expanded.each do |entry|
        candidates.delete(entry[0]) if entry[1] == 0.0
      end
      (candidates & available_encodings)[0]
    end

    # rack's `unescape_path` is `URI::RFC2396_PARSER.unescape`: each `%`
    # followed by two hex digits becomes that byte, and anything else, `+`
    # included, stays as written. The bytes are read as UTF-8, as URI reads
    # a UTF-8 path, so `%ff` answers a String that is not valid UTF-8.
    def self.unescape_path(s)
      out = +""
      i = 0
      n = s.bytesize
      while i < n
        b = s.getbyte(i)
        hi = i + 2 < n ? path_hex_value(s.getbyte(i + 1)) : -1
        lo = i + 2 < n ? path_hex_value(s.getbyte(i + 2)) : -1
        if b == 37 && hi >= 0 && lo >= 0
          out << (hi * 16 + lo).chr
          i += 3
        else
          out << b.chr
          i += 1
        end
      end
      out.force_encoding("UTF-8")
    end

    # Rack escapes even marked-safe strings. Spinel bundles CGI, so use
    # the same implementation as Rack's fallback for ERB::Escape.
    def self.escape_html(value)
      escaped = CGI.escapeHTML(value.to_s)
      escaped
    end

    # Rack's `escape`, `URI.encode_www_form_component`: ASCII letters, digits and `*-._` as written, a space as `+`,
    # every other byte as `%XX` (OmniAuth's failure redirect's `message=`).
    def self.escape(s)
      out = +""
      text = s.to_s
      i = 0
      n = text.bytesize
      while i < n
        b = text.getbyte(i)
        if (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 42 || b == 45 || b == 46 || b == 95
          out << b.chr
        elsif b == 32
          out << "+"
        else
          out << format("%%%02X", b)
        end
        i += 1
      end
      out
    end

    # `String#encoding` is not in the cross-target string kernel; isolate it here
    # so invalid-byte diagnostics report `s.encoding.name` (e.g. `UTF-8`, `US-ASCII`).
    def self.encoding_name(s)
      s.encoding.name.to_s
    end

    # Rack's `unescape`, `URI.decode_www_form_component`: `+` as a space, `%XX`
    # as its byte, the bytes read as UTF-8. Rejects raw invalid byte sequences
    # before decoding (matching URI); valid BINARY strings and percent-encoded
    # invalid UTF-8 bytes (`%ff`) succeed.
    #
    # Spinel-only boundary: 1-arg UTF-8 decode only (Rack's optional second
    # `encoding` argument is not ported here).
    def self.unescape(s)
      raise ArgumentError, "invalid byte sequence in #{encoding_name(s)}" unless s.valid_encoding?
      out = +""
      i = 0
      n = s.bytesize
      while i < n
        b = s.getbyte(i)
        if b == 37
          hi = i + 2 < n ? path_hex_value(s.getbyte(i + 1)) : -1
          lo = i + 2 < n ? path_hex_value(s.getbyte(i + 2)) : -1
          raise ArgumentError, "invalid %-encoding (#{s})" if hi < 0 || lo < 0
          out << (hi * 16 + lo).chr
          i += 3
        elsif b == 43
          out << " "
          i += 1
        else
          out << b.chr
          i += 1
        end
      end
      out.force_encoding("UTF-8")
    end

    # Spinel-only boundary: custom separator `d` outside `nil` / `"&"` / `";"` / `";,"`
    # splits on the literal ASCII characters of `d` rather than compiling `/[#{d}]/n`.
    # Empty, non-ASCII, or regex character-class metacharacters (`-`, `^`, `\`, `[`, `]`, `&&`)
    # fail loudly instead of silently diverging from Rack.
    def self.validate_query_separator(d)
      raise RegexpError, "empty char-class: /[]/" if d.empty?
      i = 0
      n = d.bytesize
      while i < n
        b = d.getbyte(i)
        raise ArgumentError, "unsupported non-ASCII query separator (#{d.inspect})" if b >= 128
        if b == 45 || b == 94 || b == 92 || b == 91 || b == 93 || (b == 38 && i + 1 < n && d.getbyte(i + 1) == 38)
          raise ArgumentError, "unsupported regex metacharacter in query separator (#{d.inspect})"
        end
        i += 1
      end
      d
    end

    def self.sep_contains_byte?(sep, byte)
      i = 0
      n = sep.bytesize
      while i < n
        return true if sep.getbyte(i) == byte
        i += 1
      end
      false
    end

    def self.split_query_pairs(qs, sep, limit)
      parts = []
      start = 0
      i = 0
      n = qs.bytesize
      max_splits = limit - 1
      while i < n && parts.length < max_splits
        if sep_contains_byte?(sep, qs.getbyte(i))
          parts << qs.byteslice(start, i - start).to_s
          start = i + 1
        end
        i += 1
      end
      parts << qs.byteslice(start, n - start).to_s
      parts
    end

    def self.count_query_seps(text, sep)
      count = 0
      i = 0
      n = text.bytesize
      while i < n
        count += 1 if sep_contains_byte?(sep, text.getbyte(i))
        i += 1
      end
      count
    end

    def self.strip_leading_spaces(pair)
      return pair unless pair.bytesize > 0 && pair.getbyte(0) == 32
      i = 0
      n = pair.bytesize
      while i < n && pair.getbyte(i) == 32
        i += 1
      end
      i >= n ? "" : pair.byteslice(i, n - i).to_s
    end

    # Shared pre-pass matching Rack 3.2's error-checking order:
    # 1. bytesize limit (4 MiB) -> QueryLimitError
    # 2. separator validation -> RegexpError / ArgumentError
    # 3. encoding validity on raw `qs` -> InvalidParameterError
    # 4. literal split + leading ASCII space strip
    # 5. parameter count limit (4096) -> QueryLimitError
    def self.prepare_query_pairs(qs, d)
      raise QueryParser::QueryLimitError, "total query size exceeds limit (4194304)" if qs.bytesize > 4194304
      sep = d.nil? ? "&" : validate_query_separator(d)
      raise QueryParser::InvalidParameterError, "invalid byte sequence in #{encoding_name(qs)}" unless qs.valid_encoding?
      pairs = split_query_pairs(qs, sep, 4097)
      i = 0
      while i < pairs.length
        pairs[i] = strip_leading_spaces(pairs[i])
        i += 1
      end
      if pairs.length > 4096
        param_count = pairs.length + count_query_seps(pairs[pairs.length - 1], sep)
        raise QueryParser::QueryLimitError, "total number of query parameters (#{param_count}) exceeds limit (4096)"
      end
      pairs
    end

    # Rack's `parse_query`: pairs split at `d` (default `&`) with leading ASCII
    # spaces stripped from every pair; a key given again collects its values in
    # an Array, and a key without `=` maps to nil (not passed to an `&unescaper` block).
    def self.parse_query(qs, d = nil)
      params = {}
      return params if qs.nil? || qs.empty?
      pairs = prepare_query_pairs(qs, d)
      # Not one Hash of mixed values read back as it fills: each key's values listed first, in the order Rack meets them.
      keys = []
      values = query_lists
      begin
        pairs.each do |raw_pair|
          next if raw_pair.empty?
          parts = raw_pair.split("=", 2)
          key = block_given? ? yield(parts[0]) : unescape(parts[0])
          value = if parts.length > 1
            block_given? ? yield(parts[1]) : unescape(parts[1])
          else
            nil
          end
          list = values[key]
          if list.nil?
            keys << key
            values[key] = [value]
          elsif list.length == 1 && list[0].nil?
            # Rack's `if cur = params[k]`: a key held as nil is set again, not collected.
            list[0] = value
          else
            list << value
          end
        end
      rescue ArgumentError => e
        raise QueryParser::InvalidParameterError, e.message
      end
      keys.each { |key| params[key] = values[key].length == 1 ? values[key][0] : values[key] }
      params
    end

    # Not a bare `{}`: its values are read before any write could say their type.
    def self.query_lists
      {}
    end

    # Rack's `parse_nested_query`: expands bracket-nested parameters into plain
    # Hashes and Arrays using Rack 3.2's `QueryParser#_normalize_params` rules
    # (bytesize limit 4 MiB, params limit 4096, depth limit 32).
    #
    # Spinel-only boundary: returns plain `Hash` rather than Rack's
    # `Rack::QueryParser::Params < Hash` subclass (so `ParameterTypeError`
    # messages report `got Hash` where Rack reports `got Rack::QueryParser::Params`).
    def self.parse_nested_query(qs, d = nil)
      params = nested_params_hash
      return params if qs.nil? || qs.empty?
      pairs = prepare_query_pairs(qs, d)
      begin
        pairs.each do |raw_pair|
          next if raw_pair.empty?
          parts = raw_pair.split("=", 2)
          key = unescape(parts[0])
          value = parts.length > 1 ? unescape(parts[1]) : nil
          normalize_params(params, key, value, 0)
        end
      rescue ArgumentError => e
        raise QueryParser::InvalidParameterError, e.message
      end
      params
    end

    def self.nested_params_hash
      {}
    end

    def self.nested_params_array
      []
    end

    def self.find_byte(s, target, from)
      i = from
      n = s.bytesize
      while i < n
        return i if s.getbyte(i) == target
        i += 1
      end
      -1
    end

    def self.param_type_error(expected, got, key)
      QueryParser::ParameterTypeError.new("expected #{expected} (got #{got.class.name.to_s}) for param `#{key}'")
    end

    def self.has_key_path?(hash, key)
      raise ArgumentError, "invalid byte sequence in #{encoding_name(key)}" unless key.valid_encoding?
      return false if key.include?("[]")
      pos = 0
      len = key.bytesize
      cur = hash
      while pos < len
        while pos < len && (key.getbyte(pos) == 91 || key.getbyte(pos) == 93)
          pos += 1
        end
        break if pos >= len
        start = pos
        while pos < len && key.getbyte(pos) != 91 && key.getbyte(pos) != 93
          pos += 1
        end
        part = key.byteslice(start, pos - start).to_s
        return false unless cur.is_a?(Hash) && cur.key?(part)
        cur = cur[part]
      end
      true
    end

    def self.normalize_params(params, name, v, depth)
      raise QueryParser::ParamsTooDeepError if depth >= 32

      nlen = name.bytesize
      if depth == 0
        # Start of parsing: don't treat `[]` or `[` at index 0 specially.
        start = find_byte(name, 91, 1)
        if start >= 0
          k = name.byteslice(0, start).to_s
          after = name.byteslice(start, nlen - start).to_s
        else
          k = name
          after = ""
        end
      elsif name.start_with?("[]")
        k = "[]"
        after = name.byteslice(2, nlen - 2).to_s
      elsif name.start_with?("[")
        start = find_byte(name, 93, 1)
        if start >= 0
          k = name.byteslice(1, start - 1).to_s
          after = name.byteslice(start + 1, nlen - start - 1).to_s
        else
          k = name
          after = ""
        end
      else
        k = name
        after = ""
      end

      return params if k.empty?

      if after == ""
        if k == "[]" && depth != 0
          return [v]
        else
          params[k] = v
        end
      elsif after == "["
        params[name] = v
      elsif after == "[]"
        cur = params[k]
        if cur.nil?
          cur = nested_params_array
          params[k] = cur
        end
        raise param_type_error("Array", cur, k) unless cur.is_a?(Array)
        cur << v
      elsif after.start_with?("[]")
        # Recognize `x[][y]` (hash inside array) parameters.
        alen = after.bytesize
        child_key = after.byteslice(2, alen - 2).to_s
        if alen >= 5 && after.getbyte(2) == 91 && after.getbyte(alen - 1) == 93
          candidate = after.byteslice(3, alen - 4).to_s
          if find_byte(candidate, 91, 0) < 0 && find_byte(candidate, 93, 0) < 0
            child_key = candidate
          end
        end
        cur = params[k]
        if cur.nil?
          cur = nested_params_array
          params[k] = cur
        end
        raise param_type_error("Array", cur, k) unless cur.is_a?(Array)
        last_elem = cur.empty? ? nil : cur[cur.length - 1]
        if last_elem.is_a?(Hash) && !has_key_path?(last_elem, child_key)
          normalize_params(last_elem, child_key, v, depth + 1)
        else
          cur << normalize_params(nested_params_hash, child_key, v, depth + 1)
        end
      else
        cur = params[k]
        if cur.nil?
          cur = nested_params_hash
          params[k] = cur
        end
        raise param_type_error("Hash", cur, k) unless cur.is_a?(Hash)
        params[k] = normalize_params(cur, after, v, depth + 1)
      end

      params
    end

    # Rack's `build_query`: each pair escaped, an Array value as one pair per element, a nil value as the key alone.
    def self.build_query(params)
      params.map { |k, v| query_pair(k, v) }.join("&")
    end

    def self.query_pair(k, v)
      return v.map { |x| query_pair(k, x) }.join("&") if v.class == Array
      v.nil? ? escape(k) : "#{escape(k)}=#{escape(v)}"
    end

    # Rack's `secure_compare`: equal Strings by every byte, in time that does not depend on where they differ.
    def self.secure_compare(a, b)
      return false unless a.bytesize == b.bytesize
      diff = 0
      i = 0
      n = a.bytesize
      while i < n
        diff |= a.getbyte(i) ^ b.getbyte(i)
        i += 1
      end
      diff == 0
    end

    # The value of one hex digit's byte, or -1 for any other byte.
    def self.path_hex_value(b)
      return b - 48 if b >= 48 && b <= 57
      return b - 55 if b >= 65 && b <= 70
      return b - 87 if b >= 97 && b <= 102
      -1
    end
  end
end
