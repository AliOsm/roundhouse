//! End-to-end CRuby & schema/lowering regressions for:
//! 1. `ActionController::Base#view_context` delegating to registered app helper
//!    modules, controller `helper_method`s, `ActionView::ViewHelpers`, and
//!    `RouteHelpers`, plus `ActionView::OutputBuffer#with_buffer`,
//!    `ActiveSupport::SafeBuffer#with_buffer`, and
//!    `ActionView::Base.annotate_rendered_view_with_filenames`.
//! 2. Non-PK `t.serial` / `t.bigserial` schema columns (PostgreSQL DDL +
//!    `DEFAULT`/`RETURNING` insert and SQLite/CRuby runtime `nil`-until-saved).
//! 3. Inherited `def self.model_name` on abstract/parent models not shadowed by
//!    synthesized `model_name` on concrete subclasses.
//! 4. `RequestDispatch` returning a real `ActionResponse` when middleware
//!    catches a non-local throw (e.g. `throw(:warden)`) inside `run_controller`.
//! 5. `ActiveRecord::Relation#order` accepting `NULLS FIRST` / `NULLS LAST`.
//! 6. `Arel::Attribute#lower` (`LOWER(table.col)`).
//! 7. `ActiveSupport::Notifications::Subscriber#notify` supporting non-Proc
//!    callable subscriber objects (1-arg Event and 5-arg callbacks).

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

use std::process::Command;

use roundhouse::emit::shared::schema_sql::{Dialect, render_schema_statements_for};
use roundhouse::project::BuildTarget;
use roundhouse::schema::generated::GeneratedExpressionDialect;

#[test]
fn serial_and_bigserial_non_pk_columns_ingest_and_render_ddl() {
    let schema_rb = br#"
ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "tickets", force: :cascade do |t|
    t.bigserial "protocol", null: false
    t.serial "batch_seq", null: false
    t.string "title", null: false
  end
end
"#;
    let schema = roundhouse::ingest::schema::ingest_schema_with_generated_expression_dialect(
        schema_rb,
        "db/schema.rb",
        GeneratedExpressionDialect::OtherDatabase,
    )
    .expect("schema ingest");
    let table = schema.tables.get(&roundhouse::ident::Symbol::from("tickets")).expect("tickets");
    let protocol = table.columns.iter().find(|c| c.name.as_str() == "protocol").expect("protocol");
    let batch_seq = table.columns.iter().find(|c| c.name.as_str() == "batch_seq").expect("batch_seq");
    assert!(protocol.serial, "protocol should be marked serial");
    assert_eq!(protocol.col_type, roundhouse::schema::ColumnType::BigInt);
    assert!(batch_seq.serial, "batch_seq should be marked serial");
    assert_eq!(batch_seq.col_type, roundhouse::schema::ColumnType::Integer);

    let pg_ddl = render_schema_statements_for(&schema, Dialect::Postgres)
        .expect("pg ddl")
        .join("\n");
    assert!(
        pg_ddl.contains("\"protocol\" bigserial NOT NULL"),
        "expected bigserial in PostgreSQL DDL:\n{pg_ddl}"
    );
    assert!(
        pg_ddl.contains("\"batch_seq\" serial NOT NULL"),
        "expected serial in PostgreSQL DDL:\n{pg_ddl}"
    );

    let sqlite_ddl = render_schema_statements_for(&schema, Dialect::Sqlite)
        .expect("sqlite ddl")
        .join("\n");
    assert!(
        sqlite_ddl.contains("protocol INTEGER NOT NULL"),
        "expected INTEGER in SQLite DDL:\n{sqlite_ddl}"
    );
}

#[test]
fn cruby_view_context_bigserial_model_name_order_nulls_arel_lower_and_notifications() {
    let (emitted, errors) = emit_and_run::empty_app()
        .write(
            "config/routes.rb",
            r#"Rails.application.routes.draw do
  get "/dashboard", to: "dashboards#show", as: :dashboard
  get "/guarded", to: "dashboards#guarded"
end
"#,
        )
        .write(
            "db/schema.rb",
            r#"ActiveRecord::Schema[8.1].define(version: 2026_01_01_000001) do
  create_table "items", force: :cascade do |t|
    t.bigserial "protocol", null: false
    t.string "code", null: false
    t.integer "priority"
    t.timestamps
  end
end
"#,
        )
        .write(
            "app/models/application_record.rb",
            r#"class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class

  def self.model_name
    short = name.demodulize
    key = short.underscore
    @model_name ||= ActiveModel::Name.new(short, short, key, key, key.pluralize, key)
  end
end
"#,
        )
        .write(
            "app/models/catalog/item.rb",
            r#"module Catalog
  class Item < ApplicationRecord
    self.table_name = "items"

    before_validation :assign_protocol, on: :create
    validates :protocol, presence: true
    validates :code, presence: true

    def self.next_protocol
      (maximum(:protocol) || 0) + 1
    end

    private

    def assign_protocol
      self.protocol ||= self.class.next_protocol
    end
  end
end
"#,
        )
        .write(
            "app/helpers/navigation_helper.rb",
            r##"module NavigationHelper
  def current_nav_key
    "nav:#{controller_path}:#{action_name}"
  end
end
"##,
        )
        .write(
            "app/controllers/application_controller.rb",
            r#"class ApplicationController < ActionController::Base
  helper_method :current_badge

  private

  def current_badge
    "badge-ok"
  end
end
"#,
        )
        .write(
            "app/controllers/dashboards_controller.rb",
            r##"class DashboardsController < ApplicationController
  def show
    vc = view_context
    render plain: "#{vc.current_nav_key}|#{vc.current_badge}|#{vc.dashboard_path}|#{vc.controller.equal?(self)}"
  end

  def guarded
    throw(:warden, scope: :user)
  end
end
"##,
        )
        .write(
            "test/controllers/dashboards_controller_test.rb",
            r##"require "test_helper"

class DashboardsControllerTest < ActionDispatch::IntegrationTest
  test "view_context delegates app helpers, private helper_methods, and route helpers" do
    get "/dashboard"
    assert_response :success
    assert_equal "nav:dashboards:show|badge-ok|/dashboard|true", response.body

    vc = DashboardsController.new.view_context
    assert_equal true, vc.respond_to?(:current_nav_key)
    assert_equal true, vc.respond_to?(:current_badge)
    assert_equal "badge-ok", vc.current_badge

    buf = vc.output_buffer
    buf << "outer"
    inner = buf.with_buffer { buf << "inner" }
    assert_equal "inner", inner.to_s
    assert_equal "outer", buf.to_s

    safe = ActiveSupport::SafeBuffer.new("before")
    captured = safe.with_buffer { safe << "<b>x</b>".html_safe }
    assert_equal "<b>x</b>", captured.to_s
    assert_equal "before", safe.to_s
    assert_equal false, ActionView::Base.annotate_rendered_view_with_filenames
  end

  test "middleware throw inside controller returns Rack response instead of nil" do
    warden_catcher = lambda do |env, &inner|
      caught = catch(:warden) do
        return inner.call(env)
      end
      [302, { "Location" => "/sign_in", "Content-Type" => "text/plain" }, ["redirected:#{caught[:scope]}"]]
    end
    GemMiddleware.stub(:around, warden_catcher) do
      get "/guarded"
      assert_equal 302, response.status
      assert_equal true, response.redirect?
      assert_equal "/sign_in", response.location
      assert_equal "redirected:user", response.body
    end
  end

  test "bigserial protocol, ancestor model_name, order NULLS LAST, arel lower, and callable subscriber" do
    # Inherited ApplicationRecord.model_name is not shadowed on namespaced subclass.
    assert_equal "Item", Catalog::Item.model_name.name
    assert_equal "item", Catalog::Item.model_name.param_key
    assert_equal "items", Catalog::Item.model_name.route_key

    # bigserial starts nil on new record so ||= assigns sequence value.
    fresh = Catalog::Item.new(code: "AbC", priority: 2)
    assert_nil fresh.protocol
    fresh.save!
    assert_equal 1, fresh.protocol

    second = Catalog::Item.create!(code: "xyz", priority: nil)
    assert_equal 2, second.protocol
    third = Catalog::Item.create!(code: "DEF", priority: 5)
    assert_equal 3, third.protocol

    # order_string supports NULLS LAST / NULLS FIRST and still rejects bogus suffixes.
    ordered = Catalog::Item.order("items.priority DESC NULLS LAST").pluck(:code)
    assert_equal %w[DEF AbC xyz], ordered
    ordered_first = Catalog::Item.order("items.priority ASC NULLS FIRST").pluck(:code)
    assert_equal %w[xyz AbC DEF], ordered_first
    assert_raises(ArgumentError) { Catalog::Item.order("items.priority DESC NULLS BOGUS").to_a }

    # Arel::Attribute#lower
    matched = Catalog::Item.where(Catalog::Item.arel_table[:code].lower.eq("abc")).pluck(:code)
    assert_equal %w[AbC], matched

    # ActiveSupport::Notifications::Subscriber#notify accepts non-Proc callables.
    events = []
    single_arg_listener = Class.new do
      def initialize(sink)
        @sink = sink
      end

      def call(event)
        @sink << event.name
      end
    end.new(events)
    five_arg_calls = []
    five_arg_listener = Class.new do
      def initialize(sink)
        @sink = sink
      end

      def call(name, _start, _finish, _id, payload)
        @sink << [name, payload[:tag]]
      end
    end.new(five_arg_calls)

    s1 = ActiveSupport::Notifications.subscribe("custom.wave6", single_arg_listener)
    s2 = ActiveSupport::Notifications.subscribe("custom.wave6", five_arg_listener)
    begin
      ActiveSupport::Notifications.instrument("custom.wave6", tag: "ok") { :done }
    ensure
      ActiveSupport::Notifications.unsubscribe(s1)
      ActiveSupport::Notifications.unsubscribe(s2)
    end
    assert_equal ["custom.wave6"], events
    assert_equal [["custom.wave6", "ok"]], five_arg_calls
  end
end
"##,
        )
        .emit(BuildTarget::Ruby);

    assert!(errors.is_empty(), "unexpected emit errors: {errors:#?}");

    let out = Command::new("ruby")
        .arg("-Itest")
        .arg("test/controllers/dashboards_controller_test.rb")
        .current_dir(&emitted)
        .output()
        .expect("run dashboards_controller_test");
    assert!(
        out.status.success(),
        "dashboards_controller_test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
