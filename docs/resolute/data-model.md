# 数据格式、模型与存储

## Manifest JSON

来源：`https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json`
（可通过设置 `manifestUrl` 覆盖，例如镜像或测试索引）。

顶层结构：

```json
{
  "schemaVersion": "1",
  "objects": {
    "<group-id>": {
      "author": {
        "<author-name>": {
          "url": "https://example.com",
          "icon": "https://example.com/icon.png",
          "support": "https://example.com/support"
        }
      },
      "entries": {
        "<mod-id>": {
          "name": "Mod Name",
          "description": "What the mod does",
          "category": "Plugins",
          "sourceLocation": "https://github.com/...",
          "website": "https://example.com",
          "tags": ["tag"],
          "flags": ["deprecated"],
          "platforms": ["windows", "linux"],
          "additionalAuthors": {
            "<author-name>": { "url": "...", "icon": "...", "support": "..." }
          },
          "versions": {
            "1.2.3": {
              "artifacts": [
                {
                  "url": "https://example.com/Mod.dll",
                  "sha256": "abcdef...",
                  "filename": "Mod.dll",
                  "installLocation": "/rml_mods"
                }
              ],
              "dependencies": {
                "com.example.dep": { "version": "^1.0" }
              },
              "conflicts": {
                "com.example.other": { "version": ">=2.0" }
              },
              "releaseUrl": "https://github.com/.../releases/tag/v1.2.3",
              "changelog": "Changes..."
            }
          }
        }
      }
    }
  }
}
```

### 字段约束与解析行为

- `objects` 的 key 是 group/仓库标识；`entries` 的 key 成为 `ResoluteMod.id`。
- `author` 与 `additionalAuthors` 的值是 `ManifestAuthor`，包含可选 `url`、
  `icon`、`support`。
- `versions` 的 key 由 `serde` 直接解析为 `semver::Version`；非 semver 版本号
  会使整个 manifest 解析失败。
- `dependencies` / `conflicts` 的值是 `{ "version": VersionReq }`；版本范围
  支持 semver crate 的语法（`^`、`>=`、`*` 等）。
- `artifacts[].sha256` 是字符串，不强制小写；校验比较时会转小写。
- `artifacts[].installLocation` 例如 `/Libraries`、`rml_mods`；前导 `/` 会
  被 `dest_within` 移除。
- `flags` 在 README/前端中被约定为 `deprecated`、`plugin`、`final` 等，但
  Rust 端不枚举校验，任意字符串可接收。
- `platforms` 前端约定 `android`、`headless`、`linux`、`linux-native`、
  `linux-wine`、`windows`、`other`。
- `changelog` 会被解析并存入 `ModVersion.changelog`，但当前 UI 不展示。
- `schemaVersion` 当前仅反序列化，不做版本检查。
- 未知 JSON 字段默认被 serde 忽略；缺失的必填字段导致解析错误。

### Manifest 到运行模型

`load_manifest` 会把 group author 与 entry 的 additional authors 合并：

```text
ResoluteMod.authors = group authors ++ additional authors
```

两边都是 `HashMap`，所以作者顺序不是 manifest 文件中的文本顺序；前端注释
“第一个是主要作者”并没有由 Rust 端稳定保证。

版本中的 artifact 默认目录：

```text
category == "Plugins" 且 installLocation 缺失 → "/Libraries"
其他分类 / 缺失                                → None（后续默认 rml_mods）
```

## Rust 运行模型（v2）

```text
ResoluteModMap = HashMap<mod id, ResoluteMod>

ResoluteMod {
  id, name, description, category,
  authors: [ModAuthor],
  sourceLocation?, website?, tags?, flags?, platforms?,
  versions: { semver -> ModVersion },
  installedVersion?,
  active: bool
}

ModAuthor { name, url?, icon?, support? }

ModVersion {
  semver,
  artifacts: [ModArtifact],
  dependencies: { mod id -> VersionReq },
  conflicts: { mod id -> VersionReq },
  releaseUrl?,
  changelog?
}

ModArtifact {
  url, sha256, filename?,
  installLocation?,
  overrideFilename?
}
```

### JSON 字段名

Rust 端使用 camelCase 重命名与前端通信：

- `source_location` ↔ `sourceLocation`
- `installed_version` ↔ `installedVersion`
- `release_url` ↔ `releaseUrl`
- `install_location` ↔ `installLocation`
- `override_filename` ↔ `overrideFilename`

前端 `ModVersion` 类没有接收 `changelog`；`ModArtifact` 类没有接收
`overrideFilename`。因此完整 `ResoluteMod` JSON 从前端回传后端时，这两个字段
会丢失（Serde 对 `Option` 缺失通常反序列化为 `None`）。

### 派生属性（Rust / JS 对应）

| 含义 | Rust | 前端 JS |
| --- | --- | --- |
| 最新版本 | `ResoluteMod::latest_version()`（semver max） | `latestVersion`（versions 降序后的第一个） |
| 是否有更新 | `has_update() -> Option<bool>` | `hasUpdate`（boolean） |
| 未识别 Mod | `id.starts_with(UNRECOGNIZED_GROUP)` | `id.startsWith('dev.gawdl3y.resolute.unrecognized')` |
| 已弃用 | 无方法，仅 flags 字符串 | `flags?.includes('deprecated')` |
| 版本标签 | `Display` 输出 semver | `label`：`0.0.0-unknown` → `Unknown` |
| 版本状态排序值 | 无 | `sortableVersionStatus`：更新 0 / 已安装 1 / 未安装 2 |
| 版本颜色 | 无 | `versionTextClass`：更新 warning / 未识别 blue / 最新 success |

前端把 `versions` 构造成按 semver **降序** 排列的对象，因此
`Object.values(versions)[0]` 即最新版本；Rust 端 `latest_version` 用
`max_by` 不依赖 map 顺序。

## 未识别 Mod 的合成模型

### 常量

```text
UNRECOGNIZED_GROUP          = "dev.gawdl3y.resolute.unrecognized"
UNRECOGNIZED_SEMVER         = 0.0.0-unknown
UNRECOGNIZED_ARTIFACT_BASE  = resolute://unrecognized/artifact
```

### 从单个文件创建

对于文件名 `Foo.dll`，扫描位置 `rml_mods`，内容哈希 `H`：

```text
ResoluteMod {
  id: "dev.gawdl3y.resolute.unrecognized.Foo", // stem = "Foo"
  name: "Foo",
  description: "Unrecognized mod discovered in rml_mods",
  category: "Unrecognized",
  authors: [{ name: "Unknown", ... }],
  tags: ["unrecognized"],
  flags: null,
  platforms: null,
  versions: {
    "0.0.0-unknown": {
      semver: "0.0.0-unknown",
      artifacts: [{
        url: "resolute://unrecognized/artifact/rml_mods/Foo.dll",
        sha256: H,
        filename: "Foo.dll",
        installLocation: "/rml_mods",
        overrideFilename: null
      }],
      dependencies: {},
      conflicts: {},
      releaseUrl: null,
      changelog: null
    }
  },
  installedVersion: "0.0.0-unknown",
  active: true
}
```

实际 ID 的 stem 处理：`PathBuf::from("Foo.dll").file_stem() = "Foo"`，所以 ID 是
`dev.gawdl3y.resolute.unrecognized.Foo`（如果文件名没有扩展名，stem 等于原名）。
文件名中的空格会被替换为 `-`。这意味着不同目录但相同 stem 的文件可能生成相同
ID。

### 已知 Mod 的未识别版本

`mods_by_filename` 找到匹配的已知 Mod 后，不生成新 Mod，而是在该已知 Mod 的
`versions` 中插入一个 `0.0.0-unknown` version，并把 `installed_version` 设为
它。这样 UI 可显示“未知版本已安装”，但 Mod 仍保留名称/作者等 manifest 信息。

### `.disabled` 文件

`ModArtifact::new_unrecognized` 对文件名后缀 `.disabled` 做拆分：

```text
filename          = 去掉 ".disabled"
overrideFilename  = 原始带 ".disabled" 的文件名
url               = .../<原始文件名>
```

但后续 `dest_within` 只用 `filename`，`override_filename` 从未被读取，前端也
不传输该字段，所以这条路径只能算半成品识别。详见
[analysis.md](analysis.md)。

## 本地数据库

### 存储

- 文件：`app_data_dir/resolute.db`
- 引擎：`native_db`（API）/ `redb`（存储）
- 模型 ID：1；模型版本：2；v1 通过 `models_v1` feature 注册用于迁移。
- 表：当前只定义 `ResoluteMod` 一个模型，无单独 version/artifact 表。

### 键

```text
primary key   : ResoluteMod.id (String)
secondary key : ResoluteMod.name (String)
```

### 保存的字段

v2 完整 `ResoluteMod` 被序列化存储，包括：

- manifest 元数据（name/description/category/authors/links/tags/flags/platforms）
- `versions` map（所有版本及 artifacts/dependencies/conflicts/releaseUrl/changelog）
- `installedVersion`
- `active`

这意味着安装一个 Mod 时，数据库保存的是“前端传来的完整 Mod 对象”，包含安装
当时的 manifest 版本列表；后续加载 manifest 会用最新索引覆盖内存对象，并在
`mark_installed_mods` 中把 DB 的 installedVersion 合回。若安装的版本已从
manifest 移除，该版本的 `ModVersion` 会从 DB 记录复制到内存 map（见
`mark_installed_mods`），以便仍能卸载。

### 迁移

`ResoluteDatabase::open` 在 `migrate` feature 打开时：

```rust
let rw = db.rw_transaction()?;
rw.migrate::<ResoluteMod>()?;
rw.commit()?;
```

v1 → v2 的模型差异：

| 字段 | v1 | v2 |
| --- | --- | --- |
| `active` | 不存在 | bool；从 v1 转换时 `installed_version.is_some()` |
| `ModVersion.changelog` | 不存在 | 转换时为 None |
| `ModArtifact.overrideFilename` | 不存在 | 转换时为 None |

同时启用 `native_db/upgrade_0_5_x` 以支持旧 redb 数据布局升级。

## 文件系统格式与路径规则

### 最终路径 `dest_within(base)`

```text
base/<installLocation 或 rml_mods去除前导斜杠>/<filename>
```

步骤：

1. `base.join(install_location 或 "rml_mods")`，若 `install_location` 有前导
   `/` 先 strip。
2. 推入文件名：显式 `filename`，否则取 URL path 的最后一段；取不到报错。
3. `path_clean::PathClean::clean()` 规范化 `.`/`..`。
4. 检查 `final_dest.starts_with(base_path)`；不满足报错，防止路径穿越到 base
   之外。

注意 `base_path` 本身没有调用 `clean()`；如果调用方传入相对路径或带 `..` 的
路径，`starts_with` 判断依赖字面前缀，可能产生边界行为。

### 临时/备份文件

```text
<final_dest>.new   下载中
<final_dest>.old   已被替换、等待删除的旧文件
```

例如 `/Resonite/rml_mods/Foo.dll` 对应：

```text
/Resonite/rml_mods/Foo.dll.new
/Resonite/rml_mods/Foo.dll.old
```

`tmp_dest` / `old_dest` 在目标路径没有 `file_name` 时返回 `Error::Path`。

### 发现扫描目录

`discover::mods_by_filename` 额外扫描：

```text
<base>/rml_mods
<base>/rml_libs
```

只读目录第一层文件，不递归；目录不可读则 `debug!` 跳过，不使发现失败。

### 默认安装目录（前端显示/推断）

前端 `ModArtifact.inferredInstallLocation(category)`：

```text
Plugins → "/Libraries"
其他    → "/rml_mods"
```

前端 Artifact 表的 Destination 显示规则：

- 有 `installLocation` → 显示原值；
- 无 → 显示 `/rml_mods*`，带 tooltip `Default destination`。

Rust manifest 转换已为 `Plugins` 填上 `/Libraries`；非 Plugins 保持 None，所以
UI 的 `/rml_mods*` 对普通 Mod 是正确的。对 unrecognized artifact 则
`installLocation` 已由发现流程填为 `/rml_mods` 或 `/rml_libs`。

### 未识别 URL

```text
resolute://unrecognized/artifact/<install_location>/<filename>
```

`install_location` 会在构造时补前导 `/`，所以 URL path 实际包含该段。这个 URL
仅作为占位/识别标记，下载器不会请求该 scheme；`is_unrecognized` 通过前缀判断。

## 设置存储 `.settings.dat`

由 `tauri-plugin-store`（后端）和 `@tauri-apps/plugin-store` 的 `LazyStore`
（前端）共同读写。后端 `settings.rs` 使用 JSON 值进行 `get/require/set`，
前端用响应式对象镜像所有 entries 并监听 `onChange`。

前端默认值（初始 reactive 对象）见 [frontend.md](frontend.md)；
后端只对以下 key 有直接读取：

- `resonitePath`（初始化 manager、路径检查、命令）
- `manifestUrl`（覆盖 manifest URL）
- `connectTimeout`（构建 HTTP 客户端）
- `resonitePath` 用于自动发现判断

其他 key 只由前端管理，用于 UI 行为和持久化。

## 应用更新描述文件

Tauri updater 从：

```text
https://github.com/Gawdl3y/Resolute/releases/latest/download/latest.json
```

读取更新。`tauri.conf.json` 中的公钥是 base64 编码的 minisign 公钥：

```text
dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDdFREFBMzMxM0Q2MjNDNTUK
UldSVlBHSTlNYVBhZmlOcjFScm80c2dYSElvS2o0MTlGQ3VRU0tvTXdiY3FDdnp4WWVQelJ3cm0K
```

发布 workflow 通过 `tauri-apps/tauri-action` 生成 `latest.json`，并传
`updaterJsonPreferNsis: true`。签名私钥和口令来自 GitHub Secrets
`TAURI_UPDATER_KEY` / `TAURI_UPDATER_KEY_PASSWORD`。应用内的更新日志由 Tauri
updater 返回的 `body` 经 `renderMarkdown` 转换后展示。

## 数据大小与性能特性

- 数据库读取 `get_mods` 会收集全部 `ResoluteMod`（含所有版本/artifacts）到内存。
- `load_all_mods` 每次都会解析完整 manifest，并把 manifest 对象和数据库的
  installed 数据合并；没有增量更新。
- `discover` 会重新加载全部 manifest（即使前端已有索引），然后对所有未识别
  记录按文件名做子集匹配；复杂度大致为
  `mods × versions × artifacts × unrecognized × artifacts`。
- SHA-256 对每个候选已存在文件按需计算，单次发现内按路径缓存。
- 前端 `ResoluteModMap` 会一次性 patch 到 Pinia，Vuetify 表格再在前端做分组/
  过滤/分页。
