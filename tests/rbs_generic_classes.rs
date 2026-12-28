//! Exercise the same RBS + Ruby library path used for framework runtime files.
use roundhouse::emit::{kotlin, rust};
use roundhouse::rbs::{parse_app_ivars, parse_app_signatures, print_method_signature, print_ty};
use roundhouse::runtime_src::parse_library_with_rbs;
use roundhouse::{ClassId, Symbol, Ty};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

const SOURCE: &[u8] = br#"
class Box
  def initialize(item)
    @value = item
  end

  def read
    value
  end

  def value
    @value
  end
end

class Consumer
  def self.number
    Box.new(42).value
  end

  def self.labels
    Box.new(["left", "right"]).value
  end

  def self.optional_numbers
    Box.new([1, nil]).value
  end

  def self.text
    Box.new("hello").value
  end

  def self.article(article)
    Box.new(article).value
  end
end
"#;

const SIG: &str = r#"
class Box[T]
  @value: T
  def initialize: (T item) -> void
  def read: () -> T
  def value: () -> T
end

class Consumer
  def self.number: () -> Integer
  def self.labels: () -> Array[String]
  def self.optional_numbers: () -> Array[Integer?]
  def self.text: () -> String
  def self.article: (Article article) -> Article
end
"#;

#[test]
fn scoped_class_parameters_survive_rbs() {
    let source = r#"
class Pair[A, B]
  @second: B
  def swap: () -> Pair[B, A]
  def nested: () -> Hash[String, Array[A]]
  def shadow: [A] (A other) -> A
end
"#;
    let id = ClassId(Symbol::from("Pair"));
    let methods = &parse_app_signatures(source).unwrap()[&id];
    let receiver = Ty::Class {
        id: id.clone(),
        args: vec![Ty::Int, Ty::Str].into(),
    };
    let sig = |name: &str| {
        print_method_signature(name, &methods[&Symbol::from(name)].subst_self(&receiver)).unwrap()
    };
    assert_eq!(sig("swap"), "def swap: () -> Pair[String, Integer]");
    assert_eq!(
        sig("nested"),
        "def nested: () -> Hash[String, Array[Integer]]"
    );
    assert_eq!(sig("shadow"), "def shadow: (untyped other) -> untyped");
    let ivars = parse_app_ivars(source).unwrap();
    assert_eq!(
        ivars[&id][&Symbol::from("second")].subst_self(&receiver),
        Ty::Str
    );
}

#[test]
fn constructor_infers_independent_arguments() {
    let classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    for method in &classes[1].methods {
        let expected = match method.name.as_str() {
            "number" => "Integer",
            "text" => "String",
            "labels" => "Array[String]",
            "optional_numbers" => "Array[Integer?]",
            "article" => "Article",
            _ => unreachable!(),
        };
        let roundhouse::expr::ExprNode::Send {
            recv: Some(recv), ..
        } = method.body.node.as_ref()
        else {
            panic!("expected value read")
        };
        assert_eq!(
            print_ty(recv.ty.as_ref().unwrap()),
            format!("Box[{expected}]")
        );
        assert_eq!(print_ty(method.body.ty.as_ref().unwrap()), expected);
    }
}

fn generated() -> (String, String) {
    let classes = parse_library_with_rbs(SOURCE, SIG, "box.rb").unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    let kt = classes
        .iter()
        .map(|class| kotlin::emit_library_class_result(class).unwrap())
        .collect();
    (rs, kt)
}

#[test]
fn declarations_keep_type_parameters() {
    let (rs, kt) = generated();
    assert!(rs.contains("struct Box<T>"), "{rs}");
    assert!(rs.contains("pub value: T,"), "{rs}");
    assert!(kt.contains("class Box<T>(item: T)"), "{kt}");
    assert!(kt.contains("fun value(): T"), "{kt}");
}

fn run(cmd: &mut Command) {
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{cmd:?}\n{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn rust_box_runs() {
    let dir = scratch::dir("rust-box");
    let (mut rs, _) = generated();
    let classes = parse_library_with_rbs(
        b"class Pair\n def initialize(first, ignored)\n @first = first\n end\n def replace(item)\n @first = item\n end\n def first\n @first\n end\nend",
        "class Pair[A, B]\n def initialize: (A first, B ignored) -> void\n def replace: (A item) -> void\n def first: () -> A\nend",
        "pair.rb",
    ).unwrap();
    rs.push_str(&rust::emit_library_classes(&classes).unwrap());
    rs.push_str(
        r#"
#[derive(Clone)]
struct Article { id: i64 }
fn main() {
    let mut pair = Pair::new(1_i64, true);
    pair.replace(3_i64);
    assert_eq!(pair.first(), 3);
    let number: i64 = Box::new(42_i64).value();
    assert_eq!(number, 42);
    let text = Box::new(String::from("hello"));
    assert_eq!(text.value(), "hello");
    assert_eq!(text.value(), "hello");
    let article: Article = Box::new(Article { id: 7 }).value();
    assert_eq!(article.id, 7);
    assert_eq!(Consumer::labels(), ["left", "right"]);
    assert_eq!(Consumer::optional_numbers(), [Some(1), None]);
    assert_eq!(Consumer::number(), 42);
    assert_eq!(Consumer::text(), "hello");
    assert_eq!(Consumer::article(article).id, 7);
}
"#,
    );
    std::fs::write(dir.join("main.rs"), rs).unwrap();
    run(Command::new("rustc")
        .current_dir(&dir)
        .args(["--edition=2021", "main.rs", "-o", "probe"]));
    run(&mut Command::new(dir.join("probe")));
}

#[test]
#[ignore = "requires kotlinc and java"]
fn kotlin_box_runs() {
    let dir = scratch::dir("kotlin-box");
    let (_, mut kt) = generated();
    let guarded = parse_library_with_rbs(
        br#"
class Guarded
  def initialize(item)
    @value = item
  end
  def value
    @value
  end
  def required
    if @value.nil? then "" else @value end
  end
end
"#,
        "class Guarded\n  def initialize: (String? item) -> void\n  def value: () -> String?\n  def required: () -> String\nend",
        "guarded.rb",
    ).unwrap();
    kt.push_str(&kotlin::emit_library_class_result(&guarded[0]).unwrap());
    kt.push_str(
        r#"
class Article(val id: Long)
fun main() {
    val number: Long = Box(42L).value()
    check(number == 42L)
    val text: String = Box("hello").value()
    check(text == "hello")
    val article = Article(7L)
    val same: Article = Box(article).value()
    check(same === article)
    check(Consumer.labels() == listOf("left", "right"))
    check(Consumer.optionalNumbers() == listOf(1L, null))
    check(Guarded(null).required() == "")
    check(Guarded("ok").required() == "ok")
    check(Consumer.number() == 42L)
    check(Consumer.text() == "hello")
    check(Consumer.article(article) === article)
}
"#,
    );
    std::fs::write(dir.join("Main.kt"), kt).unwrap();
    run(Command::new("kotlinc").current_dir(&dir).args([
        "Main.kt",
        "-include-runtime",
        "-d",
        "probe.jar",
    ]));
    run(Command::new("java")
        .current_dir(&dir)
        .args(["-jar", "probe.jar"]));
}

#[test]
fn application_sidecar_supplies_the_generic_library_and_model_call() {
    let dir = scratch::dir("generic-sidecar");
    for sub in ["lib", "sig", "app/models", "db"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(
        dir.join("lib/box.rb"),
        std::str::from_utf8(SOURCE)
            .unwrap()
            .split("class Consumer")
            .next()
            .unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("sig/box.rbs"),
        SIG.split("class Consumer").next().unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("db/schema.rb"), "ActiveRecord::Schema.define do\n  create_table :articles do |t|\n    t.string :title\n  end\nend\n").unwrap();
    std::fs::write(dir.join("app/models/article.rb"), "class Article < ActiveRecord::Base\n  def self.boxed\n    Box.new(42)\n  end\n  def self.boxed_number\n    Box.new(42).value\n  end\nend\n").unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let method = app
        .models
        .iter()
        .flat_map(|m| m.methods())
        .find(|m| m.name.as_str() == "boxed_number")
        .unwrap();
    assert_eq!(method.body.ty, Some(Ty::Int));
    use roundhouse::project::{BuildTarget, target_files};
    let ruby = target_files(&app, &dir, BuildTarget::Ruby).unwrap();
    let sidecar = |file: &str| {
        &ruby
            .iter()
            .find(|(name, _)| name.ends_with(file))
            .unwrap()
            .1
    };
    let declaration = sidecar("app/models/box.rbs");
    let caller = sidecar("app/models/article.rbs");
    assert!(
        declaration.lines().any(|l| l.trim() == "class Box"),
        "{declaration}"
    );
    assert!(
        caller.contains("def self.boxed:") && !caller.contains("Box["),
        "{caller}"
    );
    let models = roundhouse::emit::ruby::emit_lowered_models(&app);
    let standalone = &models
        .iter()
        .find(|f| f.path.ends_with("article.rbs"))
        .unwrap()
        .content;
    assert!(
        standalone.contains("def self.boxed:") && !standalone.contains("Box["),
        "{standalone}"
    );
    // Both TypeScript backends already emitted the unparameterized
    // class. Parsing its binder must preserve the gradual field type.
    for target in [BuildTarget::Typescript, BuildTarget::TypescriptWorker] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let boxed = &files
            .iter()
            .find(|(name, _)| name.ends_with("app/models/box.ts"))
            .unwrap()
            .1;
        assert!(boxed.contains("value: any"), "{boxed}");
    }
    for (target, path, declaration, caller, signature) in [
        (
            BuildTarget::Rust,
            "src/models/box.rs",
            "struct Box<T>",
            "src/models/article.rs",
            "fn boxed_number() -> i64",
        ),
        (
            BuildTarget::Kotlin,
            "src/main/kotlin/app/models/Box.kt",
            "class Box<T>",
            "src/main/kotlin/app/models/Article.kt",
            "fun boxedNumber(): Long",
        ),
    ] {
        let (files, diagnostics) =
            roundhouse::emit::diagnostics::scope(|| target_files(&app, &dir, target).unwrap());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let boxed = &files
            .iter()
            .find(|(name, _)| name.ends_with(path))
            .unwrap()
            .1;
        let call = if target == BuildTarget::Rust {
            "self.value()"
        } else {
            "this.value()"
        };
        assert!(boxed.contains(call), "{boxed}");
        for (file, snippet) in [(path, declaration), (caller, signature)] {
            let (_, code) = files.iter().find(|(name, _)| name.ends_with(file)).unwrap();
            assert!(code.contains(snippet), "{file} lacks {snippet}");
        }
    }
}

#[test]
fn constructors_reserve_trailing_arguments_and_match_nullable_patterns() {
    for (signature, params, args) in [
        (
            "*String labels, T value",
            "*labels, value",
            "\"a\", \"b\", 42",
        ),
        ("?String label, T value", "label = nil, value", "42"),
        ("T? value", "value", "42"),
        (
            "?String label, T value, tag: Integer",
            "label = nil, value, tag:",
            "42, tag: 0",
        ),
        ("Hash[Symbol, T] value", "value", "{tag: 42}"),
    ] {
        let source = format!(
            "class Holder\n def initialize({params})\n @value = value\n end\nend\nclass Use\n def self.run\n Holder.new({args})\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder[Integer]\nend"
        );
        let classes = parse_library_with_rbs(source.as_bytes(), &sig, "holder.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].methods[0].body.ty.as_ref().unwrap()),
            "Holder[Integer]",
            "{signature}"
        );
    }
}

#[test]
fn rust_library_only_project_provides_view_imports() {
    use roundhouse::project::{BuildTarget, target_files};
    let dir = scratch::dir("library-only");
    for sub in ["lib", "sig"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(
        dir.join("lib/box.rb"),
        std::str::from_utf8(SOURCE)
            .unwrap()
            .split("class Consumer")
            .next()
            .unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.join("sig/box.rbs"),
        SIG.split("class Consumer").next().unwrap(),
    )
    .unwrap();
    let mut app = roundhouse::ingest::ingest_app(&dir).unwrap();
    roundhouse::analyze::Analyzer::new(&app).analyze(&mut app);
    let files = target_files(&app, &dir, BuildTarget::Rust).unwrap();
    for file in ["src/models/box.rs", "src/views/mod.rs"] {
        assert!(files.iter().any(|(name, _)| name.ends_with(file)), "{file}");
    }
}

#[test]
fn block_parameters_keep_the_constructed_receiver_arguments() {
    use roundhouse::expr::ExprNode;
    let classes = parse_library_with_rbs(
        br#"
class Holder
  def initialize(item)
    @item = item
  end
  def visit
    yield @item
  end
end
class Caller
  def self.probe
    Holder.new(42).visit { |item| item }
  end
end
"#,
        r#"
class Holder[T]
  def initialize: (T item) -> void
  def visit: () { (T) -> void } -> void
end
class Caller
  def self.probe: () -> void
end
"#,
        "visit.rb",
    )
    .unwrap();
    let ExprNode::Send {
        block: Some(block), ..
    } = &*classes[1].methods[0].body.node
    else {
        panic!("expected visit block")
    };
    let ExprNode::Lambda { body, .. } = &*block.node else {
        panic!("expected lambda")
    };
    assert_eq!(body.ty, Some(Ty::Int));
}

#[test]
fn splats_do_not_bind_the_entire_array_as_one_argument() {
    for (param, signature) in [("value", "T value"), ("*items", "*T items")] {
        let src = format!(
            "class Holder\n def initialize({param})\n end\nend\nclass Use\n def self.run\n Holder.new(*[42])\n end\nend"
        );
        let sig = format!(
            "class Holder[T]\n def initialize: ({signature}) -> void\nend\nclass Use\n def self.run: () -> Holder\nend"
        );
        let classes = parse_library_with_rbs(src.as_bytes(), &sig, "splat.rb").unwrap();
        assert_eq!(
            print_ty(classes[1].methods[0].body.ty.as_ref().unwrap()),
            "Holder",
            "{signature}"
        );
    }
}

#[test]
fn generic_mixed_arrays_use_the_same_value_boxing_as_other_arrays() {
    let source = std::str::from_utf8(SOURCE)
        .unwrap()
        .replace("[1, nil]", r#"[1, "two"]"#);
    let sig = SIG.replace("Array[Integer?]", "Array[untyped]");
    let classes = parse_library_with_rbs(source.as_bytes(), &sig, "mixed.rb").unwrap();
    let rs = rust::emit_library_classes(&classes).unwrap();
    let line = rs.lines().find(|line| line.contains("two")).unwrap();
    assert!(line.matches("Value::").count() >= 2, "{line}");
}
