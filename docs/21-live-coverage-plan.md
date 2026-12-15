# 21 — LIVE coverage and creator integration plan

Verified 2026-12-15 against signer `4958ad6` (the `0545484` figures below are the historical baseline of the original subset), the separate `tiktok-studio` research
checkout `d1c1193` (Studio 1.42.0, `docs/plan-signer.md` and `sdk-kit`), and
midulive `fdef906`. This record separates implemented viewer support from proposed host features. Event replays are offline. The player check reads public assets. The other checkouts are reference material and are unnecessary to build this repo.

## Decision

Keep one user-facing TikTok settings page in midulive. Make **watch**, **link profile**
and **broadcast** independent actions. Someone watching a public room should be able to
connect by handle, even if they never link a profile or configure an output.

| Capability | Owner | Boundary |
|---|---|---|
| Discovery, viewer identity, signing, WebSocket, events | This workspace | Supply a handle and get events. Retain guest mode and optional operator-supplied viewer sessions. |
| Display the connected profile | Host UI and its OAuth backend | Optional Login Kit. Share only the profile fields the UI needs. |
| Publish and recover a stream | midulive output engine and provider adapters | Keep Manual and Streamlabs. A direct creator provider requires its own authorization and lifecycle. |
| Moderate, manage lists and change room settings | Authorized creator provider | Check permissions per action. Show resulting events via the existing viewer stream. |
| Gift assets, emotes, overlays and camera effects | Host renderer | Consume bounded event metadata. Keep downloads, codecs and effects out of the decoder. |

Do not attach the creator jar to `TTL_SESSION_FILE` or put OAuth tokens into a
viewer cookie. [Direct tickets](15-direct-live-api.md) carry connection credentials
to callers. Broker API keys authorize broker requests only. Keep the viewer connection
independent of both creator logout and profile token expiry.

## Measured coverage

The [December replay](../LIVE-AUDIT.md#december-2026-replay) passed all four Rust
decode modes across 364 batches from 100 rooms. All 1,356 observations of that
original retained subset now have typed events, up from 1,159 at `0545484`
(85.47% typed there; the other 197, 14.53%, were structural wire only). The
eight methods below account for all 197 observations that previously had
numeric wire fields only. Historical counts come from the
[October aggregate](../fixtures/research/live-audit-2026-10-25.json).
Only the retained subsets were replayed. Their distribution favors infrequent
methods. The wider retained corpus is larger: all 3,594 observations under
`.local/live-*/` normalized (100% typed, 3,594/3,594; see the
[wider replay](../LIVE-AUDIT.md#wider-replay-and-player-check-on-2026-12-15)).
The 1,356 figure is that original subset inside the 3,594, not the current
corpus total. Report percentages from `NormalizationStatus` counts via
`CoverageReport` (see `crates/ttl-live-events/src/diagnostics.rs`), never
from method-name guesses.

| Method after Webcast | Retained | Historical | Fields and evidence |
|---|---:|---:|---|
| CommentTrayMessage | 2 | 144 | Content, count, time and tray ID |
| GameServerFeatureMessage | 77 | 133 | Feature flags and properties, retaining numeric values |
| UpdateShareRevenueNoticeMessage | 79 | 79 | Room ID and notice structure, with sensitive content removed |
| PrivilegeAdvanceMessage | 16 | 23 | Scene, text and icon fields |
| AISummaryMessage | 18 | 21 | Title, scene and repeated text |
| HostBoardMessage | 2 | 2 | Position and alignment only |
| HotRoomMessage | 2 | 2 | Data shape |
| StreamStatusMessage | 1 | 1 | Repeated streams and status |

## P0 — Connection reliability

- The Rust embedded and mobile engines verify the shared SHA-256 before starting
  a worker. The updater prepares all five runtime pins before writing. The
  Worker and Node pins are checked against the same identity fixture.
- Direct connections default to `frontierSign`. The API accepts either supported
  signature key and still validates the host, path and requested room. Node
  exposes `signingProduct: PRODUCT.ws` for compatibility. The research-only
  headless HTTP path requires the `legacy-im-fetch` feature.
- A direct viewer jar needs a nonempty `ttwid`. A nonempty `sessionid` or
  `sessionid_ss` prevents automatic guest replacement. The API and headless
  binary reject invalid explicit inputs. A jar alone cannot prove account access.
- Guest bootstrap retries a 200 missing a usable cookie at most twice, within
  the request deadline. A guest keeps a stable device ID across reconnects.
  Cookie lifetime comes from Max-Age or Expires. A plain Cookie header lacks
  that evidence. The API serializes renewal by generation. Native prepares the
  new signer before swapping it. Rust mobile hosts may use
  `LiveClient::connect_guest` with a provider and a server-supplied expiry.
  JNI callers supplying plain headers own renewal.
- A confirmed expiry allows one guest replacement before the first decoded
  event. A close during entry raises `HandshakeClosed`. Reopening without
  delivery keeps the accumulated failures. A disconnect alone is a transport
  symptom. HTTP denials, verification and
  rate limits do not warrant rotating identities. The caller owns a direct
  ticket's socket and must obtain a new ticket for each reconnect.

## P1 — Viewer events

- The [local descriptors](../crates/ttl-live-proto/proto/local/webcast/model/message/)
  extend the unchanged upstream tree. Rust, Node and Java consume both roots.
  There are 811 message types (`GENERATED_SCHEMA_MESSAGE_COUNT` over the v3
  and local roots, including nested and synthetic map-entry types) and 92
  registered Webcast wire names. Rust normalizes all 92 (the Digg alias routes
  to Like). Of the 413 names in the Studio enum, 83 (20.10%) have a normalizer
  and 330 have neither descriptor nor normalizer. PushFrame and ImEnterRoom
  remain transport records.
- `GameRevenueTips.extra_count` counts unique keys in the retained `extra`
  map, not raw wire entries: duplicate wire keys collapse in the decoded
  HashMap (last value wins), and the count is taken before the 32-entry cap.
- The 10 newest methods (BindingGift, SubscriptionNotify,
  AnchorGetSubQuota, SubCapsule/SubscriptionGuide, GameReqSetGuess,
  GameRevenueTips, GuessQuestionAudit, AudienceReserveUserState, LiveShow,
  PlayTogether) have descriptor and synthetic-test coverage only: 0
  occurrences in the retained 3,594-observation corpus.
- The eight methods above have retained evidence. The wider replay also
  found two GiftGallery events and one FansEvent with entrance guidance.
  Reduced tests preserve the observed shapes. AnchorToolModification, GameGuess PinCard, Toast and Widgets have synthetic
  tests based on Studio binary readers. CohostLayoutUpdate, BattleGameplay,
  Competition, CompetitionContributor and System also have synthetic tests.
  Unverified nested battle blocks expose presence or counts. The raw envelope
  retains detail within decoder limits.
- `RawWire` is separate from `Normalized`. **Native compatibility change** —
  `ttl_event_support` returns 3 for structural wire events. Normalized JSON is
  unavailable for those events. Full and Compact retain a representation.
- [Gift and emote contracts](14-event-contracts.md) preserve old JSON when
  optional data is absent. Rust callers constructing structs or matching
  variants exhaustively may need source updates. Node keeps its seven compact
  event types and exposes the wider catalog through a typed protobuf decoder.

## P2 — Discovery and sessions

The manual check below queries one public handle without signing, a stored
session or a WebSocket. It checks room info and gifts only for a live room,
stops on the first error and emits a timestamp and route outcomes. Run it only
for an authorized check. Offline CI exercises the output sanitizer.

```sh
cargo run -p ttl-live-discovery --example discovery-canary -- --live HANDLE
```

Discovery preserves status, refusal and empty response errors. The Rust
broker checks exported accounts [once at startup](15-direct-live-api.md).
A successful Passport response cannot verify viewer access. Review the
[schema licensing notes](../crates/ttl-live-proto/README.md)
before hosting a relay.

### Manual envelope detail check

For one active envelope already visible to an authorized web viewer, supply
`TTL_SESSION_FILE` (a dedicated viewer Cookie header), `TTL_ROOM_ID`,
`TTL_ENVELOPE_ID` and `TTL_ENVELOPE_IDC` through the local environment.
Run `node scripts/headless/envelope-detail.mjs --live`. It makes one detail
POST to the fixed viewer host with the Studio form and reports only the
time, classification and recognized field names or HTTP status. It never
claims a reward. A successful status without recognizable detail is inconclusive.
Only offline response tests have run. The retained event alone cannot prove
that the viewer endpoint supports this form. No public SDK method was added.

### Scheduled checks

The [weekly canary](../.github/workflows/live-canary.yml) runs Tuesdays at
09:17 UTC. It checks embedded and mobile parity with a mandatory reviewed
bundle, tests the three discovery failure cases locally and compares public
player assets with the October fixture. Investigate drift before accepting
a fixture change. A public asset change does not establish server behavior.
The [monthly endurance job](../.github/workflows/live-endurance.yml) runs at
08:43 UTC on the first day, with 256 loopback connections in both dispatch
modes followed by a 30-minute native callback soak. Both workflows support
manual dispatch and need no account cookies.

## P3 — Host app and creator adapter

**Profile login is optional.** The [public scope reference](https://developers.tiktok.com/docs/en/tiktok-api-scopes)
lists profile data and limited LIVE partner operations. It does not document real-time
room events, room creation, stream keys or moderation through ordinary Login Kit.
Skip OAuth if the only goal is listening or broadcasting with existing providers.

For a profile feature, register the host app and request only `user.info.basic`.
Use the system browser, registered loopback callback, single-use random state and
a fresh verifier per attempt. [Desktop Login Kit](https://developers.tiktok.com/docs/en/login-kit-desktop)
specifies hex SHA-256 for S256. midulive's Streamlabs flow uses base64url and the
research kit's ticket helper uses MD5. Reuse the listener and cancellation patterns
only. Keep the client secret and [token lifecycle](https://developers.tiktok.com/docs/en/oauth-user-access-token-management)
on the backend. Rotate refresh tokens atomically and revoke on disconnect. Test
wrong state, replay, timeout, cancellation, denied scopes and revocation.

**Creator integration needs its own provider.** The kit's 30 offline tests passed.
It includes envelope, LinkMic and battle request models. It models requests and responses. It does not implement login,
a network session, a running room or a media client. Keep it independently versioned.
Never add a dependency on a downloads directory.

| Before integrating the kit | Required change and test |
|---|---|
| Transport and session | Both `room::Transport` and midulive's `src/twitch/http.rs::Response` omit response headers. Use a provider-owned session with repeated headers, cookie scope, expiry and deletion. Reject empty sessions, cross-origin leakage and unbound QR confirmations. The current `qr_decide` can select a mismatched confirmation. |
| Secret handling | Replace derived debug output on `QrCandidate`, `Room`, `StreamUrl` and `PushTarget`. Verify synthetic secrets never appear in logs, errors, settings or crash recovery records. |
| Publishing | Preserve Manual and Streamlabs. Gate any new provider on verified access. Model preflight, start, keepalive, reconnect, finish and crash recovery. Reuse the host's RTMP output. Store one provider-specific pending end per room before publishing. Test unsupported protocols and cleanup after partial startup. |
| Dual output | Keep a single lifecycle and two independent canvas targets. Test missing second target, permission denial and recovery. Viewer metadata can be added separately after a redacted room sample. |
| Moderation and effects | Test permission checks and read-only lists first, then chat, pin, mute, kick, blocked words, moderators and switches with fixtures. Do not promise undocumented operations. Render gift types 1/2/4/22 with an explicit static fallback for unsupported effects. |

Use fake providers in CI. Require an authorized private end-to-end test of login,
at least 60 seconds of output, clean stop and restart recovery before claiming
creator support. No account login, moderation or publication was performed here.

## Verification

Run from this checkout with cached dependencies. Explicit `TTL_BUNDLE` paths
must point to the reviewed bundle or the parity tests fail.

```sh
export TTL_BUNDLE="$PWD/webmssdk.js"
cargo test --locked --offline --workspace --features ttl-sign-mobile/live,ttl-sign-mobile/jni
cargo test --locked --offline -p ttl-sign-headless --features legacy-im-fetch
cargo test --locked --offline -p ttl-live-discovery --example discovery-canary
node --test scripts/webmssdk-pins.test.mjs scripts/headless/{lib/player-assets,envelope-detail}.test.mjs
(cd packages/tiktok-live && npm run generate && npm run typecheck && npm test)
(cd sdk/java && ./gradlew --offline build)
```

Compare against the [bundle identity](../fixtures/research/webmssdk-identity-1.0.0.388.json).
For the aggregate replay, follow [the retained-capture procedure](../LIVE-AUDIT.md#december-2026-replay).
