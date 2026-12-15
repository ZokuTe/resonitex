# Tauri 应用层 `crates/tauri-app`

## Cargo 与构建脚本

`crates/tauri-app/Cargo.toml`：

- 包名 `resolute-app`，版本 `0.8.3`，GPL-3.0-or-later，edition 2021。
- build-dependency：`tauri-build = 2.0`。
- 依赖：`resolute`（path）、`tokio`（full）、`serde`、`serde_json`、
  `anyhow`、`clap 4.5`（derive）、`url`、`log`、`sha2`、`itertools`、
  `path-clean`、`opener`、`reqwest 0.12`（rustls + http2 + 压缩格式）、
  `tauri 2.3`，以及 Tauri 插件：
  - `tauri-plugin-deep-link 2.2`
  - `tauri-plugin-dialog 2.2`
  - `tauri-plugin-fs 2.2`
  - `tauri-plugin-notification 2.2`
  - `tauri-plugin-process 2.2`
  - `tauri-plugin-shell 2.2`
  - `tauri-plugin-updater 2.5`
  - `tauri-plugin-log 2.2`
  - `tauri-plugin-single-instance 2.2`
  - `tauri-plugin-window-state 2.2`
  - `tauri-plugin-store 2.2`
- feature `custom-protocol = ["tauri/custom-protocol"]`（注释强调生产构建需要，
  不要删除）。
- `build.rs` 只有 `tauri_build::build()`。

reqwest 关闭默认 feature，显式启用 `stream`、`rustls-tls`、`http2`、
`charset`、`gzip`、`brotli`、`zstd`、`deflate`。manifest 下载和 artifact
下载共享这个 TLS/压缩能力。

## `tauri.conf.json`

### 标识与构建

```json
{
  "identifier": "dev.gawdl3y.resolute",
  "productName": "Resolute",
  "version": "0.8.3",
  "build": {
    "beforeDevCommand": "npm run dev",
    "beforeBuildCommand": "npm run build",
    "devUrl": "http://localhost:1420",
    "frontendDist": "../../ui/dist"
  }
}
```

debug 构建会在 `generate_context!()` 后把 identifier 追加 `.debug`，使 debug
和 release 数据目录分离。`beforeDevCommand` / `beforeBuildCommand` 由 Tauri
CLI 调用来启动 Vite 或构建 `ui/dist`。

### 窗口

```json
"windows": [{
  "title": "Resolute",
  "visible": false,
  "minWidth": 900,
  "minHeight": 600,
  "dragDropEnabled": true
}]
```

- 没有配置显式 label，Tauri 默认使用 `main`。
- `visible: false` 与前端 mount 后 `invoke('show_window')` 配合。
- 最小尺寸 900×600。
- 允许窗口级拖放；作者工具页面监听 `tauri://drag-*` 事件。
- 没有配置无边框、透明、置顶、托盘等。

### 安全与 CSP

```text
default-src 'self';
connect-src 'self' ipc.localhost ipc://localhost;
style-src 'self' 'nonce-cEStTGt8qsTHCwfCKZ5ecUbba33gWfrY';
img-src *
```

- 脚本没有在 CSP 中显式放宽，依赖 Tauri 默认注入/self。
- `connect-src` 只允许 self 与 IPC；前端不能直接 fetch 外部 API，外部网络
  都通过 Rust 侧完成。
- `style-src` 使用静态 nonce；Vuetify 初始化时也设置同一个 `cspNonce`。
- `img-src *` 允许加载任意作者头像/图标 URL。
- `tauri.conf.json` 的 `app.security.csp` 和 `ui/src/main.js` 的 `cspNonce`
  必须保持一致。

### Bundle

```json
"bundle": {
  "active": true,
  "targets": "all",
  "icon": [
    "icons/32x32.png",
    "icons/128x128.png",
    "icons/128x128@2x.png",
    "icons/icon.icns",
    "icons/icon.ico"
  ]
}
```

`targets: "all"` 由 Tauri 根据平台决定实际产物；CI 构建会在 Linux 生成
AppImage/DEB/RPM，Windows 生成 NSIS 安装包等，macOS 生成通用包。

### Deep Link

```json
"deep-link": {
  "desktop": { "schemes": ["resolute"] },
  "mobile": []
}
```

### Updater

```json
"updater": {
  "pubkey": "<base64 minisign public key>",
  "endpoints": [
    "https://github.com/Gawdl3y/Resolute/releases/latest/download/latest.json"
  ]
}
```

`pubkey` 的 base64 解码内容为 minisign 公钥注释 + 公钥行，用于校验下载的更新
签名。更新检查由前端 `UpdateDialog` 在挂载时调用。

## Capabilities

### 主窗口 `main-capability`

作用于窗口 `main`，权限：

```text
core:event:allow-listen
core:event:allow-unlisten
core:path:allow-join
deep-link:default
dialog:allow-ask
dialog:allow-message
dialog:allow-open
fs:allow-exists
log:default
notification:default
process:allow-restart
shell:allow-open
store:allow-load
store:allow-entries
store:allow-set
store:allow-delete
store:allow-save
updater:default
```

对应前端实际使用：

- `plugin-log` 的 `attachConsole`/`attachLogger`/`info`/`error`
- `plugin-dialog` 的 `ask`、`message`、`open`
- `plugin-fs` 的 `exists`
- `plugin-process` 的 `relaunch`
- `plugin-store` 的 `LazyStore`（load/entries/set/delete/save）
- `plugin-notification` 的权限/发送
- `plugin-updater` 的 check/downloadAndInstall
- `core:path:join`

注意：主窗口没有 `shell:allow-open` 之外的自定义 shell execute 权限；外部链接
通过 `<a target="_blank">`/shell open 处理；没有任意 `fs:read/write` 权限。

### 错误窗口 `error-capability`

作用于窗口 `error`，权限：

```text
log:default
process:allow-restart
shell:allow-open
```

`ErrorApp` 只用 `open_log_dir`（Rust command，不经过前端 fs 权限）、
`relaunch` 和链接。

### 自动生成的 schema

`crates/tauri-app/gen/schemas/*.json` 是 Tauri 生成的 ACL/plugin capability
schema，不是手写业务代码；包含 desktop/linux/windows 桌面 schema、ACL
manifests、capabilities 和 plugin manifests。它们体积大，适合由 tauri-build
重新生成，不应手工维护。

## `main.rs` 详解

### Lint 与入口属性

- `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`：release
  Windows 不弹出控制台窗口。
- 与库 crate 类似的 crate 级严格 lint（pedantic、unwrap_used、print 禁用等）。
- `mod commands; mod settings;`。

### CLI

```rust
#[derive(Debug, Parser)]
#[command(version)]
struct Cli {
    /// Resolute URL (resolute://<path>) to open
    #[arg()]
    open_url: Option<Url>,
}
```

clap 生成 `--help`/`--version`。位置参数是 `Url`。没有显式 `--open-url` 选项；
文档注释写的是“Resolute URL to open”，实际就是第一个位置参数。

### 插件注册顺序与配置

```rust
tauri::Builder::default()
    .plugin(dialog)
    .plugin(fs)
    .plugin(notification)
    .plugin(process)
    .plugin(shell)
    .plugin(updater Builder::new().build())
    .plugin(store Builder::default().build())
    .plugin(deep_link)
    .plugin(single_instance(handle_single_instance))
    .plugin(window_state flags ...)
    .plugin(log ...)
    .invoke_handler(generate_handler![16 commands])
    .setup(setup(cli.open_url))
    .run(context)
```

`setup` 是 `setup(url)` 返回的闭包；`run` 在 debug 下修改 context identifier。

### 初始化错误处理

- `init` 失败 → `build_error_window`。
- `build_error_window` 把 `format!("{err:?}")` 注入错误窗口的
  `initialization_script`，创建 `error` 窗口，关闭 `main` 窗口。
- 如果错误窗口自身创建失败，直接 `expect` panic。

### `setup`

见 [architecture.md](architecture.md#启动时序)。额外细节：

- Windows resize workaround 使用 `std::thread::sleep(Duration::from_nanos(5))`；
  绑定到 `window.on_window_event` 闭包。
- debug 窗口打开 devtools 并修改标题。
- `init` 结束后才处理 CLI URL；如果 URL 打开失败只记录 error。

### `create_app_dirs`

同时创建：

```rust
app_data_dir()
app_config_dir()
app_cache_dir()
```

使用 `tokio::join!` 并发 `fs::create_dir`；`AlreadyExists` 视为成功；其他错误
拼成逗号分隔字符串返回。它不创建 `app_log_dir`（日志插件自行处理）。

### `autodiscover_resonite_path`

- 读取 `resonitePath`；只要 `get::<String>` 返回 `Some`（包括空字符串）就认为
  已配置，不运行自动发现。
- 未配置时 `spawn_blocking(discover::resonite(None))`。
- 发现成功：`settings::set("resonitePath", path)`；若 `Mutex<ModManager>` 已
  注册，则加锁更新 `set_base_dest`。
- 发现不到：只记录 info。
- 任何错误返回 `anyhow::Error`，由外层 spawn 记录 warn。

### 单实例回调

`handle_single_instance` 只处理 URL：

- 解析 argv 失败记录 error 返回。
- 无 `open_url` 直接返回。
- 有 URL 则 `app.open_url(&url)`，再尝试聚焦 `main` 窗口。

### `Navigate`

trait 为 `WebviewWindow` 与 `AppHandle` 实现：

- `open_url(url)`：只接受 scheme `resolute`，其他 `bail!("Unknown URL scheme: {scheme}")`。
- `open_route(route)`：
  - 对窗口：取得当前 URL，`set_fragment(Some(route))`，`navigate(url)`。
  - 对 AppHandle：取 `main` 窗口后调用窗口实现。
- 未做 route 白名单或解析，直接进入 hash fragment。

### HTTP 客户端构造

`build_http_client(app)`：

- `connectTimeout` 从 settings 读取，`Option<f32>`，默认 `10f32`。
- 转 `Duration::from_secs_f32`，负值/NaN 可能在 runtime 行为异常（未校验）。
- User-Agent：`{productName}/{version} ({std::env::consts::OS})`。
  取不到 productName/version 返回 anyhow error。
- `use_rustls_tls()`。
- build 失败返回上下文错误。

### Manifest 配置构造

`build_manifest_config(app)`：

1. `manifest::Config::default()`（默认 URL、6h TTL）。
2. 设置 `cache_file_path = app_cache_dir/resonite-mod-manifest.json`。
3. 读取 `manifestUrl`；若 Some，调用 `config.set_remote_url`。
4. 返回 `Result<Config, String>`，错误以字符串回传给前端 command。

没有给 `manifestUrl` 做 trim、scheme 限制（任何可解析 URL 都接受）；没有单独
设置 `cache_stale_after`。

## Settings 辅助模块

`src/settings.rs` 提供：

```rust
get<T: DeserializeOwned>(app, setting: &str) -> Result<Option<T>>
require<T: DeserializeOwned>(app, setting: &str) -> Result<T>
set<T: Serialize>(app, setting: &str, value: T) -> Result<()>
```

- 存储通过 `app.store(".settings.dat")`，错误带上下文并记录 `error!`。
- `get`：`store.get(setting)` 为 Some 时 `serde_json::from_value`。
- `require`：None 时 `anyhow!("Setting not configured: ...")`。
- `set`：`serde_json::to_value` → `store.set` → `store.save()`。
- 每次调用都重新获取 store handle；前端和后端共享同一个 store 文件，但后端
  不会监听前端变更事件，只在 command 调用时读取最新值。

## Tauri Commands 全表

共 16 个，注册顺序：manager 5、discover 2、system 7、settings 2。

### Manager

| Command | 参数（JS → Rust） | 返回 | 实现细节 |
| --- | --- | --- | --- |
| `load_all_mods` | `bypassCache: bool` | `LoadedMods` | 获取 manager 锁；`get_all_mods(build_manifest_config, bypass_cache)`；错误格式化 `"Unable to get all mods from manager: {err}"` |
| `load_installed_mods` | 无 | `LoadedMods` | `get_installed_mods()`；错误格式化 `"Unable to get installed mods from manager: ..."` |
| `install_mod_version` | `rmod: ResoluteMod`, `version: ModVersion` | `()` | 加锁；`settings::require("resonitePath")`；`set_base_dest`；`manager.install_mod(&rmod, version.semver.to_string(), |_,_| {})`；日志安装成功/失败 |
| `replace_mod_version` | `rmod: ResoluteMod`, `version: ModVersion` | `()` | 加锁；更新 base_dest；要求 `rmod.installed_version` 存在；`update_mod(...)`；日志替换 |
| `uninstall_mod` | `rmod: ResoluteMod` | `()` | 加锁；更新 base_dest；要求 installed_version 存在；`uninstall_mod(&rmod)`；日志 |

注意：

- 三个写操作都会在 command 中重新读取 `resonitePath` 并更新 manager 的
  base_dest，防止设置变化后使用旧路径。
- 所有 progress 回调都是 `|_, _| {}`；安装下载没有进度 UI。
- `ResoluteMod` 由前端完整发来；Rust 端不重新从 manifest 查该对象。

### Discover

| Command | 参数 | 返回 | 实现细节 |
| --- | --- | --- | --- |
| `discover_resonite_path` | 无 | `Option<String>` | `spawn_blocking(discover::resonite(None))`；路径转 `&str` 再 owned；失败记录 error；不保存设置（保存由前端确认后做） |
| `discover_installed_mods` | 无 | `ResoluteModMap` | 加锁；更新 base_dest；`manager.discover_installed_mods(build_manifest_config)`；错误格式化 |

### System

| Command | 参数 | 返回 | 实现细节 |
| --- | --- | --- | --- |
| `show_window` | 无（注入 `Window`） | `()` | `window.show()`；错误格式化 |
| `get_app_info` | 无（注入 `AppHandle`） | `AppInfo` | 返回 product name、identifier、version、`tauri::VERSION`、`cfg!(debug_assertions)` |
| `verify_resonite_path` | 无 | `bool` | `settings::require("resonitePath")` 后 `tokio::fs::try_exists` |
| `hash_file` | `path: String` | `String` | 先 `fs::metadata`；必须是文件，目录报错；`spawn_blocking` 流式 SHA-256；返回小写十六进制 |
| `get_session_log` | 无 | `String` | 读 `app_log_dir/{package_info.name}.log`；从后往前取到最近一条以 `initializing` 结尾的行（包含）；反转续行后按原顺序拼接；读失败返回错误字符串 |
| `open_resonite_dir` | `child: Option<PathBuf>` | `()` | 拼 `resonite_path/child`（child 前导 `/` strip），`clean()` 后校验 `starts_with(resonite_path)`；`create_dir_all` 确保存在；`opener::open` 打开；无 child 打开 Resonite 根目录 |
| `open_log_dir` | 无 | `()` | 取 `app_log_dir` 后 `opener::open` |

`AppInfo` 结构：

```rust
#[derive(Serialize, Deserialize)]
pub(crate) struct AppInfo {
    name: String,
    identifier: String,
    version: String,
    tauri_version: String, // serde 默认序列化为 snake_case 字段名
    debug: bool,
}
```

前端 `useApp.init()` 读取 `info.tauriVersion`（camelCase），与实际序列化字段
`tauri_version` 不匹配，详见 [analysis.md](analysis.md)。

### Settings

| Command | 参数 | 返回 | 实现细节 |
| --- | --- | --- | --- |
| `resonite_path_changed` | 无（注入 AppHandle、manager） | `()` | 读取 `require::<String>("resonitePath")`，加锁 `set_base_dest`，日志 |
| `connect_timeout_changed` | 无 | `()` | `build_http_client(&app)`，加锁 `set_http_client`，日志 |

这两个 command 由前端 `settings.set` 在对应 key 变化后触发；前端没有 await
它们的结果。

## 前端 command 调用参数命名

Tauri 2 默认把 Rust 参数名按 camelCase 映射到 JS。实际调用示例：

```js
invoke('load_all_mods', { bypassCache: false })
invoke('verify_resonite_path')
invoke('open_resonite_dir', { child })
invoke('hash_file', { path: file })
invoke('install_mod_version', { rmod: mod, version })
invoke('uninstall_mod', { rmod: mod })
```

`rmod` / `version` 由前端 `ResoluteMod` / `ModVersion` 类经 JSON 序列化后传入；
`ResoluteMod.toJSON()` 把 `installedVersion` 从版本对象转成 semver 字符串，以匹配
Rust `Option<Version>`。

## 调试与日志差异

- debug：窗口标题带 `(debug)`，自动 devtools，identifier 带 `.debug`，
  rustls 日志为 Debug。
- release：无 devtools，identifier 原样，日志级别全局 Debug（tao runner 降为
  Error），日志文件按 256 KiB 轮转并保留全部文件。
- 两种模式都输出到 stdout、WebView 控制台和日志目录。
- `get_session_log` 只读当前文件，不拼接轮转历史。
