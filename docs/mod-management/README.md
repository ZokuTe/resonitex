# Resonite mod management reference: deconstructing Resolute

This directory is not a complete Resolute clone. It is a technical reference for
adding **mod management to Resonitex**. It keeps only what relates to the mod
index, installation, updates, removal, discovery, and integrity checks.
Resolute's application shell, frontend, UI components, and release CI are
deliberately excluded.

> Analysed project: [Gawdl3y/Resolute](https://github.com/Gawdl3y/Resolute)
> Snapshot: `ac79045d50581832323adadded9d2d1f90e19419` (2025-03-05, `main`).
> Versions: app `0.8.3`, library `resolute` `0.7.0`.
> License: Resolute app GPL-3.0-or-later; `crates/resolute` LGPL-3.0-or-later.
> **Resonitex is MIT and must not copy Resolute code.** This directory only
> records interfaces, behaviour, and algorithms so Resonitex can implement its
> own version.

## What Resolute manages

Resolute is a **mod manager** for Resonite. It does not handle Resonite
accounts, worlds, inventory, or social data. All mod-management logic lives in
`crates/resolute` and the code that calls it:

```text
Manifest JSON (Resonite Modding Group)
        │ download / cache / parse
        ▼
ResoluteMod model (versions, artifacts, dependencies, conflicts, authors, tags)
        │ merge installedVersion from the local database
        ▼
ModManager
  ├── local installed state (native_db / redb)
  ├── downloader (HTTP stream → SHA-256 → .new/.old transactional replace)
  ├── deleter (remove a version / remove old-version-only artifacts)
  ├── discovery (SHA-256 match, then rml_mods/rml_libs filename fallback)
  └── Resonite path discovery (Steam AppID 2519830)
        ▼
Resonite install directory: rml_mods/, rml_libs/, Libraries/, ...
```

### Implemented mod-management capabilities

| Capability | Behaviour | Details |
| --- | --- | --- |
| Manifest fetching | Download, disk cache (6-hour default TTL), custom URL, JSON parsing | [backend-library.md](backend-library.md) |
| Mod index | Build all mods from the manifest with versions/authors/dependencies/conflicts/platforms/flags | [manifest-and-storage.md](manifest-and-storage.md) |
| Installed merging | Merge `installedVersion`; restore installed versions missing from the manifest; repair unrecognized records | [backend-library.md](backend-library.md) |
| Install | Validate version → download each artifact → verify checksum → replace → write DB | [backend-library.md](backend-library.md) |
| Update/downgrade/reinstall | Same replace-version flow; remove artifacts unique to the old version | [backend-library.md](backend-library.md) |
| Uninstall | Delete every artifact of the installed version, then remove the DB record | [backend-library.md](backend-library.md) |
| External mod discovery | Exact SHA-256 match first; filename scan of `rml_mods`/`rml_libs` second; preserve unrecognized mods | [backend-library.md](backend-library.md) |
| Dependencies/conflicts data | Parsed and stored, currently only displayed; no resolution or auto-install | [workflows.md](workflows.md) |
| Path discovery | Find Resonite through Steam AppID `2519830` | [backend-library.md](backend-library.md) |
| SHA-256 tool | Stream-hash an arbitrary file | [workflows.md](workflows.md) |
| RML/Harmony bootstrap | Install `com.resonitemodloader.ResoniteModLoader` and `net.pardeike.harmony` by manifest ID | [workflows.md](workflows.md) |

### Not implemented (do not assume these exist)

- Enabling/disabling mods (`active` and `.disabled` parsing are incomplete; see
  [analysis.md](analysis.md))
- Drag-and-drop mod installation
- RML/Harmony missing-or-outdated checks
- Deprecated-mod or platform-mismatch warnings
- Dependency resolution, automatic dependency installation, conflict warnings
- A command-line interface for mod management
- Unit or integration tests

## Implementation status in Resonitex

The manager is implemented in the workspace crate `crates/resonite-mod` and
wired into the app through `crates/resonitex/src/mods.rs` and `views/mods.rs`.
The pages and settings described in the feature guide now exist, and the
machine-level store lives at `$XDG_DATA_HOME/resonitex/mods.db`.

Deliberate improvements over Resolute while keeping the same manifest and
on-disk layout:

- atomic manifest cache writes and configurable HTTP/URL validation;
- cumulative per-artifact progress with cancellation;
- rollback of a failed finalize including the currently failing artifact;
- stable path-hash IDs for unrecognized files (no same-stem collisions);
- empty-artifact versions are refused for install and ignored by checksum
  discovery;
- explicit `resonite-mod` tests for parsing, path containment, checksum/filename
  discovery, store persistence, merge repair, and transactional install.

RML/Harmony alerts are implemented as a Resonitex addition: missing,
unknown-version, and outdated prerequisites are shown in the Mods page and rail
badge, using the highest manifest semver including prereleases. Not implemented
(matching Resolute's own unimplemented list): enable/disable toggling,
drag-and-drop installation, and automatic dependency resolution.

## Recommendations for Resonitex

Resonitex is currently a Rust + GPUI desktop client. Mod management should be a
**machine-level subsystem**, not part of a Resonite account, chat state, or the
per-account chat database.

### 1. Reuse the existing path and launch-option code

Resonitex already has `crates/resonitex/src/game.rs`:

- Steam library enumeration (`libraryfolders.vdf`) and Resonite directory
  detection (`Resonite.exe`, `Resonite_Data`, `Logs`), plus log path parsing.
- `LaunchOptions`, which already has a `load_assembly` field and serializes
  `-LoadAssembly ...`.

Therefore mod management does not need to reimplement Resolute's Steam path
discovery. Prefer:

1. Use `GameInfo::detect()` / `game_dir` as `base_dest`.
2. Offer manual directory selection/confirmation when auto-detection fails.
3. Use `LaunchOptions::load_assembly` for
   `Libraries/ResoniteModLoader.dll` instead of building a second launch-option
   system.

Suggested additions to `game.rs`:

- Derived paths such as `mods_dir = game_dir.join("rml_mods")` and sibling dirs.
- Directory validation: verify it is a Resonite install, not merely that the
  path exists.

### 2. Suggested layering

Do not perform network or file I/O inside UI state. Follow Resonitex's existing
actor + channel style:

```text
crates/resonite-mod/                 (suggested new pure library crate, testable)
  manifest.rs     Manifest download/cache/parse/ClientBuilder
  models.rs       Mod, Version, Artifact, dependencies/conflicts, unrecognized model
  store.rs        Machine-level mod database (not per-account SQLite)
  download.rs     Streaming download + SHA-256 + .new/.old transaction
  delete.rs       Version deletion / diff cleanup
  discover.rs     SHA-256 match + filename fallback + unrecognized records
  manager.rs      Compose load/install/update/uninstall/discover
crates/resonitex/src/
  mods.rs         Background actor / commands / events (like net.rs)
  views/mods.rs   GPUI page and interactions
  state.rs        UI state only, projected from the mod actor
```

Rationale:

- Mod files are **machine-wide**, not tied to the signed-in Resonite account.
  Do not put them in `U-<id>.db` (chat/contact cache for one account). Use a
  separate database (for example `~/.local/share/resonitex/mods.db`) or another
  machine-level store; put the manifest cache in the cache directory.
- Keep filesystem and hashing work off the GPUI render thread; run downloads and
  checks on the Tokio runtime and send `Progress`/`Finished`/`Failed` events
  through a channel.
- A pure library crate can have unit tests without launching the GUI.

### 3. Behaviour contracts worth keeping

| Contract | Source | Why |
| --- | --- | --- |
| Download into `.new` first | `download.rs` | A crash or bad download must not overwrite an installed mod |
| Rename existing file to `.old`; delete `.old` only after all artifacts finalize | `download.rs` | Allows rollback if any artifact fails |
| Verify SHA-256 for every artifact | manifest + `download.rs` | Bad content is deleted immediately |
| Treat non-2xx as an error | `manifest.rs` / `download.rs` | Surface a readable failure to the UI |
| Fall back to a stale manifest cache if refresh fails | `manifest.rs` | Offline users can still list mods; forced refresh should not fall back |
| Keep destination paths inside the Resonite directory | `dest_within` / `open_resonite_dir` | Clean and verify `starts_with(base)` |
| Require the requested version to exist | `ModManager::install_mod` | Return a distinct error instead of guessing "latest" |
| Remove artifacts unique to the old version after update | `delete_artifacts_diff` | Avoid stale libraries after an upgrade |
| Ignore missing files during uninstall | `delete.rs` | Still allow clearing the DB record |
| Preserve installed versions missing from the current manifest | `mark_installed_mods` | Keep the mod removable |

### 4. Decisions Resonitex should make explicitly

Resolute gets some of these wrong or does not implement them at all:

1. **Progress and cancellation**: Resolute's progress callback is not cumulative
   and its UI shows no download progress. Design `downloaded_bytes/total_bytes`
   and a cancel token for Resonitex.
2. **Concurrency**: Resolute uses a global `Mutex<ModManager>` and serializes all
   operations. A Resonitex actor can serialize file-mutating tasks (avoiding two
   installs touching the same directory) while manifest refreshes and chat
   networking remain independent.
3. **Database scope**: machine-wide, not per-account; switching accounts must not
   lose installed-mod state.
4. **Discovery collisions**: unrecognized IDs are derived from the filename stem
   and can collide. Use a stable unique ID (for example a path hash) and preserve
   the source path/install location.
5. **`.disabled` and enable/disable**: unfinished in Resolute. If Resonitex adds
   it, define the filename rule and ensure `dest_within`, delete, and update
   target the actual file.
6. **Trust model**: custom manifest URLs are allowed and artifacts are verified
   only by SHA-256; there is no signature. Warn clearly for custom sources.
7. **Platform/version compatibility**: Resolute stores flags/platforms but does
   not block incompatible installs. Decide whether Resonitex warns or blocks.
8. **Dependency resolution**: Resolute only parses/displays dependencies. Auto
   installation needs a real resolver and conflict policy.
9. **RML/Harmony**: Resolute installs two known manifest IDs from its setup
   guide. Decide whether Resonitex requires, detects, or guides RML/Harmony
   installation.
10. **Licensing**: do not copy GPL/LGPL code. The manifest format and observed
    behaviour can be independently implemented.

### 5. Suggested implementation order

1. **Read-only**: manifest client + models + cache + list/detail display + path
   discovery. No writes.
2. **State**: machine-level mod database, `installedVersion` merge, discovery
   (checksum + filename), unrecognized-mod display.
3. **Write**: download/verify/`.new`/`.old` transaction, install/update/downgrade/
   reinstall/uninstall, old-version cleanup, plus progress, cancellation, and
   errors.
4. **Helpers**: SHA-256 tool, open mod directories, RML/Harmony installation
   guidance, Steam launch-option hint.
5. **Optional**: enable/disable, platform/dependency warnings, drag-and-drop
   install, RML version check.

## Documents

| File | Contents |
| --- | --- |
| [architecture.md](architecture.md) | Mod-management backend architecture, data flow, storage, concurrency |
| [backend-library.md](backend-library.md) | `crates/resolute` modules, APIs, and algorithms |
| [manifest-and-storage.md](manifest-and-storage.md) | Manifest JSON, v1/v2 models, DB, artifact path rules |
| [workflows.md](workflows.md) | Backend flows for load/refresh/install/update/uninstall/discover/path/hash |
| [analysis.md](analysis.md) | Implementation findings, edge cases, potential defects, Resonitex implications |
| [source-map.md](source-map.md) | Source files in Resolute relevant to mod management |

## Minimum data needed

```text
Manifest URL:
  https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json

Steam AppID:
  2519830

Common Resonite directory contents:
  rml_mods/       default mod install directory
  rml_libs/       extra directory scanned during discovery
  Libraries/      default install directory for Plugins; also holds RML
  rml_config/     mod configuration
  Logs/           game logs

RML launch option (Steam):
  -LoadAssembly Libraries/ResoniteModLoader.dll

Key manifest mod IDs:
  com.resonitemodloader.ResoniteModLoader   RML
  net.pardeike.harmony                      Harmony
```

## Key conclusions

- Resolute's core value is `crates/resolute`: the manifest model, database merge,
  transactional download/replace, checksum/filename discovery, and unrecognized
  mod handling are direct references for Resonitex mod management.
- Do not copy its app-layer structure, global mutex, unfinished enable/disable
  logic, or frontend models. Resonitex should use its own actor, GPUI, and
  machine-level storage.
- Install/update must be "download temp → verify → transactional replace → clean
  old files", with progress, cancellation, and atomic rollback added beyond what
  Resolute does.
