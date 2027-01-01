//! A gem the app never names, whose Railtie puts a middleware beside one of Rails' own and mixes a module into
//! `ActionDispatch::Request`, and whose table a module's body fills row by row (rack-user_agent and its woothee).

use super::emit_and_run::{self, Overlay};

const GEM: &str = "vendor/bundle/ruby/3.4.0/gems/rack-desk_kind-1.0/lib";

pub fn app() -> Overlay {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n",
        )
        .write("Gemfile.lock", LOCK)
        .write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n")
        .write(&format!("{GEM}/{}", FILES[0].0), FILES[0].1)
        .write(&format!("{GEM}/{}", FILES[1].0), FILES[1].1)
        .write(&format!("{GEM}/{}", FILES[2].0), FILES[2].1)
        .write(&format!("{GEM}/{}", FILES[3].0), FILES[3].1)
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write("app/controllers/desks_controller.rb", DESKS)
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/desk\", to: \"desks#show\"\nend\n",
        )
}

/// The gem's files, under its `lib/`.
pub const FILES: [(&str, &str); 4] = [
    ("rack/desk_kind.rb", ENTRY),
    ("rack/desk_kind/table.rb", TABLE),
    ("rack/desk_kind/reader.rb", READER),
    ("rack/desk_kind/railtie.rb", RAILTIE),
];

/// The `User-Agent` sent, and what `/desk` answers.
pub const ANSWERS: [(&str, &str); 3] = [
    ("Oak 2", "Oak,wood,2,true"),
    ("Tin", "Tin,metal,,false"),
    ("Glass 3", "UNKNOWN,UNKNOWN,,false"),
];

const LOCK: &str = "GEM\n  remote: https://rubygems.org/\n  specs:\n    rack (3.2.6)\n    rack-desk_kind (1.0)\n      rack (>= 1.5)\n    rails (8.1.4)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  rack-desk_kind\n  rails\n";

const ENTRY: &str = r##"require "rack/desk_kind/table"
require "rack/desk_kind/reader"
require "rack/desk_kind/railtie" if defined?(Rails::Railtie)

module Rack
  class DeskKind
    def initialize(app, options = {})
      @app = app
    end

    def call(env)
      env["rack.desk_kind"] = Table.parse(env["HTTP_USER_AGENT"] || "")
      @app.call(env)
    end
  end
end
"##;

const TABLE: &str = r##"module Rack
  class DeskKind
    module Table
      UNKNOWN = { name: "UNKNOWN", kind: "UNKNOWN" }.freeze
      ROWS = {}

      # Oak
      row = { label: "Oak", name: "Oak" }
      row[:kind] = "wood"
      ROWS[row[:label]] = row
      row = { label: "Tin", name: "Tin", kind: "tin" }
      row[:kind] = "metal"
      ROWS[row[:label]] = row
      ROWS.freeze

      def self.size = ROWS.size

      def self.parse(text)
        name, version = text.split(" ")
        found = ROWS[name]
        return UNKNOWN unless found
        found.merge(version: version)
      end
    end
  end
end
"##;

const READER: &str = r##"module Rack
  class DeskKind
    module Reader
      def desk_name
        desk_kind_result[:name]
      end

      def desk_material
        desk_kind_result[:kind]
      end

      def desk_version
        desk_kind_result[:version]
      end

      def wooden_desk?
        desk_material == "wood" && !user_agent.nil?
      end

      private

      def desk_kind_result
        env["rack.desk_kind"] || {}
      end
    end
  end
end
"##;

const RAILTIE: &str = r##"module Rack
  class DeskKind
    class Railtie < ::Rails::Railtie
      initializer "rack-desk_kind.configure" do |app|
        app.config.middleware.insert_after(Rack::Head, Rack::DeskKind)

        ActiveSupport.on_load(:action_controller) do
          ActionDispatch::Request.class_eval do
            include Rack::DeskKind::Reader
          end
        end
      end
    end
  end
end
"##;

const DESKS: &str = r##"class DesksController < ApplicationController
  def show
    parts = [request.desk_name, request.desk_material, request.desk_version, request.wooden_desk?]
    render plain: parts.join(",")
  end
end
"##;
