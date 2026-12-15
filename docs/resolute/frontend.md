# 前端基础：启动、路由、状态与工具

## 技术栈与入口

`package.json`：

| 依赖 | 版本 | 用途 |
| --- | --- | --- |
| `vue` | ^3.5.13 | UI 框架（Composition API + `<script setup>`） |
| `vuetify` | ^3.7.15 | Material 组件库 |
| `vue-router` | ^4.5.0 | 路由（hash history） |
| `pinia` | ^3.0.1 | Mod 状态 store |
| `@mdi/js` | ^7.4.47 | SVG 图标 |
| `marked` | ^15.0.7 | 更新日志 Markdown 渲染 |
| `dompurify` | ^3.2.4 | HTML 消毒 |
| `semver` | ^7.7.1 | 前端版本比较/排序 |
| `mitt` | ^3.0.1 | 侧栏事件总线 |
| `@fontsource/roboto-mono` | ^5.2.5 | 日志/校验和等宽字体 |
| `@tauri-apps/api` | ^2.3.0 | `invoke`、path、event |
| `@tauri-apps/plugin-dialog` | ^2.2.0 | `ask` / `message` / `open` |
| `@tauri-apps/plugin-fs` | ^2.2.0 | `exists` |
| `@tauri-apps/plugin-log` | ^2.2.3 | 日志/attachConsole/attachLogger |
| `@tauri-apps/plugin-notification` | ^2.2.1 | 通知 |
| `@tauri-apps/plugin-process` | ^2.2.0 | `relaunch` |
| `@tauri-apps/plugin-shell` | ^2.2.0 | 外部能力（配置声明） |
| `@tauri-apps/plugin-store` | ^2.2.0 | `LazyStore` |
| `@tauri-apps/plugin-updater` | ^2.5.1 | 应用更新 |

开发依赖：Vite 6、`@vitejs/plugin-vue`、`vite-plugin-vuetify`、ESLint 9、
`eslint-config-prettier`、`eslint-plugin-prettier-vue`、`eslint-plugin-vue`、
Prettier 3.5.3、`@tauri-apps/cli` 2.3.1、`@eslint/eslintrc`。

npm scripts：

```text
dev          vite
build        vite build
preview      vite preview
tauri        tauri
lint         eslint .
lint:fix     eslint --fix .
format       prettier --write .
format:check prettier --check .
```

`vite.config.js`：

- `root: './ui'`
- 插件 `vue()` + `vuetify({ autoImport: true })`
- `clearScreen: false`
- dev server `port: 1420`、`strictPort: true`
- host 来自 `process.env.TAURI_DEV_HOST`；设置时 `host = host`，并启用 HMR
  `protocol: 'ws'`、`port: 1430`、同一 host。
- `TAURI_DEV_HOST` 不存在时 `host: false`（Vite 默认只监听 localhost）。

`ui/index.html` 只有 `<div id="app">` 和 module script `src/main.js`；
`ui/error.html` 类似，加载 `error.js`。

## `main.js` 启动序列

1. `const app = useApp()`。
2. `await app.init()`：`invoke('get_app_info')`，写入全局 refs。
3. 若 `app.debug.value`，`await attachConsole()`，把前端 console 输出接到
   Tauri 日志。
4. 创建 router（`createWebHashHistory()`）并配置路由。
5. `createApp(AppWrapper).use(router).use(createPinia()).use(createVuetify(...)).mount('#app')`。
6. 若非 debug，调用 `disableContextMenu()` 和 `disableTextSelection()`。

Vuetify 配置：

```js
icons: { defaultSet: 'mdi', aliases, sets: { mdi } }
theme: { cspNonce: 'cEStTGt8qsTHCwfCKZ5ecUbba33gWfrY' }
```

没有自定义 Vuetify 主题色；使用默认主题的 light/dark。

引入样式顺序：`@fontsource/roboto-mono/300.css`、`400.css`、`vuetify/styles`、
`./styles/global.css`。

## 路由

hash history 路由表：

| Path | 组件 | 说明 |
| --- | --- | --- |
| `/` | redirect `/mods` | 根路径重定向 |
| `/mods` | `AllModsPage` | Mod 索引 |
| `/mods/installed` | `InstalledModsPage` | 已安装列表 |
| `/mods/installed/:mod` | `InstalledModsPage` | 已安装列表 + 详情弹窗（由 `ModsPage` 检测 `route.params.mod`） |
| `/mods/:mod` | `AllModsPage` | Mod 索引 + 详情弹窗 |
| `/author-tools` | `ModAuthorToolsPage` | 作者工具 |
| `/log` | `SessionLogPage` | 控制台 |
| `/about` | `AboutPage` | 关于 |
| `/settings` | `SettingsPage` | 设置 |

无 404 路由。Detail 弹窗不是独立路由组件，而是 `ModsPage` 根据 `route.params.mod`
条件渲染 `ModDetailsDialog`。

路由切换不会自动重新加载数据；`ModsPage` 只在组件 `onMounted` 时按需加载。

## `AppWrapper.vue` 与 `App.vue`

`AppWrapper.vue`：

```vue
<Suspense>
  <App />
</Suspense>
```

`App.vue`：

- `<script setup>` 顶层 `await settings.init()`。`AppWrapper` 的 Suspense 等待
  这个异步 setup 完成；在此之前页面空白。
- `window.matchMedia('(prefers-color-scheme: dark)')` 得到 `systemTheme` ref。
- `theme` 计算属性：`settings.current.theme ?? systemTheme.value`。
- 模板：

```vue
<v-app :theme>
  <v-layout class="rounded rounded-md">
    <AppSidebar />
    <router-view />
  </v-layout>
  <UpdateDialog />
  <SetupGuideDialog v-if="!settings.current.setupGuideDone" />
</v-app>
```

- `onMounted`：
  - `info('App mounted - showing main window')`
  - 50ms 后 `invoke('show_window')`（不等待结果）
  - 监听系统主题变化并更新 `systemTheme`
- `onUnmounted`：移除 matchMedia 监听。
- 没有全局错误边界；未捕获异常交给 WebView/日志。

## Composables

### `useApp()`（`composables/app.js`）

模块级单例 refs：

```js
name, identifier, version, tauriVersion, debug
```

`init()`：

```js
const info = await invoke('get_app_info');
name.value = info.name;
identifier.value = info.identifier;
version.value = info.version;
tauriVersion.value = info.tauriVersion; // 后端实际字段是 tauri_version
debug.value = info.debug;
return info;
```

`tauriVersion` 因字段命名不匹配通常为 `undefined`；当前 UI 未展示它。

### `useSettings()`（`composables/settings.js`）

模块级单例：

```js
let store;
let storeUnlisten;
const currentSettings = reactive({
  resonitePath: null,
  manifestUrl: null,
  connectTimeout: 10,
  theme: null,
  nativeNotifications: true,
  groupModIndex: true,
  modsPerPageGrouped: -1,
  modsPerPageUngrouped: 25,
  showDeprecated: false,
  modAuthorTools: false,
  console: false,
  setupGuideDone: false,
  allowClosingSetupGuide: false,
  modsAutodiscovered2: false,
});
```

共 14 个默认 key：

| Key | 默认 | 用途 |
| --- | --- | --- |
| `resonitePath` | null | Resonite 安装目录 |
| `manifestUrl` | null | 自定义 manifest URL（不设置则默认 Modding Group manifest） |
| `connectTimeout` | 10 | HTTP 连接超时秒数（可 5–120） |
| `theme` | null | 主题；null=跟随系统，`light`/`dark` |
| `nativeNotifications` | true | 使用系统通知 |
| `groupModIndex` | true | Mod 索引按分类分组 |
| `modsPerPageGrouped` | -1 | 分组表格每页数量；-1 表示全部 |
| `modsPerPageUngrouped` | 25 | 未分组表格每页数量 |
| `showDeprecated` | false | 显示已弃用 Mod |
| `modAuthorTools` | false | 侧栏显示作者工具 |
| `console` | false | 侧栏显示控制台 |
| `setupGuideDone` | false | 首次设置向导已完成 |
| `allowClosingSetupGuide` | false | 允许关闭向导弹窗（完成后置 true） |
| `modsAutodiscovered2` | false | 已执行过自动发现（v2 标记） |

方法：

- `init()`：
  - 如果已有 `store`：记录日志并调用 `storeUnlisten()` 移除旧监听。
  - `store = new LazyStore('.settings.dat')`（同一文件路径，前端通过 Tauri store
    插件访问）。
  - `storeUnlisten = await store.onChange((key, val) => currentSettings[key] = val)`
  - `entries = await store.entries()`，逐个写入 `currentSettings`。
  - 不会先重置 `currentSettings`，因此未持久化的旧值可能保留。
- `set(setting, value, persistNow = true)`：
  - `store.set(setting, value)`；
  - 记录 info 日志（模板字符串打印 value）；
  - `persistNow` 时 `await persist()`（`store.save()`）；
  - 若 `setting === 'resonitePath'`，`invoke('resonite_path_changed')`（不 await）；
  - 若 `setting === 'connectTimeout'`，`invoke('connect_timeout_changed')`（不 await）。
- `unset(setting, persistNow = true)`：`store.delete`，`persistNow` 时保存。没有
  后端同步 side effect。
- `persist()`：`store.save()`。

注意：`set` 的 side-effect `invoke` 不是 `await`，错误会被忽略（未处理的 promise
rejection）；`settings.set` 写 `theme` 等不影响后端的 key 也会持久化到同一个文件。

### `useNotifications()`（`composables/notifications.js`）

`message(type, title, msg, { icon = null, alert = false } = {})`：

1. 若 `alert === true` 或 `!settings.current.nativeNotifications` 或通知权限
   请求失败/拒绝：调用 `@tauri-apps/plugin-dialog` 的 `message(msg, { title, icon, kind })`。
   - `kind = type === 'success' ? 'info' : type`。
2. 否则调用 `sendNotification({ title, body: msg })`。

包装：

- `info(...)` → `message('info', ...)`
- `success(...)` → `message('info', ...)`（注意：不是 `'success'`）
- `error(...)` → `message('error', ..., { icon, alert: true })`（默认强制对话框）
- `requestPermission()`：先 `isPermissionGranted()`；未授权则
  `requestNotificationPermission() === 'granted'`。

注意：`message` 的 `icon` 只传给对话框分支，不传给 `sendNotification`。

## Pinia Mod Store（`stores/mods.js`）

`defineStore('mods', () => { ... })` setup store。

### 状态

| 名称 | 类型 | 说明 |
| --- | --- | --- |
| `mods` | `ref(null)` | `{ [id]: ResoluteMod }`；后端加载后替换 |
| `loading` | `ref(false)` | 正在 `load_all_mods` |
| `loadingInstalled` | `ref(false)` | 正在 `load_installed_mods` |
| `discovering` | `ref(false)` | 正在发现已安装 Mod |
| `hasLoaded` | `ref(false)` | 至少成功 load 一次 |
| `hasLoadedInstalled` | `ref(false)` | 至少成功 loadInstalled 一次 |
| `operations` | `reactive({})` | `{ [modId]: 'install'|'uninstall'|'update', updateAll: true }` |

### 方法

#### `load(bypassCache = false, alert = true)`

- `loading` 已 true → `throw new Error('Already loading mods.')`。
- 日志 `Requesting mod load, bypassCache = ...`。
- `invoke('load_all_mods', { bypassCache })` 得 `{ mods: newMods, removed }`。
- 每个 `newMods[id] = new ResoluteMod(newMods[id])`。
- 如果当前 `mods.value` 存在且有 `removed`：从旧 `mods.value` 删除 removed
  的 key（随后 `this.$patch({ mods: newMods })` 又会整体替换，因此该删除仅
  对 `newMods` 未包含的 id 有意义）。
- `hasLoaded = true`，日志数量，`this.$patch({ mods: newMods })`。
- 返回 `newMods`。
- 失败：日志 error；`alert` 为 true 时 `notify.error('Error loading mods', 'Error loading mod list:\n' + err)`；
  重新抛出。
- finally `loading = false`。

#### `loadInstalled()`

- `loadingInstalled` 已 true → throw。
- `invoke('load_installed_mods')`，构造 `ResoluteMod`，同样处理 `removed`。
- `hasLoadedInstalled = true`，`$patch({ mods: newMods })`。
- 失败总是通知错误并抛出；finally 清 flag。
- 没有 `alert` 参数。

#### `install(mod, version)`

- `mod` 可为 ID 字符串或对象；字符串从 `mods.value[id]` 取。
- `version` 缺省 `mod.latestVersion`；字符串 `mod.versions[version]`。
- `operations[mod.id] = 'install'`。
- `invoke('install_mod_version', { rmod: mod, version })`。
- 成功：`mod.installedVersion = version`（在前端对象上更新），
  `notify.success('Mod installed', ...)`（不 await）。
- 失败：`notify.error('Error installing mod', ...)`，重新抛出。
- finally `operations[mod.id] = null`。

#### `uninstall(mod)`

- 支持 ID/对象；取 `mod.installedVersion`。
- `operations[mod.id] = 'uninstall'`。
- `invoke('uninstall_mod', { rmod: mod })`。
- 成功：`mod.installedVersion = null`；`notify.success('Mod uninstalled', ...)`。
- 失败：`notify.error(...)`；抛出；finally 清空。

#### `update(mod, version, alert = true)`

- 取 `oldVersion = mod.installedVersion`。
- `version` 缺省 `mod.latestVersion`；字符串则从 `mod.versions[version]` 取。
- `operations[mod.id] = 'update'`。
- 日志字符串：
  `Requesting replacement of mod ${mod.name} v${version.semver} with v${oldVersion.semver}`（日志里新旧顺序写反）。
- `invoke('replace_mod_version', { rmod: mod, version })`。
- 成功：
  - `mod.installedVersion = version`；
  - 若 alert：用 `semverLt(version.semver, oldVersion.semver)` 判断
    `downgraded` / `updated`，通知 `Mod ${action}`；
- 失败：alert 时同样用 `downgrading` / `updating` 通知；抛出。
- finally 清空 `operations[mod.id]`。

#### `discover()`

- `discovering` 已 true → throw。
- `invoke('discover_installed_mods')` 得 map，逐项构造 `ResoluteMod`。
- `this.$patch({ mods })`（整体替换）；返回 map。
- 失败 notify error 并抛出；finally `discovering = false`。
- 没有 alert 参数。

#### 忙碌判断

- `isBusy(mod)`：mod 对象取 `mod.id`；返回 `Boolean(operations?.[id])`。
- `isInstalling(mod)`：`operations[id] === 'install'`。
- `isUninstalling`：`=== 'uninstall'`。
- `isUpdating`：`=== 'update'`。

`operations` 是全局对象，`updateAll` 这个 key 不属于任何 mod id（不会让
`isBusy` 对普通 mod 返回 true）；用于批量更新的 loading 状态。

## 前端数据结构类（`structs/mod.js`）

### `ResoluteMod`

构造函数接收 Rust 返回的 JSON：

- 直接复制 `id/name/description/category/sourceLocation/website/tags/flags/platforms/active`；
  注意没有复制 `description` 的转换。
- `authors` → `ModAuthor` 数组。
- `versions`：`Object.entries(data.versions)` 转 `ModVersion`，按 semver
  **降序** 排序后 `Object.fromEntries`；因此对象 key 顺序就是版本降序。
- `installedVersion`：`data.installedVersion` 是 semver 字符串时取
  `this.versions[semver]`；否则 null。
- 没有 `changelog` 字段的容器（在 ModVersion 层丢失）。

getter：

- `isUnrecognized`：id 前缀 `dev.gawdl3y.resolute.unrecognized`。
- `isDeprecated`：`flags?.includes?.('deprecated') ?? false`。
- `latestVersion`：`Object.values(versions)[0]`。
- `hasUpdate`：无 installedVersion → false；否则
  `semverLt(installedVersion.semver, latestVersion.semver)`。
- `versionTextClass`：
  - 未安装 → `''`
  - 未识别 → `'text-blue'`
  - 有更新 → `'text-warning'`
  - 否则 → `'text-success'`
- `sortableVersionStatus`：hasUpdate → 0；installedVersion → 1；否则 2。

`toJSON()`：展开自身字段，但把 `installedVersion` 替换为
`installedVersion?.semver ?? undefined`，供 Tauri 回传 Rust 的
`Option<Version>`。`active`、`versions` 等也一并序列化。

### `ModAuthor`

字段：`name`、`url`、`icon`、`support`；构造时直接复制。

### `ModVersion`

- 字段：`semver`、`artifacts`（`ModArtifact[]`）、`dependencies`、`conflicts`、
  `releaseUrl`。
- 未复制 `changelog`。
- getter `isUnrecognized`：`semver === '0.0.0-unknown'`。
- getter `label`：未识别 `'Unknown'`，否则 semver。
- getter `inferred...` 不在此类。

### `ModArtifact`

字段：`url`、`sha256`、`filename`、`installLocation`；未复制
`overrideFilename`。

getter：

- `inferredFilename`：`new URL(url)`，取 pathname 最后一个 `/` 之后的部分；
  不处理 query/hash（`URL.pathname` 不含 query）。
- `inferredInstallLocation(category)`：`category === 'Plugins'` 返回
  `'/Libraries'`，否则返回 `'/rml_mods'`。

## 工具函数 `util.js`

### 常量

- `GITHUB_URL = 'https://github.com'`
- `REPO_URL = 'https://github.com/Gawdl3y/Resolute'`

### `renderMarkdown(markdown)`

1. 把 commit hash 转 Markdown 链接：
   正则 `/(\b|\(|\[\{)(([0-9a-f]{7})([0-9a-f]{1,33})?)\b/g`，替换为
   `$1[$3](${REPO_URL}/commit/$2)`。
2. 把 issue 号转链接：
   `/(\s|\(|\[\{)#([0-9]+)\b/g` → `$1[#$2](${REPO_URL}/issues/$2)`。
3. 把 GitHub 用户名 mention 转链接：
   `/(\s|\(|\[\{)@([a-z0-9](?:[a-z0-9]|-(?=[a-z0-9])){0,38})\b/gi`
   → `$1[@$2](${GITHUB_URL}/$2)`。
4. 自定义 `marked.Renderer` 的 `link` 方法：在生成的 `<a ` 前插入
   `target="_blank" `。
5. `marked(markdown, { renderer })` 渲染。
6. `purify.sanitize(rendered, { ADD_ATTR: ['target'] })` 返回 HTML。

用于更新日志和 `v-html`。`renderMarkdown` 不处理 null/undefined（调用方
`UpdateDialog` 对 `update.body` 调用，异常会被 catch 记录）。

### `escapeHTML(text)`

替换 `&`, `<`, `>`, `"`, `'` 为 HTML 实体。

### `wrappableCamelCase(text)`

1. `purify.sanitize(text, { ALLOWED_TAGS: ['#text'] })` 去除所有标签保留文本。
2. 在 `([a-z])([A-Z])` 之间插入 `<wbr />`，让长 CamelCase 名称可断行。

用于 ModTable 的 `v-html` 名称列。

### `disableContextMenu(node = document)`

在 `document`（或指定节点）的 `contextmenu` 捕获阶段 `preventDefault()` 并返回
`false`。

### `disableTextSelection(node = document)`

在 `selectstart` 捕获阶段：

```js
const isInput = node instanceof HTMLInputElement;
const target = evt.target;
const el = target.closest ? target : target.parentElement;
const whitelisted = Boolean(el.closest('.text-selectable'));
const blocked = isInput || !(target instanceof HTMLInputElement);
if (!whitelisted && blocked) {
  evt.preventDefault();
  window.getSelection().removeAllRanges();
  return false;
}
```

- 生产模式下禁止页面文本选择。
- 目标在 `.text-selectable` 内时允许（控制台/错误详情等）。
- 目标是 `HTMLInputElement` 时即使没有 `.text-selectable` 也允许选择（`blocked`
  为 false）。
- 普通节点被禁止。

## 全局样式 `styles/global.css`

- `:root`：`cursor: default`；`font-synthesis: none`；
  `text-rendering: optimizeLegibility`；`overflow-y: auto`；WebKit/Moz 字体平滑
  和 text-size-adjust；定义 `--theme-primary-lighten-1/2` RGB 变量。
- `:root, body, #app`：`width: 100%; height: 100%`。
- 链接：使用主题 primary 颜色，hover/focus 用 lighten 颜色，0.28s 过渡。
- `pre`：Roboto Mono，14px。
- `.text-selectable`：`cursor: auto !important`。
- `.text-mono`：Roboto Mono 14px，并覆盖 `.v-field` 字号。
- `.text-resograd`：46deg 多色渐变文字（青、紫、红、绿），`background-size: 500%`，
  `background-clip: text`，透明文字填充，60s 无限 `resograd-slide` 动画。
  用于 About 页“Resolute”标题。

没有其他全局重置或 CSS 变量主题；Vuetify 默认样式承担大部分视觉。

## 初始化错误页入口

`ui/src/error.js`：

- 独立于主应用的 Vue 入口，不引入 router/pinia。
- 引入 `vuetify/styles`、Roboto Mono、`global.css`。
- `createApp(ErrorApp).use(createVuetify({ icons mdi, no custom nonce })).mount('#app')`。
- 错误页面自己的 CSP/能力见 [tauri-app.md](tauri-app.md#capabilities)。
