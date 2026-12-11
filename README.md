# Resonitex

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

A quiet desktop companion for [Resonite](https://resonite.com): contacts, private
notes, text messages, voice clips, desktop notifications, and your personal
inventory in one window.

![Chat view](docs/chat.png)

*Screenshot from `--demo`; every name, world, and message is fictional.*

## Run

Requirements: Rust 1.92+, a Wayland compositor, Vulkan, fontconfig, ALSA headers,
a notification daemon, and an `xdg-desktop-portal` backend. See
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
- Inventory uploads are capped at 25 MiB and are not attached to chat messages;
  received object and voice messages are rendered, but the composer is text-only.
- One signed-in account at a time.
- Wayland only. X11 support is disabled at build time.

## Credits

- Resonite and its API are by Yellow Dog Man Studios. Resonitex is unofficial and
  not affiliated with them.
- Protocol details were cross-checked against the community
  [resonitepy](https://github.com/brodokk/resonitepy),
  [ReCon](https://github.com/Nutcake/ReCon), and
  [ResoNet-Lib](https://github.com/Reso-Net/ResoNet-Lib).
- Inventory upload wrappers and the BRSON encoding approach are adapted from
  [Cyberia](https://git.gay/zutyosh/Cyberia) (MIT, Copyright (c) 2026 Zutyo.sh).
- [Lucide](https://lucide.dev) icons (ISC), [GPUI](https://github.com/zed-industries/zed)
  (Apache-2.0), Sarasa Gothic (SIL OFL, system font).

## License

MIT. See [LICENSE](LICENSE).

---

This project was developed by a large language model (LLM) with no human participation in the implementation. It has not been reviewed, tested, or validated by a human. No guarantee is made about code quality, correctness, security, maintainability, or fitness for any purpose. The software is provided "as is", and you use it at your own risk.
