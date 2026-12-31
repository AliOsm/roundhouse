use super::model_method_gaps_app::{TEST, app};
use roundhouse::project::BuildTarget;

#[test]
fn a_model_answers_what_rails_gives_it() {
    app().run_test(TEST).assert_passes();
}

/// What the dropped parts of Active Model would answer is not there.
#[test]
fn a_call_of_a_part_left_out_is_reported() {
    for call in ["serializable_hash", "define_model_callbacks(:save)"] {
        let controller = format!(
            "class CardsController < ApplicationController\n  def index\n    CardSearch.new(reader: \"a\").{call}\n    CardForm.new(reader: \"a\").{call}\n    head :ok\n  end\nend\n"
        );
        let (_emitted, errors) = app()
            .write("app/controllers/cards_controller.rb", &controller)
            .emit(BuildTarget::Ruby);
        let name = call.split('(').next().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.contains(&format!("CardSearch#{name}")))
                && errors
                    .iter()
                    .any(|e| e.contains(&format!("CardForm#{name}"))),
            "{call}: {errors:?}"
        );
    }
}
