//! `reopened_mixins_app` on Spinel.

use super::reopened_mixins_app::app;

#[test]
#[ignore = "requires the Spinel toolchain, run in its CI lane"]
fn a_class_opened_twice_with_a_module_each_is_constructed_by_keywords_on_spinel() {
    app()
        .run_spinel("room = RoomMaker.new.room(3)\nputs [room.hashed[:size], room.hashed[:kind], room.printed, Room.sizes].inspect\nroom.update!(size: 4)\nraise room.printed unless room.printed == \"quiet:4\"\n")
        .assert_passes();
}
