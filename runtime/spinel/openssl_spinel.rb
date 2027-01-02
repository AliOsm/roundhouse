# frozen_string_literal: true
# Reopens `OpenSSL::PKey::RSA#initialize` over spinel's `packages/openssl`,
# which reads what CRuby's does but takes no passphrase:
# `OpenSSL::PKey::RSA.new(pem, "")`. An unencrypted key is read whatever
# the passphrase, as CRuby reads it; an encrypted one is a PKeyError.
#
# THE RUBY FAMILY NEVER LOADS THIS FILE (`project::ruby_family_runtime_files`
# swaps it for a bare `require "openssl"`).
require "openssl"

module OpenSSL
  module PKey
    class RSA
      def initialize(source, pass = nil)
        if source.is_a?(Integer)
          key = pass.nil? ? RSA.generate(source) : RSA.generate(source, pass)
          components!(key.n_bytes, key.e_bytes, key.to_der)
          return
        end
        source = OpenSSL.send(:comparison_string, source)
        blob = Native.pkey_read(source)
        if blob.empty?
          key = RSA.pkcs1_public(source)
          raise PKeyError, "Neither PUB key nor PRIV key" if key.nil?
        else
          kind = blob.getbyte(0)
          raise PKeyError, "incorrect pkey type: id-ecPublicKey" if kind < 2
          raise PKeyError, "incorrect pkey type: ED25519" if kind >= 4
          key = RSA.from_read(blob)
        end
        components!(key.n_bytes, key.e_bytes, key.private? ? key.to_der : "")
      end
    end
  end
end
