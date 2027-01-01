//! The Ruby lane of `support/bulk_jobs_and_touch.rs`.

use super::bulk_jobs_and_touch_app::{SCRIPT, app};

#[test]
fn bulk_enqueues_run_no_callback_and_touch_takes_a_time() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("bulk jobs and touches passed"), "{}", run.stdout);
}

#[test]
fn an_apps_own_touch_is_called_as_written() {
    app()
        .edit("app/models/comment.rb", "class Comment < ApplicationRecord\n", "class Comment < ApplicationRecord\n  def touch(name = nil)\n    \"own #{name}\"\n  end\n\n  def reach\n    touch(\"seen_at\")\n  end\n\n")
        .run_ruby("raise Comment.new.reach.inspect unless Comment.new.reach == \"own seen_at\"\n")
        .assert_passes();
}
