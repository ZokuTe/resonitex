# Mod-management architecture (backend view)

This document covers only the parts of Resolute related to mod management: the
`crates/resolute` library and its data flow, storage, download transaction, and
discovery logic. The application shell, frontend, windows, and release process
are out of scope.

## Scope and layers

```text
             ┌─────────────────────────────────────────────┐
             │ Caller (Resolute app; Resonitex will use its │
             │ own actor/command layer)                     │
             └────────────────────┬────────────────────────┘
                                  │ calls ModManager / manifest / discover
                                  ▼
┌──────────────────────────── crates/resolute ────────────────────────────┐
│                                                                         │
│  manifest.rs        Manifest download, cache, expiry, JSON parsing       │
│        │                                                                │
│        ▼                                                                │
│  models/v2.rs       ResoluteMod / ModVersion / ModArtifact + path rules  │
│        │                                                                │
│        ▼                                                                │
│  manager/mod.rs ──► db.rs（native_db/redb）                             │
│        │                │                                               │
│        │                ├─ get/store/remove + installed merge            │
│        │                ▼                                               │
│        ├──► manager/download.rs   download → verify → .new/.old          │
│        ├──► manager/delete.rs     remove version / diff cleanup          │
│        ├──► manager/artifacts.rs  artifact errors, rename/delete helpers │
│        └──► discover.rs           Steam path + installed mod discovery   │
│                                                                         │
└─────────────────────────────────────────────────────────────────────────┘
                                  │
                                  ▼
             Resonite install directory + local database + app cache
```

`crates/resolute` has no UI dependency. Its external contract is:

- Inputs: manifest URL/cache config, `ResoluteMod`/version objects, `base_dest`
  (Resonite directory), HTTP client.
- Outputs: `LoadedMods { mods, removed }`, `ResoluteModMap`, filesystem changes,
  errors.
- Side effects: download/rename/delete files, read/write the redb database, write
  the manifest cache.

## Components

| Module | File | Responsibility |
| --- | --- | --- |
| Errors | `src/error.rs` | Unified errors for HTTP, I/O, path, semver, JSON, checksum, artifact, and DB failures |
| Manifest | `src/manifest.rs` | `Client`/`ClientBuilder`/`Config`; download, cache, stale fallback, parse raw manifest |
| Current models | `src/models/v2.rs` | Build `ResoluteModMap` from the manifest; model methods; artifact destinations; unrecognized models |
| Legacy/migration | `src/models/v1.rs` | v1 → v2 DB model migration (missing `active`/`changelog`/`overrideFilename`) |
| Database | `src/db.rs` | `ResoluteDatabase`; open/create/migrate; `get_mods`/`get_installed_mods`/`store_mod`/`remove_mod` |
| Manager | `src/manager/mod.rs` | `ModManager`: load, merge installed state, install/update/uninstall, discovery, path/HTTP config |
| Download | `src/manager/download.rs` | Streaming download, SHA-256, temporary files, `DownloadedArtifact`/`FinalizedArtifact` transaction |
| Delete | `src/manager/delete.rs` | Remove a version; remove artifacts only present in the old version |
| Artifact helpers | `src/manager/artifacts.rs` | Delete/rename with ignore-missing; `ArtifactError`/`ArtifactErrorVec` |
| Discovery | `src/discover.rs` | Steam lookup; SHA-256 discovery; filename fallback and unrecognized records |

## Data lifecycle

### 1. Obtain the manifest

```text
get_all_mods(config, bypass_cache)
  ├─ bypass_cache = true  ──► Client::download()   always GET, overwrite cache
  └─ bypass_cache = false ──► Client::retrieve()
                                ├─ cache missing/open failed → download()
                                ├─ cache stale (mtime + TTL < now)
                                │    ├─ download() succeeds → new JSON
                                │    └─ download() fails → warn, use stale cache
                                └─ fresh / fallback → read cache
                                  │
                                  ▼
                           parse(JSON) → ManifestData
                                  │  spawn_blocking
                                  ▼
                        models::load_manifest → ResoluteModMap
                                  │
                    with DB: mark_installed_mods(&mut mods)
                                  │
                                  ▼
                     LoadedMods { mods, removed }
```

The default cache TTL is 6 hours; the cache path is supplied by the caller
(Resolute's app uses `app_cache_dir/resonite-mod-manifest.json`; Resonitex can
use its own cache directory). `Config` can override the remote URL, cache path,
and expiry.

### 2. Models and installed state

`ResoluteMod` contains manifest metadata + a `versions` map +
`installed_version` + `active`. `installed_version` is the sole indicator of an
installed mod (not `active`).

`mark_installed_mods` runs whenever the manifest is loaded:

1. Read installed mods from the database (`installed_version.is_some()`).
2. For manifest mods with the same ID, copy the DB's `installed_version` back.
3. If the installed version is no longer in the manifest version table, pull its
   `ModVersion` from the DB record into the in-memory map (so it can be
   uninstalled later).
4. Match DB unrecognized records against the known mod's latest-version artifact
   filenames; if an unrecognized mod's artifacts are a subset, synthesize a
   `0.0.0-unknown` version, delete the old unrecognized DB rows, and upsert the
   known mod.
5. Return `removed` (replaced unrecognized mods).

### 3. Install / update / uninstall

```text
install(rmod, version_semver)
  ├─ parse semver, look up rmod.versions[version] (missing → UnknownVersion)
  ├─ downloader.download_version(version)
  │    ├─ download artifacts sequentially to <final>.new (SHA-256 verified)
  │    ├─ any failure → cancel downloaded .new files, return error
  │    ├─ finalize sequentially: existing final → .old; .new → final
  │    ├─ any finalize failure → undo finalized ones (delete new, restore .old)
  │    └─ all succeeded → delete .old
  └─ db.store_mod(rmod with installed_version = version)

update(rmod, new_semver)
  ├─ requires installed_version (else ModNotInstalled)
  ├─ look up old and new versions
  ├─ install(new)
  └─ deleter.delete_artifacts_diff(old.artifacts, new.artifacts)

uninstall(rmod)
  ├─ requires installed_version (else ModNotInstalled)
  ├─ deleter.delete_version(installed_version)
  └─ db.remove_mod_by_id(rmod.id)
```

### 4. Discovery

```text
discover_installed_mods(manifest_config)
  ├─ get_all_mods(config, false) refresh index (no cache bypass)
  ├─ discover::mods(base_dest, all_mods)
  │    ├─ mods_by_checksum: artifact dest_within + SHA-256 exact match
  │    └─ mods_by_filename: scan rml_mods/rml_libs,
  │         skip already discovered, match by filename or create unrecognized
  └─ db.store_mod each discovered mod (upsert)
```

Discovery never removes database records whose files have disappeared.
Unrecognized mod IDs are derived from the filename stem and can collide.

## Filesystem layout

`base_dest` is the Resonite install directory:

```text
<Resonite>/
├── Resonite.exe / Resonite.x86_64
├── rml_mods/            default mod directory
├── rml_libs/            extra directory scanned during discovery
├── Libraries/           default destination for Plugins; also holds RML
├── rml_config/          mod configuration (used by "open directory")
└── Logs/                game logs
```

Artifact final path:

```text
<base>/<installLocation or rml_mods>/<filename or URL last path segment>
```

Rules:

- A leading `/` in `installLocation` is stripped.
- The location's first component must be `rml_mods`, `rml_libs`, or `Libraries`
  (exact spelling; nested subdirectories are allowed). Empty, `.`-only,
  traversal, absolute/prefix, and other top-level roots are rejected with
  `Error::Path`.
- Paths are cleaned with `path-clean` and must still start with `base_dest`;
  otherwise `Error::Path`.
- Temporary file: `<final>.new`; old backup: `<final>.old`.
- Filename resolution uses explicit `filename` or the last URL path segment.
- When category is `Plugins` and the manifest omits `installLocation`, the
  default is `/Libraries`; other categories default to `rml_mods`.

## Storage

### Database choice

Resolute uses `native_db` 0.8 + `redb` 2.4 (not SQLite):

- One `ResoluteMod` model (native_model id=1, version=2).
- `id` primary key (String), `name` secondary key.
- The whole `ResoluteMod` (all versions, artifacts, dependencies, conflicts) is
  serialized.
- The v1 model is registered via `models_v1`/`migrate` features and migrated
  automatically.
- The DB file is created if missing on open.

Implication for Resonitex: mod data is machine-level and should not live in the
per-account chat SQLite database. A dedicated database or JSON/redb store works.
If aiming to read Resolute's database directly, note the redb + native_db
version coupling (not recommended as a stable interface).

### Manifest cache

- A single cache file, not keyed by custom manifest URL.
- When stale, a failed download falls back to the old cache (non-bypass mode).
- A successful download that fails to write the cache fails the whole download.
- Writes truncate the cache and copy; not atomic.

### Download transaction states

| State | On disk |
| --- | --- |
| Downloading | `<final>.new` |
| Existing file backed up | `<final>.old` |
| Install succeeded | `<final>` is new; `.old` deleted; `.new` absent |
| Download failed | `.new` files cancelled/deleted; original untouched |
| Finalize failed | Finalized items undone; the currently failing item may leave `.old` behind (see analysis) |

## Concurrency and execution model

Resolute's app layer wraps one `Mutex<ModManager>`, so all mod-management
operations are serial. The library itself has no internal lock or async queue:

- The caller decides when to lock.
- `download_version` downloads and finalizes sequentially within one version.
- `discover_installed_mods` reloads the manifest and scans directories
  synchronously.
- Database, discovery, and hashing work often runs through `block_in_place` /
  `spawn_blocking` in the caller.

Implications for Resonitex:

- Use a mod actor to serialize file/DB mutations so concurrent installs cannot
  overwrite each other.
- Keep manifest loading and read-only queries separate from the chat network
  actor so mod downloads never block chat.
- Add progress events and cancellation (Resolute does not do this well).
- Only one owner writes the DB; the CPUI thread receives projections/events.

## Application-layer features excluded here

Application shell, frontend, updater, log console, themes, notifications, and
packaging/release tooling are not mod-management core and are omitted. Only
**RML/Harmony installation** and the **Steam launch option** are relevant; see
[workflows.md](workflows.md#8-rml-harmony-and-launch-option).
