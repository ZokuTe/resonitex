# Development and local data

## Requirements

- Rust 1.92+
- A Wayland compositor or X11 desktop
- fontconfig
- ALSA headers (`libasound2-dev` / `alsa-lib-devel`) for audio playback
- A desktop notification daemon for notifications
- An `xdg-desktop-portal` backend (or `zenity`/`kdialog`) for the CPUI native file chooser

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

The workspace has tests for API models, message delivery, storage,
preferences, localization keys, panorama projection, and non-UI behaviour, plus
`cpui-test` harness tests that render the real demo interface offscreen and
check accessible names, native breadcrumb navigation, keyboard/action wiring,
and narrow-window motion. Run them with `cargo test --workspace`.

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
code is sent in the `TOTP` header.

The session token is kept in the operating system credential store through the
`keyring` crate (Keychain on macOS, Credential Manager on Windows, Secret
Service on Linux and other Unix systems), under the service name
`com.resonitex.Resonitex` and the account's user id. `prefs.json` stores only
the account metadata (user id, username) and small preferences:

```text
$XDG_CONFIG_HOME/resonitex/prefs.json     # ~/.config/resonitex/prefs.json
```

The `auth.token` field remains in `prefs.json` for format compatibility: it is
an empty string while the keyring holds the secret. If the keyring is
unavailable or rejects the token, Resonitex falls back to writing the token
into `prefs.json` (mode `0600` inside a `0700` directory). On startup, any
plaintext token — including one written by an older version — is migrated into
the keyring as soon as it succeeds, and the JSON field is cleared. If a
keyring-backed token cannot be read, the app starts signed out while retaining
the account metadata for a later attempt. Signing out revokes the token through
the API and removes the local keyring or fallback copy.

### Custom themes

Colour themes can be selected under **Settings → Appearance → Color theme**.
Besides the bundled palettes, Resonitex reads JSON theme files from:

```text
$XDG_CONFIG_HOME/resonitex/themes/*.json   # ~/.config/resonitex/themes/*.json
```

Files named `<name>.theme.json` directly in `~/.config/resonitex/` are also
accepted. A file can define a `dark` palette, a `light` palette, or both; if
only one is given it is used for both appearances. `background` and
`foreground` are required, while the other roles fall back to colours derived
from them (hues fall back to Flexoki):

```json
{
  "name": "My Theme",
  "dark": {
    "background": "#1e1e2e",
    "surface": "#181825",
    "muted": "#313244",
    "border": "#313244",
    "border_strong": "#45475a",
    "foreground": "#cdd6f4",
    "muted_foreground": "#a6adc8",
    "red": "#f38ba8",
    "orange": "#fab387",
    "yellow": "#f9e2af",
    "green": "#a6e3a1",
    "cyan": "#94e2d5",
    "blue": "#89b4fa",
    "purple": "#cba6f7"
  },
  "light": {
    "background": "#eff1f5",
    "foreground": "#4c4f69"
  }
}
```

Use **Open theme folder** / **Reload themes** in Appearance to add files without
restarting.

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

Decoded media bitmaps are spilled for the current process session only:

```text
$XDG_CACHE_HOME/resonitex/session/s-<pid>-<nonce>/  # removed when Resonitex exits
```

The directory holds decoded asset/avatar bitmaps and audio bytes so inactive
pages and hidden windows can release memory and read it back on the next
display. Stale `s-*` directories whose process is gone are removed at startup.

`mods.db` keeps installed mod records and the manifest cache keeps the last
downloaded Resonite Mod Manifest. They are shared by all accounts. In `--demo`
mode the mod store is in memory and the demo mod list is fictional; no real mod
files are read or written.

The pure mod logic lives in `crates/resonite-mod` and has tests for manifest
parsing, path safety, checksum/filename discovery, store persistence, merge
repair, and transactional install/rollback behaviour.
