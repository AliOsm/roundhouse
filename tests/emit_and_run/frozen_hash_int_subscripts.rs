//! End-to-end Ruby runtime test for frozen Hash constant integer subscript
//! folding (`CONST[:key]`, `CONST.fetch(:key)`, `1..CONST[:key]`) across both
//! a tableless `ActiveModel::Model` under `app/values/` and an
//! `ActiveRecord::Base` model, checking exact boundary lengths and zero
//! diagnostics.

use super::emit_and_run;
use roundhouse::project::BuildTarget;

const NOTIFICATION: &str = r#"class Notification
  include ActiveModel::Model

  MAX_LENGTHS = { title: 8, body: 12, path: 6 }.freeze

  attr_accessor :title, :body, :path

  validates :title, presence: true, length: { maximum: MAX_LENGTHS[:title] }
  validates :body, length: { maximum: MAX_LENGTHS.fetch(:body) }
  validates :path, length: { in: 1..MAX_LENGTHS[:path] }

  def title_cap
    limit = MAX_LENGTHS[:title]
    limit
  end
end
"#;

const SHARED_LIMITS: &str = r#"module SharedLimits
  ARTICLE = { title: 10, body_min: 5 }.freeze
end
"#;

const ARTICLE: &str = r#"class Article < ApplicationRecord
  has_many :comments, dependent: :destroy

  MAX_LENGTHS = { body: 25 }.freeze

  broadcasts_to ->(_article) { "articles" }, inserts_by: :prepend

  validates :title, presence: true, length: { in: 1..SharedLimits::ARTICLE[:title] }
  validates :body, presence: true, length: {
    minimum: SharedLimits::ARTICLE.fetch(:body_min),
    maximum: MAX_LENGTHS[:body]
  }
end
"#;

const SCRIPT: &str = r##"
def check(label, got, want)
  raise "#{label}: #{got.inspect} (want #{want.inspect})" unless got == want
end

# 1. Tableless ActiveModel::Model under app/values/
ok = Notification.new(title: "12345678", body: "123456789012", path: "123456")
check("notification exact upper bounds valid", ok.valid?, true)
check("notification runtime element read", ok.title_cap, 8)

too_long_title = Notification.new(title: "123456789", body: "ok", path: "a")
check("notification title max+1 invalid", too_long_title.valid?, false)
check("notification title error", too_long_title.errors[:title], ["is too long (maximum is 8 characters)"])

too_long_body = Notification.new(title: "ok", body: "1234567890123", path: "a")
check("notification body fetch max+1 invalid", too_long_body.valid?, false)
check("notification body error", too_long_body.errors[:body], ["is too long (maximum is 12 characters)"])

empty_path = Notification.new(title: "ok", body: "ok", path: "")
check("notification path min-1 invalid", empty_path.valid?, false)
check("notification path short error", empty_path.errors[:path], ["is too short (minimum is 1 character)"])

long_path = Notification.new(title: "ok", body: "ok", path: "1234567")
check("notification path max+1 invalid", long_path.valid?, false)
check("notification path long error", long_path.errors[:path], ["is too long (maximum is 6 characters)"])

# 2. ActiveRecord::Base model with cross-file + local frozen Hash bounds
good_article = Article.new(title: "1234567890", body: "12345")
check("article exact bounds valid", good_article.valid?, true)

max_body_article = Article.new(title: "a", body: "a" * 25)
check("article body exact max valid", max_body_article.valid?, true)

long_title_article = Article.new(title: "12345678901", body: "12345")
check("article title max+1 invalid", long_title_article.valid?, false)
check("article title error", long_title_article.errors[:title], ["is too long (maximum is 10 characters)"])

short_body_article = Article.new(title: "ok", body: "1234")
check("article body min-1 invalid", short_body_article.valid?, false)
check("article body short error", short_body_article.errors[:body], ["is too short (minimum is 5 characters)"])

long_body_article = Article.new(title: "ok", body: "a" * 26)
check("article body max+1 invalid", long_body_article.valid?, false)
check("article body long error", long_body_article.errors[:body], ["is too long (maximum is 25 characters)"])

puts "frozen hash int subscripts passed"
"##;

fn overlay() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .write("app/values/notification.rb", NOTIFICATION)
        .write("app/models/shared_limits.rb", SHARED_LIMITS)
        .write("app/models/article.rb", ARTICLE)
}

#[test]
fn frozen_hash_int_subscripts_emit_cleanly_and_validate_boundaries() {
    let (_emitted, errors) = overlay().emit(BuildTarget::Ruby);
    assert!(errors.is_empty(), "expected zero emit errors: {errors:#?}");
    let warnings = overlay().ingest_warnings();
    assert!(
        !warnings.iter().any(|w| w.contains("length:")),
        "expected no length validation warnings: {warnings:#?}"
    );

    let run = overlay().run_ruby(SCRIPT);
    run.assert_passes();
    assert!(
        run.stdout.contains("frozen hash int subscripts passed"),
        "{}",
        run.stdout
    );
}
