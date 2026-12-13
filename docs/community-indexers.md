# Community item-index APIs

Two community services index public Resonite inventory records:

| Service | What it indexes | Public API | Source / licence |
| --- | --- | --- | --- |
| **UniPocket** | Curated items with localized titles, descriptions, tags, comments and a timeline | `https://api.uni-pocket.com` | No public source or API contract found |
| **RedX** | Raw Resonite records and public folders, with a searchable record graph | `https://redx.adamski2003.lol` (fork) | [AdamK2003/redx](https://github.com/AdamK2003/redx), MIT |

Neither API is official Resonite infrastructure. Both are read-only indexes over
public records, and both can change or disappear without notice. This page is a
snapshot of what the clients currently call, not a compatibility guarantee.

Observed on **2026-12-13**. Test with small requests and keep a fallback path;
do not make either service a hard dependency of the app.

## Common record conventions

- A Resonite user or group id starts with `U-` or `G-`; a record id starts with
  `R-`.
- A record URI is `resrec:///<ownerId>/<recordId>`.
- An asset URI is `resdb:///<hash>.<extension>`.
- `https://assets.resonite.com/<hash>` serves the asset. **Strip the extension**
  from the `resdb` hash: `resdb:///abc.webp` becomes
  `https://assets.resonite.com/abc`.
- Records have `recordType` `object`, `directory`, `link` or `world`. For
  objects, `objectType` is the Resonite category (`common_avatar`, `model`,
  `texture`, and so on).
- Paths use backslashes and usually start with `Inventory\`.
- Timestamps are ISO 8601 UTC.

---

## UniPocket

- Site: <https://uni-pocket.com>
- API: `https://api.uni-pocket.com`
- Item page: `https://uni-pocket.com/en/items/<item-id>`
- API prefix: `/api`
- Auth: none for reads
- CORS: only `https://uni-pocket.com` is allowed
- Public write API: none observed

The site is a React SPA. Its configuration exposes the API base as
`{"apiUrl":"https://api.uni-pocket.com"}`. There is no public OpenAPI document;
the endpoints below come from the shipped frontend bundle and live responses.

### Data model

An **item** is UniPocket's editorial wrapper around one public Resonite record.
Its id is a UUID; this is not the Resonite record id.

```json
{
  "id": "040f2df5-7465-4ff4-a9f9-40ac4ad7a2f4",
  "ownerId": "U-mirpasec",
  "type": "item",
  "createdAt": "2026-04-12T09:12:17.361Z",
  "updatedAt": "2026-12-12T08:35:36.223Z",
  "spawnCount": 0,
  "title": {
    "ja": "Lens flare MK.III : MirPASEC",
    "en": "Lens flare MK.III : MirPASEC",
    "ko": "Lens flare MK.III : MirPASEC"
  },
  "description": {
    "ja": "…",
    "en": "…",
    "ko": "…"
  },
  "tags": [
    {
      "id": "5049b8c0-fe65-49ce-a151-1dbf18c81e8c",
      "itemCount": 418,
      "en": "Art",
      "ko": "Art",
      "ja": "アート"
    }
  ],
  "authors": ["U-1OrJlUoC86i", "U-haja"],
  "object": {
    "id": "R-01a26961-780b-75ac-a8a7-f283f4536c68",
    "name": "Lens flare MK.III : MirPASEC",
    "path": "Inventory\\MirPASEC 아이템상자\\Decorations\\Lens flare MK.III",
    "rating": 0,
    "visits": 0,
    "ownerId": "U-mirpasec",
    "assetUri": "resdb:///6b905625c55d8656b0f8bb9b2d9a55a6111a7f8fc1bcf59351425d4cd7cb220f.brson",
    "isListed": false,
    "isPublic": true,
    "isDeleted": false,
    "ownerName": "MirPASEC",
    "recordType": "object",
    "randomOrder": 0,
    "creationTime": "2026-12-12T08:32:05.131968Z",
    "thumbnailUri": "resdb:///ad007fc07789abbbc4f9aeb5c63722d0aba065f977ec049b0a3f480d6501744f.webp",
    "lastModificationTime": "2026-12-12T08:32:05.133957Z"
  }
}
```

Notes:

- `title` and `description` are localized objects with `en`, `ja` and `ko`.
  Pick the user's language and fall back to `en` or `ja`.
- `authors` are Resonite user ids, not display names, and may be empty.
- `object` is the underlying public record. Use `object.ownerId` plus
  `object.id` to build its `resrec` URI.
- `object.assetUri` is the `.brson` object payload. A Resonite client normally
  spawns the record URI; the asset URI is useful for direct asset fetches.
- `object.thumbnailUri` is a `resdb` webp. Strip `.webp` for the asset host.
- `spawnCount` is informational and is often `0`.
- `tags[].itemCount` is meaningful in the search facet list; in item payloads it
  is often `0`.
- The top-level `type` is `item` in search and timeline results; the detail
  endpoint can expose the underlying record type (for example `object`). Treat
  `object.recordType` / `object.objectType` as authoritative.

### `GET /api/search`

Search items and return tag facets.

Required query parameters:

| Name | Type | Notes |
| --- | --- | --- |
| `q` | string | Search text; may be empty to list everything |
| `size` | integer | Page size; `2`, `20`, `200` work. Use a small value |
| `page` | integer | 1-based page number; `0` returns a server error |

Optional:

| Name | Type | Notes |
| --- | --- | --- |
| `tags` | UUID | Repeat the parameter to require every tag (AND) |

Do **not** send tags as a comma-separated value; `tags=a,b` is treated as one
unknown id and returns no items.

Example:

```bash
curl -sS --get \
  --data-urlencode 'q=lens flare' \
  --data 'size=20' \
  --data 'page=1' \
  'https://api.uni-pocket.com/api/search'
```

Response:

```json
{
  "totalItems": 33,
  "totalPages": 2,
  "tags": [
    {
      "id": "f7ba076e-4437-444b-a13d-9486b2ecd80f",
      "itemCount": 18,
      "en": "Tool",
      "ko": "Tool",
      "ja": "ツール"
    }
  ],
  "items": []
}
```

- `totalPages` is computed from `totalItems / size`. With `size=0` it is `null`;
  avoid `size=0`.
- With no matches, `totalItems`, `totalPages`, `tags` and `items` are all empty
  or zero.
- A page beyond the last page returns an empty `items` array, still `200`.
- The `tags` array is a facet for the current query, not the complete global tag
  list.
- `q` searches item text and owner names. It does not search raw `U-` ids:
  searching `U-mirpasec` returns nothing, while `MirPASEC` matches.
- The service does not advertise a hard `size` limit. Large values produce very
  large responses; 20–50 is a reasonable client limit.

### `GET /api/timeline?size=N`

Recent site events, newest first. `size` is required; there is no `page`
parameter.

```json
[
  {
    "type": "UpdateItem",
    "item": { "...": "same item shape as search" },
    "eventTime": "2026-12-12T08:35:36.267Z"
  },
  {
    "type": "Comment",
    "comment": {
      "id": "cd3d8cc8-9512-43d4-9d82-2af14d6a811e",
      "userId": "U-YOUR",
      "comment": "…",
      "createdAt": "2026-10-28T15:08:55.551Z"
    },
    "item": { "...": "same item shape as search" }
  }
]
```

Event types observed: `NewItem`, `UpdateItem`, `Comment`.

- `NewItem` and `UpdateItem` carry `eventTime`.
- `Comment` has no top-level `eventTime`; use `comment.createdAt` for sorting.
- `size` is the number of events, not a page size. The endpoint accepts large
  values; keep it bounded.

### `GET /api/item/{item-id}`

Returns one item object without the search facet wrapper.

- `{item-id}` is the UniPocket UUID, not `R-...`.
- Unknown or malformed ids currently produce a `500` with an empty body.
  Resolve ids from search or timeline first.

### `GET /api/item/{item-id}/comments`

Returns comments for an item:

```json
{
  "status": "success",
  "data": [
    {
      "id": "cd3d8cc8-9512-43d4-9d82-2af14d6a811e",
      "comment": "…",
      "itemId": "3d05224e-6a39-4ecc-8afe-df774175e679",
      "User": {
        "uuid": "U-YOUR",
        "neosUserId": "U-YOUR",
        "name": "YOUR",
        "iconUrl": "resdb:///dc3cc1ff4a23831b83891d0716fad4673130634753f3815765d64551d60d4daf.webp"
      }
    }
  ]
}
```

The wrapper is `{status, data}`. `User.neosUserId` is the legacy field name;
`User.uuid` carries the Resonite user id. Comments from this endpoint do not
include the `createdAt` field that the timeline comment object has.

### `GET /api/users/{user-id}`

```json
{
  "id": "U-mirpasec",
  "name": "MirPASEC",
  "iconUrl": "resdb:///c24859609cd17714e2a478923a7916b745d9ad27c9170eceb674d776664624aa.webp"
}
```

Unknown users return `404` with `{"status":"not found"}`. There is no user
search endpoint in the frontend bundle; resolve names through item search.

### `GET /api/item/randoms?count=N`

Returns an array of random items. `count` is required; `count=0` returns `[]`.
The response uses the same item shape as search, without the facet wrapper.

### Errors and limits

- Missing required query parameters: `400` with an empty body.
- Bad `page=0`: `500` with an empty body.
- Unknown item id: `500` with an empty body.
- Unknown user: `404` with `{"status":"not found"}`.
- Unknown route: a Fastify-style
  `{"message":"Route … not found","error":"Not Found","statusCode":404}`.
- `OPTIONS` advertises `GET, HEAD` only.
- CORS is scoped to `https://uni-pocket.com`; a browser on another origin cannot
  read the API directly. A desktop client is not subject to that restriction.
- No rate-limit headers were observed. Do not turn this into a bulk mirror.

### Integration notes

- Use UniPocket when the goal is **curated discovery**: localized names,
  descriptions, tags, comments, and a timeline.
- Open the item page at
  `https://uni-pocket.com/en/items/<item-id>` for the human-facing view.
- To offer “spawn this item”, build
  `resrec:///<object.ownerId>/<object.id>`; the object's `assetUri` is an
  alternative direct payload.
- Thumbnail: take the hash out of `object.thumbnailUri` and request
  `https://assets.resonite.com/<hash>`.
- Do not assume that a write or upload endpoint exists. The public web client
  only reads; item submission is handled elsewhere.

---

## RedX

- Repository: <https://github.com/AdamK2003/redx>
- Public fork: <https://redx.adamski2003.lol>
- Original instance: <https://redx.cloudns.org> (observed returning `404` on
  the API paths on 2026-12-13)
- Auth: none
- CORS: no `Access-Control-Allow-Origin` header; same-origin browser use only
- Licence: MIT

RedX is an Express/Meilisearch indexer and search frontend for public Resonite
records. The repository includes the spider, the indexer and the server. The
public API is read-only; there is no write API.

The routes are defined as Express paths with a required format suffix:

- `/search.json`, `/search.animj`, `/search.animx`
- `/browse.json`, `/browse.animj`, `/browse.animx`
- `/browse-parent.json`, `/browse-parent.animj`, `/browse-parent.animx`
- `/link.brson`, `/link.bson`, `/link.lz4bson`
- `/parent-link.brson`, `/parent-link.bson`, `/parent-link.lz4bson`
- `/origin.json`
- `/asset/:id`

There is no `/search` alias; omitting the suffix returns `404`.

### Search

`GET /search.{json,animj,animx}`

Query parameters:

| Name | Type | Default | Notes |
| --- | --- | --- | --- |
| `q` | string | empty | Empty lists all records matching the filters |
| `type` | string | none | Repeatable. Record filters or object types |
| `search_type` | string | all four | Repeatable. Which fields `q` searches |
| `size` | integer | 10 | 1–200 |
| `from` | integer | 0 | Offset |
| `v` | integer | 0 | Echoed in metadata; client version marker |
| `image_weight` | float | 0 | 0–1; accepted, currently a stub in this fork |

`type` values:

- Record types: `directory`, `link`, `object`, `world`.
- Object types: `common_avatar`, `model`, `common_tooltip`, `facet`,
  `virtual_keyboard`, `uix`, `world_orb`, `other`, `material`, `texture`,
  `video`, `audio`, `text`, `binary`.

If no `type` is supplied, the server searches `directory` and `object` records.
If any non-record value is supplied, it is treated as an `objectType` filter.

`search_type` values:

- `search_name`
- `search_author`
- `search_path`
- `search_tags`

If omitted, all four are used. An unknown value is ignored and the server falls
back to all fields.

Example:

```bash
curl -sS --get \
  --data-urlencode 'q=avatar' \
  --data 'type=common_avatar' \
  --data 'size=20' \
  --data 'from=0' \
  'https://redx.adamski2003.lol/search.json'
```

`search.json` response:

```json
{
  "v": 0,
  "total": 1000,
  "hits": [
    {
      "ownerId": "G-Creator-Jam",
      "ownerName": "Creator Jam",
      "id": "R-20fd5979-65f0-43b1-a2a6-b2bb79888c0b",
      "name": "Avatar",
      "tags": ["holder", "avatar", "common_avatar"],
      "recordType": "object",
      "objectType": "common_avatar",
      "type": "common_avatar",
      "path": "Inventory\\Creator Jam Public\\Avatars\\IK less Avatars",
      "assetUri": "resdb:///b4dd53e90d0a10e502ec18515c72ab224b9167d4a171fde6aa64c10b10a210ba.brson",
      "spawnUri": "resdb:///b4dd53e90d0a10e502ec18515c72ab224b9167d4a171fde6aa64c10b10a210ba.brson",
      "spawnParentUri": "http://redx.adamski2003.lol/parent-link.brson?ownerId=G-Creator-Jam&id=R-20fd5979-65f0-43b1-a2a6-b2bb79888c0b&v=2",
      "thumbnailUri": "resdb:///8ba1ae7e8531ba34903440f57ef0abc3118c749b5cea879d3d4f03c8329550b8.webp",
      "browseUri": null,
      "browseParentUri": "http://redx.adamski2003.lol/browse-parent.json?ownerId=G-Creator-Jam&id=R-20fd5979-65f0-43b1-a2a6-b2bb79888c0b",
      "assetUrls": [
        {
          "type": "asset",
          "uri": "resdb:///b4dd53e90d0a10e502ec18515c72ab224b9167d4a171fde6aa64c10b10a210ba.brson",
          "id": "b4dd53e90d0a10e502ec18515c72ab224b9167d4a171fde6aa64c10b10a210ba",
          "ext": "brson"
        }
      ]
    }
  ]
}
```

Fields:

- `total` is Meilisearch's estimated total, not necessarily the number of
  fetchable hits. It can be much larger than `size`; for example an empty query
  returned `62759` while `q=avatar` returned `1000`.
- `type` is `objectType` for objects, otherwise `recordType`.
- `spawnUri` is the direct spawn target: an `assetUri` for objects, a record URI
  for directories, or a generated `/link.brson` URL for links.
- `spawnParentUri` is a BRSON link to the parent folder.
- `browseUri` is present for directories and links.
- `browseParentUri` is present for directories, links and objects.
- `assetUrls` contains the main asset, thumbnail and texture, plus derived
  `raw_file_asset:` / `clip_asset:` tags. `directUrl` is only set when the
  original asset was already an HTTP URL.
- Generated URLs may use `http://` even when the public instance is HTTPS. Do
  not trust the scheme; build URLs from the instance you are using.
- `image_weight` is validated but image similarity search is stubbed out in this
  fork; it currently has no effect.

### Alternate search formats

`/search.animj` returns the same results as an AnimJ document:

```json
{
  "name": "response",
  "globalDuration": 1,
  "tracks": [
    {
      "trackType": "Discrete",
      "valueType": "int",
      "data": { "node": "_meta", "property": "total", "keyframes": [{ "time": 0, "value": 1000 }] }
    }
  ]
}
```

`/search.animx` returns the binary AnimX encoding
(`application/octet-stream`). These are intended for in-game Resonite UIX and
are not needed by a normal JSON client.

### Browse

`GET /browse.{json,animj,animx}`

Required:

| Name | Type | Notes |
| --- | --- | --- |
| `ownerId` | string | `U-...` or `G-...` |
| `id` | string | `R-...`; record must be a directory |

Optional:

| Name | Type | Default | Notes |
| --- | --- | --- | --- |
| `size` | integer | 10 | 1–200 |
| `from` | integer | 0 | Offset |
| `hist` | string | empty | Repeatable, URL-encoded navigation history |
| `incoming` | boolean | false | Accepted; currently a TODO in the server |
| `v` | integer | 0 | Metadata marker |

The response is a browse page:

```json
{
  "v": 0,
  "total": 12,
  "modalTitle": "Browse: My Folder",
  "spawnUri": "resrec:///U-Example/R-...",
  "hist": [{ "name": "Inventory", "browseUri": "…" }],
  "hits": [
    {
      "name": "(up)",
      "browseUri": "…"
    },
    {
      "name": "An object",
      "ownerId": "U-Example",
      "id": "R-...",
      "recordType": "object",
      "type": "model",
      "spawnUri": "resdb:///...brson",
      "thumbnailUri": "resdb:///...webp"
    }
  ]
}
```

The server prepends synthetic `(back)` and `(up)` entries when applicable.
`hist` is an opaque navigation history; clients can echo the values returned by
the server instead of constructing them.

**Observed availability:** this endpoint currently returns
`500 index.getDocuments is not a function` on the public fork. The implementation
and schema above are from the repository, but the live browse path is not
reliable at the time of writing.

### Browse parent

`GET /browse-parent.{json,animj,animx}`

Same parameters as `browse`, plus `depth` (default `0`, minimum `0`). The
endpoint resolves the parent directory and redirects to a `browse` URL. It is
useful for an “up” action without resolving the parent client-side.

**Observed availability:** `500` on the public fork at the time of writing.

### Origin graph

`GET /origin.json?record=<resrec-uri>&maxDepth=<0..5>`

Returns a graph of the record, its parent chain and folders that link to it:

```json
{
  "recordUri": "resrec:///U-Example/R-...",
  "ownerId": "U-Example",
  "ownerName": "Example",
  "id": "R-...",
  "path": "Inventory\\Public",
  "name": "My Folder",
  "recordType": "directory",
  "parent": {
    "recordUri": "resrec:///U-Example/Inventory/Public",
    "ownerId": "U-Example",
    "path": "Inventory",
    "name": "Public",
    "maxDepthExceeded": true
  },
  "linkedFrom": [
    {
      "recordUri": "resrec:///U-Other/R-...",
      "ownerId": "U-Other",
      "id": "R-...",
      "path": "Inventory",
      "name": "An index",
      "recordType": "directory",
      "root": true
    }
  ]
}
```

- `maxDepth` is `0..5`, default `3`.
- Nodes may contain `root`, `circular`, `notFound` or `maxDepthExceeded`.
- `linkedFrom` contains incoming link records and is deduplicated by record in
  the best case; the fork has produced duplicates.
- Rate limit: **10 requests per minute per IP** (`RateLimit` and
  `RateLimit-Policy` response headers). This is the only explicit rate limit in
  the server.
- **Observed availability:** `maxDepth=1` works on the public fork; deeper
  traversals currently fail with a Meilisearch filter-expression `500`.

### BRSON link endpoints

These return binary Resonite object data, not JSON.

### `GET /link.{brson,bson,lz4bson}`

Query:

- `target` — a `resrec:///...` URI (validated)
- `targetName` — non-empty name
- `format` — `brson`, `bson` or `lz4bson`

This builds an inventory-link object so a client can spawn a record from a
generated link. `content-type` is `application/octet-stream`.

### `GET /parent-link.{brson,bson,lz4bson}`

Query:

- `ownerId` — `U-...` or `G-...`
- `id` — `R-...`
- `depth` — optional, minimum `0`
- `format` — `brson`, `bson` or `lz4bson`

Returns a link to the record's parent directory. **The public fork currently
returns `500` for this path**, likely the same filter-building bug as `browse`.

### Asset proxy

`GET /asset/:id`

Streams `https://assets.resonite.com/<id>`. Optional:

- `format` — appended to the filename as an extension
- `filename` — download filename, defaults to the id

The response sets `Content-Disposition: attachment`, so browsers download the
asset instead of rendering it inline. This is a convenience proxy, not a
Resonite API.

### Errors

- Validation failures: `400`
  `{"message":"Invalid request","errors":[{"param":"…","msg":"Invalid value","location":"query"}]}`
- Missing record or directory: `404` `{"message":"Record not found"}`
- Unknown route: `404` `{"message":"Cannot GET /path"}`
- Internal index/filter failures: `500` `{"message":"<details>"}`

### Integration notes

- Use RedX when the goal is **raw record search** or **folder browsing**, and
  when the app wants Resonite record metadata rather than editorial copy.
- Search can return object, directory, link and world records. Use `type` to
  narrow by category.
- For object thumbnails, take the `resdb` hash and fetch
  `https://assets.resonite.com/<hash>`; the `/asset/:id` proxy also works.
- For a “spawn” action, prefer `rec.spawnUri` when it is a `resdb` or `resrec`
  URI. For links and parent links, fetch the BRSON endpoint and feed the bytes to
  the same inventory-link handling the app already uses for Resonite records.
- Do not rely on generated `http://` URLs from the API. Rebuild them against the
  instance origin and HTTPS.
- The API has no CORS headers. Do not try to call it from a browser page on a
  different origin; use a desktop client or your own backend.
- Check live availability before shipping a browse UI. Search, thumbnails and
  `link.brson` were working on the public fork; `browse`, `browse-parent`,
  `parent-link` and deeper `origin` traversals were not.

---

## Choosing between them

| Need | UniPocket | RedX |
| --- | --- | --- |
| Editorial item search | Yes; localized titles/descriptions, tags, comments | No |
| Raw record/folder search | Limited to submitted items | Yes |
| Folder browsing | No | `browse` (currently broken on the public fork) |
| New/updated timeline | Yes | No |
| Random discovery | `item/randoms` | Not exposed |
| Thumbnails | `object.thumbnailUri` | `thumbnailUri` / `assetUrls` |
| Spawn record | `resrec:///object.ownerId/object.id` | `spawnUri` + BRSON link endpoints |
| Auth | None | None |
| Browser CORS | Only `uni-pocket.com` | None |
| Write API | None observed | None |

For Resonitex, a practical split is:

1. **UniPocket** for a “Discover” tab: search, localized cards, comments and
   recent activity.
2. **RedX** for a “Records” search or folder browser when raw inventory paths
   and Resonite record types matter.
3. Cache thumbnails and search results locally, show attribution, and degrade to
   the existing Resonite APIs when either community service is unavailable.

## Ground rules

- These are volunteer-run indexes. Send an identifying `User-Agent`, keep
  concurrency low, and respect `429`/`RateLimit` responses.
- Do not mirror entire indexes or bypass CORS with a public proxy.
- Link back to the item page / instance instead of rehosting creator content.
- Treat titles, descriptions and comments as untrusted user content: strip
  Resonite rich text or render it with the app's existing sanitizer, never as
  HTML.
- APIs can change without notice. Keep endpoint URLs and response parsing behind
  a small adapter so a broken community service does not break the app.
