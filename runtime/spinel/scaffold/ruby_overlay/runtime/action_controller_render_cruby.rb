# frozen_string_literal: true
# CRuby-only runtime parity extensions loaded after `action_controller_render`,
# `turbo_streams`, `global_id_locator`, and `active_record/connection`, and
# before `app/models`:
# - `ActionController::Base#render(body:)` keyword argument and non-textual
#   `Content-Type` preservation (no `; charset=utf-8` on binary MIME types).
# - `GlobalID::Locator::BaseLocator`, `UnscopedLocator`, `GlobalID.app`, and
#   `GlobalID::Locator.use(app, locator)` custom locator dispatch.
require "cgi"
require "json"

module ActionController
  module RenderBodyKwargCruby
    RENDER_BODY_UNSET = Object.new.freeze

    TEXTUAL_CONTENT_TYPE_RE = /\A(?:text\/|application\/(?:json|javascript|ecmascript|xml|x-www-form-urlencoded)\b|[^;\s]+\+(?:json|xml)\b)/i

    def render(pos_body = RENDER_BODY_UNSET, body: RENDER_BODY_UNSET, status: nil, content_type: nil, location: nil, **extra)
      if pos_body.equal?(RENDER_BODY_UNSET) && body.equal?(RENDER_BODY_UNSET)
        return super(status: status, content_type: content_type, location: location, **extra)
      end
      # As `TurboStreamRenderCruby#render`, for an app without it.
      raise ArgumentError, "locals: inside a forwarded Hash does not reach the template; write it at the render" unless extra[:locals].nil? || extra[:locals].empty?

      resolved_body = if !pos_body.equal?(RENDER_BODY_UNSET)
        pos_body
      else
        body.nil? ? "" : body.to_s
      end

      raw_ct = content_type.nil? ? nil : head_option_content_type(content_type).to_s
      non_textual_ct = raw_ct && !raw_ct.empty? &&
                       !raw_ct.match?(/;\s*charset=/i) &&
                       !raw_ct.match?(TEXTUAL_CONTENT_TYPE_RE)

      if non_textual_ct
        res = super(resolved_body, status: status, content_type: nil, location: location)
        @_content_type = raw_ct
        res
      else
        super(resolved_body, status: status, content_type: content_type, location: location)
      end
    end

    # CRuby `ActionController::Base#render_unsupported_browser`: render
    # `public/406-unsupported-browser.html` with status 406 and emit
    # `render_template.action_view` like Rails' ActionPack default
    # `allow_browser` block (for both HTML and JSON requests).
    def render_unsupported_browser
      raise AbstractController::DoubleRenderError if @_performed
      started = ActiveSupport::Notifications.render_start
      path = if defined?(Rails) && Rails.respond_to?(:root) && Rails.root
        Rails.root.join("public/406-unsupported-browser.html").to_s
      else
        "public/406-unsupported-browser.html"
      end
      @_status = 406
      @_body = File.file?(path) ? File.read(path) : ""
      @_content_type = "text/html; charset=utf-8"
      @_performed = true
      ActiveSupport::Notifications.render_finish("render_template.action_view".freeze, path, started)
      nil
    end
  end

  Base.prepend(RenderBodyKwargCruby) if defined?(Base)
end

