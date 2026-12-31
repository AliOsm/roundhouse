# frozen_string_literal: true

# What `Importmap::Map` does only where Ruby can evaluate a file and call any object: `draw(path)`, and a `resolver:` of the caller's.
module Importmap
  class Map
    def draw(path = nil, &block)
      if path && File.exist?(path.to_s)
        begin
          instance_eval(File.read(path.to_s), path.to_s)
        rescue StandardError => e
          Rails.logger.error("Unable to parse import map from #{path}: #{e.message}")
          raise InvalidFile, "Unable to parse import map from #{path}: #{e.message}"
        end
      elsif block
        block.arity.zero? ? instance_eval(&block) : block.call(self)
      end
      self
    end

    private

    def resolve(path, resolver)
      served(path, resolver.path_to_asset(path))
    end
  end
end
