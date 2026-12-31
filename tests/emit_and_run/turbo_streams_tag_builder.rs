//! End-to-end CRuby tests for `ActiveSupport.on_load(:turbo_streams_tag_builder)`
//! custom actions, rebuilt built-ins, controller/view lookup prefixes,
//! `ViewContext#render` extra-kwarg dropping, `render_template` precedence
//! (including `content = false` with `target.respond_to?(:render_in)`), and
//! byte-for-byte parity against live `turbo-rails 2.0.23`.

use super::emit_and_run;

const FAQIEH_INITIALIZER: &str = r#"ActiveSupport.on_load :turbo_streams_tag_builder do
  def toast(message, type:)
    @view_context.turbo_stream_action_tag(:toast, message: message, type: type)
  end

  def download(url, **attributes)
    @view_context.turbo_stream_action_tag(:download, url: url, **attributes)
  end

  def invalidate(frame_id)
    @view_context.turbo_stream_action_tag(:invalidate, target: frame_id)
  end

  def insert_in_order(target, content = nil, order_by:, **rendering, &block)
    template = render_template(target, content, **rendering, &block)
    turbo_stream_action_tag :insert_in_order, target: target, template: template, "order-by": order_by
  end
end
"#;

const EXTRA_INITIALIZER: &str = r#"ActiveSupport.on_load(:turbo_streams_tag_builder) do
  include CustomStreamActions
end
"#;

const CUSTOM_MODULE: &str = r#"module CustomStreamActions
  def highlight(target)
    action :highlight, target
  end

  def highlight_all(targets)
    action_all :highlight, targets
  end

  def morph_replace(target, body)
    replace(target, body, method: :morph)
  end

  def card_preview(target, note:)
    html = @view_context.render(partial: "note_card", locals: { note: note })
    turbo_stream_action_tag(:card_preview, target: target, template: html)
  end

  def format_probe(target)
    html = @view_context.render(partial: "probe")
    turbo_stream_action_tag(:format_probe, target: target, template: html)
  end

  def html_probe(target)
    template = render_template(target, partial: "probe")
    turbo_stream_action_tag(:html_probe, target: target, template: template)
  end
end
"#;

#[test]
fn custom_actions_end_to_end_controllers_views_prefixes_and_builtins() {
    emit_and_run::real_blog()
        .write("config/initializers/turbo_streams.rb", FAQIEH_INITIALIZER)
        .write("config/initializers/turbo_streams_extra.rb", EXTRA_INITIALIZER)
        .write("lib/custom_stream_actions.rb", CUSTOM_MODULE)
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            r#"Rails.application.routes.draw do
  namespace :media do
    resources :segment_notes, only: %i[create] do
      collection do
        get :mixed
        get :download_stream
        get :fallback_mutation
        get :included_actions
        get :formats_check
      end
    end
  end
"#,
        )
        .write(
            "app/controllers/media/segment_notes_controller.rb",
            r#"module Media
  class SegmentNotesController < ApplicationController
    def create
      @note = Article.first
      @show_toast = params[:toast] == "1"
    end

    def mixed
      @note = Article.first
      render turbo_stream: [
        turbo_stream.replace("row", partial: "note_card", locals: { note: @note }),
        turbo_stream.toast("Saved!", type: :success)
      ]
    end

    def download_stream
      render turbo_stream: turbo_stream.download("/exports/1.txt", "file-name": "notes.txt", "data-track": "yes")
    end

    def fallback_mutation
      @clicks = 0
      # Ivar mutation causes `view_calls` to decline, exercising the
      # `controller_to_library/rewrites.rs` fallback path with `self.turbo_stream`.
      render turbo_stream: [
        turbo_stream.toast("click-#{@clicks += 1}", type: :info),
        turbo_stream.insert_in_order("ordered", order_by: @clicks += 1) { "<b>block</b>".html_safe }
      ]
    end

    def included_actions
      article = Article.first
      render turbo_stream: [
        turbo_stream.highlight([article, :special]),
        turbo_stream.highlight_all([article, :special]),
        turbo_stream.morph_replace("box", "<b>hi</b>"),
        turbo_stream.card_preview("preview", note: article)
      ]
    end

    def formats_check
      render turbo_stream: [
        turbo_stream.format_probe("from_vc"),
        turbo_stream.html_probe("from_rt")
      ]
    end
  end
end
"#,
        )
        .write(
            "app/views/media/segment_notes/_note_card.html.erb",
            "<div class=\"note\"><%= note.title %></div>",
        )
        .write(
            "app/views/media/segment_notes/_probe.html.erb",
            "HTML_PROBE",
        )
        .write(
            "app/views/media/segment_notes/_probe.turbo_stream.erb",
            "STREAM_PROBE",
        )
        .write(
            "app/views/media/segment_notes/create.turbo_stream.erb",
            r#"<%= turbo_stream.invalidate("notes_frame") %>
<%= turbo_stream.insert_in_order("notes_list", order_by: 42, partial: "note_card", locals: { note: @note }) %>
<%= turbo_stream.insert_in_order("notes_block", order_by: 7) do %><span><%= @note.title %></span><% end %>
<% if @show_toast %>
<%= turbo_stream.toast("Created", type: :success) %>
<% end %>
"#,
        )
        .write(
            "test/controllers/media_segment_notes_controller_test.rb",
            r##"require "test_helper"

class MediaSegmentNotesControllerTest < ActionDispatch::IntegrationTest
  setup { @article = Article.first }

  test "turbo_stream.erb view lowers bare partials, blocks, invalidate, and conditional toast" do
    post media_segment_notes_url(format: :turbo_stream, toast: "1")
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="invalidate" target="notes_frame"><template></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream order-by="42" action="insert_in_order" target="notes_list"><template><div class="note">#{@article.title}</div></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream order-by="7" action="insert_in_order" target="notes_block"><template><span>#{@article.title}</span></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream message="Created" type="success" action="toast"><template></template></turbo-stream>)

    post media_segment_notes_url(format: :turbo_stream, toast: "0")
    refute_includes response.body, %(action="toast")
  end

  test "controller mixed array with built-in partial and custom toast" do
    get mixed_media_segment_notes_url(format: :turbo_stream)
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="replace" target="row"><template><div class="note">#{@article.title}</div></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream message="Saved!" type="success" action="toast"><template></template></turbo-stream>)
  end

  test "controller hyphenated keyword rest attributes" do
    get download_stream_media_segment_notes_url(format: :turbo_stream)
    assert_equal %(<turbo-stream url="/exports/1.txt" file-name="notes.txt" data-track="yes" action="download"><template></template></turbo-stream>), response.body
  end

  test "view_calls declined fallback preserves custom action and block" do
    get fallback_mutation_media_segment_notes_url(format: :turbo_stream)
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream message="click-1" type="info" action="toast"><template></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream order-by="2" action="insert_in_order" target="ordered"><template><b>block</b></template></turbo-stream>)
  end

  test "included module actions, untouched array target/targets, rebuilt morph built-in, and bare partial prefix" do
    get included_actions_media_segment_notes_url(format: :turbo_stream)
    assert_includes response.body, %(<turbo-stream action="highlight" target="special_article_#{@article.id}"><template></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="highlight" targets="#special_article_#{@article.id}"><template></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream method="morph" action="replace" target="box"><template><b>hi</b></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="card_preview" target="preview"><template><div class="note">#{@article.title}</div></template></turbo-stream>)
  end

  test "request format precedence in @view_context.render vs formats: [:html] in render_template" do
    get formats_check_media_segment_notes_url(format: :turbo_stream)
    assert_includes response.body, %(<turbo-stream action="format_probe" target="from_vc"><template>STREAM_PROBE</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="html_probe" target="from_rt"><template>HTML_PROBE</template></turbo-stream>)
  end

  test "no-controller standalone TagBuilder context" do
    tb = Turbo::Streams::TagBuilder.new(Turbo::Streams::ViewContext.new)
    assert_equal %(<turbo-stream message="Broadcast" type="info" action="toast"><template></template></turbo-stream>), tb.toast("Broadcast", type: :info)
  end
end
"##,
        )
        .run_test("test/controllers/media_segment_notes_controller_test.rb")
        .assert_passes();
}

#[test]
fn render_template_precedence_and_render_plain_parity_with_turbo_rails() {
    emit_and_run::real_blog()
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            r#"Rails.application.routes.draw do
  get "/stream_parity/plain_unescaped", to: "stream_parity#plain_unescaped"
  get "/stream_parity/plain_extra_kw", to: "stream_parity#plain_extra_kw"
"#,
        )
        .write(
            "app/controllers/stream_parity_controller.rb",
            r#"class StreamParityController < ApplicationController
  def plain_unescaped
    render plain: turbo_stream.replace("row", "<i>y</i>")
  end

  def plain_extra_kw
    render plain: turbo_stream.replace("row", partial: "items/row", locals: { a: 1 }, article: 2)
  end
end
"#,
        )
        .write(
            "app/views/items/_row.html.erb",
            "ROW:a=<%= a %>:article=<%= local_assigns[:article].inspect %>",
        )
        .write(
            "app/views/items/_box.html.erb",
            "<div class=\"box\" data-t=\"<%= local_assigns[:t] %>\"><%= yield %></div>",
        )
        .write(
            "app/views/items/_outer.html.erb",
            "<section><%= yield %></section>",
        )
        .write(
            "app/views/articles/_article.html.erb",
            "<article><%= article.title %></article>",
        )
        .write(
            "app/views/articles/_article.turbo_stream.erb",
            "WRONG_TURBO_STREAM_ARTICLE",
        )
        .write(
            "test/controllers/stream_parity_controller_test.rb",
            r##"require "test_helper"

class StreamParityControllerTest < ActionDispatch::IntegrationTest
  test "render plain: turbo_stream.replace unescaped content matches turbo-rails 2.0.23" do
    get "/stream_parity/plain_unescaped"
    assert_equal %(<turbo-stream action="replace" target="row"><template><i>y</i></template></turbo-stream>), response.body
  end

  test "render plain: turbo_stream.replace with partial: drops non-render extra kwargs" do
    get "/stream_parity/plain_extra_kw"
    assert_equal %(<turbo-stream action="replace" target="row"><template>ROW:a=1:article=nil</template></turbo-stream>), response.body
  end
end
"##,
        )
        .run_test("test/controllers/stream_parity_controller_test.rb")
        .assert_passes();

    // Verify full `render_template` precedence matrix (including `content = false`
    // with `target.respond_to?(:render_in)`!) and compare directly against live
    // `turbo-rails 2.0.23` when available.
    emit_and_run::real_blog()
        .write(
            "app/views/items/_row.html.erb",
            "<%# locals: (a: nil, article: nil) -%>ROW:a=<%= a %>:article=<%= article.inspect %>",
        )
        .write(
            "app/views/items/_box.html.erb",
            "<div class=\"box\" data-t=\"<%= local_assigns[:t] %>\"><%= yield %></div>",
        )
        .write(
            "app/views/items/_outer.html.erb",
            "<section><%= yield %></section>",
        )
        .write(
            "app/views/articles/_article.html.erb",
            "<article><%= article.title %></article>",
        )
        .write(
            "app/views/articles/_article.turbo_stream.erb",
            "WRONG_TURBO_STREAM_ARTICLE",
        )
        .run_ruby(
            r##"
article = Article.create!(title: "Precedence", body: "long enough body text")
vc = Turbo::Streams::ViewContext.new(nil, prefixes: ["items"], formats: [:turbo_stream])
tb = Turbo::Streams::TagBuilder.new(vc)

# Initializer adds :html while preserving :turbo_stream first.
raise "formats=#{vc.formats.inspect}" unless vc.formats == [:turbo_stream, :html]

target_ri = Object.new
def target_ri.to_s; "t_ri"; end
def target_ri.render_in(_vc, &b); "TARGET_RI(#{b ? b.call : :none})"; end

content_ri = Object.new
def content_ri.render_in(_vc, &b); "CONTENT_RI(#{b ? b.call : :none})"; end

checks = [
  # 1. target.render_in wins over block, options, and allow_inferred_rendering: false when content is nil.
  [
    tb.action(:custom, target_ri, allow_inferred_rendering: false, partial: "items/row", locals: { a: 1 }) { "BLK" },
    %(<turbo-stream action="custom" target="t_ri"><template>TARGET_RI(BLK)</template></turbo-stream>)
  ],
  # 2. content = false with target.respond_to?(:render_in) MUST NOT call target.render_in (returns empty template).
  [
    tb.replace(target_ri, false),
    %(<turbo-stream action="replace" target="t_ri"><template></template></turbo-stream>)
  ],
  # 3. content = false with block takes block.
  [
    tb.replace("row", false) { "BLK_WITH_FALSE" },
    %(<turbo-stream action="replace" target="row"><template>BLK_WITH_FALSE</template></turbo-stream>)
  ],
  # 4. content.render_in(&block) takes precedence over content string/record.
  [
    tb.replace("row", content_ri) { "IN" },
    %(<turbo-stream action="replace" target="row"><template>CONTENT_RI(IN)</template></turbo-stream>)
  ],
  # 5. Record content respects allow_inferred_rendering: true (uses formats: :html, not :turbo_stream!) vs false.
  [
    tb.action(:custom, "slot", article, allow_inferred_rendering: true),
    %(<turbo-stream action="custom" target="slot"><template><article>Precedence</article></template></turbo-stream>)
  ],
  [
    tb.action(:custom, "slot", article, allow_inferred_rendering: false),
    %(<turbo-stream action="custom" target="slot"><template>#{article}</template></turbo-stream>)
  ],
  # 6. Block with locals: only takes @view_context.capture(&block), escaping unsafe strings.
  [
    tb.replace("row", locals: { t: "ignored" }) { "<b>unsafe</b>" },
    %(<turbo-stream action="replace" target="row"><template>&lt;b&gt;unsafe&lt;/b&gt;</template></turbo-stream>)
  ],
  [
    tb.replace("row", locals: { t: "ignored" }) { "<b>safe</b>".html_safe },
    %(<turbo-stream action="replace" target="row"><template><b>safe</b></template></turbo-stream>)
  ],
  # 7. Block with partial: wraps block using partial as layout (escaping unsafe strings, keeping html_safe).
  [
    tb.replace("row", partial: "items/box", locals: { t: "hi" }) { "INNER" },
    %(<turbo-stream action="replace" target="row"><template><div class="box" data-t="hi">INNER</div></template></turbo-stream>)
  ],
  [
    tb.replace("row", partial: "items/box", locals: { t: "hi" }) { "<b>x</b>" },
    %(<turbo-stream action="replace" target="row"><template><div class="box" data-t="hi">&lt;b&gt;x&lt;/b&gt;</div></template></turbo-stream>)
  ],
  [
    tb.replace("row", partial: "items/box", locals: { t: "hi" }) { "<b>x</b>".html_safe },
    %(<turbo-stream action="replace" target="row"><template><div class="box" data-t="hi"><b>x</b></div></template></turbo-stream>)
  ],
  # 8. Block with BOTH layout: and partial: — layout: wins over partial:.
  [
    tb.replace("row", layout: "items/outer", partial: "items/box", locals: { t: "hi" }) { "INNER" },
    %(<turbo-stream action="replace" target="row"><template><section>INNER</section></template></turbo-stream>)
  ],
  # 9. render_record(target) uses formats: :html (not :turbo_stream) when allow_inferred_rendering is true.
  [
    tb.replace(article),
    %(<turbo-stream action="replace" target="article_#{article.id}"><template><article>Precedence</article></template></turbo-stream>)
  ],
  # 10. Unescaped positional content & extra kwargs next to partial: dropped.
  [
    tb.replace("row", "<i>y</i>"),
    %(<turbo-stream action="replace" target="row"><template><i>y</i></template></turbo-stream>)
  ],
  [
    tb.replace("row", partial: "row", locals: { a: 1 }, article: 2),
    %(<turbo-stream action="replace" target="row"><template>ROW:a=1:article=nil</template></turbo-stream>)
  ],
  # 11. plain: (unescaped) vs html: (escaped) options.
  [
    tb.replace("row", plain: "<b>p</b>"),
    %(<turbo-stream action="replace" target="row"><template><b>p</b></template></turbo-stream>)
  ],
  [
    tb.replace("row", html: "<b>h</b>"),
    %(<turbo-stream action="replace" target="row"><template>&lt;b&gt;h&lt;/b&gt;</template></turbo-stream>)
  ],
  # 12. remove and remove_all built on action / action_all.
  [
    tb.remove([article, :special]),
    %(<turbo-stream action="remove" target="special_article_#{article.id}"></turbo-stream>)
  ],
  [
    tb.remove_all(".stale"),
    %(<turbo-stream action="remove" targets=".stale"></turbo-stream>)
  ],
]

wrong = checks.each_with_index.reject { |(got, want), _| got == want }
raise wrong.map { |(got, want), i| "case #{i + 1}: got=#{got.inspect} want=#{want.inspect}" }.join("\n") unless wrong.empty?
"##,
        )
        .assert_passes();

    // Direct live turbo-rails 2.0.23 oracle comparison for `replace("row", "<i>y</i>")`,
    // extra kwargs next to `partial:`, and `content = false` + `target.render_in`.
    let oracle = emit_and_run::ruby()
        .args([
            "-e",
            r##"
begin
  require "active_support/all"
  require "action_view"
  require "action_view/testing/resolvers"
  spec = Gem::Specification.find_by_name("turbo-rails")
rescue Gem::LoadError, LoadError
  puts "SKIP"
  exit 0
end
module Turbo; module Streams; end; def self.current_request_id; nil; end; end
$LOAD_PATH.unshift(File.join(spec.full_gem_path, "app/helpers"))
$LOAD_PATH.unshift(File.join(spec.full_gem_path, "app/models"))
require "turbo/streams/action_helper"
require "turbo/streams/tag_builder"

resolver = ActionView::FixtureResolver.new(
  "items/_row.html.erb" => "ROW:a=<%= a %>:article=<%= local_assigns[:article].inspect %>",
  "items/_box.html.erb" => "<div class=\"box\" data-t=\"<%= local_assigns[:t] %>\"><%= yield %></div>",
  "items/_outer.html.erb" => "<section><%= yield %></section>",
)
lookup = ActionView::LookupContext.new([resolver])
lookup.prefixes = ["items"]
vc = ActionView::Base.with_empty_template_cache.new(lookup, {}, nil)
vc.extend(Turbo::Streams::ActionHelper)
tb = Turbo::Streams::TagBuilder.new(vc)

target_ri = Object.new
def target_ri.to_s; "t_ri"; end
def target_ri.render_in(_vc, &b); "TARGET_RI(#{b ? b.call : :none})"; end

pairs = [
  [tb.replace("row", "<i>y</i>"), %(<turbo-stream action="replace" target="row"><template><i>y</i></template></turbo-stream>)],
  [tb.replace("row", partial: "items/row", locals: { a: 1 }, article: 2), %(<turbo-stream action="replace" target="row"><template>ROW:a=1:article=nil</template></turbo-stream>)],
  [tb.replace(target_ri, false), %(<turbo-stream action="replace" target="t_ri"><template></template></turbo-stream>)],
  [tb.replace("row", layout: "items/outer", partial: "items/box", locals: { t: "hi" }) { "INNER" }, %(<turbo-stream action="replace" target="row"><template><section>INNER</section></template></turbo-stream>)],
]
wrong = pairs.reject { |got, want| got == want }
raise wrong.inspect unless wrong.empty?
puts "OK"
"##,
        ])
        .output()
        .expect("run live turbo-rails oracle");
    assert!(
        oracle.status.success(),
        "live turbo-rails oracle failed: {}\n{}",
        String::from_utf8_lossy(&oracle.stdout),
        String::from_utf8_lossy(&oracle.stderr)
    );
}
