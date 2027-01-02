# Architecture and design

Resonitex is a Rust + CPUI desktop app. CPUI is an immediate-mode UI framework rendered on the CPU. The UI is intentionally plain: a rail, a
list, and either a conversation or a profile. This document covers how the
pieces fit together, not how to use the app. For user-facing behaviour see
[features.md](features.md); for endpoints see [api.md](api.md).

## Workspace layout

```text
crates/resonite-api/   typed REST client, models, SignalR JSON client
crates/resonite-mod/   manifest, mod models, store, download, deletion, discovery
crates/resonitex/
  src/net.rs           network actor: auth, HTTP, hub, reconnects
  src/game.rs          Resonite/Steam directory discovery, logs, launch args, Linux URL handler
  src/store.rs         per-account SQLite cache
  src/update.rs        GitHub Releases update check
  src/discover.rs      UniPocket and ResDex read-only clients
  src/events.rs        public Resonite community calendar
  src/mods.rs          mod-manager handle, Tokio tasks, progress events, demo mods
  src/voice.rs         microphone capture and WAV encoding
  src/state.rs         app state and event handling
  src/views/           login, chats, worlds, discover, mods, inventory, contacts, activity, settings
  src/ui/              text input, avatars, rich text, buttons, icons
  assets/icons/        Lucide-derived SVGs
  assets/resonite/     BRSON object wrappers for inventory uploads
```

The `resonite-api` crate has no UI dependency. It owns models, HTTP calls, the
SignalR hub client, and the public server-status fetch. The `resonite-mod` crate
is also UI-independent and owns the Resonite mod manifest, mod models, machine
level SQLite store, transactional downloader/deleter, and installed-mod
discovery. The `resonitex` crate owns CPUI, application state, local storage,
and the feature views.

## Threading and data flow

Network work runs on a small Tokio runtime; CPUI renders on the UI thread. The
network actor receives commands over a channel and emits plain events back, so
the UI never awaits I/O. The GitHub release check, community index requests and
the community events request are separate one-shot requests on the same
runtime. Event handlers run on the UI thread and update state;
views are rendered from that state.

SQLite is used on the UI thread only for account data. This keeps ordering
obvious and avoids a second actor or lock around the cache. Slow network work is
always detached from the render path.

Decoded media is cached in memory only while it is visible. Image/avatar
decoding, cover/contain resizing, SQLite media reads/writes, audio device setup,
voice encoding and panorama projection run on blocking or dedicated worker
threads; the UI thread only receives ready bitmaps/events. Decoded assets are
written through to a session-scoped directory under
`$XDG_CACHE_HOME/resonitex/session/`. Changing pages or hiding/minimizing the
window drops the in-memory bitmaps, and the next display reads them back off the
UI thread; the directory is removed on exit and leftovers from crashed sessions
are cleaned on startup.

Each account gets its own SQLite database. The app stores contacts, message
history, per-contact notes and tags, last-seen data, activity entries, saved
composer drafts, favorite worlds, recently viewed worlds and cached avatar
metadata there. `prefs.json` holds the saved-account list (the active account
is `auth`, and `accounts` keeps every account token) alongside small
preferences. Session tokens prefer the system keyring with a plaintext fallback
in `prefs.json`; see [development.md](development.md#sign-in-and-local-data).
Switching accounts detaches the network actor locally without revoking the old
token, clears in-memory account state and opens the target account's database.

Mod management is machine-level rather than per-account. `ModsHandle` owns a
`tokio::sync::Mutex<resonite_mod::ModManager>` and spawns Tokio tasks for
manifest loads, discovery, installs, updates, and uninstalls; progress and
results return through the same `UiEvent` channel as other async work. The
manager serializes file mutations, while chat networking stays independent. Mod
state is stored in `mods.db` under the app data directory, and the manifest
cache lives under the app cache directory.

## Design

A semantic palette system (Flexoki by default, with several bundled dark/light
palettes and custom JSON themes under the config directory), one of six
switchable accent hues, 1px hairlines, no gradients or shadows. The three-pane
layout is a rail, a list, and either a conversation or a profile.
Sarasa UI keeps Latin names and CJK display names on the same baseline. Icons
are monochrome so the accent stays meaningful.

The settings screen borrows layout and spacing ideas from Sonora, but no GPL
code is copied; Resonitex remains MIT. The visual language is deliberately
quiet: muted text, one accent colour at a time, and no decorative effects.

## Rich text

The renderer lives in `crates/resonitex/src/ui/rtf.rs`. Resonite user content can
contain [rich text formatting](https://wiki.resonite.com/Text_formatting), but
reproducing every tag literally would let user content repaint the app. The
renderer therefore parses tags and applies a fixed visual policy:

- **Message bodies** honour inline emphasis (`<b>`, `<i>`, `<u>`, `<s>`), colour,
  alpha, and `<mark>`. Uniform `<size>` is honoured but clamped to 80–140% (or
  10–22 px); line height follows the clamped size.
- **Display names, conversation previews, chat headers, status lines, activity
  rows, contact details, dialogs, banners, and invite names** use text-only
  mode. Tags are stripped, so the app's own type hierarchy, colours, and
  truncation win.
- **Profile and invite descriptions** use emphasis mode: bold, italic,
  underline, and strikethrough are allowed; colour, size, mark, and font are
  locked to the card's styles.

The parser handles `<br>`, `<noparse>`, `<closeall>`/`<closeallblock>`,
named/branding colours, short hex colours, alpha, overlapping/unclosed tags,
and uppercase/lowercase transforms. Font family, alignment, line height,
sprite/glyph images, gradients, sub/sup baseline shifts, and no-break spans are
parsed but not applied; smallcaps is approximated as uppercase.

## CPUI integration

The interface uses CPUI's native widgets wherever possible: `ui.breadcrumb` for
inventory paths, `ui.sidebar_item` for settings and filter navigation,
`ui.segmented` for tab/filter choices, `ui.empty` for empty states,
`ui.description_list` for metadata rows, `ui.separator`, `ui.skeleton` placeholders
for loading thumbnails, native `.loading()` buttons, and native non-blocking
file dialogs through `ui.show_file_dialog`. `ui.set_locale` follows the app's
language so framework-supplied text matches the interface. Window controls use
`tab_stop(false)` and `maximize_button()`, and inactive custom title bars dim
through `window_focused()`. Keyboard actions (`refresh`, `back`) are declared
with `cpui::actions!` and a `Keymap`; mouse Back also navigates inventory.

Accessibility is part of the same layer: icon-only buttons keep their translated
label as the accessible name, text inputs carry an `aria_label` (or field label),
switches use translated labels, and custom clickable rows are minimized in
favour of native focusable controls. `cpui-test` exercises these names and
native roles in tests.

Search/filter/sort results are cached in `Root` and invalidated by small state
revisions (inventory, chat threads, contacts, mods, sessions, activity), rather
than recomputed in every `ui` call. Card grids and the activity feed use
virtualized `ui.list` rows, thumbnails are requested only for visible rows, and
prepared rich-text documents and plain text are cached from the markup source.

## Inventory

Inventory uses the same records the game uses, so folders, objects, worlds,
voice clips, links, and public shared folders appear without a separate
catalog. The client reads `/users/{id}/records` and record metadata, and uses
the record's asset tags to find the real file behind an object.

Uploads wrap the chosen file in a Resonite object (image or generic file), then
run the same preprocess/upload/save sequence as the game. Deletes and folder
creation use the normal record API. Shared and group inventories are loaded
read-only from `/groups/{id}/records` or `/users/{id}/records`; nested folder
links are resolved by path or record id.

The **All records** view calls `GET /users/{id}/records` with no path. It
classifies records with a pure reachability pass over `directory` records
(starting at `Inventory`; links do not expand local paths), plus a shared
message-item predicate (records tagged with both `message_item` and a non-empty `message_id:*`):
deleted, then message item, then visible, broken path or no path (other special
records). Message items keep their own status, filter and sorting block
(`Broken path → Message item → No path → Deleted → Visible`) and cannot be
moved or path-repaired. The classification, filter/search ordering and folder
list are cached by a small revision in `Root`. Moving a record sends one `Command::MoveRecord`: the
network actor fetches the full record (the listing omits `assetManifest`),
changes only `path`, bumps the local version and PUTs it back. Repairing a
broken path creates missing `directory` records shallowest first, validating
each segment with the same rules as `new_directory` and reusing unreachable
directories that already exist. Deletion in this view expands a folder through
`crate::inventory::delete_order` and deletes the descendants before the folder.
Regular inventory folder deletion uses `Command::DeleteFolder`, which fetches
the full record list and applies the same subtree order so no children are
orphaned. The all-records table binds CPUI's native multi-selection to a
`BTreeSet` of checked record ids; bulk deletion expands the checked roots with
`crate::inventory::delete_order_many`, deduplicates them and sorts deepest
first, stores the plan in `Root`, and confirms through the three-stage
`Dialog::DeleteMany` flow before sending `Command::DeleteRecords`. Single
deletions, including those from the normal inventory panel, go through the
three-stage `Dialog::DeleteRecord` flow before a command is sent.

## Worlds and panorama

Published and browsable world categories use `POST /records/pagedSearch`.
Uploaded worlds in **My worlds** come from `GET /users/{me}/records` and are
filtered to `recordType: "world"` locally, because `pagedSearch` only returns
public/listed worlds even when `byOwner` is set. Session categories use
`GET /sessions`, and group worlds are collected from the account's memberships.
Live session rows update from the hub's `ReceiveSessionUpdate` and
`RemoveSession` events.

World and session thumbnails are monoscopic 360° equirectangular photographs.
The preview projects them into a rectilinear view and pans with the pointer.
CPUI has no GPU layer, so the projection runs in Rust on a blocking worker and
produces a small RGBA `Bitmap`. Pointer moves only update the target orientation
and coalesce into at most one in-flight render; completed intermediate frames are
shown immediately, drag previews are rendered at half resolution and capped near
60 FPS, and releasing the pointer renders the full-resolution view once. The
projection uses linearised row/column ray terms, a fast `atan2`, and fixed-point
bilinear sampling, so a preview frame costs about 1 ms instead of blocking the
render thread or spinning the CPU when the pointer stops.

## Server status

The status page fetches four independent public sources, so one failure does not
hide the others:

- `GET /platform` for platform identity.
- `GET /stats/onlineStats` for population and session counts.
- `status.resonite.com` (Uptime Kuma) for monitors, uptime, heartbeats, and
  incident history.
- Steam's public `ISteamNews/GetNewsForApp` for appid `2519830`.

Steam requests use the anonymous public endpoint and never receive the Resonite
token. Endpoint details are in [api.md](api.md).

## Localization

English, 简体中文, and 日本語 use [Project Fluent](https://github.com/projectfluent/fluent-rs).
Every translation lives in `crates/resonitex/locales/<locale>/main.ftl`; a test
checks that all three locales expose the same keys. English is the fallback.

Activity entries store a Fluent key plus its arguments rather than a rendered
string. When the language changes, old rows are localized again instead of
freezing the language that was active when they happened. Relative times,
dates, weekday labels, plural counts, and validation/network errors are also
localized.

## Notifications

Desktop notifications use `notify-rust`. A dedicated worker thread owns the
D-Bus calls and receives notification jobs over an mpsc channel, so a slow or
missing notification daemon never blocks rendering. The feature flags live in
`prefs.json`; message notifications are suppressed for the conversation that is
already focused.

## Window lifecycle and tray

Closing to the tray closes the window while the CPUI `App` state keeps the
network actor, SQLite store, and background event pipeline alive without a
mapped surface. The tray opens the main window again and the same app state is
rendered into it, so no reconnect is needed. The tray lives on the CPUI app
lifecycle, not inside a window, so it survives window destruction. Hiding,
minimizing, or closing to the tray also suspends the media cache; the session
spill directory survives until the process exits.

The window can draw its own title bar (matching the window frame colour) or let
the desktop decorate it. The Appearance → Window setting chooses between
following the desktop, the app frame, and system decorations; in automatic
mode Linux tiling compositors that hide decorations get a borderless window,
while system decoration mode lets window-manager rules hide the title bar.

The tray uses CPUI's `cpui-desktop` integration (StatusNotifierItem on Linux), which needs only a StatusNotifierItem host and no GTK or AppIndicator system libraries. The icon is drawn
programmatically in RGBA and follows the selected accent colour.

## Mod management

`crates/resonite-mod` is an independent implementation of the Resolute mod
workflow:

- **Manifest**: `ManifestClient` downloads and caches
  `resonite-mod-manifest/main/manifest.json`, with a 6-hour TTL, atomic cache
  writes, stale-cache fallback, and optional custom URL. `load_manifest`
  converts the raw JSON into `Mod` / `ModVersion` / `ModArtifact` values.
- **Store**: `ModStore` is a machine-level SQLite database of installed mods.
  Loading a manifest overlays stored `installed_version` values, preserves
  versions removed from the manifest, and repairs matching unrecognized records.
- **Install transaction**: artifacts stream to `<file>.new` while SHA-256 is
  computed; checksum mismatches remove the temporary file. Existing files are
  moved to `<file>.old`, `.new` files are renamed into place, and any failure
  rolls back earlier finalized artifacts. Old backups are deleted only after
  the new version is committed.
- **Discovery**: `discover_mods` matches artifact paths/checksums first, then
  scans `rml_mods/` and `rml_libs/` by filename. Unknown files become
  `Unrecognized` mods with stable path-based IDs; known filenames become an
  unknown version marker.
- **UI/actor**: `src/mods.rs` runs manager calls on a Tokio task behind a mutex,
  forwards `InstallProgress`/`Finished` events to `UiEvent::Mods`, and supports
  cancellation with an atomic flag. `views/mods.rs` renders the filter rail,
  row list, and detail pane; `game.rs` supplies Resonite path detection and
  launch-option serialization.

Detailed reference material, including behavioural caveats and Resolute
compatibility notes, is in [mod-management/README.md](mod-management/README.md).

## Project references

- [Mod management reference](mod-management/README.md) — backend-focused notes
  from the Resonite mod manager Resolute, limited to manifest, models, storage,
  download/transaction, discovery, and Resonitex integration guidance.
