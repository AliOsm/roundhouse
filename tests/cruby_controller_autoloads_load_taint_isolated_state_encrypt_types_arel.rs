//! End-to-end CRuby tests for:
//! - Lazy Ruby `autoload` registration for emitted controllers in `boot.rb` (including nested
//!   namespaces) so cross-controller `is_a?(Admin::HealthController)` checks work on CRuby without
//!   eagerly requiring every controller at boot.
//! - Position-aware load-time constant folding before non-declarative top-level statements
//!   (and fail-closed behavior when a non-declarative call runs before the declaration).
//! - `ActiveSupport::IsolatedExecutionState.delete`, `.key?`, and `.clear`.
//! - `serialize :col, coder: CustomCoder, type: Hash|Array` composing with `encrypts :col`.
//! - `attribute :col, :decimal` (and `:integer`/`:boolean`) composing with `encrypts :col`,
//!   including lazy encrypted dirty-tracking baselines.
//! - `IPAddr#include?` accepted by analyzer registry without `Module protocol` refusal.
//! - `ActiveRecord::Base#to_param`, dynamic 1..3-arg `ActiveModel::Name.new`,
//!   `ActionView::Base#output_buffer`, and `Arel::SelectManager` + `Arel::Nodes::{As, In, NotIn, UnionAll, TableAlias}`.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/scratch.rs"]
mod scratch;

use roundhouse::project::BuildTarget;
use std::process::Command;

#[test]
fn cruby_wave5_controller_autoloads_encrypt_types_isolated_state_ipaddr_and_arel() {
    let (emitted, errors) = emit_and_run::empty_app()
        .write(
            "config/routes.rb",
            r#"
Rails.application.routes.draw do
  root to: "items#index"
  namespace :admin do
    get "health", to: "health#show"
    namespace :nested do
      get "ping", to: "pings#show"
    end
  end
end
"#,
        )
        .write(
            "db/schema.rb",
            r#"
ActiveRecord::Schema[8.0].define(version: 2026_01_01_000001) do
  create_table "records", force: :cascade do |t|
    t.string "kind"
    t.text "score"
    t.text "scaled_score"
    t.text "flag"
    t.text "happened_at"
    t.text "payload"
    t.timestamps
  end

  create_table "standalone_items", force: :cascade do |t|
    t.string "name"
    t.timestamps
  end
end
"#,
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
        )
        .write(
            "app/models/payload_coder.rb",
            r#"
module PayloadCoder
  def self.load(raw)
    return nil if raw.nil? || raw.empty?
    JSON.parse(raw)
  end

  def self.dump(value)
    return nil if value.nil?
    JSON.generate(value)
  end
end
"#,
        )
        .write(
            "app/models/record.rb",
            r##"
class Record < ApplicationRecord
  KIND_LABELS = {
    alpha: "alpha",
    beta: "beta"
  }.freeze

  KINDS = KIND_LABELS.values.freeze

  enum :kind, KINDS.index_by(&:itself)

  # Non-pure constant initializer AFTER the enum declaration must not taint
  # earlier load-time folding of `KIND_LABELS` / `KINDS`.
  PREFIX_PATTERN = "#{sanitize_sql_like("rec")}:%".freeze

  attribute :score, :decimal
  attribute :scaled_score, :decimal, precision: 6, scale: 2
  attribute :flag, :boolean
  attribute :happened_at, :datetime
  encrypts :score
  encrypts :scaled_score
  encrypts :flag
  encrypts :happened_at, support_unencrypted_data: true

  serialize :payload, coder: PayloadCoder, type: Hash
  encrypts :payload

  def label_for(k)
    KIND_LABELS[k]
  end

  def self.ip_allowed?(cidr, ip)
    range = IPAddr.new(cidr)
    address = IPAddr.new(ip).native
    range.family == address.family && range.include?(address)
  end

  def self.union_ids_for(ids)
    t = arel_table
    cond = Arel::Nodes::In.new(t[:id], ids).and(t[:id].gt(0))
    part1 = where(cond).select(Arel::Nodes::As.new(Arel::Nodes.build_quoted(1), Arel.sql("bucket")), :id).arel
    part2 = where(Arel::Nodes::NotIn.new(t[:id], [-1])).select(Arel::Nodes::As.new(Arel::Nodes.build_quoted(2), Arel.sql("bucket")), :id).arel
    part3 = where(cond).select(Arel::Nodes::As.new(Arel::Nodes.build_quoted(3), Arel.sql("bucket")), :id).arel
    union = Arel::Nodes::UnionAll.new(Arel::Nodes::UnionAll.new(part1, part2), part3)
    aliased = Arel::Table.new(:u)
    query = Arel::SelectManager.new
      .from(Arel::Nodes::TableAlias.new(Arel::Nodes::Grouping.new(union), "u"))
      .project(aliased[:bucket], aliased[:id])
      .order(aliased[:bucket], aliased[:id])
    connection.select_rows(query)
  end
end
"##,
        )
        .write(
            "app/models/standalone_item.rb",
            "class StandaloneItem < ActiveRecord::Base\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            r#"
class ApplicationController < ActionController::Base
  def exempt_endpoint?
    is_a?(Admin::HealthController) || is_a?(Admin::Nested::PingsController)
  end
end
"#,
        )
        .write(
            "app/controllers/items_controller.rb",
            r##"
class ItemsController < ApplicationController
  def index
    render plain: "exempt=#{exempt_endpoint?}"
  end
end
"##,
        )
        .write(
            "app/controllers/admin/health_controller.rb",
            r##"
module Admin
  class HealthController < ApplicationController
    def show
      render plain: "health=#{exempt_endpoint?}"
    end
  end
end
"##,
        )
        .write(
            "app/controllers/admin/nested/pings_controller.rb",
            r##"
module Admin
  module Nested
    class PingsController < ApplicationController
      def show
        render plain: "ping=#{exempt_endpoint?}"
      end
    end
  end
end
"##,
        )
        .write(
            "test/test_helper.rb",
            "require_relative \"../config/environment\"\nrequire \"rails/test_help\"\n\nclass ActiveSupport::TestCase\nend\n",
        )
        .write(
            "test/models/record_test.rb",
            r#"
require "test_helper"

class RecordTest < ActiveSupport::TestCase
  test "load-time enum before later non-pure constant initializer works" do
    rec = Record.create!(kind: "alpha")
    assert rec.alpha?
    refute rec.beta?
    assert_equal "alpha", rec.label_for(:alpha)
  end

  test "encrypts composes with attribute :decimal and :boolean and lazy dirty baselines" do
    t0 = Time.utc(2026, 1, 2, 12, 30, 0)
    rec = Record.new(kind: "alpha", score: "9.75", scaled_score: "9.756", flag: "true", happened_at: t0)
    assert_equal true, rec.score.finite?
    assert_equal 9.8, rec.score.round(1)
    assert_equal 9.76, rec.scaled_score
    assert_equal true, rec.scaled_score.finite?
    assert_equal true, rec.flag
    assert_equal t0.to_i, rec.happened_at.to_i
    rec.save!

    reloaded = Record.find(rec.id)
    assert_equal 9.75, reloaded.score
    assert_equal 9.76, reloaded.scaled_score
    assert_equal true, reloaded.score.finite?
    assert_equal true, reloaded.flag
    assert_equal t0.to_i, reloaded.happened_at.to_i
    assert_equal false, reloaded.changed?

    # Legacy unencrypted datetime plaintext with explicit offset and date-only text.
    Record.where(id: rec.id).update_all(happened_at: "2026-01-02T12:00:00+05:00")
    assert_equal Time.utc(2026, 1, 2, 7, 0, 0).to_i, Record.find(rec.id).happened_at.to_i
    Record.where(id: rec.id).update_all(happened_at: "2026-01-02")
    assert_equal Time.utc(2026, 1, 2, 0, 0, 0).to_i, Record.find(rec.id).happened_at.to_i
    Record.where(id: rec.id).update_all(happened_at: "not-a-timestamp")
    assert_nil Record.find(rec.id).happened_at
    Record.where(id: rec.id).update_all(happened_at: ActiveSupport.format_db_time(t0))

    reloaded.score = "12.5"
    assert_equal true, reloaded.changed?
    assert_equal [9.75, 12.5], reloaded.changes["score"]
    reloaded.save!

    bad = Record.new(score: Float::NAN)
    assert_equal false, bad.score.finite?

    coerced = Record.new(score: "abc")
    assert_equal 0.0, coerced.score
  end

  test "serialize with custom coder and type: Hash composes with encrypts" do
    blank = Record.create!(kind: "beta")
    reloaded_blank = Record.find(blank.id)
    assert_equal({}, reloaded_blank.payload)

    rec = Record.create!(kind: "alpha", payload: { "role" => "editor", "level" => 2 })
    loaded = Record.find(rec.id)
    assert_equal({ "role" => "editor", "level" => 2 }, loaded.payload)
    assert_equal ["role", "level"], loaded.payload.keys

    loaded.payload["role"] = "admin"
    loaded.save!
    assert_equal "admin", Record.find(rec.id).payload["role"]

    assert_raises(ActiveRecord::SerializationTypeMismatch) do
      rec.payload = "not-a-hash"
    end
  end

  test "IsolatedExecutionState supports delete, key?, and clear with symbol/string separation" do
    ActiveSupport::IsolatedExecutionState.clear
    assert_equal false, ActiveSupport::IsolatedExecutionState.key?(:k)
    ActiveSupport::IsolatedExecutionState[:k] = "sym_val"
    ActiveSupport::IsolatedExecutionState["k"] = "str_val"
    assert_equal true, ActiveSupport::IsolatedExecutionState.key?(:k)
    assert_equal true, ActiveSupport::IsolatedExecutionState.key?("k")
    assert_equal "sym_val", ActiveSupport::IsolatedExecutionState.delete(:k)
    assert_equal false, ActiveSupport::IsolatedExecutionState.key?(:k)
    assert_equal "str_val", ActiveSupport::IsolatedExecutionState["k"]
    ActiveSupport::IsolatedExecutionState.clear
    assert_equal false, ActiveSupport::IsolatedExecutionState.key?("k")
  end

  test "IPAddr#include?, ActiveRecord::Base#to_param, ActiveModel::Name, ActionView::Base#output_buffer, and Arel nodes" do
    assert_equal true, Record.ip_allowed?("10.0.0.0/8", "10.1.2.3")
    assert_equal true, Record.ip_allowed?("10.0.0.0/8", "::ffff:10.1.2.3")
    assert_equal false, Record.ip_allowed?("10.0.0.0/8", "192.168.1.1")

    item = StandaloneItem.new(name: "x")
    assert_nil item.to_param
    unsaved_with_id = StandaloneItem.new(id: 7, name: "y")
    assert_equal "7", unsaved_with_id.to_param
    item.save!
    assert_equal item.id.to_s, item.to_param

    ns = Module.new
    def ns.name; "Billing"; end
    am = ActiveModel::Name.new(StandaloneItem, ns, "Billing::Invoice")
    assert_equal "Billing::Invoice", am.name
    assert_equal "invoice", am.param_key
    assert_equal "invoices", am.route_key
    assert_equal "invoice", am.singular_route_key
    assert_equal :billing_invoice, am.i18n_key.to_s.tr("/", "_").to_sym

    uncountable = ActiveModel::Name.new(StandaloneItem, nil, "Sheep")
    assert_equal "sheep_index", uncountable.route_key
    plural_model = ActiveModel::Name.new(StandaloneItem, nil, "People")
    assert_equal "person", plural_model.singular_route_key

    view = ActionView::Base.new
    assert_equal "", view.output_buffer.to_s
    view.output_buffer = "hello"
    assert_equal "hello", view.output_buffer
    assert_equal [:html], view.lookup_context.vc_requested_details[:formats]

    r1 = Record.create!(kind: "alpha")
    r2 = Record.create!(kind: "beta")
    rows = Record.union_ids_for([r1.id])
    assert_equal [[1, r1.id], [2, r1.id], [2, r2.id], [3, r1.id]], rows

    # Offset-only SelectManager, builder clauses on Relation#arel preserving
    # qualifiers & clauses on `.from(...)`, and parenthesized aliased unions.
    t = Record.arel_table
    skipped = Arel::SelectManager.new(t).project(t[:id]).order(t[:id]).skip(1)
    assert_equal [[r2.id]], Record.connection.select_rows(skipped)
    filtered = Record.select(:id).arel.where(t[:id].eq(r2.id))
    assert_equal [[r2.id]], Record.connection.select_rows(filtered)
    also = Record.select(:id).arel.where(t[:id].eq(r2.id)).project(Arel.sql("7"))
    assert_equal [[r2.id, 7]], Record.connection.select_rows(also)
    replaced_from = Record.where(id: r2.id).select(:id).arel.from(t)
    assert_equal [[r2.id]], Record.connection.select_rows(replaced_from)
    u = Arel::Nodes::UnionAll.new(
      Arel::SelectManager.new(t).project(t[:id]).where(t[:id].eq(r1.id)),
      Arel::SelectManager.new(t).project(t[:id]).where(t[:id].eq(r2.id))
    )
    from_as = Arel::SelectManager.new.from(u.as("u")).project(Arel.sql("id")).order(Arel.sql("id"))
    assert_equal [[r1.id], [r2.id]], Record.connection.select_rows(from_as)
    from_alias = Arel::SelectManager.new.from(Arel::Nodes::TableAlias.new(u, "u")).project(Arel.sql("id")).order(Arel.sql("id"))
    assert_equal [[r1.id], [r2.id]], Record.connection.select_rows(from_alias)
  end
end
"#,
        )
        .write(
            "test/controllers/items_controller_test.rb",
            r#"
require "test_helper"

class ItemsControllerTest < ActionDispatch::IntegrationTest
  test "cross-controller constant references autoload lazily" do
    get "/"
    assert_response :success
    assert_equal "exempt=false", response.body

    get "/admin/health"
    assert_response :success
    assert_equal "health=true", response.body

    get "/admin/nested/ping"
    assert_response :success
    assert_equal "ping=true", response.body
  end
end
"#,
        )
        .emit(BuildTarget::Ruby);

    assert!(errors.is_empty(), "unexpected emit errors: {errors:#?}");

    for test_file in ["test/models/record_test.rb", "test/controllers/items_controller_test.rb"] {
        let out = Command::new("ruby")
            .arg("-Itest")
            .arg(test_file)
            .env("ACTIVE_RECORD_ENCRYPTION_PRIMARY_KEY", "a]test-primary-key-32-bytes-long!!")
            .env("ACTIVE_RECORD_ENCRYPTION_DETERMINISTIC_KEY", "b]test-determ-key-32-bytes-long!!!")
            .env("ACTIVE_RECORD_ENCRYPTION_KEY_DERIVATION_SALT", "c]test-derivation-salt-32-bytes!!!")
            .current_dir(&emitted)
            .output()
            .unwrap_or_else(|e| panic!("run {test_file}: {e}"));
        assert!(
            out.status.success(),
            "{test_file} failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn non_declarative_call_before_enum_still_fails_closed() {
    let dir = scratch::dir("rh-wave5-non-decl-before-enum");
    std::fs::create_dir_all(dir.join("db")).unwrap();
    std::fs::create_dir_all(dir.join("app/models")).unwrap();
    std::fs::write(
        dir.join("db/schema.rb"),
        r#"
ActiveRecord::Schema[8.0].define(version: 2026_01_01_000001) do
  create_table "items", force: :cascade do |t|
    t.string "status"
    t.timestamps
  end
end
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("app/models/application_record.rb"),
        "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\nend\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("app/models/item.rb"),
        r#"
class Item < ApplicationRecord
  STATUS_MAP = { a: "draft", b: "live" }.freeze
  STATUSES = STATUS_MAP.values.freeze

  def self.mutate!
    STATUS_MAP[:a] << "!"
  end

  mutate!

  enum :status, STATUSES.index_by(&:itself)
end
"#,
    )
    .unwrap();

    // Because `mutate!` runs BEFORE `enum`, `STATUSES` must NOT fold as a
    // load-time constant; ingest must refuse the unexpanded `enum`.
    let err = roundhouse::ingest::ingest_app(&dir)
        .expect_err("expected ingest error when non-declarative call precedes enum");
    let msg = format!("{err:?}");
    assert!(
        msg.contains("enum :status"),
        "expected unexpanded enum diagnostic, got: {msg}"
    );
}
