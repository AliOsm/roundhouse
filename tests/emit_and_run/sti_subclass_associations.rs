use super::sti_subclass_associations_app::{SCRIPT, app};

#[test]
fn a_subclass_s_associations_are_its_own_records() {
    let run = app().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("subclass associations passed"), "{}", run.stdout);
}

/// Rails runs the hook first, on rows that are still there; here it would run after them.
#[test]
fn a_dependent_that_a_hook_precedes_is_reported() {
    let ticket = |before: &str, after: &str| format!("class TicketItem < Item\n{before}  has_many :photos, dependent: :destroy\n{after}end\n");
    let hook = "  before_destroy { throw :abort if photos.any? }\n";
    let errors = |ticket: String, vip: &str| {
        let app = app().write("app/models/ticket_item.rb", &ticket).write("app/models/vip_item.rb", vip).write("app/models/item_run.rb", "class ItemRun\nend\n");
        let app = app.write("app/models/concerns/keeping.rb", "module Keeping\n  extend ActiveSupport::Concern\n\n  included do\n    before_destroy :keep\n  end\n\n  def keep = nil\nend\n");
        let app = app.write("app/models/concerns/holding.rb", "module Holding\n  extend ActiveSupport::Concern\n\n  included do\n    before_destroy { throw :abort if name == \"held\" }\n  end\nend\n");
        app.emit(roundhouse::project::BuildTarget::Ruby).1.join("\n")
    };
    let plain = "class VipItem < TicketItem\nend\n";
    let vip = "class VipItem < TicketItem\n  has_many :extras, class_name: \"Photo\", foreign_key: :item_id, dependent: :destroy\nend\n";
    let mut silent = Vec::new();
    for (what, ticket, vip) in [
        ("before it", ticket(hook, ""), plain),
        ("prepended", ticket("", "  before_destroy :keep, prepend: true\n  def keep = nil\n"), plain),
        ("around", ticket("  around_destroy :keep\n  def keep = yield\n", ""), plain),
        ("a concern's", ticket("  include Keeping\n", ""), plain),
        ("a concern's block", ticket("  include Holding\n", ""), plain),
        ("a class between", format!("class TicketItem < Item\n{hook}  has_many :photos\nend\n"), vip),
    ] {
        if !errors(ticket, vip).contains("has_many") {
            silent.push(what);
        }
    }
    let photos = |options: &str| format!("class TicketItem < Item\n  has_many :photos{options}\nend\n");
    for (what, ticket) in [
        ("a reopened class", format!("class TicketItem < Item\n{hook}end\n\nclass TicketItem < Item\n  has_many :photos, dependent: :destroy\nend\n")),
        ("a reopening with no superclass", format!("class TicketItem < Item\nend\n\nclass TicketItem\n{hook}end\n\nclass TicketItem < Item\n  has_many :photos, dependent: :destroy\nend\n")),
        ("a scope that is no query", photos(", -> { where(name: \"p\") if true }")),
        ("a block's include", photos(" do\n    include Keeping\n  end")),
        ("an owner's scope", photos(", ->(item) { where(name: item.name) }, dependent: :delete_all")),
        ("a scope", photos(", -> { where(name: \"p\") }, dependent: :destroy")),
        ("a computed class", photos(", class_name: Photo.name")),
        ("options from elsewhere", photos(", **OPTIONS")),
        ("an inverse's key", photos(", inverse_of: :parent")),
    ] {
        if !errors(ticket, plain).contains("has_many") {
            silent.push(what);
        }
    }
    let app = app().write("app/models/item_run.rb", "class ItemRun\nend\n").write("app/models/ticket_item/keeping.rb", &format!("class TicketItem\n{hook}end\n"));
    if !app.write("app/models/ticket_item.rb", &ticket("", "")).emit(roundhouse::project::BuildTarget::Ruby).1.join("\n").contains("has_many") {
        silent.push("another file's reopening");
    }
    assert!(silent.is_empty(), "{silent:?}");
}
