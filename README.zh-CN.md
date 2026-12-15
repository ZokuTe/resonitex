# Resonitex

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

为 [Resonite](https://resonite.com) 打造的安静桌面伴侣：联系人、私密备注、文字消息、语音片段、桌面通知、个人库存和 Resonite Mod 管理，都放在同一个窗口里。

![聊天界面](docs/chat.png)

*截图来自 `--demo`；对话与联系人数据为虚构。发现页包含少量公开示例物品。*

## 运行

环境要求：Rust 1.92+、Wayland 合成器、Vulkan、fontconfig、ALSA 头文件、通知守护进程，以及 `xdg-desktop-portal` 后端。详情见 [开发与本地数据](docs/development.md)。

```sh
cargo run -p resonitex
cargo run -p resonitex -- --demo  # 使用虚构的本地数据，不联网
```

## 尚未实现

这些是有意保留的功能空缺，而不是半成品：

- 在线状态仅限于账户菜单中选择的状态。Resonitex 会发布一个 `ChatClient` 会话，让好友看到该状态；选择 **隐身** 时会发送离线/离开状态。
- 不能从邀请直接加入世界（可以复制会话链接）。
- 库存暂不支持重命名、移动、拖拽或多选。
- 聊天附件限制为 25 MiB；录制的语音消息限制为 10 MiB。
- Mod 管理暂不支持启用/禁用、拖拽安装、依赖解析，或 RML/Harmony 版本提示。
- 同一时间只能登录一个账户。
- 仅支持 Wayland。X11 支持在构建时被禁用。

## 许可证

MIT。见 [LICENSE](LICENSE)。

---

本项目由大型语言模型（LLM）开发。不对代码质量、正确性、安全性、可维护性或任何用途的适用性作任何保证。软件按“原样”提供，使用风险由你自行承担。
