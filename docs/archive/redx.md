# RedX (archived)

> **Archived:** RedX is retired. [ResDex](../community-indexers.md#resdex) is its
> successor. This page preserves the RedX API notes as observed on 2026-12-13;
> the endpoints below may no longer be available.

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
