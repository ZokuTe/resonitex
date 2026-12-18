# API notes

The app uses the public SkyFrost endpoints documented on the
[Resonite wiki](https://wiki.resonite.com/API), with the SignalR JSON protocol at
`wss://api.resonite.com/hub`. This file is for protocol and integration work; it
is not required to use the app.

## HTTP

- `POST /userSessions`
- `PATCH /userSessions` (session keep-alive)
- `GET /users/{id}`
- `PUT /users/{id}/profile`
- `GET /users?name=`
- `GET /users/{id}/contacts`
- `GET /users/{id}/messages`
- `GET /sessions`
- `GET /sessions/{id}`
- `GET /stats/onlineStats`
- `GET /users/{id}/memberships`
- `GET /platform`

## Community events

- `GET https://events.resonite.com/v2/events?format_type=JSON`

The public community calendar is fetched independently of the Resonite API and
does not require an account.

## Status and Steam

- `GET status.resonite.com/api/status-page/resonite`
- `GET status.resonite.com/api/status-page/heartbeat/resonite`
- `GET status.resonite.com/api/status-page/incident-history`
- `GET ISteamNews/GetNewsForApp` (appid `2519830`)

Status data comes from Uptime Kuma; Steam news uses the public endpoint and does
not require a Steam Web API key.

## Records

- `GET /users/{id}/records?path=`
- `GET /users/{id}/records` (no `path` returns all owned records; used to list
  uploaded `world` records, including unpublished/unlisted ones)
- `GET /users/{id}/records/{recordId}`
- `GET /users/{id}/storage`
- `PUT` / `DELETE /users/{id}/records/{recordId}`
- `POST /records/pagedSearch` (public/listed record search; `byOwner` returns
  only published/listed worlds, not all uploaded worlds)

## Assets

- `GET /assets/{hash}`
- `POST /users/{id}/records/{recordId}/preprocess` and its polling endpoint
- `POST /users/{id}/assets/{hash}/upload?size=`
- The signed archive PUT
- Multipart `PATCH`
- `GET /assets.resonite.com/{hash}`

`resdb:///hash.ext` resolves to the asset host with the extension stripped.
Upload URLs are pinned to `skyfrost-archive.resonite.com`; they never receive
the API token or follow redirects.

## Hub

The client sends `Authorization: res <uid>:<token>`, `UID` (a hash of the
machine id), and a `User-Agent`. The hub accepts a WebSocket upgrade without a
`User-Agent`, but silently drops `SendMessage` invocations from it, so the
client always sends one.

Functions used:

- `InitializeContacts` (stream)
- `RequestStatus`
- `SendMessage`
- `MarkMessagesRead`
- `UpdateContact`
- `ListenOnKey`

Events used:

- `ReceiveMessage`
- `MessageSent`
- `MessagesRead`
- `ReceiveStatusUpdate`
- `ReceiveSessionUpdate`
- `RemoveSession`
- `ContactAddedOrUpdated`

Presence hashes are `SHA-256(sessionId + hashSalt)` in uppercase hex, which is
how a session id is matched to a status entry.

## Compatibility quirks

The API is explicitly unstable; every model tolerates missing, `null`, and
unknown fields so a new Resonite build cannot crash the window. Two quirks are
handled explicitly:

- Contact lists use `0001-01-01T00:00:00` as "never".
- Message queries reject `maxItems` above 100.

The process uses one HTTP client and one long-lived WebSocket per sign-in.

## Community item indexes

Public, read-only indexes of Resonite inventory records:

- [UniPocket](https://uni-pocket.com) — curated items, localized metadata,
  comments and a timeline; API at `https://api.uni-pocket.com`.
- [ResDex](https://codeberg.org/Orion_Moonclaw/resdex) — public folder and
  record search; public API at `https://resdex.moonclaw.eu`. ResDex replaces
  the retired RedX index; old RedX notes are in [archive/redx.md](archive/redx.md).

See [community-indexers.md](community-indexers.md) for endpoints, response
shapes, availability notes and integration guidance. Neither service is
official Resonite infrastructure, and neither is required by the app.
