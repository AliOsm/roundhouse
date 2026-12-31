# frozen_string_literal: true

# `config.asset_host` (`config.action_controller.asset_host`): the host every asset path is written on, as actionview 8.1's
# `compute_asset_host`. Required only by an app that names it, after the view helpers, whose bodies that answer a path these replace.
module ActionController
  class Base
    def self.asset_host
      @asset_host_given ? @asset_host : Rails.application.asset_host_setting
    end

    def self.asset_host=(host)
      @asset_host_given = true
      @asset_host = host
    end
  end
end

module ActionView
  module ViewHelpers
    # A path of this app on the host; a URL, and a path where no host is set, as given.
    def self.on_asset_host(path)
      host = ActionController::Base.asset_host
      return path if host.nil? || path.empty? || asset_url?(path)
      # The mark a path ends in is no part of what picks a `%d` host.
      cut = path.length
      query = path.index("?")
      cut = query if !query.nil? && query < cut
      fragment = path.index("#")
      cut = fragment if !fragment.nil? && fragment < cut
      bare = path[0, cut].to_s
      name = host.to_s
      name = name.sub("%d", (Zlib.crc32(bare) % 4).to_s) if name.include?("%d")
      unless asset_url?(name)
        request = ActionController::Current.request
        name = request.nil? ? "//#{name}" : "#{request.protocol}#{name}"
      end
      # As `File.join`, which an empty host leaves with `http:/a.png`.
      "#{name.sub(%r{/+\z}, "")}/#{bare.sub(%r{\A/+}, "")}#{path[cut, path.length - cut]}"
    end

    def self.image_path(source, skip_pipeline: false)
      asset_path(source, skip_pipeline: skip_pipeline)
    end

    def self.asset_path(source, skip_pipeline: false)
      return source if asset_url?(source)
      on_asset_host(source.start_with?("/") || skip_pipeline ? source : digested_asset_path(source))
    end

    def self.path_to_javascript(source, skip_pipeline: false)
      return source if asset_url?(source)
      return on_asset_host(source) if source.start_with?("/") || skip_pipeline
      on_asset_host(digested_asset_path(source.include?(".") ? source : "#{source}.js"))
    end

    def self.javascript_path(source, skip_pipeline: false)
      path_to_javascript(source, skip_pipeline: skip_pipeline)
    end

    def self.asset_url(source, skip_pipeline: false)
      return source if source.empty? || asset_url?(source)
      path = asset_path(skip_pipeline && !source.start_with?("/") ? "/#{source}" : source)
      ActionController::Base.asset_host.nil? ? request_asset_url(path) : path
    end

    def self.image_url(source, skip_pipeline: false)
      return source if source.empty? || asset_url?(source)
      path = asset_path(skip_pipeline && !source.start_with?("/") ? "/images/#{source}" : source)
      # Not by the path's look: an empty host answers `http:/a.png`.
      ActionController::Base.asset_host.nil? ? request_asset_url(path) : path
    end

    class << self
      alias_method :asset_href_of_app, :asset_href
      alias_method :importmap_tags_of_app, :javascript_importmap_tags
    end

    # The pins' paths are the app's own, written at compile time.
    def self.javascript_importmap_tags(pins, entry = "application")
      importmap_tags_of_app(pins.map { |pin| { name: pin[:name], path: on_asset_host(pin[:path]) } }, entry)
    end

    def self.asset_href(source, ext)
      on_asset_host(asset_href_of_app(source, ext))
    end
  end
end
