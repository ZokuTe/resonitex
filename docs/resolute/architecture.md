# 架构与运行时

## 进程与组件

Resolute 只有 **一个 Rust 进程** 和一个 **主窗口 WebView**。错误场景会额外创建
一个 `error` 窗口并关闭主窗口。

```text
┌──────────────────────────── Tauri App ─────────────────────────────┐
│  main.rs                                                           │
│   ├─ 插件：dialog / fs / notification / process / shell / store    │
│   │        updater / deep-link / single-instance / window-state    │
│   │        log                                                     │
│   ├─ invoke handler：16 个 command                                 │
│   └─ managed state：Mutex<ModManager<'_>>                          │
│                                                                    │
│  WebView：Vue 3 + Vuetify + Pinia + Vue Router（hash history）     │
│   └─ invoke() ───────────────────────────────────────────────┐     │
│                                                              ▼     │
│  commands/* ──► Mutex<ModManager> ──► ResoluteDatabase /           │
│                                      Downloader / Deleter /        │
│                                      manifest::Client / discover   │
│                                                                    │
│  磁盘：app_data/resolute.db                                         │
│        app_config/.settings.dat（由 tauri-plugin-store 管理）       │
│        app_cache/resonite-mod-manifest.json                        │
│        app_log_dir/*.log                                           │
│        Resonite 安装目录/rml_mods、Libraries ...                     │
└────────────────────────────────────────────────────────────────────┘
```

没有额外的后端服务、数据库服务器、本地 HTTP 服务或 Resonite API 客户端。
唯一的网络访问是 `reqwest` 发出的 manifest/artifact 请求，以及 Tauri updater
访问 GitHub Releases；前端只通过 `invoke` 和 Tauri 插件 IPC 访问外部能力。

## 启动时序

### 1. CLI 解析

`crates/tauri-app/src/main.rs` 在创建 Tauri App 前用 `clap` 解析：

```rust
struct Cli {
    open_url: Option<Url>, // resolute://<path>
}
```

`#[command(version)]` 提供 `--version`；没有子命令或其他业务参数。
`open_url` 作为位置参数传入 `setup()`。

### 2. Tauri Builder 插件注册

按以下顺序注册：

| 插件 | 用途 |
| --- | --- |
| `tauri_plugin_dialog` | 选择目录/文件、`ask`、`message` |
| `tauri_plugin_fs` | 前端 `exists` 检查 Resonite 可执行文件 |
| `tauri_plugin_notification` | 原生通知 |
| `tauri_plugin_process` | `relaunch()` 重启应用 |
| `tauri_plugin_shell` | 打开外部链接 |
| `tauri_plugin_updater` | 检查/下载/安装应用更新 |
| `tauri_plugin_store` | `.settings.dat` 持久化 |
| `tauri_plugin_deep_link` | 注册和接收 `resolute://` |
| `tauri_plugin_single_instance` | 单实例；新实例参数转交已有实例 |
| `tauri_plugin_window_state` | 保存/恢复 POSITION、SIZE、MAXIMIZED |
| `tauri_plugin_log` | 日志输出到 stdout / WebView / 日志目录 |

`tauri_plugin_window_state` 的 flags 精确为：

```rust
StateFlags::POSITION | StateFlags::SIZE | StateFlags::MAXIMIZED
```

### 3. 窗口创建与 `setup`

`tauri.conf.json` 定义主窗口：

- `title = "Resolute"`
- `visible = false`（等前端挂载后调用 `show_window` 才显示，避免白屏闪烁）
- `minWidth = 900`，`minHeight = 600`
- `dragDropEnabled = true`
- 未显式指定 `label`，Tauri 默认 label 为 `main`

`setup(url)`：

1. 获取 `main` 窗口。
2. 注册 `WindowEvent::Resized` 回调，在 Windows 上 `thread::sleep(5ns)` 作为
   窗口缩放性能的 workaround。
3. debug 构建：给窗口标题追加 ` (debug)`，并 `open_devtools()`。
4. 克隆 `AppHandle`，在 Tauri 异步运行时中 `spawn(init(&handle))`。
5. 若 CLI 传入了 `open_url` 且初始化成功，调用 `window.open_url(&url)`。
6. 初始化失败则调用 `build_error_window`。

### 4. `init` 初始化

`init(app)` 的步骤：

1. 记录应用版本、debug 标记、OS/ARCH、Tauri 版本。
2. `create_app_dirs(app)`：并发创建 `app_data_dir`、`app_config_dir`、
   `app_cache_dir`；`AlreadyExists` 被忽略，其他错误只记录警告。
3. 后台 `spawn(autodiscover_resonite_path)`：如果 `.settings.dat` 里没有
   `resonitePath`，阻塞调用 `discover::resonite(None)`；找到则写入设置，并尝试
   更新已注册的 `Mutex<ModManager>` 的 `base_dest`。
4. `spawn_blocking` 初始化核心：
   - `app_data_dir()/resolute.db` 打开或创建数据库（会执行迁移）。
   - 从设置读取 `resonitePath`（缺失时为空字符串）。
   - `build_http_client(&handle)` 创建 `reqwest::Client`。
   - `ModManager::new(db, resonite_path, http_client)`。
   - `handle.manage(Mutex::new(manager))`。
5. 注册 `resolute` deep link scheme；已注册则只记录日志。
6. 记录 `Resolute initialized`。

注意：步骤 3 与 4 是并发启动的，存在时序窗口；详见 [analysis.md](analysis.md)。

### 5. 前端显示

Vue 入口 `ui/src/main.js` 先调用 `useApp().init()` 获取应用信息，再创建路由、
Pinia、Vuetify 并挂载 `AppWrapper`。`App.vue` 的 `<script setup>` 顶层执行
`await settings.init()`，挂载后 `setTimeout(() => invoke('show_window'), 50)`。
因此主窗口在配置加载、应用信息获取和 Vue 挂载完成后才可见。

## 主窗口与错误窗口

### 主窗口

- 正常运行时只有 `main` 窗口。
- 关闭主窗口即退出应用（没有托盘、后台常驻逻辑）。
- `show_window` command 调用 `window.show()`。
- 窗口状态由 `window-state` 插件恢复/保存位置、大小、最大化状态。

### 错误窗口

`build_error_window(app, err)`：

1. 把 `format!("{err:?}")` 拼进 `initialization_script`：
   `globalThis.error = \`...\`;`。
2. 创建 label 为 `error` 的窗口，加载 `error.html`，标题 `Resolute`，居中、
   不可调整大小、初始不可见。
3. 关闭主窗口。

错误页 `ui/src/ErrorApp.vue` 据此显示错误文本、复制按钮、`Relaunch`
（`plugin-process`）和 `View logs`（调用 `open_log_dir`）。错误窗口有独立的
capability 权限，只允许 log、process restart、shell open。

> 错误文本直接插入 JS 模板字符串，包含反引号/反斜杠时有注入或语法错误风险。

## 单实例与 Deep Link

### Single instance

`tauri-plugin-single-instance` 回调 `handle_single_instance(app, argv, cwd)`：

1. 记录 `argv` 和 `cwd`。
2. 用 `Cli::try_parse_from(argv)` 重新解析参数。
3. 如果解析出 `open_url`：
   - 调用 `app.open_url(&url)`，即请求主窗口导航。
   - 尝试获取 `main` 窗口并 `set_focus()`。
4. 如果没有 URL，仅记录日志，不在回调里显式聚焦主窗口。

### URL 导航

`Navigate` trait 实现了 `open_url` / `open_route`：

```rust
match url.scheme() {
    "resolute" => self.open_route(url.path()),
    scheme => bail!("Unknown URL scheme: {scheme}"),
}
```

`open_route` 取得主窗口当前 URL，把 fragment 设置为 route，再 `navigate()`。
因为前端使用 `createWebHashHistory()`，URL 形如 `http://.../#/mods/...`。
CLI 参数类型是 `Url`，clap 会拒绝非 URL 字符串。

deep link 注册在 `init` 中执行；启动参数中的 URL 在初始化完成后才打开。
非 `resolute` scheme 会报错。

## 网络与并发模型

### 线程/运行时

- Tauri 使用 Tokio 异步运行时。
- 数据库和文件扫描的阻塞部分使用 `tokio::task::block_in_place`；
  manifest 解析使用 `tokio::task::spawn_blocking`。
- Steam 目录发现使用 `spawn_blocking`。
- SHA-256 文件校验 command 使用 `spawn_blocking`。
- `ModManager` 以单个 `tokio::sync::Mutex<ModManager<'_>>` 注册到 Tauri
  managed state，每个 command 获取锁后执行。

### 请求串行化

所有 manager 操作（加载全部 Mod、安装、替换、卸载、发现、路径变更、HTTP
客户端变更）共享同一把 `Mutex`。因此：

- 一个耗时的下载会阻塞其他 command 的 manager 获取。
- 前端批量更新虽然用 `Promise.allSettled` 同时提交，但后端实际按获取锁的
  顺序串行执行。
- manifest 下载与解析在持锁期间完成。
- 设置 command `resonite_path_changed` / `connect_timeout_changed` 也会竞争
  同一把锁。

### HTTP 客户端

`build_http_client(app)`：

- 从设置读取 `connectTimeout`（`f32` 秒，默认 `10`）。
- `connect_timeout(Duration::from_secs_f32(connect_timeout))`。
- `user_agent`：`"{productName}/{version} ({OS})"`，例如 `Resolute/0.8.3 (linux)`。
- `use_rustls_tls()`。
- 没有全局响应超时、没有代理设置、没有重试策略。

## 数据存储与路径

### 应用目录

由 Tauri 的 path resolver 提供：

| 数据 | 位置 | 创建/管理 |
| --- | --- | --- |
| 数据库 | `app_data_dir/resolute.db` | `ResoluteDatabase::open`；目录由 `create_app_dirs` 创建 |
| 设置 | `app_config_dir/.settings.dat` | `tauri-plugin-store`（Rust 和前端 `LazyStore` 共用） |
| manifest 缓存 | `app_cache_dir/resonite-mod-manifest.json` | `manifest::Client::download` 写入；默认 TTL 6 小时 |
| 日志 | `app_log_dir/{package_name}.log` | `tauri-plugin-log`；读取时使用 `app.package_info().name` 拼文件名 |
| 主窗口状态 | window-state 插件管理 | `POSITION` / `SIZE` / `MAXIMIZED` |
| deep link | OS 注册 | `resolute` scheme |

debug 构建的 bundle identifier 会在 `generate_context!()` 后追加 `.debug`，
因此 debug 与 release 使用不同的 app data/config/cache 目录。窗口标题也带
`(debug)`。

### 日志

日志目标：stdout、WebView、LogDir。

- debug 构建：
  - `max_file_size = 1 MiB`
  - 全局默认级别，`rustls` 设为 `Debug`
- release 构建：
  - `rotation_strategy = RotationStrategy::KeepAll`
  - `max_file_size = 256 KiB`
  - 全局级别 `Debug`
  - `tao::platform_impl::platform::event_loop::runner` 降为 `Error`

`get_session_log` 读取日志目录中 `{app.package_info().name}.log`，从后向前
取到第一条以 `initializing` 结尾的行为止（包含该行），再按原顺序拼回。
它不读取旧轮转文件。

### 文件系统布局（Resonite 侧）

`base_dest` 是 Resonite 安装目录（例如 Steam 下
`steamapps/common/Resonite`）。Mod 文件按 manifest 的 `installLocation`
或默认规则放置：

```text
<Resonite>/
├── rml_mods/            默认 Mod 目录
├── rml_libs/            发现文件名时额外扫描的目录
├── rml_config/          UI“打开目录”菜单项
├── Libraries/           Plugins 分类默认安装位置
├── Logs/                UI“打开目录”菜单项
└── Resonite.exe / Resonite.x86_64
```

Artifact 写入的临时后缀：

- 下载中的文件：`<final>.new`
- 被替换的旧文件：`<final>.old`

安装时若目标文件已存在，先重命名为 `.old`，再把 `.new` 重命名为最终名，全部
finalize 成功后才删除 `.old`；失败时执行 `undo` 恢复。

## 本地状态归属

| 状态 | 归属 | 生命周期 |
| --- | --- | --- |
| Mod 索引（manifest） | 每次 `load_all_mods` 从缓存/网络重新读取 | 前端 Pinia `mods` |
| 已安装版本 | `resolute.db` 中 `ResoluteMod.installedVersion` | 持久化 |
| 未识别 Mod | 数据库 + 发现流程动态构建 | 持久化（发现时写入） |
| 用户设置 | `.settings.dat` | 持久化 |
| 当前操作状态 | Pinia `operations` / `loading` 等 | 进程内 |
| UI 列表分页/过滤/折叠 | 组件 ref（分页值持久化到设置） | 组件/设置 |
| 当前路由 | Vue Router hash history | 进程内 |
| 设置向导完成标记 | `.settings.dat` `setupGuideDone` | 持久化 |
| 自动发现标记 | `.settings.dat` `modsAutodiscovered2` | 持久化 |
| 窗口位置/大小 | window-state 插件 | 持久化 |
| 会话日志 | 日志文件 + 页面实时 `attachLogger` | 进程/文件 |

## 功能调用链路概览

```text
启动
  main → Tauri setup → init → DB/Manager → deep link
  Vue main → useApp.init → settings.init → App mounted → show_window
  App onMounted → UpdateDialog.checkForUpdate；首次运行显示 SetupGuideDialog

加载 Mod 索引
  ModsPage onMounted → AllModsPage.loadMods → Pinia.load
  → invoke('load_all_mods', { bypassCache }) → ModManager.get_all_mods
  → manifest download/retrieve → parse → load_manifest → mark_installed_mods
  → LoadedMods { mods, removed }

安装 / 更新 / 卸载
  ModInstaller/ModUpdater/ModUninstaller → Pinia.install/update/uninstall
  → invoke('install_mod_version' / 'replace_mod_version' / 'uninstall_mod')
  → Mutex<ModManager> → 校验路径 → Downloader / Deleter → 写 DB
  → 前端更新 installedVersion → 通知

发现
  InstalledModsPage → Pinia.discover → invoke('discover_installed_mods')
  → ModManager.discover_installed_mods → get_all_mods(false)
  → discover::mods(base, all) → 写 DB → 返回 ResoluteModMap
```

## 与典型 Tauri 应用不同的点

- 业务逻辑主要放在可单独复用的 `crates/resolute` 库中，而非全部写在 command 中。
- API command 接受完整 `ResoluteMod`/`ModVersion` JSON 对象，而不是只传 ID。
- 数据库是 redb-backed 的 `native_db`，不是 SQL。
- 前端不使用 TypeScript，所有数据结构和响应都是无类型 JS 对象，靠近似 JSDoc。
- UI 没有 i18n 层，所有文案硬编码英文。
- 没有后端定时任务或后台监控；所有操作均由用户触发或前端挂载触发。
