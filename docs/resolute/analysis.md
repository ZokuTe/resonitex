# 实现观察、边界条件与潜在缺陷

本文件只记录静态阅读源码得到的结论，不代表已在运行中的 Resolute 上复现。
每条尽量给出源码位置，便于核对。

## 1. 数据模型与发现逻辑

### 1.1 `.disabled` 文件只被半识别

- `crates/resolute/src/models/v2.rs` 的 `ModArtifact::new_unrecognized` 对
  `*.disabled` 拆分：
  - `filename` = 去掉 `.disabled` 的名称；
  - `override_filename` = 原始带 `.disabled` 的名称；
- 但 `dest_within`、`usable_filename`、`Display`、下载、删除都只读 `filename`；
  全局搜索 `override_filename` 只有定义、转换和赋值，没有读者。
- 前端 `ModArtifact` 类也没有复制 `overrideFilename`，向 Rust 回传时会丢失。
- 结果：发现 `Foo.dll.disabled` 后，生成 artifact 指向 `rml_mods/Foo.dll`，
  卸载/清理会操作错误路径，`.disabled` 原文件仍存在。禁用/启用功能显然尚未
  完成。

### 1.2 `active` 字段没有真正参与逻辑

- `ResoluteMod.active` 在 v2 模型中存在；manifest 加载时固定为 `false`，
  未识别 Mod 构造为 `true`，v1→v2 迁移时等于 `installed_version.is_some()`。
- 安装时 `install_mod` 克隆前端传来的 rmod 并只改 `installed_version`，不把
  `active` 设为 true。
- 所有过滤、更新、卸载逻辑基于 `installed_version`/`is_unrecognized`，没有
  使用 `active`。因此它更像是为“启用/禁用”预留的字段。

### 1.3 `changelog` 与 `releaseUrl`

- Rust 端解析并存储 `changelog`，但前端 `ModVersion` 类不复制它，UI 也没有
  任何渲染逻辑。
- 详情弹窗只把 `releaseUrl` 作为外链按钮，不展示 changelog 文本。
- 从 DB/manifest 到前端再回传时 `changelog` 丢失，最终再次写入 DB 会变成
  `None`。

### 1.4 未识别 Mod 的 ID 冲突

- 未识别 Mod 的 ID 由文件名 stem 生成：
  `dev.gawdl3y.resolute.unrecognized.<stem with spaces -> ->`。
- 两个不同目录/扩展名但同 stem 的文件（如 `Foo.dll` 与 `Foo.pdb`，或
  `rml_mods/Foo.dll` 与 `rml_libs/Foo.dll`）会生成相同 ID；`ResoluteModMap`
  会覆盖先前的发现结果。
- 发现结果写入数据库时按该 ID upsert，也可能覆盖同 ID 的其他记录。

### 1.5 按校验和发现时 HashMap 顺序不确定

`mods_by_checksum` 遍历 `rmod.versions`（HashMap）并 `continue 'mods` 在第一个
匹配版本停止。如果磁盘上同时保留同一 Mod 的多个版本文件，命中哪个版本取决于
随机化的 HashMap 遍历顺序，不保证是最新版本。

### 1.6 空 artifact 版本会被认为已安装

`mods_by_checksum` 对版本内 artifacts 循环，若 `version.artifacts` 为空，
循环不执行、没有 `continue 'versions`，于是认为该版本已安装。正常 manifest
应总有 artifact，但错误/手工数据会触发。

### 1.7 按文件名发现不校验内容

`mods_by_filename`：

- 用文件名（显式 `filename` 或 URL 末尾）匹配 manifest 中任意版本的 artifact；
- 会计算文件 SHA-256 并保存到未识别 artifact，但 **不拿它与已知 artifact 的
  sha256 比较**；
- 匹配使用 `mods.values().find(...)`，多个 Mod 共享同一文件名时结果受 HashMap
  迭代顺序影响；
- 匹配成功后把已知 Mod 标成 `0.0.0-unknown` 已安装；用户可能面对一个内容已
  被替换/损坏的 Mod 被当成已安装。

### 1.8 发现不会清理失踪记录

- `discover_installed_mods` 只把新发现的结果 upsert 到 DB，不删除 DB 里
  installed 但磁盘文件已不存在的记录。
- 因此列表可能显示已安装但实际文件缺失，卸载时删除不存在文件会因
  `ignore_nonexistent = true` 被忽略，再删 DB 记录（可成功）。

### 1.9 `mark_installed_mods` 的合并范围

- 未识别匹配只拿 manifest Mod 的 `latest_version()` 的 artifact 文件名作为
  `expected_artifact_names`；如果某 Mod 最新版删除了旧 artifact 文件名，旧
  未识别记录可能无法合并。
- 子集判断会选入所有 artifact 名都落在已知 latest 文件名集合中的未识别 Mod，
  合并后的新版本只包含未识别 artifacts，不包含已知 Mod 的其他 artifacts。
- 比较基于文件名而非 sha256/目录，同名不同文件会误合并。

## 2. 下载与文件事务

### 2.1 progress 回调不是累计值

`Downloader::download` 在每个 chunk 调用：

```rust
progress(chunk.len() as u64, total_bytes)
```

第一个参数是“当前 chunk 大小”，不是“已下载总量”。如果未来 UI/库调用方按
`downloaded/total` 使用，会显示错误进度。目前 Tauri app 三个写操作命令都传
no-op 闭包，所以实际 UI 没有进度条。

### 2.2 finalize 中途失败可能留下 `.old` 孤立文件

`DownloadedArtifact::finalize` 先 `rename(final → old)`，再
`rename(tmp → final)`。如果第二次 rename 失败，错误直接返回，`DownloadedArtifact`
没有生成 `FinalizedArtifact`，调用方的 rollback 循环也不知道旧文件已被移走，
于是可能出现：

- `Foo.dll` 最终文件不存在；
- `Foo.dll.old` 保留旧文件；
- `Foo.dll.new` 仍在；
- `download_version` 只清理之前成功 finalize 的 artifacts。

### 2.3 删除旧文件失败不失败整体

`download_version` 的 `delete_old` 遇到错误只 `error!`，不会把安装标记为失败。
结果可能留下 `*.old` 垃圾文件，但不影响新版本使用。

### 2.4 没有断点续传/取消/并发限制

- 下载顺序执行每个 artifact，全部下载后才 finalize。
- 没有取消 token；用户关掉窗口或 command 被丢弃不会自动清理正在写的 `.new`。
- 没有下载并发上限/队列；一次安装的 artifacts 串行，多个安装由 manager Mutex
  串行。
- 没有 HTTP 重定向/超时细节配置（reqwest 默认行为），连接超时来自
  `connectTimeout`。

### 2.5 Manifest 缓存非原子写

`manifest::Client::download` 使用 truncate 打开缓存并 `io::copy`。进程在写入
中途崩溃会留下不完整 JSON；下次 `retrieve` 读到它并 `parse` 失败。没有
临时文件 + rename 的原子替换，也没有缓存校验。

### 2.6 缓存写入失败会丢弃已下载 JSON

`download()` 在成功读取 body 后写缓存使用 `?`；若磁盘满/权限错误，整个
`download()` 返回错误，即使网络内容已经拿到。`retrieve()` 遇到缓存打开失败
会下载，但下载中的缓存写失败也会传播。

## 3. 并发、锁与初始化

### 3.1 全局 Mutex 串行化

`Mutex<ModManager>` 让所有 manager command 排他执行：

- 一次安装的下载过程会阻塞 manifest 刷新、其他安装/更新/卸载、发现、路径和
  timeout 更新；
- 批量更新 `Promise.allSettled` 只是前端并发提交，后端按锁顺序串行；
- 前端 `operations` 可以同时显示多个 mod installing，但实际进度先后进行。

### 3.2 autodiscovery 与 manager 初始化的竞态

`init` 里：

1. `spawn(autodiscover_resonite_path)`；
2. 同时 `spawn_blocking` 打开 DB、读取 `resonitePath`、创建并 manage manager。

`autodiscover_resonite_path` 保存设置后调用 `app.try_state::<Mutex<ModManager>>()`，
如果 manager 还没 manage 返回 None；正常情况下 manager 随后读取设置能读到新
路径。但如果时序是“manager 读设置（空）→ autodiscover 保存设置 → manager
manage 完成”，则 manager 的 `base_dest` 为空且没有后续 `set_base_dest`，直到
用户下次改路径或调用写 command（写 command 会读取设置并更新）。这是一个窄
竞态窗口。

### 3.3 `block_in_place` 与阻塞调用

- `get_installed_mods`、`mark_installed_mods`、`discover_installed_mods` 在
  async 函数里使用 `tokio::task::block_in_place` 访问数据库/文件系统。
- 这要求多线程 runtime，并会阻塞当前 worker；配合全局 Mutex 意味着重负载
  期间 runtime 线程可用性下降。
- 数据库是同步 redb/native_db，没有专门线程池。

## 4. Tauri 层

### 4.1 `AppInfo.tauri_version` 序列化命名不一致

- Rust `AppInfo { tauri_version: String, ... }` 没有 `#[serde(rename)]` 或
  `rename_all = "camelCase"`，序列化为 `tauri_version`。
- 前端 `useApp.init` 读取 `info.tauriVersion`，得到 `undefined`。
- 当前没有 UI 使用该值，但任何依赖它的功能都会拿到空值。

### 4.2 错误窗口注入

`build_error_window` 用 `format!("{err:?}")` 直接拼到
`initialization_script("globalThis.error = `...`;")`。如果错误字符串包含
反引号、`${`、反斜杠或换行组合，可能破坏脚本甚至执行注入代码（错误来自本地
初始化，通常是文件路径/解析错误，但路径可含特殊字符）。更稳妥的方式是
JSON 序列化后传参或通过 command 获取。

### 4.3 单实例无 URL 时不主动聚焦

`handle_single_instance` 只在解析出 `open_url` 时获取主窗口并 `set_focus()`；
不带 URL 的第二次启动只记录日志。是否聚焦由 single-instance 插件默认行为
决定，代码本身没有保证。

### 4.4 Deep link 路由未校验/未拼接

- `open_url` 直接把 `url.path()` 设成 hash fragment，不校验 scheme path 与
  hash 路由是否匹配。
- 不同 URL 解析器对 `resolute://mods/...`（host vs path）的结果可能不同；代码
  没有把 host 与 path 合并，也没有规范化。
- 前端无 404 路由，未知路由会显示空白布局。

### 4.5 `verify_resonite_path` 只检查存在

- 后端 `tokio::fs::try_exists` 只验证路径存在，不检查是目录，也不检查
  `Resonite.exe`/`Resonite.x86_64`。
- 手动选择目录时前端会检查 exe 并允许用户强行确认；一旦保存，列表页的
  `verify_resonite_path` 对任意存在的目录都会返回 true。
- 自动发现依赖 Steam AppID，不走手动路径校验。

### 4.6 路径穿越检查的基准未 clean

`open_resonite_dir`：

```rust
let path = resonite_path.join(child.strip_prefix("/").unwrap_or(&child));
let path = path.clean();
if !path.starts_with(resonite_path) { ... }
```

`resonite_path` 本身没有 `clean()`，若用户设置中包含 `.`/`..` 或尾随分隔符，
`starts_with` 的字面前缀判断可能出现误判。`child` 只 strip 一个 `/`，对绝对
路径（尤其 Windows 盘符）会在 `join` 后替换 base，随后被检查拒绝，属于安全
但可能不友好的行为。

### 4.7 日志读取路径假设

`get_session_log` 读取 `app_log_dir/{package_info.name}.log`。release 配置了
`RotationStrategy::KeepAll`，日志轮转后实际文件名可能带后缀/编号；代码不扫描
目录也不读轮转文件，只读固定路径。如果插件对轮转文件采用不同命名，控制台
可能显示旧文件。会话起点依赖行尾 `initializing`，与 `main.rs` 中
`"Resolute v... initializing"` 日志对应。

## 5. 前端与 UI

### 5.1 操作组件抛出的是 ref 而不是错误

`ModInstaller.vue`、`ModUninstaller.vue`、`ModUpdater.vue` 的 catch：

```js
const error = ref(null);
...
} catch (err) {
  error.value = err;
  emit('error', err);
  throw error; // Vue ref 对象
}
```

抛出的是 Vue `Ref`，不是 `err`。父组件若依赖 `.catch(e => ...)` 会得到错误
消息不正确的对象。当前调用链多用 `@click` 直接调用，throw 后主要是控制台
unhandled rejection；store 已经弹过通知。

### 5.2 设置向导的步骤/前置条件

- `const step = ref(0)`，而 `v-stepper-item` 的 value 是字符串 `"1"`~`"4"`；
  Vuetify stepper 的模型值语义依赖该版本是否做 0/1 索引转换，存在首屏/步进
  不匹配风险。
- Next/Finish 没有根据 `resonitePathSelected`、`prereqsInstalled >= 2` 禁用；
  step 的 `complete`/`error` 只影响 header 图标，不阻止继续。
- `prereqsInstalled` 只由安装按钮的 `@install` 触发累加；如果 RML/Harmony 已
  安装，按钮 disabled，计数器仍是 0，header 会显示 error（当 step > 2）。
- `onMounted` 调 `modStore.load()` 未 catch，加载失败会成为未处理 rejection。
- Finish 后设置/发现保存有 500ms 延迟；若应用在延迟期间退出，可能未写入。
- 配置页 `Setup guide` 按钮直接赋 `setupGuideDone = false`，不持久化；重启后
  仍按持久值显示/不显示。

### 5.3 前端 `success` 通知类型

`notifications.success` 调 `message('info', ...)`，因此无论是对话框还是原生
通知，成功消息的 kind/type 都按 info 处理，不区分成功语义；错误默认
`alert: true` 强制对话框，不会使用原生通知。

### 5.4 `AppHeader` 进度条属性

模板写的是 `indeterminate stream`（字面布尔属性），不是绑定到 props 的
`:indeterminate="indeterminate"` / `:stream="stream"`；并且组件声明的
`indeterminate`、`stream` props 实际没有被使用。`progress` model 也没有页面
传入。效果始终是不确定动画（只要 `loading` 为 true）。

### 5.5 `ModVersionStatus` 的 `text-blue`

`versionTextClass` 对未识别版本返回 `text-blue`；Vuetify 默认主题并不保证
存在名为 `blue` 的主题颜色（标准主题色为 primary/secondary/success/info/
warning/error 等），该 class 可能没有样式。`text-warning`/`text-success` 是
默认主题色。

### 5.6 `ModVersionInfoPanels` 与 changelog

详情只显示 Artifacts/Dependencies/Conflicts 折叠面板；不显示 `version.changelog`。
`releaseUrl` 只提供外链按钮。

### 5.7 依赖/冲突展示未做版本解析

`ModDependenciesTable` 只是把 `{ id: VersionReq }` 显示为表格行：

- 若 `modStore.mods` 已有 id，显示名称，否则只显示 id；
- 不判断依赖是否安装、已安装版本是否满足要求；
- 不显示冲突是否实际生效；
- 点击行不会跳到依赖 Mod 详情。

### 5.8 `ModTable` 过滤和分组

- 分组通过 Vuetify data-table 的 `group-by`，组展开状态由 Vuetify 管理；展开
  全部/收起全部通过收集 DOM header 并模拟 `.click()`，依赖 DOM 结构。
- `filterItem` 只处理 `tags` 列，普通列依赖 Vuetify 默认过滤；`query` 为空
  时自定义过滤器返回 false，不影响其他列。
- 表格 `modsPerPageGrouped` 默认 -1，Vuetify 的 `-1` 是否等价“All”取决于
  Vuetify 版本对 `items-per-page` 的处理（通常 -1 表示全部）。
- 默认隐藏未安装的 deprecated Mod，但已安装的 deprecated Mod 保留显示。

### 5.9 `ModDetailsDialog` 的若干点

- 模板文档里调用方传 `:close-on-back="false"`，但组件没有声明该 prop，也未
  读取它；弹窗关闭行为由 Vuetify 默认和 `showDialog` 控制。
- `semverLt` 实际导入的是 `semver` 的 `lte`（≤）；因为 `updateAvailable`
  对相等版本返回 false，所以语义上未造成 “等于时降级” 的错误，但命名有误导。
- 版本选择使用对象 key 的顺序（前端构造时已降序）；无版本时 `latestVersion`
  可能 undefined（代码假定 manifest 至少有一个版本）。
- 更新按钮标签基于 `semverLt(selected, installed)`，当选择较旧版本显示
  Downgrade；选择较新版本显示 Update；重装同版本走 `ModInstaller`。
- 组件 `watch(() => props.mod)` 会在切换 mod 时重置版本并重新打开，但没有
  处理 mod 被删除/路由无效的情况（由父级 `v-if` 隐藏）。

### 5.10 `ModInstaller`/`ModUninstaller` 的确认

- `ModUninstaller` 默认 `confirm=true`，所以行内卸载也弹确认；它没有被传入
  `:confirm="false"` 的地方。
- `ModInstaller` 没有确认；安装即开始下载。

### 5.11 前端状态在操作后的变化

- 安装/更新/卸载成功后只修改 `mod.installedVersion`，没有刷新 `mod.versions`、
  重新加载 manifest 或更新数据库中的其他元数据；下一次刷新才从后端重建。
- 批量更新成功后 `operations.updateAll` 复位，但每个 `update` 的
  `operations[mod.id]` 会在各自 finally 清空。
- 后端 `replace_mod_version` 失败时前端 `mod.installedVersion` 保持旧版本；
  若下载新版本成功但删除旧版本失败（只记录日志），后端已更新 DB，前端也会
  显示成功（因为 `update_mod` 只对 delete diff 失败返回错误？注意：`update_mod`
  调用 `delete_artifacts_diff` 并 `?`，若删除失败会返回错误，即使新版本已经
  写入 DB；前端会显示更新失败，但 DB/磁盘可能已是新版本。这是一个状态不一致
  边界）。

### 5.12 选择禁用文本/右键的范围

- `disableTextSelection(document)` 基于 `selectstart` 捕获；输入框自身允许选择，
  `.text-selectable` 允许；但该行为在 debug 下不启用，因此 debug 与 release
  用户体验不同。
- 右键菜单在 release 全局禁用，包括日志/错误页之外的普通文本区域。

### 5.13 `SettingsPage` 的直接赋值

`Setup guide` 按钮：

```js
settings.current.setupGuideDone = false
```

只改 Pinia/Vue reactive 对象，不调 `settings.set`；虽然能当场重新显示向导，
但不会写入 `.settings.dat`（若之前已持久化 true，则刷新/重启仍是 true）。
同时 `allowClosingSetupGuide` 保持 true，因此重新打开的向导可以被关闭。

## 6. CI / 发布

- 无测试；`test.yml` 名称与实际检查项不一致。
- `test.yml` 无 `pull_request` 触发器，PR 可能没有 CI gate。
- ESLint/Prettier job 只检查 changed files；未变更文件中的既有问题不会被发现。
- CI 用 `npm install` 而非 `npm ci`，锁文件约束可能被放宽。
- release workflow 创建 **draft** release；`latest.json` 在草稿发布前不会被
  updater 访问，必须手动发布。
- tag 过滤 `v[0-9]+.[0-9]+.[0-9]+` 面向三段稳定版本；如果未来用带后缀的 tag，
  不要依赖该 pattern 排除预发布（需实测 GitHub filter 语义或扩展触发器）。
- `build-tauri-app.yml` 的 `macos-latest` 用 universal target；需要两个 Rust
  target 都安装，CI 已配置 `rust-targets` 列表。
- 发布 job 依赖 `test`，而 `test` 又调用 `build-tauri-app.yml`；然后 release
  又调用一次，tag 发布时实际构建两次（test job 的构建 + release job 的构建）。
  test 的构建产物不用于发布；release 重新构建并上传。这会增加 CI 时间和成本。
- `release.yml` 的 changelog 基于 PR label；没有 PR 的直接 commit 可能不会出现
  在类别中或被归入 Uncategorized/被忽略，取决于 action 行为。

## 7. 安全/隐私观察

- Manifest 和 artifacts 通过 HTTPS 下载（reqwest 使用 rustls）；artifact 只
  校验 SHA-256，不校验签名；trust anchor 是 manifest 本身（manifest URL 可
  通过设置改为任意 URL）。
- 自定义 `manifestUrl` 没有 scheme 限制（URL 解析通过即可）；如果用户配置
  `file://` 或内网 URL，reqwest 可能按自身能力处理/失败；缓存不按 URL 隔离。
- CSP `img-src *` 允许作者头像/图标加载任意外部资源（可能泄露 IP/Referer）。
- `img-src *` 只影响图片；前端不能直接 fetch 外部 API（CSP connect-src 限制）。
- 更新公钥硬编码；私钥只在 CI secret 中使用。
- 错误窗口的脚本注入（见 4.2）是本地输入，风险有限但应修复。
- 路径 traversal 检查在 `dest_within` 与 `open_resonite_dir` 中有做，但基准
  路径未 clean 是一个边界。
- 所有数据（设置、DB、日志、缓存）明文存储，无加密/权限强化；这是普通桌面
  工具级别，非敏感账号系统（Resolute 本身不处理 Resonite 凭据）。

## 8. 与 Resonitex 的关系

Resolute 和 Resonitex 解决的是不同问题，耦合点仅在 Resonite 安装目录和
Resonite 生态：

| 维度 | Resolute | Resonitex |
| --- | --- | --- |
| 目标 | Resonite Mod 管理器 | Resonite 桌面社交客户端 |
| 账号 | 不需要 | 需要 Resonite 账号/token |
| 网络 | GitHub manifest + artifact 下载 + updater | Resonite API/Hub/community indexers/events/status |
| 本地数据 | redb/native_db 存 Mod；`.settings.dat` | SQLite（每账号）+ `prefs.json` |
| UI | Tauri WebView + Vue/Vuetify | Rust + GPUI |
| Mod 能力 | 安装/更新/卸载/发现/校验 | 不管理 Mod（目前） |
| 更新 | Tauri updater + 签名 | 自研 GitHub Releases 检查 + semver |

可借鉴的实现思路：

1. **安装事务化**：先下载到 `.new`，已有文件改 `.old`，全部成功后删 `.old`，
   失败回滚。Resonitex 的库存上传/媒体发送也可参考“临时状态 + 最终提交 + 清理”
   的命名/顺序；但要注意 Resolute 的 finalize 回滚缺口。
2. **SHA-256 校验**：下载完成即校验，不匹配立即删除；错误中带 expected/actual
   与来源。
3. **多源 manifest 适配**：`ClientBuilder` 将 URL/缓存/TTL/HTTP client 注入，
   便于测试镜像/本地缓存。
4. **发现优先级**：先内容校验和，再文件名兜底，并保留未识别记录；Resonitex
   的社区索引/物品发现可参考“精确匹配优先、兜底可解释、未知保留”。
5. **分阶段错误类型**：单 artifact 错误、批量错误、未知版本/未安装/路径等
   区分清楚，便于 UI 提示。
6. **设置变更传播**：路径/超时变更后通知 manager 更新依赖，而不是重启进程
   （但注意不要像它一样 fire-and-forget 丢失错误）。

不建议照搬的点：

- 全局 `Mutex` 导致所有操作串行、无取消/进度；
- 未识别记录 ID 由 stem 生成、可能冲突；
- `.disabled`/`active` 半成品逻辑；
- 无测试、CI 无 PR gate；
- 前端无类型系统（JS + JSDoc）且字段命名曾出现 snake_case 不匹配；
- 依赖/冲突只展示不解析（如果 Resonitex 真要做管理功能，需要明确是否承担
  Mod 管理范围）。

如果未来 Resonitex 考虑集成 Resolute/Mod 管理：

- 不要直接依赖 `resolute` crate（LGPL 需要遵守库链接条款，且 Resolute 本身
  GPL 的应用层不能直接并入 MIT 的 Resonitex）；应独立实现或作为外部进程/插件
  集成。
- 最直接可复用的是 **查询 Resolute 管理的 Mod 列表/状态**（读取 manifest 和
  `resonite.db`/`.settings.dat` 的兼容格式需谨慎，redb 格式版本尚未稳定），
  以及复用 **Resonite 路径发现逻辑**（Steam AppID 2519830、`rml_mods`/
  `rml_libs`/`Libraries` 约定）。
