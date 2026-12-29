use super::partial_name_local_app::{SCRIPT, app};

#[test]
fn a_partial_named_by_its_caller_is_rendered() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("partial name passed"), "{}", run.stdout);
}

/// One caller that works the name out leaves the render as it was.
#[test]
fn a_name_that_a_caller_works_out_stays_reported() {
    let (_emitted, errors) = app()
        .write("app/views/articles/_keyed.html.erb", "<%= render \"shared/box\", top: \"desk/#{article.title}\", title: \"k\" %>")
        .write("app/views/articles/index.html.erb", "<% @articles.each do |article| %><%= render \"keyed\", article: article %><% end %>")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.iter().any(|e| e.contains("render of an object")), "{errors:?}");
}
