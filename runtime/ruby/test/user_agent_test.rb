# frozen_string_literal: true
# The `useragent` + `platform_agent` port, user-agent string by
# user-agent string.
#
# A FRAMEWORK test (`tests/runtime_ruby_unit.rs` runs every file under
# `runtime/ruby/test/` on each `cargo test`), not one that ships into an
# emitted tree.
#
# WHY THIS FILE EXISTS, and it is the IPAddr port's reason. A port is
# exactly the thing that fails quietly: a browser classified wrong
# renders the wrong PWA instructions and nothing raises. So the
# expectations are not written here — they are the REAL GEMS' answers,
# in `fixtures/user_agents.txt`, one row per string:
#
#   ua|browser|platform|os|version|ios?|android?|mac?|chrome?|firefox?|
#     safari?|edge?|apple_messages?|mobile?|desktop?|windows?|
#     operating_system
#
# The last twelve columns are campfire's `ApplicationPlatform`, which is
# what actually reaches the views — the port has to agree about the
# derived predicates, not just the four raw readers.
#
# REGENERATE, never hand-edit, with the gems installed:
#
#     require "active_support"
#     require "active_support/core_ext/module/delegation"
#     require "user_agent"
#     require "platform_agent"
#     # …paste campfire's ApplicationPlatform…
#     # …then print the row for each ua…
#
# THE TWO ROWS THAT WOULD HAVE BEEN WRITTEN WRONG BY HAND, and the
# argument for generating the file at all:
#
#   * modern Edge (`Edg/140.0.0.0`) reports its browser as **Chrome**.
#     `Browsers::Edge.extend?` tests `product == "Edge"` and the modern
#     token is `Edg`, so campfire's `edge?` is FALSE on current Edge.
#   * Firefox on iOS (`FxiOS/126.0`) reports **Safari**, because iOS
#     Firefox is WebKit and `Browsers::Webkit` claims it first, so
#     campfire's `firefox?` is FALSE there.
#
# Both are the gems' behaviour, so both are campfire's behaviour on
# Rails, and reproducing them is the whole point of a port.
require_relative "test_helper"
require_relative "../user_agent"
require_relative "../action_controller/browser_blocker"

# campfire's `app/models/application_platform.rb`, verbatim — the
# subclass is what the fixture's derived columns were generated from,
# and it is also the only exercise `PlatformAgent`'s private `match?`
# and `user_agent` get.
class ApplicationPlatformFixture < PlatformAgent
  def ios?
    match?(/iPhone|iPad/)
  end

  def android?
    match?(/Android/)
  end

  def mac?
    match?(/Macintosh/)
  end

  def chrome?
    user_agent.browser.match?(/Chrome/)
  end

  def firefox?
    user_agent.browser.match?(/Firefox|FxiOS/)
  end

  def safari?
    user_agent.browser.match?(/Safari/)
  end

  def edge?
    user_agent.browser.match?(/Edg/)
  end

  def apple_messages?
    match?(/facebookexternalhit/i) && match?(/Twitterbot/i)
  end

  def mobile?
    ios? || android?
  end

  def desktop?
    !mobile?
  end

  def windows?
    operating_system == "Windows"
  end

  def operating_system
    case user_agent.platform
    when /Android/   then "Android"
    when /iPad/      then "iPad"
    when /iPhone/    then "iPhone"
    when /Macintosh/ then "macOS"
    when /Windows/   then "Windows"
    when /CrOS/      then "ChromeOS"
    else
      os =~ /Linux/ ? "Linux" : os
    end
  end
end

class UserAgentTest < Minitest::Test
  ROWS = File.readlines(
    File.expand_path("fixtures/user_agents.txt", __dir__), chomp: true
  ).reject(&:empty?).map { |line| line.split("|", -1) }

  def test_the_fixture_is_not_empty
    # A fixture that failed to load would make every assertion below
    # vacuous, and a green run would mean nothing.
    assert_operator ROWS.length, :>=, 26, "fixture rows"
  end

  def test_each_user_agent_matches_the_gems
    ROWS.each do |row|
      ua = row[0]
      agent = UserAgent.parse(ua)
      platform = ApplicationPlatformFixture.new(ua)
      actual = [
        agent.browser.to_s, agent.platform.to_s, agent.os.to_s,
        agent.version.to_s,
        platform.ios?, platform.android?, platform.mac?,
        platform.chrome?, platform.firefox?, platform.safari?,
        platform.edge?, platform.apple_messages?, platform.mobile?,
        platform.desktop?, platform.windows?,
        platform.operating_system.to_s
      ].map(&:to_s)
      assert_equal row[1..], actual, "for #{ua}"
    end
  end

  # An empty or nil string is the gem's `DEFAULT_USER_AGENT`, not a
  # crash — campfire calls `ApplicationPlatform.new(request.user_agent)`
  # and a request can carry no User-Agent header at all.
  def test_a_missing_user_agent_parses_as_the_default
    [nil, "", "   "].each do |ua|
      agent = UserAgent.parse(ua)
      assert_equal "Mozilla", agent.browser, "browser for #{ua.inspect}"
      assert_equal "4.0", agent.version, "version for #{ua.inspect}"
    end
    assert_equal false, ApplicationPlatformFixture.new(nil).ios?
  end

  # `Browsers::Base#bot?` and `Version#<=>`, the two the gem answers
  # for Rails' `allow_browser`; expectations are the gem's own output.
  def test_bot_and_version_comparison_match_the_gem
    assert_equal true, UserAgent.parse("Googlebot/2.1 (+http://www.google.com/bot.html)").bot?
    assert_equal false, UserAgent.parse("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:109.0) Gecko/20100101 Firefox/114.0").bot?
    assert_equal true, UserAgent.version_below?("114.0", "121")
    assert_equal false, UserAgent.version_below?("17.2", "17.2")
    assert_equal true, UserAgent.version_below?("17.2", "17.10")
    assert_equal true, UserAgent.version_below?("4.0b2", "4.0")
    assert_equal false, UserAgent.version_below?("121.0.1", "121")
    # Matches live useragent 0.16.11 + ActionPack 8.1 allow_browser:
    # Version.new("Unknown") < Version.new("1") is true.
    assert_equal true, UserAgent.version_below?("Unknown", "1")
  end

  # actionpack's `BrowserBlocker` over the port: campfire's floors, the
  # two agents its sessions test sends, a bot, and a header with no
  # version to report.
  def test_browser_blocker_gates_on_the_floors
    floors = { "safari" => "17.2", "chrome" => "120", "firefox" => "121", "opera" => "104", "ie" => "false" }
    firefox114 = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:109.0) Gecko/20100101 Firefox/114.0"
    safari172 = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.2 Safari/605.1.15"
    assert_equal true, ActionController::BrowserBlocker.blocked?(firefox114, floors)
    assert_equal false, ActionController::BrowserBlocker.blocked?(safari172, floors)
    assert_equal true, ActionController::BrowserBlocker.blocked?("Mozilla/5.0 (Windows NT 10.0; Trident/7.0; rv:11.0) like Gecko", floors)
    assert_equal false, ActionController::BrowserBlocker.blocked?("Googlebot/2.1 (+http://www.google.com/bot.html)", floors)
    assert_equal false, ActionController::BrowserBlocker.blocked?(nil, floors)
    assert_equal false, ActionController::BrowserBlocker.blocked?("Roundhouse Test", floors)
  end

  # Expectations below were generated directly against `useragent 0.16.11`.
  VERSION_CASES = [
    [nil, true, [], "", "#<UserAgent::Version >"],
    ["", true, [], "", "#<UserAgent::Version >"],
    ["   ", true, [], "   ", "#<UserAgent::Version    >"],
    ["\t\n", true, [], "\t\n", "#<UserAgent::Version \t\n>"],
    ["0", false, [0], "0", "#<UserAgent::Version 0>"],
    ["1", false, [1], "1", "#<UserAgent::Version 1>"],
    ["1.2", false, [1, 2], "1.2", "#<UserAgent::Version 1.2>"],
    ["4.0", false, [4, 0], "4.0", "#<UserAgent::Version 4.0>"],
    ["4.0.0", false, [4, 0, 0], "4.0.0", "#<UserAgent::Version 4.0.0>"],
    ["4.0b2", false, [4, 0, "b2"], "4.0b2", "#<UserAgent::Version 4.0b2>"],
    ["4.0b10", false, [4, 0, "b10"], "4.0b10", "#<UserAgent::Version 4.0b10>"],
    ["4.0a9", false, [4, 0, "a9"], "4.0a9", "#<UserAgent::Version 4.0a9>"],
    ["17.2", false, [17, 2], "17.2", "#<UserAgent::Version 17.2>"],
    ["17.10", false, [17, 10], "17.10", "#<UserAgent::Version 17.10>"],
    ["46", false, [46], "46", "#<UserAgent::Version 46>"],
    ["121", false, [121], "121", "#<UserAgent::Version 121>"],
    ["121.0.1", false, [121, 0, 1], "121.0.1", "#<UserAgent::Version 121.0.1>"],
    ["126.0", false, [126, 0], "126.0", "#<UserAgent::Version 126.0>"],
    ["1.2.3.4.5.6", false, [1, 2, 3, 4, 5, 6], "1.2.3.4.5.6", "#<UserAgent::Version 1.2.3.4.5.6>"],
    ["1.2.3.4.5.7", false, [1, 2, 3, 4, 5, 7], "1.2.3.4.5.7", "#<UserAgent::Version 1.2.3.4.5.7>"],
    ["1.2.3.4.5.6.7", false, [1, 2, 3, 4, 5, 6, 7], "1.2.3.4.5.6.7", "#<UserAgent::Version 1.2.3.4.5.6.7>"],
    ["1.2.3.4.5.6.8", false, [1, 2, 3, 4, 5, 6, 8], "1.2.3.4.5.6.8", "#<UserAgent::Version 1.2.3.4.5.6.8>"],
    ["foo\n1.2", false, ["foo", 1, 2], "foo\n1.2", "#<UserAgent::Version foo\n1.2>"],
    ["\n1", true, [], "\n1", "#<UserAgent::Version \n1>"],
    ["1\n", false, [1], "1\n", "#<UserAgent::Version 1\n>"],
    ["a\n\nb", true, [], "a\n\nb", "#<UserAgent::Version a\n\nb>"],
    ["1\nfoo", false, [1, "foo"], "1\nfoo", "#<UserAgent::Version 1\nfoo>"],
    ["1.2a_b", false, [1, 2, "b"], "1.2a_b", "#<UserAgent::Version 1.2a_b>"],
    ["1a", false, ["1a"], "1a", "#<UserAgent::Version 1a>"],
    ["1.0-alpha-1", false, [1, 0, "alpha-1"], "1.0-alpha-1", "#<UserAgent::Version 1.0-alpha-1>"],
    ["1.0+build", false, [1, 0, "build"], "1.0+build", "#<UserAgent::Version 1.0+build>"],
    ["Unknown", false, ["Unknown"], "Unknown", "#<UserAgent::Version Unknown>"],
  ]

  PAIR_CASES = [
    ["4.0", "4.0.0", 0, false, false, true, false, true, false, true],
    ["4.0b2", "4.0", -1, false, false, true, true, true, false, false],
    ["4.0b2", "4.0b10", 1, false, false, true, false, false, true, true],
    ["4.0b2", "4.0a9", 1, false, false, true, false, false, true, true],
    ["17.2", "17.10", -1, false, false, true, true, true, false, false],
    ["121.0.1", "121", 1, false, false, true, false, false, true, true],
    ["1.2.3.4.5.6.7", "1.2.3.4.5.6.8", 0, false, false, true, false, true, false, true],
    ["1.2.3.4.5.6", "1.2.3.4.5.7", -1, false, false, true, true, true, false, false],
    ["Unknown", "1", -1, false, false, true, true, true, false, false],
    ["1", "Unknown", 1, false, false, true, false, false, true, true],
    ["Unknown", "Unknown", 0, true, true, false, false, true, false, true],
    ["Unknown", "Other", -1, false, false, true, true, true, false, false],
    ["Other", "Unknown", -1, false, false, true, true, true, false, false],
    ["0", "", 0, false, false, true, false, true, false, true],
    ["", "0", -1, false, false, true, true, true, false, false],
    ["", "", 0, true, true, false, false, true, false, true],
    ["", "  ", -1, false, false, true, true, true, false, false],
    ["  ", "", -1, false, false, true, true, true, false, false],
    ["  ", "  ", 0, true, true, false, false, true, false, true],
    ["1.0", "1", 0, false, false, true, false, true, false, true],
    ["foo\n1.2", "1.2", -1, false, false, true, true, true, false, false],
    ["1.2", "foo\n1.2", 1, false, false, true, false, false, true, true],
    ["1\nfoo", "1", -1, false, false, true, true, true, false, false],
    ["1", "1", 0, true, true, false, false, true, false, true],
  ]

  def test_version_construction_accessors_and_ivars_match_the_gem
    VERSION_CASES.each do |input, want_nil, want_a, want_str, want_inspect|
      v = UserAgent::Version.new(input)
      assert_equal want_nil, v.nil?, "nil? for #{input.inspect}"
      assert_equal want_a, v.to_a, "to_a for #{input.inspect}"
      assert_equal want_str, v.to_str, "to_str for #{input.inspect}"
      assert_equal want_str, v.to_s, "to_s for #{input.inspect}"
      assert_equal want_inspect, v.inspect, "inspect for #{input.inspect}"
      assert_equal [:@str, :@nil, :@sequences, :@comparable], v.instance_variables, "ivars for #{input.inspect}"
    end

    # No-argument default matches nil.
    d = UserAgent::Version.new
    assert_equal true, d.nil?
    assert_equal [], d.to_a
    assert_equal "", d.to_str
    assert_equal true, d == nil
    assert_equal true, d == ""

    # Wrapping an existing whitespace Version preserves its string even though v.nil? is true.
    v_spaces = UserAgent::Version.new("   ")
    wrapped = UserAgent::Version.new(v_spaces)
    assert_equal true, wrapped.nil?
    assert_equal "   ", wrapped.to_str
    assert_equal true, wrapped == v_spaces
    assert_equal true, wrapped.eql?(v_spaces)
    assert_equal true, wrapped == nil

    # Dup isolation on to_a and to_str.
    v = UserAgent::Version.new("1.2")
    a = v.to_a
    a << 99
    assert_equal [1, 2], v.to_a
    s = v.to_str
    s << ".3"
    assert_equal "1.2", v.to_str

    # Invalid constructors raise ArgumentError with the gem's exact message.
    [
      [123, "invalid value for Version: 123"],
      [:sym, "invalid value for Version: :sym"],
      [[], "invalid value for Version: []"],
      [{}, "invalid value for Version: {}"],
      [true, "invalid value for Version: true"],
      [false, "invalid value for Version: false"],
    ].each do |bad, expected_msg|
      err = assert_raises(ArgumentError) { UserAgent::Version.new(bad) }
      assert_equal expected_msg, err.message
    end
  end

  def test_version_comparisons_equality_and_between_match_the_gem
    PAIR_CASES.each do |a, b, cmp, eq, eql, neq, lt, lte, gt, gte|
      va = UserAgent::Version.new(a)
      vb = UserAgent::Version.new(b)
      assert_equal cmp, va <=> vb, "<=> #{a.inspect} vs #{b.inspect}"
      assert_equal eq, va == vb, "== #{a.inspect} vs #{b.inspect}"
      assert_equal eql, va.eql?(vb), "eql? #{a.inspect} vs #{b.inspect}"
      assert_equal neq, va != vb, "!= #{a.inspect} vs #{b.inspect}"
      assert_equal lt, va < vb, "< #{a.inspect} vs #{b.inspect}"
      assert_equal lte, va <= vb, "<= #{a.inspect} vs #{b.inspect}"
      assert_equal gt, va > vb, "> #{a.inspect} vs #{b.inspect}"
      assert_equal gte, va >= vb, ">= #{a.inspect} vs #{b.inspect}"
    end

    v = UserAgent::Version.new("4.0")
    assert_equal [true, false, false, false], [v == "4.0", v == "4.0.0", v == nil, v == 46]
    assert_equal [false, false, false], [v.eql?("4.0"), v.eql?(nil), v.eql?(46)]
    assert_equal [0, 0, -1, 1, nil], [v <=> "4.0", v <=> "4.0.0", v <=> "4.1", v <=> nil, v <=> 46]

    ve = UserAgent::Version.new("")
    vs = UserAgent::Version.new("  ")
    assert_equal [true, false, true, false, false], [ve == "", ve == "  ", ve == nil, ve.eql?(""), ve.eql?(nil)]
    assert_equal [true, false, true, false, false], [vs == "  ", vs == "", vs == nil, vs.eql?("  "), vs.eql?(nil)]

    assert_equal true, UserAgent::Version.new("10").between?("5", "20")
    assert_equal true, UserAgent::Version.new("10").between?(UserAgent::Version.new("10"), "10")
    assert_equal false, UserAgent::Version.new("4").between?("5", "20")
    assert_equal false, UserAgent::Version.new("4").between?("5", 46)
    assert_equal true, UserAgent::Version.new("4.0b2").between?("4.0a9", "4.0")
  end

  def test_version_cmperr_messages_match_ruby_and_the_gem
    v = UserAgent::Version.new("1.2")
    cases = [
      [46, "comparison of UserAgent::Version with 46 failed"],
      [-1, "comparison of UserAgent::Version with -1 failed"],
      [0, "comparison of UserAgent::Version with 0 failed"],
      [-4611686018427387904, "comparison of UserAgent::Version with -4611686018427387904 failed"],
      [4611686018427387903, "comparison of UserAgent::Version with 4611686018427387903 failed"],
      [-4611686018427387905, "comparison of UserAgent::Version with Integer failed"],
      [4611686018427387904, "comparison of UserAgent::Version with Integer failed"],
      [2**70, "comparison of UserAgent::Version with Integer failed"],
      [1.5, "comparison of UserAgent::Version with 1.5 failed"],
      [1e300, "comparison of UserAgent::Version with 1.0e+300 failed"],
      [Float::INFINITY, "comparison of UserAgent::Version with Infinity failed"],
      [Float::NAN, "comparison of UserAgent::Version with NaN failed"],
      [:sym, "comparison of UserAgent::Version with :sym failed"],
      [true, "comparison of UserAgent::Version with true failed"],
      [false, "comparison of UserAgent::Version with false failed"],
      [[], "comparison of UserAgent::Version with Array failed"],
      [{}, "comparison of UserAgent::Version with Hash failed"],
      [Object.new, "comparison of UserAgent::Version with Object failed"],
      [String, "comparison of UserAgent::Version with Class failed"],
      [Float, "comparison of UserAgent::Version with Class failed"],
    ]
    cases.each do |rhs, expected_msg|
      %i[< <= > >=].each do |op|
        err = assert_raises(ArgumentError) { v.public_send(op, rhs) }
        assert_equal expected_msg, err.message, "for #{op} #{rhs.inspect}"
      end
    end
    err = assert_raises(ArgumentError) { UserAgent::Version.new("10").between?("5", 46) }
    assert_equal "comparison of UserAgent::Version with 46 failed", err.message
  end
end
