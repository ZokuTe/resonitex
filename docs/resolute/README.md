# Resolute 拆解文档

对 [Gawdl3y/Resolute](https://github.com/Gawdl3y/Resolute) 的完整逆向梳理：
功能、架构、数据格式、后端 API、Tauri 命令、Vue 前端、构建发布和实现细节。

> 本文档是静态分析记录，不是 Resolute 的官方文档，也不复制其代码。
> 快照：`ac79045d50581832323adadded9d2d1f90e19419`（2025-03-05，`main`）。
> Resolute 应用代码为 GPL-3.0-or-later，`crates/resolute` 库为
> LGPL-3.0-or-later；Resonitex 本身仍为 MIT。

## 一句话

Resolute 是 **Resonite 的 Mod 管理器 GUI**：Tauri 2 壳 + Rust 业务库
（`crates/resolute`）+ Vue 3 / Vuetify 单页前端的跨平台桌面应用。它从
[Resonite Mod Manifest](https://github.com/resonite-modding-group/resonite-mod-manifest)
读取索引，下载、校验、安装、替换、卸载 Mod，并把已安装状态写入本地数据库。

它不是 Resonite 客户端，不需要 Resonite 账号，也不使用 Resonite API token。

## 版本与许可证

| 项目 | 值 |
| --- | --- |
| GitHub | `https://github.com/Gawdl3y/Resolute` |
| 应用版本 | `0.8.3`（`package.json`、`tauri.conf.json`、`resonite-app`） |
| 库版本 | `0.7.0`（`crates/resolute`，独立版本号） |
| 分析快照 | `ac79045` — `Use upsert for storing mods` |
| 应用许可证 | GPL-3.0-or-later |
| 库许可证 | LGPL-3.0-or-later |
| 主要技术 | Tauri 2.3、Rust 2021、Tokio、Vue 3.5、Vuetify 3.7、Pinia 3、Vue Router 4、Vite 6 |
| 平台 | Linux x86_64、Windows x86_64、macOS universal（CI 构建矩阵） |
| 数据存储 | `native_db` 0.8 + `redb` 2.4（嵌入式键值库，不是 SQLite） |
| 更新机制 | `tauri-plugin-updater`，GitHub Releases `latest.json` |
| 测试 | 无单元测试/端到端测试；CI 只跑 lint、格式检查、构建 |

## 功能总览

### 已实现

- Manifest 下载、磁盘缓存（默认 6 小时过期）、自定义 URL、JSON 解析
- Mod 列表：全部索引 / 已安装，按分类分组，搜索、分页、过滤
- Mod 详情：版本选择、标签、作者、官网/源码/发布页链接、Artifact 表、依赖/冲突表
- 安装、重装、升级、降级、卸载
- 批量“全部更新”
- 已安装 Mod 发现：SHA-256 精确匹配 + 文件名兜底 + 未识别 Mod 记录
- 未识别 Mod 的记录、显示、卸载
- 外部安装的 Mod 被重新识别并合并到已知 Mod
- 自动发现 Steam 中的 Resonite 安装目录
- 手动选择 Resonite 目录、目录存在性检查、打开各个游戏目录
- 首次启动设置向导（Resonite 路径、RML/Harmony 安装、Steam 启动项）
- Mod 作者工具：SHA-256 文件校验（文件选择或拖放）
- 应用内日志控制台（当前会话日志 + 实时日志）
- 设置持久化（`.settings.dat`）
- 系统浅色/深色主题跟随或手动选择
- 原生系统通知，失败时退回对话框
- 自动更新检查、Markdown 更新日志、下载安装并重启
- 单实例、`resolute://` deep link
- 窗口位置/大小/最大化状态恢复

### 规划中，尚未实现

来源：README 的 “Planned” 列表，代码中也找不到对应实现。

- Mod 禁用/重新启用（只存在 `.disabled` 文件名识别片段，没有启用/禁用操作）
- 拖放 Mod 文件直接安装（拖放目前只用于作者工具的 SHA-256）
- ResoniteModLoader / Harmony 缺失或过旧提示（设置向导只提供安装按钮）
- 已弃用 Mod / 平台不匹配的警告（UI 只做标记和隐藏）
- 依赖解析：自动安装依赖、冲突警告（目前只展示依赖/冲突表）
- CLI（只有 `--version`、帮助和可选 `resolute://` 参数）

## 仓库结构

```text
Resolute/
├── Cargo.toml                      Rust workspace（resolute + tauri-app）
├── package.json                    Vue 前端依赖与脚本
├── vite.config.js                  Vite 配置（root=ui，端口 1420）
├── crates/
│   ├── resolute/                   可复用业务库（LGPL-3.0）
│   │   ├── src/
│   │   │   ├── lib.rs              模块导出与严格 lint
│   │   │   ├── error.rs            Error / Result
│   │   │   ├── db.rs               native_db / redb 封装
│   │   │   ├── manifest.rs         Manifest 客户端与 JSON 模型
│   │   │   ├── discover.rs         Steam/游戏目录和已安装 Mod 发现
│   │   │   ├── models/v1.rs        旧版数据库模型
│   │   │   ├── models/v2.rs        当前模型与 manifest 转换
│   │   │   └── manager/
│   │   │       ├── mod.rs          ModManager 主入口
│   │   │       ├── artifacts.rs    Artifact 错误类型
│   │   │       ├── download.rs     下载、校验、回滚
│   │   │       └── delete.rs       删除与版本差异清理
│   │   └── Cargo.toml
│   └── tauri-app/                  Tauri 后端（GPL-3.0）
│       ├── src/
│       │   ├── main.rs             生命周期、插件、初始化、deep link
│       │   ├── settings.rs         .settings.dat 读写
│       │   └── commands/           Tauri command 实现
│       ├── capabilities/           主窗口/错误窗口权限
│       ├── tauri.conf.json         窗口、CSP、bundle、updater
│       └── build.rs
├── ui/
│   ├── index.html                  主页面
│   ├── error.html                  初始化错误页
│   └── src/
│       ├── main.js                 Vue/Pinia/Router/Vuetify 启动
│       ├── App.vue                 主题、更新弹窗、设置向导
│       ├── AppWrapper.vue          Suspense 包装
│       ├── error.js / ErrorApp.vue 初始化失败界面
│       ├── composables/            app/settings/notifications
│       ├── stores/mods.js          Pinia Mod store
│       ├── structs/mod.js          ResoluteMod/ModVersion/ModArtifact 类
│       ├── components/             侧栏、头部、对话框、页面、Mod 组件、设置控件
│       ├── styles/global.css       全局样式与 ResoGrad 动画
│       └── util.js                 Markdown/HTML/选择禁用工具
├── .github/workflows/
│   ├── test.yml                    Clippy + ESLint + Prettier + 构建
│   ├── build-tauri-app.yml         可复用跨平台构建
│   └── release.yml                 tag 触发 changelog 和草稿发布
└── docs/                           本目录
```

## 文档地图

| 文件 | 内容 |
| --- | --- |
| [architecture.md](architecture.md) | 进程、线程、启动流程、路径、数据流、状态存储 |
| [backend-library.md](backend-library.md) | `crates/resolute` 每个模块/API 的实现方式 |
| [data-model.md](data-model.md) | Manifest JSON、v1/v2 模型、数据库、Artifact 路径规则 |
| [tauri-app.md](tauri-app.md) | Tauri 配置、插件、权限、命令表、初始化、错误窗口 |
| [frontend.md](frontend.md) | Vue 启动、路由、Pinia、composables、工具函数、Ref 类 |
| [ui-components.md](ui-components.md) | 每个页面、对话框、设置控件、Mod 组件的交互细节 |
| [features.md](features.md) | 每个用户功能的完整操作链路与失败行为 |
| [build-and-release.md](build-and-release.md) | 本地构建、lint、CI、发布、更新签名 |
| [source-map.md](source-map.md) | 全部源码/配置文件逐文件索引 |
| [analysis.md](analysis.md) | 实现观察、边界条件、潜在缺陷、与 Resonitex 的关系 |

## 核心数据流（先看这张）

```text
Vue 页面 / Pinia store
        │  invoke('command', payload)
        ▼
Tauri command（crates/tauri-app/src/commands/*）
        │  State<Mutex<ModManager<'_>>>
        ▼
ModManager（crates/resolute/src/manager/mod.rs）
  ├── manifest::Client ──► HTTP ──► manifest.json ──► ModsPage
  ├── ResoluteDatabase ──► native_db/redb ──► resolute.db
  ├── Downloader ──► HTTP 流式下载 → 临时 .new → SHA-256 → .old 备份 → final
  ├── Deleter ──► 删除旧版本 / 版本差异文件
  └── discover ──► Steam 目录 + rml_mods/rml_libs 扫描
        │
        ▼
Resonite 安装目录（rml_mods、Libraries 等）
```

## 关键边界

- Resolute 管理的是 **文件系统上的 Mod 文件**，不是 Resonite 世界/物品/社交数据。
- Mod 状态来自 **manifest + 本地数据库 + 文件系统发现**，没有远程账户同步。
- 下载的完整性只靠 **SHA-256**，不校验发布者签名。
- 所有后端操作通过 `Mutex<ModManager>` 串行化，前端“并行”操作实际上排队执行。
- 应用更新和 Mod 更新是两套独立机制：应用走 Tauri updater，Mod 走 manifest。
- 没有配置界面之外的隐藏 CLI 功能；`--open-url` 是 clap 的位置参数。
