# Loaded by the test helper alone: the app's own binary must reach the network whatever its tests stub.
require_relative "webmock"
require_relative "../../net_http"

module HttpStub
  def self.stub(verb, url, status, body, headers)
    stub = WebMock.stub_request(verb, url)
    # A chain `lower::webmock` read only the head of goes on from here, and its responses come after the default one.
    return stub if status == 200 && body == "" && headers.empty?
    stub.to_return({ "status" => status, "body" => body, "headers" => headers })
  end

  def self.stub_matching(verb, url, status, body, headers, expected_json)
    stub(verb, url, status, body, headers).with({ "body" => WebMock::Matchers::HashMatcher.new(JSON.parse(expected_json), true) })
  end

  def self.allow_net_connect(hosts)
    WebMock.disable_net_connect!({ allow: hosts })
  end

  def self.clear
    WebMock.reset!
  end

  def self.disable
    WebMock.disable!
  end

  def self.enable
    WebMock.enable!
  end
end

module Net
  class HTTP
    def stubbed_response(req)
      headers = {}
      req.each_header { |name, value| headers[WebMock.header_name(name)] = value.to_s }
      request = WebMock::RequestSignature.new(req.method.to_s.downcase.to_sym, WebMock::RequestURI.new(stub_url(req.path)), req.body, headers)
      response = WebMock.response_to(request)
      return nil if response.nil?
      body = response.status == 204 || response.status == 304 ? nil : response.body
      build_response("1.1", response.status.to_s, response.message, {}, body, response.headers)
    end
  end
end
