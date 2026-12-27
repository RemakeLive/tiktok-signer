# ttl-live

TikTok LIVE events in Node. No sign server, no native module, no browser, no Node addon to compile.

```js
import { TikTokLive, label } from 'ttl-live';

const live = new TikTokLive('@someone');

live.on('chat', (event) => console.log(`${label(event.user)}: ${event.comment}`));
live.on('gift', (event) => {
  if (event.streakable && !event.repeatEnd) return;      // only the last message of a streak counts
  console.log(`${label(event.user)} sent ${event.repeatCount}× ${event.giftName}`);
});

await live.connect();
```

## Why there is no server and no native addon

The only signed thing in the whole flow is the socket's query string, and the code that signs it is
TikTok's own `webmssdk` bundle — which is JavaScript. It runs in **QuickJS compiled to
WebAssembly** (`quickjs-emscripten-core` with the `@jitl/quickjs-wasmfile-release-sync` variant),
the same engine the Rust, Java and Android signers use, so every frontend produces the same bytes.
The sandbox it needs (`dist/bootstrap.js`) is a generated script, shared with those engines.

WebAssembly rather than `node:vm` or a `napi` addon: the bundle sees none of Node's globals, each
call runs under a deadline (`timeoutMs`, default 10 s) and the context has a memory ceiling, and
there is still no prebuilt binary per platform to install. Loading the bundle takes about 150 ms and
a signature tens of milliseconds; a `Signer` is kept warm and reused, and `signer.close()` releases
its WebAssembly memory when it is no longer needed.

The WebSocket uses `ws` so authenticated handshakes preserve cookie, user-agent, and origin headers.
Discovery and gzip use Node built-ins. Generated schema bindings use the small
`@bufbuild/protobuf` runtime.

## What it does

1. resolves `@handle` → `room_id` (unsigned);
2. reads room metadata and the gift table once (unsigned);
3. builds the socket query exactly as the web player does, signs it, and opens
   `wss://webcast-ws.tiktok.com/webcast/im/ws_proxy/ws_reuse_supplement/` directly — there is no
   `/webcast/im/fetch/` on this path, and no `push_server` to obtain from anywhere;
4. sends the enter-room frame, keeps the application heartbeat, and acknowledges every batch;
5. decodes frames into typed events, and reconnects with backoff, re-signing each attempt.

## Anonymous guest mode

An account session is optional for public rooms. When `sessionCookie` is absent and the configured
session file is empty, the client performs an ordinary `GET https://www.tiktok.com/live`, absorbs
TikTok's `Set-Cookie` headers in memory, and uses that anonymous `ttwid` identity for discovery,
signing, and the WebSocket. A response with no usable cookie gets at most two additional attempts
with bounded backoff. No browser, login, or persisted guest cookie is needed.

The empty jar is still refused by the socket (typically as close code 1006); that is different from
the guest jar. If TikTok returns no usable guest cookie, `GuestSessionError` reports
`BOOTSTRAP_NO_COOKIES` or a classified HTTP/network failure. On reconnect, a guest
whose cookie deadline has elapsed gets a fresh signer and cookie together. A handshake
refusal stops the attempt. Explicit jars require `ttwid` and remain caller-owned.
The runtime verifies local bundle files and downloads against the reviewed SHA-256.
Only pass trusted code to the `bundleSource` injection option.

## Events

For Studio-style inline comments, `spliceInlineEmotes(comment, emotes)`
returns ordered text and emote parts while preserving the original comment.
Positions count Unicode code points and preceding emotes. Pass the complete
list before filtering artwork. See [inline rendering](../../docs/20-live-emotes.md#optional-inline-rendering).

The compact listeners are `chat`, `emoteChat`, `gift`, `like`, `member`, `social` and
`roomUser`. Every observation also fires `event`. Other messages arrive on `unknown`
with intact bytes. Use the typed decoder for the 92 registered Webcast wire
names; the Digg alias routes to Like. Of the 413 names in the Studio enum, 83
(20.10%) have a Rust normalizer and 330 have neither descriptor nor
normalizer. The 10 newest methods have descriptor and synthetic-test coverage
only (0 occurrences in the retained 3,594-observation corpus).

```ts
import { decodeWebcastEvent } from 'ttl-live';

live.on('unknown', ({ method, payload }) => {
  const event = decodeWebcastEvent(method, payload);
  if (event?.method === 'WebcastCommentTrayMessage') {
    console.log(event.message.count.toString());
  }
});
```

`webcastMethods` lists the accepted names. The protobuf view retains 64-bit values
as bigint. Unknown names, transport records, malformed data and inputs over 1 MiB
return undefined. Preserve the original bytes for replay.

Gifts are enriched from the room's gift table, because a repeat message omits its own detail block:
`giftName` and `diamondCount` are filled in, and `streakable` says whether summing every message
would double-count what the sender spent.

Discovery and room snapshots also retain two optional catalog fields for renderers.
`primaryEffectId` is a decimal string. A value of `"0"` means no primary effect was listed.
`duration` is the catalog time in milliseconds. A video may run for a different length.
Treat the catalog as a preloading hint. An incoming gift can select a different color or
a personalized composition. Downloading media and rendering remain host responsibilities.

## API

```js
new TikTokLive(uniqueId, {
  signingProduct: 'frontier', // use 'ws' for the compatibility profile
  sessionCookie,        // optional; otherwise stored jar, then anonymous guest bootstrap
  roomId,               // skip the lookup if you already know it
  fetchGifts: true,     // ~2.6 MB, once per connection
  reconnect: { attempts: 5, initialMs: 2000, maxMs: 60000 },
  bundlePath,           // default: hash-verified, downloaded once, and cached in the temp directory
  WebSocketImpl,        // default: ws; custom transports must forward cookie/user-agent/origin headers
})
```

The pieces are exported too, for anything the client does not shape the way you want: `Discovery`
(the unsigned endpoints), `Signer` (a warm signing context), `decodeEvent`, `decodePushFrame`,
`decodeBatch`, `socketQuery`.

## Tests

```sh
npm install
npm run check              # strict type-check, build, and offline tests
npm run listen -- @someone # live, against a room that is broadcasting now
```

`test/signer.test.ts` also checks that `dist/bootstrap.js` still matches the shim it is
generated from. After editing the shim, regenerate the shared file from the repository root with
`node scripts/headless/tools/build-bootstrap.mjs crates/ttl-sign-embedded/bootstrap.js`.

## Generated protobuf schemas

The complete TypeScript schema bindings under `src/gen/` are generated from the same vendored
`.proto` tree used by Rust:

```sh
npm install
npm run proto:generate
npm run proto:check       # regenerate, then fail if src/gen is stale
```

The generator reads only `crates/ttl-live-proto/proto/v3/`; it does not download schemas during a
build. Generated files are not hand-edited. The event and frame decoders consume these generated
schemas directly. They intentionally remain separate from the package's normalized runtime event
types, which form the stable listener-facing API.

## Authorized use only

This opens real connections to public rooms and is subject to TikTok's terms.

### Resource limits and optional asynchronous delivery

Existing synchronous event delivery remains the default. Set
`eventDelivery: { capacity: 1024, maxBytes: 64 * 1024 * 1024 }` to use one bounded,
ordered asynchronous FIFO. Overflow disconnects and reports an error; disconnect
clears queued events. ACKs precede delivery. `deliveryMetrics()` reports retained
queue charge, delivery/discard/rejection counts and listener failures. Byte charges
are conservative estimates, not heap measurements. Listener exceptions cannot
prevent transport cleanup or typed delivery to other listeners.

Frames/batches are limited to 16 MiB and 8192 messages. Bundle downloads are limited
to 8 MiB, retain hash verification and share at most 16 concurrent distinct loads.
Room/gift HTTP response bodies are limited to 16 MiB. Pending discovery requests
are aborted on disconnect. Run `node scripts/decode-bench.mjs` after building for an
offline decode benchmark, or `node scripts/lifecycle-soak.mjs 1800` for independent
1000/5000/20000-event/sec targets and repeated connection cleanup. These synthetic
tools do not contact TikTok. See [configuration](../../docs/18-live-resource-configuration.md)
and [measurements](../../docs/17-performance-audit.md).

### Browser decoder

After a locked install, run `npm run pack:browser` to build the decoder archive
under `artifacts/`. Attach the archive and SHA256SUMS.txt to a GitHub release
named `ttl-live-events-v<version>` at the matching source commit. Use a fresh
version for every release. Consumers install the release URL directly.
The package exposes `@remakelive/ttl-live-events/events`, `/types` and `/gen/*`.
Transport, sessions, signing and Node dependencies stay out of this package.
