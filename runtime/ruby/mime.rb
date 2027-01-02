# frozen_string_literal: true
# `Mime::Type` — the slice of actionpack's MIME registry the corpus
# reaches, ported rather than derived.
#
# The three tables below are GENERATED from actionpack 8.1.3's own
# `action_dispatch/http/mime_types.rb`, by running that file against a
# recording `Mime::Type.register`. Deriving the mapping by hand gets it
# subtly wrong: `register "text/vtt", :vtt, %w(vtt)` passes "vtt" in the
# MIME-synonym position, not the extension one, so `lookup("vtt")`
# really does answer the vtt type upstream — a quirk a from-scratch
# table would have "fixed" into a divergence. Re-port, don't edit, when
# the pinned version moves.
# The Turbo Rails `:turbo_stream` registration is included as well,
# since the controller runtime already negotiates that format.
#
# `lookup`, `lookup_by_extension`, `parse`, `Mime.[]`, and `Mime::ALL`
# (`Mime::AllType`) are implemented (trailing-star expansion is pinned to
# actionpack 8.1.3.1 + turbo-rails 2.0.23); a call beyond them stays an
# honest gap rather than a method that types and then raises. Absent on
# purpose: `register` (the table is frozen at port time, so an app cannot
# add to it), `SET`/`symbols`, and the `===`/`=~` comparison surface.
module Mime
  class Type
    class InvalidMimeType < StandardError; end

    CANONICAL = {
          "text/html" => "text/html",
          "application/xhtml+xml" => "text/html",
          "text/plain" => "text/plain",
          "text/javascript" => "text/javascript",
          "application/javascript" => "text/javascript",
          "application/x-javascript" => "text/javascript",
          "text/css" => "text/css",
          "text/calendar" => "text/calendar",
          "text/csv" => "text/csv",
          "text/vcard" => "text/vcard",
          "text/vtt" => "text/vtt",
          "vtt" => "text/vtt",
          "text/markdown" => "text/markdown",
          "text/vnd.turbo-stream.html" => "text/vnd.turbo-stream.html",
          "image/png" => "image/png",
          "image/jpeg" => "image/jpeg",
          "image/gif" => "image/gif",
          "image/bmp" => "image/bmp",
          "image/tiff" => "image/tiff",
          "image/svg+xml" => "image/svg+xml",
          "image/webp" => "image/webp",
          "video/mpeg" => "video/mpeg",
          "audio/mpeg" => "audio/mpeg",
          "audio/ogg" => "audio/ogg",
          "audio/aac" => "audio/aac",
          "audio/mp4" => "audio/aac",
          "video/webm" => "video/webm",
          "video/mp4" => "video/mp4",
          "font/otf" => "font/otf",
          "font/ttf" => "font/ttf",
          "font/woff" => "font/woff",
          "font/woff2" => "font/woff2",
          "application/xml" => "application/xml",
          "text/xml" => "application/xml",
          "application/x-xml" => "application/xml",
          "application/rss+xml" => "application/rss+xml",
          "application/atom+xml" => "application/atom+xml",
          "application/x-yaml" => "application/x-yaml",
          "text/yaml" => "application/x-yaml",
          "multipart/form-data" => "multipart/form-data",
          "application/x-www-form-urlencoded" => "application/x-www-form-urlencoded",
          "application/json" => "application/json",
          "text/x-json" => "application/json",
          "application/jsonrequest" => "application/json",
          "application/problem+json" => "application/json",
          "application/pdf" => "application/pdf",
          "application/zip" => "application/zip",
          "application/gzip" => "application/gzip",
          "application/x-gzip" => "application/gzip",
    }.freeze

    SYMBOLS = {
          "text/html" => :html,
          "text/plain" => :text,
          "text/javascript" => :js,
          "text/css" => :css,
          "text/calendar" => :ics,
          "text/csv" => :csv,
          "text/vcard" => :vcf,
          "text/vtt" => :vtt,
          "text/markdown" => :md,
          "text/vnd.turbo-stream.html" => :turbo_stream,
          "image/png" => :png,
          "image/jpeg" => :jpeg,
          "image/gif" => :gif,
          "image/bmp" => :bmp,
          "image/tiff" => :tiff,
          "image/svg+xml" => :svg,
          "image/webp" => :webp,
          "video/mpeg" => :mpeg,
          "audio/mpeg" => :mp3,
          "audio/ogg" => :ogg,
          "audio/aac" => :m4a,
          "video/webm" => :webm,
          "video/mp4" => :mp4,
          "font/otf" => :otf,
          "font/ttf" => :ttf,
          "font/woff" => :woff,
          "font/woff2" => :woff2,
          "application/xml" => :xml,
          "application/rss+xml" => :rss,
          "application/atom+xml" => :atom,
          "application/x-yaml" => :yaml,
          "multipart/form-data" => :multipart_form,
          "application/x-www-form-urlencoded" => :url_encoded_form,
          "application/json" => :json,
          "application/pdf" => :pdf,
          "application/zip" => :zip,
          "application/gzip" => :gzip,
    }.freeze

    EXTENSIONS = {
          "html" => "text/html",
          "xhtml" => "text/html",
          "text" => "text/plain",
          "txt" => "text/plain",
          "js" => "text/javascript",
          "css" => "text/css",
          "ics" => "text/calendar",
          "csv" => "text/csv",
          "vcf" => "text/vcard",
          "vtt" => "text/vtt",
          "md" => "text/markdown",
          "markdown" => "text/markdown",
          "turbo_stream" => "text/vnd.turbo-stream.html",
          "png" => "image/png",
          "jpeg" => "image/jpeg",
          "jpg" => "image/jpeg",
          "jpe" => "image/jpeg",
          "pjpeg" => "image/jpeg",
          "gif" => "image/gif",
          "bmp" => "image/bmp",
          "tiff" => "image/tiff",
          "tif" => "image/tiff",
          "svg" => "image/svg+xml",
          "webp" => "image/webp",
          "mpeg" => "video/mpeg",
          "mpg" => "video/mpeg",
          "mpe" => "video/mpeg",
          "mp3" => "audio/mpeg",
          "mp1" => "audio/mpeg",
          "mp2" => "audio/mpeg",
          "ogg" => "audio/ogg",
          "oga" => "audio/ogg",
          "spx" => "audio/ogg",
          "opus" => "audio/ogg",
          "m4a" => "audio/aac",
          "mpg4" => "audio/aac",
          "aac" => "audio/aac",
          "webm" => "video/webm",
          "mp4" => "video/mp4",
          "m4v" => "video/mp4",
          "otf" => "font/otf",
          "ttf" => "font/ttf",
          "woff" => "font/woff",
          "woff2" => "font/woff2",
          "xml" => "application/xml",
          "rss" => "application/rss+xml",
          "atom" => "application/atom+xml",
          "yaml" => "application/x-yaml",
          "yml" => "application/x-yaml",
          "multipart_form" => "multipart/form-data",
          "url_encoded_form" => "application/x-www-form-urlencoded",
          "json" => "application/json",
          "pdf" => "application/pdf",
          "zip" => "application/zip",
          "gzip" => "application/gzip",
          "gz" => "application/gzip",
    }.freeze

    attr_reader :symbol

    def initialize(string, symbol = nil)
      @string = string
      @symbol = symbol
    end

    def to_s
      @string
    end

    def to_str
      @string
    end

    def to_sym
      @symbol
    end

    # Rails' `ref`: the symbol, or the string of a type registered without one.
    def ref
      @symbol.nil? ? @string : @symbol
    end

    # Rails compares the string or the symbol, so `request.format == :json`
    # and `== "application/json"` both hold (synonyms are not registered here).
    def ==(other)
      return !@symbol.nil? && @symbol == other if other.is_a?(Symbol)
      return @string == other || (!@symbol.nil? && @symbol.to_s == other) if other.is_a?(String)
      other.is_a?(Mime::Type) && to_s == other.to_s
    end

    # Explicit on `Mime::Type` in Rails (overridden to `true` on `Mime::AllType`).
    def all?
      false
    end

    # Rails answers `html?`, `json?`, … through `method_missing` for each registered symbol; spelled out
    # here, which the runtime's typing requires.
    def atom?
      @symbol == :atom
    end

    def bmp?
      @symbol == :bmp
    end

    def css?
      @symbol == :css
    end

    def csv?
      @symbol == :csv
    end

    def gif?
      @symbol == :gif
    end

    def gzip?
      @symbol == :gzip
    end

    # Rails' one exception: any HTML type, Turbo Stream's `text/vnd.turbo-stream.html` among them.
    def html?
      @symbol == :html || @string.include?("html")
    end

    def ics?
      @symbol == :ics
    end

    def jpeg?
      @symbol == :jpeg
    end

    def js?
      @symbol == :js
    end

    def json?
      @symbol == :json
    end

    def m4a?
      @symbol == :m4a
    end

    def md?
      @symbol == :md
    end

    def mp3?
      @symbol == :mp3
    end

    def mp4?
      @symbol == :mp4
    end

    def mpeg?
      @symbol == :mpeg
    end

    def multipart_form?
      @symbol == :multipart_form
    end

    def ogg?
      @symbol == :ogg
    end

    def otf?
      @symbol == :otf
    end

    def pdf?
      @symbol == :pdf
    end

    def png?
      @symbol == :png
    end

    def rss?
      @symbol == :rss
    end

    def svg?
      @symbol == :svg
    end

    def text?
      @symbol == :text
    end

    def tiff?
      @symbol == :tiff
    end

    def ttf?
      @symbol == :ttf
    end

    def turbo_stream?
      @symbol == :turbo_stream
    end

    def url_encoded_form?
      @symbol == :url_encoded_form
    end

    def vcf?
      @symbol == :vcf
    end

    def vtt?
      @symbol == :vtt
    end

    def webm?
      @symbol == :webm
    end

    def webp?
      @symbol == :webp
    end

    def woff?
      @symbol == :woff
    end

    def woff2?
      @symbol == :woff2
    end

    def xml?
      @symbol == :xml
    end

    def yaml?
      @symbol == :yaml
    end

    def zip?
      @symbol == :zip
    end

    def eql?(other)
      self == other
    end

    def hash
      @string.hash
    end

    def inspect
      "#<Mime::Type:#{@string}>"
    end

    # Upstream's contract, which callers lean on: this NEVER answers nil.
    # An unregistered-but-well-formed string comes back as a Type whose
    # `symbol` is nil, which is why `if type = Mime::Type.lookup(ct)` is
    # a safe guard in app code and why the signature is non-nilable here.
    def self.lookup(string)
      canonical = CANONICAL[string]
      if canonical.nil?
        # Fall back to the media type without its parameters, so
        # "text/html; charset=utf-8" finds "text/html".
        head = string.split(";", 2)[0]
        base = head.nil? ? "" : head.rstrip
        canonical = CANONICAL[base]
        return new(canonical, SYMBOLS[canonical]) unless canonical.nil?
        raise InvalidMimeType, "#{string.inspect} is not a valid MIME type" unless valid?(base)
        return new(base, nil)
      end
      new(canonical, SYMBOLS[canonical])
    end

    # The registered symbol of a media type or its alias (`text/x-json` is `:json`).
    def self.symbol_for(media_type)
      canonical = CANONICAL[media_type]
      canonical.nil? ? nil : SYMBOLS[canonical]
    end

    def self.lookup_by_extension(extension)
      canonical = EXTENSIONS[extension.to_s]
      canonical.nil? ? nil : new(canonical, SYMBOLS[canonical])
    end

    # The mime types `Mime::Type.parse("<prefix>/*")` answers under
    # actionpack 8.1.3.1 + turbo-rails 2.0.23, in registration order (a type
    # matches when its string or a synonym contains the prefix: `text/xml`
    # and `text/x-json` put xml and json under `text`; turbo_stream registers
    # last). Shared by `Mime::Type.parse` and `ActionDispatch::MimeNegotiation`.
    def self.trailing_star_strings(item)
      out = []
      if item.start_with?("text/*")
        out << "text/html"
        out << "text/plain"
        out << "text/javascript"
        out << "text/css"
        out << "text/calendar"
        out << "text/csv"
        out << "text/vcard"
        out << "text/vtt"
        out << "text/markdown"
        out << "application/xml"
        out << "application/x-yaml"
        out << "application/json"
        out << "text/vnd.turbo-stream.html"
      elsif item.start_with?("application/*")
        out << "text/html"
        out << "text/javascript"
        out << "application/xml"
        out << "application/rss+xml"
        out << "application/atom+xml"
        out << "application/x-yaml"
        out << "application/x-www-form-urlencoded"
        out << "application/json"
        out << "application/pdf"
        out << "application/zip"
        out << "application/gzip"
      end
      out
    end

    # Spinel-safe q scaling matching Rails' `(q.to_f * 100).to_i`: rejects
    # non-finite values and magnitudes beyond ±9.0e18 (safely within signed
    # 64-bit integer range) so Spinel never triggers C float-to-int UB.
    # CRuby/JRuby reopens this in `runtime/action_dispatch_request.rb` to
    # `(q_str.to_f * 100.0).to_i` for exact Bignum / `FloatDomainError` parity.
    def self.scale_q(q_str)
      scaled = q_str.to_f * 100.0
      return scaled.to_i if scaled >= -9.0e18 && scaled <= 9.0e18
      raise RangeError, "q value out of 64-bit integer range"
    end

    # O(bytesize) scanner matching Rails' `ACCEPT_HEADER_REGEXP =
    # /[^,\s"](?:[^,"]|"[^"]*")*/`. Byte-indexed so non-ASCII UTF-8 headers
    # stay linear instead of O(n^2) under CRuby character indexing.
    def self.scan_accept_items(accept_header)
      items = []
      n = accept_header.bytesize
      pos = 0
      while pos < n
        while pos < n
          b = accept_header.getbyte(pos)
          break unless b == 44 || b == 34 || b == 32 || b == 9 || b == 10 || b == 13 || b == 11 || b == 12
          pos += 1
        end
        break if pos >= n
        start = pos
        while pos < n
          b = accept_header.getbyte(pos)
          break if b == 44
          if b == 34
            close = pos + 1
            while close < n && accept_header.getbyte(close) != 34
              close += 1
            end
            break if close >= n
            pos = close + 1
          else
            pos += 1
          end
        end
        items << accept_header.byteslice(start, pos - start).to_s if pos > start
      end
      items
    end

    # Rails 8.1.3/8.1.4 `Mime::Type.parse(accept_header)`: parses an HTTP
    # Accept header into deduplicated `Mime::Type`s in preference order
    # (highest truncated integer q first, header order on ties, with Rails'
    # `text/xml` / `application/xml` / `+xml` fixups and trailing-star
    # expansion).
    def self.parse(accept_header)
      unless accept_header.include?(",")
        q_idx = accept_header.index(/;\s*q="?/)
        header = if q_idx.nil?
          accept_header.strip
        else
          accept_header[0, q_idx].to_s.strip
        end
        return [] if header.empty?
        star = trailing_star_strings(header)
        unless star.empty?
          expanded_out = []
          si = 0
          while si < star.length
            expanded_out << lookup(star[si].to_s)
            si += 1
          end
          return expanded_out
        end
        return [lookup(header)]
      end

      raw_items = scan_accept_items(accept_header)
      names = []
      qs = []
      indices = []
      order = 0
      ri = 0
      while ri < raw_items.length
        parts = raw_items[ri].to_s.split(/;\s*q="?/)
        raw_params = parts[0]
        if raw_params.nil?
          ri += 1
          next
        end
        params = raw_params.strip
        if params.empty?
          ri += 1
          next
        end
        q_str = parts[1]
        expanded = trailing_star_strings(params)
        if expanded.empty?
          expanded = [params]
        end
        ei = 0
        while ei < expanded.length
          m = expanded[ei].to_s
          q = if q_str.nil?
            m == "*/*" ? 0 : 100
          else
            scale_q(q_str.to_s)
          end
          names << m
          qs << q
          indices << order
          order += 1
          ei += 1
        end
        ri += 1
      end

      ranked = indices.sort_by { |i| [-qs[i], i] }
      names = ranked.map { |i| names[i] }
      qs = ranked.map { |i| qs[i] }

      # Rails' `AcceptList.sort!` XML fixups: merge or rename `text/xml`
      # into `application/xml`, then swap equal-or-higher-q `+xml` types
      # ahead of `application/xml` (only when `application/xml` was present).
      text_xml_idx = -1
      app_xml_idx = -1
      xi = 0
      while xi < names.length
        nm = names[xi].to_s
        text_xml_idx = xi if text_xml_idx < 0 && nm == "text/xml"
        app_xml_idx = xi if app_xml_idx < 0 && nm == "application/xml"
        xi += 1
      end

      if text_xml_idx >= 0 && app_xml_idx >= 0
        tx_q = qs[text_xml_idx].to_i
        ax_q = qs[app_xml_idx].to_i
        qs[app_xml_idx] = tx_q if tx_q > ax_q
        if app_xml_idx > text_xml_idx
          tmp_name = names[app_xml_idx].to_s
          names[app_xml_idx] = names[text_xml_idx].to_s
          names[text_xml_idx] = tmp_name
          tmp_q = qs[app_xml_idx].to_i
          qs[app_xml_idx] = qs[text_xml_idx].to_i
          qs[text_xml_idx] = tmp_q
          swap_idx = app_xml_idx
          app_xml_idx = text_xml_idx
          text_xml_idx = swap_idx
        end
        names.delete_at(text_xml_idx)
        qs.delete_at(text_xml_idx)
      elsif text_xml_idx >= 0
        names[text_xml_idx] = "application/xml"
      end

      if app_xml_idx >= 0
        app_q = qs[app_xml_idx].to_i
        idx = app_xml_idx
        while idx < names.length
          cur_q = qs[idx].to_i
          break if cur_q < app_q
          cur_name = names[idx].to_s
          if cur_name.end_with?("+xml")
            names[idx] = names[app_xml_idx].to_s
            names[app_xml_idx] = cur_name
            qs[idx] = qs[app_xml_idx].to_i
            qs[app_xml_idx] = cur_q
            app_xml_idx = idx
          end
          idx += 1
        end
      end

      out = []
      seen = {}
      oi = 0
      while oi < names.length
        mt = lookup(names[oi].to_s)
        key = mt.to_s
        unless seen.key?(key)
          seen[key] = true
          out << mt
        end
        oi += 1
      end
      out
    end

    # Structural, not RFC-exact. Upstream validates with a single
    # possessive-quantifier regexp (`MIME_REGEXP`) that does not port to
    # the strict targets; this accepts `type/subtype` with non-empty,
    # separator-free halves and rejects the rest. The divergence is
    # narrower than it looks — every registered type takes the table
    # path above and never reaches here — but a pathological subtype
    # upstream would reject can pass here.
    def self.valid?(string)
      return false if string.nil? || string == ""
      return true if string == "*/*"
      parts = string.split("/")
      return false unless parts.length == 2
      left = parts[0]
      right = parts[1]
      return false if left.nil? || left == "" || right.nil? || right == ""
      return false if left.include?(" ") || right.include?(" ")
      true
    end
  end

  class AllType < Type
    def initialize
      @string = "*/*"
      @symbol = nil
    end

    def all?
      true
    end

    def html?
      true
    end
  end

  ALL = AllType.new

  # Returns an equal `Mime::Type` rather than the caller's object on Spinel
  # (and on CRuby for unregistered types) so Spinel keeps the return type
  # concrete (`Mime::Type?`) instead of widening it via `return type`.
  # Known gap: a hand-built invalid `Mime::Type.new("garbage")` raises
  # `InvalidMimeType` via `lookup`.
  def self.[](type)
    if type.is_a?(Mime::Type)
      return ALL if type.is_a?(Mime::AllType)
      return Mime::Type.lookup(type.to_s)
    end
    return nil if type.nil?
    Mime::Type.lookup_by_extension(type)
  end
end
