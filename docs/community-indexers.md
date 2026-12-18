# Community item-index APIs

Two community services index public Resonite inventory records:

| Service | What it indexes | Public API | Source / licence |
| --- | --- | --- | --- |
| **UniPocket** | Curated items with localized titles, descriptions, tags, comments and a timeline | `https://api.uni-pocket.com` | No public source or API contract found |
| **ResDex** | Public folders and records, with name search, query filters and resolved link targets | `https://resdex.moonclaw.eu` | [Orion_Moonclaw/resdex](https://codeberg.org/Orion_Moonclaw/resdex), AGPL-3.0 |

Neither API is official Resonite infrastructure. Both are read-only indexes over
public records, and both can change or disappear without notice. This page is a
snapshot of the services' public APIs, not a compatibility guarantee.

ResDex is the successor to [RedX](archive/redx.md). RedX is retired; its old API
notes are preserved in [archive/redx.md](archive/redx.md).

Observed on **2026-12-18**. Test with small requests and keep a fallback path;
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

## ResDex

- Repository: <https://codeberg.org/Orion_Moonclaw/resdex>
- Public instance: <https://resdex.moonclaw.eu>
- Unsafe/NSFW UI: <https://resdexunsafe.moonclaw.eu>
- In-game browser: <resrec:///U-1RtL0BiGzJI/R-06F4B25C62EFA6B7434326D91C98CF0AB611A398EA62920509D2C0FB0482B6A2>
- Help page: <https://resdex.moonclaw.eu/help.html>
- Auth: none for reads
- CORS: `Access-Control-Allow-Origin: *`
- Licence: AGPL-3.0
- Source snapshot: release `0.7.2`, commit `e111ea9` (2026-12-08)

ResDex is a Rust/Axum indexer and search frontend for public Resonite records.
Its public JSON API has only two endpoints:

- `GET /search`
- `GET /stats`

Folder browsing is done through `path:` filters in `/search`; there is no
separate browse, parent, origin-graph, BRSON-link or asset-proxy endpoint.
Unmatched `GET` paths fall back to the static SPA and return `index.html` with
`200 text/html`, so check the content type before parsing JSON. The raw crawl
dump is served separately at `/database.jsonl`.

### Data model

A search hit has this shape (field names are `snake_case`):

```json
{
  "id": "R-01a258ab-b6e9-7e34-9211-fb12b031f8ae",
  "name": "Ready Player Me 04",
  "owner_id": "G-Resonite",
  "owner_name": "Resonite",
  "record_type": "object",
  "path": [
    "Inventory",
    "Resonite Essentials",
    "Avatars",
    "Humanoid Avatars",
    "Ready Player Me"
  ],
  "asset_uri": "resdb:///edf75eb7b42879dc0f86f006cd9f622e151ea97287d0644cb655c7911c9cc806.brson",
  "thumbnail_uri": "https://assets.resonite.com/b1953a7dd70cb58e0029e8c57f30d1c3057860f56628e33df746c4224be8ee44",
  "category": "avatar",
  "rank_score": 39,
  "created_at": 1796783978,
  "modified_at": null
}
```

Fields:

- `id` is the Resonite record id (`R-...`).
- `name` is the record's display name. It is raw user content and may contain
  Resonite rich-text markup and newlines.
- `owner_id` is the owner's `U-...` or `G-...` id; `owner_name` is the display
  name.
- `record_type` is lowercase. Live hits are `directory`, `object` and `link`;
  the server's record enum also defines `texture`, `audio` and `unknown`.
- `path` is an array of parent path segments: the record's backslash-separated
  path split into segments, **excluding** the record's own name. Segments are
  raw strings and can contain Resonite rich-text markup and newlines, so
  sanitize them before display.
- `asset_uri` is the raw Resonite asset or record URI, usually
  `resdb:///...brson` for objects; `null` for folders and records without an
  asset.
- `thumbnail_uri` is already an absolute HTTP URL. The server rewrites
  `resdb:///` and `neosdb:///` thumbnails to
  `https://assets.resonite.com/<hash>` with the extension stripped; an original
  HTTP URL is returned as-is. It is `null` when the record has no thumbnail.
- `category` is a lower-case category name from the server's tag/component
  mappings, or `unknown`.
- `rank_score` is a popularity score: the number of distinct owners that link to
  the record's ancestor folders, propagated up the path, plus configured
  owner/path boosts (for example `G-Resonite` gets `+20` outside `Assets`). It is
  not a text relevance score, and records below `minimum_score` (`1` in the
  public config) are not indexed.
- `created_at` and `modified_at` are Unix timestamps in **seconds**, or `null`.
  `modified_at` is frequently `null` because the crawler trims modification data
  for records with `globalVersion <= 1`.
- **Link hits are pre-resolved.** For `record_type: "link"`,
  `name`/`owner_id`/`owner_name`/`path`/`asset_uri`/`thumbnail_uri` describe the
  link target, while `record_type` stays `link` and `id` is the original link
  record's id. A `path:` filter matches the link record's original stored parent
  path, but the returned `owner_id`, `path`, name and asset fields describe the
  resolved target. The web UI does not offer Copy URI for link hits; treat them
  as display/open-folder entries rather than constructing a `resrec:///` URI
  from the resolved owner id and link id.

### `GET /search`

Query parameters:

| Name | Type | Default | Notes |
| --- | --- | --- | --- |
| `q` | string | empty | Search terms and `key:value` filters; may be empty to list everything |
| `page` | integer | `1` | 1-based page number; clamped to `1..=total_pages` |
| `safeish_search` | enum | `On` | Exactly `On`, `Off`, or `UnsafeOnly` (case-sensitive) |

Unknown query parameters are ignored. There is no `size`, `from`, `type`,
`search_type` or `v` parameter; the page size is fixed. The web UI sends
`q`, `page` and `safeish_search`, with `safeish_search` omitted unless changed
from the default.

Response wrapper:

```json
{
  "total_results": 1920,
  "total_pages": 58,
  "results": [
    { "...": "same hit shape as above" }
  ],
  "processing_time": 3.37
}
```

- `total_results` is the total number of matching records after the safe-content
  filter and after link records are excluded (unless the query has a `path:`
  filter).
- `processing_time` is server-side milliseconds, as a floating-point number.
- The response does not echo `q`, `page`, or `safeish_search`.

#### Query syntax

`q` is tokenized on whitespace. Plain terms are lower-cased and must all occur
in the record's **plain name** (Resonite markup stripped, case-insensitive
substring match). Quotes group a phrase:

```text
"rock brushes"
```

Quotes are simply delimited by the next `"`; there is no backslash escape
syntax. Search does **not** inspect owner names, paths, tags or descriptions;
use filters for those. A token whose key is not a known filter (for example
`foo:bar`) is treated as a plain name term.

Filters use `key:value` or negated `key:!value`; values containing spaces should
be quoted as `key:"value"`. Filter keys are case-insensitive:

| Filter | Behaviour |
| --- | --- |
| `owner:value` | Matches `owner_id` exactly (case-sensitive) or `owner_name` case-insensitively, e.g. `owner:Resonite` or `owner:U-1RtL0BiGzJI` |
| `category:value` | Exact category match, case-sensitive, e.g. `category:avatar`; `category:unknown` is valid even though it is not listed by `/stats` |
| `path:"<ownerId>\<folder path>"` | Exact match on the record's parent path with owner prefix, using backslashes and exact case, e.g. `path:"G-Resonite\Inventory\Resonite Essentials\Tools\Brushes"`. Returns direct children of that folder. `/` and wildcards do not work. This is the folder-browsing filter. |
| `before:YYYY[-MM[-DD[THH:MM:SS]]]` | Records created strictly before 00:00 UTC on that date |
| `after:YYYY[-MM[-DD[THH:MM:SS]]]` | Records created on or after 00:00 UTC on that date |

Filter details:

- All terms and filters are combined with AND.
- Negation works on filters, e.g. `avatar category:!avatar` or
  `owner:!Resonite avatar`; a positive filter whose value is not found clears the
  result set, while a negated missing value is a no-op.
- Date-only values are UTC midnight. `before:2025-01-02` excludes all of
  January 2; `after:2025-01-01` includes January 1. Invalid date syntax makes a
  positive date filter return zero results (`200`, not an error).
- A `path:` filter includes `link` records in the candidate set; without any
  `path:` filter, link records are excluded from search results.
- The stored path can contain Resonite rich-text markup and newlines. When
  building a folder query from a returned hit, preserve the raw path string:
  join `path` segments with `\`, append the folder's `name` when browsing a
  folder, and prefix the owner id. The web UI builds
  `path:"<owner_id>\<joined segments and folder name>"`.

Example:

```bash
curl -sS --get \
  --data-urlencode 'q=avatar path:"G-Resonite\Inventory\Resonite Essentials\Avatars"' \
  --data 'page=1' \
  --data 'safeish_search=On' \
  'https://resdex.moonclaw.eu/search'
```

#### Pagination and ordering

- Page size is fixed at 50. A page returns up to **25 directory/link hits
  first**, then up to **25 other hits**.
- `total_pages` is
  `max(ceil(directory_and_link_count / 25), ceil(other_count / 25), 1)`.
  If one bucket is smaller, pages can contain fewer than 50 results; the last
  page can be only the remainder of one bucket. Empty results have
  `total_pages: 1` and `results: []`.
- Record ordering is fixed: `rank_score` descending, then `created_at`
  descending (missing timestamps last), then plain name ascending. The
  directory/other split is applied after sorting; each bucket keeps its relative
  order.
- `page=0` is not an error and returns page 1. A page past the end is clamped to
  the last page, so callers should stop at `total_pages` rather than relying on
  an empty response.

#### `safeish_search`

- `On` (default): safe-for-work results only.
- `Off`: both safe and NSFW results.
- `UnsafeOnly`: NSFW results only.

The values are case-sensitive enum variants; `safeish_search=on` is a `400`.
The API accepts all three values on the main instance; the web frontend only
enables the selector on `resdexunsafe.moonclaw.eu` or an IP-literal host. As a
size reference on 2026-12-18, `q=avatar` returned `1920` results for `On`,
`1951` for `Off`, and `31` for `UnsafeOnly` (safe + unsafe counts sum to `Off`).

### `GET /stats`

```json
{
  "version": "0.7.2",
  "source_code": "https://codeberg.org/Orion_Moonclaw/resdex",
  "privacy": "https://moonclaw.eu/privacy/",
  "total_records": 176762,
  "total_owners": 1063,
  "categories": [
    "avatar",
    "tooltip",
    "photo",
    "video",
    "colordialog",
    "audiostreamcontroller",
    "worldloadingprogress",
    "inspector",
    "audio",
    "model",
    "binary",
    "uix",
    "font",
    "texture",
    "keyboard",
    "facet",
    "world"
  ]
}
```

- `total_records` counts all indexed records, including NSFW records and link
  records. It is larger than an unfiltered `/search` `total_results` because
  search excludes links unless `path:` is present (and excludes NSFW when
  `safeish_search` is `On`).
- `total_owners` is the number of distinct owner ids in the index.
- `categories` comes from the server configuration, not from the current hit
  counts. It may list categories with no results and does not include `unknown`;
  results can still use `category: "unknown"`.
- `version`, `source_code` and `privacy` are informational metadata.

### Errors and limits

- Missing required parameters are not a problem: `q` defaults to empty and
  `page` defaults to `1`. `safeish_search` defaults to `On`.
- Invalid parameter types return `400` with `text/plain` body, for example:
  - `Failed to deserialize query string: safeish_search: unknown variant \`on\`, expected one of \`On\`, \`Off\`, \`UnsafeOnly\``
  - `Failed to deserialize query string: page: invalid digit found in string`
- Non-GET methods on `/search` or `/stats` return `405` with an empty body and
  `Allow: GET,HEAD`.
- CORS is fully open: normal responses carry
  `Access-Control-Allow-Origin: *`; preflight `OPTIONS` returns `200` with
  `Access-Control-Allow-Methods: GET,POST,PUT,DELETE,OPTIONS` and
  `Access-Control-Allow-Headers: *` (the actual route handlers still accept GET
  only).
- No `RateLimit` headers or authentication were observed on 2026-12-18.
- Unknown `GET` paths return the HTML SPA (`200 text/html`), not a JSON 404.
- Invalid or unknown route suffix under the API is not a JSON error; parse JSON
  only when the response content type is `application/json`.

### Raw crawl dump

`GET /database.jsonl` serves the latest crawl directly from the instance's
reverse proxy, outside the JSON API. On 2026-12-18 it was 609,808,622 bytes with
`Content-Disposition: attachment; filename="database.jsonl"` and
`Accept-Ranges: bytes`.

Each line is one raw crawler record (camelCase), not a search hit:

```json
{
  "ownerId": "G-Resonite",
  "ownerName": "Resonite",
  "id": "R-...",
  "name": "Resonite Essentials",
  "recordType": "directory",
  "path": "Inventory",
  "assetUri": null,
  "thumbnailUri": null,
  "tags": ["resonite", "essentials"],
  "creationTime": "2023-07-29T19:48:47.0637414Z",
  "lastModificationTime": "2023-07-29T19:48:51.0417404Z",
  "version": { "globalVersion": 2 },
  "rootSlotComponents": []
}
```

- `path` here is a single backslash-separated string, not an array.
- Link records store the target record URI in `assetUri` (for example
  `resrec:///G-Resonite/Inventory/Resonite Essentials`).
- Optional fields such as `lastModificationTime`, `version` and
  `rootSlotComponents` may be absent; timestamps are ISO strings.
- The dump is roughly 610 MB and has no pagination or filtering; it is intended
  for local indexing/research, not for a desktop client to download or mirror.

### Integration notes

- Use ResDex when the goal is **raw record or public-folder search** and
  `owner` / `category` / `path` / date filters. Use UniPocket for curated
  localized discovery.
- For a non-link hit, build the record URI as
  `resrec:///<owner_id>/<id>`. For a directory hit, the same URI is the folder
  record; spawning it in Resonite opens the folder. For link hits, do not build
  that URI from the hit's mixed fields; open the target folder with
  `path:"<owner_id>\<path segments>\<name>"` instead.
- For object thumbnails, use `thumbnail_uri` directly when present. It is already
  an `https://assets.resonite.com/<hash>` URL; cache thumbnails and retry on
  failure. `asset_uri` remains the raw `resdb:///` URI for direct payload access.
- Sanitize `name`, `owner_name` and every `path` segment: they can contain
  Resonite rich-text markup and newlines. Pass them through the app's existing
  rich-text renderer or strip tags; never render them as HTML.
- Folder browsing is iterative: query `path:` on a folder's full path, filter
  results by `record_type` (`directory`/`link` vs others), and repeat with the
  child folder's own path. There are no synthetic `(up)` entries and no
  navigation-history objects; keep the breadcrumb in the client.
- `safeish_search` defaults to `On`; keep that as the default for the app. Do not
  expose `Off`/`UnsafeOnly` without an explicit opt-in.
- Send an identifying `User-Agent`, keep concurrency low, cache results where
  possible, and do not download `/database.jsonl` from the app.
- Check `Content-Type` before parsing JSON because the SPA fallback returns HTML
  for unknown paths.

---

## Choosing between them

| Need | UniPocket | ResDex |
| --- | --- | --- |
| Editorial item search | Yes; localized titles/descriptions, tags and comments | No |
| Raw record/folder search | Limited to submitted items | Yes; name terms plus owner, category, path and date filters |
| Folder browsing | No | Yes, via `path:` filter on `/search` |
| New/updated timeline | Yes | No |
| Random discovery | `item/randoms` | Search with empty `q` and a page (fixed 50/page) |
| Link targets | Not exposed | Pre-resolved link hits when a `path:` filter is present |
| Thumbnails | `object.thumbnailUri` | `thumbnail_uri` (absolute asset URL) |
| Spawn record | `resrec:///object.ownerId/object.id` | `resrec:///owner_id/id` for non-link hits; open folder path for links |
| Bulk dump | No | `/database.jsonl` (~610 MB as of snapshot) |
| Auth | None | None |
| Browser CORS | Only `uni-pocket.com` | `*` |
| Write API | None observed | None |

For Resonitex, a practical split is:

1. **UniPocket** for a “Discover” tab: search, localized cards, comments and
   recent activity.
2. **ResDex** for a “Records” search or folder browser when raw inventory paths
   and Resonite record types matter.
3. Cache thumbnails and search results locally, show attribution, and degrade to
   the existing Resonite APIs when either community service is unavailable.

## Ground rules

- These are volunteer-run indexes. Send an identifying `User-Agent`, keep
  concurrency low, and respect `429`/rate-limit responses.
- Do not mirror entire indexes or bypass CORS with a public proxy. Do not fetch
  ResDex's `database.jsonl` dump from the app.
- Link back to the item page / instance instead of rehosting creator content.
- Treat titles, descriptions, owner names, paths and comments as untrusted user
  content: strip Resonite rich text or render it with the app's existing
  sanitizer, never as HTML.
- APIs can change without notice. Keep endpoint URLs and response parsing behind
  a small adapter so a broken community service does not break the app.
