# Optional coverage survey for the Rust application binding. Run oracle.rb first.
require "fileutils"
require "open3"
require "tmpdir"
require_relative "fixtures"

def write_app(root, c)
  files = {
    "db/schema.rb" => RelationMatrix.schema(c),
    "config/routes.rb" => "Rails.application.routes.draw do\n  resources :articles, only: [:index]\nend\n",
    "config/importmap.rb" => "pin \"application\"\n",
    "app/controllers/articles_controller.rb" => c["controller"] ||
      "class ArticlesController < ActionController::Base\n  def index\n  end\nend\n",
    "app/views/articles/index.html.erb" => "<p>Articles</p>\n"
  }
  RelationMatrix.models(c).each { |name, body| files["app/models/#{name}.rb"] = body }
  files["app/services/article_filter.rb"] = c["service"] if c["service"]
  files.each do |name, body|
    path = File.join(root, name)
    FileUtils.mkdir_p(File.dirname(path))
    File.write(path, body)
  end
end

# Exercise the generated public method without editing its body. Extend this
# driver when a new result or argument shape becomes reachable.
def driver(c, method)
  signature = method.match(/\Apub fn query_rows\(([^{}\n]*)\) -> Option<Article> \{/)
  return unless signature
  params = signature[1].split(", ")
  return if params.any? { |param| !param.include?(": ") || param.match?(/\bself\b/) }
  calls = c.fetch("examples").map do |args, _|
    return unless args.size == params.size
    values = args.zip(params).map do |arg, param|
      case arg
      when Integer then arg.to_s
      when String then JSON.generate(arg) + (param.end_with?(": &str") ? "" : ".to_string()")
      else return
      end
    end
    <<~RS
      #{RelationMatrix.seed(c).map { |sql| "Db::exec(#{JSON.generate(sql)});" }.join("\n")}
      Db::capture_sql_start();
      let row = Article::query_rows(#{values.join(", ")});
      let sql = Db::capture_sql_take();
      assert!(!sql.is_empty());
      println!("{}", serde_json::json!(row.map(|r| r.id)));
    RS
  end
  <<~RS
    use app::{db::{setup_test_db, Db}, models::Article, schema_sql::CREATE_TABLES};
    fn main() {
      setup_test_db(CREATE_TABLES);
      #{calls.join}
    }
  RS
end

def probe(cli, root, target, c)
  write_app(File.join(root, "input"), c)
  out, err, status = Open3.capture3(cli, "--target", "rust", "--with-ar-shared-runtime",
                                   "--query-optimization=off", "input", "-o", "rust", chdir: root)
  unless status.success?
    errors = err.lines.grep(/error\[/)
    raise "unexpected CLI failure: #{out}#{err}" unless status.exitstatus == 1 && !errors.empty?
    if c.fetch("key") == "pluck-dynamic" && errors.one? && errors.first.match?(/\bdynamic_pluck\b/)
      return ["expected_diagnostic", errors.first.strip]
    end
    return ["rejected", errors.map { |line| line.strip.delete_prefix("roundhouse: ").delete_prefix("#{root}/") }]
  end

  project = File.join(root, "rust")
  model = File.read(File.join(project, "src/models/article.rs"))
  method = model[/pub fn #{Regexp.escape(c.fetch("name"))}\(.*?\n    }/m]
  source = method && driver(c, method)
  return ["needs_driver", method] unless source

  library = File.join(project, "src/relation.rs")
  shared = File.exist?(library) && File.read(library).include?("bind_model!(crate::models::Article);") &&
           method.match?(/Article::(?:r#where|where_not|where_sql)\(/)
  FileUtils.mkdir_p(File.join(project, "examples"))
  File.write(File.join(project, "examples/matrix.rs"), source)
  # All generated packages are called app. Reuse dependencies, never the previous app.
  _, err, status = Open3.capture3("cargo", "clean", "-q", "-p", "app", "--target-dir", target, chdir: project)
  return ["build_failed", err] unless status.success?
  out, err, status = Open3.capture3("cargo", "run", "--quiet", "--target-dir", target,
                                   "--example", "matrix", chdir: project)
  unless status.success?
    state = err.include?("could not compile") ? "build_failed" : "execution_failed"
    return [state, err.lines.last(60).join]
  end

  actual = out.lines.map do |line|
    id = JSON.parse(line)
    id.nil? ? nil : "Article##{id}"
  end
  return ["mismatch", actual] unless actual.eql?(c.fetch("examples").map(&:last))
  [shared ? "shared" : "ordinary", actual]
rescue JSON::ParserError => e
  ["invalid_output", e.message]
end

abort "usage: ruby rust.rb PATH_TO_ROUNDHOUSE" unless ARGV.size == 1
cli = File.realpath(ARGV.first)
results = {}
Dir.mktmpdir("relation-matrix") do |dir|
  target = File.join(dir, "target")
  RelationMatrix.cases.each do |c|
    Dir.mktmpdir("app", dir) do |root|
      state, details = probe(cli, root, target, c)
      key = c.fetch("key")
      warn "#{key}: #{state}"
      results[key] = { status: state, details: details }
    end
  end
end
puts JSON.pretty_generate(results)
warn results.values.map { |r| r[:status] }.tally.inspect
complete = results.all? do |key, result|
  result[:status] == (key == "pluck-dynamic" ? "expected_diagnostic" : "shared")
end
exit 1 unless complete
