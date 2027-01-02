# frozen_string_literal: true
# Exceptions Rails raises from the request layer, defined so the
# `rescue_from` clauses that name them resolve. `InvalidType` is raised by
# `ActionDispatch::Request#accepts` on malformed `Accept` headers (and
# subclasses `::Mime::Type::InvalidMimeType`, matching Rails); remote-IP
# spoof detection is not performed by the emitted dispatcher, and malformed
# JSON is rejected before controller dispatch.
# They exist because a rescue clause evaluates its class list whenever
# an exception passes through it, so an undefined name turns every
# other error the action raises into a NameError that hides the real
# one (lobsters' ApplicationController rescues both).
module ActionDispatch
  class ParamError < StandardError
  end

  # A class, as in Rails (the middleware), so an app that reopens
  # `class ActionDispatch::RemoteIp` loads.
  class RemoteIp
    class IpSpoofAttackError < StandardError
    end
  end

  module Http
    module Parameters
      class ParseError < StandardError
        # Omission wraps the active error; explicit nil keeps Exception's
        # class-name message. Rails also raises when no error is active.
        def initialize(message = $!.message)
          super(message)
        end
      end
    end

    module MimeNegotiation
      class InvalidType < ::Mime::Type::InvalidMimeType
      end
    end
  end
end
