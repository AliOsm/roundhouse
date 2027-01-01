//! Exercise the query policy at the CLI boundary and in the residue ledger.
#[path = "support/prerequisite.rs"]
mod prerequisite;
#[path = "support/scratch.rs"]
mod scratch;

use roundhouse::ingest::ingest_app_from_tree;
use roundhouse::lower::arel::QueryOptimization;
use std::fs;
use std::process::Command;

const APPLICATION_RECORD: (&str, &str) = (
    "app/models/application_record.rb",
    "class ApplicationRecord < ActiveRecord::Base\n  self.abstract_class = true\nend\n",
);
const ROUTES: (&str, &str) = ("config/routes.rb", "Rails.application.routes.draw do\nend\n");

const APP: &[(&str, &str)] = &[
    APPLICATION_RECORD,
    (
        "app/models/article.rb",
        r#"class Article < ApplicationRecord
  def self.featured_count
    Article.where(title: "Ruby").count
  end
end
"#,
    ),
    (
        "db/schema.rb",
        r#"ActiveRecord::Schema.define do
  create_table "articles" do |t|
    t.string "title", null: false
  end
end
"#,
    ),
    ROUTES,
];

fn write_app(dir: &std::path::Path, files: &[(&str, &str)]) -> std::path::PathBuf {
    let input = dir.join("input");
    for (name, body) in files {
        let path = input.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    input
}

fn emit_ruby(input: &std::path::Path, out: &std::path::Path, flags: &[&str]) {
    let result = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
        .args(["--target", "ruby"])
        .args(flags)
        .arg(input)
        .arg("-o")
        .arg(out)
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
}

fn run_sqlite(out: &std::path::Path, checks: &str) {
    if !Command::new("ruby").args(["-rsqlite3", "-e", "1"]).status().is_ok_and(|s| s.success()) {
        prerequisite::missing("ruby with the sqlite3 gem not available");
        return;
    }
    let run = Command::new("ruby")
        .current_dir(out)
        .arg("-e")
        .arg(format!(
            r#"
require File.expand_path("main", Dir.pwd)
Main.configure_default_adapter!
{checks}
"#
        ))
        .output()
        .unwrap();
    assert!(run.status.success(), "{}: {}", out.display(), String::from_utf8_lossy(&run.stderr));
}

#[test]
fn ruby_cli_keeps_optimized_reads_by_default() {
    let dir = scratch::dir("query-policy");
    let input = write_app(&dir, APP);
    let body = |label: &str, flags: &[&str]| {
        let out = dir.join(label);
        emit_ruby(&input, &out, flags);
        let model = fs::read_to_string(out.join("app/models/article.rb")).unwrap();
        model
            .split_once("def self.featured_count\n")
            .unwrap()
            .1
            .split_once("\n  end")
            .unwrap()
            .0
            .to_owned()
    };
    let default = body("default", &[]);
    assert!(
        default.contains("SELECT COUNT(*) FROM articles WHERE title"),
        "{default}"
    );
    assert_eq!(body("on", &["--query-optimization", "on"]), default);
    let off = body("off", &["--query-optimization=off"]);
    assert!(!off.contains("SELECT "), "{off}");
    assert!(
        off.contains("ActiveRecord::Relation.new(Article).where(") && off.contains(".count"),
        "{off}"
    );

    for label in ["on", "off"] {
        run_sqlite(
            &dir.join(label),
            r#"
Db.exec("INSERT INTO articles (title) VALUES ('Ruby'), ('C'), ('Ruby')")
raise "wrong count" unless Article.featured_count == 2
"#,
        );
    }
}

#[test]
fn the_ledger_uses_the_same_query_policy_as_emission() {
    let count = || {
        let mut app = ingest_app_from_tree(
            APP.iter()
                .map(|(name, body)| ((*name).into(), body.as_bytes().to_vec()))
                .collect(),
        )
        .unwrap();
        roundhouse::session::analyze_and_lower(&mut app)
            .iter()
            .filter(|d| d.message.contains("relation chain stays dynamic"))
            .count()
    };
    assert_eq!(QueryOptimization::Off.with(count), 1);
    assert_eq!(count(), 0);
}

#[test]
fn cli_rejects_unknown_policies_and_unsupported_modes() {
    for flags in [
        &["--target", "ruby", "--query-optimization=maybe"][..],
        &["--target", "rust", "--query-optimization=off"],
        &["--target", "ruby", "--query-optimization"],
        &["--site", "--query-optimization=off"],
        &["--archives", "ruby,rust", "--query-optimization=off"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_roundhouse"))
            .args(flags)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).starts_with("roundhouse: --query-optimization")
        );
    }
}

const BLOCK_APP: &[(&str, &str)] = &[
    APPLICATION_RECORD,
    ROUTES,
    (
        "db/schema.rb",
        r#"ActiveRecord::Schema.define do
  create_table "articles" do |t|
    t.string "title"
  end
  create_table "comments" do |t|
    t.string "title"
  end
end
"#,
    ),
    ("app/models/comment.rb", "class Comment < ApplicationRecord; end\n"),
    (
        "app/models/article.rb",
        r#"class Article < ApplicationRecord
  def self.comment
    Comment.class_eval do
      rows = where(id: 1)
      rows.first
    end
  end

  def self.via_local
    model = Comment
    model.instance_eval { rows = where(id: 1); rows.first }
  end

  def self.matching_count
    Comment.instance_exec(where(id: 1).first.title) do |title|
      where(title: title).count
    end
  end

  def self.comment_by_title
    Comment.module_exec { find_by(title: "inner") }
  end

  def self.explicit_finder
    Comment.module_eval { Article.find_by_title("outer") }
  end

  def self.implicit_finder
    Comment.class_eval { find_by_title("inner") }
  end

  def self.comment_stats
    Comment.class_exec { [count, all.count, exists?(title: "inner"), where.not(id: 1).count] }
  end

  def self.explicit_article
    Comment.class_exec { Article.where(id: 1).first }
  end
end
"#,
    ),
];

#[test]
fn assigned_relation_follows_block_self() {
    use roundhouse::expr::ExprNode;
    use roundhouse::rbs::print_ty;

    let mut app = ingest_app_from_tree(
        BLOCK_APP.iter().map(|(name, body)| ((*name).into(), body.as_bytes().to_vec())).collect(),
    )
    .unwrap();
    let _ = roundhouse::session::analyze_and_lower_for(
        &mut app,
        roundhouse::project::BuildTarget::Rust,
    );
    let article = app.models.iter().find(|m| m.name.0.as_str() == "Article").unwrap();
    let method = article.methods().find(|m| m.name.as_str() == "comment").unwrap();
    let ExprNode::Send { block: Some(block), .. } = &*method.body.node else {
        panic!("expected class_eval")
    };
    let ExprNode::Lambda { body, .. } = &*block.node else { panic!("expected block") };
    let ExprNode::Seq { exprs } = &*body.node else { panic!("expected assignment and read") };
    let [_, read] = exprs.as_slice() else { panic!("expected assignment and read") };
    let ExprNode::Send { recv: Some(rows), .. } = &*read.node else {
        panic!("expected rows.first")
    };
    assert_eq!(print_ty(rows.ty.as_ref().unwrap()), "Relation[Comment]");
    assert_eq!(print_ty(read.ty.as_ref().unwrap()), "Comment?");
}

#[test]
fn ruby_queries_follow_block_self_with_and_without_optimization() {
    let dir = scratch::dir("query-block-self");
    let input = write_app(&dir, BLOCK_APP);
    for policy in ["on", "off"] {
        let out = dir.join(policy);
        emit_ruby(&input, &out, &["--query-optimization", policy]);
        run_sqlite(
            &out,
            r#"
Db.exec("INSERT INTO articles (title) VALUES ('outer')")
Db.exec("INSERT INTO comments (title) VALUES ('inner'), ('outer'), ('outer')")
raise "wrong class_eval receiver" unless Article.comment.title == "inner"
raise "wrong instance_eval receiver" unless Article.via_local.title == "inner"
raise "wrong argument or block receiver" unless Article.matching_count == 2
raise "wrong finder receiver" unless Article.comment_by_title.is_a?(Comment)
raise "lost explicit finder" unless Article.explicit_finder.is_a?(Article)
raise "lost bare finder" unless Article.implicit_finder.is_a?(Comment)
raise "wrong query roots" unless Article.comment_stats == [3, 3, true, 2]
raise "lost explicit receiver" unless Article.explicit_article.title == "outer"
"#,
        );
    }
}
