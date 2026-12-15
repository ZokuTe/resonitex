# Mod-management workflows

Backend-level flows for loading, installing, updating, removing, discovering, and
validating Resonite mods, derived from Resolute. This document deliberately omits
UI widgets and app-shell command wrappers; it describes what the caller/library
must do and how failures behave.

## 1. Manifest loading and refresh

### Normal load

```text
caller: load_all_mods(config, bypass_cache = false)
  └─ ModManager::get_all_mods(config, false)
       ├─ manifest::Client::retrieve()
       │    ├─ cache missing/open failed → download()
       │    ├─ stale (mtime + TTL < now) → try download()
       │    │    ├─ success → new JSON (and overwrite cache)
       │    │    └─ failure → warn + read stale cache
       │    └─ fresh / fallback → read cache
       ├─ parse JSON → ManifestData
       ├─ load_manifest → ResoluteModMap
       ├─ mark_installed_mods (when DB enabled)
       └─ LoadedMods { mods, removed }
```

- Default cache TTL: 6 hours.
- Cache path: provided by caller (Resolute uses
  `<app_cache_dir>/resonite-mod-manifest.json`).
- A manifest load always parses the entire JSON; no incremental updates.
- On error (parse failure, network failure with no cache, etc.) the operation
  fails and no partial update should be applied by the caller.

### Forced refresh

```text
caller: load_all_mods(config, bypass_cache = true)
  └─ Client::download()
       ├─ GET remote URL
       ├─ non-2xx → Error::Http
       ├─ read body into String
       └─ write cache (if configured)
```

- Does not use a stale cache as fallback on network failure.
- Overwrites the cache with the fetched body.
- Still runs `load_manifest` + `mark_installed_mods` afterwards.

### Custom manifest URL

- Caller sets `manifestUrl` in settings.
- `build_manifest_config` applies it via `Config::set_remote_url`.
- No URL scheme validation; invalid parse returns an error string before loading.
- Cache path is unchanged (not partitioned by URL).
- Resonitex should validate `http(s)` explicitly if it accepts custom URLs.

## 2. Installed state merge and repair

`mark_installed_mods` runs during every `get_all_mods` when the DB feature is
active:

1. Load `installed_mods` from DB (`installed_version.is_some()`).
2. Collect DB mods with IDs prefixed `dev.gawdl3y.resolute.unrecognized` as
   `unrecognized_mods`.
3. For each manifest mod:
   - If DB has the same ID:
     - copy `installed_version`;
     - if manifest no longer has that version, copy the `ModVersion` from the DB
       record into the manifest mod's `versions` (missing DB version is
       `Error::UnknownVersion`).
   - If any unrecognized mods exist:
     - get the manifest mod's latest version;
     - collect all latest artifact `usable_filename()` values;
     - select unrecognized mods whose latest artifact filenames are a subset of
       those expected names;
     - flatten the selected unrecognized artifacts into one
       `0.0.0-unknown` version;
     - add it to the known mod and set `installed_version`;
     - remove the old unrecognized rows from DB, store the known mod (upsert);
     - accumulate removed IDs in `removed`.
4. Return `removed` (or `None`).

Caller-side implications:

- A load can both return new `mods` and a `removed` map; old unknown IDs should
  be discarded from any cached map.
- The DB is mutated during load when unrecognized records are repaired.
- Installed versions missing from the manifest remain visible via DB data.

## 3. Install

```text
install_mod(rmod, version_semver, progress)
  ├─ parse version_semver
  ├─ rmod.versions.get(version) or UnknownVersion
  ├─ downloader.download_version(version, progress)
  └─ db.store_mod(rmod clone with installed_version = version)
```

### Download transaction

1. For each artifact of the version sequentially:
   - compute final destination;
   - derive temporary `<final>.new`;
   - create parent directories (ignore `AlreadyExists`);
   - GET artifact URL, require 2xx;
   - stream chunks into `.new` while updating SHA-256;
   - flush; if hash != expected (case-insensitive) delete `.new` and fail;
   - keep `DownloadedArtifact` in memory.
2. If any download fails:
   - delete all downloaded `.new` files;
   - return the original error.
3. For each downloaded artifact sequentially:
   - rename existing final to `<final>.old` (ignore missing);
   - rename `.new` to final;
   - keep `FinalizedArtifact { old_dest }`.
4. If any finalize fails:
   - for each already finalized artifact: delete final and restore `.old` if
     present;
   - return the error.
5. After all finalize:
   - delete `.old` files where present;
   - deletion failure only logs an error.
6. Return success; DB `store_mod` writes installed state.

### Failure behaviour

| Failure | Files | DB |
| --- | --- | --- |
| Manifest/version lookup fails | unchanged | unchanged |
| Download HTTP/status error | previous `.new` deleted; original untouched | unchanged |
| Checksum mismatch | `.new` deleted; original untouched | unchanged |
| Finalize error | earlier finalized undone; original restored where possible (current failing artifact can leave `.old`; see analysis) | unchanged by `install_mod` (caller should not store) |
| Delete-old failure | `.old` may remain | new installed state stored |
| DB store failure | new files remain installed | install returns error |

No progress UI is implemented; progress callbacks receive per-chunk sizes rather
than accumulated bytes.

## 4. Update, downgrade, and reinstall

### Update / downgrade

```text
update_mod(rmod, new_semver, progress)
  ├─ require rmod.installed_version or ModNotInstalled
  ├─ look up old ModVersion in rmod.versions or UnknownVersion
  ├─ parse and look up new ModVersion or UnknownVersion
  ├─ install_mod(rmod, new_semver, progress)
  └─ deleter.delete_artifacts_diff(old.artifacts, new.artifacts)
```

- The same flow handles upgrade and downgrade; there is no direction check.
- `install_mod` downloads/replaces files and writes the new installed version to
  DB.
- Then `delete_artifacts_diff` computes destination paths present only in the old
  version and deletes them.
- If `delete_artifacts_diff` fails, `update_mod` returns an error after the new
  version and DB are already installed; caller should treat this as partial
  success/cleanup warning rather than assuming the old version is still active.
- A malformed/missing new version fails before any file changes.
- `update_mod` requires the mod to be installed; it does not install from
  scratch.

### Reinstall

Reinstallation is simply `install_mod` with the currently installed semver:

- no old-version diff cleanup;
- downloads artifacts and replaces them transactionally;
- writes the same installed version.

### Batch update

A caller can submit updates for multiple mods. Resolute's app submits them with
`Promise.allSettled`, but its backend has one global manager mutex, so commands
actually execute serially. Each mod's result is independent.

Resonitex should explicitly define whether batch updates are serial (safer for
shared file directories) and surface per-mod success/failure.

## 5. Uninstall

```text
uninstall_mod(rmod)
  ├─ require rmod.installed_version or ModNotInstalled
  ├─ look up ModVersion for that semver or UnknownVersion
  ├─ deleter.delete_version(version)
  │    ├─ for each artifact: delete dest_within(base)
  │    ├─ ignore NotFound
  │    └─ collect failures into ArtifactErrorVec
  └─ db.remove_mod_by_id(rmod.id)
```

Failure behaviour:

- Missing files are ignored (uninstall still succeeds).
- Other delete errors are collected; all artifacts are attempted. If any fail,
  `delete_version` returns `ArtifactErrorVec` and DB removal is not reached.
- If DB removal fails after files are deleted, uninstall returns an error while
  files are gone; DB may still have the installed record until a later fix.
- Files shared by another version/mod at the same destination path are deleted if
  they are part of the installed version; no reference counting exists.

## 6. Discovery

### Entry point

```text
discover_installed_mods(manifest_config)
  ├─ get_all_mods(config, false)
  ├─ discover::mods(base_dest, all_mods)
  └─ db.store_mod each discovered result
```

Discovery reloads the manifest from cache/network; it does not reuse a caller's
already-loaded map.

### Phase 1: checksum matching

`mods_by_checksum(base, all_mods)`:

- For each mod, each version, each artifact:
  - compute final path; path failure skips the version;
  - cache per-path checksum; missing/unreadable file skips the version;
  - compute SHA-256; mismatch skips the version;
- if all artifacts match, clone mod with `installed_version = semver` and stop
  checking this mod further.

Important details:

- Iteration over mods/versions is `HashMap` order; not newest-first.
- A version with an empty artifact list passes the loop and is considered
  installed.
- Existing files are hash-read once per path per discovery call.

### Phase 2: filename fallback

`mods_by_filename(base, all_mods, Some(&discovered))`:

- scan `<base>/rml_mods`, then `<base>/rml_libs`, direct files only;
- skip files matching artifacts of already-discovered mods' installed versions;
- find the first manifest mod with an artifact whose filename (explicit or URL
  tail) equals the file's name, across all versions;
- stream-hash the file (stored in the unknown artifact, not compared);
- if a known mod matches, add a `0.0.0-unknown` version to that mod and mark
  installed;
- otherwise create a new unrecognized mod with ID based on the filename stem.

### What discovery does not do

- Does not remove DB records for installed mods whose files disappeared.
- Does not validate file contents against a known mod's hash in filename mode.
- Does not distinguish mods sharing a filename (first HashMap match wins).
- Does not scan recursively beyond `rml_mods`/`rml_libs`.
- Does not install dependencies or check conflicts.

## 7. Resonite path discovery and configuration

### Automatic discovery

`discover::resonite(None)`:

1. `SteamDir::locate()`;
2. `steam.find_app(2_519_830)`;
3. `library.resolve_app_dir(&resonite)`.

If `resonitePath` is unset, Resolute's app runs this in the background on startup
and saves the found path. The setting is also read at manager creation and on
every write command to update `base_dest`.

### Manual path selection and verification

- Manual folder selection checks `Resonite.exe` or `Resonite.x86_64`; if absent,
  asks for confirmation before accepting the directory.
- `verify_resonite_path` only checks that the configured path exists
  (`try_exists`); it does not require a directory or the executable.
- Before install/update/uninstall/discover, the caller must ensure `base_dest` is
  set (Resolute's commands require `resonitePath` and update the manager).

### Opening directories

`open_resonite_dir(child)`:

- Joins `resonite_path` with `child` after stripping one leading `/`.
- Cleans the result and verifies it starts with `resonite_path` (path traversal
  guard).
- Creates the directory if missing, then opens it in the system file browser.
- Known UI children: `rml_mods`, `rml_libs`, `rml_config`, `Logs`, `Libraries`,
  and the root itself.

These are helper operations; Resonitex can implement an equivalent "open folder"
using its platform integration.

## 8. RML, Harmony, and launch option

These are mod-management bootstrap prerequisites in Resolute:

- Mod loader: `com.resonitemodloader.ResoniteModLoader`
- Harmony library: `net.pardeike.harmony`

Resolute's setup guide offers installing these via the same `install_mod`
workflow (latest version). It does not detect whether they are already installed
when initializing step counters, and does not block proceeding if they are
missing.

Steam launch option needed for RML:

```text
-LoadAssembly Libraries/ResoniteModLoader.dll
```

Resonitex already models this as `LaunchOptions.load_assembly` in `game.rs`.
RML's default install location is `/Libraries` because its manifest category is
`Plugins`.

## 9. SHA-256 checksum tool

Resolute exposes a mod-authoring helper:

```text
hash_file(path)
  ├─ metadata; must be a file (directories rejected)
  └─ spawn_blocking: std::fs::File + std::io::copy into Sha256
       └─ return lowercase hex
```

No manifest/DB changes. Useful for verifying downloaded artifacts or authoring
manifest entries.

## 10. Failure/error summary

| Operation | Common failures | Expected recovery |
| --- | --- | --- |
| Manifest load | HTTP non-2xx, JSON parse, stale cache fallback | Surface error; keep last successful map if caller has one |
| Install | unknown version, HTTP error, checksum mismatch, path escape, finalize failure, DB store failure | Do not mark installed in caller; retry from clean state |
| Update | not installed, unknown old/new version, same failures as install, cleanup failure | If cleanup fails after install, warn and reconcile state |
| Uninstall | not installed, unknown version, delete failure, DB remove failure | Report partial state; allow retry |
| Discovery | manifest failure, unreadable dir (ignored), hash error (skipped), unknown ID collision | Surface only fatal errors; preserve explicit paths for unknowns |
| Path set | empty resonitePath, I/O errors, path traversal in open dir | Require a configured valid game directory |
| Hash tool | non-file, open/read error | Show error; clear result |

## 11. Deliberately unimplemented in Resolute

- Mod enable/disable (including reliable `.disabled` handling)
- Drag-and-drop installation
- RML/Harmony missing-or-outdated alerts
- Deprecated mod or platform mismatch alerts
- Dependency resolution / auto-install / conflict warnings
- CLI for mod management
