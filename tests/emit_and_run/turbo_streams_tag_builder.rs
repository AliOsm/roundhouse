//! End-to-end CRuby tests for `ActiveSupport.on_load(:turbo_streams_tag_builder)`
//! custom actions, rebuilt built-ins, controller/view lookup prefixes,
//! `ViewContext#render` extra-kwarg dropping, `render_template` precedence
//! (including `content = false` with `target.respond_to?(:render_in)`), and
//! byte-for-byte parity against live `turbo-rails 2.0.23`.

#[path = "../support/prerequisite.rs"]
mod prerequisite;

use super::emit_and_run;

const CUSTOM_ACTIONS_INITIALIZER: &str = r#"ActiveSupport.on_load :turbo_streams_tag_builder do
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

  def raw_script
    "<script>x</script>"
  end

  def joined_unsafe
    [
      turbo_stream_action_tag(:toast, message: "a"),
      turbo_stream_action_tag(:invalidate, target: "f")
    ].join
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
        .write("config/initializers/turbo_streams.rb", CUSTOM_ACTIONS_INITIALIZER)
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
        get :unsafe_template
        get :unsafe_controller
        get :direct_builders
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

    def unsafe_template
    end

    def unsafe_controller
      render turbo_stream: [
        turbo_stream.raw_script,
        turbo_stream.joined_unsafe
      ]
    end

    def direct_builders
      render plain: [
        Turbo::Streams::TagBuilder.new(view_context).update("x", "y"),
        Turbo::Streams::TagBuilder.new(helpers).update("x", "y"),
        Turbo::Streams::TagBuilder.new(ApplicationController.helpers).update("x", "y")
      ].join("\n")
    end
  end
end
"#,
        )
        .write(
            "app/views/media/segment_notes/unsafe_template.turbo_stream.erb",
            r#"<%= turbo_stream.raw_script %>
<%= turbo_stream.joined_unsafe %>
<%= turbo_stream.toast("Safe", type: :info) %>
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

  test "plain non-html_safe custom action return is escaped in turbo_stream.erb but raw in controller render" do
    get unsafe_template_media_segment_notes_url(format: :turbo_stream)
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, "&lt;script&gt;x&lt;/script&gt;"
    refute_includes response.body, "<script>x</script>"
    assert_includes response.body, %(&lt;turbo-stream message=&quot;a&quot; action=&quot;toast&quot;&gt;&lt;template&gt;&lt;/template&gt;&lt;/turbo-stream&gt;&lt;turbo-stream action=&quot;invalidate&quot; target=&quot;f&quot;&gt;&lt;template&gt;&lt;/template&gt;&lt;/turbo-stream&gt;)
    assert_includes response.body, %(<turbo-stream message="Safe" type="info" action="toast"><template></template></turbo-stream>)

    get unsafe_controller_media_segment_notes_url(format: :turbo_stream)
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, "<script>x</script>"
    assert_includes response.body, %(<turbo-stream message="a" action="toast"><template></template></turbo-stream><turbo-stream action="invalidate" target="f"><template></template></turbo-stream>)
  end

  test "direct TagBuilder.new(view_context) and TagBuilder.new(helpers) work without NoMethodError" do
    get direct_builders_media_segment_notes_url
    want = %(<turbo-stream action="update" target="x"><template>y</template></turbo-stream>)
    assert_equal [want, want, want].join("\n"), response.body
    assert_equal want, Turbo::Streams::TagBuilder.new(ActionView::Base.new).update("x", "y")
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
            "app/views/layouts/_only_in_layouts.html.erb",
            "<L><%= yield %></L>",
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
            "app/views/layouts/_only_in_layouts.html.erb",
            "<L><%= yield %></L>",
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
  # 13. Non-String block returns yield nil from capture -> empty template / empty layout yield.
  [
    vc.capture { 5 },
    nil
  ],
  [
    vc.capture { nil },
    nil
  ],
  [
    tb.replace("row") { 5 },
    %(<turbo-stream action="replace" target="row"><template></template></turbo-stream>)
  ],
  [
    tb.replace("row", partial: "items/box") { 5 },
    %(<turbo-stream action="replace" target="row"><template><div class="box" data-t=""></div></template></turbo-stream>)
  ],
  # 14. View-level layout: resolves via controller prefixes (NOT layouts/).
  [
    vc.render(layout: "box", locals: { t: "p" }) { "X" },
    %(<div class="box" data-t="p">X</div>)
  ],
  [
    vc.render(partial: "row", layout: "box", locals: { a: 1, t: "p" }),
    %(<div class="box" data-t="p">ROW:a=1:article=nil</div>)
  ],
]

wrong = checks.each_with_index.reject { |(got, want), _| got == want }
raise wrong.map { |(got, want), i| "case #{i + 1}: got=#{got.inspect} want=#{want.inspect}" }.join("\n") unless wrong.empty?

# Verify view-level layout: does NOT search layouts/ for block or partial renders.
[
  [:layout_block, -> { vc.render(layout: "only_in_layouts") { "X" } }],
  [:partial_layout, -> { vc.render(partial: "row", layout: "only_in_layouts") }],
].each do |label, fn|
  raised = false
  begin
    fn.call
  rescue NameError, NoMethodError
    raised = true
  end
  raise "expected #{label} not to resolve layouts/_only_in_layouts" unless raised
end
"##,
        )
        .assert_passes();

    // Direct live turbo-rails 2.0.23 oracle comparison for `replace("row", "<i>y</i>")`,
    // extra kwargs next to `partial:`, and `content = false` + `target.render_in`.
    let mut cmd = emit_and_run::ruby();
    cmd.args([
        "-e",
        r##"
begin
  require "active_support/all"
  require "action_dispatch"
  require "action_view"
  require "action_view/testing/resolvers"
  Mime::Type.register "text/vnd.turbo-stream.html", :turbo_stream unless Mime[:turbo_stream]
  spec = Gem::Specification.find_by_name("turbo-rails")
rescue Gem::LoadError, LoadError => e
  puts "SKIP: #{e.message}"
  exit 77
end
module Turbo; module Streams; end; def self.current_request_id; nil; end; end
$LOAD_PATH.unshift(File.join(spec.full_gem_path, "app/helpers"))
$LOAD_PATH.unshift(File.join(spec.full_gem_path, "app/models"))
require "turbo/streams/action_helper"
require "turbo/streams/tag_builder"

Turbo::Streams::TagBuilder.class_eval do
  def raw_script
    "<script>x</script>"
  end
  def joined_unsafe
    [turbo_stream_action_tag(:toast, message: "a"), turbo_stream_action_tag(:invalidate, target: "f")].join
  end
  def safe_toast
    turbo_stream_action_tag(:toast, message: "Safe", type: :info)
  end
end

resolver = ActionView::FixtureResolver.new(
  "items/_row.html.erb" => "ROW:a=<%= a %>:article=<%= local_assigns[:article].inspect %>",
  "items/_box.html.erb" => "<div class=\"box\" data-t=\"<%= local_assigns[:t] %>\"><%= yield %></div>",
  "items/_outer.html.erb" => "<section><%= yield %></section>",
  "layouts/_only_in_layouts.html.erb" => "<L><%= yield %></L>",
  "items/unsafe.turbo_stream.erb" => "<%= turbo_stream.raw_script %>\n<%= turbo_stream.joined_unsafe %>\n<%= turbo_stream.safe_toast %>",
)
lookup = ActionView::LookupContext.new([resolver])
lookup.prefixes = ["items"]
vc = ActionView::Base.with_empty_template_cache.new(lookup, {}, nil)
vc.extend(Turbo::Streams::ActionHelper)
tb = Turbo::Streams::TagBuilder.new(vc)
vc.define_singleton_method(:turbo_stream) { tb }

target_ri = Object.new
def target_ri.to_s; "t_ri"; end
def target_ri.render_in(_vc, &b); "TARGET_RI(#{b ? b.call : :none})"; end

pairs = [
  [tb.replace("row", "<i>y</i>"), %(<turbo-stream action="replace" target="row"><template><i>y</i></template></turbo-stream>)],
  [tb.replace("row", partial: "items/row", locals: { a: 1 }, article: 2), %(<turbo-stream action="replace" target="row"><template>ROW:a=1:article=nil</template></turbo-stream>)],
  [tb.replace(target_ri, false), %(<turbo-stream action="replace" target="t_ri"><template></template></turbo-stream>)],
  [tb.replace("row", layout: "items/outer", partial: "items/box", locals: { t: "hi" }) { "INNER" }, %(<turbo-stream action="replace" target="row"><template><section>INNER</section></template></turbo-stream>)],
  [vc.capture { 5 }, nil],
  [tb.replace("row") { 5 }, %(<turbo-stream action="replace" target="row"><template></template></turbo-stream>)],
  [tb.replace("row", partial: "items/box") { 5 }, %(<turbo-stream action="replace" target="row"><template><div class="box" data-t=""></div></template></turbo-stream>)],
  [vc.render(layout: "box", locals: { t: "p" }) { "X" }, %(<div class="box" data-t="p">X</div>)],
  [vc.render(partial: "row", layout: "box", locals: { a: 1, t: "p" }), %(<div class="box" data-t="p">ROW:a=1:article=nil</div>)],
  [
    vc.render(template: "items/unsafe", formats: [:turbo_stream]),
    "&lt;script&gt;x&lt;/script&gt;\n&lt;turbo-stream message=&quot;a&quot; action=&quot;toast&quot;&gt;&lt;template&gt;&lt;/template&gt;&lt;/turbo-stream&gt;&lt;turbo-stream action=&quot;invalidate&quot; target=&quot;f&quot;&gt;&lt;template&gt;&lt;/template&gt;&lt;/turbo-stream&gt;\n<turbo-stream message=\"Safe\" type=\"info\" action=\"toast\"><template></template></turbo-stream>"
  ],
  [tb.raw_script, "<script>x</script>"],
  [tb.joined_unsafe, %(<turbo-stream message="a" action="toast"><template></template></turbo-stream><turbo-stream action="invalidate" target="f"><template></template></turbo-stream>)],
]
wrong = pairs.reject { |got, want| got == want }
raise wrong.inspect unless wrong.empty?
[
  -> { vc.render(layout: "only_in_layouts") { "X" } },
  -> { vc.render(partial: "row", layout: "only_in_layouts") },
].each do |fn|
  raised = false
  begin
    fn.call
  rescue ActionView::MissingTemplate
    raised = true
  end
  raise "expected ActionView::MissingTemplate for layouts/_only_in_layouts" unless raised
end
puts "OK"
"##,
    ]);
    let Some(oracle) = prerequisite::output_of(&mut cmd) else {
        return;
    };
    let stdout = String::from_utf8_lossy(&oracle.stdout);
    let stderr = String::from_utf8_lossy(&oracle.stderr);
    if oracle.status.code() == Some(77) || stdout.trim_start().starts_with("SKIP") {
        prerequisite::missing("turbo-rails gem (live oracle)");
        return;
    }
    assert!(
        oracle.status.success() && stdout.trim() == "OK",
        "live turbo-rails oracle failed (status={:?}): stdout={stdout}\nstderr={stderr}",
        oracle.status
    );
}

#[test]
fn real_stream_calls_folder_keeps_escaping_and_lookup_prefix() {
    emit_and_run::real_blog()
        .write(
            "config/initializers/turbo_streams.rb",
            r#"ActiveSupport.on_load(:turbo_streams_tag_builder) do
  def raw_script
    "<script>x</script>"
  end

  def badge_tag(target, **rendering)
    template = render_template(target, **rendering)
    turbo_stream_action_tag(:badge_tag, target: target, template: template)
  end
end
"#,
        )
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            r#"Rails.application.routes.draw do
  get "/stream_calls", to: "stream_calls#index"
  get "/stream_calls/controller_raw", to: "stream_calls#controller_raw"
"#,
        )
        .write(
            "app/controllers/stream_calls_controller.rb",
            r#"class StreamCallsController < ApplicationController
  def index
  end

  def controller_raw
    render turbo_stream: turbo_stream.raw_script
  end
end
"#,
        )
        .write(
            "app/views/stream_calls/_badge.html.erb",
            "<span class=\"sc-badge\">STREAM_CALLS_BADGE</span>",
        )
        .write(
            "app/views/stream_calls/index.turbo_stream.erb",
            r#"<%= turbo_stream.raw_script %>
<%= turbo_stream.badge_tag("slot", partial: "badge") %>
"#,
        )
        .write(
            "test/controllers/stream_calls_controller_test.rb",
            r##"require "test_helper"

class StreamCallsControllerTest < ActionDispatch::IntegrationTest
  test "real app/views/stream_calls template escapes unsafe output and keeps stream_calls lookup prefix" do
    get "/stream_calls", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, "&lt;script&gt;x&lt;/script&gt;"
    refute_includes response.body, "<script>x</script>"
    assert_includes response.body, %(<turbo-stream action="badge_tag" target="slot"><template><span class="sc-badge">STREAM_CALLS_BADGE</span></template></turbo-stream>)
  end

  test "synthesized controller stream_call in same app still passes raw output through" do
    get "/stream_calls/controller_raw", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_equal "<script>x</script>", response.body
  end
end
"##,
        )
        .run_test("test/controllers/stream_calls_controller_test.rb")
        .assert_passes();
}

#[test]
fn inherited_controller_action_uses_child_partial_overrides() {
    emit_and_run::real_blog()
        .write(
            "config/initializers/turbo_streams.rb",
            r#"ActiveSupport.on_load(:turbo_streams_tag_builder) do
  def body_row(target)
    html = @view_context.render(partial: "row")
    turbo_stream_action_tag(:body_row, target: target, template: html)
  end

  def custom_card(target, **rendering)
    template = render_template(target, **rendering)
    turbo_stream_action_tag(:custom_card, target: target, template: template)
  end

  def toast(message, type:)
    @view_context.turbo_stream_action_tag(:toast, message: message, type: type)
  end

  def panel(target, body:)
    turbo_stream_action_tag(:panel, target: target, template: body)
  end
end
"#,
        )
        .edit(
            "config/routes.rb",
            "Rails.application.routes.draw do\n",
            r#"Rails.application.routes.draw do
  get "/parent/show_stream", to: "parent#show_stream"
  get "/parent/nested_render_arg", to: "parent#nested_render_arg"
  get "/parent/inherited_tpl", to: "parent#inherited_tpl"
  get "/child/show_stream", to: "child#show_stream"
  get "/child/only_child_stream", to: "child#only_child_stream"
  get "/child/inherited_tpl", to: "child#inherited_tpl"
  namespace :admin do
    get "/child/show_stream", to: "child#show_stream"
  end
"#,
        )
        .write(
            "app/controllers/parent_controller.rb",
            r#"class ParentController < ApplicationController
  def show_stream
    render turbo_stream: [
      turbo_stream.body_row("from_body"),
      turbo_stream.custom_card("from_kwarg", partial: "row"),
      turbo_stream.custom_card("from_shared", partial: "shared_parent")
    ]
  end

  def only_child_stream
    render turbo_stream: turbo_stream.custom_card("child_only", partial: "only_child")
  end

  def nested_render_arg
    render turbo_stream: [
      turbo_stream.toast(helpers.render(partial: "toast_body"), type: :info),
      turbo_stream.panel("p", body: view_context.render(partial: "toast_body")),
      turbo_stream.toast(render_to_string(partial: "toast_body"), type: :success)
    ]
  end

  def inherited_tpl
  end
end
"#,
        )
        .write(
            "app/controllers/child_controller.rb",
            r#"class ChildController < ParentController
end
"#,
        )
        .write(
            "app/controllers/admin/child_controller.rb",
            r#"module Admin
  class ChildController < ::ParentController
  end
end
"#,
        )
        .write("app/views/parent/_row.html.erb", "PARENT_ROW")
        .write("app/views/parent/_shared_parent.html.erb", "SHARED_PARENT")
        .write("app/views/parent/_toast_body.html.erb", "PARENT_TOAST_BODY")
        .write(
            "app/views/parent/inherited_tpl.turbo_stream.erb",
            r#"<%= turbo_stream.body_row("tpl_body") %>
<%= turbo_stream.custom_card("tpl_kwarg", partial: "row") %>
"#,
        )
        .write("app/views/child/_row.html.erb", "CHILD_ROW")
        .write("app/views/child/_only_child.html.erb", "ONLY_CHILD_PARTIAL")
        .write("app/views/admin/child/_row.html.erb", "ADMIN_CHILD_ROW")
        .write(
            "test/controllers/inherited_stream_controller_test.rb",
            r##"require "test_helper"

class InheritedStreamControllerTest < ActionDispatch::IntegrationTest
  test "ParentController renders parent partials" do
    get "/parent/show_stream", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="body_row" target="from_body"><template>PARENT_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_kwarg"><template>PARENT_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_shared"><template>SHARED_PARENT</template></turbo-stream>)
  end

  test "ChildController inheriting ParentController action picks child partials and falls back to parent" do
    get "/child/show_stream", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="body_row" target="from_body"><template>CHILD_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_kwarg"><template>CHILD_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_shared"><template>SHARED_PARENT</template></turbo-stream>)
  end

  test "ChildController inheriting ParentController action resolves child-only bare partial" do
    get "/child/only_child_stream", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_equal %(<turbo-stream action="custom_card" target="child_only"><template>ONLY_CHILD_PARTIAL</template></turbo-stream>), response.body
  end

  test "Admin::ChildController inheriting ParentController action picks admin/child partial and falls back to parent" do
    get "/admin/child/show_stream", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="body_row" target="from_body"><template>ADMIN_CHILD_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_kwarg"><template>ADMIN_CHILD_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="from_shared"><template>SHARED_PARENT</template></turbo-stream>)
  end

  test "nested render and render_to_string(partial: bare) inside custom action args qualify against controller" do
    get "/parent/nested_render_arg", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream message="PARENT_TOAST_BODY" type="info" action="toast"><template></template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="panel" target="p"><template>PARENT_TOAST_BODY</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream message="PARENT_TOAST_BODY" type="success" action="toast"><template></template></turbo-stream>)
  end

  test "ChildController rendering inherited parent turbo_stream.erb template picks child partial overrides" do
    get "/parent/inherited_tpl", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="body_row" target="tpl_body"><template>PARENT_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="tpl_kwarg"><template>PARENT_ROW</template></turbo-stream>)

    get "/child/inherited_tpl", as: :turbo_stream
    assert_equal "text/vnd.turbo-stream.html", response.media_type
    assert_includes response.body, %(<turbo-stream action="body_row" target="tpl_body"><template>CHILD_ROW</template></turbo-stream>)
    assert_includes response.body, %(<turbo-stream action="custom_card" target="tpl_kwarg"><template>CHILD_ROW</template></turbo-stream>)
  end
end
"##,
        )
        .run_test("test/controllers/inherited_stream_controller_test.rb")
        .assert_passes();
}
