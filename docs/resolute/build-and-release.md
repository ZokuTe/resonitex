# 构建、Lint、CI 与发布

## 本地开发

### 工具链

- Node.js 20（CI 使用 20；README 要求 npm）
- Rust stable
- Tauri 2 CLI（通过 npm devDependency `@tauri-apps/cli`）
- Linux 系统依赖（CI 安装）：
  - `libwebkit2gtk-4.1-dev`
  - `libayatana-appindicator3-dev`
  - `librsvg2-dev`
  - 构建打包额外需要 `patchelf`
- Windows 使用 WebView2（README 特别提示：完全移除 WebView2 和 Edge 时应用无法
  工作；只移除 Edge 但保留 WebView2 仍可工作）。
- macOS 需要 Xcode/Apple target 工具链；CI 构建 universal（x86_64 + arm64）。

### 常用命令

在仓库根目录：

```sh
npm install
npm run tauri dev       # 启动 Tauri 开发
npm run tauri build     # 构建桌面应用和 bundle
npm run dev             # 单独启动 Vite dev server（端口 1420）
npm run build           # 仅构建前端到 ui/dist
npm run preview         # 预览前端构建
npm run lint            # ESLint
npm run format:check    # Prettier 检查
npm run format          # Prettier 写入
cargo clippy --all-targets
cargo build             # Rust workspace 构建
```

`tauri dev` 会使用 `beforeDevCommand: npm run dev` 启动 Vite，`devUrl` 为
`http://localhost:1420`。`TAURI_DEV_HOST` 可设置远程 host，Vite HMR 改用 1430
端口。`tauri build` 会先执行 `npm run build` 生成 `ui/dist`，然后以
`custom-protocol` feature 打包嵌入前端资源。

### 开发模式特性

- `cfg(debug_assertions)`：
  - `main.rs` 给标识符追加 `.debug`（实际在 `generate_context!()` 后将
    `context.config_mut().identifier += ".debug"`）。
  - 窗口标题追加 ` (debug)` 并自动打开 devtools。
  - 日志级别：rustls Debug；日志文件 1 MiB。
  - 前端 `useApp().debug` 为 true：`attachConsole()` 把 console 桥接到日志
    插件；不执行生产模式的右键菜单/文本选择禁用。
- release：
  - 无 devtools，identifier 原样 `dev.gawdl3y.resolute`。
  - 日志 256 KiB，KeepAll 轮转；全局 Debug，tao runner 降 Error。
  - 注入 `windows_subsystem = "windows"`，Windows 无控制台窗口。

### 代码风格

- Rust：`rustfmt.toml`：`hard_tabs = true`、`max_width = 120`。
- `clippy.toml`：允许重复 crate `bitflags`、`redb`、`winreg`。
- JS/Vue：Prettier `useTabs: true`、`singleQuote: true`；`.prettierignore`
  忽略 `LICENSE.md`、`crates/tauri-app/gen`。
- ESLint：`@eslint/js` recommended + `plugin:vue/vue3-recommended` +
  `plugin:prettier-vue/recommended`；忽略 `ui/dist`、`target`；ecmaVersion latest，
  sourceType module。
- `.editorconfig`：tab 缩进、UTF-8、LF、末尾换行、去尾随空格（`*.md` 保留尾随
  空格）；YAML 用 2 空格。

## 测试现状

仓库没有发现：

- Rust `#[test]` / `#[tokio::test]`
- 前端 Vitest/Jest/Playwright/Cypress 测试
- 快照/契约测试

CI 的 `test.yml` 名字叫 Test，但实际只有 lint、格式和构建。实际验证依赖：

- `cargo clippy --all-targets` + `RUSTFLAGS=-Dwarnings`
- ESLint 变更文件
- Prettier 变更文件
- Tauri 跨平台构建

## CI：`.github/workflows/test.yml`

### 触发

```yaml
on:
  push:
    branches-ignore: ['release']
  workflow_call:
```

- 任何分支 push（除 `release` 分支）都会触发。
- 没有 `pull_request` 触发器；PR 不会自动跑这套 CI（除非另行配置或由仓库
  策略触发）。
- 可被 `release.yml` 通过 `workflow_call` 调用。

### 四个 job

#### `clippy`（Lint backend）

- runner：`ubuntu-24.04`
- checkout v4；Rust stable；apt 安装 `libwebkit2gtk-4.1-dev`、
  `libayatana-appindicator3-dev`、`librsvg2-dev`。
- `Swatinem/rust-cache@v2`：`shared-key: shared`、`save-if: false`（只读缓存）。
- `cargo clippy --all-targets`，环境 `RUSTFLAGS: -Dwarnings`。
- 没有 `cargo fmt --check`，没有 `cargo test`。

#### `eslint`（Lint frontend）

- runner ubuntu-24.04；Node 20 + npm cache。
- `npm install`（不是 `npm ci`）。
- `tj-actions/eslint-changed-files@v21`：只对变更文件跑 ESLint。
- 依赖 diff 与 base 分支；未做全仓 lint。

#### `prettier`（Check formatting）

- runner ubuntu-24.04。
- `creyD/prettier_action@v4.3`：
  - `dry: true`
  - `only_changed: true`
  - `prettier_version: 3.5.3`
  - `prettier_options: --check .`
  - `clean_node_folder: false`
- 同样只检查变更文件。

#### `tauri`（Build app）

- `uses: ./.github/workflows/build-tauri-app.yml`
- 传入 secrets `updaterKey`、`updaterKeyPassword`。
- 默认 `cache: true`、`writeCache: true`，无 tag/release 参数（只构建，不发布）。

## 可复用构建：`.github/workflows/build-tauri-app.yml`

### workflow_call inputs

| input | 类型 | 默认 | 说明 |
| --- | --- | --- | --- |
| `cache` | boolean | true | 是否启用 Rust cache 步骤 |
| `writeCache` | boolean | true | 是否允许保存缓存 |
| `args` | string | 空 | 传给 `tauri-action` 的额外 args |
| `tagName` | string | 空 | 发布 tag |
| `releaseName` | string | 空 | release 名称 |
| `releaseBody` | string | 空 | release 正文 |
| `releaseDraft` | boolean | 未设 | 是否草稿 |
| `prerelease` | boolean | 未设 | 是否预发布 |
| `includeUpdaterJson` | boolean | 未设 | 是否生成 latest.json |
| `updaterJsonPreferNsis` | boolean | 未设 | Windows updater 是否偏好 NSIS |

secrets（required）：`updaterKey`、`updaterKeyPassword`。

### 构建矩阵

`fail-fast: false`，三个平台：

| platform | rust-targets | tauri-target |
| --- | --- | --- |
| `ubuntu-24.04` | `x86_64-unknown-linux-gnu` | `x86_64-unknown-linux-gnu` |
| `windows-latest` | `x86_64-pc-windows-msvc` | `x86_64-pc-windows-msvc` |
| `macos-latest` | `x86_64-apple-darwin,aarch64-apple-darwin` | `universal-apple-darwin` |

每个矩阵 job 的步骤：

1. checkout v4。
2. Node 20 + npm cache。
3. Rust stable + matrix `targets`。
4. Ubuntu 额外安装 `libwebkit2gtk-4.1-dev`、`libayatana-appindicator3-dev`、
   `librsvg2-dev`、`patchelf`。
5. 若 `inputs.cache`，`Swatinem/rust-cache@v2`：`shared-key: shared`、
   `save-if: inputs.writeCache`。
6. `npm install`。
7. `tauri-apps/tauri-action@v0`：
   - 环境 `GITHUB_TOKEN`、`TAURI_SIGNING_PRIVATE_KEY: secrets.updaterKey`、
     `TAURI_SIGNING_PRIVATE_KEY_PASSWORD: secrets.updaterKeyPassword`。
   - `args: inputs.args --target matrix.tauri-target`
   - 传入所有发布 inputs。

因为 `build-tauri-app.yml` 没有 `on: push`，只能被调用；独立推送该文件不会
触发它。

## 发布：`.github/workflows/release.yml`

### 触发与权限

```yaml
on:
  push:
    tags: ['v[0-9]+.[0-9]+.[0-9]+']
permissions:
  contents: write
```

只有匹配 `v<数字>.<数字>.<数字>` 的 tag 触发；该 pattern 面向三段稳定版本
（是否匹配带 `-beta` 等后缀的 tag 取决于 GitHub tag filter 语义；不要依赖它
过滤预发布）。`contents: write` 供发布 job 创建
release 和上传 assets。

### `test` job

`uses: ./.github/workflows/test.yml`，`secrets: inherit`。因此 tag 发布前会运行
Clippy、ESLint changed files、Prettier changed files、构建 app。

### `changelog` job

- runner ubuntu-24.04。
- checkout v4。
- `mikepenz/release-changelog-builder-action@v4`：
  - `toTag: github.ref_name`
  - `failOnError: true`
  - 内联 `configurationJson`：
    - template：
      ```text
      #{{CHANGELOG}}

      **Full changelog:** [`#{{FROM_TAG}}...#{{TO_TAG}}`](#{{RELEASE_DIFF}})  
      **Previous release:** [#{{FROM_TAG}}](https://github.com/#{{OWNER}}/#{{REPO}}/releases/tag/#{{FROM_TAG}})  
      **All releases:** https://github.com/#{{OWNER}}/#{{REPO}}/releases
```text
    - PR 条目模板：`- PR ##{{NUMBER}}: #{{TITLE}} (@#{{AUTHOR}})`
    - 分类（按 label）：
      - `feature`, `feat` → `## 🚀 Features`
      - `enhancement` → `## 💪 Enhancements`
      - `bug`, `fix` → `## 🐛 Fixes`
      - `test`, `tests` → `## 🧪 Tests`
      - `dependency`, `dependencies`, `deps` → `## 📦 Dependencies`
      - `tooling`, `tool`, `ci/cd` → `## 🔧 Tooling`
      - `docs`, `documentation` → `## 📝 Documentation`
      - `other`, `misc` → `## 💬 Other`
      - `[]` → `## 🤷 Uncategorized`
- 输出 `changelog` 给 release job。

### `release` job

`needs: [test, changelog]`，调用 `build-tauri-app.yml`：

```yaml
with:
  tagName: github.ref_name
  releaseName: Resolute v__VERSION__
  releaseBody: needs.changelog.outputs.changelog
  releaseDraft: true
  includeUpdaterJson: true
  updaterJsonPreferNsis: true
secrets:
  updaterKey: secrets.TAURI_UPDATER_KEY
  updaterKeyPassword: secrets.TAURI_UPDATER_KEY_PASSWORD
```

关键点：

- `releaseDraft: true`：workflow 创建的是 **草稿 release**，需要维护者确认发布。
- `includeUpdaterJson: true` 生成 `latest.json`（updater 清单）。
- `updaterJsonPreferNsis: true`：Windows updater 资产优先 NSIS 安装包格式。
- 没有 `prerelease` 传入（默认 false/未设置），由 release job 的 tag 决定；
  由于 tag 过滤只匹配三段数字，正常 stable。
- 发布内容由 changelog action 根据上一个 release 的 PR 生成；不包含直接
  commit 的完整 git log（模板按 PR 条目）。
- `releaseName` 中 `__VERSION__` 是 tauri-action 模板变量，会被替换。

### 密钥

- `TAURI_UPDATER_KEY`：Tauri updater 签名私钥（minisign private key）。
- `TAURI_UPDATER_KEY_PASSWORD`：私钥口令。
- `GITHUB_TOKEN`：github.token / secrets.GITHUB_TOKEN，用于创建 release。

## 产物与更新链路

- Linux：AppImage、DEB、RPM（tauri bundle `targets: "all"`；README 链接文件
  举例 `resolute_0.8.3_amd64.AppImage`、`.deb`、`-1.x86_64.rpm`）。
- Windows：NSIS 安装包（`updaterJsonPreferNsis: true`）等。
- macOS：universal 包。
- `latest.json` 写入 release，应用通过固定 URL：
  `https://github.com/Gawdl3y/Resolute/releases/latest/download/latest.json`
  获取更新信息。注意 updater 读取的是 GitHub 的 latest published release，草稿
  不会成为 latest，需先发布。
- 更新下载由 Tauri updater 使用 `pubkey` 校验签名。

## 与发布相关的非代码文件

- `.github/FUNDING.yml`：`github: Gawdl3y`、`ko_fi: gawdl3y`。
- `.github/images/logo-512.png`、`screenshot.png`：README 图片。
- `ui/public/favicon.ico`、`ui/src/assets/logo.*`、`crates/tauri-app/icons/*`：
  应用/前端图标。
- `LICENSE.md`（GPLv3）、`crates/resolute/LICENSE.md`（LGPLv3）。

## 构建相关的注意点

- Rust workspace release profile：

  ```toml
  [profile.release]
  lto = "thin"
  codegen-units = 1
  panic = "abort"
  strip = "debuginfo"
```text

  `panic = "abort"` 影响错误处理/backtrace 能力和某些依赖的兼容；`strip =
  "debuginfo"` 减小体积。
- `tauri-app` 的 `custom-protocol` feature 只在生产构建启用；Tauri CLI 会自动
  传入。
- `npm install` 在 CI 中没有使用 lockfile 严格安装；本地也有
  `package-lock.json` 但 CI 用 `npm install`。
- `vite` dev server 使用严格端口 1420；若端口被占用会失败而不是自动换端口。
- Windows 上 WebView2 是运行时依赖（README 说明），CI 只在 Windows 构建
  runner 上 `npm install` 和编译，不测试 WebView 功能。
