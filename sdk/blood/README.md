# Blood SDK (`ttl_blood`)

Blood bindings for the TikTok LIVE signer in this repository.

This is intentionally **not** a reimplementation of TikTok's private signing bytecode. The
signing algorithm remains the pinned `webmssdk` bundle evaluated inside `ttl-sign-mobile`'s
QuickJS worker. `ttl_blood` provides the Blood types and lifecycle around that verified C ABI:
options JSON, a linear `Signer` handle, URL builders, signing products and owned-string cleanup.

## Build

Requires Blood 0.0.22, Clang 16 or newer, and Rust 1.88 or newer.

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
LD_LIBRARY_PATH="$PWD/native" TTL_BUNDLE=../../target/webmssdk.js \
  BLOOD_CC=clang-18 blood test
LD_LIBRARY_PATH="$PWD/native" BLOOD_CC=clang-18 blood build -o /tmp/ttl-blood-sign
```

The dynamic library is loaded by the host executable. Set `LD_LIBRARY_PATH` to the directory
containing `libttl_sign_mobile.so`, or link/package it in the way your application expects.

## Example

```sh
TTL_BUNDLE=../../target/webmssdk.js LD_LIBRARY_PATH="$PWD/native" \
  /tmp/ttl-blood-sign 7300000000000000001
```

The command prints a signed `wss://` URL. Do not log or commit that URL: it is a replayable
capability while fresh.

## API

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
Never put cookies, tokens, signed URLs, or `last_error()` output that might contain them
into committed fixtures.
