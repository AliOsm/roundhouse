//! An `after_initialize` callback of an abstract class runs for every model
//! below it, and the lambda form runs like a block. Both were dropped with no
//! error. Every answer is compared with Rails'.

#[path = "support/emit_and_run.rs"]
mod emit_and_run;
#[path = "support/prerequisite.rs"]
mod prerequisite;

const SCHEMA: &str = "ActiveRecord::Schema.define do
  create_table :notes do |t|
    t.string :title
    t.string :body
  end
  create_table :users do |t|
    t.string :name
  end
  create_table :items do |t|
    t.string :type
    t.string :title
    t.string :label
    t.integer :user_id
  end
  create_table :tags do |t|
    t.string :name
    t.string :code
  end
end
";

const APPLICATION_RECORD: &str = "class ApplicationRecord < ActiveRecord::Base
  primary_abstract_class
  after_initialize -> { step(\"app\") }

  def step(name)
    @steps = steps + name + \" \"
  end

  def steps = @steps.to_s
end
";

// Registers nothing of its own.
const NOTE: &str = "class Note < ApplicationRecord
end
";

const USER: &str = "class User < ApplicationRecord
  has_many :items
end
";

const TRACKED: &str = "class Tracked < ApplicationRecord
  self.abstract_class = true
  after_initialize :track
  after_initialize(if: :new_record?) { step(\"new\") }

  private

  def track
    step(\"tracked\")
  end
end
";

// Between the callbacks' class and the model.
const OWNED: &str = "class Owned < Tracked
  self.abstract_class = true
end
";

const ITEM: &str = "class Item < Owned
  belongs_to :user, optional: true
  after_initialize do
    step(\"own\" + type.to_s)
    self.label ||= [title, user_id.to_i > 0].join(\" \")
  end
end
";

const SALE: &str = "class Sale < Item
end
";

const NAMED: &str = "class Named < ApplicationRecord
  self.abstract_class = true
  after_initialize { step(type.to_s + label.to_s) }
end
";

const HIRE: &str = "class Hire < Named
  self.table_name = \"items\"
end
";

// The callback it inherits sees its name and default.
const RENTAL: &str = "class Rental < Hire
  attribute :label, default: \"rented\"
end
";

// Takes no second argument.
const MADE: &str = "class Made < ApplicationRecord
  self.table_name = \"notes\"
  after_initialize { self.body ||= \"made\" }

  def self.new(attrs = {})
    super(attrs)
  end
end
";

const TAG: &str = "class Tag < ApplicationRecord
  after_initialize -> { self.code ||= name.to_s.upcase }, if: -> { name != \"raw\" }
end
";

const CONTROLLER: &str = r##"class NotesController < ApplicationController
  def bare = show_note(Note.new)

  def built = show_note(Note.new(note_params))

  def created = show_note(Note.create!(note_params))

  def loaded
    Note.create!(title: "Old")
    show_note(Note.last)
  end

  def listed
    Note.delete_all
    Note.create!(title: "One")
    Note.create!(title: "Two")
    render plain: Note.order(:id).map { |note| note.title.to_s + ":" + note.steps }.join(",")
  end

  def found_or_created
    note = Note.find_or_create_by!(title: "Found") { |n| n.body = n.steps + "block" }
    show_note(note)
  end

  def item_bare = show_item(Item.new)

  def item_built
    @user = User.create!(name: "U")
    @item = @user.items.build(item_params)
    show_item(@item)
  end

  def item_created
    @user = User.create!(name: "U")
    @item = @user.items.create!(item_params)
    show_item(@item)
  end

  def item_block
    item = Item.create!(title: "A") { |i| i.title = "B" + i.steps }
    show_item(item)
  end

  def item_loaded
    Item.create!(title: "A", label: "L")
    show_item(Item.find_by(title: "A"))
  end

  def sale_built = show_item(Sale.new(title: "S"))

  def sale_loaded
    Sale.create!(title: "S")
    show_item(Item.last)
  end

  def sale_bare = show_item(Sale.new)

  def sale_given
    attrs = { title: "S" }
    show_item(Sale.new(attrs))
  end

  def sale_block
    item = Sale.create!(title: "S") { |i| i.title = "B" + i.steps }
    show_item(item)
  end

  def rental_bare = show_item(Rental.new)

  def rental_created = show_item(Rental.create!(title: "R"))

  def rental_block
    item = Rental.new(title: "R") { |i| i.label = i.steps + "block" }
    show_item(item)
  end

  def rental_found
    item = Rental.find_or_create_by!(title: "New") { |i| i.label = i.steps + "block" }
    show_item(item)
  end

  def rental_given = show_item(Rental.new(label: "mine"))

  def rental_loaded
    Rental.create!(title: "R", label: "mine")
    show_item(Hire.last)
  end

  def item_found_or_new = show_item(Item.find_or_initialize_by(title: "F"))

  def item_first_or_new
    title = item_params[:title]
    item = Item.where(title: title).first_or_create
    show_item(item)
  end

  def made_block
    made = Made.create!(title: "M") { |m| m.title = "N" }
    render plain: [made.title, made.body, made.steps].inspect
  end

  def tag_built
    show_tag(Tag.new(tag_params))
  end

  # Text or a list, by its type.
  def tag_first_or_new
    name = params[:name]
    tag = Tag.where(name: name).first_or_create
    show_tag(tag)
  end

  private

  def note_params
    params.require(:note).permit(:title)
  end

  def item_params
    params.require(:item).permit(:title)
  end

  def tag_params
    params.require(:tag).permit(:name)
  end

  def show_note(note)
    render plain: [note.title, note.body, note.steps].inspect
  end

  def show_item(item)
    render plain: [item.type, item.title, item.label, item.steps].inspect
  end

  def show_tag(tag)
    render plain: [tag.name, tag.code, tag.steps].inspect
  end
end
"##;

/// The action, what is sent, and the answer.
const ANSWERS: &[(&str, &str, &str)] = &[
    ("bare", "", r#"[nil, nil, "app "]"#),
    ("built", "note[title]=Abc", r#"["Abc", nil, "app "]"#),
    ("created", "note[title]=Abc", r#"["Abc", nil, "app "]"#),
    ("loaded", "", r#"["Old", nil, "app "]"#),
    ("listed", "", "One:app ,Two:app "),
    ("found_or_created", "", r#"["Found", "block", "app "]"#),
    ("item_bare", "", r#"[nil, nil, " false", "app tracked new own "]"#),
    ("item_built", "item[title]=Abc", r#"[nil, "Abc", "Abc true", "app tracked new own "]"#),
    ("item_created", "item[title]=Abc", r#"[nil, "Abc", "Abc true", "app tracked new own "]"#),
    ("item_block", "", r#"[nil, "B", "B false", "app tracked new own "]"#),
    ("item_loaded", "", r#"[nil, "A", "L", "app tracked own "]"#),
    ("sale_built", "", r#"["Sale", "S", "S false", "app tracked new ownSale "]"#),
    ("sale_loaded", "", r#"["Sale", "S", "S false", "app tracked ownSale "]"#),
    ("sale_bare", "", r#"["Sale", nil, " false", "app tracked new ownSale "]"#),
    ("sale_given", "", r#"["Sale", "S", "S false", "app tracked new ownSale "]"#),
    ("sale_block", "", r#"["Sale", "B", "B false", "app tracked new ownSale "]"#),
    ("rental_bare", "", r#"["Rental", nil, "rented", "app Rentalrented "]"#),
    ("rental_created", "", r#"["Rental", "R", "rented", "app Rentalrented "]"#),
    ("rental_block", "", r#"["Rental", "R", "block", "app Rentalblock "]"#),
    ("rental_found", "", r#"["Rental", "New", "block", "app Rentalblock "]"#),
    ("rental_given", "", r#"["Rental", nil, "mine", "app Rentalmine "]"#),
    ("rental_loaded", "", r#"["Rental", "R", "mine", "app Rentalmine "]"#),
    ("item_found_or_new", "", r#"[nil, "F", "F false", "app tracked new own "]"#),
    ("item_first_or_new", "item[title]=P", r#"[nil, "P", "P false", "app tracked new own "]"#),
    ("made_block", "", r#"["N", "made", "app "]"#),
    ("tag_first_or_new", "name=pqr", r#"["pqr", "PQR", "app "]"#),
    ("tag_built", "tag[name]=abc", r#"["abc", "ABC", "app "]"#),
    ("tag_built", "tag[name]=raw", r#"["raw", nil, "app "]"#),
];

fn app(verb: &str) -> emit_and_run::Overlay {
    let mut actions: Vec<&str> = ANSWERS.iter().map(|(action, ..)| *action).collect();
    actions.dedup();
    let routes: String = actions.iter().map(|action| format!("  {verb} \"/{action}\", to: \"notes#{action}\"\n")).collect();
    emit_and_run::empty_app()
        .write("db/schema.rb", SCHEMA)
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/note.rb", NOTE)
        .write("app/models/user.rb", USER)
        .write("app/models/tracked.rb", TRACKED)
        .write("app/models/owned.rb", OWNED)
        .write("app/models/item.rb", ITEM)
        .write("app/models/sale.rb", SALE)
        .write("app/models/named.rb", NAMED)
        .write("app/models/hire.rb", HIRE)
        .write("app/models/rental.rb", RENTAL)
        .write("app/models/made.rb", MADE)
        .write("app/models/tag.rb", TAG)
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\n  skip_forgery_protection\nend\n")
        .write("app/controllers/notes_controller.rb", CONTROLLER)
        .write("config/routes.rb", &format!("Rails.application.routes.draw do\n{routes}end\n"))
}

fn probe() -> String {
    let mut probe = String::from(
        r##"
def post(path, body)
  env = { "REQUEST_METHOD" => "POST", "PATH_INFO" => path, "QUERY_STRING" => "", "CONTENT_TYPE" => "application/x-www-form-urlencoded", "CONTENT_LENGTH" => body.bytesize.to_s, "rack.input" => StringIO.new(body) }
  _status, _headers, out = Main.run_rack(env)
  text = +""
  out.each { |part| text << part }
  text
end
bad = []
"##,
    );
    for (action, sent, want) in ANSWERS {
        probe.push_str("[Note, User, Item, Tag].each(&:delete_all)\n");
        probe.push_str(&format!("got = post(\"/{action}\", \"{sent}\")\nbad << \"{action} {sent}: #{{got}}\" unless got == %q({want})\n"));
    }
    probe.push_str("raise bad.join(\"\\n\") unless bad.empty?\nputs \"ALL OK\"\n");
    probe
}

#[test]
fn an_abstract_classes_callbacks_run_for_its_models() {
    app("post").run_ruby(&probe()).assert_passes();

    let paths: Vec<String> = ANSWERS.iter().map(|(action, ..)| format!("/{action}")).collect();
    let requests: Vec<(&str, &str)> = paths.iter().zip(ANSWERS).map(|(path, (_, sent, _))| (path.as_str(), *sent)).collect();
    // `GET`, as the Rails side takes a path and a query.
    let Some(given) = app("get").requests_under_rails(&[], "", &requests) else {
        return prerequisite::missing("inherited after_initialize: Rails is not installed");
    };
    for ((action, sent, want), given) in ANSWERS.iter().zip(&given) {
        assert_eq!(*given, serde_json::json!([200, want]), "{action} {sent} under Rails");
    }
}

/// Active Storage's own records are no `ApplicationRecord`, whatever class they are given here.
#[test]
fn a_record_of_rails_own_runs_no_callback_of_the_app() {
    let schema = SCHEMA.trim_end().strip_suffix("end").expect("the schema's end").to_string()
        + "  create_table :active_storage_blobs do |t|
    t.string :key, null: false
    t.string :filename, null: false
    t.bigint :byte_size, null: false
  end
  create_table :active_storage_attachments do |t|
    t.string :name, null: false
    t.string :record_type, null: false
    t.bigint :record_id, null: false
    t.bigint :blob_id, null: false
  end
end
";
    let (emitted, errors) = emit_and_run::empty_app()
        .write("db/schema.rb", &schema)
        .write("app/models/application_record.rb", APPLICATION_RECORD)
        .write("app/models/user.rb", "class User < ApplicationRecord\n  has_one_attached :picture\nend\n")
        .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
        .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
        .emit(roundhouse::project::BuildTarget::Ruby);
    assert!(errors.is_empty(), "{errors:#?}");
    let calls = |name: &str| std::fs::read_to_string(emitted.join(name)).unwrap_or_else(|e| panic!("{name}: {e}")).contains("instance.after_initialize");
    assert!(calls("app/models/user.rb"));
    assert!(!calls("app/models/active_storage/attachment.rb"));
}

/// A Rust struct and an Elixir module have no method of their parent's to call, and their constructors cannot run a hook.
#[test]
fn a_strict_target_gets_no_new_callback() {
    use roundhouse::project::BuildTarget;
    let app = || {
        emit_and_run::empty_app()
            .write("db/schema.rb", SCHEMA)
            .write("app/models/application_record.rb", "class ApplicationRecord < ActiveRecord::Base\n  primary_abstract_class\n  after_initialize { puts(\"app\") }\nend\n")
            .write("app/models/note.rb", NOTE)
            .write("app/models/tag.rb", "class Tag < ActiveRecord::Base\n  after_initialize -> { self.code = name }\nend\n")
            .write("app/controllers/application_controller.rb", "class ApplicationController < ActionController::Base\nend\n")
            .write("config/routes.rb", "Rails.application.routes.draw do\nend\n")
    };
    for (target, files) in [(BuildTarget::Elixir, ["lib/note.ex", "lib/tag.ex"]), (BuildTarget::Rust, ["src/models/note.rs", "src/models/tag.rs"])] {
        let (emitted, errors) = app().emit(target);
        assert!(errors.is_empty(), "{target:?}: {errors:#?}");
        for name in files {
            let text = std::fs::read_to_string(emitted.join(name)).unwrap_or_else(|e| panic!("{target:?}: {name}: {e}"));
            assert!(!text.contains("HYDRATE_ATTRS"), "{target:?}: {name}");
        }
    }
}

#[test]
#[ignore = "requires the Spinel toolchain"]
fn an_abstract_classes_callbacks_run_for_its_models_on_spinel() {
    app("post")
        .run_spinel_with_db(
            r##"
def answer(action, params)
  c = NotesController.new
  c.params = params
  c.process_action(action)
  c.response_body
end
got = answer(:built, { "note" => { "title" => "Abc" } })
raise "built #{got}" unless got == %q(["Abc", nil, "app "])
got = answer(:loaded, {})
raise "loaded #{got}" unless got == %q(["Old", nil, "app "])
got = answer(:item_built, { "item" => { "title" => "Abc" } })
raise "item_built #{got}" unless got == %q([nil, "Abc", "Abc true", "app tracked new own "])
got = answer(:item_loaded, {})
raise "item_loaded #{got}" unless got == %q([nil, "A", "L", "app tracked own "])
got = answer(:sale_block, {})
raise "sale_block #{got}" unless got == %q(["Sale", "B", "B false", "app tracked new ownSale "])
got = answer(:rental_bare, {})
raise "rental_bare #{got}" unless got == %q(["Rental", nil, "rented", "app Rentalrented "])
got = answer(:tag_built, { "tag" => { "name" => "abc" } })
raise "tag_built #{got}" unless got == %q(["abc", "ABC", "app "])
puts "inherited"
"##,
        )
        .assert_passes();
}
