# frozen_string_literal: true

# In place of the gem's own helper: a class below `ActiveHash::Base` notes what is declared on it, and answers as the class
# an app writing those declarations is compiled to. A spec file's classes are compiled as one app, so its examples run
# twice, the first time (a process of its own) to say what they are.

require "digest"
require "fileutils"
require "json"
require "open3"
require "pp"
require "prism"
require "tempfile"
require "tmpdir"
require "yaml"
require "active_support/inflector"

# An example group of the gem's stands on Active Record, whose models are compiled ahead.
SKIP_ACTIVE_RECORD = true

module CompiledRows
  # What the compiler reports, or a declaration no app writes down.
  class Refused < StandardError; end

  # Answers anything with itself, for the run that only listens.
  class Anything < BasicObject
    def method_missing(*, &block) = self
    def respond_to_missing?(*) = true
    def respond_to?(*) = true
    def inspect = "anything"
    def to_s = "anything"
    def to_str = "anything"
    def to_ary = []
    def is_a?(*) = false
    def nil? = false
    def class = ::NilClass
    def hash = 0
  end

  LISTENING = ENV["ACTIVE_HASH_LISTEN"]
  NAMES = ObjectSpace::WeakMap.new

  class << self
    def programs = @programs ||= {}

    # The class standing for `recorder` as it is declared by now.
    def class_for(recorder)
      program = program_of(recorder)
      key = "P#{Digest::MD5.hexdigest(program.join("\n"))}"
      if LISTENING
        programs[key] = program
        return Anything.new
      end
      refusals, tree = compiled
      name = name_of(recorder)
      raise Refused, refusals["#{key}::#{name}"] if refusals["#{key}::#{name}"]
      raise Refused, "a class only this run declares" unless tree.const_defined?(key) && tree.const_get(key).const_defined?(name, false)
      tree.const_get(key).const_get(name)
    end

    def name_of(recorder) = recorder.name&.delete(":") || "Unnamed"

    # With every class the example has by now, which it may be associated with.
    def program_of(recorder)
      live = ActiveHash::Base.descendants.reject { |one| one == ActiveYaml::Base }.select { |one| one == recorder || (one.name && Object.const_defined?(one.name) && Object.const_get(one.name).equal?(one)) }
      live.concat(live.flat_map { |one| one.ancestors.grep(Class).select { |above| above < ActiveHash::Base && above != ActiveYaml::Base } }).uniq!
      live.sort_by { |one| [one.ancestors.size, name_of(one)] }.map do |one|
        ["class #{name_of(one)} < #{one.superclass.name}", *("  set_root_path \"fixtures\"\n  set_filename #{ActiveSupport::Inflector.tableize(one.name).inspect}" if one.superclass == ActiveYaml::Base), *one.declared.map { |call| "  #{call}" }, "end"].join("\n")
      end
    end

    def compiled
      @compiled ||= begin
        asked = Tempfile.create("rows") { |file| listen(file.path) }
        build(asked)
      end
    end

    private

    def listen(into)
      spec = RSpec.configuration.files_to_run.first
      script = 'require "rspec/core"; $LOAD_PATH.unshift(*ENV["LISTEN_PATH"].split(":")); RSpec::Core::Runner.run(["--options", File::NULL, ARGV[0]], $stderr, $stderr); File.write(ENV["ACTIVE_HASH_LISTEN"], JSON.generate(CompiledRows.programs))'
      log, = Open3.capture2e({ "ACTIVE_HASH_LISTEN" => into, "LISTEN_PATH" => $LOAD_PATH.join(":") }, RbConfig.ruby, "-e", script, spec)
      JSON.parse(File.read(into))
    rescue JSON::ParserError
      abort "listening to the examples failed\n#{log}"
    end

    # A class that is reported is left as the app wrote it, for which nothing answers: the rest is compiled without it.
    def build(programs)
      app = Dir.mktmpdir("active-hash-rows")
      # Not at exit: the suite's worker leaves by `exit!`.
      RSpec.configure { |config| config.after(:suite) { FileUtils.remove_entry(app) } }
      log = compile("#{app}/all", programs)
      refusals = log.scan(/(active_hash's `(P\h{32}::\w+)` not read: .*)/).to_h { |why, name| [name, why] }
      return [refusals, load_tree("#{app}/all")] if refusals.empty?
      read = programs.to_h { |key, classes| [key, classes.reject { |one| refusals.key?("#{key}::#{one[/\w+(?= <)/]}") }] }
      compile("#{app}/read", read)
      [refusals, load_tree("#{app}/read")]
    end

    def compile(app, programs)
      files = {
        "Gemfile.lock" => "GEM\n  specs:\n    active_hash (4.1.0)\n\nDEPENDENCIES\n  active_hash\n",
        "config/routes.rb" => "Rails.application.routes.draw do\nend\n",
        "db/schema.rb" => "ActiveRecord::Schema.define(version: 1) do\nend\n",
        "app/controllers/application_controller.rb" => "class ApplicationController < ActionController::Base\nend\n",
        "app/models/application_record.rb" => "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        # The finders of two fields are written where they are called.
        "test/finders.rb" => File.read(RSpec.configuration.files_to_run.first),
      }
      programs.each { |key, lines| files["app/models/#{key.downcase}.rb"] = "module #{key}\n#{lines.join("\n")}\nend\n" }
      Dir["#{__dir__}/fixtures/*.yml"].each { |file| files["fixtures/#{File.basename(file)}"] = File.read(file) }
      files.each do |path, text|
        FileUtils.mkdir_p(File.dirname("#{app}/#{path}"))
        File.write("#{app}/#{path}", text)
      end
      env = { "ROUNDHOUSE_NO_TREESHAKE" => "1" }
      log, status = Open3.capture2e(env, ENV.fetch("UPSTREAM_SUITE_ROUNDHOUSE"), "--target", "ruby", "--survey", "--allow-unsupported", "-o", "#{app}/out", app)
      abort "compiling the classes failed\n#{log}" unless status.success?
      warn log.lines.grep(/active_hash's/) if ENV["VERBOSE_ROWS"]
      log
    end

    # The compiled classes stand on an `ActiveHash::Base` of their own.
    def load_tree(app)
      spec = Object.send(:remove_const, :ActiveHash)
      yaml = Object.send(:remove_const, :ActiveYaml)
      require "#{app}/out/boot"
      # What the emitted classes read by name, but for the base the examples write their own below.
      own = Object.send(:remove_const, :ActiveHash)
      Object.send(:remove_const, :ActiveYaml)
      own.constants.each { |name| spec.send(:remove_const, name) if name != :Base && spec.const_defined?(name, false) }
      # One class compiled for two states of an example is one class to the example.
      alike = ->(one, other) { one.name.split("::").last == other.name.split("::").last }
      own::Base.define_method(:kind_of?) { |asked| super(asked) || alike.call(self.class, asked) }
      own::Base.define_method(:instance_of?) { |asked| super(asked) || alike.call(self.class, asked) }
      own.constants.each { |name| spec.const_set(name, own.const_get(name)) unless name == :Base }
      Object.const_set(:ActiveHash, spec)
      Object.const_set(:ActiveYaml, yaml)
      Object
    end
  end
end

module ActiveHash
  class RecordNotFound < StandardError; end
  class ReservedFieldError < StandardError; end
  class IdError < StandardError; end
  class FileTypeMismatchError < StandardError; end
  module Associations; end
  module Enum
    class DuplicateEnumAccessor < StandardError; end
  end
  class Relation
    class WhereChain; end
  end

  class Base
    class << self
      def declared = @declared ||= []

      def inherited(below)
        super
        below.instance_variable_set(:@declared, [])
      end

      %w[field fields scope has_many has_one belongs_to enum enum_accessor set_filename set_root_path].each do |name|
        define_method(name) do |*args, **options|
          note("#{name} #{[*args.map { |arg| CompiledRows.written(arg) }, *options.map { |key, value| "#{key.inspect[1..]}: #{CompiledRows.written(value)}" }].join(", ")}")
        end
      end

      %w[add create create!].each do |name|
        define_method(name) do |row = {}|
          note("add(#{CompiledRows.written(row)})")
          CompiledRows::LISTENING ? CompiledRows.class_for(self) : CompiledRows.class_for(self).last
        end
      end

      def include(*modules)
        modules.each { |one| one.name.start_with?("ActiveHash::") ? note("include #{one.name}") : super(one) }
      end

      def data=(rows)
        note("self.data = #{CompiledRows.written(rows)}")
      end

      def new(...) = CompiledRows.class_for(self).new(...)
      def const_missing(name) = CompiledRows::LISTENING ? CompiledRows.class_for(self) : CompiledRows.class_for(self).const_get(name)
      def respond_to_missing?(name, all = false) = CompiledRows.class_for(self).respond_to?(name, all)

      # A message names the class as the example does, not the module it is compiled in.
      def method_missing(name, ...)
        CompiledRows.class_for(self).public_send(name, ...)
      rescue StandardError => e
        message = e.message.gsub(/P\h{32}::/, "")
        e.define_singleton_method(:message) { message }
        raise e
      end

      private

      def note(call)
        declared << call
        nil
      end
    end
  end
end

module ActiveYaml
  class Base < ActiveHash::Base
    # Where every class of the examples reads its file, and the app too (`program_of`).
    def self.set_root_path(_) = nil
  end
end

module CompiledRows
  def self.written(value)
    case value
    when Proc
      file, line = value.source_location
      found = []
      queue = [Prism.parse_file(file).value]
      while (node = queue.shift)
        found << node if node.is_a?(Prism::LambdaNode) && node.location.start_line == line
        queue.concat(node.compact_child_nodes)
      end
      found.first&.slice || raise(Refused, "a block that is no lambda")
    when Array then "[#{value.map { |one| written(one) }.join(", ")}]"
    when Hash then "{ #{value.map { |key, one| "#{written(key)} => #{written(one)}" }.join(", ")} }"
    when String, Symbol, Numeric, nil, true, false, Range, Regexp then value.inspect
    else raise Refused, "a #{value.class} written in a class"
    end
  end
end

if CompiledRows::LISTENING
  # Else the tree's own, which the two can't share a process with.
  require "active_support"
  require "active_support/core_ext"
  # The first run asks for classes, not answers.
  RSpec::Support.failure_notifier = ->(*) {}
else
  RSpec.configure { |config| config.before(:suite) { CompiledRows.compiled } }
end
