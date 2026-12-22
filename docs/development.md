# Development and local data

## Requirements

- Rust 1.92+
- A Wayland compositor or X11 desktop
- fontconfig
- ALSA headers (`libasound2-dev` / `alsa-lib-devel`) for audio playback
- A desktop notification daemon for notifications
- An `xdg-desktop-portal` backend for the file chooser

The UI prefers the Sarasa UI font family and falls back to the system UI font.
CJK text needs a font with CJK coverage.

## Build and run

```sh
cargo run -p resonitex          # sign in
cargo run -p resonitex -- --demo  # fictional local data, no network
```

`--demo` (or `RESONITEX_DEMO=1`) writes to an in-memory database. It is useful
for looking at the interface without an account and is what the screenshot
shows.

## Tests

Tests live next to the code:

```sh
cargo test
```

The workspace currently has tests for API models, message delivery, storage,
preferences, localization keys, and other non-UI behaviour.

CI is manually triggered from **Actions → CI → Run workflow**, or:

```sh
gh workflow run ci.yml
```

It is intentionally not started by every push. See
[releasing.md](releasing.md) for the tag-driven release process.

## Rendering

The interface is built with [CPUI](https://cpui.io), an immediate-mode CPU
renderer. No GPU context or Vulkan driver is needed; on Wayland CPUI presents
through `wl_shm`, and on X11 through `softbuffer`. The UI is described in
`crates/resonitex/src/views/` and `crates/resonitex/src/ui/`.

## Sign-in and local data

Resonitex signs in through `POST /userSessions` with Resonite's own credentials
(username or email). If the account has two-factor authentication enabled, the
code is sent in the `TOTP` header. The token is stored in:

```text
$XDG_CONFIG_HOME/resonitex/prefs.json     # ~/.config/resonitex/prefs.json
```

with mode `0600` inside a `0700` directory. It is a plain file, not a keyring
entry; treat it like a password. Signing out revokes the token through the API
and removes it locally.

Account data is stored separately:

```text
$XDG_DATA_HOME/resonitex/<user-id>.db     # ~/.local/share/resonitex/U-...db
```

Deleting that file removes the cached history, notes, tags, and avatar cache for
that account.

Machine-level mod state is stored separately:

```text
$XDG_DATA_HOME/resonitex/mods.db                 # ~/.local/share/resonitex/mods.db
$XDG_CACHE_HOME/resonitex/mod-manifest.json       # ~/.cache/resonitex/mod-manifest.json
```

`mods.db` keeps installed mod records and the manifest cache keeps the last
downloaded Resonite Mod Manifest. They are shared by all accounts. In `--demo`
mode the mod store is in memory and the demo mod list is fictional; no real mod
files are read or written.

The pure mod logic lives in `crates/resonite-mod` and has tests for manifest
parsing, path safety, checksum/filename discovery, store persistence, merge
repair, and transactional install/rollback behaviour.
