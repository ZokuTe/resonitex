# 功能清单与完整链路

本文件按用户可见功能逐项记录：在哪里触发、前端做什么、调用哪个后端命令、
数据如何变化、失败时如何表现。技术细节见各专题文档。

## 1. Manifest 索引加载与刷新

### 加载（普通）

- 入口：进入 `Mod Index` 页面；若 `modStore.mods` 为空则在 `ModsPage.onMounted`
  自动 `loadMods(false)`。
- 前端：`AllModsPage.loadMods(false)` → `modStore.load(false)` →
  `invoke('load_all_mods', { bypassCache: false })`。
- 后端：`ModManager::get_all_mods(manifest_config, false)`：
  - `manifest::Client::retrieve()`：有缓存且未过期 → 读缓存；无缓存/过期 →
    `GET` 下载；下载失败但旧缓存可读 → 用旧缓存；无缓存或打开失败 → 下载。
  - `parse` → `load_manifest`（`spawn_blocking`）。
  - `mark_installed_mods`：合并数据库里的 installed 信息，修复未识别记录。
- 返回 `LoadedMods { mods, removed }`；前端把每个 JSON 构造为 `ResoluteMod`，
  整体 patch 到 Pinia；`removed` 用于清理旧 map（实际上随后被整体替换覆盖）。
- 缓存默认 6 小时（`Config::cache_stale_after`），文件位于
  `app_cache_dir/resonite-mod-manifest.json`。
- 首次加载失败：store 弹错误通知（`Error loading mods`），异常继续向上抛；
  `ModsPage` 只 `console.error`。

### 强制刷新

- 入口：页面头部刷新按钮（`mdiRefresh`）。
- 前端：`loadModsFromFn(true)` → `props.loadMods(true)` →
  `modStore.load(true)` → `invoke('load_all_mods', { bypassCache: true })`。
- 后端：`get_all_mods(..., true)` 直接 `download()`，忽略缓存是否过期。
  下载成功会覆盖缓存文件；下载失败不会尝试旧缓存（因为直接调用 download），
  错误返回前端。
- 刷新过程中 Header `progress-linear` 显示，按钮 loading，页面表格 loading；
  后端 Mutex 被占用时其他 manager command 排队。

### 自定义 Manifest

- 入口：Settings → Advanced → `Custom manifest URL`。
- 前端 `TextSetting` 在 Enter/blur 时校验 URL（`new URL` 可通过即可），
  非空 `settings.set('manifestUrl', value)`，空则 `unset`。
- 后端 `build_manifest_config` 在每次 `load_all_mods` / `discover_installed_mods`
  时读取该设置，调用 `Config::set_remote_url`；非法 URL 返回错误字符串，
  command 失败。缓存文件仍使用固定的
  `app_cache_dir/resonite-mod-manifest.json`，不按 URL 分文件。

## 2. Mod 列表展示

- 全量索引页面（`AllModsPage`）：
  - 标题 `Mod Index`；空数据文案 `No mod data is available.`；
  - 分组由 `groupModIndex` 设置控制；分组时按 `category` 升序分组，隐藏
    Category 列；不分组时显示 Category 列；
  - 默认每页：分组 `-1`（全部）/ 未分组 `25`；可在表格分页器修改，并分别写入
    `modsPerPageGrouped` / `modsPerPageUngrouped`。
  - 头部按钮：展开/收起所有组（仅分组时）、刷新。
- 已安装页面（`InstalledModsPage`）：
  - 标题 `Installed Mods`；空数据文案 `No mods have been installed yet.`；
  - 仅显示 `installedVersion` 非空的 mod（且要求 `hasLoadedInstalled`）；
  - 不分组；头部另有打开目录菜单、Discover installed、Update all；
  - 加载逻辑先 `load_installed_mods`，再 `load_all_mods` 以补齐最新 manifest
    元数据和更新检查（第二次失败只提示“checking for updates”）。
- 表格列：Name、Description、Category（仅不分组）、Version、操作列。
- 过滤输入框在表格页脚 prepend，左侧宽最多 25%，可清除；`filter-mode="some"`。
  搜索匹配：
  - 默认列：Name、Description、Category（unnamed 列 key 是 `tags`）；版本列
    `filterable: false`；
  - 自定义 `tags` 列过滤：`mod.tags` 拼接、`category`、所有 `authors[].name`
    （不区分大小写）；
  - 不专门搜索 flags/platforms。
- 名称列通过 `wrappableCamelCase` 显示 `<wbr>` 断行，并做 HTML 消毒。
- 已弃用样式：行背景红色（`deprecated` class）；版本文字加删除线；默认隐藏
  未安装的 deprecated mod，但已安装的即使 deprecated 仍显示；设置
  `showDeprecated` 打开后显示全部。
- 版本列 `ModVersionStatus`：
  - 显示 installedVersion（若安装）否则 latestVersion 的 label；
  - 状态/图标：可更新 → `mdiAlert` + warning 色；未识别 → `mdiHelpCircle` +
    `text-blue`；已安装且最新 → `mdiCheckCircle` + success 色；
  - 排序值：可更新 0、已安装 1、未安装 2（`sortableVersionStatus`）；
  - hover tooltip 显示 Installed / Latest 具体版本。
- 行点击：`router.replace("{baseRoute}/{mod.id}")` 打开 `ModDetailsDialog`。
- 行操作按钮（点击均 `.stop` 阻止行点击）：
  - 已安装 → 删除图标（`ModUninstaller`），tooltip `Uninstall`；
  - 非 unrecognized 且无更新 → 下载/重装图标：未安装 `Install`，已安装
    `Reinstall`；
  - 有更新 → 更新图标（`ModUpdater`），tooltip `Update`。
  - unrecognized 且已安装 → 只有卸载按钮（没有安装/更新按钮）。

## 3. Mod 详情

- 入口：点击表格行；路由变为 `/mods/{id}` 或 `/mods/installed/{id}`；
  `ModsPage` 根据 `mods[route.params.mod]` 渲染 `ModDetailsDialog`。
- 头部：
  - 标题为 mod.name；
  - 副标题显示 mod.id，通过 `TextCopier` + `ClickableSpan` 点击复制；
  - 版本下拉框列出所有版本（来自 `mod.versions` 的降序 key），当前已安装
    版本带 check 图标；默认选择 `mod.latestVersion.semver`；
  - website / source 链接按钮仅在对应 URL 存在时显示；
  - 关闭按钮。
- 内容：
  - `mod.description` 纯文本；
  - `ModTags`：分类、flags（颜色映射）、平台（未知/缺失处理）、tags；
  - `ModAuthors`：作者卡片，头像（icon URL 或 `mdiAccount`），作者链接，
    support 链接（礼物图标）；
  - `Version {semver}` 标题 + releaseUrl 链接（如果存在）；
  - `ModVersionInfoPanels`：
    - Artifacts（始终）；
    - Dependencies（有键时）；
    - Conflicts（有键时）；
    - 不显示 changelog。
- 依赖/冲突表：每行显示依赖 Mod 名（若 `modStore.mods` 已加载）和 ID、semver
  约束；不解析依赖图、不自动安装、不检查冲突。
- Artifacts 表：
  - filename：显式值或 `*` + URL 推断，tooltip `Inferred from the URL`；
  - destination：显式 `installLocation` 或 `/rml_mods*`，tooltip `Default
    destination`；
  - URL 可点击，target `_blank`；
  - SHA-256 可点击复制（显示小写）。
- 底部操作：
  - 若已安装：Uninstall（有确认对话框）。
  - 若已安装且所选版本 ≠ 已安装版本：
    - 选择版本比已安装小 → 按钮 `Downgrade to {semver}`；
    - 否则 → `Update to {semver}`；
    - 都调用 `replace_mod_version`。
  - 否则（无已安装版本，或所选版本等于已安装版本）且所选版本不是
    unrecognized：
    - 已安装 → `Reinstall`；
    - 未安装 → `Install`；
    - 调用 `install_mod_version`。
  - unrecognized 版本不显示安装/更新按钮；已安装则只显示 Uninstall。
- 当组件 props.mod 变化时自动跳到最新版本并重新打开对话框。
- 关闭对话框：尝试 `router.replace(baseRoute)` 回到列表；直接改 URL 到列表也
  会卸载详情。

## 4. 安装 Mod

- 入口：列表行 Install 按钮、详情 Install/Reinstall 按钮、设置向导 RML/Harmony
  按钮。
- 前端 `ModInstaller.install()` → `modStore.install(mod, version)`：
  - `mod` 可为 ID 字符串或对象；version 缺省 latest，字符串则查 `versions`；
  - `operations[mod.id] = 'install'`（所有操作按钮据此禁用/loading）；
  - `invoke('install_mod_version', { rmod, version })`；
  - 成功后把前端 `mod.installedVersion = version` 并 `notify.success('Mod installed', ...)`；
  - 失败 `notify.error('Error installing mod', ...)` 并抛出；`ModInstaller`
    记录 error 并 emit error。
- 后端 `install_mod_version`：
  1. 获取 manager Mutex。
  2. 从 `.settings.dat` `require("resonitePath")`；无设置报错。
  3. `manager.set_base_dest(path)`。
  4. `manager.install_mod(&rmod, version.semver.to_string(), no-op progress)`。
  5. `install_mod` 解析 semver 并在 `rmod.versions` 查版本（未知报错），
     `Downloader::download_version` 下载全部 artifact，写入数据库（若 db
     enabled）为 `installed_version = Some(semver)`，最后返回。
- 下载流程见 [backend-library.md](backend-library.md)：
  - 顺序下载到 `.new`；任一失败删除已下载 `.new` 并中止；
  - 全部下载后依次 `.old` 备份 + `.new`→final；任一失败 `undo` 已完成的；
  - 最后删除 `.old`，删除旧文件失败只记日志。
- 不检查 Mod 依赖、不检查冲突、不检查平台、不检查 RML/Harmony 是否存在。
- 无下载进度显示；进度回调为 no-op。
- 若 Resonite 路径不存在：前端 `ModsPage` 禁用表格操作并提供 warning alert；
  只有绕过 UI 或直接调用 command 时才会由后端文件操作报错。
- 安装成功后不重新加载 manifest；前端仅在本地对象上设置 installedVersion。
  数据库保存的是传入的 `rmod` 克隆（含 manifest 版本快照）。

## 5. 更新与降级

- 入口：
  - 列表行 Update 按钮（仅 `hasUpdate` 时显示）；
  - 详情中选另一个版本后 Update/Downgrade 按钮；
  - 已安装页面 `Update all` 批量；
  - 前端 `ModUpdater` 或直接 `modStore.update(mod, version, alert)`。
- 前端：
  - 默认目标版本 `latestVersion`；字符串则查 `versions`；
  - `operations[mod.id] = 'update'`；
  - `invoke('replace_mod_version', { rmod, version })`；
  - 成功后 `mod.installedVersion = version`；alert 开启时根据
    `semverLt(new, old)` 通知 `Mod downgraded` 或 `Mod updated`；
  - 失败时通知 `Error updating/downgrading mod`（alert 开启）。
- 后端 `replace_mod_version`：
  - 要求 `rmod.installed_version` 存在（否则同样报错）；
  - 加锁、读取并设置 base_dest；
  - `manager.update_mod`：
    - 找旧版本（缺失 `UnknownVersion`）；
    - 解析/查找新版本；
    - `install_mod` 下载新版本并更新 DB；
    - `deleter.delete_artifacts_diff(old.artifacts, new.artifacts)` 删除只存在
      于旧版本的最终路径（`.new`/`.old` 不参与）。
- 降级走同一 `replace_mod_version`，没有额外限制。
- 重装走 `install_mod_version`：下载同一版本覆盖安装，不执行旧版本差异清理。
- 版本不存在、数据库不存在已安装记录等错误由后端返回字符串，前端通知。

### 批量全部更新

- 入口：Installed Mods 头部 `mdiUpdate` 按钮；仅当 `outdatedMods.length > 0`
  可用。
- 计算 `outdatedMods = installed mods.filter(hasUpdate)`。
- 设置 `operations.updateAll = true`；对每个旧 mod 调用
  `modStore.update(mod.id, null, false)`，收集 promises；`Promise.allSettled`。
- 后端 Mutex 会让这些 command 串行执行；前端仍同时显示各 mod 的行级操作状态。
- 完成后汇总：
  - 成功列表 → `notify.success('Mods updated', ...)`；
  - 失败列表 → `notify.error('Mod updates failed', ...)`（强制对话框）；
  - 每次刷新页面可重新运行；没有取消/重试单个失败项功能。
- 如果更新过程中某个 mod 失败，其余仍继续（allSettled）；失败项的
  `installedVersion` 保持旧版本（后端在成功下载后才更新 DB，前端只在成功
  后更新对象）。

## 6. 卸载 Mod

- 入口：列表行删除图标（已安装时）、详情 Uninstall 按钮。
- `ModUninstaller` 默认弹确认对话框：
  `Are you sure you want to uninstall {name} v{semver}?`
- 前端 `modStore.uninstall(mod)`：
  - `operations[mod.id] = 'uninstall'`；
  - `invoke('uninstall_mod', { rmod })`；
  - 成功后 `mod.installedVersion = null` + 通知 `Mod uninstalled`；
  - 失败通知 `Error uninstalling mod`。
- 后端 `uninstall_mod`：
  - 要求 `installed_version` 存在，否则报错；
  - 设置 base_dest；
  - `manager.uninstall_mod`：取 installed version 的 ModVersion，删除所有
    artifacts（忽略不存在的文件），然后从数据库按 id 删除；
  - DB 删除失败（`ItemNotFound` 等）会返回错误，但文件已经删除。
- 对 unrecognized mod：删除其未识别 artifacts（注意 `.disabled` 文件名问题，
  见 analysis）并删除数据库记录。
- 不检查是否有其他 Mod 依赖它；没有批量卸载。

## 7. 已安装 Mod 发现

### 手动发现

- 入口：Installed Mods 头部 `Discover installed`（`mdiToyBrickSearch`），需要
  Resonite 路径存在。
- 先弹确认对话框：
  `Are you sure you want to discover installed mods?\nThis should only be necessary when mods are manually installed outside of Resolute.`
- 前端 `modStore.discover()`：
  - `invoke('discover_installed_mods')`；
  - 返回 map 逐项 `ResoluteMod`，整体 patch mods；
  - 成功后 `InstalledModsPage` 显示 `Discovered {n} installed mods:` 列表
    （`- {name} v{installedVersion.semver}`），强制 `alert: true`；
  - 失败通知 `Error discovering mods`，强制 alert。
- 后端：
  - 重新加载全部 manifest（`get_all_mods(config, false)`）；
  - `discover::mods(base_dest, all_mods)`：
    - 先按 artifact SHA-256 找已安装版本；
    - 再按 `rml_mods`/`rml_libs` 的文件名找未识别 Mod 或已知 Mod 的未识别版本；
  - 把发现结果逐个 `store_mod`（upsert）写入 DB；
  - 返回发现的 map。
- 发现只增改 DB，不删除 DB 中已不存在文件的 installed 记录。
- 发现结果中的已知 Mod 未识别版本会是 `0.0.0-unknown`，而不是真实版本；需要
  下载时用户可在详情选择真实版本重装/更新。

### 自动发现

- 触发位置：
  - `SetupGuideDialog` Finish 时（满足条件）；
  - `ModsPage.onMounted`（条件满足）。
- 条件：`!settings.current.modsAutodiscovered2 && settings.current.resonitePath
  && (setupGuideDone 视页面) && !modStore.discovering`。
- 成功后写入 `settings.set('modsAutodiscovered2', true)`；失败静默吞掉。
- 用于首次安装后自动把外部已有 Mod 纳入 DB。

### `mark_installed_mods` 的修复逻辑

- 每次加载 manifest 时都会运行（`get_all_mods` 带 db）。
- 将 DB 中 unrecognized 记录按 artifact 文件名（取已知 Mod 的 latest 版本
  artifact 文件名集合）做子集匹配，把匹配的未识别 artifacts 合并成已知 Mod 的
  `0.0.0-unknown` 版本；删除旧未识别 DB 记录并 upsert 已知 Mod。
- 返回 `removed` 给前端（旧未识别 ID 集合）。

## 8. Resonite 路径发现与配置

### 自动发现（Steam）

- 后端 `discover::resonite(None)` 使用 `steamlocate`：定位 Steam 安装目录，按
  AppID `2519830` 查找 Resonite，返回库解析后的 app dir。
- 应用启动时 `autodiscover_resonite_path` 在未设置 `resonitePath` 时后台尝试；
  找到即写入设置并更新 manager。
- `ResonitePathSetting` 的 `Autodetect` 按钮调用 command：
  - 找到 → 询问 `Found a Resonite folder:\n{path}\n\nUse this as the Resonite path?`
    → 确认写入设置；
  - 没找到 → info 通知 `No Resonite Folder Found`；
  - 错误 → error 通知 `Autodiscovery Error`。
- 自动发现只接受 Steam 能解析到的库；不搜索手动目录。

### 手动选择

- `Choose folder` 打开目录选择器，默认路径当前设置；
- 循环检查 `Resonite.exe` / `Resonite.x86_64`：
  - 不存在 → 警告 `Couldn't locate the Resonite executable.\nSet this as the game path anyways?`；
    确认则使用该目录，否则重新选；
- 保存：`settings.set('resonitePath', dir)`；后端 `resonite_path_changed`
  command 更新 manager base_dest（fire-and-forget）。

### 路径校验

- `ModsPage` 在 mount 和 settings 变化时调用 `verify_resonite_path`：
  - 无设置 → `resonitePathExists = null`，显示 `Please configure...`；
  - 设置但 `try_exists` false/异常 → false，显示 `doesn't seem to exist...`；
  - 表格和操作被禁用。
- 不校验该目录是不是 Resonite（`verify_resonite_path` 只 `try_exists`）。

### 打开目录

- Installed Mods 头部文件夹菜单调用 `open_resonite_dir(child)`：
  - `rml_mods` / `rml_libs` / `rml_config` / `Logs` / `Libraries` / 根目录；
  - 后端对 child 做 `strip_prefix("/")`、`clean()`、`starts_with(resonite_path)`
    防穿越，随后 `create_dir_all` 创建不存在目录并用 `opener` 打开。
- 没有 UI 打开单个文件或选择文件管理器。

## 9. 首次设置向导

- 显示条件：`!settings.current.setupGuideDone`；`App.vue` 直接渲染。
- 关闭持久性：`allowClosingSetupGuide` 为 false 时 `persistent`，不能点外部/
  Esc 关闭；完成后置 true，后续重新打开可关闭。
- 四步：
  1. Welcome 介绍；
  2. Resonite 路径（`ResonitePathSetting`，自动/手动）；
  3. Prerequisites：安装 RML (`com.resonitemodloader.ResoniteModLoader`) 和
     Harmony (`net.pardeike.harmony`)；两个按钮均触发安装并累加计数；
  4. Steam launch option：复制
     `-LoadAssembly Libraries/ResoniteModLoader.dll`。
- 完成后：500ms 后保存 `setupGuideDone=true`、
  `allowClosingSetupGuide=true`；若有路径且未自动发现，运行一次自动发现并
  保存 `modsAutodiscovered2=true`。
- 设置页 `Setup guide` 按钮直接把 `setupGuideDone` 设为 false（内存 reactive），
  重新显示向导；不持久化该 false，重启后不会再次显示（除非持久值仍 false）。
- 已知限制：
  - 不强制安装 RML/Harmony 才能 Next；
  - `prereqsInstalled` 仅统计本次点击成功次数，不读取已安装状态；
  - 向导中 `modStore.load()` 未 catch；
  - `step` 初始 0 与 step item 的字符串 value 依赖 Vuetify 行为。

## 10. Mod 作者工具（SHA-256）

- 侧栏按钮仅在设置 `modAuthorTools=true` 时显示；页面本身无权限检查，可通过
  hash 直接访问 `/author-tools`。
- 选择文件：
  - `Select file` 打开系统文件选择器（`open()` 无 filters）；
  - 或把文件拖到页面：`tauri://drag-over` 显示全屏 overlay，`drag-drop` 取
    `paths[0]` 后直接计算，`drag-leave` 关闭 overlay。
- 前端调用 `invoke('hash_file', { path })`，按钮/字段 loading；显示
  `Calculating...` 后替换为结果。
- 后端：
  - `tokio::fs::metadata` 检查路径存在且是文件；目录返回
    `The supplied path isn't a file. Hashing of directories isn't supported.`；
  - `spawn_blocking` 用 `std::fs::File` + `std::io::copy` 流式 SHA-256；
  - 返回小写十六进制。
- UI 显示校验和（readonly）、可复制按钮、文件路径 hint；复制按钮在 loading
  时隐藏。
- 失败清空校验和/路径并 `notify.error('Error hashing file', ...)`。
- 与 Mod 安装无关，不写入 manifest 或 DB。

## 11. 设置

### General

| 设置 | 控件 | 行为 |
| --- | --- | --- |
| Theme | Dropdown：System/Light/Dark | `theme=null` 跟随系统 `prefers-color-scheme`；立即切换 `v-app :theme` |
| Resonite path | ResonitePathSetting | 自动/手动选择，写入 `resonitePath` 并通知后端更新 manager |
| Use system notifications | Switch | `nativeNotifications`；关闭后通知退化到对话框 |
| Group Mod Index by category | Switch | `groupModIndex`；影响 All Mods 表格分组 |
| Show deprecated mods | Switch | `showDeprecated`；影响表格过滤 |
| Setup guide | Button | 直接把 reactive `setupGuideDone=false`，重新显示向导 |

### Advanced

| 设置 | 控件 | 行为 |
| --- | --- | --- |
| Custom manifest URL | TextSetting + URL 校验 | 空则 unset；非空写入 `manifestUrl`；下次加载/发现生效 |
| Connection timeout | NumberSetting 5–120 秒，required | 写入 `connectTimeout`；通知后端重建 HTTP client（connect timeout） |
| Show mod authoring tools | Switch | 控制侧栏 Author Tools 项 |
| Show console | Switch | 控制侧栏 Console 项 |

- 设置写入 `.settings.dat`，通过前端 `settings.set/unset` 持久化（`store.save`）。
- 包括 `modsPerPageGrouped`/`modsPerPageUngrouped`（由表格分页更新写入）和
  `setupGuideDone`/`allowClosingSetupGuide`/`modsAutodiscovered2`（向导/发现
  写入）以及 `theme` 等。
- 修改 `connectTimeout` 后前端调用 `connect_timeout_changed`，后端用新值重建
  client 并通过 `set_http_client` 更新 manager 的 downloader；manifest 下载使用
  manager 的 http_client（`manifest::Client::new` 传入 clone），所以也会应用。
- `theme` 的 null 值通过 `settings.set('theme', null)` 持久化为 null。

## 12. 应用自动更新

- 前端 `UpdateDialog` 挂载即 `check()`（`@tauri-apps/plugin-updater`），没有设置
  开关或延迟。
- 有更新：
  - 弹 persistent 对话框，显示 `Resolute v{version} is available!`、询问是否
    安装；
  - 用 `renderMarkdown(update.body)` 渲染 release notes（sanitize，链接新窗口）；
  - `Not now` 关闭；`Update` 调 `update.downloadAndInstall()` 后 `relaunch()`；
  - 安装失败通知 `Error installing update` 并记录日志。
- 更新源：`tauri.conf.json` 的 `updater.endpoints` →
  `https://github.com/Gawdl3y/Resolute/releases/latest/download/latest.json`；
  签名验证用配置的 minisign 公钥。
- 检查失败只记录日志，不打扰用户。
- 没有手动检查、跳过版本、更新通道选择。

## 13. 控制台（会话日志）

- 侧栏 `Console` 仅在设置 `console=true` 时显示；路由 `/log` 可直接访问。
- `SessionLogPage`：
  - 挂载时注册 `attachLogger` 实时追加日志（每行经 `format` 转 HTML）；
  - `invoke('get_session_log')` 读当前日志文件中本次会话部分（从最近一条以
    `initializing` 结尾的行开始）；
  - 文本可选择（`.text-selectable`）；
  - 头部 `Open log folder` 调 `open_log_dir` 用系统文件管理器打开日志目录。
- 日志格式着色：
  - 标准前缀 `[时间][级别][target][...]` 经正则拆分，级别着色：
    ERROR 红、WARN 黄、INFO 次要、DEBUG/TRACE 灰；
  - 非匹配行只做 HTML 转义。
- 旧轮转文件（release 模式 KeepAll）不显示；没有搜索/过滤/导出。

## 14. 关于与外部链接

- About 页展示图标、版本（debug 标记）、作者链接、Ko-fi 支持链接、GitHub
  源码链接。
- 外部链接使用普通 `<a target="_blank">`；在 Tauri WebView 中打开，由 shell
  插件/系统默认浏览器处理（配置允许 `shell:allow-open`）。
- 没有内置浏览器。

## 15. 单实例、Deep Link、窗口

- 单实例：第二个进程启动时，参数被转发给已有实例；如果参数是 `resolute://...`
  URL，会导航已有主窗口并尝试聚焦；普通重复启动不带 URL 时只记录日志。
- Deep Link：
  - URL scheme `resolute`，通过 `open_route` 把 `url.path()` 设为 hash
    fragment 导航；
  - 例：`resolute://mods/installed/com.example.mod` 的具体 path 取决于 URL
    解析；路由解析在 `Navigate::open_url` 中不做额外拼接；
  - 没有内置路由校验；无效路由由 Vue Router 处理（无匹配组件则空白）。
- 窗口位置/大小/最大化由 `window-state` 插件恢复；主窗口最小 900×600；
  关闭退出，无托盘。
- 主题跟随系统或手动 Light/Dark，Vuetify 默认主题色；全局 CSS 提供链接颜色、
  Roboto Mono、ResoGrad 动画。

## 16. 系统通知

- 设置 `nativeNotifications` 默认 true。
- `notify.success/info/error` 统一走 `useNotifications().message`：
  - 原生通知可用且权限授予且非强制 alert → `sendNotification`；
  - 否则 → 原生对话框（`plugin-dialog` `message`）。
- 错误通知默认 `alert: true`，总是对话框。
- 安装/卸载/更新/批量更新/发现/哈希失败等都会触发对应通知。
- 通知不包含图标（`icon` 只传给 dialog 分支）。

## 17. 非功能行为

- 没有登录、账号、远端同步、fallback manifest 镜像、代理设置。
- 没有崩溃恢复、下载断点续传、下载取消、并发下载限制。
- 没有自动更新 Mod；需要用户点击刷新/更新。
- 没有数据迁移 UI；数据库迁移在打开时自动执行。
- 日志和设置文件不加密；`resonitePath`/manifest URL 等以明文 JSON 存储。
- 不收集遥测；除了下载 manifest/artifacts 和更新检查，不发起网络请求。
- 文件权限沿用进程用户权限；没有提权逻辑。

## 18. 规划功能（代码中尚未实现）

README 的 Planned 列表：

1. **Mod disabling/reenabling**
   - 代码里只有 `ModArtifact::new_unrecognized` 对 `.disabled` 文件名拆分
     `filename` / `override_filename`；
   - `override_filename` 没有被 `dest_within`/下载/删除逻辑使用；
   - UI 没有 enable/disable 按钮；`ResoluteMod.active` 字段未参与操作。
2. **Drop mod file to install**
   - 拖放事件只在 `ModAuthorToolsPage` 中用于 SHA-256；
   - 没有把文件移动到 rml_mods 或创建 Mod 记录的逻辑。
3. **ResoniteModLoader/Harmony alerts**
   - 设置向导只提供安装按钮，没有检查已安装版本/是否过期；
   - 没有启动前检查或警告。
4. **Deprecated mod / mismatched platform alerts**
   - 只有 deprecated 过滤/红色样式/删除线；没有“平台不匹配”提示或安装阻止。
5. **Dependency resolution**
   - 依赖/冲突只在详情显示；不自动安装、不阻止、不计算冲突。
6. **CLI**
   - 只有 clap 的 `--help`/`--version` 和可选 `resolute://` 位置参数；
   - 没有无 GUI 的安装/更新/发现子命令。

## 19. 当前未覆盖的真实使用问题（代码观察）

- 没有安装前验证 Resonite 目录是否真的是游戏目录（仅前端 `verify_resonite_path`
  查存在）。
- 没有 RML/Harmony 版本检查、Mod 平台兼容检查。
- 没有 Mod 版本校验与 manifest 的 `release_url`/changelog 展示。
- 后端没有 `get_mod` command；数据库的 `get_mod` 仅库 API。
- 没有卸载全部/清理孤立 artifact 的 UI。
- 没有下载进度显示；`progress` 回调语义本身是每 chunk 大小而非累计值。
- 没有单元测试/集成测试；CI 仅构建和 lint。
