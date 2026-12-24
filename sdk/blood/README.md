# Blood backend-migration evidence (`ttl_blood`)

Blood implementation evidence for migrating the TikTok LIVE signer/transport backend in this
repository.

This is intentionally **not** a reimplementation of TikTok's private signing bytecode. The
signing algorithm remains the pinned `webmssdk` bundle evaluated inside `ttl-sign-mobile`'s
QuickJS worker. `ttl_blood` uses that verified C ABI for signing, while the surrounding protocol,
discovery, session, decoding, and broker paths are implemented in Blood.

## Implemented migration surface

- `signer.blood`: shareable FFI boundary for `ttl-sign-mobile`, including product selection,
  direct-socket URL construction, user-agent lookup, native error access, owned-string cleanup,
  and raw handle operations needed by the session service.
- `cookies.blood`: insertion-ordered cookie jar, replacement, guest/account gates, device-id
  extraction, explicit raw serialization, and redacted logging.
- `identity.blood`: guest bootstrap with bounded retry/backoff, repeated `Set-Cookie` extraction,
  non-empty guest `ttwid` enforcement, `ttwid` expiry handling, and rejection of exported account
  markers.
- `session.blood`: process-lifetime shareable `SessionService`, guest/session refresh,
  generation tracking, signer replacement, cookie serialization, direct-room signing, URI
  sanitization, and strict signed-socket validation.
- `transport.blood`: protobuf push-frame/event-batch codec matching `ttl-sign-core`, including
  enter-room, heartbeat, ACK frames, gzip message payloads, cursor/internal extension, and
  `WebcastMessage` metadata extraction.
- `live.blood`: RFC 6455 client wrapper with enter-room, ping/pong handling, application
  heartbeats, batch decompression, ACKs, close ownership, and bounded exponential reconnect-policy
  evidence.
- `discovery.blood`: unsigned `uniqueId -> room` classification plus unsigned Webcast
  `room/info` and `gift/list` readers, including HTTP-status/refusal/decode boundaries and a
  16 MiB response cap.
- `snapshot.blood`: TikTok `room/info` and `gift/list` JSON normalization matching the Rust
  public snapshot shape.
- `schema.blood` + `dynamic.blood`: descriptor-driven dynamic protobuf decoder. The generated
  registry covers 811 messages, 93 methods, and 169 enums, preserves unknown fields/methods,
  expands packed repeated scalar fields, tracks schema warnings/truncation, and caps nested depth,
  fields, and event bytes.
- `engagement.blood`: bounded aggregate engagement decoding for chat/like/gift/follow/share
  counts. Raw event payloads, user data, cookies, and per-user content are dropped before the
  public aggregate representation is produced.
- `broker.blood`: room cache, token-bucket rate limiting, HMAC relay-token issuance/verification,
  API-key fingerprints, and unique-id validation/normalization.
- `api.blood`: HTTP broker vertical slice with `/healthz`, `/readyz`, `/metrics`, `/v1/connect`,
  and `/v1/snapshot`, including API-key auth, distinct missing/invalid key errors, request IDs,
  no-store responses, cache metrics, discovery/signing/request semaphores, snapshot room/gift
  cache, offline responses, and signed live connection descriptors.
- `main.blood`: CLI evidence binary with `probe`, `bootstrap`, `counts`, `serve`, and
  `serve-fake` modes.

The implementation is about 4,300 lines of Blood plus a generated schema registry. No cookie
values, reusable signed URLs, raw signatures, raw signing inputs, or payload bytes are committed.

## Build

Requires Blood 0.0.22, Clang 16 or newer, Rust 1.88 or newer, and Python 3 for schema generation
and the loopback WebSocket evidence server.

```sh
# from the repository root
cargo build --release -p ttl-sign-mobile
mkdir -p sdk/blood/native
cp target/release/libttl_sign_mobile.so sdk/blood/native/

curl -fsSLo target/webmssdk.js \
  https://sf16-website-login.neutral.ttwstatic.com/obj/tiktok_web_login_static/webmssdk/1.0.0.388/webmssdk.js
sha256sum target/webmssdk.js
# dee22566273d398e074df6db40f39cfd827f6b8efd6fc382de03c44c501299ac

# regenerate only when ttl-live-proto changes
cargo build -p ttl-live-proto
python3 sdk/blood/scripts/generate_schema_registry.py \
  sdk/blood/schema/v3_descriptor.bin \
  sdk/blood/schema/schema_registry.tsv

cd sdk/blood
BLOOD_CC=clang-18 blood check
LD_LIBRARY_PATH="$PWD/native" TTL_BUNDLE=../../target/webmssdk.js \
  BLOOD_CC=clang-18 blood test
LD_LIBRARY_PATH="$PWD/native" BLOOD_CC=clang-18 blood build
```

The dynamic library is loaded by the host executable. Set `LD_LIBRARY_PATH` to the directory
containing `libttl_sign_mobile.so`, or link/package it in the way your application expects.

## Reproducible evidence

Current validation on this branch:

```text
blood check: ok
blood test: 34/34 passed
blood build: ok
fake broker /readyz: 200 {"status":"ok"}
fake broker /v1/connect: 200 live descriptor
  X-Gnarly present, X-Bogus absent, no whitespace in sanitized URL
  relay token has the expected 3 parts
fake broker /v1/snapshot: 200 live snapshot with roomInfo and gifts
missing bearer key: 401 AUTHENTICATION_REQUIRED
wrong bearer key: 401 INVALID_API_KEY
counts CLI: emits aggregate JSON, rejects a wrong room
```

The unit/integration suite covers the native signer boundary, invalid bundles, real pinned-bundle
signing, JSON escaping, exact protobuf fixture parity, gzip decompression, cookie redaction and
transport gates, guest-cookie extraction, dynamic descriptor decoding, session signing validation,
snapshot parsing, engagement counts, cache expiry/eviction, relay tokens, and API state helpers.
The loopback WebSocket server validates exact enter-room frame bytes, sends a fixture-derived
binary batch with `need_ack`, and validates that the Blood client returns a binary ACK carrying
the batch internal extension.

Run the offline loopback probe:

```sh
scripts/e2e_probe.sh ./ttl_blood
# probe batch messages=13 need_ack=true internal_ext_len=21 cursor_len=15
# enter ok
# ack ok len=21
```

Run the deterministic fake API broker:

```sh
TTL_BUNDLE=../../target/webmssdk.js \
TTL_BIND=127.0.0.1:18081 \
API_KEYS='fixture-key=fixture-customer' \
./ttl_blood serve-fake
```

Then, without printing the signed URL or cookie value:

```sh
curl -X POST http://127.0.0.1:18081/v1/connect \
  -H 'authorization: Bearer fixture-key' \
  -H 'content-type: application/json' \
  --data '{"uniqueId":"fixture"}'

curl -X POST http://127.0.0.1:18081/v1/snapshot \
  -H 'authorization: Bearer fixture-key' \
  -H 'content-type: application/json' \
  --data '{"uniqueId":"fixture"}'
```

Decode an offline protobuf batch into public aggregate engagement counts:

```sh
./ttl_blood counts /path/to/batch.pb 7300000000000000001
```

The output contains only room/message/count metadata; it does not contain user identities, chat
text, cookies, raw payloads, or signing material.

## Migration assessment

The experiment supports a **substantial hybrid migration**, not a production-complete rewrite.
The migrated core is much larger than the first vertical slice: discovery, sessions, signing,
validation, connect broker, snapshots, schema-driven event decoding, aggregate engagement decoding,
transport, and API operational controls now run in Blood.

### What is no longer a blocker

- Blood can express the protobuf/WebSocket transport exactly; fixture parity passes.
- Blood can serve a real authenticated HTTP API and produce signed connect descriptors.
- Blood can normalize the snapshot payloads needed by the public API.
- A Blood protobuf generator is not strictly required for decoding: the compact generated
  descriptor registry plus dynamic decoder covers the full vendored schema surface while retaining
  unknown-field evidence.
- Guest identity bootstrap and refresh can be represented with shareable session state.

### Limits not resolved in this migration

1. **The proprietary signer remains native.** Rewriting the obfuscated `webmssdk` signing VM in
   Blood would be a separate reverse-engineering project. The migration depends on
   `libttl_sign_mobile.so` and its QuickJS runtime.
2. **`GET /v1/live` is not production-migrated.** The high-level `http.App` interface used by the
   broker returns complete buffered responses and has no detached full-duplex socket ownership.
   Blood's lower-level `http.Exchange` has upgrade primitives, so this is not a language proof of
   impossibility, but the relay requires a substantial server rewrite plus a full-duplex pump.
3. **`POST /v1/engagement` is not production-migrated as an NDJSON stream.** The aggregate event
   decoder is implemented and validated, but the Rust endpoint is an open-ended streaming response
   through a mandatory HTTP CONNECT proxy. Blood's high-level buffered `http.App` cannot express
   that lifecycle, and `http.WsConn` does not currently provide the required CONNECT-proxy dialer.
4. **The server concurrency model is not Axum-equivalent.** The Blood reactor handlers used here
   are synchronous/non-suspending. Network discovery, signing, or socket reads inside a handler can
   block the reactor. `WorkerLane`/`Exchange` exist in the package ecosystem, but migrating the
   whole service topology to them is unresolved engineering work.
5. **True single-flight resolution is not wired.** `std.sync.SingleFlight` exists and type-checks
   with the resolution types, but it is linear. A process-lifetime `http.App` layer cannot release
   it because layer initialization rejects the required `defer`/layer step. The implementation
   therefore uses cache plus semaphores; concurrent cache misses may duplicate upstream discovery.
6. **Signing is conservatively serialized around the native handle.** The native signer queue is
   concurrent internally, but close/replacement requires unique ownership. The Blood service keeps
   correctness by serializing handle use during refresh; final warm signer ownership intentionally
   remains process-lifetime. A safe concurrent signer pool needs a more precise ownership design.
7. **Full stable typed event normalization remains incomplete.** The dynamic decoder covers the
   schema and the engagement aggregate covers the broker's count use case, but the Rust SDK has a
   much larger hand-curated stable event model across the 93-method surface.
8. **No credentialed live TikTok validation was performed.** Evidence uses the pinned real signer,
   deterministic fake broker, captured fixtures, and loopback WebSocket server. No live cookies or
   reusable signatures were stored or printed.

Recommendation: do not replace the Rust backend yet. The Blood migration is viable as a hybrid
core and disproves the original protobuf/WebSocket blocker, but production replacement first needs
an `Exchange`/worker-based server architecture, proxy-aware WebSocket dialing, full-duplex relay
ownership, safe concurrent signer lifecycle, and a decision on how much stable typed event surface
must be generated or hand-ported.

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
