# 源码与配置逐文件索引

统计基于快照 `ac79045`。行数为 `wc -l` 统计，供快速定位规模。

## 根目录与构建配置

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `Cargo.toml` | 9 | workspace：`resolute` + `tauri-app`；release profile（thin LTO、1 codegen unit、panic abort、strip debuginfo） |
| `clippy.toml` | 1 | 允许重复依赖 `bitflags`、`redb`、`winreg` |
| `rustfmt.toml` | 2 | `hard_tabs = true`、`max_width = 120` |
| `.editorconfig` | — | 全局 tab/UTF-8/LF/去尾随空格；YAML 2 空格；Markdown 保留尾随空格 |
| `package.json` | 49 | 前端依赖与脚本（`dev`/`build`/`tauri`/`lint`/`format`） |
| `package-lock.json` | — | npm 锁定文件 |
| `vite.config.js` | 24 | Vite root=ui、Vue/Vuetify 插件、端口 1420、`TAURI_DEV_HOST` HMR 1430 |
| `eslint.config.js` | 24 | ESLint flat config：vue3-recommended + prettier-vue；忽略 `ui/dist`、`target` |
| `prettier.config.js` | 7 | `useTabs`、`singleQuote` |
| `.prettierignore` | — | 忽略 `LICENSE.md`、`crates/tauri-app/gen` |
| `.gitignore` | — | 忽略日志、target、node_modules、dist、编辑器文件等 |
| `.vscode/extensions.json` | 9 | 推荐 Volar、Tauri、rust-analyzer、ESLint、Prettier |
| `LICENSE.md` | — | GPL-3.0 全文（应用） |
| `README.md` | — | 项目介绍、功能/Planned、下载、贡献指南、目录说明、许可证 |

## `crates/resolute`（库）

| 文件 | 行数 | 作用与关键内容 |
| --- | ---: | --- |
| `crates/resolute/Cargo.toml` | 32 | 库版本 0.7.0、LGPL-3.0-or-later；依赖；features `db`/`migrate`/`models_v1` |
| `crates/resolute/LICENSE.md` | — | LGPL-3.0 全文 |
| `crates/resolute/src/lib.rs` | 83 | 模块导出；严格 crate lint；`Error`/`Result` 重导出 |
| `crates/resolute/src/error.rs` | 78 | `Error` 枚举（请求、HTTP、IO、路径、semver、JSON、校验、未知版本、未安装、artifact、数据库、item not found 等）；`Result` 别名 |
| `crates/resolute/src/db.rs` | 137 | `ResoluteDatabase<'a>` 封装 native_db/redb；打开/创建/迁移、get/store/remove；`MODELS`（当前 + v1） |
| `crates/resolute/src/manifest.rs` | 307 | 默认 manifest URL；`Client` 下载/缓存/过期/回退/解析；`ClientBuilder`；`Config`；完整原始 JSON 模型 |
| `crates/resolute/src/discover.rs` | 268 | Steam AppID `2519830` 发现；按 SHA-256 扫描；按 `rml_mods`/`rml_libs` 文件名扫描并生成未识别模型 |
| `crates/resolute/src/models/mod.rs` | 5 | feature 控制 v1 模块、导出 v2 |
| `crates/resolute/src/models/v1.rs` | 154 | 旧版数据库模型（无 active/changelog/overrideFilename）；v1/v2 双向转换 |
| `crates/resolute/src/models/v2.rs` | 525 | 当前模型：常量、`load_manifest`、`ResoluteMod`/`ModAuthor`/`ModVersion`/`ModArtifact`、未识别构造、路径计算、Display/From |
| `crates/resolute/src/manager/mod.rs` | 350 | `ModManager`：get_installed/get_all/mark_installed、install/update/uninstall、discover、set_base_dest/set_http_client；`LoadedMods` |
| `crates/resolute/src/manager/artifacts.rs` | 168 | `delete`/`rename` 辅助；`ArtifactError`、`ArtifactAction`、`ArtifactErrorVec`、错误映射 trait |
| `crates/resolute/src/manager/download.rs` | 345 | `Downloader`/Builder；事务式 `download_version`；流式 `download` + SHA-256；`DownloadedArtifact`、`FinalizedArtifact`（finalize/cancel/undo/delete_old） |
| `crates/resolute/src/manager/delete.rs` | 87 | `Deleter`：删版本、删单个 artifact、删除旧/新版本路径差集 |

## `crates/tauri-app`（应用后端）

| 文件 | 行数 | 作用与关键内容 |
| --- | ---: | --- |
| `crates/tauri-app/Cargo.toml` | 54 | 应用 0.8.3、GPL-3.0；Tauri/插件/工具依赖；`custom-protocol` feature |
| `crates/tauri-app/build.rs` | 3 | `tauri_build::build()` |
| `crates/tauri-app/tauri.conf.json` | 50 | identifier/productName/version、Vite dev/build 命令、CSP、主窗口、bundle、deep-link、updater |
| `crates/tauri-app/capabilities/main.json` | 26 | 主窗口权限（event/path/deep-link/dialog/fs/log/notification/process/shell/store/updater） |
| `crates/tauri-app/capabilities/error.json` | 7 | 错误窗口权限（log/process restart/shell open） |
| `crates/tauri-app/src/main.rs` | 496 | CLI、Tauri Builder、插件、handler、setup、init、单实例、目录创建、自动发现、错误窗口、HTTP/manifest 配置、Navigate |
| `crates/tauri-app/src/settings.rs` | 47 | `.settings.dat` 的 `get`/`require`/`set` |
| `crates/tauri-app/src/commands/mod.rs` | 6 | commands 子模块声明 |
| `crates/tauri-app/src/commands/manager.rs` | 139 | 5 个 manager command（加载/安装/替换/卸载） |
| `crates/tauri-app/src/commands/discover.rs` | 54 | Resonite 路径发现、已安装 Mod 发现 command |
| `crates/tauri-app/src/commands/system.rs` | 172 | show_window、AppInfo、路径验证、hash_file、session log、打开目录 |
| `crates/tauri-app/src/commands/settings.rs` | 30 | `resonite_path_changed`、`connect_timeout_changed` |
| `crates/tauri-app/gen/schemas/*.json` | — | Tauri 自动生成的 ACL/plugin/capability schema（6 个文件），非业务代码 |
| `crates/tauri-app/icons/*` | — | Tauri 应用图标（Windows Square/StoreLogo、PNG、ICO、ICNS） |

## `ui`（Vue 前端）

### 入口与根组件

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/index.html` | 13 | 主页面，挂载 `#app`，加载 `src/main.js` |
| `ui/error.html` | 13 | 初始化错误页面，加载 `src/error.js` |
| `ui/src/main.js` | 67 | 应用信息、日志桥接、路由、Pinia/Vuetify、生产模式禁用右键/选择 |
| `ui/src/error.js` | 21 | 错误页独立 Vue/Vuetify 启动 |
| `ui/src/ErrorApp.vue` | 89 | 初始化失败 UI：错误详情、复制、Relaunch、View logs |
| `ui/src/AppWrapper.vue` | 9 | Suspense 包装 `App` |
| `ui/src/App.vue` | 47 | `settings.init()`、系统/手动主题、`show_window`、全局对话框 |
| `ui/src/sidebar-bus.js` | 4 | mitt 事件总线（侧栏 toggle） |
| `ui/src/util.js` | 112 | GitHub 常量、`renderMarkdown`、`escapeHTML`、`wrappableCamelCase`、禁用右键/文本选择 |
| `ui/src/styles/global.css` | 79 | 基础样式、链接、等宽字体、可选文本、ResoGrad 动画 |

### Composables / Store / Structs

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/src/composables/app.js` | 38 | 全局应用信息 refs 与 `init()` |
| `ui/src/composables/settings.js` | 90 | `.settings.dat` 响应式镜像、默认值、set/unset/persist、后端同步 side effect |
| `ui/src/composables/notifications.js` | 94 | 通知/对话框回退、权限请求、info/success/error 包装 |
| `ui/src/stores/mods.js` | 336 | Pinia mod store：加载/安装/卸载/更新/发现、operations 状态、通知 |
| `ui/src/structs/mod.js` | 287 | `ResoluteMod`、`ModAuthor`、`ModVersion`、`ModArtifact` 类与派生属性、toJSON |

### 公共组件

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/src/components/AppSidebar.vue` | 93 | 导航栏、条件入口（作者工具/控制台）、折叠/展开、总线事件 |
| `ui/src/components/AppHeader.vue` | 56 | 标题栏、返回按钮、actions/extension 插槽、进度条、history 返回状态 |
| `ui/src/components/SidebarItem.vue` | 21 | 侧栏导航项 + tooltip |
| `ui/src/components/SimpleTooltip.vue` | 14 | 统一 500ms tooltip 包装 |
| `ui/src/components/IconButton.vue` | 14 | 图标按钮 + tooltip + attrs 透传 |
| `ui/src/components/ClickableSpan.vue` | 21 | 可点击 span（click/space/enter） |
| `ui/src/components/TextCopier.vue` | 56 | 复制文本、Copied 状态、tooltip 延迟重置 |
| `ui/src/components/CopyButton.vue` | 24 | 复制按钮（隐藏空文本/加载中） |
| `ui/src/components/UpdateDialog.vue` | 123 | 自动更新检查、Markdown 日志、下载安装并重启 |
| `ui/src/components/SetupGuideDialog.vue` | 257 | 四步首次向导（欢迎、路径、RML/Harmony、Steam 启动项） |

### 页面

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/src/components/pages/AboutPage.vue` | 54 | 关于页：版本、作者、支持/源码链接 |
| `ui/src/components/pages/AllModsPage.vue` | 28 | Mod 索引页面（ModsPage 配置 + store.load） |
| `ui/src/components/pages/InstalledModsPage.vue` | 210 | 已安装页：过滤、打开目录菜单、发现、全部更新、批量结果通知 |
| `ui/src/components/pages/ModsPage.vue` | 235 | 列表通用壳：header actions、路径告警、动态表格高度、详情路由、自动发现 |
| `ui/src/components/pages/ModAuthorToolsPage.vue` | 111 | SHA-256 校验工具：文件对话框、拖放、复制 |
| `ui/src/components/pages/SessionLogPage.vue` | 93 | 控制台：get_session_log、attachLogger、HTML 着色、打开日志目录 |
| `ui/src/components/pages/SettingsPage.vue` | 106 | General/Advanced 设置页、主题/路径/通知/分组/弃用/工具/控制台/自定义 manifest/超时 |

### 设置控件

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/src/components/settings/DropdownSetting.vue` | 30 | v-select 设置绑定与保存 |
| `ui/src/components/settings/NumberSetting.vue` | 96 | 数字设置（float/min/max 规则、保存/取消设置） |
| `ui/src/components/settings/ResonitePathSetting.vue` | 101 | 路径只读字段、自动检测、文件夹选择及 exe 校验循环 |
| `ui/src/components/settings/SwitchSetting.vue` | 26 | v-switch 设置保存 |
| `ui/src/components/settings/TextSetting.vue` | 43 | 文本设置（rules 校验、空值 unset） |

### Mod 组件

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `ui/src/components/mods/ModTable.vue` | 289 | Vuetify 数据表：分组/过滤/分页/展开收起、行操作、版本状态列 |
| `ui/src/components/mods/ModDetailsDialog.vue` | 207 | Mod 详情弹窗：版本选择、作者/标签/artifact/依赖/冲突、安装/更新/卸载 |
| `ui/src/components/mods/ModInstaller.vue` | 42 | 安装逻辑作用域插槽组件（mod/version、busy/installing/emits） |
| `ui/src/components/mods/ModUninstaller.vue` | 45 | 卸载逻辑 + 确认对话框作用域插槽组件 |
| `ui/src/components/mods/ModUpdater.vue` | 42 | 更新逻辑作用域插槽组件 |
| `ui/src/components/mods/ModVersionStatus.vue` | 58 | 版本文字/图标/tooltip/状态颜色 |
| `ui/src/components/mods/ModVersionInfoPanels.vue` | 58 | 折叠面板：Artifacts / Dependencies / Conflicts |
| `ui/src/components/mods/ModArtifactsTable.vue` | 61 | Artifact 表：文件名/目标/URL/校验和复制 |
| `ui/src/components/mods/ModAuthors.vue` | 42 | 作者卡片列表、头像、支持链接 |
| `ui/src/components/mods/ModDependenciesTable.vue` | 42 | 依赖/冲突表（显示已知名称、semver 约束） |
| `ui/src/components/mods/ModTags.vue` | 95 | 分类/flags/平台/tags chips 与颜色映射 |

### 资源

| 路径 | 说明 |
| --- | --- |
| `ui/public/favicon.ico` | 浏览器 favicon |
| `ui/src/assets/logo.png` | About 页 big logo |
| `ui/src/assets/logo.svg` | icon 资源（构建中由 Vue 处理） |
| `.github/images/logo-512.png` | README logo |
| `.github/images/screenshot.png` | README 界面截图 |

## `.github` 工作流与配置

| 文件 | 行数 | 作用 |
| --- | ---: | --- |
| `.github/workflows/test.yml` | 74 | push/workflow_call：clippy、eslint changed files、prettier changed files、调用构建 |
| `.github/workflows/build-tauri-app.yml` | 109 | 可复用跨平台构建：Linux x64、Windows x64、macOS universal；tauri-action 发布 |
| `.github/workflows/release.yml` | 86 | tag 触发：test + changelog action + draft release / updater JSON |
| `.github/FUNDING.yml` | 2 | GitHub Sponsors / Ko-fi |

## 未包含在仓库中的生成物

- `ui/dist`（Vite 构建输出，`.gitignore` 忽略）
- `target`（Cargo 构建输出）
- `node_modules`
- Tauri 生成的 build 中间文件（除 `gen/schemas` 外）

## 代码规模概览

- Rust 库：约 2,400 行（含模型和 manager）
- Tauri app：约 950 行（含 16 个 command）
- Vue/JS/CSS：约 3,800 行（组件 + store + util + 样式）
- 配置、工作流、README、许可证：约 1,000+ 行
- 合计（排除 lockfile、生成 schema、图标）：约 7,000 行手写代码/配置
