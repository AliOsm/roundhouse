//! What `cookies[:k] = { value:, path:, … }` sends: `WANT` is what the same controller sends under Rails 8.1.4, each line's
//! attributes in one case and order, as which comes first is the server's to choose.

use super::emit_and_run;

const CONTROLLER: &str = r##"class JarsController < ApplicationController
  def write
    case params[:kind]
    when "bare" then cookies[:k] = "a b/é"
    when "options" then cookies[:k] = { value: "v", path: "/x", httponly: true, same_site: :strict, expires: Time.utc(2030, 1, 2, 3, 4, 5) }
    when "domain" then cookies[:k] = { value: "v", domain: "example.com" }
    when "all" then cookies[:k] = { value: "v", domain: :all }
    when "list" then cookies[:k] = { value: "v", domain: ["other.test", ".example.com"] }
    when "no_same_site" then cookies[:k] = { value: "v", same_site: nil }
    when "max_age" then cookies[:k] = { value: "v", max_age: 60 }
    when "secure" then cookies[:k] = { value: "v", secure: true }
    when "again"
      cookies[:k] = { value: "v", httponly: true, path: "/x" }
      cookies[:k] = "w"
    when "signed" then cookies.signed[:k] = { value: "v", path: "/x", httponly: true }
    when "permanent" then cookies.permanent[:k] = { value: "v", path: "/x" }
    when "delete" then cookies.delete(:k, path: "/x", domain: "example.com")
    end
    render plain: "ok"
  end

  def read
    render plain: ["a", "__Host-s", "b"].map { |name| "#{name}=#{cookies[name]}" }.join("|")
  end
end
"##;

/// The kind, the request's Cookie header, and the line: "" where none is sent. A signed value and a permanent date are left out.
pub const WANT: &str = r##"WANT = [
  ["bare", "", "k=a+b%2F%C3%A9; path=/; samesite=lax"],
  ["options", "", "k=v; expires=wed, 02 jan 2030 03:04:05 gmt; httponly; path=/x; samesite=strict"],
  ["domain", "", "k=v; domain=example.com; path=/; samesite=lax"],
  ["all", "", "k=v; domain=example.com; path=/; samesite=lax"],
  ["list", "", "k=v; domain=.example.com; path=/; samesite=lax"],
  ["no_same_site", "", "k=v; path=/"],
  ["max_age", "", "k=v; max-age=60; path=/; samesite=lax"],
  ["again", "", "k=w; path=/; samesite=lax"],
  ["signed", "", "httponly; path=/x; samesite=lax"],
  ["permanent", "", "k=v; path=/x; samesite=lax"],
  ["secure", "", ""],
  ["delete", "", ""],
  ["bare", "k=a+b%2F%C3%A9", ""],
  ["again", "k=w", "k=w; path=/; samesite=lax"],
  ["delete", "k=w", "k=; domain=example.com; expires=thu, 01 jan 1970 00:00:00 gmt; max-age=0; path=/x; samesite=lax"]
]
def seen(kind, line)
  return "" if line.nil?
  parts = line.split("; ")
  rest = parts.drop(1).map { |item| item.downcase }.sort
  rest = rest.reject { |item| item.start_with?("expires=") } if kind == "permanent"
  kind == "signed" ? rest.join("; ") : ([parts[0].to_s] + rest).join("; ")
end
"##;

pub fn app() -> emit_and_run::Overlay {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "    resources :comments, only: [:create, :destroy]\n  end\n",
            "    resources :comments, only: [:create, :destroy]\n  end\n  %w[write read].each { |a| get \"/jars/#{a}\" => \"jars##{a}\" }\n",
        )
        .write("app/controllers/jars_controller.rb", CONTROLLER)
}
