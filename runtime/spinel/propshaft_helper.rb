# frozen_string_literal: true

# Propshaft 1.3's `Helper`, only for an app that asks an asset's integrity or lists its stylesheets. `ASSET_INTEGRITY`, each asset's
# hash by its logical path and `""` for none, and the lists are written below it: the emitted app has no load path to read.
module ActionView
  module ViewHelpers
    def self.asset_integrity(source, options = EMPTY_HTML_OPTS)
      type = options.fetch(:type, "").to_s
      ext = type == "stylesheet" ? ".css" : (type == "javascript" ? ".js" : "")
      ext = options[:extname] ? options[:extname].to_s : "" if options.key?(:extname)
      path = source.to_s
      path = "#{path}#{ext}" unless ext.empty? || asset_extname?(path, ext)
      hash = ASSET_INTEGRITY.fetch(path, "")
      hash.empty? ? nil : hash
    end

    def self.compute_asset_path(path, _options = EMPTY_HTML_OPTS)
      raise "The asset '#{path}' was not found in the load path." unless ASSET_INTEGRITY.key?(path.to_s)
      digested_asset_path(path.to_s)
    end

    def self.all_stylesheets_paths
      ALL_STYLESHEETS.dup
    end

    def self.app_stylesheets_paths
      APP_STYLESHEETS.dup
    end

    # A browser checks a hash only on a page it trusts, so Propshaft writes one, the app's own included, only there.
    def self.integrity_context?
      request = ActionController::Current.request
      !request.nil? && (request.local? || request.ssl?)
    end

    def self.with_integrity(source, opts, type)
      out = {}
      asked = false
      opts.to_h.each do |k, v|
        if k.to_s != "integrity"
          out[k] = v
        elsif integrity_context?
          asked = v == true
          out[k] = v unless v.nil? || v == true || v == false
        end
      end
      out[:integrity] = asset_integrity(source, { type: type }) if asked
      out
    end

    def self.stylesheet_link_tag(name, opts = EMPTY_HTML_OPTS)
      given = with_integrity(name, opts, "stylesheet")
      "<link#{render_attrs({ rel: "stylesheet", href: stylesheet_href(name.to_s) }.merge(given))} />"
    end

    def self.javascript_include_tag(source, opts = EMPTY_HTML_OPTS)
      given = with_integrity(source, opts, "javascript")
      "<script#{render_attrs({ src: asset_href(source.to_s, ".js") }.merge(given))}></script>"
    end
  end
end
