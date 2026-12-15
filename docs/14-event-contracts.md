# Public event contracts

`ttl-live-events` is the canonical source for normalized TikTok LIVE event
values. The public contract includes `EventUser`, `LiveEmote`, `ChatEvent`,
`EmoteChatEvent`, `GiftEvent`, `LikeEvent`, `MemberEvent`, `SocialEvent`, and
`RoomUserEvent`.

`ChatEvent.emotes` and the standalone `EmoteChatEvent` are documented in
[20-live-emotes.md](20-live-emotes.md). A text-only comment omits the `emotes`
key entirely, so the pre-existing chat contract is unchanged.

Gift summaries optionally include recipient, group and fan-ticket counters,
display timing, color and effect IDs, tray, match, asset (37), bundle (52)
and effect (100). A repeat without metadata still yields a gift. Lists are
capped at 8 video renditions, 8 colors per tray list and 32 IDs per effect
list. Asset summaries retain full counts. HTTP(S) resource links and hex
MD5 strings are validated. Treat scheme links as opaque and never launch them
automatically.

The Rust envelope distinguishes typed, structural wire, unsupported and failed
observations. The Node JSON contracts cover seven compact listeners. For
the other methods, use [the protobuf decoder](../packages/tiktok-live/README.md#events).

The contract pipeline runs from normalized values to generated bindings.

```text
Rust normalized event
        │
        ▼
JSON Schema in packages/tiktok-live/schema/json/public
        │
        ▼
generated TypeScript in packages/tiktok-live/src/gen/json
```

The JSON schemas and generated TypeScript must be regenerated together. Public
fields use the JSON camelCase form; numeric identifiers that cross the JSON
boundary remain strings where the generated schema says so. Consumers must not
recreate event interfaces manually.

The runtime validator accepts boolean JSON Schemas (`true` always validates and
`false` always rejects), local `$ref` references, nested objects, arrays, and
the supported composition keywords. Contract tests cover schema generation,
generated bindings, and runtime validation.

When changing a public event, update the Rust struct, regenerate the schemas
and TypeScript bindings, run the package tests, and review downstream
consumers before changing the pinned signer revision.
