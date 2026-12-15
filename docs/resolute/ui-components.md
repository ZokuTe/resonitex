# UI 组件与页面

所有组件位于 `ui/src/components/`，页面位于 `components/pages/`，Mod 组件位于
`components/mods/`，设置控件位于 `components/settings/`。组件全部使用 Vue
`<script setup>`，没有 TypeScript。

## 布局与公共组件

### `AppSidebar.vue`

- `v-navigation-drawer`：`permanent`、`width="180"`、`:rail="!isExpanded"`。
- 顶部 `v-list nav`：
  - `Mod Index` → `/mods`，图标 `mdiPackageDown`
  - `Installed Mods` → `/mods/installed`，图标 `mdiPackageCheck`
  - `Author Tools` → `/author-tools`，仅 `settings.current.modAuthorTools` 为真
    时显示，图标 `mdiToolbox`
  - `Console` → `/log`，仅 `settings.current.console` 为真时显示，图标
    `mdiConsole`
  - `About` → `/about`，图标 `mdiInformation`
  - `Settings` → `/settings`，图标 `mdiCog`
- 底部 `#append`：折叠/展开项，图标 `mdiMenuOpen`/`mdiMenuClose`，tooltip
  `Collapse`/`Expand`（展开时 tooltip disabled），点击 `toggle()`。
- `toggle()` 取反 `isExpanded`，`emit('toggle', isExpanded.value)`，并通过
  `sidebarBus.emit('toggle', isExpanded.value)` 通知 `ModsPage`。
- 图标按钮使用 `SidebarItem`：
  - `SimpleTooltip` 包裹 `v-list-item`，`:disabled="expanded"`；展开时 tooltip
    禁用但列表项仍显示 title。
- 折叠状态仅组件内 ref，不持久化；路由切换不重置。

### `AppHeader.vue`

- `v-app-bar`，`density="comfortable"`，`:title`（Vue 3.4 同名 prop 简写，
  绑定 `title`）。
- 左侧 `v-btn` 返回箭头，`:icon="mdiArrowLeft"`，`:disabled="!canGoBack"`，
  点击 `router.go(-1)`。
- `canGoBack` 初始 `Boolean(window.history.state.back)`；`onMounted` 注册
  `router.afterEach` 更新它，`onUnmounted` 注销。
- 右侧 `#append` 插槽显示页面 action。
- `#extension` 插槽用于 Settings 的 tabs。
- 底部 `v-progress-linear`：
  - `v-model="progress"`（defineModel `progress`，默认 -1）
  - `:active="loading"`、`indeterminate`、`stream`（模板里是字面布尔属性，
    不是 `:indeterminate`/`:stream` 绑定；props 虽声明了但未使用）
  - `absolute`、`location="bottom"`。
  实际效果：只要页面传入 `loading` 为 true 就显示不确定进度条；`progress`
  model 未由任何页面使用。

### `SidebarItem.vue`

props：`label: String`、`path: String`、`icon: String`、`expanded: Boolean`。
`SimpleTooltip` 的 `disabled` 与 `expanded` 绑定（`:disabled="expanded"`），
内部 `v-list-item` 带 `:to="path"`。

### `SimpleTooltip.vue`

- `v-tooltip :text :open-delay="openDelay"`，默认 500ms。
- 通过 activator 插槽把 props 传给子组件。
- props：`text` 必填、`openDelay` 默认 500。

### `IconButton.vue`

- `SimpleTooltip` 包裹 `v-btn`，把 tooltip props 与 `$attrs` 合并，`:icon`。
- props：`icon`、`tooltip`；`v-bind` 透传可让 `loading`、`disabled`、`href`、
  `target`、`variant`、`density`、`@click` 等生效。

### `ClickableSpan.vue`

- 渲染 `<span class="clickable" tabindex="0">`，`@click="action()"`、
  `@keypress.space="action()"`、`@keypress.enter="action()"`。
- 样式：`cursor: pointer`。
- props：`action: Function`。
- 用于详情中的可点击 ID/校验和。

### `TextCopier.vue`

- props：`text`、`tooltip`（默认 true）；`defineExpose({ copy, reset })`。
- 模板：
  - 无 tooltip：直接 `<slot :copy :copied :reset />`；
  - 有 tooltip：`SimpleTooltip` 绑定 `v-model="showTooltip"`，文本
    `copied ? 'Copied!' : 'Copy'`，slot 额外给 `props`。
- `copied`、`showTooltip` ref；watch `showTooltip`：关闭后 350ms 调 `reset()`。
- `copy(forceShowTooltip = true)`：`navigator.clipboard.writeText(props.text)`，
  `copied = true`，若 `forceShowTooltip` 则 `showTooltip = true`。
- `reset()`：`copied = false`。
- 未处理 clipboard 失败。

### `CopyButton.vue`

- `TextCopier` 包裹 `v-slide-x-reverse-transition` 与 `v-btn`。
- props：`text`、`hidden`（默认 false）。
- 仅当 `text && !hidden` 时渲染按钮；`:icon="mdiContentCopy"`，
  `variant="plain"`，点击 `copy()`；透传 `$attrs`。

### `sidebar-bus.js`

`mitt()` 单例，事件 `toggle`。`AppSidebar` 发出；`ModsPage` 监听并触发
`adjustTableHeight()`。

## 对话框

### `UpdateDialog.vue`

- `v-dialog v-model="showDialog" persistent scrollable style="max-width: 960px"`。
- props 无；onMounted 调 `checkForUpdate()`。
- `checkForUpdate()`：
  - `tauriCheckUpdate()`；无更新直接返回；有更新保存 `update`、`newVersion`；
    日志 info 和 `console.debug`。
  - 检查异常：`error()` 日志后返回，不弹窗。
  - 渲染 release notes：`renderMarkdown(update.body)`，异常只记录 error。
  - `showDialog = true`。
- 模板：
  - title `Resolute v{newVersion} is available!`
  - subtitle `Would you like to install the update now?`
  - release notes 区（`v-if="releaseNotes"`）标题 `Release Notes` + divider +
    `v-html` 容器 `.release-notes`。
  - actions：`Not now`（禁用 installingUpdate 时关闭）、`Update`（loading 状态，
    `installUpdate`）。
- `installUpdate()`：
  - `installingUpdate = true`；
  - `await update.downloadAndInstall()`；
  - `await relaunch()`；
  - 异常：`console.error`、日志 error、`notify.error('Error installing update', ...)`；
  - finally 复位。
- 样式：`.release-notes h2` 1.25rem；`ul` padding-inline-start 2em。
- 没有“跳过此版本”、没有手动检查按钮、没有设置开关。

### `SetupGuideDialog.vue`

首次启动设置向导，`App.vue` 在 `!settings.current.setupGuideDone` 时渲染。

- `v-dialog v-model="showDialog" :persistent="!settings.current.allowClosingSetupGuide"`，
  max-width 960。
- 4 步 `v-stepper`（`v-model="step"`；`step` 初始为 0，step item 的 `value`
  为字符串 `"1"`…`"4"`；实际显示由 Vuetify stepper 处理）。
- Step 1 Welcome：感谢文本、modding 提示。
- Step 2 Resonite path：
  - 说明自动发现和二级 Steam 库可能失败；
  - `<ResonitePathSetting variant="solo-filled" />`。
  - stepper item `:complete="resonitePathSelected"`，`:error="!resonitePathSelected && step > 1"`。
- Step 3 Prerequisites：
  - 两个 `ModInstaller`：
    - mod ID `com.resonitemodloader.ResoniteModLoader`（RML）
    - mod ID `net.pardeike.harmony`（Harmony）
  - 按钮：
    - `variant="tonal"`、`prepend-icon=mdiDownload`
    - disabled：`installed || !modStore.hasLoaded || !resonitePathSelected || (busy && !installing)`
    - loading：`installing`
    - 点击 `install`
    - 文本 `Installed` / `Install RML` 或 `Install Harmony`
  - `@install="prereqsInstalled++"`；两个按钮都完成后 `prereqsInstalled >= 2`。
  - stepper item `complete` 判断 `prereqsInstalled >= 2`，error 判断
    `< 2 && step > 2`。
- Step 4 Steam launch option：
  - 说明在 Steam 属性 → General → Launch options 填入：
    `-LoadAssembly Libraries/ResoniteModLoader.dll`
  - 只读 `v-text-field` + append `CopyButton`；链接到 RML Launch Options wiki。
- stepper actions：
  - `:disabled="step === 0 ? 'prev' : false"`（step 0 禁用上一步）
  - next 文本 `step < 3 ? 'Next' : 'Finish'`
  - `@click:next="advanceStep"`、`@click:prev="step--"`。
- `onMounted`：记录日志；若 `!modStore.hasLoaded && !modStore.loading` 调
  `modStore.load()`（未 catch）。
- `advanceStep()`：
  - `step < 3` → `step++`；
  - 否则（Finish）：
    - `showDialog = false`；调用 `onModelChange(false)`；
    - 500ms 后 `settings.set('setupGuideDone', true, false)`、
      `settings.set('allowClosingSetupGuide', true, false)`、`settings.persist()`；
    - 自动发现：`!settings.current.modsAutodiscovered2 && resonitePath &&
      !modStore.discovering` 时 `modStore.discover()`，成功后
      `settings.set('modsAutodiscovered2', true)`；失败吞掉。
- `onModelChange(shown)`：若关闭，500ms 后记录日志并
  `settings.current.setupGuideDone = true`（直接改 reactive 对象，不调用
  `settings.set`/persist；这是给关闭动画期间的临时状态）。
- `resonitePathSelected = Boolean(settings.current.resonitePath)`。
- `prereqsInstalled` 初始 0，只根据本次点击安装事件累加；如果 RML/Harmony 早已
  安装，按钮会 disabled 但计数器不会自动变为 2。

### `ErrorApp.vue`（错误窗口）

- `v-app :theme="systemTheme"`；`systemTheme` 由 matchMedia 初始化并监听变化。
- 居中 `v-card`：
  - title `Initialization error`，prepend icon `mdiAlert`。
  - 文本说明初始化出错、可查日志、可到 GitHub 开 issue。
  - `Error details` 标题 + 只读 `v-textarea`，`v-model="error"`（来自
    `globalThis.error`），`rows = min(max(换行数 + 2, 5), 10)`，mono 字体，
    append 内 `CopyButton`。
  - actions：`Relaunch`（`relaunch()`）、`View logs`（`invoke('open_log_dir')`）。
- `onMounted` 50ms 后 `invoke('show_window')`；监听系统主题。
- 链接 `https://github.com/Gawdl3y/Resolute/issues/new`。

## 页面

### `AboutPage.vue`

- `AppHeader title="About"`。
- 居中 `v-main`：
  - logo 图片 150×150；
  - `<h1 class="text-h2 font-weight-black text-resograd">Resolute</h1>`；
  - 版本 `v{{ app.version.value }}`，debug 标记；
  - 文本 `A mod manager for Resonite.`，链接 resonite.com；
  - `Brought to you by Gawdl3y, a huge nerd.`，链接 gawdl3y.dev；
  - 按钮 `Support Resolute`（Ko-fi `https://ko-fi.com/gawdl3y`）、
    `Source Code`（GitHub）。
- 使用 `useApp()` 全局 refs；没有更新按钮/关于对话框。

### `AllModsPage.vue`

- 包装 `ModsPage`：
  - `title="Mod Index"`
  - `no-data-text="No mod data is available."`
  - `base-route="/mods"`
  - `:mods="modStore.mods"`
  - `:load-mods="loadMods"`
  - `:grouped="settings.current.groupModIndex"`
- `loadMods(bypassCache = false)`：若 `modStore.loading` 已 true 直接 return；
  否则 `await modStore.load(bypassCache)`（错误由 store 通知并抛出，本函数未
  catch，但 `ModsPage.loadModsFromFn` 会 catch 记录 console）。

### `InstalledModsPage.vue`

- 包装 `ModsPage`：
  - `title="Installed Mods"`
  - `no-data-text="No mods have been installed yet."`
  - `base-route="/mods/installed"`
  - `:mods` 为 computed：若 `!modStore.mods || !modStore.hasLoadedInstalled`
    返回 null；否则仅保留 `installedVersion` 非空的 mod。
  - `loadMods` 先 `loadInstalled`（如未 loadingInstalled，catch 并 notify），
    再 `modStore.load(bypassCache, false)`（如未 loading，catch 并 notify）；
    第二步 alert=false，避免重复报错。
  - `grouped=false`。
- actions 插槽（传给 `ModsPage` header）：
  - `v-menu` + `IconButton mdiFolder`：打开文件夹菜单，disabled 无路径。
    菜单项：`RML Mods`→`rml_mods`、`RML Libraries`→`rml_libs`、
    `RML Config`→`rml_config`、`Resonite`→无 child、
    `Resonite Logs`→`Logs`、`Resonite Libraries`→`Libraries`。
  - `IconButton mdiToyBrickSearch`：`Discover installed`，loading 绑定
    `modStore.discovering`，disabled 无路径；点击 `discoverInstalledMods()`。
  - `IconButton mdiUpdate`：`Update all`，loading 绑定
    `modStore.operations.updateAll`，disabled `outdatedMods.length === 0`；
    点击 `updateAllMods()`。
- `outdatedMods = mods.filter(mod => mod.hasUpdate)`。
- `updateAllMods()`：
  - `operations.updateAll = true`；复制 outdated 列表；
  - `outdated.map(mod => modStore.update(mod.id, null, false))`（每个调用都
    马上发起并返回 promise；alert=false 抑制单个通知）；
  - `Promise.allSettled(promises)`；
  - 按 fulfilled/rejected 分类，日志 `Batch update done, succeeded = ..., failed = ...`；
  - 恢复 `operations.updateAll = false`（提前和 finally 各一次）；
  - 有成功：`notify.success('Mods updated', 'The following mods were successfully updated:\n' + 列表)`
    （列表每项 `- {name} v{installedVersion.semver}`）；
  - 有失败：`notify.error('Mod updates failed', ...)`（每项
    `${mod.name}:\n${result.reason}`）；
  - 外层 catch 只 `error()` 日志；finally 复位 `updateAll`。
- `discoverInstalledMods()`：
  - `ask()` 确认（标题 `Discovering installed mods`，type info，提示仅在外部
    手动安装时需要）；
  - `await modStore.discover()`；把结果每个 mod 的
    `installedVersion.semver` 列出来；`notify.success` 强制 `alert: true` 对话框；
  - catch 记录 console.error、`notify.error(..., { alert: true })`。
- `openResoniteDir(child = null)`：`invoke('open_resonite_dir', { child })`。

### `ModsPage.vue`（列表页面通用壳）

Props：

```text
title: String (required)
mods: Object|null (default null)
loadMods: Function (required)   // 由父页面提供
baseRoute: String (required)
disabled: Boolean (default false)
grouped: Boolean (default true)
noDataText: String (default undefined)
```

模板：

- `AppHeader :title`：
  - `#actions` 插槽传入 `resonitePathExists`，先渲染父级 actions，再渲染：
    - 若 `grouped`：展开/收起全部组按钮（图标随 `expanded` 变
      `mdiArrowCollapseVertical` / `mdiArrowExpandVertical`，tooltip
      `Collapse all`/`Expand all`），点击 `toggleAllGroups`；
    - 刷新按钮（`mdiRefresh`，loading 绑定，tooltip `Refresh mods`），点击
      `loadModsFromFn(true)`（强制 bypass manifest cache）。
- `v-main v-resize="adjustTableHeight"`：
  - `ref="alerts"` 容器：
    - 若 `!resonitePathExists`：`v-alert type="warning"`：
      - `resonitePathExists === null` → `Please configure the Resonite path in the settings.`
      - 否则 → `The configured Resonite path doesn't seem to exist. Please check the settings.`
    - `<slot name="alerts" />`。
  - `ModTable`（见下）：
    - props `mods`、`disabled="disabled || !resonitePathExists"`、`loading`、
      `grouped`、`noDataText`
    - `style="height: {tableHeight}"`
    - `@show-mod-details="showModDetails"`
- `ModDetailsDialog v-if="route.params.mod && mods?.[route.params.mod]"`：
  - `:mod="mods[route.params.mod]"`
  - `:disabled="disabled || !resonitePathExists"`
  - `:close-on-back="false"`（该 prop 未被 ModDetailsDialog 声明/使用）
  - `@after-leave="closeModDetails"`（Vue 3 的 `v-dialog` 没有 `after-leave`
    事件；此监听是否触发取决于 Vuetify 过渡事件，代码意图是关闭时回退路由）。

`<script setup>`：

- `defineExpose({ adjustTableHeight, toggleAllGroups, showModDetails, closeModDetails })`。
- `loading = ref(false)`，`resonitePathExists = ref(true)`。
- `alerts = ref(null)`，`alertHeight = ref(0)`，
  `tableHeight = computed(() => alerts.value ? calc(100% - alertHeight px) : '100%')`。
- `onMounted`：
  - 若 `!props.mods`，`loadModsFromFn(false)`；
  - `sidebarBus.on('toggle', onSidebarToggle)`；
  - 自动发现逻辑：`!settings.current.modsAutodiscovered2 && resonitePath &&
    setupGuideDone && !modStore.discovering` 时 `modStore.discover()`，成功后
    设置 `modsAutodiscovered2 = true`，失败吞掉。
- `onUnmounted`：清理 `resizeInterval`、取消 sidebar 监听。
- `onBeforeMount(checkIfResonitePathExists)`；`watch(settings.current, checkIfResonitePathExists)`。
- `loadModsFromFn(bypassCache = false)`：`loading = true`，try
  `await props.loadMods(bypassCache)`，catch `console.error`，finally false。
- `showModDetails(mod)`：`router.replace(`${baseRoute}/${mod.id}`)`。
- `closeModDetails()`：`router.replace(baseRoute)`。
- `checkIfResonitePathExists()`：
  - 无 `settings.current.resonitePath` → `null`；
  - 否则 `await invoke('verify_resonite_path').catch(() => false)`。
- `adjustTableHeight()`：
  - 如果 `resizeInterval` 不存在，创建 100ms interval：
    - `alertHeight.value = alerts.value?.clientHeight ?? 0`；
    - 若 `Date.now() - resizingStartedAt > 1000` 清除 interval；
  - 每次调用更新 `resizingStartedAt = Date.now()`。
  - 这是为了处理 Vuetify 表格高度无法完美随父容器变化的 workaround；会在最后
    一次 resize/侧栏切换后持续 1 秒修正。
- `modTable = ref(null)`、`expanded = ref(false)`；
  `toggleAllGroups()` 取反并调 `modTable.value.expandAllGroups()` 或
  `collapseAllGroups()`。

### `ModAuthorToolsPage.vue`

- `AppHeader title="Mod Authoring Tools"`。
- `v-main` 内 `v-container`/`v-row`/`v-col`：
  - `v-text-field v-model="checksum"`：
    - label `SHA-256 Checksum`
    - hint 为选中的文件路径（`checksumFile`），persistent-hint
    - loading `checksumLoading`
    - readonly
    - append-inner：`CopyButton :text="checksum" :hidden="checksumLoading"`；
      `IconButton mdiFileSearch`（tooltip `Select file`，`variant="text"`，
      loading，点击 `hashFile()`）。
- 全屏拖放覆盖层 `v-overlay v-model="fileHovering"`：卡片 `mdiFileCheck` +
  `Calculate checksum`。
- 生命周期：
  - `onMounted` 注册 Tauri 事件：
    - `tauri://drag-drop`：`fileHovering=false`，`hashFile(evt.payload.paths[0])`；
    - `tauri://drag-over`：若 `evt.payload` 真则 `fileHovering=true`；
    - `tauri://drag-leave`：`fileHovering=false`；
  - `onUnmounted` 调三个 unlisten。
- `hashFile(file = null)`：
  - 未传路径：`open()` 文件对话框；取消则 return；
  - `checksumLoading=true`，`checksumFile=file`，`checksum='Calculating...'`，
    `checksum = await invoke('hash_file', { path: file })`；
  - 失败：清空 `checksumFile` 和 `checksum`，`notify.error('Error hashing file', ...)`；
  - finally loading=false。
- 拖放只取第一个路径；没有校验文件类型/大小；在非本页拖放不会触发（事件监听
  只在组件挂载期间注册）。没有拖放安装 Mod 的功能。

### `SessionLogPage.vue`

- `AppHeader title="Console" :loading :indeterminate="loading"`：
  - `#actions`：`IconButton mdiFolderText` tooltip `Open log folder`，点击
    `openLogs()`。
- `v-main`：
  - `v-sheet ref="sheet" class="h-100 w-100 d-flex flex-column-reverse pa-3 overflow-auto text-selectable"`：
    - `<code>` 内两个 `v-html` 的 `<pre>`：`log`（历史/本次会话文件）和
      `rtLog`（页面打开后实时收到）。
- `onMounted`：
  - `detachLogger = await attachLogger((log) => { rtLog += '\n' + format(log.message) })`；
  - `log = format(await invoke('get_session_log'))`；
  - 失败 `notify.error('Error loading session log', ...)`；
  - finally `loading = false`。
- `onUnmounted`：`detachLogger()`。
- `format(text)`：
  1. `escapeHTML(text)`；
  2. 正则
     `/^(\[.+\])(\[.+\])(\[.+\])(\[.+\]) /gm` 转成
     `<span class="font-weight-light"><span class="text-disabled">$1$2</span>$3<span class="text-primary">$4</span></span> `；
  3. 替换 `[ERROR]` → text-error、`[WARN]` → text-warning、`[INFO]` →
     text-secondary、`[DEBUG|TRACE]` → text-disabled。
- 当前日志内容由 `get_session_log` 返回（当前会话文件片段），实时日志由
  `attachLogger` 追加；没有清空/过滤/搜索/自动滚动控制。
- 组件 `flex-column-reverse` 使日志视觉上从底部开始，但两个 `<pre>` 的顺序是
  `log` 然后 `rtLog`，reverse 布局下显示顺序需结合 CSS 方向理解。

### `SettingsPage.vue`

- `AppHeader title="Settings"`：
  - `#extension`：`v-tabs v-model="tab"`，两个 `v-tab`：`General`、`Advanced`。
- `v-main` → `v-window v-model="tab"`：
  - General：
    - `DropdownSetting setting="theme" :items="themes" label="Theme"`；
      themes：System (null)、Light、Dark。
    - `ResonitePathSetting`（variant 默认 solo）。
    - `SwitchSetting setting="nativeNotifications" label="Use system notifications"`。
    - `SwitchSetting setting="groupModIndex" label="Group Mod Index by category"`。
    - `SwitchSetting setting="showDeprecated" label="Show deprecated mods" class="mb-4"`。
    - `v-btn @click="settings.current.setupGuideDone = false"` 文本
      `Setup guide`（直接改 reactive 字段，不持久化；会在当前页面立刻重新挂载
      SetupGuideDialog）。
  - Advanced：
    - `TextSetting setting="manifestUrl" :rules="[rules.url]" label="Custom manifest URL" hint="..."`。
    - `NumberSetting setting="connectTimeout" :rules="[rules.required]" :min="5" :max="120" label="Connection timeout" suffix="seconds" hint="..."`。
    - `SwitchSetting setting="modAuthorTools" label="Show mod authoring tools"`。
    - `SwitchSetting setting="console" label="Show console"`。
- `rules`：
  - `required(val)`：null 或 `''` → `'Required'`，否则 true；
  - `url(val)`：空/ null true；`new URL(val)` 成功 → true，否则 `'Invalid URL'`。
- `tab` ref 初始 `general`，不持久化。

## 设置子组件

### `ResonitePathSetting.vue`

- props：`variant` String，默认 `solo`。
- `v-text-field v-model="settings.current.resonitePath"`：
  - label `Resonite path`，readonly；
  - append-inner：
    - `IconButton mdiAutoFix` tooltip `Autodetect`，点击 `discoverPath`
    - `IconButton mdiFolderSearch` tooltip `Choose folder`，点击 `choosePath`
- `choosePath()`：
  - `let dir, exists; while (!exists)`：
    - `open({ directory: true, defaultPath: settings.current.resonitePath })`；
    - 取消返回；
    - 检查 `dir/Resonite.exe` 或 `dir/Resonite.x86_64` 是否存在（`fsExists` +
      `pathJoin`）；
    - 若不存在，`ask("Couldn't locate the Resonite executable.\nSet this as the game path anyways?", ...)`；
      用户确认则 `break`，否则循环重选；
  - `settings.set('resonitePath', dir)`（只有目录存在或用户确认后）。
- `discoverPath()`：
  - `invoke('discover_resonite_path')`；
  - 无结果：`notify.info('No Resonite Folder Found', 'No Resonite folder could be automatically located. Please manually choose it instead.')`；
  - 有结果：`ask('Found a Resonite folder:\n{path}\n\nUse this as the Resonite path?', ...)`；
    确认后 `settings.set('resonitePath', path)`；
  - 异常：`notify.error('Autodiscovery Error', ...)`。
- 注意：选择目录时循环条件 `exists`；若用户确认使用不含 exe 的目录，通过
  `break` 直接跳出（不把 exists 设为 true）。

### `TextSetting.vue`

- props：`setting`、`label`、`rules`（数组/默认 null）、`variant`（默认 solo）。
- `v-text-field v-model="settings.current[setting]"`，`:rules`、`:variant`，
  `@keypress.enter="save"`、`@blur="save"`。
- `save()`：
  - 读取当前值；
  - 遍历 rules：`rule(value)`，返回 falsy 或 string 则 return false（不保存）；
  - 有值 `settings.set(setting, value)`，否则 `settings.unset(setting)`；
  - 返回 true。
- 用于 `manifestUrl`；空字符串会 unset（恢复默认 manifest URL）。

### `NumberSetting.vue`

- props：`setting`、`label`、`rules`（默认 null）、`variant`（solo）、
  `max`（Infinity）、`min`（-Infinity）、`suffix`。
- 内置规则：
  - `float`：空值 true；`Number(val)` NaN → `'Invalid number'`；
  - `min(minVal)`：null/'' true；`Number(val) < minVal` → `Minimum of {minVal} {suffix}`；
  - `max(maxVal)`：类似 → `Maximum of ...`。
- `effectiveRules` 顺序：外部 rules + float + min + max。
- `save()`：遍历规则；若有效且（字符串非空或 number），
  `settings.set(setting, Number(value))`，否则 unset；返回 true。
- 用于 `connectTimeout`（min 5, max 120, suffix seconds, required 外部规则）。

### `SwitchSetting.vue`

- `v-switch v-model="settings.current[setting]"`，`:label`，`color="primary"`，
  `hide-details`，`@update:model-value="save"`。
- `save()`：`settings.set(setting, settings.current[setting])`。

### `DropdownSetting.vue`

- `v-select v-model="settings.current[setting]"`，`:label`，`:items`，`:variant`，
  `item-title="label"`，`item-value="value"`，`@update:model-value="save"`。
- `save()`：`settings.set(setting, settings.current[setting])`。
- 用于主题；选择 System 时 value 为 `null`，`settings.set('theme', null)` 写入
  null；前端主题计算 `null ?? systemTheme` 生效。

## Mod 组件

### `ModTable.vue`

- `v-data-table`：
  - `ref="dataTable"`
  - `:headers`（computed）
  - `:items`（computed）
  - `item-key="id"`
  - `:items-per-page="settings.current[modsPerPageSetting]"`
  - `:loading`、`:search="filter"`、`filter-mode="some"`
  - `:group-by="groupBy"`、`:no-data-text`、`fixed-header`、`hover`
  - `@update:items-per-page="onItemsPerPageUpdate"`
- headers：
  - 始终包含 `Name`（key `name`）、`Description`（`description`）、
    `Category`（`category`）、`Version`（`sortableVersionStatus`，
    `filterable: false`）、无标题列（key `tags`，`sortable: false`，
    `filter: filterItem`）。
  - `grouped` 为 true 时删除 `Category` 列（分类由 group header 显示）。
- items：
  - `props.mods ? Object.values(props.mods) : []`
  - 若 `!settings.current.showDeprecated`，过滤 `!mod.isDeprecated || mod.installedVersion`
    （已弃用但已安装的仍显示；未安装已弃用隐藏）。
- groupBy：`grouped ? [{ key: 'category', order: 'asc' }] : undefined`。
- 分页 key：`modsPerPageGrouped`（grouped）/ `modsPerPageUngrouped`；更新分页时
  `settings.set(key, itemsPerPage)`。
- 过滤：
  - Vuetify `filter-mode="some"`；普通列按字符串包含匹配。
  - 假 `tags` 列自定义 `filterItem(value, query, item)`：
    - 无 query 返回 false；
    - query 小写；
    - `value?.join(' ').toLowerCase().includes(query)`（tags）
    - `|| item.raw.category.toLowerCase().includes(query)`
    - `|| item.raw.authors.some(a => a.name.toLowerCase().includes(query))`。
- row 模板 `#item="{ item: mod }"`：
  - `<tr tabindex="0" class="mod-table-row" :class="{ deprecated: mod.isDeprecated }" @click="emit('showModDetails', mod)">`
  - 若 `groupBy`，额外空 `<td>` 用于分组展开列。
  - 名称列 `v-html="wrappableCamelCase(mod.name)"`。
  - 描述 `{{ mod.description }}`。
  - 非分组时显示分类 `{{ mod.category }}`。
  - 版本列 `ModVersionStatus :mod`。
  - 操作列（`d-flex flex-nowrap justify-end`）：
    - 若 `mod.installedVersion`：`ModUninstaller` 包裹 `IconButton mdiDelete`，
      tooltip `Uninstall`，disabled `disabled || (busy && !uninstalling)`，
      loading `uninstalling`，`@click.stop="uninstall"`，`variant="plain"`、
      `density="comfortable"`。
    - 若 `!mod.hasUpdate && !mod.isUnrecognized`：`ModInstaller` 包裹
      `IconButton`：
      - icon：已安装 `mdiRefresh`，否则 `mdiDownload`
      - tooltip：已安装 `Reinstall`，否则 `Install`
      - disabled `disabled || (busy && !installing)`
      - loading `installing`
      - `@click.stop="install"`。
    - `v-else-if="mod.hasUpdate"`：`ModUpdater` 包裹 `IconButton mdiUpdate`，
      tooltip `Update`，disabled `disabled || (busy && !updating)`，loading
      `updating`，`@click.stop="update"`。
- group 模板：
  - `#header.data-table-group` 渲染宽度 2em 的占位 div（默认分组表头的展开列）。
  - `#group-header="{ item, columns, toggleGroup, isGroupOpen }"`：
    - `<tr><td :ref="addGroupHeader" :colspan="columns.length" :data-open="isGroupOpen(item)" :data-group="item.value" style="cursor:pointer" @click="toggleGroup(item)">`
    - 内含 `IconButton`（已展开 `$expand`，否则 `$next`，tooltip
      Collapse/Expand，`@click.stop="toggleGroup(item)"`）
    - 文本 `{{ item.value }} ({{ item.items.length }})`。
- 页脚 `#footer.prepend`：`v-text-field v-model="filter"` label `Filter`，
  density compact，variant outlined，clearable，hide-details，width max 25%，
  `class="ms-1 me-auto"`。
- 展开/收起全部：
  - 通过 template ref 回调 `addGroupHeader(header)` 收集所有 group header
    `<td>`（同 group 去重）；`onBeforeUpdate` 清空数组。
  - `expandAllGroups()`：对 `data-open="false"` 的 header 调 `.click()`。
  - `collapseAllGroups()`：对 `data-open="true"` 调 `.click()`。
  - 依赖 Vuetify 渲染的 data 属性和点击行为。
- 样式：
  - `.mod-table-row` cursor pointer；
  - `.mod-table-row.deprecated` 背景 `rgba(var(--v-theme-error), var(--v-selected-opacity))`；
  - `.mod-name` min-width 12em、max-width 16em、overflow-wrap break-word；
  - `.mod-version` width 7em。

### `ModDetailsDialog.vue`

- `v-dialog v-model="showDialog" scrollable style="max-width: 960px"`。
- props：`mod: Object` 必填、`disabled: Boolean`（默认 false）；emits
  `['close']`；未声明 `closeOnBack` prop。
- 标题 `mod.name`；副标题为 `TextCopier` + `ClickableSpan`，点击复制
  `mod.id`，显示 mod.id。
- `#append`：
  - `v-select v-model="semver"` label `Version`，items 为 versions：
    `{ title: ver, value: ver, props: { appendIcon: mdiCheck } if installed }`；
    `variant="solo-filled"`、density comfortable、hide-details。
  - `IconButton mdiWeb`（`v-if="mod.website"`，`href=mod.website`，target
    `_blank`，tooltip Website）。
  - `IconButton mdiSourceBranch`（`v-if="mod.sourceLocation"`，同理 Source）。
  - `IconButton mdiClose`（tooltip Close，`@click="close"`）。
- 内容：
  - 描述 `{{ mod.description }}`；
  - `ModTags :mod`；
  - `Authors` 标题 + `ModAuthors :authors="mod.authors"`；
  - `Version {{ semver }}` 标题，若 `version.releaseUrl` 显示链接图标
    `mdiLinkVariant`（tooltip Release page）；
  - `ModVersionInfoPanels :version`。
- 底栏 actions：
  - `ModUninstaller`（若 `mod.installedVersion`）：`v-btn mdiDelete`
    `Uninstall`，disabled/loading 同上。
  - `ModUpdater`（若 `updateAvailable`）：
    - 传 `:version="semver"`；
    - `v-btn mdiUpdate`，文本 `updateText`；
    - updateText：若 `semverLt(semver.value, installed)`（注意导入的是
      `semver` 的 `lte as semverLt`，即 `<=`）→ `Downgrade to {semver}`，否则
      `Update to {semver}`。
  - `ModInstaller v-else-if="!version.isUnrecognized"`：
    - 传 `:version="semver"`；
    - `v-btn` 图标 `mod.installedVersion ? mdiRefresh : mdiDownload`，文本
      `Mod.installedVersion ? 'Reinstall' : 'Install'`。
- 计算属性：
  - `showDialog = ref(true)`；
  - `semver = ref(props.mod.latestVersion.semver)`；
  - `version = mod.versions[semver]`；
  - `updateAvailable`：无 installedVersion → false；installed semver 等于所选
    → false；否则 true（所以选择一个不同版本即显示更新/降级按钮）。
- watch：
  - `showDialog` 变 false → `emit('close')`。
  - `props.mod` 变化 → `semver = latestVersion.semver`、`showDialog = true`
    （支持同组件切换到另一个 Mod）。
- `close()`：`showDialog = false`。

### `ModInstaller.vue`

- 无自身 DOM；只暴露作用域插槽：
  `:install :busy :installing :installed :error`。
- props：`mod`（对象或 ID 字符串，validator 要求非空）、`version`（可选
  semver 字符串）。
- emits：`install`、`error`。
- `busy = modStore.isBusy(mod)`、`installing = modStore.isInstalling(mod)`。
- `installed` ref（点击安装成功后 true）；`error` ref。
- `install()`：
  - `await modStore.install(mod, version)`；
  - 成功 `installed=true`、`emit('install')`；
  - 失败 `error=err`、`emit('error', err)`、`throw error`（注意 throw 的是
    ref 对象本身而不是 `err`）。
- 组件不负责按钮 UI，由调用方决定。

### `ModUninstaller.vue`

- 插槽：`:uninstall :busy :uninstalling :uninstalled :error`。
- props：`mod`（必填）、`confirm`（默认 true）。
- emits：`uninstall`、`error`。
- `busy` / `uninstalling` 同 store；`uninstalled` ref；`error` ref。
- `uninstall()`：
  - 若 confirm：`ask('Are you sure you want to uninstall {name} v{semver}?', { title: 'Uninstalling mod', type: 'info' })`；
    取消返回；
  - `await modStore.uninstall(mod)`；成功 `uninstalled=true`、emit；
  - 失败 `error=err`、emit、`throw error`（实际抛出 ref 对象）。

### `ModUpdater.vue`

- 插槽：`:update :busy :updating :updated :error`。
- props：`mod`（对象或 ID）、`version`（可选）。
- emits：`update`、`error`。
- `busy` / `updating` 由 store 计算；`updated`、`error` ref。
- `update()`：
  - `await modStore.update(mod, version)`；
  - 成功 `updated=true`、emit；
  - 失败 `error=err`、emit、`throw error`（ref 对象）。

### `ModVersionStatus.vue`

- 被 `ModTable` 的版本列使用；props `mod: ResoluteMod`。
- `v-tooltip :open-delay="500"`：
  - activator 内容为 `div.d-flex.h-100.position-relative`；
  - `v-scroll-y-transition` 包裹 key 随 `mod.versionTextClass` 变化的 div：
    - 文本 `(mod.installedVersion ?? mod.latestVersion).label`，
      已弃用时加 `text-decoration-line-through`；
    - 图标：
      - `mod.hasUpdate` → `mdiAlert`
      - 否则 `mod.isUnrecognized` → `mdiHelpCircle`
      - 否则 `mod.installedVersion` → `mdiCheckCircle`
  - 颜色 class 来自 `mod.versionTextClass`。
- tooltip 内容 `<dl>`：
  - `Installed:` + `mod.installedVersion?.label ?? 'None'`
  - `Latest:` + `mod.latestVersion.label`
  - 宽度 `8.75em`（任一版本未识别）或 `8.25em`。
- 注意 `versionTextClass` 的 `text-blue` 依赖 Vuetify 是否提供该颜色 class；
  默认主题只保证 primary/secondary/success/info/warning/error 等。

### `ModVersionInfoPanels.vue`

- props：`version: Object` 必填。
- `v-expansion-panels class="version-info-panels"`：
  - Artifacts 面板（始终显示）：`ModArtifactsTable :artifacts="version.artifacts"`。
  - Dependencies 面板：仅当 `version.dependencies` 存在且长度 > 0；
    `ModDependenciesTable :dependencies="version.dependencies"`。
  - Conflicts 面板：仅当 `version.conflicts` 存在且长度 > 0；
    `ModDependenciesTable :dependencies="version.conflicts"`。
- 面板背景色 `rgba(var(--v-theme-on-surface), var(--v-activated-opacity))`；
  标题 h3 `text-body-1`。
- 样式覆盖：去掉 expansion panel text wrapper padding；内部 table 背景使用
  surface + medium-emphasis opacity。
- 不展示 `changelog`，不提供依赖安装按钮。

### `ModArtifactsTable.vue`

- `v-table`，表头：`Filename`、`Destination`、`URL`、`SHA-256 Checksum`。
- 每行 `v-for="artifact of artifacts" :key="artifact.sha256"`：
  - Filename：
    - 有 `artifact.filename` → 直接显示；
    - 否则显示 `artifact.inferredFilename + '*'`，tooltip `Inferred from the URL`。
  - Destination：
    - 有 `artifact.installLocation` → 直接显示；
    - 否则显示 `/rml_mods*`，tooltip `Default destination`。
  - URL：`<a :href="artifact.url" target="_blank">{{ artifact.url }}</a>`。
  - SHA-256：`TextCopier` + `ClickableSpan`，显示 `artifact.sha256.toLowerCase()`，
    点击复制小写 hash。
- props：`artifacts: Array`。
- 不显示 `overrideFilename`；不显示下载大小/来源平台。

### `ModDependenciesTable.vue`

- props：`dependencies: Object`（`{ id: semverReq }`）。
- `v-table` 表头 `Mod`、`Version`。
- `depends` computed：对每个 `[id, semver]`：
  - 从 `modStore.mods[id]` 查名称；
  - 有名称显示 `name (id)`，否则只显示 id；
  - 第二列显示 semver 约束字符串。
- 不区分 dependencies / conflicts，仅由调用方传的 map 决定；不检查它们是否已
  安装或版本是否满足。

### `ModAuthors.vue`

- props：`authors: Array`。
- 横向 wrap 卡片列表：
  - `v-card`：`:title="author.name"`，`:href="author.url"`，target `_blank`，
    variant tonal，density comfortable。
  - prepend：有 `author.icon` → `v-avatar :image` large；否则 `v-avatar`
    icon `mdiAccount` large、color `surface-variant`。
  - append：有 `author.support` → `IconButton mdiGift` tooltip
    `Support {name}`，href support，target `_blank`。
- 无 `author.url` 时 `href` 为 undefined；Vuetify 可能仍渲染按钮样式。

### `ModTags.vue`

- props：`mod`。
- 横向 chips：
  - category chip：`color="primary"`、`variant="flat"`。
  - `mod.flags` 每个 flag：颜色：
    - `deprecated` → error
    - `final` → warning
    - 其他 → secondary
    - 文本首字母大写（`flag[0].toUpperCase() + flag.substring(1)`）。
  - 平台：
    - 若 `!mod.platforms`（null/undefined）→ `All Platforms` chip（indigo）；
    - 否则每个 platform chip，颜色/标签：
      - `headless` → blue-grey / Headless
      - `windows` → blue / Windows
      - `linux` → teal / Linux
      - `linux-native` → teal / Linux (native)
      - `linux-wine` → purple / Linux (Wine)
      - `android` → green / Android
      - 其他 → orange / Other platform
  - tags：每个 tag 显示 `v-chip variant="flat"`（默认颜色）。
- 没有按平台过滤或警告逻辑。
