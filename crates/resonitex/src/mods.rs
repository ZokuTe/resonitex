//! Machine-level mod manager handle and demo data.
//!
//! The pure manifest/store/download/discovery logic lives in the
//! `resonite-mod` crate. This module wires it to Resonitex's Tokio runtime and
//! UI event channel so the render thread never performs mod I/O.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use async_channel::Sender;
use notify::{EventKind, RecursiveMode, Watcher};
use resonite_mod::{
    DiscoveryOutcome, InstallProgress, LoadedMods, ManifestConfig, Mod, ModArtifact, ModAuthor,
    ModIndex, ModManager, ModStore, ModVersion,
};
use semver::Version;
use tokio::runtime::Handle;
use tokio::sync::Mutex;

use crate::state::UiEvent;

pub const RML_MOD_ID: &str = "com.resonitemodloader.ResoniteModLoader";
pub const HARMONY_MOD_ID: &str = "net.pardeike.harmony";
pub const RML_LAUNCH_ASSEMBLY: &str = "Libraries/ResoniteModLoader.dll";

/// Whether a backend error string represents a user-requested cancellation.
pub(crate) fn is_operation_cancelled(error: &str) -> bool {
    error == resonite_mod::CANCELLED_MESSAGE
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrereqState {
    Missing,
    Unknown { latest: Version },
    Outdated { installed: Version, latest: Version },
}

/// Evaluate whether RML/Harmony needs attention. Latest means the highest
/// semver in the manifest, including prereleases: Resonite updates frequently
/// and the loader ecosystem tracks those updates with prerelease builds.
pub fn prereq_state(rmod: &Mod) -> Option<PrereqState> {
    let latest = rmod.latest_semver()?;
    if *latest == resonite_mod::unknown_version() {
        return None;
    }
    match rmod.installed_version.as_ref() {
        None => Some(PrereqState::Missing),
        Some(installed) if *installed == resonite_mod::unknown_version() => {
            Some(PrereqState::Unknown {
                latest: latest.clone(),
            })
        }
        Some(installed) if latest > installed => Some(PrereqState::Outdated {
            installed: installed.clone(),
            latest: latest.clone(),
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModAction {
    Install,
    Update,
    Uninstall,
}

pub enum ModsEvent {
    Loaded {
        seq: u64,
        result: Result<LoadedMods, String>,
    },
    Discovered {
        seq: u64,
        result: Result<DiscoveryOutcome, String>,
    },
    FolderChanged,
    Synced {
        seq: u64,
        result: Result<LoadedMods, String>,
    },
    Progress {
        mod_id: String,
        name: String,
        version: String,
        progress: InstallProgress,
    },
    Finished {
        mod_id: String,
        name: String,
        action: ModAction,
        version: Option<String>,
        result: Result<(), String>,
    },
}

struct FolderWatch {
    base: PathBuf,
    paths: Vec<PathBuf>,
    _watcher: notify::RecommendedWatcher,
}

#[derive(Clone)]
pub struct ModsHandle {
    manager: Arc<Mutex<Option<ModManager>>>,
    demo: bool,
    /// Per-operation cancellation tokens keyed by mod id. Starting another
    /// operation never resets a token that belongs to a different mod.
    cancels: Arc<StdMutex<HashMap<String, Arc<AtomicBool>>>>,
    runtime: Handle,
    ui_tx: Sender<UiEvent>,
    watch: Arc<StdMutex<Option<FolderWatch>>>,
    watch_generation: Arc<AtomicU64>,
    latest_load: Arc<AtomicU64>,
    latest_sync: Arc<AtomicU64>,
    latest_discover: Arc<AtomicU64>,
}

impl ModsHandle {
    pub fn new(runtime: Handle, ui_tx: Sender<UiEvent>, demo: bool) -> Self {
        Self {
            manager: Arc::new(Mutex::new(None)),
            demo,
            cancels: Arc::new(StdMutex::new(HashMap::new())),
            runtime,
            ui_tx,
            watch: Arc::new(StdMutex::new(None)),
            watch_generation: Arc::new(AtomicU64::new(0)),
            latest_load: Arc::new(AtomicU64::new(0)),
            latest_sync: Arc::new(AtomicU64::new(0)),
            latest_discover: Arc::new(AtomicU64::new(0)),
        }
    }

    async fn configured_manager(
        slot: &Arc<Mutex<Option<ModManager>>>,
        demo: bool,
        base_dest: Option<PathBuf>,
        manifest_url: Option<String>,
    ) -> Result<ModManager, String> {
        let mut guard = slot.lock().await;
        if guard.is_none() {
            let store = if demo {
                ModStore::open_in_memory()
            } else {
                ModStore::open(store_path()).or_else(|error| {
                    tracing::error!(%error, "unable to open mods.db; using an in-memory store");
                    ModStore::open_in_memory()
                })
            }
            .unwrap_or_else(|error| {
                panic!("unable to create in-memory mod store: {error}");
            });
            let manifest =
                ManifestConfig::default().with_cache(cache_dir().join("mod-manifest.json"));
            *guard = Some(ModManager::new(
                PathBuf::new(),
                store,
                http_client(),
                manifest,
            ));
        }
        let manager = guard.as_mut().expect("mod manager initialized");
        configure(manager, base_dest, manifest_url)?;
        Ok(manager.clone())
    }

    /// Requests cancellation for one in-flight install/update operation.
    /// Returns false when that mod has no cancellable operation.
    pub fn cancel_mod(&self, mod_id: &str) -> bool {
        let token = self
            .cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(mod_id)
            .cloned();
        let Some(token) = token else {
            return false;
        };
        token.store(true, Ordering::Relaxed);
        true
    }

    #[cfg(test)]
    pub(crate) fn cancel_state(&self, mod_id: &str) -> Option<bool> {
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(mod_id)
            .map(|token| token.load(Ordering::Relaxed))
    }

    pub fn invalidate_pending(&self) {
        self.latest_load.store(0, Ordering::SeqCst);
        self.latest_sync.store(0, Ordering::SeqCst);
        self.latest_discover.store(0, Ordering::SeqCst);
    }

    #[cfg(test)]
    fn manager_initialized(&self) -> bool {
        self.manager
            .try_lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    pub fn load_all(
        &self,
        base_dest: Option<PathBuf>,
        manifest_url: Option<String>,
        bypass_cache: bool,
        seq: u64,
    ) {
        self.latest_load.store(seq, Ordering::SeqCst);
        let manager = self.manager.clone();
        let demo = self.demo;
        let latest = self.latest_load.clone();
        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            if !is_current(&latest, seq) {
                return;
            }
            let result = async {
                let manager =
                    Self::configured_manager(&manager, demo, base_dest, manifest_url).await?;
                manager
                    .load_all(bypass_cache)
                    .await
                    .map_err(|error| error.to_string())
            }
            .await;
            if !is_current(&latest, seq) {
                return;
            }
            let _ = tx
                .send(UiEvent::Mods(ModsEvent::Loaded { seq, result }))
                .await;
        });
    }

    pub fn discover(&self, base_dest: Option<PathBuf>, manifest_url: Option<String>, seq: u64) {
        self.latest_discover.store(seq, Ordering::SeqCst);
        let manager = self.manager.clone();
        let demo = self.demo;
        let latest = self.latest_discover.clone();
        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            if !is_current(&latest, seq) {
                return;
            }
            let result = async {
                let manager =
                    Self::configured_manager(&manager, demo, base_dest, manifest_url).await?;
                manager.discover().await.map_err(|error| error.to_string())
            }
            .await;
            if !is_current(&latest, seq) {
                return;
            }
            let _ = tx
                .send(UiEvent::Mods(ModsEvent::Discovered { seq, result }))
                .await;
        });
    }

    pub fn sync(&self, base_dest: Option<PathBuf>, manifest_url: Option<String>, seq: u64) {
        self.latest_sync.store(seq, Ordering::SeqCst);
        let manager = self.manager.clone();
        let demo = self.demo;
        let latest = self.latest_sync.clone();
        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            if !is_current(&latest, seq) {
                return;
            }
            let result = async {
                let manager =
                    Self::configured_manager(&manager, demo, base_dest, manifest_url).await?;
                manager.sync().await.map_err(|error| error.to_string())
            }
            .await;
            if !is_current(&latest, seq) {
                return;
            }
            let _ = tx
                .send(UiEvent::Mods(ModsEvent::Synced { seq, result }))
                .await;
        });
    }

    /// Watch the mod directories under the Resonite folder. External
    /// create/delete/rename operations are debounced and reported as
    /// `ModsEvent::FolderChanged`; installing through the app stays silent and
    /// is already followed by an explicit reload.
    pub fn watch_folder(&self, base: Option<PathBuf>, demo: bool) {
        if demo {
            self.clear_watcher();
            return;
        }
        let Some(base) = base.filter(|path| path.is_dir()) else {
            self.clear_watcher();
            return;
        };
        let mut paths = vec![base.clone()];
        for name in ["rml_mods", "rml_libs", "Libraries"] {
            let path = base.join(name);
            if path.is_dir() {
                paths.push(path);
            }
        }
        if let Ok(guard) = self.watch.lock() {
            if let Some(existing) = guard.as_ref()
                && existing.base == base
                && existing.paths == paths
            {
                return;
            }
        }

        let generation = self.watch_generation.load(Ordering::SeqCst).wrapping_add(1);
        let watch_generation = self.watch_generation.clone();
        let tx = self.ui_tx.clone();
        let runtime = self.runtime.clone();
        let pending = Arc::new(AtomicBool::new(false));
        let pending_cb = pending.clone();
        let base_cb = base.clone();
        let handler =
            move |result: notify::Result<notify::Event>| {
                let Ok(event) = result else {
                    return;
                };
                if watch_generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                if matches!(event.kind, EventKind::Access(_)) {
                    return;
                }
                if !event.paths.iter().any(|path| {
                    !is_ignored_mod_watch_path(path) && is_mod_watch_path(path, &base_cb)
                }) {
                    return;
                }
                if pending_cb.swap(true, Ordering::SeqCst) {
                    return;
                }
                let tx = tx.clone();
                let pending = pending_cb.clone();
                let watch_generation = watch_generation.clone();
                runtime.spawn(async move {
                    if watch_generation.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    pending.store(false, Ordering::SeqCst);
                    if watch_generation.load(Ordering::SeqCst) != generation {
                        return;
                    }
                    let _ = tx.send(UiEvent::Mods(ModsEvent::FolderChanged)).await;
                });
            };
        let mut watcher = match notify::recommended_watcher(handler) {
            Ok(watcher) => watcher,
            Err(error) => {
                tracing::warn!(%error, "unable to create mod folder watcher");
                return;
            }
        };
        for path in &paths {
            if let Err(error) = watcher.watch(path, RecursiveMode::NonRecursive) {
                tracing::warn!(path = %path.display(), %error, "unable to watch mod folder");
            }
        }
        self.watch_generation.store(generation, Ordering::SeqCst);
        let mut guard = self
            .watch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(FolderWatch {
            base,
            paths,
            _watcher: watcher,
        });
    }

    pub fn stop_watching(&self) {
        self.clear_watcher();
    }

    fn clear_watcher(&self) {
        self.watch_generation.fetch_add(1, Ordering::SeqCst);
        let mut guard = self
            .watch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = None;
    }

    pub fn install(
        &self,
        base_dest: Option<PathBuf>,
        manifest_url: Option<String>,
        rmod: Mod,
        version: Version,
    ) {
        self.spawn_install_like(base_dest, manifest_url, rmod, version, ModAction::Install);
    }

    pub fn update(
        &self,
        base_dest: Option<PathBuf>,
        manifest_url: Option<String>,
        rmod: Mod,
        version: Version,
    ) {
        self.spawn_install_like(base_dest, manifest_url, rmod, version, ModAction::Update);
    }

    fn spawn_install_like(
        &self,
        base_dest: Option<PathBuf>,
        manifest_url: Option<String>,
        rmod: Mod,
        version: Version,
        action: ModAction,
    ) {
        let manager = self.manager.clone();
        let demo = self.demo;
        let tx = self.ui_tx.clone();
        let mod_id = rmod.id.clone();
        let name = rmod.name.clone();
        let version_text = version.to_string();
        let progress_tx = self.ui_tx.clone();
        let progress_mod_id = mod_id.clone();
        let progress_name = name.clone();
        let progress_version = version_text.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(mod_id.clone(), cancel.clone());
        let cancels = self.cancels.clone();
        let cancel_mod_id = mod_id.clone();
        let runtime = self.runtime.clone();
        runtime.spawn(async move {
            let progress = move |progress: InstallProgress| {
                let _ = progress_tx.try_send(UiEvent::Mods(ModsEvent::Progress {
                    mod_id: progress_mod_id.clone(),
                    name: progress_name.clone(),
                    version: progress_version.clone(),
                    progress,
                }));
            };
            let result = async {
                let manager =
                    Self::configured_manager(&manager, demo, base_dest, manifest_url).await?;
                match action {
                    ModAction::Install => {
                        manager
                            .install(&rmod, &version, progress, Some(&cancel))
                            .await
                    }
                    ModAction::Update => {
                        manager
                            .update(&rmod, &version, progress, Some(&cancel))
                            .await
                    }
                    ModAction::Uninstall => unreachable!(),
                }
                .map_err(|error| error.to_string())
            }
            .await;
            {
                let mut guard = cancels
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if guard
                    .get(&cancel_mod_id)
                    .is_some_and(|token| Arc::ptr_eq(token, &cancel))
                {
                    guard.remove(&cancel_mod_id);
                }
            }
            let _ = tx
                .send(UiEvent::Mods(ModsEvent::Finished {
                    mod_id,
                    name,
                    action,
                    version: Some(version_text),
                    result,
                }))
                .await;
        });
    }

    pub fn uninstall(&self, base_dest: Option<PathBuf>, manifest_url: Option<String>, rmod: Mod) {
        let manager = self.manager.clone();
        let demo = self.demo;
        let tx = self.ui_tx.clone();
        let mod_id = rmod.id.clone();
        let name = rmod.name.clone();
        self.runtime.spawn(async move {
            let result = async {
                let manager =
                    Self::configured_manager(&manager, demo, base_dest, manifest_url).await?;
                manager
                    .uninstall(&rmod)
                    .await
                    .map_err(|error| error.to_string())
            }
            .await;
            let _ = tx
                .send(UiEvent::Mods(ModsEvent::Finished {
                    mod_id,
                    name,
                    action: ModAction::Uninstall,
                    version: rmod.installed_version.map(|version| version.to_string()),
                    result,
                }))
                .await;
        });
    }
}

fn is_current(counter: &AtomicU64, seq: u64) -> bool {
    seq != 0 && counter.load(Ordering::SeqCst) == seq
}

fn is_ignored_mod_watch_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    name.starts_with(".resonitex-tmp-") || name.ends_with(".new") || name.ends_with(".old")
}

fn is_mod_watch_path(path: &Path, base: &Path) -> bool {
    ["rml_mods", "rml_libs", "Libraries"].iter().any(|name| {
        let root = base.join(name);
        path == root || path.starts_with(&root)
    })
}

fn configure(
    manager: &mut ModManager,
    base_dest: Option<PathBuf>,
    manifest_url: Option<String>,
) -> Result<(), String> {
    manager.set_base_dest(base_dest.unwrap_or_default());
    let mut config = manager.manifest_config().clone();
    config
        .set_url(manifest_url.as_deref())
        .map_err(|error| error.to_string())?;
    manager.set_manifest_config(config);
    Ok(())
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "unable to build mod HTTP client; using default");
            reqwest::Client::new()
        })
}

pub fn store_path() -> PathBuf {
    crate::store::data_dir().join("mods.db")
}

fn select_cache_base(
    xdg: Option<PathBuf>,
    home: Option<PathBuf>,
    platform_fallback: Option<PathBuf>,
) -> PathBuf {
    if let Some(xdg) = xdg.filter(|path| path.is_absolute()) {
        return xdg;
    }
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        return home.join(".cache");
    }
    if let Some(fallback) = platform_fallback.filter(|path| path.is_absolute()) {
        return fallback;
    }
    PathBuf::from(".")
}

pub fn cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RESONITEX_CACHE_DIR").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let xdg = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(windows)]
    let platform_fallback = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        })
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|path| path.join(".cache"))
        });
    #[cfg(not(windows))]
    let platform_fallback = None;
    select_cache_base(xdg, home, platform_fallback).join("resonitex")
}

/// Fictional data used by `--demo`; no filesystem, network, or store access.
pub fn demo_mods() -> ModIndex {
    fn artifact(filename: &str, sha: &str) -> ModArtifact {
        ModArtifact {
            url: format!("https://example.com/mods/{filename}"),
            sha256: sha.to_owned(),
            filename: Some(filename.to_owned()),
            install_location: Some(
                if filename.ends_with(".dll") && filename.contains("Harmony") {
                    "/Libraries"
                } else {
                    "/rml_mods"
                }
                .to_owned(),
            ),
        }
    }

    fn version(
        semver: &str,
        artifacts: Vec<ModArtifact>,
        release_url: Option<&str>,
        changelog: Option<&str>,
        dependencies: &[(&str, &str)],
        conflicts: &[(&str, &str)],
    ) -> ModVersion {
        let semver = Version::parse(semver).expect("demo semver");
        ModVersion {
            semver,
            artifacts,
            dependencies: dependencies
                .iter()
                .map(|(id, requirement)| ((*id).to_owned(), (*requirement).to_owned()))
                .collect(),
            conflicts: conflicts
                .iter()
                .map(|(id, requirement)| ((*id).to_owned(), (*requirement).to_owned()))
                .collect(),
            release_url: release_url.map(str::to_owned),
            changelog: changelog.map(str::to_owned),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        index: &mut ModIndex,
        id: &str,
        name: &str,
        description: &str,
        category: &str,
        author: &str,
        tags: &[&str],
        flags: Option<&[&str]>,
        platforms: Option<&[&str]>,
        installed: Option<(&str, &str)>,
        versions: Vec<(&str, ModVersion)>,
    ) {
        let mut map = std::collections::BTreeMap::new();
        let mut installed_version = None;
        for (semver, version) in versions {
            let parsed = Version::parse(semver).expect("demo semver");
            if installed.is_some_and(|(installed, _)| installed == semver) {
                installed_version = Some(parsed.clone());
            }
            map.insert(parsed, version);
        }
        index.insert(
            id.to_owned(),
            Mod {
                id: id.to_owned(),
                name: name.to_owned(),
                description: description.to_owned(),
                category: category.to_owned(),
                authors: vec![ModAuthor {
                    name: author.to_owned(),
                    url: Some("https://example.com".to_owned()),
                    icon: None,
                    support: None,
                }],
                source_location: Some("https://github.com/example/mod".to_owned()),
                website: Some("https://example.com/mod".to_owned()),
                tags: Some(tags.iter().map(|tag| (*tag).to_owned()).collect()),
                flags: flags.map(|flags| flags.iter().map(|flag| (*flag).to_owned()).collect()),
                platforms: platforms
                    .map(|platforms| platforms.iter().map(|p| (*p).to_owned()).collect()),
                versions: map,
                installed_version,
                active: false,
            },
        );
    }

    let hash_a = "a".repeat(64);
    let hash_b = "b".repeat(64);
    let hash_c = "c".repeat(64);
    let hash_d = "d".repeat(64);
    let mut index = ModIndex::new();

    add(
        &mut index,
        "com.resonitemodloader.ResoniteModLoader",
        "Resonite Mod Loader",
        "Loads Resonite mods and libraries at startup.",
        "Plugins",
        "resonite-modding-group",
        &["core", "loader"],
        None,
        None,
        Some(("2.0.0", "")),
        vec![(
            "2.0.0",
            version(
                "2.0.0",
                vec![artifact("ResoniteModLoader.dll", &hash_a)],
                Some("https://github.com/resonite-modding-group/ResoniteModLoader/releases"),
                Some("Loader update with improved startup diagnostics."),
                &[],
                &[],
            ),
        )],
    );
    add(
        &mut index,
        "net.pardeike.harmony",
        "Harmony",
        "Runtime patching library used by ResoniteModLoader and mods.",
        "Plugins",
        "pardeike",
        &["core", "library"],
        None,
        None,
        Some(("2.4.3", "")),
        vec![
            (
                "3.0.0-rc.9",
                version(
                    "3.0.0-rc.9",
                    vec![artifact("0Harmony.dll", &hash_c)],
                    Some("https://harmony.pardeike.net/"),
                    Some("Prerelease tuned for the latest Resonite update."),
                    &[],
                    &[],
                ),
            ),
            (
                "2.4.3",
                version(
                    "2.4.3",
                    vec![artifact("Harmony.dll", &hash_b)],
                    Some("https://harmony.pardeike.net/"),
                    None,
                    &[],
                    &[],
                ),
            ),
        ],
    );
    add(
        &mut index,
        "com.example.light-rig",
        "Shared Light Rig",
        "Reusable studio lighting rig for photos and worlds. Includes softboxes, rim lights, and a neutral preset.",
        "Tools",
        "Example Studio",
        &["lighting", "photography", "world"],
        None,
        None,
        Some(("1.2.0", "")),
        vec![
            (
                "1.4.1",
                version(
                    "1.4.1",
                    vec![artifact("LightRig.dll", &hash_c)],
                    Some("https://example.com/light-rig/1.4.1"),
                    Some("Added a neutral daylight preset and fixed the rim light falloff."),
                    &[("net.pardeike.harmony", ">=2.0")],
                    &[],
                ),
            ),
            (
                "1.2.0",
                version(
                    "1.2.0",
                    vec![artifact("LightRig.dll", &hash_d)],
                    Some("https://example.com/light-rig/1.2.0"),
                    None,
                    &[("net.pardeike.harmony", ">=2.0")],
                    &[],
                ),
            ),
        ],
    );
    add(
        &mut index,
        "com.example.avatar-toolkit",
        "Avatar Toolkit",
        "Batch rename avatar bones, validate materials, and export a shareable avatar manifest.",
        "Avatars",
        "Example Studio",
        &["avatar", "utility"],
        None,
        Some(&["windows", "linux"]),
        None,
        vec![(
            "0.9.0",
            version(
                "0.9.0",
                vec![artifact("AvatarToolkit.dll", &hash_a)],
                Some("https://example.com/avatar-toolkit/0.9.0"),
                Some("First public beta."),
                &[("net.pardeike.harmony", ">=2.0")],
                &[("com.example.old-avatar", "<1.0")],
            ),
        )],
    );

    let unrecognized = Mod::new_unrecognized("LegacyShader.dll", "rml_mods", &hash_b);
    index.insert(unrecognized.id.clone(), unrecognized);
    index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_mods_cover_updates_and_unrecognized() {
        let mods = demo_mods();
        assert!(mods.values().any(|rmod| rmod.has_update()));
        assert!(mods.values().any(|rmod| rmod.is_unrecognized()));
        assert!(mods.contains_key(RML_MOD_ID));
    }

    #[test]
    fn temporary_staging_and_backup_paths_are_ignored_by_watcher() {
        let base = Path::new("/tmp/resonite");
        let staging = base.join("rml_mods/.resonitex-tmp-123-0");
        let new = base.join("rml_mods/Foo.dll.new");
        let old = base.join("rml_mods/Foo.dll.old");
        let real = base.join("rml_mods/Foo.dll");
        assert!(is_ignored_mod_watch_path(&staging));
        assert!(is_ignored_mod_watch_path(&new));
        assert!(is_ignored_mod_watch_path(&old));
        assert!(!is_ignored_mod_watch_path(&real));
        assert!(is_mod_watch_path(&real, base));
    }

    fn prereq_mod(installed: Option<&str>, latest: &str) -> Mod {
        let latest_version = Version::parse(latest).unwrap();
        let mut versions = std::collections::BTreeMap::new();
        versions.insert(
            latest_version.clone(),
            ModVersion {
                semver: latest_version,
                ..Default::default()
            },
        );
        Mod {
            id: RML_MOD_ID.into(),
            name: "RML".into(),
            versions,
            installed_version: installed.map(|value| Version::parse(value).unwrap()),
            ..Default::default()
        }
    }

    #[test]
    fn prerequisites_use_the_latest_version_including_prereleases() {
        let outdated = prereq_mod(Some("2.4.3"), "3.0.0-rc.9");
        assert_eq!(
            prereq_state(&outdated),
            Some(PrereqState::Outdated {
                installed: Version::parse("2.4.3").unwrap(),
                latest: Version::parse("3.0.0-rc.9").unwrap(),
            })
        );
        let current = prereq_mod(Some("3.0.0-rc.9"), "3.0.0-rc.9");
        assert_eq!(prereq_state(&current), None);
        assert_eq!(
            prereq_state(&prereq_mod(None, "5.0.5")),
            Some(PrereqState::Missing)
        );
        assert!(matches!(
            prereq_state(&prereq_mod(Some("0.0.0-unknown"), "5.0.5")),
            Some(PrereqState::Unknown { .. })
        ));
    }

    #[test]
    fn cache_base_prefers_absolute_xdg_then_home_then_fallback() {
        let root = std::env::temp_dir().join("resonitex-mods-cache-base");
        let xdg = root.join("xdg");
        let home = root.join("home");
        let fallback = root.join("fallback");

        assert_eq!(
            select_cache_base(
                Some(xdg.clone()),
                Some(home.clone()),
                Some(fallback.clone())
            ),
            xdg
        );
        assert_eq!(
            select_cache_base(None, Some(home.clone()), Some(fallback.clone())),
            home.join(".cache")
        );
        assert_eq!(
            select_cache_base(None, None, Some(fallback.clone())),
            fallback
        );
        assert_eq!(select_cache_base(None, None, None), PathBuf::from("."));
        assert_eq!(
            select_cache_base(
                Some(PathBuf::from("")),
                Some(PathBuf::from("relative")),
                Some(PathBuf::from("fallback"))
            ),
            PathBuf::from(".")
        );
        assert_eq!(
            select_cache_base(Some(PathBuf::from("xdg")), Some(home.clone()), None),
            home.join(".cache")
        );
        assert_eq!(
            select_cache_base(None, Some(PathBuf::from("home")), Some(fallback.clone())),
            fallback
        );
    }

    fn test_runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn test_dir(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-handle-test-{}-{name}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn demo_handle_initializes_manager_lazily() {
        let runtime = test_runtime();
        let (tx, rx) = async_channel::unbounded();
        let handle = ModsHandle::new(runtime.handle().clone(), tx, true);
        assert!(!handle.manager_initialized());

        handle.load_all(None, Some("file:///invalid".into()), false, 1);
        runtime.block_on(async {
            let event = rx.recv().await.expect("load event");
            match event {
                UiEvent::Mods(ModsEvent::Loaded {
                    seq: 1,
                    result: Err(_),
                }) => {}
                _ => panic!("unexpected event"),
            }
        });
        assert!(handle.manager_initialized());
    }

    #[test]
    fn invalidate_pending_drops_stale_worker_events() {
        let runtime = test_runtime();
        let (tx, rx) = async_channel::unbounded();
        let handle = ModsHandle::new(runtime.handle().clone(), tx, true);
        handle.load_all(None, Some("file:///invalid".into()), false, 1);
        handle.sync(None, Some("file:///invalid".into()), 4);
        handle.discover(None, Some("file:///invalid".into()), 2);
        assert_eq!(handle.latest_load.load(Ordering::SeqCst), 1);
        assert_eq!(handle.latest_sync.load(Ordering::SeqCst), 4);
        assert_eq!(handle.latest_discover.load(Ordering::SeqCst), 2);

        handle.invalidate_pending();
        assert_eq!(handle.latest_load.load(Ordering::SeqCst), 0);
        assert_eq!(handle.latest_sync.load(Ordering::SeqCst), 0);
        assert_eq!(handle.latest_discover.load(Ordering::SeqCst), 0);
        runtime.block_on(async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(rx.try_recv().is_err(), "stale workers must not emit events");
        });
        assert!(!handle.manager_initialized());
    }

    fn handle_mod(id: &str) -> Mod {
        Mod {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn cancel_tokens_are_per_operation_and_not_reset_by_new_ops() {
        let runtime = test_runtime();
        let (tx, _rx) = async_channel::unbounded();
        let handle = ModsHandle::new(runtime.handle().clone(), tx, true);
        let version = Version::parse("1.0.0").unwrap();

        handle.install(
            None,
            Some("file:///invalid".into()),
            handle_mod("a"),
            version.clone(),
        );
        handle.install(
            None,
            Some("file:///invalid".into()),
            handle_mod("b"),
            version.clone(),
        );
        assert_eq!(handle.cancel_state("a"), Some(false));
        assert_eq!(handle.cancel_state("b"), Some(false));

        assert!(handle.cancel_mod("a"));
        assert_eq!(handle.cancel_state("a"), Some(true));
        assert_eq!(handle.cancel_state("b"), Some(false));

        handle.install(
            None,
            Some("file:///invalid".into()),
            handle_mod("c"),
            version,
        );
        assert_eq!(
            handle.cancel_state("a"),
            Some(true),
            "starting another operation must not reset an existing cancel token"
        );
        assert_eq!(handle.cancel_state("b"), Some(false));
        assert_eq!(handle.cancel_state("c"), Some(false));

        assert!(handle.cancel_mod("b"));
        assert_eq!(handle.cancel_state("b"), Some(true));
        assert_eq!(handle.cancel_state("c"), Some(false));
        assert!(!handle.cancel_mod("missing"));
        assert_eq!(
            resonite_mod::Error::Cancelled.to_string(),
            resonite_mod::CANCELLED_MESSAGE
        );
    }

    #[test]
    fn sync_and_load_use_independent_latest_tokens() {
        let runtime = test_runtime();
        let (tx, rx) = async_channel::unbounded();
        let handle = ModsHandle::new(runtime.handle().clone(), tx, true);
        handle.sync(None, Some("file:///invalid".into()), 1);
        handle.load_all(None, Some("file:///invalid".into()), false, 2);
        assert_eq!(handle.latest_sync.load(Ordering::SeqCst), 1);
        assert_eq!(handle.latest_load.load(Ordering::SeqCst), 2);

        runtime.block_on(async {
            let mut saw_sync = false;
            let mut saw_load = false;
            for _ in 0..2 {
                let event = tokio::time::timeout(Duration::from_secs(5), rx.recv())
                    .await
                    .expect("event timeout")
                    .expect("event");
                match event {
                    UiEvent::Mods(ModsEvent::Synced {
                        seq: 1,
                        result: Err(_),
                    }) => {
                        saw_sync = true;
                    }
                    UiEvent::Mods(ModsEvent::Loaded {
                        seq: 2,
                        result: Err(_),
                    }) => {
                        saw_load = true;
                    }
                    _ => panic!("unexpected event"),
                }
            }
            assert!(saw_sync, "load_all must not swallow an in-flight sync");
            assert!(saw_load);
        });
    }

    #[test]
    fn stop_watching_suppresses_pending_folder_changed_event() {
        let runtime = test_runtime();
        let (tx, rx) = async_channel::unbounded();
        let handle = ModsHandle::new(runtime.handle().clone(), tx, true);
        let base = test_dir("watch");
        let mods_dir = base.join("rml_mods");
        std::fs::create_dir_all(&mods_dir).unwrap();

        handle.watch_folder(Some(base.clone()), false);
        std::fs::write(mods_dir.join("First.dll"), b"first").unwrap();
        runtime.block_on(async {
            tokio::time::sleep(Duration::from_millis(100)).await;
        });
        handle.stop_watching();
        assert!(
            handle
                .watch
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_none()
        );
        runtime.block_on(async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            assert!(
                rx.try_recv().is_err(),
                "stopped watcher must not emit FolderChanged"
            );
        });

        std::fs::write(mods_dir.join("Second.dll"), b"second").unwrap();
        runtime.block_on(async {
            tokio::time::sleep(Duration::from_millis(550)).await;
            assert!(
                rx.try_recv().is_err(),
                "cleared watcher must ignore later folder changes"
            );
        });
        let _ = std::fs::remove_dir_all(base);
    }
}
