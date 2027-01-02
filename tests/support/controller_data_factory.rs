#![allow(dead_code)]

use super::emit_and_run;

pub const APPLICATION_CONTROLLER: &str =
    "class ApplicationController < ActionController::Base\nend\n";

pub const SCHEMA: &str = r#"ActiveRecord::Schema.define(version: 1) do
  create_table :items do |t|
    t.string :name
  end
end
"#;

pub const ROUTES: &str = r#"Rails.application.routes.draw do
  namespace :search do
    get "filters", to: "filters#show"
    get "child_filters", to: "child_filters#show"
  end
end
"#;

pub const FILTERS_CONTROLLER: &str = r#"module Search
  class FiltersController < ApplicationController
    EnumOption = Data.define(:id, :name)
    First, Second = Data.define(:a), Data.define(:b)

    class << self
      Tag = Data.define(:code)

      def tag(code)
        Tag.new(code: code)
      end
    end

    def show
      @counts = { "open" => 2, "closed" => 1 }
      @options = @counts.keys.map { |value| EnumOption.new(id: value, name: label_for(value)) }
    end

    def self.build_option(id, name)
      EnumOption.new(id: id, name: name)
    end

    def self.positional_option(id, name)
      EnumOption.new(id, name)
    end

    def self.build_pair(a, b)
      [First.new(a: a), Second.new(b: b)]
    end

    private

    def label_for(value)
      value.upcase
    end
  end
end
"#;

pub const FILTERS_SHOW_VIEW: &str =
    "<% @options.each do |opt| %><%= opt.id %>:<%= opt.name %>;<% end %>\n";

pub const CHILD_FILTERS_CONTROLLER: &str = r##"module Search
  class ChildFiltersController < Search::FiltersController
    def show
      option = EnumOption.new(id: 1, name: "child")
      render plain: "#{option.id}:#{option.name}"
    end

    def self.child_option
      EnumOption.new(id: 1, name: "child")
    end
  end
end
"##;

pub const READER_SERVICE: &str = r#"class FilterOptionReader
  def self.build(id, name)
    Search::FiltersController::EnumOption.new(id: id, name: name)
  end
end
"#;

pub fn overlay() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", ROUTES)
        .write("app/controllers/application_controller.rb", APPLICATION_CONTROLLER)
        .write("app/controllers/search/filters_controller.rb", FILTERS_CONTROLLER)
        .write("app/views/search/filters/show.html.erb", FILTERS_SHOW_VIEW)
        .write("app/controllers/search/child_filters_controller.rb", CHILD_FILTERS_CONTROLLER)
        .write("app/services/filter_option_reader.rb", READER_SERVICE)
}

pub const ASSERTIONS: &str = r##"
kw = Search::FiltersController.build_option("open", "OPEN")
pos = Search::FiltersController.positional_option("open", "OPEN")
raise "wrong nested class" unless kw.class == Search::FiltersController::EnumOption
raise "positional and keyword mismatch" unless kw == pos
raise "field readers lost" unless kw.id == "open" && kw.name == "OPEN"
raise "members mismatch" unless Search::FiltersController::EnumOption.members == [:id, :name]
raise "to_h mismatch" unless kw.to_h == { id: "open", name: "OPEN" }

copy = kw.with(name: "UPDATED")
raise "with mutated receiver" unless kw.id == "open" && kw.name == "OPEN"
raise "with lost fields" unless copy.id == "open" && copy.name == "UPDATED"
raise "with kept equality" if copy == kw

pair = Search::FiltersController.build_pair("alpha", "beta")
raise "multi-assign First failed" unless pair[0].class == Search::FiltersController::First && pair[0].a == "alpha"
raise "multi-assign Second failed" unless pair[1].class == Search::FiltersController::Second && pair[1].b == "beta"

tag = Search::FiltersController.tag("v1")
raise "class << self Tag failed" unless tag.code == "v1"

child = Search::ChildFiltersController.child_option
raise "subclass inherited EnumOption failed" unless child.class == Search::FiltersController::EnumOption && child.id == 1 && child.name == "child"

cross = FilterOptionReader.build("x", "X")
raise "cross-file read failed" unless cross.class == Search::FiltersController::EnumOption && cross.id == "x" && cross.name == "X"

filters = Search::FiltersController.new
filters.process_action(:show)
raise "filters action/view lost options: #{filters.response_body.inspect}" unless filters.response_body.include?("open:OPEN;") && filters.response_body.include?("closed:CLOSED;")

child_ctrl = Search::ChildFiltersController.new
child_ctrl.process_action(:show)
raise "child filters action failed: #{child_ctrl.response_body.inspect}" unless child_ctrl.response_body == "1:child"

puts "controller Data factory contract passed"
"##;
