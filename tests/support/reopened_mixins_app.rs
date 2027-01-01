//! A class opened twice, each opening including a module of its own (google-apis' generated classes and their
//! representations). Run on Rails 8.1.4 too.

use super::emit_and_run;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::empty_app()
        .write(
            "db/schema.rb",
            "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n",
        )
        .write(
            "app/controllers/application_controller.rb",
            "class ApplicationController < ActionController::Base\nend\n",
        )
        .write(
            "app/models/application_record.rb",
            "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
        )
        .write(
            "app/services/hashed.rb",
            "module Hashed\n  def hashed = { size: size, kind: kind }\nend\n",
        )
        .write("app/services/printed.rb", PRINTED)
        .write("app/services/room.rb", ROOM)
        .write(
            "app/services/room_maker.rb",
            "class RoomMaker\n  def room(size) = Room.new(size: size, kind: \"quiet\")\nend\n",
        )
        .write(
            "config/routes.rb",
            "Rails.application.routes.draw do\nend\n",
        )
        .write("test/models/room_test.rb", TEST)
}

const PRINTED: &str = r##"module Printed
  def self.included(base)
    base.extend(ClassMethods)
  end

  module ClassMethods
    def sizes = [1, 2]
  end

  def printed = "#{kind}:#{size}"
end
"##;

const ROOM: &str = r##"class Room
  include Hashed
  attr_accessor :size, :kind

  def initialize(**args)
    update!(**args)
  end

  def update!(**args)
    @size = args[:size] if args.key?(:size)
    @kind = args[:kind] if args.key?(:kind)
  end
end

class Room
  include Printed
end
"##;

const TEST: &str = r##"require "test_helper"

class RoomTest < ActiveSupport::TestCase
  test "both openings' modules answer" do
    room = RoomMaker.new.room(3)
    assert_equal [{ size: 3, kind: "quiet" }, "quiet:3", [1, 2]], [room.hashed, room.printed, Room.sizes]
    room.update!(size: 4)
    assert_equal "quiet:4", room.printed
  end
end
"##;
