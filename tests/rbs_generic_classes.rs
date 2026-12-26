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
  def initialize(value)
    @value = value
  end

  def value
    @value
  end
end

class Consumer
  def self.number
    Box.new(42).value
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
  def initialize: (T value) -> void
  def value: () -> T
end

class Consumer
  def self.number: () -> Integer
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
    assert!(kt.contains("class Box<T>(value: T)"), "{kt}");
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
    rs.push_str(
        r#"
#[derive(Clone)]
struct Article { id: i64 }
fn main() {
    let number: i64 = Box::new(42_i64).value();
    assert_eq!(number, 42);
    let text = Box::new(String::from("hello"));
    assert_eq!(text.value(), "hello");
    assert_eq!(text.value(), "hello");
    let article: Article = Box::new(Article { id: 7 }).value();
    assert_eq!(article.id, 7);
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
    std::fs::write(dir.join("app/models/article.rb"), "class Article < ActiveRecord::Base\n  def self.boxed_number\n    Box.new(42).value\n  end\nend\n").unwrap();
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
        for (file, snippet) in [(path, declaration), (caller, signature)] {
            let (_, code) = files.iter().find(|(name, _)| name.ends_with(file)).unwrap();
            assert!(code.contains(snippet), "{file} lacks {snippet}");
        }
    }
}
