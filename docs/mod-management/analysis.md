# Implementation findings and Resonitex implications

Static source review only; none of these findings were reproduced by running
Resolute. Paths are relative to the studied Resolute snapshot.

## 1. Data model and discovery

### 1.1 `.disabled` files are only partially recognised

- `models/v2.rs::ModArtifact::new_unrecognized` splits `*.disabled`:
  - `filename` = name without `.disabled`;
  - `override_filename` = original name including `.disabled`.
- `dest_within`, `usable_filename`, `Display`, download, and delete only read
  `filename`. `override_filename` has no readers anywhere (only definition,
  conversion, assignment).
- Result: discovering `Foo.dll.disabled` produces an artifact pointing at
  `rml_mods/Foo.dll`. Uninstall/cleanup touches the wrong path and leaves the
  actual `.disabled` file behind. Enable/disable support is clearly unfinished.

### 1.2 `active` does not affect behaviour

- `ResoluteMod.active` exists in v2. Manifest loading sets `false`; unrecognized
  constructors set `true`; v1→v2 conversion sets
  `installed_version.is_some()`.
- `install_mod` clones the caller's rmod and only changes
  `installed_version`; it does not set `active = true`.
- Filtering, update, and uninstall use `installed_version`/`is_unrecognized`,
  not `active`. Treat it as a reserved field for future enable/disable support.

### 1.3 `changelog` and `releaseUrl`

- Rust parses and stores `changelog`, but no code in the library consumes it.
- `release_url` is only preserved as a field; no library behaviour depends on
  either field.

### 1.4 Unrecognized mod ID collisions

- Unrecognized ID is based on filename stem:
  `dev.gawdl3y.resolute.unrecognized.<stem with spaces replaced by ->`.
- Two files with the same stem in different directories/extensions (for example
  `Foo.dll` and `Foo.pdb`, or `rml_mods/Foo.dll` vs `rml_libs/Foo.dll`) generate
  the same ID; the `ResoluteModMap` overwrites the earlier discovery result.
- DB discovery upserts by that ID and can overwrite another record too.

### 1.5 HashMap order is unstable during checksum discovery

`mods_by_checksum` iterates `rmod.versions` (HashMap) and stops at the first
matching version. If multiple versions' files exist on disk, which version is
reported depends on randomized HashMap order, not newest-first.

### 1.6 Empty-artifact versions count as installed

If `version.artifacts` is empty, `mods_by_checksum` skips the inner loop with no
failure and treats the version as installed. A malformed/hand-written manifest
could trigger this.

### 1.7 Filename discovery does not verify content

`mods_by_filename`:

- matches the filename (explicit `filename` or URL tail) against any artifact in
  any version of any manifest mod;
- computes SHA-256 and stores it in the unknown artifact, but **never compares it
  with the known artifact's sha256**;
- uses `mods.values().find(...)`, so shared filenames resolve by HashMap order;
- marks the known mod as `0.0.0-unknown` installed even if the file content was
  replaced/corrupted.

### 1.8 Discovery never removes vanished DB records

- `discover_installed_mods` only upserts discovered results. DB records whose
  files no longer exist remain installed.
- Uninstall of such a record ignores missing files (`ignore_nonexistent = true`)
  and then removes the DB row.

### 1.9 Limits of `mark_installed_mods`

- Unrecognized matching only uses the manifest mod's `latest_version()`
  artifacts. If the latest version removed an old artifact name, old
  unrecognized records may not merge.
- The subset check merges any unrecognized mod whose latest artifact names are all
  in the known latest filename set; the new version contains only the
  unrecognized artifacts, not the known mod's other artifacts.
- Matching is by filename, not sha256 or directory, so same-named different files
  can be merged incorrectly.

## 2. Download and file transactions

### 2.1 Progress callback is not cumulative

`Downloader::download` calls per chunk:

```rust
progress(chunk.len() as u64, total_bytes)
```

The first argument is current chunk size, not total downloaded bytes; the second
is `Content-Length` or 0. Callers using `downloaded/total` will show wrong
progress. Resolute's app passes a no-op closure, so no UI progress exists.

### 2.2 Finalize failure can leave an orphan `.old`

`DownloadedArtifact::finalize` first renames final → `.old`, then `.new` → final.
If the second rename fails, it returns an error before creating
`FinalizedArtifact`. The caller's rollback loop only knows about previously
finalized artifacts, so this artifact can leave:

- final path missing;
- `Foo.dll.old` holding the old file;
- `Foo.dll.new` still present;
- only earlier finalized artifacts undone.

### 2.3 Old-file deletion failure does not fail the install

`download_version` logs errors from `delete_old` but still succeeds. Leftover
`*.old` files are possible while the new version is active.

### 2.4 No resume, cancellation, or download concurrency limit

- Artifacts download sequentially; finalize only after all downloads.
- No cancellation token; closing/killing the app can leave `.new` files.
- No download queue/concurrency cap; installations serialize under the caller's
  global manager lock.
- HTTP behavior beyond connect timeout is mostly reqwest defaults; no explicit
  retry policy.

### 2.5 Manifest cache writes are non-atomic

`manifest::Client::download` opens the cache with truncate and copies the body.
A crash mid-write leaves invalid JSON; the next `retrieve` reads it and fails to
parse. No temp file + rename, no cache validation.

### 2.6 Cache write failure drops an otherwise successful download

After reading the body, cache write errors propagate. If disk is full or
unwritable, `download()` fails even though JSON was obtained. This also means a
stale-cache fallback cannot use the new body when cache writing fails.

## 3. Concurrency, storage, and execution

### 3.1 Global mutex serializes everything

Resolute's app wraps a single `Mutex<ModManager>`:

- one install blocks manifest refresh, other installs/updates/uninstalls,
  discovery, and path/timeout changes;
- batch updates submitted concurrently from the UI still run sequentially;
- a single slow download delays every mod-management operation.

Resonitex should serialize only file/database mutations (e.g. a dedicated mod
actor) and leave chat/network work separate.

### 3.2 Initialization/timing concerns

Resolute starts path auto-discovery concurrently with DB/manager initialization.
If discovery saves `resonitePath` after the manager has read the empty setting but
before the manager is managed/finished, the manager's `base_dest` can remain
empty until a later write command or path change. Resonitex should initialize
its mod subsystem after `GameInfo`/path detection or explicitly refresh
`base_dest` when the path setting changes.

### 3.3 Synchronous work on the async runtime

- `get_installed_mods`, `mark_installed_mods`, and `discover_installed_mods` use
  `tokio::task::block_in_place` for DB/file work.
- Database is synchronous redb/native_db; no dedicated DB thread/actor.
- Combined with a global mutex, heavy operations reduce runtime worker
  availability. Resonitex should run blocking filesystem/hash/DB work on blocking
  threads or a dedicated worker.

### 3.4 State transitions outside the library

The following are caller responsibilities; Resonitex should make them explicit:

- update `base_dest` from settings before write operations;
- update `installed_version` in caller state only after the operation succeeds;
- reconcile state if update cleanup fails after the new version/DB write;
- persist a machine-level DB, not per-account chat DB;
- expose errors/partial-success states rather than assuming atomicity across
  download, cleanup, and DB write.

## 4. Security and trust

- Manifest and artifacts use HTTPS through reqwest/rustls, but artifacts are
  verified only by SHA-256; there is no publisher signature. Trust is rooted in
  the manifest URL/content.
- Custom `manifestUrl` accepts any parseable URL; no scheme restriction, no
  warning, cache file shared across URLs.
- No validation of artifact hash format/length before use beyond string compare.
- `dest_within` cleans paths and requires a base prefix, but `base_path` itself is
  not cleaned; callers should pass a normalized absolute Resonite directory.
- `open_resonite_dir` checks `starts_with(resonite_path)` without cleaning
  `resonite_path`; normalize both paths.
- Manifest/DB cache and settings are plain local files; no permission hardening.
- Mod installation executes arbitrary DLLs when Resonite loads them; Resonitex
  should make the trust/risk boundary clear to users.

## 5. Testing gap

Resolute has no unit or integration tests.
For Resonitex, add tests around:

- manifest parsing and stale-cache fallback;
- path containment (`dest_within`) and traversal attempts;
- transactional install rollback at each stage (download failure, checksum,
  finalize failure, old deletion failure, DB write failure);
- update cleanup diff;
- checksum discovery vs filename fallback;
- unrecognized ID collisions and conventional filename matching;
- concurrent/cancelled operations and progress accounting.

## 6. What Resonitex should and should not copy

| Area | Worth reusing (independently implemented) | Avoid |
| --- | --- | --- |
| Manifest | URL/cache/TTL config; stale-cache fallback; full JSON model | Untrusted URL schemes; non-atomic cache; swallowing write errors |
| Models | explicit version/artifact fields; plugin category default `/Libraries`; dependencies/conflicts storage | Unused `active`; `.disabled` half-logic |
| DB | machine-level installed state; preserve installed versions removed from manifest | Reading Resolute's redb format directly; per-account DB placement |
| Download | `.new`/`.old` staging; SHA-256 per artifact; sequential validation; rollback intent | Broken per-chunk progress semantics; missing cancel; finalize orphan `.old`; no cleanup guarantee |
| Discovery | checksum-first, filename fallback, preserve unrecognized records | Stem-based IDs; ignoring checksum in filename mode; HashMap-dependent matching; no stale DB cleanup |
| Manager | small pure library API; explicit `base_dest`; load/merge/install/update/uninstall/discover separation | Global lock blocking unrelated work; `block_in_place` heavy I/O |

## 7. Suggested Resonitex mapping

| Resonitex concern | Suggested implementation |
| --- | --- |
| Resonite path | Reuse `game.rs` `GameInfo` / Steam AppID `2519830`; validate a real game dir |
| Manifest | Pure `manifest` module in a new `resonite-mod` crate; cache under Resonitex cache dir; atomic temp+rename writes |
| Models | Rust types with stable IDs and full round-trip fields; preserve `changelog`/override data if ever needed |
| Persistence | Machine-level `mods.db` (separate from per-account chat SQLite); no per-account coupling |
| Download | Tokio task with progress events (`downloaded`, `total`), cancel token, SHA-256, temp `.new`, backup `.old`, rollback all failure points |
| Manager | Actor-owned state; serial file mutations; read-only manifest refresh decoupled from install |
| Discovery | Checksum first; filename fallback only with path + hash recorded; stable unknown ID (path hash); expose source path |
| UI (later) | GPUI mod page reads actor projections; explicit errors for unsupported dependences/conflicts/platform changes |
| RML/Harmony | Detect and guide, or at minimum install via manifest IDs; reuse `LaunchOptions.load_assembly` |
