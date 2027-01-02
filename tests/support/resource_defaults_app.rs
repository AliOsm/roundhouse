//! `defaults:` on `resources` and `resource`. The test passes on Rails 8.1.4.

use super::emit_and_run::{Overlay, empty_app};

pub fn app() -> Overlay {
    let mut app = empty_app()
        .write("config/routes.rb", ROUTES)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  def answer\n    respond_to do |format|\n      format.html { render plain: \"html #{params[:kind]}\" }\n      format.json { render json: { kind: params[:kind] } }\n    end\n  end\nend\n")
        .write(TEST, ANSWERS);
    for (file, class, actions) in [
        ("shelves", "Shelves", &["index", "show", "late"][..]),
        ("books", "Books", &["index"]),
        ("desks", "Desks", &["show"]),
        ("pages", "Pages", &["index"]),
    ] {
        let defs: Vec<String> = actions
            .iter()
            .map(|action| format!("  def {action}\n    answer\n  end\n"))
            .collect();
        app = app.write(
            &format!("app/controllers/{file}_controller.rb"),
            &format!(
                "class {class}Controller < ApplicationController\n{}end\n",
                defs.join("\n")
            ),
        );
    }
    app
}

pub const TEST: &str = "test/controllers/shelves_controller_test.rb";

const ROUTES: &str = r##"Rails.application.routes.draw do
  resources :shelves, only: [:index, :show], defaults: { format: :json } do
    get :late, on: :collection
    resources :books, only: :index, defaults: { kind: "b" }
  end
  resource :desk, only: :show, defaults: { format: "json" }
  resources :pages, only: :index
end
"##;

const ANSWERS: &str = r##"require "test_helper"

class ShelvesControllerTest < ActionDispatch::IntegrationTest
  test "what a resource's defaults give its routes" do
    answers = %w[/shelves /shelves/1 /shelves.html /shelves/late /shelves/1/books /shelves?kind=q /shelves/1/books?kind=q /desk /pages].map do |path|
      get path
      response.body
    end
    assert_equal [
      '{"kind":null}', '{"kind":null}', "html ", '{"kind":null}', '{"kind":"b"}', '{"kind":"q"}', '{"kind":"b"}', '{"kind":null}', "html "
    ], answers
    assert_equal ["/shelves", "/shelves/1/books", "/desk"], [shelves_path, shelf_books_path(1), desk_path]
  end
end
"##;
