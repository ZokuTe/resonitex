# Resonitex

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

为 [Resonite](https://resonite.com) 打造的安静桌面伴侣：联系人、私密备注、文字消息、语音片段、桌面通知和个人库存，都放在同一个窗口里。

![聊天界面](docs/chat.png)

*截图来自 `--demo`；所有姓名、世界和消息均为虚构。*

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
- 库存上传限制为 25 MiB，且不能附加到聊天消息；收到的物品和语音消息可以渲染，但输入框只支持文字。
- 同一时间只能登录一个账户。
- 仅支持 Wayland。X11 支持在构建时被禁用。

## 致谢

- Resonite 及其 API 由 Yellow Dog Man Studios 开发。Resonitex 是非官方项目，与其没有关联。
- 协议细节参考了社区项目 [resonitepy](https://github.com/brodokk/resonitepy)、[ReCon](https://github.com/Nutcake/ReCon) 和 [ResoNet-Lib](https://github.com/Reso-Net/ResoNet-Lib)。
- 库存上传封装和 BRSON 编码方式改编自 [Cyberia](https://git.gay/zutyosh/Cyberia)（MIT，Copyright (c) 2026 Zutyo.sh）。
- [Lucide](https://lucide.dev) 图标（ISC）、[GPUI](https://github.com/zed-industries/zed)（Apache-2.0）、Sarasa Gothic（SIL OFL，系统字体）。

## 许可证

MIT。见 [LICENSE](LICENSE)。

---

本项目由大型语言模型（LLM）开发，实现过程中没有人类参与。它未经人工审查、测试或验证。不对代码质量、正确性、安全性、可维护性或任何用途的适用性作任何保证。软件按“原样”提供，使用风险由你自行承担。
