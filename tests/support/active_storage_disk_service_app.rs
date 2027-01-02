//! Shared app and contract assertions for `ActiveStorage::Service::DiskService`,
//! exercised on CRuby in `emit_and_run::active_storage_disk_service` and natively
//! on Spinel in `spinel_toolchain::active_storage_disk_service`.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .write("config/storage.yml", STORAGE_YML)
        .write("config/environments/test.rb", TEST_ENV)
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write("app/models/disk_service_probe.rb", PROBE_MODEL)
}

const SCHEMA: &str = r##"ActiveRecord::Schema[8.1].define(version: 1) do
  create_table "active_storage_blobs", force: :cascade do |t|
    t.string "key", null: false
    t.string "filename", null: false
    t.string "content_type"
    t.text "metadata"
    t.string "service_name", null: false
    t.bigint "byte_size", null: false
    t.string "checksum"
    t.datetime "created_at", null: false
  end

  create_table "active_storage_attachments", force: :cascade do |t|
    t.string "name", null: false
    t.string "record_type", null: false
    t.bigint "record_id", null: false
    t.bigint "blob_id", null: false
    t.datetime "created_at", null: false
  end
end
"##;

const STORAGE_YML: &str = r##"test:
  service: Disk
  root: <%= Rails.root.join("storage/configured_test") %>
"##;

const TEST_ENV: &str = r##"Rails.application.configure do
  config.active_storage.service = :test
end
"##;

const PROBE_MODEL: &str = r##"class DiskServiceProbe
  def self.superclass_is_service?
    ActiveStorage::Service::DiskService.superclass == ActiveStorage::Service
  end

  def self.blob_service_is_disk?(blob)
    blob.service.is_a?(ActiveStorage::Service::DiskService)
  end

  def self.blob_disk_root(blob)
    service = blob.service
    if service.is_a?(ActiveStorage::Service::DiskService)
      service.root
    else
      ""
    end
  end

  def self.blob_disk_public?(blob)
    service = blob.service
    if service.is_a?(ActiveStorage::Service::DiskService)
      service.public?
    else
      false
    end
  end

  def self.blob_disk_path(blob)
    service = blob.service
    if service.is_a?(ActiveStorage::Service::DiskService)
      service.path_for(blob.key)
    else
      ""
    end
  end

  def self.make_custom_service(dir)
    ActiveStorage::Service::DiskService.new(root: dir, public: true, name: :local)
  end

  def self.make_joined_service
    ActiveStorage::Service::DiskService.new(root: Rails.root.join("storage", "custom_disk_join"))
  end

  def self.assign_string_root(service, value)
    service.root = value
  end

  def self.assign_path_root(service, path)
    service.root = path
    service.root
  end

  def self.exercise_typing
    blob = ActiveStorage::Blob.create_and_upload!("typed", "typed.txt", "text/plain")
    _ = blob_service_is_disk?(blob)
    _ = blob_disk_root(blob)
    _ = blob_disk_public?(blob)
    _ = blob_disk_path(blob)
    custom = make_custom_service("storage/typed_custom")
    _ = assign_string_root(custom, "storage/typed_mutated")
    _ = assign_path_root(custom, Rails.root.join("storage", "typed_joined"))
    _ = assign_string_root(custom, nil)
    _ = make_joined_service
    superclass_is_service?
  end
end
"##;

pub const ASSERTIONS: &str = r##"
raise "DiskService superclass" unless ActiveStorage::Service::DiskService.superclass == ActiveStorage::Service
raise "probe superclass" unless DiskServiceProbe.superclass_is_service?

default_service = ActiveStorage::Blob.service
raise "Blob.service is_a? DiskService" unless default_service.is_a?(ActiveStorage::Service::DiskService)
raise "Blob.service is_a? Service" unless default_service.is_a?(ActiveStorage::Service)
raise "Blob.service singleton memoization" unless default_service.equal?(ActiveStorage::Blob.service)
raise "Blob.service root from storage.yml: #{default_service.root.inspect}" unless default_service.root == "storage/configured_test"
raise "Blob.service public? default" unless default_service.public? == false

blob = ActiveStorage::Blob.create_and_upload!("hello disk", "greeting.txt", "text/plain")
raise "blob.service singleton" unless blob.service.equal?(default_service)
raise "blob.service is_a? DiskService" unless DiskServiceProbe.blob_service_is_disk?(blob)
raise "blob_disk_root" unless DiskServiceProbe.blob_disk_root(blob) == "storage/configured_test"
raise "blob_disk_public?" unless DiskServiceProbe.blob_disk_public?(blob) == false

blob_path = DiskServiceProbe.blob_disk_path(blob)
raise "blob path missing on disk: #{blob_path}" unless File.exist?(blob_path)
raise "blob path size: #{File.size(blob_path)}" unless File.size(blob_path) == 10
raise "blob path layout: #{blob_path}" unless blob_path == "storage/configured_test/" + blob.key[0, 2].to_s + "/" + blob.key[2, 2].to_s + "/" + blob.key

custom = DiskServiceProbe.make_custom_service("storage/custom_disk_run")
raise "custom is_a? DiskService" unless custom.is_a?(ActiveStorage::Service::DiskService)
raise "custom is_a? Service" unless custom.is_a?(ActiveStorage::Service)
raise "custom root: #{custom.root.inspect}" unless custom.root == "storage/custom_disk_run"
raise "custom public?" unless custom.public? == true

custom_key = "ab" + "cd" + "customkey1"
custom.upload(custom_key, "payload-bytes")
raise "custom exist? after upload" unless custom.exist?(custom_key)
raise "custom download" unless custom.download(custom_key) == "payload-bytes"
custom_path = custom.path_for(custom_key)
raise "custom path: #{custom_path}" unless custom_path == "storage/custom_disk_run/ab/cd/abcdcustomkey1"
raise "custom file size: #{File.size(custom_path)}" unless File.size(custom_path) == 13
custom.delete(custom_key)
raise "custom exist? after delete" if custom.exist?(custom_key)

default_pub = ActiveStorage::Service::DiskService.new(root: "storage/default_pub")
raise "default public? should be false" unless default_pub.public? == false
coerced_true = ActiveStorage::Service::DiskService.new(root: "storage/coerced_pub", public: "yes")
raise "truthy public? should coerce to true" unless coerced_true.public? == true
coerced_false = ActiveStorage::Service::DiskService.new(root: "storage/coerced_nil", public: nil)
raise "nil public? should coerce to false" unless coerced_false.public? == false

joined = DiskServiceProbe.make_joined_service
expected_joined_root = Rails.root.join("storage", "custom_disk_join").to_s
raise "joined root must be String: #{joined.root.class}" unless joined.root.is_a?(String)
raise "joined root value: #{joined.root.inspect} vs #{expected_joined_root.inspect}" unless joined.root == expected_joined_root
raise "joined public?" unless joined.public? == false

join_key = "ef" + "gh" + "joinkey1"
expected_join_path = expected_joined_root + "/ef/gh/efghjoinkey1"
raise "joined path_for: #{joined.path_for(join_key).inspect}" unless joined.path_for(join_key) == expected_join_path
joined.upload(join_key, "join-bytes")
raise "joined exist? after upload" unless joined.exist?(join_key)
raise "joined file on disk" unless File.exist?(expected_join_path)
raise "joined download" unless joined.download(join_key) == "join-bytes"
joined.delete(join_key)
raise "joined exist? after delete" if joined.exist?(join_key)

assigned_str = DiskServiceProbe.assign_string_root(custom, "storage/mutated_disk")
raise "root= string return: #{assigned_str.inspect}" unless assigned_str == "storage/mutated_disk"
raise "root after string assign: #{custom.root.inspect}" unless custom.root == "storage/mutated_disk"

mutated_join = Rails.root.join("storage", "mutated_join_disk")
after_join = DiskServiceProbe.assign_path_root(custom, mutated_join)
raise "root after AppPath assign type: #{after_join.class}" unless after_join.is_a?(String)
raise "root after AppPath assign value: #{after_join.inspect}" unless after_join == mutated_join.to_s
raise "custom.root after AppPath assign: #{custom.root.inspect}" unless custom.root == mutated_join.to_s

assigned_nil = DiskServiceProbe.assign_string_root(custom, nil)
raise "root= nil return: #{assigned_nil.inspect}" unless assigned_nil.nil?
raise "root fallback to super: #{custom.root.inspect}" unless custom.root == "storage/configured_test"

puts "active_storage disk service passed"
"##;

pub const MISSING_ROOT_PROBE: &str = r##"
begin
  ActiveStorage::Service::DiskService.new
  puts "missing_kw:accepted"
rescue ArgumentError => e
  puts "missing_kw:rescued=#{e.message}"
end
"##;
