# frozen_string_literal: true
# `Turbo::Native::Navigation` (turbo-rails 2.0.23), which its engine includes in every controller, and the module form of
# `Turbo::DriveHelper`, whose helpers a view calls on `ActionView::ViewHelpers`.
module ActionView
  module ViewHelpers
    def self.hotwire_native_app?
      controller = ActionController::Current.controller
      !controller.nil? && controller.hotwire_native_app?
    end

    def self.turbo_native_app?
      hotwire_native_app?
    end
  end
end

module Turbo
  module Native
    module Navigation
      def hotwire_native_app?
        request.user_agent.to_s.match?(/(Turbo|Hotwire) Native/)
      end

      def turbo_native_app?
        hotwire_native_app?
      end

      def recede_or_redirect_to(url, **options)
        turbo_native_action_or_redirect(url, :recede, :to, options)
      end

      def resume_or_redirect_to(url, **options)
        turbo_native_action_or_redirect(url, :resume, :to, options)
      end

      def refresh_or_redirect_to(url, **options)
        turbo_native_action_or_redirect(url, :refresh, :to, options)
      end

      def recede_or_redirect_back_or_to(url, **options)
        turbo_native_action_or_redirect(url, :recede, :back, options)
      end

      def resume_or_redirect_back_or_to(url, **options)
        turbo_native_action_or_redirect(url, :resume, :back, options)
      end

      def refresh_or_redirect_back_or_to(url, **options)
        turbo_native_action_or_redirect(url, :refresh, :back, options)
      end

      private

      def turbo_native_action_or_redirect(url, action, kind, options)
        options = options.dup
        native = options.delete(:native_params) || {}
        if turbo_native_app?
          # The app reads the path and never asks for the page, which this tree has no route for.
          query = { notice: options[:notice] }.merge(native).compact.to_query
          redirect_to("/#{action}_historical_location#{"?#{query}" unless query.empty?}")
        elsif kind == :back
          redirect_back(fallback_location: url, **options)
        else
          redirect_to(url, **options)
        end
      end
    end
  end

  module DriveHelper
    %i[
      turbo_exempts_page_from_cache turbo_exempts_page_from_preview turbo_page_requires_reload
      turbo_refreshes_with turbo_refresh_method_tag turbo_refresh_scroll_tag
    ].each do |name|
      define_method(name) { |*args, **options| ActionView::ViewHelpers.public_send(name, *args, **options) }
    end
  end
end

module ActionController
  class Base
    include Turbo::Native::Navigation
  end
end
