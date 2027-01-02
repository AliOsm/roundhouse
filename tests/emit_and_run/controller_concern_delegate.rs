//! `delegate :boxes, to: Registry` in a controller concern's `included`
//! block is the including controller's method, as Rails' `module_eval`
//! makes it, its target the constant itself (mission_control-jobs'
//! `delegate :applications, to: MissionControl::Jobs`).

use super::emit_and_run;
use roundhouse::project::BuildTarget;

#[test]
fn an_included_delegate_to_a_constant_is_the_controllers_method() {
    let (emitted, errors) = emit_and_run::real_blog()
        .write("app/models/registry.rb", "module Registry\n  def self.boxes\n    [\"a\"]\n  end\nend\n")
        .write(
            "app/controllers/concerns/box_scoped.rb",
            "module BoxScoped\n  extend ActiveSupport::Concern\n\n  included do\n    delegate :boxes, to: Registry\n  end\n\n  private\n    def first_box\n      boxes.first\n    end\nend\n",
        )
        .edit("app/controllers/articles_controller.rb", "class ArticlesController < ApplicationController\n", "class ArticlesController < ApplicationController\n  include BoxScoped\n")
        .edit("app/controllers/articles_controller.rb", "  def index\n", "  def index\n    @box = first_box\n")
        .emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let controller = std::fs::read_to_string(emitted.join("app/controllers/articles_controller.rb")).expect("controller");
    assert!(controller.contains("def boxes\n    Registry.boxes\n  end"), "{controller}");
}

/// Another class passes the method an argument, so the forwarder takes whatever it is given: the controller's own call,
/// which passes none, still runs.
#[test]
fn a_controllers_delegate_takes_what_its_target_does() {
    emit_and_run::real_blog()
        .write("app/services/card_printer.rb", "class CardPrinter\n  def label(size = 3)\n    \"card \" + size.to_s\n  end\nend\n")
        .write("app/services/card_desk.rb", "class CardDesk\n  def both\n    printer = CardPrinter.new\n    [printer.label, printer.label(5)]\n  end\nend\n")
        .edit("app/controllers/articles_controller.rb", "class ArticlesController < ApplicationController\n", "class ArticlesController < ApplicationController\n  delegate :label, to: :printer\n")
        .edit("app/controllers/articles_controller.rb", "  def index\n", "  def printer = CardPrinter.new\n\n  def index\n    response.headers[\"X-Cards\"] = [label, CardDesk.new.both.last].join(\", \")\n")
        .edit("test/controllers/articles_controller_test.rb", "    get articles_url\n    assert_response :success\n", "    get articles_url\n    assert_response :success\n    assert_equal \"card 3, card 5\", response.headers[\"X-Cards\"]\n")
        .run_test("test/controllers/articles_controller_test.rb")
        .assert_passes();
}

/// Called in no one shape, the declaration was dropped and the call raised NoMethodError, with nothing reported.
#[test]
fn a_controllers_delegate_is_called_in_every_shape() {
    super::controller_delegate_shapes_app::app()
        .run_test("test/controllers/articles_controller_test.rb")
        .assert_passes();
}

/// A plain class's went missing from the Spinel tree alone: Ruby's ran the declaration.
#[test]
fn a_classs_delegate_is_called_in_every_shape() {
    let run = super::controller_delegate_shapes_app::class_app().run_ruby(super::controller_delegate_shapes_app::SCRIPT);
    run.assert_passes();
    let (tree, errors) = super::controller_delegate_shapes_app::class_app().emit(BuildTarget::Spinel);
    assert!(errors.is_empty(), "{errors:#?}");
    let shelf = std::fs::read_to_string(tree.join("app/models/card_shelf.rb")).expect("class");
    assert!(shelf.contains("def label(*__args"), "{shelf}");
}

/// The `def` below the declaration replaces the forwarder, as the later definition does in Ruby.
#[test]
fn a_controllers_def_below_its_delegate_wins() {
    super::controller_delegate_shapes_app::app()
        .edit(
            "app/controllers/articles_controller.rb",
            "  def printer = CardPrinter.new\n",
            "  def printer = CardPrinter.new\n\n  def label(size = 3)\n    \"own \" + size.to_s\n  end\n",
        )
        .edit("test/controllers/articles_controller_test.rb", "card 3, card 4", "own 3, own 4")
        .run_test("test/controllers/articles_controller_test.rb")
        .assert_passes();
}

/// A concern's `included` delegate runs at the `include`: a `def` below it wins, one above it is replaced.
#[test]
fn a_controllers_def_wins_over_an_included_delegate_only_from_below() {
    let own = "  def label(size = 3)\n    \"own \" + size.to_s\n  end\n";
    for (body, want) in [(format!("  include CardPrinting\n\n{own}"), "own 3, own 4"), (format!("{own}\n  include CardPrinting\n"), "card 3, card 4")] {
        super::controller_delegate_shapes_app::app()
            .write(
                "app/controllers/concerns/card_printing.rb",
                "module CardPrinting\n  extend ActiveSupport::Concern\n\n  included do\n    delegate :label, :stamp, :fold, to: :printer\n  end\nend\n",
            )
            .edit("app/controllers/articles_controller.rb", "  delegate :label, :stamp, :fold, to: :printer\n", &body)
            .edit("test/controllers/articles_controller_test.rb", "card 3, card 4", want)
            .run_test("test/controllers/articles_controller_test.rb")
            .assert_passes();
    }
}

/// Two concerns' hooks run in the order of their `include`s, and a prefixed forwarder goes by the name it defines.
#[test]
fn the_later_hooks_method_wins_and_a_prefixed_delegate_gives_way_to_its_own_name() {
    let printing = |options: &str| {
        format!("module CardPrinting\n  extend ActiveSupport::Concern\n\n  included do\n    delegate :label, to: :printer{options}\n  end\nend\n")
    };
    let own = "module OwnLabel\n  extend ActiveSupport::Concern\n\n  included do\n    def label(size = 3)\n      \"own \" + size.to_s\n    end\n  end\nend\n";
    let rest = "  delegate :stamp, :fold, to: :printer\n";
    let prefixed = "  include CardPrinting\n\n  def printer_label(size = 3)\n    \"own \" + size.to_s\n  end\n";
    for (body, options, calls, want) in [
        ("  include CardPrinting\n  include OwnLabel\n", "", "label, label(4)", "own 3, own 4"),
        ("  include OwnLabel\n  include CardPrinting\n", "", "label, label(4)", "card 3, card 4"),
        (prefixed, ", prefix: true", "printer_label, printer_label(4)", "own 3, own 4"),
    ] {
        super::controller_delegate_shapes_app::app()
            .write("app/controllers/concerns/card_printing.rb", &printing(options))
            .write("app/controllers/concerns/own_label.rb", own)
            .edit("app/controllers/articles_controller.rb", "  delegate :label, :stamp, :fold, to: :printer\n", &format!("{body}{rest}"))
            .edit("app/controllers/articles_controller.rb", "label, label(4)", calls)
            .edit("test/controllers/articles_controller_test.rb", "card 3, card 4", want)
            .run_test("test/controllers/articles_controller_test.rb")
            .assert_passes();
    }
}
