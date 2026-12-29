//! Source-gem sidecars preserve separate generic instance and singleton contracts.
#[path = "support/scratch.rs"]
mod scratch;

use roundhouse::Ty;
use roundhouse::dialect::MethodReceiver;

fn assert_item_signatures(app: &roundhouse::App, instance: Ty, singleton: Ty) {
    let receiver = Ty::Class {
        id: roundhouse::ClassId("Box".into()),
        args: vec![Ty::Bool].into(),
    };
    for (side, expected) in [
        (MethodReceiver::Instance, instance),
        (MethodReceiver::Class, singleton),
    ] {
        let method = app
            .library_classes
            .iter()
            .filter(|class| class.name.0.as_str() == "Box")
            .flat_map(|class| class.methods())
            .find(|method| method.receiver == side && method.name.as_str() == "item")
            .unwrap();
        let Some(Ty::Fn(sig)) = &method.signature else {
            panic!("missing {side:?} signature");
        };
        let actual = if side == MethodReceiver::Instance {
            sig.ret.subst_self(&receiver)
        } else {
            (*sig.ret).clone()
        };
        assert_eq!(actual, expected, "{side:?}");
    }
}

fn install_source_gem(dir: &std::path::Path, ruby: &str, rbs: &str) {
    let write = |path: &str, content: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    write("Gemfile", "source 'https://rubygems.org'\ngem 'rubyish'\n");
    write(
        "Gemfile.lock",
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    rubyish (0.1.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  rubyish\n",
    );
    write(".bundle/config", "---\nBUNDLE_PATH: \"vendor/bundle\"\n");
    write("roundhouse.yml", "extensions:\n  - config/roundhouse\n");
    write(
        "config/roundhouse/gems.yml",
        "source_gems:\n  - {gem: \"rubyish\"}\n",
    );
    write("config/application.rb", "Bundler.require(*Rails.groups)\n");
    let gem = "vendor/bundle/ruby/3.4.0/gems/rubyish-0.1.0";
    write(
        &format!("{gem}/rubyish.gemspec"),
        "Gem::Specification.new do |s|\n s.name = 'rubyish'\n s.version = '0.1.0'\n s.summary = 'x'\n s.authors = ['roundhouse']\n s.files = Dir['lib/**/*.rb']\nend\n",
    );
    write(
        &format!("{gem}/lib/rubyish.rb"),
        ruby,
    );
    write(
        &format!("{gem}/sig/box.rbs"),
        rbs,
    );
}

#[test]
fn source_gem_singleton_signature_and_app_precedence() {
    let plain = "class Box\n def self.item: () -> Integer\nend\n";
    let generic = "class Box[T]\n def self.item: () -> String\nend\n";
    let both = "class Box[T]\n def item: () -> Array[T]\n def self.item: () -> String\nend\n";
    let reader = "class Box[T]\n def item: () -> Array[T]\nend\n";
    let combined = format!("{reader}{plain}");
    let reversed = format!("{plain}{reader}");
    for (first, second, instance, singleton) in [
        ("", "", Ty::Bool, Ty::Str),
        (plain, "", Ty::Bool, Ty::Int),
        ("class Box[T]\n def item: () -> T\nend\n", "", Ty::Bool, Ty::Str),
        ("class Box[T]\n def self.item: () -> Integer\nend\n", "", Ty::Bool, Ty::Int),
        (
            "class Box[T]\n def item: () -> T\n def self.item: () -> Integer\nend\n",
            "",
            Ty::Bool,
            Ty::Int,
        ),
        (both, "", Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        // Last app declaration wins on its own side only, in either file order.
        (plain, generic, Ty::Bool, Ty::Str),
        (generic, plain, Ty::Bool, Ty::Int),
        (plain, both, Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        (both, plain, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (both, generic, Ty::Array { elem: Ty::Bool.into() }, Ty::Str),
        (reader, plain, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (plain, reader, Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (combined.as_str(), "", Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
        (reversed.as_str(), "", Ty::Array { elem: Ty::Bool.into() }, Ty::Int),
    ] {
        let dir = scratch::dir("source-gem-generic");
        install_source_gem(
            &dir,
            "class Box\n def item; @item; end\n def self.item; 'ok'; end\nend\n",
            "class Box[T]\n def item: () -> T\n def self.item: () -> String\nend\n",
        );
        std::fs::create_dir_all(dir.join("sig")).unwrap();
        for (path, declarations) in [("sig/box.rbs", first), ("sig/second.rbs", second)] {
            if !declarations.is_empty() {
                std::fs::write(dir.join(path), declarations).unwrap();
            }
        }
        let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
        roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
        assert_item_signatures(&app, instance, singleton);
    }
}

#[test]
fn plain_reopenings_update_an_attached_class_only_signature() {
    let generic = "class Box[T]\n def self.item: () -> String\nend\n";
    let plain = "class Box\n def self.item: () -> Integer\nend\n";
    let combined = format!("{generic}{plain}");
    let reversed = format!("{plain}{generic}");
    for (first, second, expected) in [
        (generic, plain, Ty::Int),
        (plain, generic, Ty::Str),
        (combined.as_str(), "", Ty::Int),
        (reversed.as_str(), "", Ty::Str),
    ] {
        let dir = scratch::dir("singleton-reopen");
        for (path, content) in [
            ("lib/box.rb", "class Box\n def self.item; 1; end\nend\n"),
            ("sig/box.rbs", first),
            ("sig/second.rbs", second),
        ] {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }
        let app = roundhouse::ingest::ingest_app(&dir).unwrap();
        let class = app.library_classes.iter().find(|c| c.name.0.as_str() == "Box").unwrap();
        let method = class.methods().find(|m| m.name.as_str() == "item").unwrap();
        let declared = &app.rbs_signatures[&class.name][&method.name];
        assert_eq!(method.signature.as_ref(), Some(declared));
        let Ty::Fn(sig) = declared else { panic!("missing singleton signature") };
        assert_eq!(*sig.ret, expected);
    }
}

fn analyze_inherited_reader(
    singleton: &str,
    first: &str,
    second: &str,
    call: &str,
    gem: bool,
) -> (Ty, Ty) {
    let dir = scratch::dir("inherited-reader");
    let write = |path: &str, content: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    let reader = if first.contains("item: (Integer)") || second.contains("item: (Integer)") {
        "def item(x); 1.0; end"
    } else {
        "def item; 42; end"
    };
    let ruby = format!("class Parent\n {reader}\nend\nclass Box < Parent\n {singleton}\nend\n");
    if gem {
        install_source_gem(
            &dir,
            &ruby,
            "class Box[T] < Parent\n def item: () -> T\n def self.item: () -> Float\nend\n",
        );
    } else {
        write("lib/box.rb", &ruby);
    }
    write("sig/box.rbs", first);
    if !second.is_empty() {
        write("sig/second.rbs", second);
    }
    write(
        "db/schema.rb",
        "ActiveRecord::Schema.define do\n create_table :articles do |t|\n t.string :title\n end\nend\n",
    );
    write(
        "app/models/article.rb",
        &format!("class Article < ActiveRecord::Base\n def self.probe; {call}; end\nend\n"),
    );
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let probe = app
        .models
        .iter()
        .flat_map(|m| m.methods())
        .find(|m| m.name.as_str() == "probe")
        .unwrap();
    let class = app
        .library_classes
        .iter()
        .find(|c| c.name.0.as_str() == "Box")
        .unwrap();
    let method = class
        .methods()
        .find(|m| m.name.as_str() == "item" && m.receiver == MethodReceiver::Class)
        .unwrap();
    if first.contains("Box[T]") || second.contains("Box[T]") || gem {
        // The app supplies the instance in these pairs, including
        // when both receivers are declared together in one file.
        assert_eq!(
            app.rbs_instance_methods[&class.name].get(&method.name),
            Some(&None),
            "{first}{second}"
        );
    }
    let Some(Ty::Fn(sig)) = &method.signature else {
        panic!("missing Box.item")
    };
    (probe.body.ty.clone().unwrap(), (*sig.ret).clone())
}

#[test]
fn explicit_inherited_instance_signature_survives_a_same_named_singleton() {
    let reader = "def item: () -> Integer";
    let class_item = "def self.item: () -> String";
    let declare = |body: &str| format!("class Box[T] < Parent\n {body}\nend\n");
    for (first, last) in [(reader, class_item), (class_item, reader)] {
        for (one, two) in [
            (declare(&format!("{first}\n {last}")), String::new()),
            (declare(first), declare(last)),
            (declare(first), format!("class Box\n {last}\nend\n")),
        ] {
            let actual = analyze_inherited_reader(
                "def self.item; 'ok'; end",
                &one,
                &two,
                "Box.new.item",
                false,
            );
            assert_eq!(actual, (Ty::Int, Ty::Str), "{one}{two}");
        }
    }
}

#[test]
fn plain_app_declarations_win_when_the_gem_supplies_the_binder() {
    let reader = "class Box < Parent\n def item: () -> Integer\nend\n";
    let class_item = "class Box < Parent\n def self.item: () -> String\nend\n";
    let both = "class Box < Parent\n def item: () -> Integer\n def self.item: () -> String\nend\n";
    for (first, last) in [(both, ""), (reader, class_item), (class_item, reader)] {
        let actual = analyze_inherited_reader(
            "def self.item; 'ok'; end",
            first,
            last,
            "Box.new.item",
            true,
        );
        assert_eq!(actual, (Ty::Int, Ty::Str), "{first}{last}");
    }
}

#[test]
fn ordinary_singletons_still_validate_the_declared_parameters() {
    for methods in [
        "def self.item: () -> String",
        "def item: () -> Float\n def self.item: () -> String",
        "def item: () -> Float\n def self.item: (x: Integer) -> String",
    ] {
        let sig = format!("class Box < Parent\n {methods}\nend\n");
        let actual =
            analyze_inherited_reader("def self.item(x); x; end", &sig, "", "Box.item(42)", false);
        assert_eq!(actual, (Ty::Int, Ty::Int), "{sig}");
    }
    for reader in [
        "class Box[T] < Parent\n def item: () -> Integer\nend\n",
        "class Box[T] < Parent\n def item: (Integer) -> Float\nend\n",
    ] {
        for params in ["()", "(x: Integer)"] {
            let class_item = format!("class Box\n def self.item: {params} -> String\nend\n");
            let together = format!("{reader}{class_item}");
            for (first, last) in [(reader, class_item.as_str()), (class_item.as_str(), reader), (&together, "")] {
                let actual = analyze_inherited_reader(
                    "def self.item(x); x; end",
                    first,
                    last,
                    "Box.item(42)",
                    false,
                );
                assert_eq!(actual, (Ty::Int, Ty::Int), "{first}{last}");
            }
        }
    }
}

#[test]
fn same_named_receivers_keep_their_signatures_across_class_openings() {
    let dir = scratch::dir("generic-reopen");
    for (path, content) in [
        (
            "lib/box.rb",
            "class Box\n def item; @item; end\nend\nclass Box\n def self.item; 'ok'; end\nend\n",
        ),
        (
            "sig/box.rbs",
            "class Box[T]\n def item: () -> T\n def self.item: () -> String\nend\n",
        ),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    assert_item_signatures(&app, Ty::Bool, Ty::Str);
}

#[test]
fn runtime_ivars_keep_their_receiver_and_container_shape() {
    let classes = roundhouse::runtime_src::parse_library_with_rbs(
        b"class Slot\n def initialize; @labels = 1; end\n def labels; @labels; end\n def self.labels; @labels; end\n def identity(x); x; end\nend",
        "class Slot[T]\n @labels: Integer\n self.@labels: Array[String]\n def initialize: () -> void\n def labels: () -> Integer\n def self.labels: () -> Array[String]?\n def identity: (T x) -> T\nend",
        "slot.rb",
    ).unwrap();
    let method = |receiver| {
        classes[0]
            .methods()
            .find(|m| m.name.as_str() == "labels" && m.receiver == receiver)
            .unwrap()
    };
    let instance = method(MethodReceiver::Instance).body.ty.as_ref().unwrap();
    let singleton = method(MethodReceiver::Class).body.ty.as_ref().unwrap();
    assert!(
        instance == &Ty::Int
            || matches!(instance, Ty::Union { variants } if variants.contains(&Ty::Int) && variants.contains(&Ty::Nil) && variants.len() == 2),
        "{instance:?}"
    );
    assert!(
        matches!(singleton, Ty::Union { variants } if variants.contains(&Ty::Nil) && variants.iter().any(|t| matches!(t, Ty::Array { elem } if **elem == Ty::Str))),
        "{singleton:?}"
    );
}

#[test]
fn unbound_ivar_parameters_preserve_container_shape() {
    let classes = roundhouse::runtime_src::parse_library_with_rbs(
        b"class Slot\n def initialize; @cache = {}; end\n def cache; @cache; end\nend",
        "class Slot[T]\n @cache: Hash[Integer, T]\n def initialize: () -> void\n def cache: () -> untyped\nend",
        "slot.rb",
    ).unwrap();
    let init = classes[0]
        .methods()
        .find(|m| m.name.as_str() == "initialize")
        .unwrap();
    let mut found = false;
    fn inspect(e: &roundhouse::Expr, found: &mut bool) {
        if let roundhouse::expr::ExprNode::Assign { value, .. } = &*e.node {
            *found |= matches!(&value.ty, Some(Ty::Hash { key, value }) if **key == Ty::Int && **value == Ty::Untyped);
        }
        e.node.for_each_child(&mut |child| inspect(child, found));
    }
    inspect(&init.body, &mut found);
    assert!(found, "{:?}", init.body);
}

#[test]
fn app_generic_ivar_declaration_is_retained_for_lowering() {
    let dir = scratch::dir("app-generic-ivars");
    for (path, content) in [
        (
            "lib/bag.rb",
            "class Bag\n def initialize; @items = []; end\n def items; @items; end\nend\n",
        ),
        (
            "sig/bag.rbs",
            "class Bag[T]\n @items: Array[T]\n def initialize: () -> void\n def items: () -> Array[T]\nend\n",
        ),
    ] {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let fields = &app.rbs_generic_ivars[&roundhouse::ClassId("Bag".into())];
    assert!(
        matches!(&fields[&roundhouse::Symbol::from("items")], Ty::Array { elem } if matches!(&**elem, Ty::TypeParam { .. }))
    );
    let (files, diagnostics) = roundhouse::emit::diagnostics::scope(|| {
        roundhouse::project::target_files(&app, &dir, roundhouse::project::BuildTarget::Rust)
            .unwrap()
    });
    let bag = &files
        .iter()
        .find(|(name, _)| name.ends_with("bag.rs"))
        .unwrap()
        .1;
    assert!(bag.contains("Vec<T>"), "{bag}\n{diagnostics:?}");
    assert!(!bag.contains("Vec<serde_json::Value>"), "{bag}");
    let files =
        roundhouse::project::target_files(&app, &dir, roundhouse::project::BuildTarget::Kotlin)
            .unwrap();
    let bag = &files
        .iter()
        .find(|(name, _)| name.ends_with("Bag.kt"))
        .unwrap()
        .1;
    assert!(bag.contains("MutableList<T>"), "{bag}");
    assert!(!bag.contains("MutableList<Any?>"), "{bag}");
}
