module ActiveHash
  class RecordNotFound < StandardError
    attr_reader :model, :primary_key, :id

    def initialize(message = nil, model = nil, primary_key = nil, id = nil)
      @model = model
      @primary_key = primary_key
      @id = id
      super(message)
    end
  end

  class ReservedFieldError < StandardError
  end

  class IdError < StandardError
  end

  class FileTypeMismatchError < StandardError
  end

  class Condition
    attr_reader :constraints, :inverted

    def initialize(constraints, inverted)
      @constraints = constraints
      @inverted = inverted
    end

    def invert!
      @inverted = !@inverted
    end

    def self.meets?(value, expected)
      return expected.any? { |one| meets?(value, one) } if expected.is_a?(Array)
      return expected.cover?(value) if expected.is_a?(Range)
      return !value.nil? && expected.match?(value.to_s) if expected.is_a?(Regexp)
      return expected.nil? if value.nil?
      !expected.nil? && value.to_s == expected.to_s
    end
  end

  class Base
    def to_param = nil
    def readonly? = true
    def destroyed? = false
    def marked_for_destruction? = false
    def valid? = true
  end

  module Associations
    module ActiveRecordExtensions
    end
  end

  module Enum
  end
end

module ActiveFile
  class Base < ActiveHash::Base
  end
end

module ActiveYaml
  class Base < ActiveFile::Base
  end
end

module ActiveJSON
  class Base < ActiveFile::Base
  end
end
