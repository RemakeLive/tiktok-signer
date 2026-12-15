# 10 — Authorized API feasibility

## Can Login Kit provide the LIVE event stream?

As of 2026-12-15, the [public scopes](https://developers.tiktok.com/docs/en/tiktok-api-scopes)
do not document access to real-time room chat, gifts, likes, joins or room state
through ordinary user OAuth. The listed LIVE partner scopes cover daily creator
statistics and reporting partner events. Neither supplies a live room feed.

[Desktop Login Kit](https://developers.tiktok.com/docs/en/login-kit-desktop)
is useful for linking a profile in the host application. Its access token is scoped
to approved APIs. It cannot be assumed to authorize room creation, RTMP credentials
or moderation. Keep viewer sessions, OAuth and creator credentials separate.
See the [coverage and integration plan](21-live-coverage-plan.md).

The following product notes are from the August 2026 review. Confirm current
eligibility with TikTok before relying on them.

## Authorized surfaces and what they cover

| Surface | Auth | Covers | Live events? |
|---|---|---|---|
| **Research API** | Vetted application; non-commercial | Public accounts (profiles, followers/following, liked/pinned/reposted videos), content, and shops | No |
| **Display API** | User OAuth (Login Kit) | `GET /v2/user/info/` (`open_id`, `union_id`, `avatar_url`, `display_name`); `POST /v2/video/list/` and `/v2/video/query/` (published video metadata) | No |
| **Login Kit / Content Posting API** | User OAuth | Identity, and publishing videos on the user's behalf | No |

### Research API eligibility (narrow)

The Research API is not generally available. Access is limited to:

- academic institutions in the US, EEA, UK, or Switzerland;
- EU-based non-profit / independent research organizations (beta, select countries);
- Brazilian institutions studying online youth safety.

Applicants must show research expertise, independence from commercial interests, a non-commercial
basis, disclosed funding, a proportionate proposal, ethics review, and a data-security commitment.
A connector shipping LIVE event data to end users does not fit this program, and even if admitted,
the data it returns is not live webcast events.

### Display API (closest thing to "official", still wrong shape)

The Display API requires each end user to authorize your app via Login Kit. It returns that user's
own profile and their published (VOD) video metadata — `id`, `title`, `duration`,
`cover_image_url` (expiring), `share_url`, `embed_link`. It has no live-stream, webcast, or
real-time event capability, and it only ever sees the authorizing user's own account, not an
arbitrary creator's live room.

## Current transport

The [WebView was removed](11-webview-removal.md). The viewer path uses
[direct WebSocket transport](12-transport-reverse-engineering.md) with an embedded
signer. It does not require an interactive login or a signed HTTP fetch.
For sanctioned access beyond the documented scopes, confirm the specific
capabilities with TikTok before implementing a creator provider.

## Sources

- [TikTok Research API — access & eligibility](https://developers.tiktok.com/products/research-api/)
- [TikTok Display API — getting started](https://developers.tiktok.com/doc/display-api-get-started/)
- [TikTok Login Kit overview](https://developers.tiktok.com/doc/login-kit-overview)
- [TikTok scopes overview](https://developers.tiktok.com/doc/scopes-overview)
