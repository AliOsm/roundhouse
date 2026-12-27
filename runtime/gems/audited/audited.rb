# frozen_string_literal: true

# What audited 5.8 keeps for the running request: who acts, and which tables are not audited just now. The rows are written
# by the models (`src/ingest/audited.rs`).
module Audited
  @auditing_enabled = true

  def self.auditing_enabled = @auditing_enabled

  def self.auditing_enabled=(value)
    @auditing_enabled = value
  end

  def self.audited_user = Thread.current[:audited_user]

  def self.audited_user=(user)
    Thread.current[:audited_user] = user
  end

  # The tables a block switched, and to what.
  def self.switches = Thread.current[:audited_switches] ||= {}

  def self.auditing?(table) = @auditing_enabled && table_audited?(table)

  def self.table_audited?(table) = switches.fetch(table, true)

  def self.switched(table, value)
    before = table_audited?(table)
    switches[table] = value
    yield
  ensure
    switches[table] = before
  end

  # As the gem's Sweeper: asked of the controller only when an audit is written.
  def self.current_user
    user = audited_user
    return user unless user.nil?

    controller = ActionController::Current.controller
    controller.nil? ? nil : controller.__audited_user
  end

  def self.request_uuid
    request = ActionController::Current.request
    request.nil? ? nil : request.uuid
  end

  def self.remote_address
    request = ActionController::Current.request
    request.nil? ? nil : request.remote_ip
  end
end

module ActionController
  class Base
    # A controller with the app's `current_user` answers it (`src/ingest/audited.rs`).
    def __audited_user = nil
  end
end
