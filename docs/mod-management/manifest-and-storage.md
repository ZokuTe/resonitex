# Manifest, models, and storage

## Manifest JSON

Source:
`https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json`
(can be overridden by a custom manifest URL setting, for example a mirror or test
index).

Top-level shape:

```json
{
  "schemaVersion": "1",
  "objects": {
    "<group-id>": {
      "author": {
        "<author-name>": {
          "url": "https://example.com",
          "icon": "https://example.com/icon.png",
          "support": "https://example.com/support"
        }
      },
      "entries": {
        "<mod-id>": {
          "name": "Mod Name",
          "description": "What the mod does",
          "category": "Plugins",
          "sourceLocation": "https://github.com/...",
          "website": "https://example.com",
          "tags": ["tag"],
          "flags": ["deprecated"],
          "platforms": ["windows", "linux"],
          "additionalAuthors": {
            "<author-name>": { "url": "...", "icon": "...", "support": "..." }
          },
          "versions": {
            "1.2.3": {
              "artifacts": [
                {
                  "url": "https://example.com/Mod.dll",
                  "sha256": "abcdef...",
                  "filename": "Mod.dll",
                  "installLocation": "/rml_mods"
                }
              ],
              "dependencies": {
                "com.example.dep": { "version": "^1.0" }
              },
              "conflicts": {
                "com.example.other": { "version": ">=2.0" }
              },
              "releaseUrl": "https://github.com/.../releases/tag/v1.2.3",
              "changelog": "Changes..."
            }
          }
        }
      }
    }
  }
}
```

### Parsing rules

- `objects` keys are group/repository identifiers; `entries` keys become
  `ResoluteMod.id`.
- `author` and `additionalAuthors` map names to `ManifestAuthor` with optional
  `url`, `icon`, `support`.
- `versions` keys are deserialized directly into `semver::Version`; an invalid
  version string fails the whole manifest parse.
- `dependencies` / `conflicts` values are `{ "version": VersionReq }`; semver
  requirement syntax (`^`, `>=`, `*`, etc.).
- `artifacts[].sha256` is a string, not forced lowercase; comparison lowercases.
- `artifacts[].installLocation` must start with a permitted top-level mod
  directory: `rml_mods`, `rml_libs`, or `Libraries` (exact spelling; nested
  subdirectories are allowed). A leading `/` is stripped by `dest_within`.
  Empty, `.`-only, traversal, and other roots are rejected with `Error::Path`.
- `flags` is conventionally `deprecated`, `plugin`, `final`, etc., but Rust does
  not validate or enumerate it; any string works.
- `platforms` convention: `android`, `headless`, `linux`, `linux-native`,
  `linux-wine`, `windows`, `other`.
- `changelog` is parsed and stored in `ModVersion.changelog`; no current UI
  renders it.
- `schemaVersion` is parsed but never checked.
- Unknown JSON fields are ignored by default; missing required fields fail
  parsing.

### Manifest to runtime model

`load_manifest` combines group authors and entry additional authors:

```text
ResoluteMod.authors = group authors ++ additional authors
```

Both are `HashMap`s, so author order is not the manifest text order; "first
author is primary" is not reliably guaranteed.

Default artifact directories:

```text
category == "Plugins" and installLocation missing → "/Libraries"
other category / missing                         → None (defaults to rml_mods)
```

## Rust runtime model (v2)

```text
ResoluteModMap = HashMap<mod id, ResoluteMod>

ResoluteMod {
  id, name, description, category,
  authors: [ModAuthor],
  sourceLocation?, website?, tags?, flags?, platforms?,
  versions: { semver -> ModVersion },
  installedVersion?,
  active: bool
}

ModAuthor { name, url?, icon?, support? }

ModVersion {
  semver,
  artifacts: [ModArtifact],
  dependencies: { mod id -> VersionReq },
  conflicts: { mod id -> VersionReq },
  releaseUrl?,
  changelog?
}

ModArtifact {
  url, sha256, filename?,
  installLocation?,
  overrideFilename?
}
```

### JSON field names

Rust renames fields to camelCase for JSON:

- `source_location` ↔ `sourceLocation`
- `installed_version` ↔ `installedVersion`
- `release_url` ↔ `releaseUrl`
- `install_location` ↔ `installLocation`
- `override_filename` ↔ `overrideFilename`

For a Resonitex implementation, preserve all of these fields round-trip.

### Derived semantics

| Meaning | Rust |
| --- | --- |
| Latest version | `ResoluteMod::latest_version()` (semver max) |
| Update available | `has_update() -> Option<bool>` |
| Unrecognized mod | `id.starts_with(UNRECOGNIZED_GROUP)` |
| Deprecated | no method; inspect `flags` for `deprecated` |
| Version label | `Display` prints semver; `0.0.0-unknown` is special |

Rust does not rely on map order for `latest_version`; it uses `max_by`.

## Unrecognized mods

### Constants

```text
UNRECOGNIZED_GROUP          = "dev.gawdl3y.resolute.unrecognized"
UNRECOGNIZED_SEMVER         = 0.0.0-unknown
UNRECOGNIZED_ARTIFACT_BASE  = resolute://unrecognized/artifact
```

### Synthetic model from a single file

For a file `Foo.dll` in `rml_mods` with content hash `H`:

```text
ResoluteMod {
  id: "dev.gawdl3y.resolute.unrecognized.Foo", // stem = "Foo"
  name: "Foo",
  description: "Unrecognized mod discovered in rml_mods",
  category: "Unrecognized",
  authors: [{ name: "Unknown", ... }],
  tags: ["unrecognized"],
  flags: null,
  platforms: null,
  versions: {
    "0.0.0-unknown": {
      semver: "0.0.0-unknown",
      artifacts: [{
        url: "resolute://unrecognized/artifact/rml_mods/Foo.dll",
        sha256: H,
        filename: "Foo.dll",
        installLocation: "/rml_mods",
        overrideFilename: null
      }],
      dependencies: {},
      conflicts: {},
      releaseUrl: null,
      changelog: null
    }
  },
  installedVersion: "0.0.0-unknown",
  active: true
}
```

ID details: `PathBuf::from("Foo.dll").file_stem() = "Foo"`; spaces are replaced
with `-`. Two files with the same stem (different extensions/directories) can
collide on the same ID.

### Unrecognized version of a known mod

If `mods_by_filename` finds a known mod matching the filename, it does not create
a new mod. It inserts a `0.0.0-unknown` version into that mod's `versions` and
sets `installed_version` to it. The mod keeps its manifest name/authors but is
marked as an unknown installed version.

### `.disabled` files

`ModArtifact::new_unrecognized` splits a `.disabled` suffix:

```text
filename          = name without ".disabled"
overrideFilename  = original name with ".disabled"
url               = .../<original filename>
```

However `dest_within` only uses `filename`; `override_filename` is never read.
This is only a partial implementation.

## Local database

### Storage

- File: `app_data_dir/resolute.db` in Resolute (`resonitex` should use its own
  machine-level path).
- Engine: `native_db` API / `redb` storage.
- Model ID: 1; model version: 2; v1 registered via `models_v1` for migration.
- Only one model is defined: `ResoluteMod`. There are no separate version or
  artifact tables.

### Keys

```text
primary key   : ResoluteMod.id (String)
secondary key : ResoluteMod.name (String)
```

### Stored fields

The full v2 `ResoluteMod` is serialized:

- manifest metadata (name/description/category/authors/links/tags/flags/platforms)
- `versions` map (all versions, artifacts, dependencies, conflicts, releaseUrl,
  changelog)
- `installedVersion`
- `active`

Installing a mod stores the full mod object supplied by the caller, including
its version list at install time. Subsequent manifest loads overlay fresh
manifest data and merge `installedVersion` back in. If an installed version was
removed from the manifest, the `ModVersion` from the DB record is copied into
memory so it can still be uninstalled.

### Migration

When `migrate` is enabled, `ResoluteDatabase::open` runs:

```rust
let rw = db.rw_transaction()?;
rw.migrate::<ResoluteMod>()?;
rw.commit()?;
```

v1 → v2 differences:

| Field | v1 | v2 |
| --- | --- | --- |
| `active` | absent | bool; v1→v2 sets `installed_version.is_some()` |
| `ModVersion.changelog` | absent | `None` on conversion |
| `ModArtifact.overrideFilename` | absent | `None` on conversion |

`native_db/upgrade_0_5_x` is also enabled to support older redb layouts.

## Filesystem layout and path rules

### Final path: `dest_within(base)`

```text
base/<installLocation or rml_mods, leading "/" stripped>/<filename>
```

Steps:

1. `base.join(install_location or "rml_mods")`; strip a leading `/` from
   `install_location`.
   The location must contain at least one normal component, its first
   component must be exactly `rml_mods`, `rml_libs`, or `Libraries`, and `..`,
   absolute/prefix, and other top-level roots are rejected with `Error::Path`.
2. Push filename: explicit `filename`, else last URL path segment; missing →
   error.
3. `path_clean::PathClean::clean()` normalizes `.`/`..`.
4. Require `final_dest.starts_with(base_path)`; otherwise error.

`base_path` itself is not cleaned before `starts_with`; callers should pass a
clean/normalized Resonite directory.

### Temporary and backup files

```text
<final_dest>.new   downloading
<final_dest>.old   replaced old file waiting for deletion
```

Example for `/Resonite/rml_mods/Foo.dll`:

```text
/Resonite/rml_mods/Foo.dll.new
/Resonite/rml_mods/Foo.dll.old
```

`tmp_dest` / `old_dest` return `Error::Path` if the destination has no
`file_name`.

### Discovery scan directories

`discover::mods_by_filename` scans direct files under:

```text
<base>/rml_mods
<base>/rml_libs
```

Non-recursive; unreadable directories are `debug!`-skipped, not fatal.

### Default install directory

Manifest conversion:

```text
Plugins with missing installLocation → "/Libraries"
everything else                      → None → rml_mods
```

Artifact defaults:

- Unrecognized artifacts get `installLocation = "/rml_mods"` or `"/rml_libs"`
  from the scanner's directory.
- `ModArtifact::infer_install_location(category)` (unused by manager) returns
  `Libraries` for `Plugins`, otherwise `rml_mods`.

### Unrecognized URL

```text
resolute://unrecognized/artifact/<install_location>/<filename>
```

`install_location` is prefixed with `/` when constructed, so the URL path
contains that segment. The URL is a marker only; the downloader never requests
this scheme. `is_unrecognized` checks the prefix.

## Settings relevant to mod management

Resolute stores its settings in `.settings.dat` via `tauri-plugin-store`. Only
these keys influence mod-management behaviour:

| Key | Default | Effect |
| --- | --- | --- |
| `resonitePath` | `null` | Resonite install directory (`base_dest` for manager) |
| `manifestUrl` | `null` | Custom manifest URL; overrides default when set |
| `connectTimeout` | `10` | HTTP connect timeout in seconds (UI allows 5–120) |

Resonitex can keep equivalents in its existing `prefs.json` or a machine-level
settings file.

## Cache and DB observations

- Manifest cache is one file, not keyed by URL.
- Cache TTL is based on file mtime; default 6 hours.
- Manifest cache writes truncate in place (not atomic).
- DB reads materialize every `ResoluteMod` (all versions/artifacts) into memory
  on `get_mods`.
- `load_all_mods` always parses the entire manifest and merges DB installed
  state; no incremental updates.
- Discovery reloads the full manifest even if the caller already has the index,
  then matches unrecognized records by filename subset.
- SHA-256 is computed lazily per existing candidate file, with a per-call cache.
