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

#[test]
fn source_gem_singleton_signature_and_app_precedence() {
    for (binder, declarations, instance, singleton) in [
        ("[T]", "", Ty::Bool, Ty::Str),
        ("", "def self.item: () -> Integer", Ty::Bool, Ty::Int),
        ("[T]", "def item: () -> T", Ty::Bool, Ty::Str),
        ("[T]", "def self.item: () -> Integer", Ty::Bool, Ty::Int),
        (
            "[T]",
            "def item: () -> T\n def self.item: () -> Integer",
            Ty::Bool,
            Ty::Int,
        ),
        (
            "[T]",
            "def item: () -> Array[T]\n def self.item: () -> Integer",
            Ty::Array {
                elem: Ty::Bool.into(),
            },
            Ty::Int,
        ),
    ] {
        let dir = scratch::dir("source-gem-generic");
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
            "class Box\n def item; @item; end\n def self.item; 'ok'; end\nend\n",
        );
        write(
            &format!("{gem}/sig/box.rbs"),
            "class Box[T]\n def item: () -> T\n def self.item: () -> String\nend\n",
        );
        if !declarations.is_empty() {
            write(
                "sig/box.rbs",
                &format!("class Box{binder}\n {declarations}\nend\n"),
            );
        }
        let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
        roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
        assert_item_signatures(&app, instance, singleton);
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
