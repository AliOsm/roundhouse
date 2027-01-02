# What the jwt gem answers, asked of the gem and of it compiled from source for Spinel.
# JwtForms.new.run prints one line a form; tests/jwt_forms_<version>.expected is the gem's own output on CRuby.
class JwtForms
  def show(label, value)
    puts "#{label}: #{value.inspect}"
  end

  def raised(label)
    show label, yield
  rescue JWT::DecodeError, JWT::EncodeError => e
    puts "#{label}: #{e.class} #{e.message}"
  end

  def claims(label, secret, payload, options = {})
    raised(label) { JWT.decode(JWT.encode(payload, secret, "HS256"), secret, true, { algorithm: "HS256" }.merge(options)).first }
  end

  def run
    secret = "s3cret-key-that-is-long-enough-00"
    token = JWT.encode({ sub: 42, name: "あ", "roles" => ["a", "b"] }, secret)
    show "default", token
    show "hs384", JWT.encode({ "a" => 1 }, secret, "HS384")
    show "hs512 header", JWT.encode({ "a" => 1 }, secret, "HS512", { kid: "k1" })
    show "none", JWT.encode({ "a" => 1 }, nil, "none")
    show "decode", JWT.decode(token, secret, true, algorithm: "HS256")
    show "decode options hash", JWT.decode(token, secret, true, { algorithm: "HS256", verify_expiration: true }).first["sub"]
    show "algorithms", JWT.decode(token, secret, true, algorithms: %w[HS512 HS256]).last
    show "unverified", JWT.decode(token, nil, false)
    payload, header = JWT.decode(token, secret, true, algorithm: "HS256")
    show "parts", [payload["name"], header["alg"], payload.key?("sub")]
    raised("wrong key") { JWT.decode(token, "another-key-that-is-long-enough-00", true, algorithm: "HS256") }
    raised("wrong algorithm") { JWT.decode(token, secret, true, algorithm: "HS512") }
    raised("no algorithm") { JWT.decode(token, secret, true, {}) }
    raised("nil token") { JWT.decode(nil, secret, true, algorithm: "HS256") }
    raised("segments") { JWT.decode("a.b", secret, true, algorithm: "HS256") }
    raised("garbage") { JWT.decode("a.b.c", secret, true, algorithm: "HS256") }
    raised("empty") { JWT.decode("", secret, true, algorithm: "HS256") }
    raised("nil key") { JWT.decode(token, nil, true, algorithm: "HS256") }
    raised("tampered") { JWT.decode(token.sub(/\.[^.]+\./, ".eyJzdWIiOjF9."), secret, true, algorithm: "HS256") }
    claims("expired", secret, { exp: 1_000_000_000 })
    claims("live", secret, { exp: 4_000_000_000 })
    claims("expired unverified", secret, { exp: 1_000_000_000 }, verify_expiration: false)
    claims("leeway", secret, { exp: 1_000_000_000 }, leeway: 3_000_000_000)
    claims("nbf", secret, { nbf: 4_000_000_000 })
    claims("iss", secret, { iss: "me" }, iss: "you", verify_iss: true)
    claims("iss ok", secret, { iss: "me" }, iss: ["you", "me"], verify_iss: true)
    claims("aud", secret, { aud: ["a", "b"] }, aud: "c", verify_aud: true)
    claims("aud ok", secret, { aud: ["a", "b"] }, aud: "b", verify_aud: true)
    claims("sub", secret, { sub: "a" }, sub: "b", verify_sub: true)
    claims("iat", secret, { iat: 4_000_000_000 }, verify_iat: true)
    claims("jti", secret, {}, verify_jti: true)
    claims("required", secret, { a: 1 }, required_claims: ["exp"])
    raised("exp not integer") { JWT.encode({ exp: "soon" }, secret, "HS256") }
    raised("unknown algorithm") { JWT.encode({ a: 1 }, secret, "HS999") }
    show "key finder", JWT.decode(token, nil, true, algorithm: "HS256") { |h| h["alg"] == "HS256" ? secret : nil }.first["sub"]
    rsa = OpenSSL::PKey::RSA.generate(2048)
    signed = JWT.encode({ "r" => 1 }, rsa, "RS256")
    show "rs256", signed.split(".").first(2)
    show "rs256 decode", JWT.decode(signed, rsa.public_key, true, algorithm: "RS256")
    raised("rs256 as hs256") { JWT.decode(signed, rsa.public_key.to_pem, true, algorithm: "HS256") }
    ec = OpenSSL::PKey::EC.generate("prime256v1")
    es = JWT.encode({ "e" => 1 }, ec, "ES256", { typ: "JWT" })
    show "es256", JWT.decode(es, ec, true, algorithm: "ES256")
    raised("es256 tampered") { JWT.decode(es[0..-5] + "AAAA", ec, true, algorithm: "ES256") }
    jwk = JWT::JWK.new(rsa.public_key, kid: "k9")
    show "jwk", [jwk.export.keys, jwk.export[:kty], jwk.export[:e], jwk.kid]
    by_kid = JWT.encode({ "k" => 1 }, rsa, "RS256", { kid: "k9" })
    set = JWT::JWK::Set.new("keys" => [jwk.export])
    show "jwks", JWT.decode(by_kid, nil, true, algorithms: ["RS256"], jwks: set)
    raised("jwks missing") { JWT.decode(signed, nil, true, algorithms: ["RS256"], jwks: set) }
    raised("jwks hash") { JWT.decode(by_kid, nil, true, algorithms: ["RS256"], jwks: { keys: [jwk.export] }) }
    hmac = JWT::JWK.new("secret")
    show "jwk hmac", [hmac.kid, hmac.export(include_private: true)]
    show "ancestors", [JWT::ExpiredSignature.ancestors.include?(JWT::DecodeError), JWT::JWKError.superclass.name]
  end
end
