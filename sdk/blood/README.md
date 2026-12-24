# Blood SDK and backend-migration evidence (`ttl_blood`)

Blood implementation evidence for the TikTok LIVE signer/transport backend in this repository.

This is intentionally **not** a reimplementation of TikTok's private signing bytecode. The
signing algorithm remains the pinned `webmssdk` bundle evaluated inside `ttl-sign-mobile`'s
QuickJS worker. `ttl_blood` provides the Blood types and lifecycle around that verified C ABI,
then uses pure-Blood HTTP/WebSocket/protobuf/gzip code for the surrounding backend path.

## Implemented vertical slice

- `signer.blood`: FFI binding for `ttl-sign-mobile` with a linear `Signer` handle, product
  selection, socket URL construction, user-agent lookup, native error access, and owned-string
  cleanup.
- `cookies.blood`: insertion-ordered cookie jar with replacement, guest/account gates, device-id
  extraction, explicit raw serialization, and redacted logging.
- `identity.blood`: guest bootstrap request shape and response extraction for repeated
  `Set-Cookie` headers, requiring non-empty guest `ttwid` and rejecting exported account markers.
- `transport.blood`: protobuf push-frame/event-batch codec matching `ttl-sign-core`, including
  enter-room, heartbeat, ACK frames, gzip message payloads, cursor/internal extension, and
  `WebcastMessage` metadata extraction.
- `live.blood`: RFC 6455 client wrapper that sends enter-room, handles ping/pong through the
  underlying WebSocket implementation, sends application heartbeats while polling, discards
  non-`msg` transport frames, decompresses batches, ACKs batches that request it, and closes the
  linear connection exactly once.
- `main.blood`: CLI evidence binary. The default mode signs a socket URL; `probe` runs the
  loopback WebSocket vertical slice; `bootstrap` performs the optional live guest bootstrap.

## Build

Requires Blood 0.0.22, Clang 16 or newer, Rust 1.88 or newer, and Python 3 for the loopback
WebSocket evidence server.

```sh
# from the repository root
cargo build --release -p ttl-sign-mobile
mkdir -p sdk/blood/native
cp target/release/libttl_sign_mobile.so sdk/blood/native/

curl -fsSLo target/webmssdk.js \
  https://sf16-website-login.neutral.ttwstatic.com/obj/tiktok_web_login_static/webmssdk/1.0.0.388/webmssdk.js
sha256sum target/webmssdk.js
# dee22566273d398e074df6db40f39cfd827f6b8efd6fc382de03c44c501299ac

cd sdk/blood
BLOOD_CC=clang-18 blood check
BLOOD_CC=clang-18 blood lint signer.blood transport.blood cookies.blood identity.blood live.blood main.blood signer_tests.blood transport_tests.blood cookie_tests.blood identity_tests.blood
LD_LIBRARY_PATH="$PWD/native" TTL_BUNDLE=../../target/webmssdk.js \
  BLOOD_CC=clang-18 blood test
LD_LIBRARY_PATH="$PWD/native" BLOOD_CC=clang-18 blood build -o /tmp/ttl-blood-sign
```

The dynamic library is loaded by the host executable. Set `LD_LIBRARY_PATH` to the directory
containing `libttl_sign_mobile.so`, or link/package it in the way your application expects.

## Reproducible evidence

The unit/integration suite covers the native signer boundary, invalid bundles, real pinned-bundle
signing, JSON escaping, exact protobuf fixture parity, gzip decompression, cookie redaction and
transport gates, and guest-cookie extraction. The loopback WebSocket server validates the exact
enter-room frame bytes, sends a fixture-derived binary batch with `need_ack`, and validates that
the Blood client returns a binary ACK carrying the batch internal extension.

```sh
cd sdk/blood
LD_LIBRARY_PATH="$PWD/native" TTL_BUNDLE=../../target/webmssdk.js \
  BLOOD_CC=clang-18 blood test
# ok listed=0 picked=9 executed=9 passed=9 failed=0 skipped=0 refused=0

scripts/e2e_probe.sh /tmp/ttl-blood-sign
# probe batch messages=13 need_ack=true internal_ext_len=21 cursor_len=15
# ready
# enter ok
# ack ok len=21
# server done
```

The probe never prints cookie values, signer input, signed URLs, signatures, or payload bytes.

## CLI examples

Sign a direct socket URL:

```sh
TTL_BUNDLE=../../target/webmssdk.js LD_LIBRARY_PATH="$PWD/native" \
  /tmp/ttl-blood-sign 7300000000000000001
```

The command prints a signed `wss://` URL. Do not log or commit that URL: it is a replayable
capability while fresh.

Run the offline loopback probe through `scripts/e2e_probe.sh` rather than against TikTok. The
optional live bootstrap mode is:

```sh
LD_LIBRARY_PATH="$PWD/native" /tmp/ttl-blood-sign bootstrap
```

It prints only cookie names in redacted form, counts, and booleans. It does not print cookie values.

## Migration assessment

The experiment supports a **feasible hybrid migration** of the network/backend core:

- Blood already provides the required hard primitives: TLS, DNS, HTTP client, WebSocket client,
  protobuf codec, gzip/deflate, clock/polling, tasks, linear ownership, and capability-scoped FFI.
- The critical transport semantics are not blocked by the language: exact fixture parity and the
  enter/batch/ACK loopback exchange pass.
- Keeping the signer as a native ABI is a practical migration path. Rewriting the obfuscated
  `webmssdk` signing VM in Blood would be a separate reverse-engineering project and is not
  required for backend migration.

The prototype is **not** a full backend replacement yet. The remaining high-cost gaps are:

1. typed LIVE event normalization: `ttl-live-events` has a very large generated protobuf surface,
   while this prototype decodes only transport envelopes and message metadata;
2. protobuf/schema generation: there is no demonstrated `protoc`/codegen pipeline for Blood, so
   the full event schema would need a generator or substantial manual mapping;
3. session management: guest retry/backoff, `ttwid` expiry parsing, authenticated-session refresh,
   signer rotation, and reconnect supervision remain in Rust;
4. API service migration: Axum routing, API keys, metrics, room resolution, snapshot endpoints,
   and operational configuration have not been ported;
5. production concurrency: the prototype sends application heartbeats inline while polling one
   socket rather than running a supervised multi-connection task topology;
6. live-service validation: the evidence uses the pinned signer and a strict loopback server, not
   a credentialed live TikTok connection.

Recommendation: continue with a hybrid design first. Put the pure-Blood transport/identity pieces
behind the existing backend boundary and keep signing plus unported API/session orchestration in
Rust until a Blood protobuf generator and a service-framework migration plan exist.

## API sketch

```blood
let .Some(signer) = ttl_blood.open(bundle, ttl_blood.Options {
    user_agent: ttl_blood.user_agent(),
    cookie: .None,
    stored_token: .None,
    pinned: false,
    timeout_ms: .None,
}) else { /* read ttl_blood.last_error() */ }
defer ttl_blood.close(move signer)

let .Some(unsigned) = ttl_blood.socket_url(room_id, device_id) else { ... }
let .Some(signed) = ttl_blood.sign(signer, unsigned, .Ws) else { ... }
```

Products are `.Fetch`, `.Frontier`, and `.Ws`, matching the native ABI's `fetch`,
`frontier`, and `ws` driver names. `socket_url` uses the Android/mobile direct-socket
preset exposed by `ttl-sign-mobile`; use `user_agent()` for requests made with that
identity.

`pinned: true` freezes clock and entropy and is only for tests or fixture comparison.
A valid `xmst` can be supplied as `stored_token`; it is passed through as `msToken`.
Never put cookies, tokens, signed URLs, signature values, raw signing inputs, or native error
output that might contain them into committed fixtures.
