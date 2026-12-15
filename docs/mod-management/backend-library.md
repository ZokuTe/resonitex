# Backend library: `crates/resolute`

## Package and features

`crates/resolute/Cargo.toml`:

- Package `resolute`, version `0.7.0`, edition 2021, LGPL-3.0-or-later.
- Main dependencies: `tokio` (full), `reqwest` (stream), `serde`, `serde_json`,
  `semver`, `once_cell`, `url`, `thiserror`, `log`, `futures-util`,
  `path-clean`, `sha2`, `steamlocate`.
- Optional dependencies: `native_db` (default-features=false), `native_model`,
  `redb`.

Features:

| Feature | Default | Effect |
| --- | --- | --- |
| `db` | yes | Enables the `db` module, `native_db`/`native_model`/`redb`, and model macros |
| `migrate` | yes | Enables `models_v1` and migrates old models when opening the DB; also enables `native_db/upgrade_0_5_x` |
| `models_v1` | no (enabled by `migrate`) | Registers the v1 `ResoluteMod` model in `MODELS` |

With `db` disabled, `ModManager` has no lifetime parameter, `get_all_mods`
returns `removed: None`, and install/uninstall only touch files, not the DB.

## `lib.rs`: exports and lints

Exported modules:

```rust
#[cfg(feature = "db")] pub mod db;
pub mod discover;
mod error;
pub mod manager;
pub mod manifest;
pub mod models;

pub use error::Error;
pub use error::Result;
```

Crate-level `deny`: `macro_use_extern_crate`, `meta_variable_misuse`,
`unit_bindings`.

Crate-level `warn`: many strict lints, including `missing_debug_implementations`,
`unused_crate_dependencies`, `variant_size_differences`, `clippy::pedantic`,
`clippy::absolute_paths`, `clippy::arithmetic_side_effects`,
`clippy::unwrap_used`, `clippy::panic_in_result_fn`,
`clippy::print_stdout/stderr`, `clippy::tests_outside_test_module`,
`clippy::undocumented_unsafe_blocks`, `clippy::exhaustive_enums/structs`, etc.
`missing_docs` and some doc lints are commented out or allowed.

## `error.rs`: unified errors

`Error` is a `#[non_exhaustive]` `thiserror` enum:

| Variant | Meaning |
| --- | --- |
| `Request(reqwest::Error)` | HTTP connection/request failure |
| `Http(StatusCode)` | Non-2xx response |
| `Io(io::Error)` | File/directory I/O |
| `Task(JoinError)` | Tokio task failure |
| `Path(String)` | Path construction/escape/filename inference failure |
| `Url(String)` | URL parse failure |
| `Semver(semver::Error)` | Invalid semver |
| `Json(serde_json::Error)` | Manifest parse failure |
| `Checksum { checksum, expected, file }` | Downloaded file checksum mismatch |
| `UnknownVersion(String, Version)` | Requested semver is not in the mod's version table |
| `ModNotInstalled(Box<ResoluteMod>)` | Update/uninstall on a mod without installed version |
| `Artifact(ArtifactError)` | Single artifact operation failure |
| `Artifacts(ArtifactErrorVec)` | Multiple delete failures |
| `NoOldArtifact` | `delete_old` called with no old file |
| `Discovery(steamlocate::Error)` | Steam/game discovery failure |
| `Database(db_type::Error)` | DB error (with `db` feature) |
| `ItemNotFound(String)` | DB lookup by ID failed |

`Result<T> = core::result::Result<T, Error>`.

## `db.rs`: database wrapper

### Backend

- `native_db::Database<'a>` backed by `redb`.
- `MODELS` is a `Lazy<Models>`:
  - always defines current `models::ResoluteMod`;
  - also defines `models::v1::ResoluteMod` when `models_v1` is enabled;
  - definition failures `expect`.
- Current model macros: `native_model(id = 1, version = 2)`; with `models_v1`,
  `from = super::v1::ResoluteMod`; `native_db` derive.
- `id: String` is the primary key; `name: String` is the secondary key.

### `ResoluteDatabase<'a>`

| Method | Behaviour |
| --- | --- |
| `open(db_path)` | First `Builder::new().open(&MODELS, path)`. If the error is `Io(NotFound)` or a redb storage `Io(NotFound)`, calls `create`. With `migrate`, runs `rw.migrate::<ResoluteMod>()` in a write transaction then commits. |
| `get_mods()` | Read transaction; `scan().primary().all()` collects every `ResoluteMod` |
| `get_installed_mods()` | All mods filtered by `installed_version.is_some()` |
| `get_mod(id)` | Primary-key `read.get().primary(id.as_ref())` → `Option<ResoluteMod>` |
| `store_mod(rmod)` | `rw.upsert(rmod)` + commit; same key overwrites (commit `ac79045`) |
| `remove_mod(rmod)` | `rw.remove(rmod)` + commit |
| `remove_mod_by_id(id)` | Look up primary key; if absent `Error::ItemNotFound`; then remove |

Logging: `info!`/`warn!` for open/create/migrate/store/remove. All DB calls are
synchronous; async callers run them in `spawn_blocking` or `block_in_place`.

## `manifest.rs`: manifest client

### Constants and config

- Default URL:
  `https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json`
- `Config` (`#[non_exhaustive]`):
  - `remote_url: Url` — default above
  - `cache_file_path: Option<PathBuf>` — default `None`
  - `cache_stale_after: Option<Duration>` — default `6 * 60 * 60` seconds (6 hours)
- `Config::set_remote_url<U>(&mut self, url)` maps conversion failure to
  `Error::Url("manifest remote url")`.

### `Client`

Fields: `config: Config`, `http_client: reqwest::Client`.

| Method | Behaviour |
| --- | --- |
| `new(config, http_client)` | Direct construction |
| `builder()` | Returns `ClientBuilder::default()` |
| `download()` | `GET remote_url`; non-2xx → `Error::Http(status)`; body as `String`; if `cache_file_path` is set, opens it with `tokio::fs::OpenOptions` (write/create/truncate) and `io::copy`s the JSON; returns the JSON |
| `retrieve()` | No cache path → `download()`. With cache: try opening. If `cache_stale_after = Some(d)` and `modified + d < now`, try `download()`; if that succeeds return new JSON, otherwise `warn!` and read the old cache. Reading errors `warn!` and fall back to `download()` |
| `parse(json)` | `serde_json::from_str::<ManifestData>` |

Details:

- No ETag, If-Modified-Since, or conditional requests.
- Expiry uses cache mtime and `SystemTime::checked_add`; overflow
  `expect("unable to calculate cache staleness threshold")`.
- Cache writes truncate the file in place, not atomic.
- Download failure on a stale cache only warns and falls back.

### `ClientBuilder`

| Method | Behaviour |
| --- | --- |
| `new()` | Default config |
| `url(url)` | Sets URL; invalid URL panics with `expect("unable to parse given url")` |
| `cache(path)` | Sets cache path |
| `no_cache()` | Clears cache path |
| `stale_after(duration)` | Sets expiry |
| `never_stale()` | Sets expiry to `None` |
| `http_client(client)` | Sets HTTP client |
| `build()` | Builds `Client` |

### Raw JSON model

```text
ManifestData
  schemaVersion: String
  objects: HashMap<group_id, ManifestObject>
    ManifestObject
      author: HashMap<author_name, ManifestAuthor>
        ManifestAuthor { url?, icon?, support? }
      entries: HashMap<mod_id, ManifestEntry>
        ManifestEntry
          name, description, category
          sourceLocation?, website?, tags?, flags?, platforms?
          additionalAuthors?: HashMap<name, ManifestAuthor>
          versions: HashMap<Version, ManifestEntryVersion>
            artifacts: Vec<ManifestEntryArtifact>
            dependencies?: HashMap<mod_id, { version: VersionReq }>
            conflicts?: ...
            releaseUrl?
            changelog?
```

`ManifestEntryArtifact` fields: `url`, `sha256`, `filename?`,
`installLocation?`.

serde renames:

- `schemaVersion` → `schema_version`
- `sourceLocation` → `source_location`
- `additionalAuthors` → `additional_authors`
- `releaseUrl` → `release_url`
- `installLocation` → `install_location`

All structures are `Serialize + Deserialize + Debug + Clone`; many are
`#[non_exhaustive]`. Version map keys deserialize directly as `semver::Version`,
so manifest version strings must be valid semver.

## `models/v2.rs`: current runtime model

### Constants

| Constant | Value |
| --- | --- |
| `UNRECOGNIZED_GROUP` | `dev.gawdl3y.resolute.unrecognized` |
| `UNRECOGNIZED_SEMVER` | `0.0.0-unknown` (`Lazy<Version>`) |
| `UNRECOGNIZED_ARTIFACT_BASE_URL` | `resolute://unrecognized/artifact` |
| `ResoluteModMap` | `HashMap<String, ResoluteMod>` |
| `ModDependencyMap` | `HashMap<String, VersionReq>` |

### `load_manifest(data: ManifestData) -> ResoluteModMap`

For each object group:

1. `build_mod_authors(object.authors)` converts group author map to
   `Vec<ModAuthor>` (order determined by HashMap iteration).
2. For each entry:
   - clone group authors and append converted `additionalAuthors`;
   - build `versions` map from `entry.versions`;
   - build `ResoluteMod` with `id` from the map key, `installed_version: None`,
     `active: false`.
3. Collect by `id` into `ResoluteModMap`.

Version conversion:

- `dependencies` / `conflicts`: `Option<Map<id, {version}>>` →
  `HashMap<String, VersionReq>`; absent → empty map.
- `artifacts`: `ManifestEntryArtifact` → `ModArtifact::from_manifest_and_category`.
- `release_url`, `changelog` copied as-is.

`ModArtifact::from_manifest_and_category`:

- `filename` from manifest (optional);
- `install_location` from manifest, or `Some("/Libraries")` when category is
  `"Plugins"`; otherwise `None`;
- `override_filename: None`.

### `ResoluteMod` fields

| Field | Type / serde | Notes |
| --- | --- | --- |
| `id` | `String`, DB primary key | Manifest key, e.g. `com.resonitemodloader.ResoniteModLoader` |
| `name` | `String`, DB secondary key | Display name |
| `description` | `String` | Description |
| `category` | `String` | Category; `Plugins` maps to `Libraries` |
| `authors` | `Vec<ModAuthor>` | Group authors + additional authors |
| `source_location` | `Option<Url>`, serde `sourceLocation` | Source URL |
| `website` | `Option<Url>` | Homepage |
| `tags` | `Option<Vec<String>>` | Tags |
| `flags` | `Option<Vec<String>>` | Flags such as `deprecated` / `plugin` / `final` |
| `platforms` | `Option<Vec<String>>` | Platform list |
| `versions` | `HashMap<Version, ModVersion>` | All versions |
| `installed_version` | `Option<Version>`, serde `installedVersion` | Installed version |
| `active` | `bool` | Enable flag; not used by current filtering/logic |

Methods:

- `latest_version()`: `versions.values().max_by(semver)`.
- `has_update()`: uninstalled → `None`; otherwise
  `Some(latest.semver > installed)`; no versions → `None`.
- `is_unrecognized()`: `id.starts_with(UNRECOGNIZED_GROUP)`.
- `new_unrecognized(filename, install_location, sha256)`:
  - name from filename stem (or full filename if none);
  - `id = "{UNRECOGNIZED_GROUP}.{stem.replace(' ', "-")}"`;
  - description `Unrecognized mod discovered in {install_location}`;
  - category `"Unrecognized"`;
  - authors `[ModAuthor::unknown()]`;
  - tags `["unrecognized"]`;
  - creates `ModVersion::new_unrecognized` and sets it installed;
  - `active: true`.
- `Display`: `"{name} ({id})"`.

### `ModAuthor`

Fields: `name: String`, `url: Option<Url>`, `icon: Option<Url>`,
`support: Option<Url>`. `unknown()` returns name `"Unknown"`, all else `None`.

### `ModVersion`

Fields: `semver: Version`, `artifacts: Vec<ModArtifact>`,
`dependencies: ModDependencyMap`, `conflicts: ModDependencyMap`,
`release_url: Option<Url>` (serde `releaseUrl`), `changelog: Option<String>`.

Methods:

- `is_unrecognized()`: semver equals `0.0.0-unknown`.
- `new_unrecognized(filename, install_location, sha256)`: one unrecognized
  artifact; empty dependencies/conflicts, no release URL/changelog.
- `new_unrecognized_with_artifacts(Vec<ModArtifact>)`: merged unrecognized
  version.
- `Display`: semver.

### `ModArtifact`

Fields:

| Field | serde | Notes |
| --- | --- | --- |
| `url: Url` | — | Download URL; unrecognized artifacts use `resolute://...` |
| `sha256: String` | — | Expected SHA-256; compared lowercase |
| `filename: Option<String>` | — | Final filename; inferred from URL when `None` |
| `install_location: Option<String>` | `installLocation` | Final directory; default `rml_mods` |
| `override_filename: Option<String>` | `overrideFilename` | Written only by `.disabled` discovery; never read later |

Methods:

- `infer_filename()`: last URL path segment as `OsString`.
- `infer_install_location(category)`: `Plugins` → `PathBuf::from("Libraries")`
  (no leading slash); other/`None` → `PathBuf::from("rml_mods")`.
  (Currently unused by the manager; manifest conversion is described above.)
- `usable_filename()`: `filename` first, else `infer_filename()`; panics via
  `expect` if neither exists.
- `is_unrecognized()`: URL string starts with
  `resolute://unrecognized/artifact`.
- `dest_within(base_path)`:
  1. Start from `install_location` (leading `/` stripped) or `rml_mods`; join
     onto `base_path`.
  2. Push filename: `filename` first, else `infer_filename()`; failure →
     `Error::Path`.
  3. `dest.clean()` (`path-clean`), check `final_dest.starts_with(base_path)`;
     escape → `Error::Path("artifact's final destination is not a subdirectory ...")`.
- `new_unrecognized(filename, install_location, sha256)`:
  - push `install_location` and `filename` into URL path;
  - prefix `install_location` with `/` if missing;
  - if filename ends with `.disabled`, strip it for `filename` and store the
    original in `override_filename`;
  - URL is `resolute://unrecognized/artifact/<install_location>/<filename>`.
- `tmp_dest(dest)`: append `.new` to filename.
- `old_dest(dest)`: append `.old` to filename.
- `Display`: `filename`, else last URL path segment, else URL string.
- `From<ManifestEntryArtifact>`: direct copy, `override_filename: None`.

### Unrecognized path caveat

For `Foo.dll.disabled`, `new_unrecognized` produces:

```text
filename          = "Foo.dll"
override_filename = "Foo.dll.disabled"
url               = resolute://unrecognized/artifact/rml_mods/Foo.dll.disabled
```

But `dest_within` only reads `filename`, so deletion/verification targets
`Foo.dll` rather than the real `.disabled` file. `override_filename` has no
readers anywhere; see [analysis.md](analysis.md).

## `models/v1.rs` and migration

Legacy models kept for DB upgrades:

- `v1::ResoluteMod`: same fields as v2 but **no `active`**; DB macro is
  `native_model(id = 1, version = 1)`; `name` is also a secondary key.
- `v1::ModVersion`: no `changelog`.
- `v1::ModArtifact`: no `override_filename`.
- `From` conversions:
  - v1 → v2: `active = installed_version.is_some()`; `changelog = None`;
    `override_filename = None`.
  - v2 → v1: drops `active`, `changelog`, `override_filename`.
- `models/mod.rs`: `v1` compiles only under
  `all(feature = "db", feature = "models_v1")`; default export is `v2::*`.

## `discover.rs`: directory and installed-mod discovery

### `discover::resonite(Option<SteamDir>) -> Result<Option<PathBuf>>`

1. If no `SteamDir` given, call `SteamDir::locate()`.
2. `steam.find_app(2_519_830)` (Resonite's Steam AppID).
3. On `(resonite, library)`, use `library.resolve_app_dir(&resonite)`.
4. Not found → `Ok(None)`.

All `steamlocate` errors map to `Error::Discovery`.

### `discover::mods(base_path, mods: &ResoluteModMap)`

Run `mods_by_checksum(base, mods)`, then call
`mods_by_filename(base, mods, Some(&discovered))` and merge results.

Only scans direct files; no recursion; does not delete DB records for missing
installed files.

### `mods_by_checksum(base_path, mods)`

Algorithm (mod → version → artifact):

1. For each artifact, compute `dest_within(base)`; path error → skip the version.
2. `HashMap<PathBuf, Option<String>>` caches per-scan checksums:
   - `Some(Some(hash))` mismatch → skip version;
   - `Some(None)` (previously opened/failed) → skip version;
   - `None` → `File::open`; failure caches `None` and skips version.
3. Stream-hash with `io::copy(file, Sha256)`; write hex hash to cache; mismatch
   → skip version.
4. If all artifacts match (including a version with zero artifacts), treat that
   mod version as installed: clone the mod, set `installed_version`, insert into
   discovered, stop checking versions for this mod.

Properties:

- Versions are checked in `HashMap` iteration order, **not guaranteed newest
  first**; if files for multiple versions exist, any matching one can win.
- Expected hashes are lowercased before comparison.
- If filename inference fails, `dest_within` errors and the whole version is
  skipped.
- The checksum cache only lives for one call.

### `mods_by_filename(base_path, mods, already_discovered)`

Scan `base_path/rml_mods` and `base_path/rml_libs` in that order; for each direct
file:

1. If in `already_discovered`, skip:
   - take each discovered mod's `installed_version`;
   - inspect its installed version artifacts;
   - if any artifact's `usable_filename()` equals the current filename, it is
     already handled.
2. Find the **first** mod in `mods` (all manifest mods) that has an artifact with
   this filename in any version:
   - `artifact.filename` first, else `infer_filename()`;
   - compare with `artifact_file.file_name()` as `OsString`.
3. Open and stream-hash the file with SHA-256 (not used for matching, only
   stored in the unrecognized artifact).
4. Convert filename to `&str`; failure logs an error and skips.
5. If a known mod matched:
   - create `ModVersion::new_unrecognized(filename, dirname, sha256)`
     (semver `0.0.0-unknown`);
   - insert into the known mod's versions (overwrites same key) and set
     `installed_version`;
   - insert into discovered.
6. Otherwise create `ResoluteMod::new_unrecognized(filename, dirname, sha256)`
   and insert into discovered.

The literal strings `"rml_mods"` / `"rml_libs"` are passed as install location
to the unrecognized constructor; it adds a leading `/`, so the URL is
`resolute://unrecognized/artifact/rml_mods/<file>`.

## `manager/mod.rs`: ModManager

### Structure

```rust
pub struct ModManager<'a> {
    pub db: ResoluteDatabase<'a>, // db feature only
    pub downloader: Downloader,
    pub deleter: Deleter,
    base_dest: PathBuf,
    http_client: reqwest::Client,
}
```

Macro `impl_ModManager_with_without_db!` generates impl blocks with/without the
`db` feature.

`new(db, base_dest, http_client)`:

- builds `DownloaderBuilder::new().base(base_dest).http_client(http_client.clone()).build()`;
- `Deleter::new(base_dest)`;
- stores `base_dest` and `http_client`.

### Queries

| Method | Behaviour |
| --- | --- |
| `get_installed_mods()` | `block_in_place` reads DB installed mods into `ResoluteModMap`; returns `LoadedMods { mods, removed: None }` |
| `get_all_mods(manifest_config, bypass_cache)` | Builds manifest Client; `bypass_cache ? download : retrieve`; `spawn_blocking` parses JSON + `load_manifest`; with db runs `mark_installed_mods`; returns `LoadedMods { mods, removed }` |

### `mark_installed_mods(&self, mods: &mut ResoluteModMap)`

Merges DB installed state into the fresh manifest and repairs unrecognized
records:

1. Load `installed_mods = get_installed_mods()`.
2. Collect all DB mods where `is_unrecognized()` into `unrecognized_mods`.
3. For each `(id, rmod)` in the manifest:
   - If DB has an installed mod with the same ID:
     - copy `installed_version`;
     - if that version is missing from the manifest's versions, take the
       matching `ModVersion` from the DB record and insert it; not found →
       `Error::UnknownVersion`.
   - If there are unrecognized mods:
     - get this manifest mod's `latest_version()` (skip if none);
     - build `expected_artifact_names` from all latest-version artifacts'
       `usable_filename()`;
     - for each unrecognized mod, take its latest version's artifact filenames;
     - select it if its artifact filename set is a **subset** of expected
       (`artifact_names.difference(&expected_artifact_names).is_empty()`);
     - flatten all selected unrecognized mods' latest artifacts into one
       `ModVersion::new_unrecognized_with_artifacts` (`0.0.0-unknown`);
     - insert into the manifest mod's versions and set `installed_version`;
     - in `block_in_place`: for each selected unrecognized mod,
       `remove_mod_by_id`, record into `removed_mods`; then `store_mod` the known
       mod (`upsert`).
4. Return `Some(removed_mods)` if non-empty, else `None`.

This is a manifest/DB repair pass; it may delete unknown rows and upsert known
records. `removed` is intended for UI cleanup.

### Install, update, uninstall

```rust
install_mod(rmod, version: impl AsRef<str>, progress) -> Result<()>
update_mod(rmod, version, progress) -> Result<()>
uninstall_mod(rmod) -> Result<()>
```

- `install_mod`:
  - `Version::parse(version)`;
  - find version in `rmod.versions`; missing → `UnknownVersion`;
  - `downloader.download_version(version, progress)`;
  - with `db`, clone rmod, set
    `installed_version = Some(version.semver)`, `block_in_place(store_mod)`.
- `update_mod`:
  - requires `rmod.installed_version`, else `ModNotInstalled(Box(rmod))`;
  - find old version in `versions`, missing → `UnknownVersion`;
  - parse/find new version;
  - `install_mod(rmod, new.semver, progress)` (downloads new files and writes
    DB);
  - `deleter.delete_artifacts_diff(old.artifacts, new.artifacts)` removes paths
    only present in old.
- `uninstall_mod`:
  - requires installed version and its `ModVersion`, else error;
  - `deleter.delete_version(version)`;
  - with `db`, `remove_mod_by_id(&rmod.id)`.

During update, the DB's `installed_version` is updated via the clone inside
`install_mod`; the passed `rmod` is not modified by Rust (caller updates its
own copy).

### Discovery

```rust
discover_installed_mods(manifest_config) -> Result<ResoluteModMap>
```

1. `get_all_mods(manifest_config, false)`.
2. `block_in_place(discover::mods(base_dest, all_mods))`.
3. With `db`, `store_mod` each discovered mod (upsert).
4. Return the discovered map.

Discovery does not clear installed DB records that were not discovered, and does
not mark them removed.

### Runtime config changes

- `set_base_dest(path)`: updates `self.base_dest`, `downloader.base_dest`, and
  `deleter.base_dest`.
- `set_http_client(client)`: updates `downloader.http_client` and
  `self.http_client`.

### `LoadedMods`

```rust
pub struct LoadedMods {
    pub mods: ResoluteModMap,
    pub removed: Option<ResoluteModMap>,
}
```

Serialize/Deserialize, returned directly to callers.

## `manager/download.rs`: download and transactional replace

### `Downloader`

Fields: `base_dest: PathBuf`, `http_client: reqwest::Client`;
`#[non_exhaustive]`. `DownloaderBuilder` provides `base`, `http_client`, `build`.

`download_version(version, progress)` transaction:

1. Sequentially call `download_artifact` for each artifact:
   - success → `DownloadedArtifact`;
   - first error stops the loop and records `install_error`.
2. Download-phase failure:
   - `cancel()` each downloaded artifact (deletes `.new`);
   - return the original error.
3. After all downloads succeed, sequentially `finalize()`:
   - success → `FinalizedArtifact`;
   - first finalize error stops.
4. Finalize-phase failure:
   - `undo()` each already finalized artifact;
   - return the error.
5. All finalized: call `delete_old()` on finalized artifacts with `has_old`; a
   failure only logs `error!`, does not fail the install.
6. Return `Ok(())`.

### `download_artifact(artifact, progress)`

1. `final_dest = artifact.dest_within(base_dest)`; failure mapped to
   `ArtifactAction::Download` `ArtifactError`.
2. `tmp_dest = ModArtifact::tmp_dest(final_dest)` (`<final>.new`).
3. `create_dir_all(tmp_dest.parent())`; `AlreadyExists` considered success,
   other I/O errors map to a path-ful `ArtifactError`.
4. `download(url, tmp_dest, sha256, progress)`.
5. Return `DownloadedArtifact { artifact, final_dest, tmp_dest }`.

### `download(url, dest, checksum, progress)`

1. `http_client.get(url.clone()).send()`.
2. Non-2xx → `Error::Http(status)`.
3. `total_bytes = response.content_length().unwrap_or(0)`.
4. `BufWriter::new(fs::File::create(dest))` + `response.bytes_stream()` +
   `Sha256`.
5. Per chunk:
   - `file.write_all(&chunk)`;
   - `hasher.update(&chunk)`;
   - `progress(chunk.len() as u64, total_bytes)`.
6. `flush()`.
7. Compare `format!("{:x}", digest)` with `checksum.to_lowercase()`:
   - mismatch: delete destination and return `Error::Checksum`.
8. Success.

**Progress callback semantics**: the first argument is the **current chunk
size**, not cumulative downloaded bytes; the second is `Content-Length` (or 0 if
missing). A caller treating it as cumulative progress will be wrong. Resolute's
app passes a no-op closure today.

### `DownloadedArtifact` and `FinalizedArtifact`

`DownloadedArtifact`:

- `finalize()`:
  - `old_dest = final_dest + .old`;
  - `rename(final_dest → old_dest, ignore_nonexistent=true)` → whether an old
    file existed;
  - `rename(tmp_dest → final_dest, ignore_nonexistent=false)`;
  - returns `FinalizedArtifact { old_dest: Option }`.
- `cancel()`: delete `.new` (ignore missing).

`FinalizedArtifact`:

- `undo()`: delete final file (ignore missing); if `old_dest` exists, rename
  `.old` back to final.
- `delete_old()`: no old file → `Error::NoOldArtifact`; else delete `.old`.
- `has_old()`: whether an old file was backed up.

Both implement `Display` via artifact.

## `manager/delete.rs`: deletion

`Deleter { pub base_dest: PathBuf }`.

- `delete_version(version)`:
  - iterate artifacts and call `delete_artifact`;
  - collect failures into `ArtifactErrorVec`;
  - empty → `Ok`, otherwise `Err(ArtifactErrorVec)`.
- `delete_artifact(artifact)`:
  - `dest_within(base_dest)` mapped to a Delete `ArtifactError`;
  - `artifacts::delete(path, ignore_nonexistent=true)`;
  - return the target path; missing files are not an error.
- `delete_artifacts_diff(old, new)`:
  - turn each set of artifacts into `HashSet<PathBuf>`;
  - compute `old_paths - new_paths`;
  - delete each with `ignore_nonexistent=true`, collecting failures;
  - logs `Deleted left-over artifact file ...` regardless of failure;
  - if any failures, return `Error::Artifacts(ArtifactErrorVec)`.

## `manager/artifacts.rs`: artifact error helpers

- `delete(path, ignore_nonexistent) -> Result<bool, ArtifactError>`:
  `remove_file`; `true` on success; `false` for ignored NotFound; other errors
  wrap as `ArtifactError { action: Delete, path: Some, source: Box<Error> }`.
- `rename(from, to, ignore_nonexistent)`: same semantics, action Rename, error
  path records `from`.
- `ArtifactError { action: ArtifactAction, path: Option<PathBuf>, source: Box<Error> }`:
  `new`, `new_pathless`; `Error::source` delegates; Display includes
  action/path/source.
- `ArtifactAction`: `Download` / `Delete` / `Rename`; Display is lowercase.
- `ArtifactErrorVec(pub Vec<ArtifactError>)`: `new`, `push`, `is_empty`, `len`;
  Display joins with commas in brackets; implements `Error`.
- `MappableToArtifactError<T>` trait for `Result<T, E: Into<Error>>`:
  `map_artifact_err(action, path)` and `map_pathless_artifact_err(action)`.

## Library usage sketch

```rust
// After app initialization
let db = ResoluteDatabase::open(".../mods.db")?;
let client = reqwest::Client::builder().use_rustls_tls().build()?;
let manager = ModManager::new(db, resonite_dir, client);

// Load manifest and mark installed mods
let mut config = manifest::Config::default();
config.cache_file_path = Some(cache_path);
let loaded = manager.get_all_mods(config, false).await?;
let mods = loaded.mods;

// Install
let m = &mods["com.example.mod"];
manager.install_mod(m, "1.2.3", |_chunk, _total| {}).await?;

// Update
manager.update_mod(m, "1.2.4", |_, _| {}).await?;

// Uninstall
manager.uninstall_mod(m).await?;

// Discover
let config = manifest::Config::default(); // set cache path again
let discovered = manager.discover_installed_mods(config).await?;
```
