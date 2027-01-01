# frozen_string_literal: true

# ActionDispatch::ContentSecurityPolicy — the header Rails' middleware
# writes after the controller returns.
#
# Supports the full Rails 8.1 directive API, dynamic controller-evaluated
# sources, and header-injection validation (`InvalidDirectiveError`).
# Directives are stored in parallel arrays preserving exact insertion order
# (updating in place on overwrite, appending at the end after deletion).
module ActionDispatch
  class ContentSecurityPolicy
    class InvalidDirectiveError < StandardError
    end

    def initialize
      @names = []
      @values = []
      @is_bool = []
      @is_raw = []
      @raw_values = []
    end

    # Returns self so `policy.directives["script-src"]` and `[]=` operate on
    # the stored directive table directly.
    def directives
      self
    end

    # Returns the mapped or stringified source list (`Array[String]?`) for a
    # directive, or `nil` when absent.
    #
    # Known gaps (to keep `[]` strictly typed as `Array[String]?` for callers
    # performing array operations on sources):
    # - Boolean directives (`upgrade_insecure_requests`,
    #   `block_all_mixed_content`, argless `sandbox`) return `[]` rather than
    #   Rails' `true`.
    # - Raw directives passed Symbols (e.g. `require_sri_for :script`,
    #   `sandbox :allow_scripts`) return stringified elements (`["script"]`)
    #   rather than Rails' raw Symbols (`[:script]`).
    def [](name)
      i = find_name(name.to_s)
      return nil if i < 0
      @values[i]
    end

    def []=(name, value)
      key = name.to_s
      i = find_name(key)
      if i < 0
        @names << key
        @values << value
        @is_bool << false
        @is_raw << false
        @raw_values << []
      else
        @values[i] = value
        @is_bool[i] = false
        @is_raw[i] = false
        @raw_values[i] = []
      end
      nil
    end

    # Synthesized boot code calls this with the sources already quoted
    # (`"'self'"`, `"'none'"`). One directive, replaced wholesale, which
    # is what `policy.script_src :self` does.
    def set_directive(name, sources)
      self.[]=(name, sources)
      nil
    end

    def set_bool_directive(name)
      i = find_name(name)
      if i < 0
        @names << name
        @values << []
        @is_bool << true
        @is_raw << false
        @raw_values << []
      else
        @values[i] = []
        @is_bool[i] = true
        @is_raw[i] = false
        @raw_values[i] = []
      end
      true
    end

    def set_raw_directive(name, raw)
      str_vals = []
      all_strings = true
      j = 0
      m = raw.length
      while j < m
        item = raw[j]
        if item.is_a?(String)
          str_vals << item.to_s
        elsif item.is_a?(Symbol)
          all_strings = false
          str_vals << item.to_s
        else
          all_strings = false
          str_vals << ""
        end
        j += 1
      end
      i = find_name(name)
      if i < 0
        @names << name
        @values << str_vals
        @is_bool << false
        @is_raw << !all_strings
        @raw_values << (all_strings ? [] : raw)
      else
        @values[i] = str_vals
        @is_bool[i] = false
        @is_raw[i] = !all_strings
        @raw_values[i] = all_strings ? [] : raw
      end
      all_strings ? str_vals : raw
    end

    def remove_slot(i)
      @names.delete_at(i)
      @values.delete_at(i)
      @is_bool.delete_at(i)
      @is_raw.delete_at(i)
      @raw_values.delete_at(i)
      nil
    end

    def delete_mapped_directive(name)
      i = find_name(name)
      return nil if i < 0
      val = @values[i]
      remove_slot(i)
      val
    end

    def delete_bool_directive(name)
      i = find_name(name)
      return nil if i < 0
      was_bool = @is_bool[i]
      remove_slot(i)
      was_bool ? true : nil
    end

    def delete_raw_directive(name)
      i = find_name(name)
      return nil if i < 0
      was_raw = @is_raw[i]
      raw = @raw_values[i]
      val = @values[i]
      remove_slot(i)
      return raw if was_raw && raw_synced?(raw, val)
      val
    end

    def delete_directive(name)
      i = find_name(name)
      return nil if i < 0
      was_bool = @is_bool[i]
      was_raw = @is_raw[i]
      raw = @raw_values[i]
      val = @values[i]
      remove_slot(i)
      return true if was_bool
      return raw if was_raw && raw_synced?(raw, val)
      val
    end

    def mapping_for(sym)
      case sym
      when :self then "'self'"
      when :unsafe_eval then "'unsafe-eval'"
      when :wasm_unsafe_eval then "'wasm-unsafe-eval'"
      when :unsafe_hashes then "'unsafe-hashes'"
      when :unsafe_inline then "'unsafe-inline'"
      when :none then "'none'"
      when :http then "http:"
      when :https then "https:"
      when :data then "data:"
      when :mediastream then "mediastream:"
      when :allow_duplicates then "'allow-duplicates'"
      when :blob then "blob:"
      when :filesystem then "filesystem:"
      when :report_sample then "'report-sample'"
      when :script then "'script'"
      when :strict_dynamic then "'strict-dynamic'"
      when :ws then "ws:"
      when :wss then "wss:"
      else nil
      end
    end

    def apply_mapping_value(source)
      if source.is_a?(Symbol)
        mapped = mapping_for(source)
        raise ArgumentError, "Unknown content security policy source mapping: " + source.inspect if mapped.nil?
        mapped
      elsif source.is_a?(String)
        if source.start_with?("sha256-") || source.start_with?("sha384-") || source.start_with?("sha512-")
          "'" + source + "'"
        else
          source.to_s
        end
      else
        raise ArgumentError, "Invalid content security policy source: " + source.inspect
      end
    end

    def apply_directive(directive, sources)
      if !sources.empty? && sources[0]
        mapped = []
        i = 0
        n = sources.length
        while i < n
          mapped << apply_mapping_value(sources[i])
          i += 1
        end
        self.[]=(directive, mapped)
        mapped
      else
        delete_mapped_directive(directive)
      end
    end

    def base_uri(*sources)
      apply_directive("base-uri", sources)
    end

    def child_src(*sources)
      apply_directive("child-src", sources)
    end

    def connect_src(*sources)
      apply_directive("connect-src", sources)
    end

    def default_src(*sources)
      apply_directive("default-src", sources)
    end

    def font_src(*sources)
      apply_directive("font-src", sources)
    end

    def form_action(*sources)
      apply_directive("form-action", sources)
    end

    def frame_ancestors(*sources)
      apply_directive("frame-ancestors", sources)
    end

    def frame_src(*sources)
      apply_directive("frame-src", sources)
    end

    def img_src(*sources)
      apply_directive("img-src", sources)
    end

    def manifest_src(*sources)
      apply_directive("manifest-src", sources)
    end

    def media_src(*sources)
      apply_directive("media-src", sources)
    end

    def object_src(*sources)
      apply_directive("object-src", sources)
    end

    def prefetch_src(*sources)
      apply_directive("prefetch-src", sources)
    end

    def require_trusted_types_for(*sources)
      apply_directive("require-trusted-types-for", sources)
    end

    def script_src(*sources)
      apply_directive("script-src", sources)
    end

    def script_src_attr(*sources)
      apply_directive("script-src-attr", sources)
    end

    def script_src_elem(*sources)
      apply_directive("script-src-elem", sources)
    end

    def style_src(*sources)
      apply_directive("style-src", sources)
    end

    def style_src_attr(*sources)
      apply_directive("style-src-attr", sources)
    end

    def style_src_elem(*sources)
      apply_directive("style-src-elem", sources)
    end

    def trusted_types(*sources)
      apply_directive("trusted-types", sources)
    end

    def worker_src(*sources)
      apply_directive("worker-src", sources)
    end

    def block_all_mixed_content(enabled = true)
      if enabled
        set_bool_directive("block-all-mixed-content")
      else
        delete_bool_directive("block-all-mixed-content")
      end
    end

    def upgrade_insecure_requests(enabled = true)
      if enabled
        set_bool_directive("upgrade-insecure-requests")
      else
        delete_bool_directive("upgrade-insecure-requests")
      end
    end

    def sandbox(*values)
      if values.empty?
        set_bool_directive("sandbox")
      elsif values[0]
        set_raw_directive("sandbox", values)
      else
        delete_directive("sandbox")
      end
    end

    def plugin_types(*types)
      if !types.empty? && types[0]
        set_raw_directive("plugin-types", types)
      else
        delete_raw_directive("plugin-types")
      end
    end

    def require_sri_for(*types)
      if !types.empty? && types[0]
        set_raw_directive("require-sri-for", types)
      else
        delete_raw_directive("require-sri-for")
      end
    end

    def report_uri(uri)
      set_raw_directive("report-uri", [uri])
    end

    def build(context = nil, nonce = nil, nonce_directives = nil)
      build_in(context, nonce, nonce_directives.nil? ? ["script-src", "style-src"] : nonce_directives)
    end

    # A source a controller's `content_security_policy` block gave as a lambda: Rails runs it in the controller as it
    # builds the header, so it is held as this marker and asked of the controller then. No source token holds `{`.
    DYNAMIC_PREFIX = "{csp-source:"

    def self.dynamic_source(index)
      DYNAMIC_PREFIX + index.to_s + "}"
    end

    def dynamic_source_index(source)
      source[DYNAMIC_PREFIX.length, source.length - DYNAMIC_PREFIX.length - 1].to_i
    end

    def validate_source(directive, source)
      if source.include?(";") || source.match?(/[[:space:]]/)
        raise InvalidDirectiveError,
          "Invalid Content Security Policy " + directive + ": \"" + source + "\". Directive values must not contain whitespace or semicolons. Please use multiple arguments or other directive methods instead."
      end
      nil
    end

    def validate_sources(directive, list)
      i = 0
      n = list.length
      while i < n
        validate_source(directive, list[i])
        i += 1
      end
      list
    end

    # The header, each dynamic source answered by `controller` (none without one), and `'nonce-…'` after the sources
    # of each of `nonce_directives` when the request has a nonce, as Rails' `build_directives` writes them.
    def build_in(controller, nonce, nonce_directives)
      n = @names.length
      return "" if n == 0
      i = 0
      out = +""
      while i < n
        out = out + "; " if i > 0
        name = @names[i].to_s
        if @is_bool[i]
          out = out + name
        else
          vals = @values[i]
          resolved = if @is_raw[i] && raw_synced?(@raw_values[i], vals)
            resolve_raw_sources(@raw_values[i], controller)
          else
            resolve_sources(vals, controller)
          end
          validate_sources(name, resolved)
          out = out + name + " " + join_sources(resolved)
          out = out + " 'nonce-" + nonce + "'" if !nonce.nil? && nonce_directives.include?(name)
        end
        i += 1
      end
      out
    end

    def resolve_dynamic_source(index, controller)
      out = []
      resolved = controller.content_security_policy_source(index)
      return out if resolved.nil?
      if resolved.is_a?(Array)
        j = 0
        m = resolved.length
        while j < m
          out << apply_mapping_value(resolved[j])
          j += 1
        end
      else
        out << apply_mapping_value(resolved)
      end
      out
    end

    def resolve_sources(list, controller)
      return [] if list.nil?
      out = []
      i = 0
      n = list.length
      while i < n
        item = list[i]
        source = item.to_s
        if source.start_with?(DYNAMIC_PREFIX) && !controller.nil?
          added = resolve_dynamic_source(dynamic_source_index(source), controller)
          k = 0
          al = added.length
          while k < al
            elem = added[k]
            out << elem unless elem.nil?
            k += 1
          end
        else
          out << source
        end
        i += 1
      end
      out
    end

    def resolve_raw_sources(list, controller)
      out = []
      i = 0
      n = list.length
      while i < n
        item = list[i]
        if item.is_a?(String)
          if item.start_with?(DYNAMIC_PREFIX) && !controller.nil?
            added = resolve_dynamic_source(dynamic_source_index(item), controller)
            k = 0
            al = added.length
            while k < al
              elem = added[k]
              out << elem unless elem.nil?
              k += 1
            end
          else
            out << item.to_s
          end
        elsif item.is_a?(Symbol)
          out << item.to_s
        else
          raise RuntimeError, "Unexpected content security policy source: " + item.inspect
        end
        i += 1
      end
      out
    end

    def raw_synced?(raw, vals)
      return false if vals.nil? || raw.length != vals.length
      j = 0
      m = raw.length
      while j < m
        item = raw[j]
        expected = if item.is_a?(String)
          item.to_s
        elsif item.is_a?(Symbol)
          item.to_s
        else
          ""
        end
        return false unless vals[j] == expected
        j += 1
      end
      true
    end

    def copy_raw_values(list)
      out = []
      i = 0
      n = list.length
      while i < n
        item = list[i]
        out << (item.is_a?(String) ? item.dup : item)
        i += 1
      end
      out
    end

    def dup
      copy = ContentSecurityPolicy.new
      i = 0
      n = @names.length
      while i < n
        name = @names[i].to_s
        if @is_bool[i]
          copy.set_bool_directive(name)
        else
          vals = @values[i]
          if @is_raw[i] && raw_synced?(@raw_values[i], vals)
            copy.set_raw_directive(name, copy_raw_values(@raw_values[i]))
          else
            copy.set_directive(name, copy_sources(vals))
          end
        end
        i += 1
      end
      copy
    end

    def clone
      dup
    end

    # Rails' middleware: not on a 304 (a cached page's nonces would not match), nor over a header already set.
    def self.write_header(controller)
      req = controller.request
      return nil if req.nil?
      return nil if controller.status == 304 || !controller.headers["Content-Security-Policy"].nil?
      policy = req.content_security_policy
      return nil if policy.nil?
      built = policy.build_in(controller, req.content_security_policy_nonce, Rails.application.content_security_policy_nonce_directives)
      controller.headers["Content-Security-Policy"] = built
      nil
    end

    def find_name(name)
      i = 0
      n = @names.length
      while i < n
        return i if @names[i] == name
        i += 1
      end
      -1
    end

    def copy_sources(list)
      return [] if list.nil?
      out = []
      i = 0
      n = list.length
      while i < n
        item = list[i]
        out << (item.is_a?(String) ? item.to_s.dup : item.to_s) unless item.nil?
        i += 1
      end
      out
    end

    def join_sources(list)
      return "" if list.nil?
      n = list.length
      return "" if n == 0
      i = 0
      out = +""
      while i < n
        out = out + " " if i > 0
        item = list[i]
        out = out + item.to_s unless item.nil?
        i += 1
      end
      out
    end
  end
end
