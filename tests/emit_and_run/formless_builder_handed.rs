use super::formless_builder_handed_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_builder_outside_a_form_reaches_the_partials_it_is_handed_to() {
    app().run_test(TEST).assert_passes();
    let (_emitted, errors) = app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}

/// The partial's fields are written once, for a record: Rails writes them for nil too, without values.
#[test]
fn a_nil_record_handed_on_raises_and_says_why() {
    let page = "<%= fields_for :spare, Card.find_by(tag1: \"none\") do |f| %><%= render \"loans/card\", f: f, title: \"T\" %><% end %>";
    let test = "require \"test_helper\"\n\nclass LoansControllerTest < ActionDispatch::IntegrationTest\n  test \"nil\" do\n    error = assert_raises(StandardError) { get \"/loans/new\" }\n    assert_includes error.message, \"needs a record and got nil\"\n  end\nend\n";
    app().write("app/views/loans/new.html.erb", page).write(TEST, test).run_test(TEST).assert_passes();
}

/// The builder is typed, so a method it has no lowering for is reported, as a form's is.
#[test]
fn a_method_with_no_lowering_is_reported() {
    let page = "<%= fields_for :card, @card do |f| %><%= f.date_select :late %><% end %>";
    let (_emitted, errors) = app().write("app/views/loans/new.html.erb", page).emit(BuildTarget::Spinel);
    assert!(errors.iter().any(|e| e.contains("date_select")), "{errors:?}");
}

/// Nil is stopped where it is handed on, not in a branch that hands nothing; and an inner builder of the same name is
/// not the outer one.
#[test]
fn a_nil_record_not_handed_on_writes_its_fields() {
    let page = "<%= fields_for :spare, Card.find_by(tag1: \"none\") do |f| %><% if f.object %><%= render \"loans/card\", f: f, title: \"T\" %><% else %><p><%= f.text_field :tag1 %></p><% end %><% end %><%= fields_for :outer, Card.find_by(tag1: \"none\") do |f| %><%= fields_for @card do |f| %><%= render \"loans/card\", f: f, title: \"I\" %><% end %><% end %>";
    let test = "require \"test_helper\"\n\nclass LoansControllerTest < ActionDispatch::IntegrationTest\n  test \"nil\" do\n    get \"/loans/new\"\n    assert_response :success\n    assert_equal %w[spare[tag1] card[tag1]], response.body.scan(/<input[^>]*type=\"text\"[^>]*>/).map { |tag| tag[/name=\"([^\"]*)\"/, 1] }\n  end\nend\n";
    let over = || app().write("app/views/loans/new.html.erb", page).write(TEST, test);
    over().run_test(TEST).assert_passes();
    let (_emitted, errors) = over().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:?}");
}

/// Two callers of one partial, one of which does not know its record's class, and one inside a form with a namespace.
#[test]
fn callers_that_know_less_of_the_record_share_the_partial() {
    let page = "<%= form_with(model: @card, url: \"/x\", namespace: :edit) do |form| %><%= fields_for :card, @card do |f| %><%= render \"loans/card\", f: f, title: \"A\" %><% end %><% end %><% [@card].each do |card| %><%= fields_for \"b[#{card.id}]\", instance_variable_get(:@card) do |f| %><%= render \"loans/card\", f: f, title: \"B\" %><% end %><% end %>";
    let (_emitted, errors) = app().write("app/views/loans/new.html.erb", page).emit(BuildTarget::Spinel);
    assert!(!errors.iter().any(|e| e.contains("bind it differently")), "{errors:?}");
}

/// An outer builder handed on beside the nil record of an inner one, whose own builder is not.
#[test]
fn a_nil_record_itself_may_be_handed_on() {
    let page = "<%= fields_for :card, @card do |g| %><%= fields_for :spare, Card.find_by(tag1: \"none\") do |f| %><%= render \"loans/card\", f: g, title: f.object.inspect %><% end %><% end %>";
    let test = "require \"test_helper\"\n\nclass LoansControllerTest < ActionDispatch::IntegrationTest\n  test \"nil\" do\n    get \"/loans/new\"\n    assert_response :success\n    assert_includes response.body, %(<label for=\"card_tag1\">nil</label>)\n  end\nend\n";
    app().write("app/views/loans/new.html.erb", page).write(TEST, test).run_test(TEST).assert_passes();
}
