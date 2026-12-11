# Resonitex

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

[Resonite](https://resonite.com) のための静かなデスクトップコンパニオン。連絡先、非公開メモ、テキストメッセージ、ボイスクリップ、デスクトップ通知、個人インベントリを 1 つのウィンドウにまとめます。

![チャット画面](docs/chat.png)

*スクリーンショットは `--demo` によるもの。登場する名前、ワールド、メッセージはすべて架空です。*

## 実行

必要環境: Rust 1.92+、Wayland コンポジタ、Vulkan、fontconfig、ALSA ヘッダー、通知デーモン、`xdg-desktop-portal` バックエンド。詳細は [開発とローカルデータ](docs/development.md) を参照してください。

```sh
cargo run -p resonitex
cargo run -p resonitex -- --demo  # 架空のローカルデータを使用し、ネットワークには接続しません
```

## 未実装

これらは意図的に残している機能の不足で、中途半端な実装ではありません：

- オンライン状態はアカウントメニューで選んだ状態に限定されます。Resonitex は `ChatClient` セッションを公開して友だちがその状態を見られるようにし、**オフライン表示** を選ぶとオフライン/離席として送信します。
- 招待からワールドに参加することはできません（セッションリンクはコピーできます）。
- インベントリにはまだ名前変更、移動、ドラッグ＆ドロップ、複数選択がありません。
- インベントリアップロードは 25 MiB までで、チャットメッセージには添付できません。受信したオブジェクトとボイスメッセージは表示されますが、コンポーザはテキストのみです。
- 同時にサインインできるアカウントは 1 つだけです。
- Wayland 専用です。X11 サポートはビルド時に無効化されています。

## クレジット

- Resonite とその API は Yellow Dog Man Studios によるものです。Resonitex は非公式であり、同社とは関係ありません。
- プロトコルの詳細はコミュニティプロジェクト [resonitepy](https://github.com/brodokk/resonitepy)、[ReCon](https://github.com/Nutcake/ReCon)、[ResoNet-Lib](https://github.com/Reso-Net/ResoNet-Lib) を参考にしました。
- インベントリアップロード用のラッパーと BRSON エンコード手法は [Cyberia](https://git.gay/zutyosh/Cyberia)（MIT、Copyright (c) 2026 Zutyo.sh）を基にしています。
- [Lucide](https://lucide.dev) アイコン（ISC）、[GPUI](https://github.com/zed-industries/zed)（Apache-2.0）、Sarasa Gothic（SIL OFL、システムフォント）。

## ライセンス

MIT。[LICENSE](LICENSE) を参照してください。

---

本プロジェクトは大規模言語モデル（LLM）によって開発され、実装に人間は参加していません。人によるレビュー、テスト、検証は行われていません。コードの品質、正確性、セキュリティ、保守性、特定目的への適合性について、いかなる保証も行いません。ソフトウェアは「現状のまま」提供され、使用は自己責任でお願いします。
