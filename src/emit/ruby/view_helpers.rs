//! Action View's helpers as the emitted program has them, one row each: what the helper answers, and what a call of it
//! with no receiver becomes in a helper or model body, which the view classifier never reaches.
//!
//! The rows also hold the names the lowerings write (`link_to_raw`, `tag_html`), which no app calls.

struct ViewHelper {
    answers: Answers,
    bare: Bare,
}

#[derive(Clone, Copy, PartialEq)]
enum Answers {
    /// A safe buffer: an element, or `<option>`s.
    Element,
    /// Other text Rails marks safe.
    Markup,
    // Not "text": `audio_tag`'s element is safe on Rails too, which the overlay that answers it marks at run time.
    Unmarked,
}

#[derive(Clone, Copy, PartialEq)]
enum Bare {
    /// `ActionView::ViewHelpers.<name>`, wherever it is written.
    Grounded,
    /// The runtime's name for it, in a view context alone.
    InView(&'static str, Runtime),
    /// Nothing: an app's bare call of the name is not this helper, or the lowerings have handled it.
    Kept,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Runtime {
    Shared,
    /// The CRuby overlay's `action_view_text_helpers_cruby.rb`.
    Overlay,
    /// A name the analyzer types that nothing answers yet: reported.
    None,
}

fn view_helper(name: &str) -> Option<ViewHelper> {
    use Answers::{Element, Markup, Unmarked};
    use Bare::{Grounded, InView, Kept};
    use Runtime::{None as Unanswered, Overlay, Shared};
    let (answers, bare) = match name {
        "raw" | "content_tag" | "link_to" | "link_to_if" | "mail_to" | "image_tag" | "favicon_link_tag" => (Element, Grounded),
        "javascript_include_tag" | "javascript_tag" => (Element, Grounded),
        // Not left to the walker, which inlines only the `form_with` a template writes.
        "form_with" | "form_tag" => (Element, Grounded),
        "label_tag" | "submit_tag" | "hidden_field_tag" | "check_box_tag" | "radio_button_tag" | "text_area_tag" | "select_tag" => {
            (Element, Grounded)
        }
        "text_field_tag" | "password_field_tag" | "file_field_tag" | "email_field_tag" | "number_field_tag" | "search_field_tag"
        | "telephone_field_tag" | "tel_field_tag" | "url_field_tag" | "date_field_tag" | "time_field_tag"
        | "datetime_local_field_tag" | "month_field_tag" | "week_field_tag" | "color_field_tag" | "range_field_tag" => (Element, Grounded),
        "options_for_select" | "grouped_options_for_select" | "options_from_collection_for_select" => (Element, Grounded),
        "button_to" | "button_tag" => (Element, Kept),
        "link_to_raw" | "button_to_raw" | "content_tag_html" | "select_tag_html" => (Element, Kept),
        "field_set_tag" => (Element, InView("field_set_tag", Overlay)),
        "time_zone_options_for_select" => (Element, InView("", Unanswered)),

        // Not only in views: a model may include `ActionView::Helpers::SanitizeHelper` and call them on its attributes.
        "sanitize" | "strip_tags" | "auto_link" => (Markup, Grounded),
        // Not `simple_format`: the shared one is the template lowering's, with the wrapper's tag second.
        "simple_format" => (Markup, InView("simple_format_text", Overlay)),
        "highlight" => (Markup, InView("highlight", Overlay)),
        "escape_once" => (Markup, InView("escape_once", Shared)),
        "cdata_section" => (Markup, InView("cdata_section", Shared)),
        "tag" | "html_escape" | "csrf_meta_tags" | "csp_meta_tag" | "javascript_importmap_tags" | "turbo_stream_from" => (Markup, Kept),
        "sanitize_with" | "sanitize_allowing" | "sanitize_action_text_content" => (Markup, Kept),
        "tag_html" | "content_tag_pre" | "time_select_html" | "date_select_html" | "image_tag_around" | "button_to_html" => (Markup, Kept),
        "render_yield" | "get_yield" | "get_slot" => (Markup, Kept),

        "h" | "safe_join" | "capture" | "concat" | "content_for?" => (Unmarked, Grounded),
        // Not only in views: `include ActionView::RecordIdentifier` brings the two into models and broadcasters.
        "dom_id" | "dom_class" => (Unmarked, Grounded),
        // An app helper's own `asset_url` still wins: the helper index is asked first.
        "asset_path" | "asset_url" | "image_path" | "image_url" | "path_to_javascript" | "javascript_path" => (Unmarked, Grounded),
        "url_for" | "polymorphic_url" | "current_page?" => (Unmarked, Grounded),
        // pagy9.rb's `Pagy::Frontend#pagy_url_for`, shipped only for an app locking a pagy before 43.
        "pagy_url_for" => (Unmarked, Grounded),
        "number_with_precision" | "number_with_delimiter" | "number_to_currency" | "number_to_human" | "number_to_human_size"
        | "number_to_percentage" | "number_to_phone" => (Unmarked, Grounded),
        "time_ago_in_words" | "distance_of_time_in_words" | "distance_of_time_in_words_to_now" | "l" | "localize" => (Unmarked, Grounded),
        "class_names" | "token_list" => (Unmarked, Grounded),
        "fragment_name_with_digest" | "content_security_policy_nonce" | "turbo_frame_request?" | "turbo_frame_request_id" => {
            (Unmarked, Grounded)
        }
        "truncate" => (Unmarked, InView("truncate", Shared)),
        "word_wrap" => (Unmarked, InView("word_wrap", Shared)),
        "escape_javascript" | "j" => (Unmarked, InView("escape_javascript", Shared)),
        "html_escape_once" => (Unmarked, InView("escape_once", Shared)),
        "json_escape" => (Unmarked, InView("json_escape", Shared)),
        "stylesheet_path" => (Unmarked, InView("stylesheet_href", Shared)),
        "excerpt" => (Unmarked, InView("excerpt", Overlay)),
        "cycle" => (Unmarked, InView("cycle", Overlay)),
        "current_cycle" => (Unmarked, InView("current_cycle", Overlay)),
        "reset_cycle" => (Unmarked, InView("reset_cycle", Overlay)),
        "to_sentence" => (Unmarked, InView("to_sentence", Overlay)),
        "strip_links" => (Unmarked, InView("strip_links", Overlay)),
        "link_to_unless" => (Unmarked, InView("link_to_unless", Overlay)),
        "audio_tag" => (Unmarked, InView("audio_tag", Overlay)),
        "video_tag" => (Unmarked, InView("video_tag", Overlay)),
        "auto_discovery_link_tag" => (Unmarked, InView("auto_discovery_link_tag", Overlay)),
        "option_groups_from_collection_for_select" => (Unmarked, InView("option_groups_from_collection_for_select", Overlay)),
        "action_cable_meta_tag" | "collection_select" | "link_to_unless_current" | "preload_link_tag" | "sanitize_css" => {
            (Unmarked, InView("", Unanswered))
        }
        _ => return None,
    };
    Some(ViewHelper { answers, bare })
}

/// Is a bare call of `name` the runtime's `ActionView::ViewHelpers.<name>`, in a view context or not?
pub(super) fn is_framework_view_helper(name: &str) -> bool {
    view_helper(name).is_some_and(|helper| helper.bare == Bare::Grounded)
}

/// The runtime's name for a helper only a view context calls bare, and which runtime has it.
pub(super) fn text_helper(name: &str) -> Option<(&'static str, Runtime)> {
    match view_helper(name)?.bare {
        Bare::InView(runtime_name, runtime) => Some((runtime_name, runtime)),
        Bare::Grounded | Bare::Kept => None,
    }
}

/// The framework helpers that answer an element (a safe buffer), not text.
pub(crate) fn is_view_helper_element(name: &str) -> bool {
    view_helper(name).is_some_and(|helper| helper.answers == Answers::Element)
}

/// The framework helpers beside the elements whose answer Rails marks safe.
pub(crate) fn is_view_helper_markup(name: &str) -> bool {
    view_helper(name).is_some_and(|helper| helper.answers == Answers::Markup)
}

pub(crate) fn is_view_helper(name: &str) -> bool {
    view_helper(name).is_some()
}
