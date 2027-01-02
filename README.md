# Resonitex

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

A quiet desktop companion for [Resonite](https://resonite.com): contacts, private
notes, text messages, voice clips, desktop notifications, your personal
inventory, and Resonite mod management in one window.

![Chat view](docs/chat.png)

*Screenshot from `--demo`; conversations and contact data are fictional. The discovery page includes a few public sample items.*

## Features

- **Chats** — Real-time conversations, in-chat search, quoted replies, saved drafts, image, file and voice attachments, session invites, delivery states.
- **Contacts** — Friends and requests, live presence, private notes, tags and pinning.
- **Inventory** — Browse, upload, download and manage your Resonite inventory and shared folders.
- **Worlds** — Discovery, live sessions, favorites and recently viewed worlds, and draggable 360° panoramas.
- **Discover** — Public item search across UniPocket and ResDex.
- **Mods** — Install, update and verify Resonite mods from the official manifest.
- **Activity** — Presence and contact log, plus the community events calendar.
- **Status** — Live platform stats, service uptime and Steam updates.
- **Task drawer** — The bottom-right status bar corner tracks uploads, downloads, inventory actions, mods, migrations and account sign-in with an overall progress trigger; open it for per-task ring progress, quick status (unread messages, online friends, storage, updates, connection) and recent history.
- **Desktop-native** — Notifications, tray, system keyring, command palette, CPU-rendered UI.
- **Personal** — Curated colour themes, three languages, multi-account switching, local-first storage, no telemetry.

## Run

Requirements: Rust 1.92+, a Wayland compositor or X11 desktop, fontconfig, ALSA
headers, a notification daemon, and an `xdg-desktop-portal` backend. CPUI renders
on the CPU, so no GPU or Vulkan driver is required. See
[Development and local data](docs/development.md) for details.

```sh
cargo run -p resonitex
cargo run -p resonitex -- --demo  # fictional local data, no network
```

## Not implemented

These are deliberate gaps rather than half-working features:

- Presence is limited to the status selected from the account menu. Resonitex
  publishes a `ChatClient` session so friends can see that status, and sends an
  offline/absent presence while **Invisible** is selected.
- No joining worlds from an invite (the session link can be copied).
- There is no rename, move, drag-and-drop, or multi-select yet in the inventory.
- Chat attachments are capped at 25 MiB; recorded voice messages are capped at
  10 MiB.
- Mod management does not yet support enable/disable toggles, drag-and-drop
  installation, or dependency resolution.

## License

MIT. See [LICENSE](LICENSE).

---

This project was developed by a large language model (LLM). No guarantee is made about code quality, correctness, security, maintainability, or fitness for any purpose. The software is provided "as is", and you use it at your own risk.
