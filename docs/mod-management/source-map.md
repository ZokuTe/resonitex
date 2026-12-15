# Source map (mod-management files only)

Snapshot `ac79045`. Line counts from `wc -l`.

## Resolute library

| File | Lines | Role |
| --- | ---: | --- |
| `crates/resolute/Cargo.toml` | 32 | Library version 0.7.0, LGPL-3.0-or-later; dependencies; `db`/`migrate`/`models_v1` features |
| `crates/resolute/src/lib.rs` | 83 | Module exports; strict crate lints; `Error`/`Result` re-exports |
| `crates/resolute/src/error.rs` | 78 | Error enum: request, HTTP, I/O, path, semver, JSON, checksum, unknown version, not installed, artifact, DB, item not found |
| `crates/resolute/src/db.rs` | 137 | `ResoluteDatabase<'a>` over native_db/redb; open/create/migrate; get/store/remove; `MODELS` (current + v1) |
| `crates/resolute/src/manifest.rs` | 307 | Manifest URL/client/builder/config; download/cache/staleness/fallback/parse; raw JSON model |
| `crates/resolute/src/discover.rs` | 268 | Steam AppID `2519830`; SHA-256 mod scan; `rml_mods`/`rml_libs` filename scan; unrecognized models |
| `crates/resolute/src/models/mod.rs` | 5 | Feature-gated v1 module; v2 re-export |
| `crates/resolute/src/models/v1.rs` | 154 | Legacy DB models (no active/changelog/overrideFilename); v1/v2 conversions |
| `crates/resolute/src/models/v2.rs` | 525 | Constants; `load_manifest`; `ResoluteMod`/`ModAuthor`/`ModVersion`/`ModArtifact`; unrecognized constructors; path calculations; Display/From |
| `crates/resolute/src/manager/mod.rs` | 350 | `ModManager`: get_installed/get_all/mark_installed, install/update/uninstall, discover, base path/client setters; `LoadedMods` |
| `crates/resolute/src/manager/artifacts.rs` | 168 | `delete`/`rename` helpers; `ArtifactError`, `ArtifactAction`, `ArtifactErrorVec`, mapping trait |
| `crates/resolute/src/manager/download.rs` | 345 | `Downloader`/builder; transactional `download_version`; streaming `download` + SHA-256; `DownloadedArtifact`, `FinalizedArtifact` |
| `crates/resolute/src/manager/delete.rs` | 87 | `Deleter`: delete version, delete single artifact, old/new path diff cleanup |

## Path constants and layout relevant to mod management

| Item | Value/rule | Where |
| --- | --- | --- |
| Default manifest URL | `https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json` | `manifest.rs` |
| Manifest cache TTL | 6 hours (`60 * 60 * 6`) | `manifest.rs` |
| Steam AppID | `2_519_830` | `discover.rs` |
| Discovery file dirs | `rml_mods`, `rml_libs` | `discover.rs` |
| Default install dir | `rml_mods` | `models/v2.rs` |
| Plugins default | `/Libraries` | `models/v2.rs` |
| Temp/backup suffix | `.new` / `.old` | `models/v2.rs` |
| Unrecognized prefix | `dev.gawdl3y.resolute.unrecognized` | `models/v2.rs` |
| Unrecognized version | `0.0.0-unknown` | `models/v2.rs` |
| Unrecognized URL base | `resolute://unrecognized/artifact` | `models/v2.rs` |
| RML mod ID | `com.resonitemodloader.ResoniteModLoader` | Resolute setup guide |
| Harmony mod ID | `net.pardeike.harmony` | Resolute setup guide |
| RML launch option | `-LoadAssembly Libraries/ResoniteModLoader.dll` | Resolute setup guide |

## Existing Resonitex integration points

These are current Resonitex files relevant to adding mod management; they are
not part of Resolute.

| File | Relevance |
| --- | --- |
| `crates/resonitex/src/game.rs` | Already discovers Steam libraries/app dirs (`GAME_DIR_NAME = "Resonite"`, AppID `2519830`), identifies `Resonite.exe`/`Resonite_Data`/`Logs`, and models `LaunchOptions` including `load_assembly` |
| `crates/resonitex/src/prefs.rs` | Machine-level preferences candidate for a custom manifest URL / mod settings |
| `crates/resonitex/src/state.rs` | UI state/event wiring; do not put mod I/O here, but eventually project mod actor state |
| `crates/resonitex/src/views/` | Future GPUI mod-management views |
| `crates/resonitex/src/net.rs` | Reference for actor + channel architecture to mirror for a mod actor |
| `crates/resonitex/src/store.rs` | Per-account chat SQLite; should **not** be used for machine-level mod state |
| `crates/resonitex/src/discover.rs` | Community item indexer client; unrelated to mod index but shares network/async patterns |

## Excluded from this reference

Resolute's application shell, UI/frontend, application updater, packaging/release
CI, window/notification/theme logic, and screenshot assets are out of scope.
Only the manifest IDs and launch argument from the setup flow are relevant
above.
