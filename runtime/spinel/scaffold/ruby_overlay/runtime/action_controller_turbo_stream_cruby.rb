# frozen_string_literal: true
# CRuby/JRuby `Turbo::Streams::ViewContext`, `Turbo::Streams::TagBuilder`,
# `ActionController::Base#turbo_stream`, and dynamic `render(turbo_stream: ...)`
# / `render(partial: ...)` support (matching `turbo-rails 2.0.23`).
module Turbo
  module Streams
    class ViewContext
      include Turbo::Streams::ActionHelper

      VALID_PARTIAL_RENDER_OPTIONS = %i[
        partial locals object collection as spacer_template layout formats variants
      ].freeze

      attr_reader :controller
      attr_accessor :formats

      def initialize(controller = nil, prefixes: nil, formats: nil)
        @controller = controller
        @prefixes = compute_prefixes(controller, prefixes)
        @formats = compute_initial_formats(controller, formats)
      end

      def render(options = nil, locals = nil, **kwargs, &block)
        if options.is_a?(Hash)
          opts = options.merge(kwargs)
          options = nil
        else
          opts = kwargs.dup
        end

        fmt = opts.key?(:formats) ? opts[:formats] : @formats

        if !options.nil? && options.respond_to?(:render_in)
          return to_safe_string(options.render_in(self, &block))
        end

        if options.is_a?(String) || options.is_a?(Symbol)
          resolved = resolve_prefixed_path(options.to_s, fmt)
          clean = opts.dup
          clean[:formats] = fmt
          return to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              resolved,
              locals,
              controller: @controller,
              context: self,
              **clean,
              &block
            )
          )
        end

        if !options.nil? && options.respond_to?(:to_partial_path)
          path = resolve_prefixed_path(options.to_partial_path.to_s, fmt)
          merged_locals = (opts[:locals].is_a?(Hash) ? opts[:locals] : {}).merge(locals.is_a?(Hash) ? locals : {})
          return to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              partial: path,
              object: options,
              locals: merged_locals,
              formats: fmt,
              controller: @controller,
              context: self,
              &block
            )
          )
        end

        if opts.key?(:inline)
          return to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              inline: opts[:inline],
              locals: opts[:locals] || {},
              controller: @controller,
              context: self,
              &block
            )
          )
        end

        if opts.key?(:html)
          return SafeString.new(ActionView::ViewHelpers.erb_escape(opts[:html]))
        end

        if opts.key?(:plain)
          return SafeString.new(opts[:plain].to_s)
        end

        # When called with a block and `layout:` (including `TagBuilder#render_template`'s
        # `render(formats: [:html], layout: rendering[:partial], **rendering, &block)`),
        # `layout:` wins over `partial:` and wraps `&block` directly, matching Rails.
        # View-level `layout:` resolves as a partial over `@prefixes` only (NOT `layouts/`).
        if block && opts[:layout]
          layout_path = resolve_prefixed_path(opts[:layout].to_s, fmt)
          layout_locals = opts[:locals].is_a?(Hash) ? opts[:locals].dup : {}
          return render_layout_with_block(layout_path, fmt, layout_locals, &block)
        end

        if opts.key?(:partial)
          # Drop extra keywords that are NOT valid render options so
          # `render_view_dynamic` does not merge them into `locals` (matching Rails,
          # where `replace("row", partial: "items/row", locals: { a: 1 }, article: 2)`
          # passes ONLY `locals: { a: 1 }`).
          clean = {}
          VALID_PARTIAL_RENDER_OPTIONS.each do |key|
            clean[key] = opts[key] if opts.key?(key)
          end
          partial_arg = clean[:partial]
          if partial_arg.respond_to?(:to_partial_path)
            clean[:object] = partial_arg unless clean.key?(:object) || clean.key?(:collection)
            partial_str = partial_arg.to_partial_path.to_s
          else
            partial_str = partial_arg.to_s
          end
          clean[:partial] = resolve_prefixed_path(partial_str, fmt)
          wrap_layout = nil
          if clean[:layout] && !clean[:layout].to_s.empty? && !clean.key?(:collection)
            wrap_layout = resolve_prefixed_path(clean.delete(:layout).to_s, fmt)
          elsif clean[:layout] && !clean[:layout].to_s.empty?
            clean[:layout] = resolve_prefixed_path(clean[:layout].to_s, fmt)
          end
          if clean[:spacer_template] && !clean[:spacer_template].to_s.empty?
            clean[:spacer_template] = resolve_prefixed_path(clean[:spacer_template].to_s, fmt)
          end
          clean[:formats] = fmt
          rendered = to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              **clean,
              controller: @controller,
              context: self,
              &block
            )
          )
          if wrap_layout
            layout_locals = clean[:locals].is_a?(Hash) ? clean[:locals].dup : {}
            return render_layout_with_block(wrap_layout, fmt, layout_locals) { rendered }
          end
          return rendered
        end

        if opts.key?(:template)
          template_path = resolve_prefixed_path(opts[:template].to_s, fmt)
          t_opts = { template: template_path, formats: fmt }
          t_opts[:locals] = opts[:locals] if opts[:locals].is_a?(Hash)
          if opts[:layout] && !opts[:layout].to_s.empty?
            t_opts[:layout] = resolve_prefixed_path(opts[:layout].to_s, fmt, allow_layouts_dir: true)
          end
          return to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              **t_opts,
              controller: @controller,
              context: self,
              &block
            )
          )
        end

        if opts.key?(:layout) && opts[:layout]
          layout_path = resolve_prefixed_path(opts[:layout].to_s, fmt)
          l_opts = { layout: layout_path, formats: fmt }
          l_opts[:locals] = opts[:locals] if opts[:locals].is_a?(Hash)
          return to_safe_string(
            ActionView::ViewHelpers.render_view_dynamic(
              **l_opts,
              controller: @controller,
              context: self,
              &block
            )
          )
        end

        raise ArgumentError, "render: unsupported render options #{opts.keys.inspect}"
      end

      def capture(*args, &block)
        return nil unless block
        value = block.call(*args)
        return nil unless value.is_a?(String)
        SafeString.new(ActionView::ViewHelpers.erb_escape(value))
      end

      def dom_id(record, prefix = nil)
        ActionView::RecordIdentifier.dom_id(record, prefix)
      end

      private

      def to_safe_string(value)
        value.is_a?(SafeString) ? value : SafeString.new(value.to_s)
      end

      # Lowered layouts and yielding partials receive their yielded body either
      # via a `:yield_body` parameter or via their leading `:req` positional
      # parameter (`record_carries_yield`). Capture through `#capture` so
      # non-String block return values yield `""` (not `value.to_s`), matching Rails.
      def render_layout_with_block(layout_path, fmt, locals, &block)
        _mod, meth = ActionView::ViewHelpers.resolve_view_method(layout_path, formats: fmt)
        params = meth.parameters
        captured_body = capture(&block) || SafeString.new("")
        if params.any? { |_, n| n == :yield_body }
          unless locals.key?(:yield_body) || locals.key?("yield_body")
            locals = locals.merge(yield_body: captured_body)
          end
        else
          first_req = params.first
          if first_req && first_req[0] == :req
            pname = first_req[1]
            unless locals.key?(pname) || locals.key?(pname.to_s)
              locals = locals.merge(pname => captured_body)
            end
          end
        end
        to_safe_string(
          ActionView::ViewHelpers.render_view_dynamic(
            layout: layout_path,
            locals: locals,
            formats: fmt,
            controller: @controller,
            context: self
          )
        )
      end

      # Runtime controller lookup prefixes (`controller_path` + ancestor chain
      # up to `ActionController::Base`, nearest subclass first — matching Rails'
      # `ActionController::Base._prefixes`) come FIRST so an inherited action
      # invoked on a child controller resolves the child's partial overrides
      # ahead of the parent's. Static `prefixes` (from template lowering or
      # standalone `ViewContext.new(nil, prefixes: ...)`) follow as fallback.
      def compute_prefixes(controller, prefixes)
        list = []
        if controller
          if controller.respond_to?(:controller_path)
            cp = controller.controller_path.to_s.sub(%r{\A/+}, "").sub(%r{/+\z}, "")
            list << cp unless cp.empty? || cp == "action_controller/base" || list.include?(cp)
          end
          controller.class.ancestors.each do |anc|
            break if defined?(ActionController::Base) && anc == ActionController::Base
            next unless anc.is_a?(Class)
            next if defined?(ActionController::Base) && !(anc < ActionController::Base)
            cname = anc.name.to_s
            next if cname.empty?
            path = cname
              .sub(/Controller\z/, "")
              .split("::")
              .map { |seg| seg.gsub(/([A-Z]+)([A-Z][a-z])/, '\1_\2').gsub(/([a-z\d])([A-Z])/, '\1_\2').tr("-", "_").downcase }
              .join("/")
            list << path unless path.empty? || list.include?(path)
          end
        end
        unless prefixes.nil?
          Array(prefixes).each do |p|
            s = p.to_s.sub(%r{\A/+}, "").sub(%r{/+\z}, "")
            list << s unless s.empty? || list.include?(s)
          end
        end
        list
      end

      def compute_initial_formats(controller, formats)
        return Array(formats).map(&:to_sym).uniq unless formats.nil?
        if controller && controller.respond_to?(:request_format)
          fmt = controller.request_format
          if fmt && !fmt.to_s.empty? && fmt != :all
            return [fmt.to_sym]
          end
        end
        [:html]
      end

      def resolve_prefixed_path(path, formats, allow_layouts_dir: false)
        str = path.to_s
        return str if str.include?("/")
        candidates = @prefixes.map { |prefix| "#{prefix}/#{str}" }
        candidates << "layouts/#{str}" if allow_layouts_dir
        candidates.each do |candidate|
          begin
            ActionView::ViewHelpers.resolve_view_method(candidate, formats: formats)
            return candidate
          rescue NameError, NoMethodError
            next
          end
        end
        str
      end
    end

    class TagBuilder
      include Turbo::Streams::ActionHelper

      def initialize(view_context)
        if view_context.respond_to?(:formats) && view_context.respond_to?(:formats=)
          @view_context = view_context
        else
          ctrl = view_context.respond_to?(:controller) ? view_context.controller : view_context
          @view_context = ViewContext.new(ctrl)
        end
        @view_context.formats = (@view_context.formats || []) | [:html]
      end

      def remove(target)
        action :remove, target, allow_inferred_rendering: false
      end

      def remove_all(targets)
        action_all :remove, targets, allow_inferred_rendering: false
      end

      def replace(target, content = nil, method: nil, **rendering, &block)
        action :replace, target, content, method: method, **rendering, &block
      end

      def replace_all(targets, content = nil, method: nil, **rendering, &block)
        action_all :replace, targets, content, method: method, **rendering, &block
      end

      def before(target, content = nil, **rendering, &block)
        action :before, target, content, **rendering, &block
      end

      def before_all(targets, content = nil, **rendering, &block)
        action_all :before, targets, content, **rendering, &block
      end

      def after(target, content = nil, **rendering, &block)
        action :after, target, content, **rendering, &block
      end

      def after_all(targets, content = nil, **rendering, &block)
        action_all :after, targets, content, **rendering, &block
      end

      def update(target, content = nil, method: nil, **rendering, &block)
        action :update, target, content, method: method, **rendering, &block
      end

      def update_all(targets, content = nil, method: nil, **rendering, &block)
        action_all :update, targets, content, method: method, **rendering, &block
      end

      def append(target, content = nil, **rendering, &block)
        action :append, target, content, **rendering, &block
      end

      def append_all(targets, content = nil, **rendering, &block)
        action_all :append, targets, content, **rendering, &block
      end

      def prepend(target, content = nil, **rendering, &block)
        action :prepend, target, content, **rendering, &block
      end

      def prepend_all(targets, content = nil, **rendering, &block)
        action_all :prepend, targets, content, **rendering, &block
      end

      def refresh(request_id: (defined?(Turbo) && Turbo.respond_to?(:current_request_id) ? Turbo.current_request_id : nil), **attributes)
        turbo_stream_refresh_tag(request_id: request_id, **attributes)
      end

      def action(name, target, content = nil, method: nil, allow_inferred_rendering: true, **rendering, &block)
        template = render_template(target, content, allow_inferred_rendering: allow_inferred_rendering, **rendering, &block)
        turbo_stream_action_tag(name, target: target, template: template, method: method)
      end

      def action_all(name, targets, content = nil, method: nil, allow_inferred_rendering: true, **rendering, &block)
        template = render_template(targets, content, allow_inferred_rendering: allow_inferred_rendering, **rendering, &block)
        turbo_stream_action_tag(name, targets: targets, template: template, method: method)
      end

      private

      # Exact `turbo-rails 2.0.23` (`tag_builder.rb:263-278`) precedence:
      # note `content.nil?` (NOT `!content`) on the first arm so `content = false`
      # does not invoke `target.render_in`.
      def render_template(target, content = nil, allow_inferred_rendering: true, **rendering, &block)
        case
        when target.respond_to?(:render_in) && content.nil?
          target.render_in(@view_context, &block)
        when content.respond_to?(:render_in)
          content.render_in(@view_context, &block)
        when content
          allow_inferred_rendering ? (render_record(content) || content) : content
        when block_given? && (rendering.key?(:partial) || rendering.key?(:layout))
          @view_context.render(formats: [:html], layout: rendering[:partial], **rendering, &block)
        when block_given?
          @view_context.capture(&block)
        when rendering.any?
          @view_context.render(formats: [:html], **rendering)
        else
          render_record(target) if allow_inferred_rendering
        end
      end

      def render_record(possible_record)
        if possible_record.respond_to?(:to_partial_path)
          record = possible_record
          @view_context.render(partial: record, formats: :html)
        end
      end
    end
  end
end

module ActionController
  module TurboStreamRenderCruby
    RH_RENDER_NO_BODY = Object.new.freeze

    def turbo_stream
      Turbo::Streams::TagBuilder.new(Turbo::Streams::ViewContext.new(self))
    end

    def render(body = RH_RENDER_NO_BODY, status: nil, content_type: nil, location: nil,
               turbo_stream: nil, partial: nil, locals: nil, inline: nil, plain: nil, html: nil, **extra)
      if !turbo_stream.nil?
        rendered = turbo_stream.is_a?(Array) ? turbo_stream.map(&:to_s).join("\n") : turbo_stream.to_s
        return super(rendered, status: status, content_type: content_type || "text/vnd.turbo-stream.html", location: location)
      end
      if body.equal?(RH_RENDER_NO_BODY)
        if !partial.nil?
          rendered = ActionView::ViewHelpers.render_view_dynamic(partial: partial, locals: locals || {}, controller: self, **extra).to_s
          return super(rendered, status: status, content_type: content_type, location: location)
        elsif !inline.nil?
          rendered = ActionView::ViewHelpers.render_view_dynamic(inline: inline, locals: locals || {}, controller: self).to_s
          return super(rendered, status: status, content_type: content_type, location: location)
        elsif !plain.nil?
          return super(plain.to_s, status: status, content_type: content_type || "text/plain", location: location)
        elsif !html.nil?
          return super(ActionView::ViewHelpers.erb_escape(html), status: status, content_type: content_type || "text/html", location: location)
        else
          # Forward remaining kwargs (e.g. `body:` handled by `RenderBodyKwargCruby`,
          # or unmodeled options like `layout: "other"` which raise `ArgumentError`).
          return super(status: status, content_type: content_type, location: location, **extra)
        end
      end
      # Not dropped like the other options: the view has run by now, with nil for every local the forwarded Hash held.
      raise ArgumentError, "locals: inside a forwarded Hash does not reach the template; write it at the render" unless locals.nil? || locals.empty?
      super(body, status: status, content_type: content_type, location: location)
    end
  end

  Base.prepend(TurboStreamRenderCruby) if defined?(Base)
end
