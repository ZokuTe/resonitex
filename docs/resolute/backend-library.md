# 后端业务库 `crates/resolute`

## 包信息与 feature

`crates/resolute/Cargo.toml`：

- 包名 `resolute`，版本 `0.7.0`，edition 2021，LGPL-3.0-or-later。
- 主要依赖：`tokio`（full）、`reqwest`（stream）、`serde`、`serde_json`、
  `semver`、`once_cell`、`url`、`thiserror`、`log`、`futures-util`、
  `path-clean`、`sha2`、`steamlocate`。
- 可选依赖：`native_db`（default-features=false）、`native_model`、`redb`。

Feature：

| feature | 默认 | 作用 |
| --- | --- | --- |
| `db` | 是 | 启用 `db` 模块、`native_db`/`native_model`/`redb` 和模型宏 |
| `migrate` | 是 | 启用 `models_v1` 并在打开数据库时迁移旧模型；启用 `native_db/upgrade_0_5_x` |
| `models_v1` | 否（被 `migrate` 打开） | 在 `MODELS` 中注册 v1 `ResoluteMod` 模型 |

关闭 `db` 后，`ModManager` 不再带生命周期参数，`get_all_mods` 返回
`removed: None`，安装/卸载只操作文件，不读写数据库。

## `lib.rs` 模块与 lint

导出模块：

```rust
#[cfg(feature = "db")] pub mod db;
pub mod discover;
mod error;
pub mod manager;
pub mod manifest;
pub mod models;

pub use error::Error;
pub use error::Result;
```

crate 级 `deny`：`macro_use_extern_crate`、`meta_variable_misuse`、
`unit_bindings`。

crate 级 `warn`：大量严格 lint，包括 `missing_debug_implementations`、
`unused_crate_dependencies`、`variant_size_differences`、`clippy::pedantic`、
`clippy::absolute_paths`、`clippy::arithmetic_side_effects`、
`clippy::unwrap_used`、`clippy::panic_in_result_fn`、
`clippy::print_stdout/stderr`、`clippy::tests_outside_test_module`、
`clippy::undocumented_unsafe_blocks`、`clippy::exhaustive_enums/structs` 等。
`missing_docs` 和部分文档 lint 被注释或 allow。

## `error.rs`：统一错误

`Error` 是 `#[non_exhaustive]` 的 `thiserror` 枚举：

| 变体 | 含义 |
| --- | --- |
| `Request(reqwest::Error)` | HTTP 连接/请求失败 |
| `Http(StatusCode)` | 非 2xx 状态 |
| `Io(io::Error)` | 文件/目录 I/O |
| `Task(JoinError)` | Tokio 任务失败 |
| `Path(String)` | 路径构造/越界/无法推断文件名 |
| `Url(String)` | URL 解析失败 |
| `Semver(semver::Error)` | semver 解析失败 |
| `Json(serde_json::Error)` | manifest 解析失败 |
| `Checksum { checksum, expected, file }` | 下载文件校验失败 |
| `UnknownVersion(String, Version)` | Mod 的版本表中没有指定 semver |
| `ModNotInstalled(Box<ResoluteMod>)` | 更新/卸载未安装的 Mod（Box 降低枚举大小） |
| `Artifact(ArtifactError)` | 单个 artifact 操作错误 |
| `Artifacts(ArtifactErrorVec)` | 多个删除错误 |
| `NoOldArtifact` | 调用 `delete_old` 但没有旧文件 |
| `Discovery(steamlocate::Error)` | Steam/游戏发现失败 |
| `Database(db_type::Error)` | `db` feature 下的数据库错误 |
| `ItemNotFound(String)` | 数据库按 ID 查找不到 |

`Result<T> = core::result::Result<T, Error>`。

## `db.rs`：数据库封装

### 后端

- `native_db::Database<'a>`，底层是 `redb`。
- `MODELS` 是 `Lazy<Models>`：
  - 总是定义当前 `models::ResoluteMod`；
  - `models_v1` 打开时额外定义 `models::v1::ResoluteMod`；
  - 定义失败直接 `expect`。
- 当前模型宏：`native_model(id = 1, version = 2)`；开启 `models_v1` 时带
  `from = super::v1::ResoluteMod`；`native_db` 派生。
- `id: String` 是主键，`name: String` 是 secondary key。

### `ResoluteDatabase<'a>`

| 方法 | 行为 |
| --- | --- |
| `open(db_path)` | 先尝试 `Builder::new().open(&MODELS, path)`；若错误是 `Io(NotFound)` 或 redb 存储层的 `Io(NotFound)`，调用 `create`。是否执行迁移由 `migrate` feature 决定：在 rw transaction 里 `rw.migrate::<ResoluteMod>()` 后 commit。 |
| `get_mods()` | 读事务，`scan().primary().all()` 收集全部 `ResoluteMod` |
| `get_installed_mods()` | 取全部后过滤 `installed_version.is_some()` |
| `get_mod(id)` | 主键 `read.get().primary(id.as_ref())`，返回 `Option<ResoluteMod>` |
| `store_mod(rmod)` | `rw.upsert(rmod)` + commit；同一主键覆盖（commit `ac79045` 的主题） |
| `remove_mod(rmod)` | `rw.remove(rmod)` + commit |
| `remove_mod_by_id(id)` | 先查主键，不存在则 `Error::ItemNotFound`，再删除 |

数据库日志：打开、创建、迁移、存储/删除 Mod 都会 `info!` 或 `warn!`。
所有数据库操作同步执行；异步调用方在 `spawn_blocking` 或 `block_in_place`
中调用。

## `manifest.rs`：Manifest 客户端

### 常量与配置

- 默认 URL：
  `https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json`
- `Config`（`#[non_exhaustive]`）字段：
  - `remote_url: Url`，默认上述 URL
  - `cache_file_path: Option<PathBuf>`，默认 `None`
  - `cache_stale_after: Option<Duration>`，默认 `6 * 60 * 60` 秒（6 小时）
- `Config::set_remote_url<U>(&mut self, url)`：转换失败映射为
  `Error::Url("manifest remote url")`。

### `Client`

字段：`config: Config`、`http_client: reqwest::Client`。

| 方法 | 行为 |
| --- | --- |
| `new(config, http_client)` | 直接构造 |
| `builder()` | 返回 `ClientBuilder::default()` |
| `download()` | `GET remote_url`；非 2xx → `Error::Http(status)`；读完 body 为 `String`；若配置了 `cache_file_path`，用 `tokio::fs::OpenOptions`（write/create/truncate）打开缓存并 `io::copy` 写入；返回 JSON 字符串 |
| `retrieve()` | 无缓存路径 → `download()`。有路径则尝试打开缓存：若 `cache_stale_after = Some(d)` 且 `modified + d < now`，先尝试 `download()`，成功则返回新 JSON，失败只 `warn!` 并继续读旧缓存；读缓存成功则返回内容。打开缓存失败则 `warn!` 并转为 `download()` |
| `parse(json)` | `serde_json::from_str::<ManifestData>` |

细节：

- 没有 ETag / If-Modified-Since / 条件请求。
- 过期判断基于缓存文件 mtime，使用 `SystemTime::checked_add`，溢出时
  `expect("unable to calculate cache staleness threshold")`。
- 写入缓存时直接 truncate 原文件，不是原子替换。
- 下载失败和缓存陈旧时的 fallback 只记录 warn，不向上报错。

### `ClientBuilder`

| 方法 | 行为 |
| --- | --- |
| `new()` | 默认配置 |
| `url(url)` | 解析 URL 失败直接 `expect("unable to parse given url")` panic |
| `cache(path)` | 设置缓存路径 |
| `no_cache()` | 清空缓存路径 |
| `stale_after(duration)` | 设置过期时长 |
| `never_stale()` | 设为 `None` |
| `http_client(client)` | 设置 HTTP 客户端 |
| `build()` | 构造 `Client` |

### 原始 JSON 模型

```text
ManifestData
  schemaVersion: String
  objects: HashMap<group_id, ManifestObject>
    ManifestObject
      author: HashMap<author_name, ManifestAuthor>
        ManifestAuthor { url?, icon?, support? }
      entries: HashMap<mod_id, ManifestEntry>
        ManifestEntry
          name, description, category
          sourceLocation?, website?, tags?, flags?, platforms?
          additionalAuthors?: HashMap<name, ManifestAuthor>
          versions: HashMap<Version, ManifestEntryVersion>
            artifacts: Vec<ManifestEntryArtifact>
            dependencies?: HashMap<mod_id, { version: VersionReq }>
            conflicts?: ...
            releaseUrl?
            changelog?
```

`ManifestEntryArtifact` 字段：`url`、`sha256`、`filename?`、
`installLocation?`。

serde 重命名：

- `schemaVersion` → `schema_version`
- `sourceLocation` → `source_location`
- `additionalAuthors` → `additional_authors`
- `releaseUrl` → `release_url`
- `installLocation` → `install_location`

所有结构均为 `Serialize + Deserialize + Debug + Clone`，多数 `#[non_exhaustive]`。
版本 map 的 key 直接由 `semver::Version` 反序列化，因此 manifest 中版本号
必须符合 semver。

## `models/v2.rs`：当前运行模型

### 常量

| 常量 | 值 |
| --- | --- |
| `UNRECOGNIZED_GROUP` | `dev.gawdl3y.resolute.unrecognized` |
| `UNRECOGNIZED_SEMVER` | `0.0.0-unknown`（`Lazy<Version>`） |
| `UNRECOGNIZED_ARTIFACT_BASE_URL` | `resolute://unrecognized/artifact` |
| `ResoluteModMap` | `HashMap<String, ResoluteMod>` |
| `ModDependencyMap` | `HashMap<String, VersionReq>` |

### `load_manifest(data: ManifestData) -> ResoluteModMap`

对每个 object group：

1. `build_mod_authors(object.authors)` 把 group 的 author map 转成
   `Vec<ModAuthor>`（顺序由 HashMap 迭代决定）。
2. 对每个 entry：
   - 克隆 group authors，追加 `additionalAuthors` 转换出的 authors；
   - 用 `entry.versions` 构建 `versions` map；
   - 生成 `ResoluteMod`：`id` 来自 map key，`installed_version: None`，
     `active: false`。
3. 按 `id` 收集为 `ResoluteModMap`。

版本转换：

- `dependencies` / `conflicts`：`Option<Map<id, {version}>>` 转成
  `HashMap<String, VersionReq>`；缺失为空 map。
- `artifacts`：`ManifestEntryArtifact` → `ModArtifact::from_manifest_and_category`。
- `release_url`、`changelog` 原样保留。

`ModArtifact::from_manifest_and_category`：

- `filename` 使用 manifest 值（可为空）；
- `install_location` 使用 manifest 值，否则当 `category == "Plugins"` 时设为
  `Some("/Libraries")`，其他分类为 `None`；
- `override_filename: None`。

### `ResoluteMod` 字段

| 字段 | 类型 / serde | 说明 |
| --- | --- | --- |
| `id` | `String`，DB 主键 | manifest key，例如 `com.resonitemodloader.ResoniteModLoader` |
| `name` | `String`，DB secondary key | 展示名 |
| `description` | `String` | 描述 |
| `category` | `String` | 分类；`Plugins` 特殊映射到 `Libraries` |
| `authors` | `Vec<ModAuthor>` | group authors + additional |
| `source_location` | `Option<Url>`，serde `sourceLocation` | 源码链接 |
| `website` | `Option<Url>` | 官网 |
| `tags` | `Option<Vec<String>>` | 标签 |
| `flags` | `Option<Vec<String>>` | 元标志（`deprecated` / `plugin` / `final` 等） |
| `platforms` | `Option<Vec<String>>` | 平台列表 |
| `versions` | `HashMap<Version, ModVersion>` | 所有版本 |
| `installed_version` | `Option<Version>`，serde `installedVersion` | 已安装版本 |
| `active` | `bool` | 启用标志；当前版本中未用于实际过滤 |

`#[serde(rename = "installedVersion")]` 只影响 JSON；本地 DB 使用结构字段。

方法：

- `latest_version()`：`versions.values().max_by(semver)`。
- `has_update()`：未安装返回 `None`；否则返回
  `Some(latest.semver > installed)`；若没有版本返回 `None`。
- `is_unrecognized()`：`id.starts_with(UNRECOGNIZED_GROUP)`。
- `new_unrecognized(filename, install_location, sha256)`：
  - 取文件名 stem（无 stem 用完整文件名）生成 name；
  - `id = "{UNRECOGNIZED_GROUP}.{stem.replace(' ', "-")}"`
  - description 为 `Unrecognized mod discovered in {install_location}`
  - category `"Unrecognized"`
  - authors 为 `[ModAuthor::unknown()]`
  - tags 为 `["unrecognized"]`
  - 生成 `ModVersion::new_unrecognized(...)` 并设为 installed
  - `active: true`
- `Display`：`"{name} ({id})"`。

### `ModAuthor`

字段：`name: String`、`url: Option<Url>`、`icon: Option<Url>`、
`support: Option<Url>`。`unknown()` 返回 name `"Unknown"`，其余 None。

### `ModVersion`

字段：`semver: Version`、`artifacts: Vec<ModArtifact>`、
`dependencies: ModDependencyMap`、`conflicts: ModDependencyMap`、
`release_url: Option<Url>`（serde `releaseUrl`）、`changelog: Option<String>`。

方法：

- `is_unrecognized()`：semver 等于 `0.0.0-unknown`。
- `new_unrecognized(filename, install_location, sha256)`：一个 unrecognized
  artifact，依赖/冲突为空，release/changelog 为空。
- `new_unrecognized_with_artifacts(Vec<ModArtifact>)`：合并后的未识别版本。
- `Display`：semver。

### `ModArtifact`

字段：

| 字段 | serde | 说明 |
| --- | --- | --- |
| `url: Url` | — | 下载地址；未识别 artifact 使用 `resolute://...` |
| `sha256: String` | — | 期望 SHA-256；比较时转小写 |
| `filename: Option<String>` | — | 最终文件名；None 时从 URL 推断 |
| `install_location: Option<String>` | `installLocation` | 最终目录；None 默认 `rml_mods` |
| `override_filename: Option<String>` | `overrideFilename` | 目前仅由 `.disabled` 发现逻辑写入，后续未被使用 |

方法：

- `infer_filename()`：取 URL path 的最后一段作为 `OsString`。
- `infer_install_location(category)`：`Plugins` → `PathBuf::from("Libraries")`
  （无前导斜杠），其他/None → `PathBuf::from("rml_mods")`。
  （该方法当前未被 manager 使用；manifest 转换逻辑见上。）
- `usable_filename()`：`filename` 优先，否则 `infer_filename()`；两者都没有则
  `expect` panic。
- `is_unrecognized()`：`url.as_str().starts_with("resolute://unrecognized/artifact")`。
- `dest_within(base_path)`：
  1. 从 `install_location` 取路径；`Some` 时去掉开头 `/`，`None` 用
     `rml_mods`；`base_path.join(...)`。
  2. 拼 filename：`filename` 优先，否则 `infer_filename()`；推断不到返回
     `Error::Path`。
  3. `dest.clean()`（`path-clean`），检查 `final_dest.starts_with(base_path)`；
     越界返回 `Error::Path("artifact's final destination is not a subdirectory ...")`。
- `new_unrecognized(filename, install_location, sha256)`：
  - URL path 推入 `install_location` 和 `filename`；
  - `install_location` 保证以 `/` 开头；
  - 若文件名以 `.disabled` 结尾，则 `filename` 去掉后缀，`override_filename`
    保存原始全名；
  - `url = resolute://unrecognized/artifact/<install_location>/<filename>`。
- `tmp_dest(dest)`：最终文件名追加 `.new`。
- `old_dest(dest)`：追加 `.old`。
- `Display`：优先 `filename`，否则 URL 末尾文件名，否则 URL 字符串。
- `From<ManifestEntryArtifact>`：直接复制，`override_filename: None`。

### 未识别 Mod 的路径细节

`new_unrecognized` 对 `Foo.dll.disabled` 的产物：

```text
filename          = "Foo.dll"
override_filename = "Foo.dll.disabled"
url               = resolute://unrecognized/artifact/rml_mods/Foo.dll.disabled
```

但 `dest_within` 只看 `filename`，所以删除/校验会指向 `Foo.dll` 而不是实际
的 `Foo.dll.disabled`；`override_filename` 在所有代码中都没有被读取。这是
“禁用 Mod 检测”未完成的重要证据。

## `models/v1.rs` 与迁移

v1 模型为数据库升级保留：

- `v1::ResoluteMod`：字段与 v2 相同但 **没有 `active`**；DB 宏为
  `native_model(id = 1, version = 1)`；`name` 同样是 secondary key。
- `v1::ModVersion`：没有 `changelog`。
- `v1::ModArtifact`：没有 `override_filename`。
- 两边的 `From` 实现：
  - v1 → v2：`active = installed_version.is_some()`；
    `ModVersion.changelog = None`；`ModArtifact.override_filename = None`。
  - v2 → v1：丢弃 `active`、`changelog`、`override_filename`。
- `models/mod.rs`：`v1` 只在 `all(feature = "db", feature = "models_v1")`
  下编译；默认导出 `v2::*`。

## `discover.rs`：目录和已安装 Mod 发现

### `discover::resonite(Option<SteamDir>) -> Result<Option<PathBuf>>`

1. 未传入 SteamDir 时调用 `SteamDir::locate()`。
2. `steam.find_app(2_519_830)`（Resonite 的 Steam AppID）。
3. 找到 `(resonite, library)` 后，`library.resolve_app_dir(&resonite)` 得到
   游戏目录。
4. 没有找到返回 `Ok(None)`。

所有 `steamlocate` 错误通过 `Error::Discovery` 传播。

### `discover::mods(base_path, mods: &ResoluteModMap)`

先 `mods_by_checksum(base, mods)`，再用其结果作为 `already_discovered` 调用
`mods_by_filename(base, mods, Some(&discovered))`，最后合并返回。

只扫描文件名，不递归子目录；不删除数据库里已经不存在的已安装记录。

### `mods_by_checksum(base_path, mods)`

算法（按 mod → version → artifact 循环）：

1. 对每个 artifact 计算 `dest_within(base)`；路径错误则 `continue 'versions`
   （跳过该版本）。
2. 用 `HashMap<PathBuf, Option<String>>` 作为本次扫描的 checksum 缓存避免重复
   读文件。
   - `Some(Some(hash))` 且 hash 不等于期望 → 跳过该版本；
   - `Some(None)`（之前打开/不存在）→ 跳过该版本；
   - 未缓存则 `File::open`，失败缓存 `None` 并跳过版本。
3. 流式 `io::copy(file, Sha256)` 计算十六进制 hash，写入缓存；不匹配则跳过
   版本。
4. 所有 artifact 都匹配（包括没有任何 artifact 的版本）时，认为该 mod 的该
   semver 已安装：
   - 克隆 mod，设置 `installed_version = Some(semver)`；
   - 写入 discovered，结束该 mod 的版本/artifact 循环。

关键特性：

- 版本按 `HashMap` 迭代顺序检查，**不保证先检查最新版本**；多个版本文件同时
  存在时会命中任意一个匹配版本。
- 期望 hash 会转小写后再比较。
- 如果 artifact 的文件名由 URL 推断失败，`dest_within` 返回错误并跳过整个
  版本。
- 用缓存避免同一路径重复 hash，但缓存只在单次调用内有效。

### `mods_by_filename(base_path, mods, already_discovered)`

扫描 `base_path/rml_mods` 和 `base_path/rml_libs`（顺序固定），对每个直接
文件：

1. 如果已在 `already_discovered` 中，跳过：
   - 取每个已发现 mod 的 `installed_version`；
   - 找它该版本的 artifacts；
   - 若某个 artifact 的 `usable_filename()` 等于当前文件名，即认为已处理。
2. 在传入的 `mods`（manifest 全部 Mod）中找 **第一个** 任意版本的 artifact
   文件名等于当前文件名的 mod：
   - `artifact.filename` 优先，否则 `infer_filename()`；
   - 与 `artifact_file.file_name()` 比较 `OsString`。
3. 打开文件并流式计算 SHA-256（不用于匹配，只写进未识别 artifact）。
4. 文件名转 `&str`，失败则记录 error 跳过。
5. 如果找到了已知 mod：
   - 新建 `ModVersion::new_unrecognized(filename, dirname, sha256)`；
   - semver 是 `0.0.0-unknown`；
   - 插入已知 mod 的 versions（同 key 覆盖），设置 `installed_version`；
   - 写入 discovered；
6. 如果没找到：
   - `ResoluteMod::new_unrecognized(filename, dirname, sha256)` 创建完全未识别
     Mod，ID 基于文件名 stem；
   - 写入 discovered。

注意：字符串 `"rml_mods"` / `"rml_libs"` 被作为 installLocation 传给
unrecognized 构造函数；构造函数会补前导 `/`，因此最终 URL 为
`resolute://unrecognized/artifact/rml_mods/<file>`。

## `manager/mod.rs`：ModManager

### 结构

```rust
pub struct ModManager<'a> {
    pub db: ResoluteDatabase<'a>, // 仅 db feature
    pub downloader: Downloader,
    pub deleter: Deleter,
    base_dest: PathBuf,
    http_client: reqwest::Client,
}
```

宏 `impl_ModManager_with_without_db!` 用于生成有/无 `db` feature 的 impl 块。

`new(db, base_dest, http_client)`：

- 构造 `DownloaderBuilder::new().base(base_dest).http_client(http_client.clone()).build()`；
- `Deleter::new(base_dest)`；
- 保存 `base_dest` 和 `http_client`。

### 查询

| 方法 | 行为 |
| --- | --- |
| `get_installed_mods()` | `block_in_place` 读 DB 的 installed 列表，转成 `ResoluteModMap`；返回 `LoadedMods { mods, removed: None }` |
| `get_all_mods(manifest_config, bypass_cache)` | 构造 manifest Client；`bypass_cache ? download : retrieve`；`spawn_blocking` 里解析 JSON + `load_manifest`；有 db 时 `mark_installed_mods`；返回 `LoadedMods { mods, removed }` |

### `mark_installed_mods(&self, mods: &mut ResoluteModMap)`

用于把数据库中的已安装信息与最新 manifest 合并，并修复未识别记录：

1. 取 `installed_mods = get_installed_mods()`。
2. 收集数据库里所有 `is_unrecognized()` 的 mod 为 `unrecognized_mods`。
3. 对 manifest 中每个 `(id, rmod)`：
   - 若数据库有同 ID 的 installed mod：
     - 复制 `installed_version`；
     - 如果该版本不在 manifest 的 versions 中，从数据库 install 对象里取
       对应版本并插入；找不到返回 `Error::UnknownVersion`。
   - 如果存在未识别 mod：
     - 取该 manifest mod 的 `latest_version()`（无版本则跳过）；
     - 收集 latest 所有 artifact 的 `usable_filename()` 到
       `expected_artifact_names`（HashSet）；
     - 对每个未识别 mod，取它的 latest 版本，收集 artifact filenames；
     - 若未识别 artifact 的文件名集合是 expected 的 **子集**
       （`artifact_names.difference(&expected_artifact_names).is_empty()`），
       则选中它；
     - 将所有选中未识别 mod 的 latest artifacts 展平，用
       `ModVersion::new_unrecognized_with_artifacts` 合成一个 `0.0.0-unknown`
       版本；
     - 把该版本插入 manifest mod 的 versions，并设 `installed_version`；
     - 在 `block_in_place` 中：逐个 `remove_mod_by_id` 未识别 mod，记录到
       `removed_mods`；再 `store_mod` 这个已知 mod（`upsert`）。
4. 返回 `Option<ResoluteModMap>`：有移除则 Some，否则 None。

注意：这是一个跨 manifest 与数据库的“修复/合并”过程；代码用 `latest` 版本做
文件名子集匹配，会删除旧的未识别数据库记录并写入已知 mod 记录。`removed`
列表回传给前端，用于从 UI 旧 map 中删除未识别 ID（但前端随后会整体 patch
新 map）。

### 安装、更新、卸载

```rust
install_mod(rmod, version: impl AsRef<str>, progress) -> Result<()>
update_mod(rmod, version, progress) -> Result<()>
uninstall_mod(rmod) -> Result<()>
```

- `install_mod`：
  - `Version::parse(version)`；
  - 在 `rmod.versions` 中找版本，缺失 → `UnknownVersion`；
  - `downloader.download_version(version, progress)`；
  - `db` 下克隆 rmod，设置 `installed_version = Some(version.semver)`，在
    `block_in_place` 中 `store_mod`。
- `update_mod`：
  - 必须先有 `rmod.installed_version`，否则 `ModNotInstalled(Box(rmod))`；
  - 旧版本在 `versions` 中缺失 → `UnknownVersion`；
  - 解析并查找新版本；
  - 调用 `install_mod(rmod, new.semver, progress)`（先下载新文件并写 DB）；
  - 再 `deleter.delete_artifacts_diff(old.artifacts, new.artifacts)`，删除只存在
    于旧版本的路径。
- `uninstall_mod`：
  - 必须有 `installed_version` 且在 versions 中找到，否则错误；
  - `deleter.delete_version(version)`；
  - `db` 下 `remove_mod_by_id(&rmod.id)`。

更新时数据库中的 `installed_version` 是在 `install_mod` 内的 clone 上更新的；
传入的 `rmod` 本身不被 Rust 侧修改（前端负责更新自己的对象）。

### 发现

```rust
discover_installed_mods(manifest_config) -> Result<ResoluteModMap>
```

1. `get_all_mods(manifest_config, false)`（不带 bypass）。
2. `block_in_place` 调 `discover::mods(base_dest, all_mods)`。
3. `db` 下对每个 discovered mod 执行 `store_mod`（upsert）。
4. 返回发现 map。

发现过程不会先清空 DB 中未被发现的 installed 记录，也不会标记 removed。

### 运行时配置修改

- `set_base_dest(path)`：同步更新 `self.base_dest`、`downloader.base_dest`、
  `deleter.base_dest`。
- `set_http_client(client)`：同步更新 `downloader.http_client` 和
  `self.http_client`。

### `LoadedMods`

```rust
pub struct LoadedMods {
    pub mods: ResoluteModMap,
    pub removed: Option<ResoluteModMap>,
}
```

Serialize/Deserialize，供 Tauri command 直接返回前端。

## `manager/download.rs`：下载与事务式替换

### `Downloader`

字段 `base_dest: PathBuf`、`http_client: reqwest::Client`；`#[non_exhaustive]`。
`DownloaderBuilder` 提供 `base`、`http_client`、`build`。

`download_version(version, progress)` 的完整事务流程：

1. 顺序遍历 `version.artifacts`，调用 `download_artifact`：
   - 成功收集 `DownloadedArtifact`；
   - 遇到第一个错误就停止，并记录 `install_error`。
2. 若下载阶段失败：
   - 对每个已下载 artifact 调 `cancel()`（删除 `.new`）；
   - 返回原始错误。
3. 下载全部成功后，顺序 `finalize()`：
   - 成功收集 `FinalizedArtifact`；
   - 第一个 finalize 错误停止。
4. 若 finalize 阶段失败：
   - 对每个已 finalize 的 artifact 调 `undo()`；
   - 返回错误。
5. 全部 finalize 成功：对 `has_old` 的 finalized artifact 调 `delete_old()`；
   删除旧文件失败只记 `error!`，不使整体失败。
6. 返回 `Ok(())`。

### `download_artifact(artifact, progress)`

1. `final_dest = artifact.dest_within(base_dest)`；失败映射为
   `ArtifactAction::Download` 的 `ArtifactError`。
2. `tmp_dest = ModArtifact::tmp_dest(final_dest)`（`<final>.new`）。
3. `create_dir_all(tmp_dest.parent())`；`AlreadyExists` 视为成功，其他 I/O
   错误映射为带路径的 `ArtifactError`。
4. 调 `download(url, tmp_dest, sha256, progress)`。
5. 返回 `DownloadedArtifact { artifact, final_dest, tmp_dest }`。

### `download(url, dest, checksum, progress)`

1. `http_client.get(url.clone()).send()`。
2. 非 2xx → `Error::Http(status)`。
3. `total_bytes = response.content_length().unwrap_or(0)`。
4. `BufWriter::new(fs::File::create(dest))` + `response.bytes_stream()` +
   `Sha256`。
5. 每个 chunk：
   - `file.write_all(&chunk)`；
   - `hasher.update(&chunk)`；
   - `progress(chunk.len() as u64, total_bytes)`。
6. `flush()`。
7. 比较 `format!("{:x}", digest)` 与 `checksum.to_lowercase()`：
   - 不匹配：删除目标文件，返回 `Error::Checksum`。
8. 成功返回。

**进度回调语义**：第一个参数是**当前 chunk 的字节数**，不是累计已下载字节数；
第二个是 `Content-Length`（缺失时 0）。调用方如果按累计进度使用会得到错误
结果。当前 Tauri app 的安装 command 传入的是 no-op 闭包。

### `DownloadedArtifact` 与 `FinalizedArtifact`

`DownloadedArtifact`：

- `finalize()`：
  - `old_dest = final_dest 追加 .old`；
  - `rename(final_dest → old_dest, ignore_nonexistent=true)`，返回是否有
    旧文件；
  - `rename(tmp_dest → final_dest, ignore_nonexistent=false)`；
  - 返回 `FinalizedArtifact`，记录 `old_dest: Option`。
- `cancel()`：删除 `.new`（ignore_nonexistent=true）。

`FinalizedArtifact`：

- `undo()`：删除最终文件（ignore_nonexistent=true）；如果 `old_dest` 存在，
  将 `.old` 重命名回最终路径。
- `delete_old()`：无旧文件返回 `Error::NoOldArtifact`；否则删除 `.old`。
- `has_old()`：是否记录了旧文件。

两者都实现 `Display`，委托给 artifact 的 Display。

## `manager/delete.rs`：删除

`Deleter { pub base_dest: PathBuf }`。

- `delete_version(version)`：
  - 遍历 artifact 调 `delete_artifact`；
  - 每个 artifact 失败收集到 `ArtifactErrorVec`；
  - 空返回 `Ok`，否则返回 `Err(ArtifactErrorVec)`。
- `delete_artifact(artifact)`：
  - `dest_within(base_dest)`，失败映射为 Delete 动作的错误；
  - `artifacts::delete(path, ignore_nonexistent=true)`；
  - 返回被删除（或尝试删除）的 path；不存在不报错。
- `delete_artifacts_diff(old, new)`：
  - 两边分别把 artifact 转成 `HashSet<PathBuf>`；
  - 计算 `old_paths - new_paths`；
  - 逐个 `delete(ignore_nonexistent=true)`，失败收集；
  - 无论失败与否都记录 `info!("Deleted left-over artifact file ...")`；
  - 有失败返回 `Error::Artifacts(ArtifactErrorVec)`。

## `manager/artifacts.rs`：Artifact 错误辅助

- `delete(path, ignore_nonexistent) -> Result<bool, ArtifactError>`：
  `remove_file`；成功 `true`；NotFound 且 ignore 时 `false`；其他错误包装为
  `ArtifactError { action: Delete, path: Some, source: Box<Error> }`。
- `rename(from, to, ignore_nonexistent)`：同样语义，action 为 Rename，错误路径
  记录 `from`。
- `ArtifactError { action: ArtifactAction, path: Option<PathBuf>, source: Box<Error> }`：
  `new`、`new_pathless`；`Error::source` 委托；Display 带 action/path/source。
- `ArtifactAction`：`Download` / `Delete` / `Rename`；Display 小写英文。
- `ArtifactErrorVec(pub Vec<ArtifactError>)`：`new`、`push`、`is_empty`、`len`；
  Display 用逗号连接并加方括号；`Error` 实现。
- `MappableToArtifactError<T>` trait：为 `Result<T, E: Into<Error>>` 提供
  `map_artifact_err(action, path)` 和 `map_pathless_artifact_err(action)`。

## 调用示例（伪代码）

```rust
// 应用初始化后
let db = ResoluteDatabase::open(".../resolute.db")?;
let client = reqwest::Client::builder().use_rustls_tls().build()?;
let manager = ModManager::new(db, resonite_dir, client);

// 加载 manifest 并标记已安装
let config = manifest::Config {
    cache_file_path: Some(cache_path),
    ..Default::default()
};
let loaded = manager.get_all_mods(config, false).await?;
let mods = loaded.mods;

// 安装
let m = &mods["com.example.mod"];
manager.install_mod(m, "1.2.3", |_chunk, _total| {}).await?;

// 更新
manager.update_mod(m, "1.2.4", |_, _| {}).await?;

// 卸载
manager.uninstall_mod(m).await?;

// 发现
let discovered = manager.discover_installed_mods(config).await?;
```

（以上 `Config` 的 struct literal 只作字段示意；`Config` 是 non_exhaustive，
外部 crate 应通过 `ClientBuilder` 或可变字段设置配置。）
