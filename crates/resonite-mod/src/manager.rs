use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tracing::{debug, info, warn};

use crate::discover::{Discovery, discover_mods};
use crate::error::{Error, Result};
use crate::manifest::{self, ManifestClient, ManifestConfig};
use crate::models::{Mod, ModArtifact, ModIndex, ModVersion, unknown_version};
use crate::store::ModStore;

/// Emit progress at most once per this many downloaded bytes.
const PROGRESS_BYTES_STEP: u64 = 64 * 1024;
/// Emit progress at most once per this much wall-clock time.
const PROGRESS_TIME_STEP: Duration = Duration::from_millis(50);
/// Accumulate downloaded bytes into batches of this size before hashing on a
/// blocking worker.
const HASH_BATCH_BYTES: usize = 256 * 1024;
const ARTIFACT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const ARTIFACT_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const CANCEL_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedMods {
    pub mods: ModIndex,
}

#[derive(Debug, Clone)]
pub struct DiscoveryOutcome {
    pub count: usize,
    pub loaded: LoadedMods,
}

impl DiscoveryOutcome {
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub artifact_index: usize,
    pub artifact_count: usize,
    pub filename: String,
    pub downloaded: u64,
    pub total: Option<u64>,
}

struct ManagerLocks {
    mutation: tokio::sync::Mutex<()>,
    downloads: tokio::sync::Semaphore,
    staging_seq: AtomicU64,
}

impl ManagerLocks {
    fn new() -> Self {
        Self {
            mutation: tokio::sync::Mutex::new(()),
            downloads: tokio::sync::Semaphore::new(3),
            staging_seq: AtomicU64::new(0),
        }
    }
}

struct ArtifactPlan {
    index: usize,
    filename: String,
    final_dest: PathBuf,
    old_dest: PathBuf,
}

struct PreparedArtifact {
    final_dest: PathBuf,
    old_dest: PathBuf,
    staged_path: Option<PathBuf>,
    staging_dir: Option<PathBuf>,
    skipped: bool,
    expected_sha256: String,
}

#[derive(Default)]
struct PreparedInstall {
    artifacts: Vec<PreparedArtifact>,
}

impl PreparedInstall {
    async fn cleanup(&self) {
        for item in self.artifacts.iter().rev() {
            if let Some(path) = item.staged_path.as_ref() {
                let _ = tokio::fs::remove_file(path).await;
            }
            if let Some(dir) = item.staging_dir.as_ref()
                && let Err(error) = tokio::fs::remove_dir(dir).await
                && error.kind() != std::io::ErrorKind::NotFound
            {
                debug!(path = %dir.display(), %error, "unable to remove staging directory");
            }
        }
    }
}

struct AppliedArtifact {
    final_dest: PathBuf,
    old_dest: Option<PathBuf>,
}

/// Mod manager with a machine-level store, transactional installer, and
/// discovery. Clones share the store and synchronization primitives while
/// keeping their own base path and manifest configuration snapshot.
#[derive(Clone)]
pub struct ModManager {
    base_dest: PathBuf,
    http: reqwest::Client,
    store: Arc<ModStore>,
    manifest: ManifestConfig,
    locks: Arc<ManagerLocks>,
}

impl ModManager {
    pub fn new(
        base_dest: impl Into<PathBuf>,
        store: ModStore,
        http: reqwest::Client,
        manifest: ManifestConfig,
    ) -> Self {
        Self {
            base_dest: base_dest.into(),
            http,
            store: Arc::new(store),
            manifest,
            locks: Arc::new(ManagerLocks::new()),
        }
    }

    pub fn store(&self) -> &ModStore {
        self.store.as_ref()
    }

    pub fn base_dest(&self) -> &Path {
        &self.base_dest
    }

    pub fn set_base_dest(&mut self, base_dest: impl Into<PathBuf>) {
        self.base_dest = base_dest.into();
    }

    pub fn manifest_config(&self) -> &ManifestConfig {
        &self.manifest
    }

    pub fn set_manifest_config(&mut self, config: ManifestConfig) {
        self.manifest = config;
    }

    fn ensure_base(&self) -> Result<&Path> {
        if self.base_dest.as_os_str().is_empty() {
            return Err(Error::NoResonitePath);
        }
        Ok(&self.base_dest)
    }

    async fn require_base(&self) -> Result<&Path> {
        let base = self.ensure_base()?;
        match tokio::fs::metadata(base).await {
            Ok(meta) if meta.is_dir() => Ok(base),
            Ok(_) => Err(Error::Path(format!(
                "Resonite path is not a directory: {}",
                base.display()
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(Error::MissingBase(base.to_path_buf()))
            }
            Err(error) => Err(Error::Io(error)),
        }
    }

    /// Fetch the manifest (from cache unless bypassed), merge installed state,
    /// repair matching unrecognized records, and return the complete index.
    pub async fn load_all(&self, bypass_cache: bool) -> Result<LoadedMods> {
        let client = ManifestClient::new(self.manifest.clone(), self.http.clone());
        let json = if bypass_cache {
            client.download().await?
        } else {
            client.retrieve().await?
        };
        let store = Arc::clone(&self.store);
        let locks = Arc::clone(&self.locks);
        let _mutation = locks.mutation.lock().await;
        // Parsing, manifest model construction, store reads, and the merge all
        // touch JSON/SQLite and are moved off the async worker in one hop.
        run_blocking(move || {
            let data = client.parse(&json)?;
            drop(json);
            let mut mods = manifest::load_manifest(data);
            let stored = store.load_all()?;
            let _removed = merge_stored_into(&store, &mut mods, stored)?;
            Ok(LoadedMods { mods })
        })
        .await
    }

    pub async fn load_installed(&self) -> Result<ModIndex> {
        let store = Arc::clone(&self.store);
        run_blocking(move || {
            Ok(store
                .load_installed()?
                .into_iter()
                .collect::<BTreeMap<_, _>>())
        })
        .await
    }

    #[cfg(test)]
    fn merge_stored(&self, mods: &mut ModIndex, stored: HashMap<String, Mod>) -> Result<Vec<Mod>> {
        merge_stored_into(&self.store, mods, stored)
    }

    pub async fn install<F>(
        &self,
        rmod: &Mod,
        version: &Version,
        progress: F,
        cancel: Option<&AtomicBool>,
    ) -> Result<()>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        self.require_base().await?;
        let version_data = rmod
            .versions
            .get(version)
            .ok_or_else(|| Error::UnknownVersion {
                id: rmod.id.clone(),
                version: version.clone(),
            })?
            .clone();
        if version_data.is_unrecognized() {
            return Err(Error::Artifact(
                "cannot install an unrecognized mod version".to_owned(),
            ));
        }
        let prepared = self
            .prepare_version_files(&version_data, &progress, cancel)
            .await?;
        let mut installed = rmod.clone();
        installed.installed_version = Some(version.clone());
        installed.active = true;
        if let Some(version_data) = installed.versions.get(version).cloned() {
            installed.versions.insert(version.clone(), version_data);
        }
        self.commit_install(&installed, prepared, cancel, None)
            .await?;
        info!(id = %installed.id, %version, "installed mod version");
        Ok(())
    }

    pub async fn update<F>(
        &self,
        rmod: &Mod,
        version: &Version,
        progress: F,
        cancel: Option<&AtomicBool>,
    ) -> Result<()>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        let base = self.require_base().await?.to_path_buf();
        let old = rmod
            .installed_version
            .as_ref()
            .ok_or_else(|| Error::NotInstalled(rmod.id.clone()))?
            .clone();
        let old_version = rmod
            .versions
            .get(&old)
            .ok_or_else(|| Error::UnknownVersion {
                id: rmod.id.clone(),
                version: old.clone(),
            })?;
        let new_version = rmod
            .versions
            .get(version)
            .ok_or_else(|| Error::UnknownVersion {
                id: rmod.id.clone(),
                version: version.clone(),
            })?
            .clone();
        if new_version.is_unrecognized() {
            return Err(Error::Artifact(
                "cannot update to an unrecognized mod version".to_owned(),
            ));
        }
        let old_artifacts = old_version.artifacts.clone();
        let new_artifacts = new_version.artifacts.clone();
        let prepared = self
            .prepare_version_files(&new_version, &progress, cancel)
            .await?;
        let mut installed = rmod.clone();
        installed.installed_version = Some(version.clone());
        installed.active = true;
        if let Some(version_data) = installed.versions.get(version).cloned() {
            installed.versions.insert(version.clone(), version_data);
        }
        self.commit_install(
            &installed,
            prepared,
            cancel,
            Some((&base, old_artifacts.as_slice(), new_artifacts.as_slice())),
        )
        .await?;
        info!(id = %rmod.id, from = %old, to = %version, "updated mod version");
        Ok(())
    }

    pub async fn uninstall(&self, rmod: &Mod) -> Result<()> {
        let base = self.require_base().await?.to_path_buf();
        let version = rmod
            .installed_version
            .as_ref()
            .ok_or_else(|| Error::NotInstalled(rmod.id.clone()))?
            .clone();
        let version_data = rmod
            .versions
            .get(&version)
            .ok_or_else(|| Error::UnknownVersion {
                id: rmod.id.clone(),
                version: version.clone(),
            })?
            .clone();
        let locks = Arc::clone(&self.locks);
        let _mutation = locks.mutation.lock().await;
        let mut failures = Vec::new();
        for artifact in &version_data.artifacts {
            let path = match artifact.dest_within(&base) {
                Ok(path) => path,
                Err(error) => {
                    failures.push(error.to_string());
                    continue;
                }
            };
            if let Err(error) = tokio::fs::remove_file(&path).await
                && error.kind() != std::io::ErrorKind::NotFound
            {
                failures.push(format!("{}: {error}", path.display()));
            }
        }
        if !failures.is_empty() {
            return Err(Error::Artifact(failures.join("; ")));
        }
        let store = Arc::clone(&self.store);
        let id = rmod.id.clone();
        run_blocking(move || store.remove(&id)).await?;
        info!(id = %rmod.id, version = %version, "uninstalled mod");
        Ok(())
    }

    pub async fn discover(&self) -> Result<DiscoveryOutcome> {
        let outcome = self.sync_discovered().await?;
        info!(count = outcome.count, "discovered installed mods");
        Ok(outcome)
    }

    /// Scan the Resonite folders, save any installed/unrecognized mods, and
    /// remove records whose files disappeared. Used by the folder watcher so
    /// external add/delete/rename operations are reflected without a manual
    /// refresh.
    pub async fn sync(&self) -> Result<LoadedMods> {
        let outcome = self.sync_discovered().await?;
        Ok(outcome.loaded)
    }

    async fn sync_discovered(&self) -> Result<DiscoveryOutcome> {
        let base = self.require_base().await?.to_path_buf();
        let client = ManifestClient::new(self.manifest.clone(), self.http.clone());
        let json = client.retrieve().await?;
        let store = Arc::clone(&self.store);
        let locks = Arc::clone(&self.locks);
        let _mutation = locks.mutation.lock().await;
        // Parsing, store reads, merging, filesystem scanning/hashing, and the
        // reconciliation writes are one contained blocking section.
        run_blocking(move || {
            let data = client.parse(&json)?;
            drop(json);
            let mut mods = manifest::load_manifest(data);
            let stored = store.load_all()?;
            let _removed = merge_stored_into(&store, &mut mods, stored)?;
            let discovery = discover_mods(&base, &mods)?;
            let count = discovery.installed.len() + discovery.unrecognized.len();
            let _stale_removed = reconcile_discovered_into(&store, &mut mods, discovery)?;
            Ok(DiscoveryOutcome {
                count,
                loaded: LoadedMods { mods },
            })
        })
        .await
    }

    #[cfg(test)]
    fn reconcile_discovered(&self, mods: &mut ModIndex, discovery: Discovery) -> Result<Vec<Mod>> {
        reconcile_discovered_into(&self.store, mods, discovery)
    }

    pub async fn hash_file(path: impl AsRef<Path> + Send + 'static) -> Result<String> {
        crate::discover::hash_file(path).await
    }

    async fn prepare_version_files<F>(
        &self,
        version: &ModVersion,
        progress: &F,
        cancel: Option<&AtomicBool>,
    ) -> Result<PreparedInstall>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        let base = self.require_base().await?.to_path_buf();
        let mut prepared = PreparedInstall::default();
        let result = self
            .prepare_artifacts(&base, version, progress, cancel, &mut prepared)
            .await;
        if let Err(error) = result {
            prepared.cleanup().await;
            return Err(error);
        }
        Ok(prepared)
    }

    async fn prepare_artifacts<F>(
        &self,
        base: &Path,
        version: &ModVersion,
        progress: &F,
        cancel: Option<&AtomicBool>,
        prepared: &mut PreparedInstall,
    ) -> Result<()>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        let count = version.artifacts.len();
        let mut plans = Vec::with_capacity(count);
        for (index, artifact) in version.artifacts.iter().enumerate() {
            let filename = artifact.usable_filename()?;
            let final_dest = artifact.dest_within(base)?;
            let old_dest = ModArtifact::old_dest(&final_dest)?;
            plans.push(ArtifactPlan {
                index,
                filename,
                final_dest,
                old_dest,
            });
        }

        for plan in plans {
            if is_cancelled(cancel) {
                return Err(Error::Cancelled);
            }
            let ArtifactPlan {
                index,
                filename,
                final_dest,
                old_dest,
            } = plan;
            let artifact = &version.artifacts[index];
            let expected_sha256 = artifact.sha256.clone();
            if existing_file_matches(&final_dest, &expected_sha256).await? {
                prepared.artifacts.push(PreparedArtifact {
                    final_dest,
                    old_dest,
                    staged_path: None,
                    staging_dir: None,
                    skipped: true,
                    expected_sha256,
                });
                continue;
            }

            let _permit = self.acquire_download_permit(cancel).await?;
            if is_cancelled(cancel) {
                return Err(Error::Cancelled);
            }
            let parent = final_dest.parent().ok_or_else(|| {
                Error::Path(format!(
                    "artifact destination has no parent directory: {}",
                    final_dest.display()
                ))
            })?;
            tokio::fs::create_dir_all(parent).await?;
            let staging_dir = self.create_staging_dir(parent).await?;
            let staged_path = staging_dir.join(&filename);
            prepared.artifacts.push(PreparedArtifact {
                final_dest,
                old_dest,
                staged_path: Some(staged_path.clone()),
                staging_dir: Some(staging_dir),
                skipped: false,
                expected_sha256,
            });
            self.download_artifact(
                artifact,
                index,
                count,
                &filename,
                &staged_path,
                progress,
                cancel,
            )
            .await?;
        }
        Ok(())
    }

    async fn acquire_download_permit(
        &self,
        cancel: Option<&AtomicBool>,
    ) -> Result<tokio::sync::SemaphorePermit<'_>> {
        tokio::select! {
            biased;
            _ = wait_for_cancel(cancel) => Err(Error::Cancelled),
            permit = self.locks.downloads.acquire() => permit
                .map_err(|_| Error::Task("download semaphore closed".to_owned())),
        }
    }

    async fn create_staging_dir(&self, parent: &Path) -> Result<PathBuf> {
        loop {
            let seq = self.locks.staging_seq.fetch_add(1, Ordering::Relaxed);
            let dir = parent.join(format!(".resonitex-tmp-{}-{}", std::process::id(), seq));
            match tokio::fs::create_dir(&dir).await {
                Ok(()) => return Ok(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(Error::Io(error)),
            }
        }
    }

    async fn commit_install(
        &self,
        installed: &Mod,
        prepared: PreparedInstall,
        cancel: Option<&AtomicBool>,
        delete_diff_artifacts: Option<(&Path, &[ModArtifact], &[ModArtifact])>,
    ) -> Result<()> {
        let locks = Arc::clone(&self.locks);
        let _mutation = locks.mutation.lock().await;
        if is_cancelled(cancel) {
            prepared.cleanup().await;
            return Err(Error::Cancelled);
        }

        for item in prepared.artifacts.iter().filter(|item| item.skipped) {
            let matches = match existing_file_matches(&item.final_dest, &item.expected_sha256).await
            {
                Ok(matches) => matches,
                Err(error) => {
                    debug!(
                        path = %item.final_dest.display(),
                        %error,
                        "unable to verify skipped artifact"
                    );
                    false
                }
            };
            if !matches {
                prepared.cleanup().await;
                return Err(Error::Artifact(format!(
                    "artifact destination changed during install: {}",
                    item.final_dest.display()
                )));
            }
        }

        let mut applied: Vec<AppliedArtifact> = Vec::new();
        for item in &prepared.artifacts {
            let Some(staged_path) = item.staged_path.as_ref() else {
                continue;
            };
            if is_cancelled(cancel) {
                rollback_applied(&applied).await;
                prepared.cleanup().await;
                return Err(Error::Cancelled);
            }
            let mut backup = None;
            if tokio::fs::try_exists(&item.final_dest)
                .await
                .unwrap_or(false)
            {
                if let Err(error) = tokio::fs::rename(&item.final_dest, &item.old_dest).await {
                    rollback_applied(&applied).await;
                    prepared.cleanup().await;
                    return Err(Error::Io(error));
                }
                backup = Some(item.old_dest.clone());
            }
            if let Err(error) = tokio::fs::rename(staged_path, &item.final_dest).await {
                if let Some(old_dest) = backup.as_ref() {
                    let _ = tokio::fs::rename(old_dest, &item.final_dest).await;
                }
                rollback_applied(&applied).await;
                prepared.cleanup().await;
                return Err(Error::Io(error));
            }
            applied.push(AppliedArtifact {
                final_dest: item.final_dest.clone(),
                old_dest: backup,
            });
        }
        prepared.cleanup().await;
        if is_cancelled(cancel) {
            rollback_applied(&applied).await;
            return Err(Error::Cancelled);
        }

        let store = Arc::clone(&self.store);
        let installed = installed.clone();
        if let Err(error) = run_blocking(move || store.save(&installed)).await {
            rollback_applied(&applied).await;
            return Err(error);
        }
        delete_old_files(&applied).await;
        if let Some((base, old_artifacts, new_artifacts)) = delete_diff_artifacts {
            delete_diff(base, old_artifacts, new_artifacts).await?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn download_artifact<F>(
        &self,
        artifact: &ModArtifact,
        artifact_index: usize,
        artifact_count: usize,
        filename: &str,
        dest: &Path,
        progress: &F,
        cancel: Option<&AtomicBool>,
    ) -> Result<()>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        debug!(url = %artifact.url, path = %dest.display(), "downloading mod artifact");
        let response = with_idle_timeout(
            async {
                self.http
                    .get(&artifact.url)
                    .send()
                    .await
                    .map_err(Error::from)
            },
            ARTIFACT_RESPONSE_TIMEOUT,
            cancel,
            "artifact response",
        )
        .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Http(status));
        }
        let total = response.content_length();
        let mut file = tokio::fs::File::create(dest).await?;
        let mut stream = response.bytes_stream();

        // Stream SHA-256 updates off the async worker. Batches are bounded so
        // memory stays flat and the network loop still applies backpressure.
        let (hash_tx, mut hash_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(2);
        let hasher = tokio::task::spawn_blocking(move || {
            let mut hasher = Sha256::new();
            while let Some(batch) = hash_rx.blocking_recv() {
                hasher.update(&batch);
            }
            hex::encode(hasher.finalize())
        });

        let mut batch = Vec::with_capacity(HASH_BATCH_BYTES);
        let mut downloaded = 0u64;
        let mut last_reported = 0u64;
        let mut last_report = Instant::now();
        let mut reported_any = false;

        let transfer = async {
            loop {
                let next = with_idle_timeout(
                    async {
                        Ok::<_, Error>(stream.next().await.map(|chunk| chunk.map_err(Error::from)))
                    },
                    ARTIFACT_IDLE_TIMEOUT,
                    cancel,
                    "artifact download",
                )
                .await?;
                let Some(chunk) = next else {
                    break;
                };
                let chunk = chunk?;
                if is_cancelled(cancel) {
                    return Err(Error::Cancelled);
                }
                file.write_all(&chunk).await?;
                batch.extend_from_slice(&chunk);
                if batch.len() >= HASH_BATCH_BYTES {
                    let outgoing = std::mem::take(&mut batch);
                    if hash_tx.send(outgoing).await.is_err() {
                        return Err(Error::Task("hash worker stopped".to_owned()));
                    }
                }
                downloaded += chunk.len() as u64;
                let now = Instant::now();
                if !reported_any
                    || downloaded - last_reported >= PROGRESS_BYTES_STEP
                    || now.duration_since(last_report) >= PROGRESS_TIME_STEP
                {
                    reported_any = true;
                    last_reported = downloaded;
                    last_report = now;
                    progress(InstallProgress {
                        artifact_index,
                        artifact_count,
                        filename: filename.to_owned(),
                        downloaded,
                        total,
                    });
                }
            }
            file.flush().await?;
            Ok(())
        }
        .await;

        if let Err(error) = transfer {
            drop(hash_tx);
            let _ = hasher.await;
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err(error);
        }

        if !batch.is_empty() && hash_tx.send(batch).await.is_err() {
            drop(hash_tx);
            let _ = hasher.await;
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err(Error::Task("hash worker stopped".to_owned()));
        }
        drop(hash_tx);
        drop(file);

        let actual = hasher
            .await
            .map_err(|error| Error::Task(error.to_string()))?;

        // Always finish with an exact report so consumers cannot get stuck on
        // a throttled value.
        if last_reported != downloaded {
            progress(InstallProgress {
                artifact_index,
                artifact_count,
                filename: filename.to_owned(),
                downloaded,
                total,
            });
        }

        if actual != artifact.sha256.to_lowercase() {
            let _ = tokio::fs::remove_file(dest).await;
            return Err(Error::Checksum {
                file: artifact.url.clone(),
                expected: artifact.sha256.clone(),
                actual,
            });
        }
        Ok(())
    }
}

async fn run_blocking<T, F>(f: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|error| Error::Task(error.to_string()))?
}

fn merge_stored_into(
    store: &ModStore,
    mods: &mut ModIndex,
    stored: HashMap<String, Mod>,
) -> Result<Vec<Mod>> {
    let mut unrecognized = Vec::new();
    for (id, stored_mod) in stored {
        if stored_mod.is_unrecognized() {
            unrecognized.push(stored_mod);
            continue;
        }
        if let Some(rmod) = mods.get_mut(&id) {
            if let Some(version) = stored_mod.installed_version.as_ref() {
                rmod.installed_version = Some(version.clone());
                if !rmod.versions.contains_key(version) {
                    let copied = stored_mod.versions.get(version).cloned().ok_or_else(|| {
                        Error::UnknownVersion {
                            id: stored_mod.id.clone(),
                            version: version.clone(),
                        }
                    })?;
                    rmod.versions.insert(version.clone(), copied);
                }
            }
        } else {
            mods.insert(id, stored_mod);
        }
    }

    if unrecognized.is_empty() {
        return Ok(Vec::new());
    }

    // Keep unrecognized records visible unless they are repaired into a
    // known manifest mod below.
    for rmod in &unrecognized {
        mods.insert(rmod.id.clone(), rmod.clone());
    }

    let unrecognized_names: Vec<HashSet<String>> = unrecognized
        .iter()
        .map(|umod| {
            umod.latest_version()
                .map(|version| {
                    version
                        .artifacts
                        .iter()
                        .filter_map(|artifact| artifact.usable_filename().ok())
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();

    let mut removed = Vec::new();
    let mut replaced: HashSet<String> = HashSet::new();
    let known_ids: Vec<String> = mods
        .values()
        .filter(|rmod| !rmod.is_unrecognized())
        .map(|rmod| rmod.id.clone())
        .collect();

    for known_id in known_ids {
        let Some(known) = mods.get(&known_id) else {
            continue;
        };
        let Some(latest) = known.latest_version() else {
            continue;
        };
        let expected: HashSet<String> = latest
            .artifacts
            .iter()
            .filter_map(|artifact| artifact.usable_filename().ok())
            .collect();
        if expected.is_empty() {
            continue;
        }
        let matches: Vec<Mod> = unrecognized
            .iter()
            .zip(unrecognized_names.iter())
            .filter(|(umod, _)| !replaced.contains(&umod.id))
            .filter(|(_, names)| {
                !names.is_empty() && names.iter().all(|name| expected.contains(name))
            })
            .map(|(umod, _)| umod.clone())
            .collect();
        if matches.is_empty() {
            continue;
        }

        let artifacts: Vec<ModArtifact> = matches
            .iter()
            .filter_map(|umod| umod.latest_version())
            .flat_map(|version| version.artifacts.iter().cloned())
            .collect();
        let unknown = ModVersion::new_unrecognized_with_artifacts(artifacts);
        let semver = unknown.semver.clone();

        if let Some(rmod) = mods.get_mut(&known_id) {
            rmod.versions.insert(semver.clone(), unknown);
            rmod.installed_version = Some(semver);
        }
        for umod in matches {
            replaced.insert(umod.id.clone());
            mods.remove(&umod.id);
            store.remove(&umod.id)?;
            removed.push(umod);
        }
        if let Some(rmod) = mods.get(&known_id) {
            store.save(rmod)?;
        }
    }

    Ok(removed)
}

fn reconcile_discovered_into(
    store: &ModStore,
    mods: &mut ModIndex,
    discovery: Discovery,
) -> Result<Vec<Mod>> {
    let Discovery {
        installed,
        unknown_artifacts,
        unrecognized,
    } = discovery;
    let discovered_ids: HashSet<String> = installed
        .keys()
        .chain(unrecognized.keys())
        .cloned()
        .collect();
    let unknown = unknown_version();
    let mut changed_ids = HashSet::new();

    for (id, artifacts) in unknown_artifacts {
        let Some(rmod) = mods.get_mut(&id) else {
            continue;
        };
        let mut changed = false;
        if !rmod.versions.contains_key(&unknown) {
            rmod.versions.insert(
                unknown.clone(),
                ModVersion::new_unrecognized_with_artifacts(Vec::new()),
            );
            changed = true;
        }
        let entry = rmod
            .versions
            .get_mut(&unknown)
            .expect("unknown version inserted");
        for artifact in artifacts {
            if !entry
                .artifacts
                .iter()
                .any(|existing| existing.url == artifact.url)
            {
                entry.artifacts.push(artifact);
                changed = true;
            }
        }
        if changed {
            changed_ids.insert(id);
        }
    }

    for (id, version) in installed {
        let Some(rmod) = mods.get_mut(&id) else {
            continue;
        };
        let mut changed = false;
        if version == unknown && !rmod.versions.contains_key(&unknown) {
            rmod.versions.insert(
                unknown.clone(),
                ModVersion::new_unrecognized_with_artifacts(Vec::new()),
            );
            changed = true;
        }
        if rmod.installed_version.as_ref() != Some(&version) {
            rmod.installed_version = Some(version);
            changed = true;
        }
        if changed {
            changed_ids.insert(id);
        }
    }

    let mut upserts = Vec::new();
    for (id, rmod) in unrecognized {
        let changed = mods.get(&id) != Some(&rmod);
        if changed {
            upserts.push(rmod.clone());
            changed_ids.remove(&id);
            mods.insert(id, rmod);
        }
    }
    for id in changed_ids {
        if let Some(rmod) = mods.get(&id) {
            upserts.push(rmod.clone());
        }
    }

    let mut removed = Vec::new();
    let mut deletes = Vec::new();
    let stale_unrecognized: Vec<String> = mods
        .values()
        .filter(|rmod| rmod.is_unrecognized() && !discovered_ids.contains(&rmod.id))
        .map(|rmod| rmod.id.clone())
        .collect();
    for id in stale_unrecognized {
        if let Some(rmod) = mods.remove(&id) {
            deletes.push(id);
            removed.push(rmod);
        }
    }

    // A recognized mod whose files were deleted or no longer match any
    // known artifact is no longer installed; keep the manifest entry but
    // drop the stale installed state and database row.
    let missing_installed: Vec<String> = mods
        .values()
        .filter(|rmod| {
            !rmod.is_unrecognized()
                && rmod.installed_version.is_some()
                && !discovered_ids.contains(&rmod.id)
        })
        .map(|rmod| rmod.id.clone())
        .collect();
    for id in missing_installed {
        if let Some(rmod) = mods.get_mut(&id) {
            rmod.installed_version = None;
            rmod.active = false;
        }
        deletes.push(id);
    }

    if !upserts.is_empty() || !deletes.is_empty() {
        store.apply_changes(&upserts, &deletes)?;
    }
    Ok(removed)
}

async fn wait_for_cancel(cancel: Option<&AtomicBool>) {
    let Some(cancel) = cancel else {
        std::future::pending::<()>().await;
        return;
    };
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        tokio::time::sleep(CANCEL_POLL_INTERVAL).await;
    }
}

async fn with_idle_timeout<T, F>(
    future: F,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
    label: &str,
) -> Result<T>
where
    F: Future<Output = Result<T>>,
{
    tokio::select! {
        biased;
        _ = wait_for_cancel(cancel) => Err(Error::Cancelled),
        result = tokio::time::timeout(timeout, future) => match result {
            Ok(result) => result,
            Err(_) => Err(Error::Timeout(format!(
                "{label} timed out after {:.1}s",
                timeout.as_secs_f64()
            ))),
        },
    }
}

async fn existing_file_matches(path: &Path, expected_sha256: &str) -> Result<bool> {
    let meta = match tokio::fs::symlink_metadata(path).await {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(Error::Io(error)),
    };
    if !meta.file_type().is_file() {
        return Ok(false);
    }
    let actual = match crate::discover::hash_file(path.to_path_buf()).await {
        Ok(hash) => hash,
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    Ok(actual.eq_ignore_ascii_case(expected_sha256))
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

async fn rollback_applied(applied: &[AppliedArtifact]) {
    for item in applied.iter().rev() {
        let _ = tokio::fs::remove_file(&item.final_dest).await;
        if let Some(old_dest) = item.old_dest.as_ref()
            && let Err(error) = tokio::fs::rename(old_dest, &item.final_dest).await
        {
            warn!(path = %old_dest.display(), %error, "unable to restore old mod artifact");
        }
    }
}

async fn delete_old_files(applied: &[AppliedArtifact]) {
    for item in applied {
        if let Some(old_dest) = item.old_dest.as_ref()
            && let Err(error) = tokio::fs::remove_file(old_dest).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            warn!(path = %old_dest.display(), %error, "unable to remove old mod artifact");
        }
    }
}

async fn delete_diff(
    base: &Path,
    old_artifacts: &[ModArtifact],
    new_artifacts: &[ModArtifact],
) -> Result<()> {
    let new_paths: HashSet<PathBuf> = new_artifacts
        .iter()
        .filter_map(|artifact| artifact.dest_within(base).ok())
        .collect();
    let old_paths: HashSet<PathBuf> = old_artifacts
        .iter()
        .filter_map(|artifact| artifact.dest_within(base).ok())
        .collect();
    let mut failures = Vec::new();
    for path in old_paths.difference(&new_paths) {
        if let Err(error) = tokio::fs::remove_file(path).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            failures.push(format!("{}: {error}", path.display()));
        } else {
            debug!(path = %path.display(), "removed old mod artifact");
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(Error::Artifact(failures.join("; ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ManifestConfig;
    use crate::models::ModAuthor;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::thread;

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_base(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, AtomicOrdering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "resonite-mod-manager-test-{}-{name}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sha256(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hex::encode(hasher.finalize())
    }

    fn serve_once(body: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
        });
        format!("http://{addr}/mod.dll")
    }

    fn one_artifact_mod(url: &str, data: &[u8]) -> Mod {
        let semver = Version::parse("1.0.0").unwrap();
        let artifact = ModArtifact {
            url: url.to_owned(),
            sha256: sha256(data),
            filename: Some("Example.dll".into()),
            install_location: None,
        };
        let version = ModVersion {
            semver: semver.clone(),
            artifacts: vec![artifact],
            ..Default::default()
        };
        let mut versions = BTreeMap::new();
        versions.insert(semver, version);
        Mod {
            id: "com.example.mod".into(),
            name: "Example".into(),
            versions,
            authors: vec![ModAuthor::unknown()],
            ..Default::default()
        }
    }

    fn artifact_for(url: &str, data: &[u8], filename: &str) -> ModArtifact {
        ModArtifact {
            url: url.to_owned(),
            sha256: sha256(data),
            filename: Some(filename.to_owned()),
            install_location: None,
        }
    }

    fn mod_with_artifacts(id: &str, artifacts: Vec<ModArtifact>) -> Mod {
        let semver = Version::parse("1.0.0").unwrap();
        let version = ModVersion {
            semver: semver.clone(),
            artifacts,
            ..Default::default()
        };
        let mut versions = BTreeMap::new();
        versions.insert(semver, version);
        Mod {
            id: id.into(),
            name: id.into(),
            versions,
            authors: vec![ModAuthor::unknown()],
            ..Default::default()
        }
    }

    fn collect_temp_paths(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(".resonitex-tmp-")
                || name.ends_with(".new")
                || name.ends_with(".old")
            {
                found.push(path.clone());
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                collect_temp_paths(&path, found);
            }
        }
    }

    fn assert_no_temp_artifacts(base: &Path) {
        let mut found = Vec::new();
        collect_temp_paths(base, &mut found);
        assert!(found.is_empty(), "leftover temporary artifacts: {found:?}");
    }

    fn serve_barrier(bodies: Vec<Vec<u8>>) -> Vec<String> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let count = bodies.len();
        let bodies = std::sync::Arc::new(bodies);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(count));
        thread::spawn(move || {
            let mut handles = Vec::with_capacity(count);
            for _ in 0..count {
                let (mut stream, _) = listener.accept().unwrap();
                let barrier = barrier.clone();
                let bodies = bodies.clone();
                handles.push(thread::spawn(move || {
                    let mut request = [0u8; 2048];
                    let read = stream.read(&mut request).unwrap_or(0);
                    let head = String::from_utf8_lossy(&request[..read]);
                    let path = head.split_whitespace().nth(1).unwrap_or("");
                    let index = path
                        .strip_prefix("/mod-")
                        .and_then(|rest| rest.split('.').next())
                        .and_then(|digits| digits.parse::<usize>().ok())
                        .unwrap_or(0)
                        .min(bodies.len().saturating_sub(1));
                    barrier.wait();
                    let body = &bodies[index];
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(header.as_bytes());
                    let _ = stream.write_all(body);
                }));
            }
            for handle in handles {
                let _ = handle.join();
            }
        });
        (0..count)
            .map(|index| format!("http://{addr}/mod-{index}.dll"))
            .collect()
    }

    #[test]
    fn reconcile_prunes_deleted_files_and_clears_missing_installed_state() {
        let base = temp_base("reconcile");
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let unrecognized = Mod::new_unrecognized("Gone.dll", "rml_mods", &"a".repeat(64));
        let mut known = one_artifact_mod("https://example.com/Example.dll", b"old");
        let version = Version::parse("1.0.0").unwrap();
        known.installed_version = Some(version);
        known.active = true;
        manager.store().save(&unrecognized).unwrap();
        manager.store().save(&known).unwrap();
        let mut mods = ModIndex::new();
        mods.insert(unrecognized.id.clone(), unrecognized.clone());
        mods.insert(known.id.clone(), known.clone());
        let discovered = Discovery::default();
        let removed = manager.reconcile_discovered(&mut mods, discovered).unwrap();
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, unrecognized.id);
        assert!(!mods.contains_key(&unrecognized.id));
        assert!(manager.store().get(&unrecognized.id).unwrap().is_none());
        let kept = mods.get(&known.id).unwrap();
        assert!(kept.installed_version.is_none());
        assert!(!kept.active);
        assert!(manager.store().get(&known.id).unwrap().is_none());
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn installs_verifies_and_stores_version() {
        let base = temp_base("install");
        let body = b"mod bytes".to_vec();
        let url = serve_once(body.clone());
        let rmod = one_artifact_mod(&url, &body);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        manager
            .install(&rmod, &version, |_| {}, None)
            .await
            .unwrap();
        let final_path = base.join("rml_mods/Example.dll");
        assert_eq!(std::fs::read(&final_path).unwrap(), body);
        assert!(!base.join("rml_mods/Example.dll.new").exists());
        assert!(!base.join("rml_mods/Example.dll.old").exists());
        assert_no_temp_artifacts(&base);
        let stored = manager.store().get("com.example.mod").unwrap().unwrap();
        assert_eq!(stored.installed_version.unwrap(), version);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn checksum_failure_keeps_existing_file() {
        let base = temp_base("checksum");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let final_path = base.join("rml_mods/Example.dll");
        std::fs::write(&final_path, b"old content").unwrap();
        let body = b"new content".to_vec();
        let url = serve_once(body);
        let mut rmod = one_artifact_mod(&url, b"expected content");
        // Force a wrong expected hash for the served body.
        let version = Version::parse("1.0.0").unwrap();
        rmod.versions.get_mut(&version).unwrap().artifacts[0].sha256 = sha256(b"expected content");
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let error = manager.install(&rmod, &version, |_| {}, None).await;
        assert!(error.is_err());
        assert_eq!(std::fs::read(&final_path).unwrap(), b"old content");
        assert!(!base.join("rml_mods/Example.dll.new").exists());
        assert!(!base.join("rml_mods/Example.dll.old").exists());
        assert_no_temp_artifacts(&base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn already_cancelled_download_leaves_no_files() {
        let base = temp_base("cancel");
        let body = b"cancel me".to_vec();
        let url = serve_once(body.clone());
        let rmod = one_artifact_mod(&url, &body);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let cancel = AtomicBool::new(true);
        let version = Version::parse("1.0.0").unwrap();
        let error = manager
            .install(&rmod, &version, |_| {}, Some(&cancel))
            .await;
        assert!(matches!(error, Err(Error::Cancelled)));
        assert!(!base.join("rml_mods/Example.dll").exists());
        assert!(!base.join("rml_mods/Example.dll.new").exists());
        assert_no_temp_artifacts(&base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn update_deletes_artifacts_only_in_old_version() {
        let base = temp_base("diff");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let old = ModArtifact {
            url: "https://example.com/old.dll".into(),
            sha256: "a".into(),
            filename: Some("Old.dll".into()),
            install_location: None,
        };
        let shared = ModArtifact {
            url: "https://example.com/shared.dll".into(),
            sha256: "b".into(),
            filename: Some("Shared.dll".into()),
            install_location: None,
        };
        let new = ModArtifact {
            url: "https://example.com/new.dll".into(),
            sha256: "c".into(),
            filename: Some("New.dll".into()),
            install_location: None,
        };
        std::fs::write(base.join("rml_mods/Old.dll"), b"old").unwrap();
        std::fs::write(base.join("rml_mods/Shared.dll"), b"shared").unwrap();
        delete_diff(
            &base,
            &[old.clone(), shared.clone()],
            &[shared.clone(), new],
        )
        .await
        .unwrap();
        assert!(!base.join("rml_mods/Old.dll").exists());
        assert!(base.join("rml_mods/Shared.dll").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn download_progress_ends_with_exact_totals() {
        let base = temp_base("progress");
        let body = vec![7u8; 300 * 1024];
        let url = serve_once(body.clone());
        let rmod = one_artifact_mod(&url, &body);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        let reported = std::sync::Mutex::new(Vec::new());
        manager
            .install(
                &rmod,
                &version,
                |progress| reported.lock().unwrap().push(progress),
                None,
            )
            .await
            .unwrap();
        let reported = reported.into_inner().unwrap();
        let first = reported.first().expect("at least one progress update");
        let last = reported.last().unwrap();
        assert!(first.downloaded <= body.len() as u64);
        assert_eq!(last.downloaded, body.len() as u64);
        assert_eq!(last.total, Some(body.len() as u64));
        assert_eq!(last.artifact_index, 0);
        assert_eq!(last.artifact_count, 1);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn merge_repairs_unrecognized_record_into_known_mod() {
        let base = temp_base("merge");
        let semver = Version::parse("2.0.0").unwrap();
        let artifact = ModArtifact {
            url: "https://example.com/Known.dll".into(),
            sha256: "a".repeat(64),
            filename: Some("Known.dll".into()),
            install_location: None,
        };
        let known = Mod {
            id: "com.example.known".into(),
            name: "Known".into(),
            versions: BTreeMap::from([(
                semver,
                ModVersion {
                    semver: Version::parse("2.0.0").unwrap(),
                    artifacts: vec![artifact],
                    ..Default::default()
                },
            )]),
            ..Default::default()
        };
        let unknown = Mod::new_unrecognized("Known.dll", "rml_mods", &"a".repeat(64));
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        manager.store().save(&unknown).unwrap();
        let mut mods = ModIndex::from([(known.id.clone(), known)]);
        let stored = manager.store().load_all().unwrap();
        let removed = manager.merge_stored(&mut mods, stored).unwrap();
        assert_eq!(removed.len(), 1);
        assert!(manager.store().get(&unknown.id).unwrap().is_none());
        let merged = mods.get("com.example.known").unwrap();
        assert_eq!(
            merged.installed_version.as_ref().unwrap().to_string(),
            "0.0.0-unknown"
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn artifact_validation_failure_leaves_no_staging_or_files() {
        let base = temp_base("validation");
        let first = artifact_for("http://127.0.0.1:1/First.dll", b"first", "First.dll");
        let mut second = artifact_for("http://127.0.0.1:1/Second.dll", b"second", "Second.dll");
        second.install_location = Some("../escape".into());
        let rmod = mod_with_artifacts("com.example.validation", vec![first, second]);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        let error = manager.install(&rmod, &version, |_| {}, None).await;
        assert!(matches!(error, Err(Error::Path(_))));
        assert!(!base.join("rml_mods").exists());
        assert_no_temp_artifacts(&base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn second_artifact_download_failure_cleans_first_staging() {
        let base = temp_base("stage-cleanup");
        let first_body = b"first staged bytes".to_vec();
        let first_url = serve_once(first_body.clone());
        let first = artifact_for(&first_url, &first_body, "First.dll");
        let second = artifact_for("http://127.0.0.1:1/Second.dll", b"second", "Second.dll");
        let rmod = mod_with_artifacts("com.example.partial", vec![first, second]);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        let error = manager.install(&rmod, &version, |_| {}, None).await;
        assert!(error.is_err());
        assert!(!base.join("rml_mods/First.dll").exists());
        assert!(!base.join("rml_mods/Second.dll").exists());
        assert_no_temp_artifacts(&base);
        assert!(
            manager
                .store()
                .get("com.example.partial")
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn concurrent_installs_to_shared_manager_both_succeed() {
        let base = temp_base("concurrent");
        let body_a = b"first mod bytes".to_vec();
        let body_b = b"second mod bytes".to_vec();
        let urls = serve_barrier(vec![body_a.clone(), body_b.clone()]);
        let mod_a = mod_with_artifacts(
            "com.example.a",
            vec![artifact_for(&urls[0], &body_a, "ExampleA.dll")],
        );
        let mod_b = mod_with_artifacts(
            "com.example.b",
            vec![artifact_for(&urls[1], &body_b, "ExampleB.dll")],
        );
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let manager_a = manager.clone();
        let manager_b = manager.clone();
        let version = Version::parse("1.0.0").unwrap();
        let (a, b) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(
                manager_a.install(&mod_a, &version, |_| {}, None),
                manager_b.install(&mod_b, &version, |_| {}, None),
            )
        })
        .await
        .expect("concurrent installs timed out");
        a.unwrap();
        b.unwrap();
        assert_eq!(
            std::fs::read(base.join("rml_mods/ExampleA.dll")).unwrap(),
            body_a
        );
        assert_eq!(
            std::fs::read(base.join("rml_mods/ExampleB.dll")).unwrap(),
            body_b
        );
        assert!(manager.store().get("com.example.a").unwrap().is_some());
        assert!(manager.store().get("com.example.b").unwrap().is_some());
        assert_no_temp_artifacts(&base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn skip_existing_matching_file_succeeds_without_network() {
        let base = temp_base("skip-existing");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let body = b"already installed".to_vec();
        let file = base.join("rml_mods/Example.dll");
        std::fs::write(&file, &body).unwrap();
        let artifact = ModArtifact {
            url: "http://127.0.0.1:1/Example.dll".into(),
            sha256: sha256(&body).to_uppercase(),
            filename: Some("Example.dll".into()),
            install_location: None,
        };
        let rmod = mod_with_artifacts("com.example.mod", vec![artifact]);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let progress_calls = std::sync::Arc::new(AtomicU64::new(0));
        let progress_cb = progress_calls.clone();
        let version = Version::parse("1.0.0").unwrap();
        manager
            .install(
                &rmod,
                &version,
                move |_| {
                    progress_cb.fetch_add(1, AtomicOrdering::Relaxed);
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(progress_calls.load(AtomicOrdering::Relaxed), 0);
        assert_eq!(std::fs::read(&file).unwrap(), body);
        assert_no_temp_artifacts(&base);
        let stored = manager.store().get("com.example.mod").unwrap().unwrap();
        assert_eq!(stored.installed_version.unwrap(), version);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn mismatched_existing_file_is_replaced_by_download() {
        let base = temp_base("mismatch-existing");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let file = base.join("rml_mods/Example.dll");
        std::fs::write(&file, b"old content").unwrap();
        let body = b"new content".to_vec();
        let url = serve_once(body.clone());
        let rmod = one_artifact_mod(&url, &body);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        manager
            .install(&rmod, &version, |_| {}, None)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), body);
        assert_no_temp_artifacts(&base);
        let stored = manager.store().get("com.example.mod").unwrap().unwrap();
        assert_eq!(stored.installed_version.unwrap(), version);
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_matching_existing_file_is_not_skipped() {
        let base = temp_base("symlink");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let body = b"matching target bytes".to_vec();
        let target = base.join("target.dll");
        std::fs::write(&target, &body).unwrap();
        let link = base.join("rml_mods/Example.dll");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let url = serve_once(body.clone());
        let rmod = mod_with_artifacts(
            "com.example.symlink",
            vec![artifact_for(&url, &body, "Example.dll")],
        );
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        manager
            .install(&rmod, &version, |_| {}, None)
            .await
            .unwrap();
        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(meta.file_type().is_file());
        assert!(!meta.file_type().is_symlink());
        assert_eq!(std::fs::read(&link).unwrap(), body);
        assert_eq!(std::fs::read(&target).unwrap(), body);
        assert_no_temp_artifacts(&base);
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn changed_skipped_file_at_commit_errors_and_cleans_staging() {
        let base = temp_base("changed-skip");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        let skipped_body = b"skipped original".to_vec();
        let skipped_file = base.join("rml_mods/First.dll");
        std::fs::write(&skipped_file, &skipped_body).unwrap();
        let second_body = b"second downloaded".to_vec();
        let served_second_body = second_body.clone();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mutator = skipped_file.clone();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            std::fs::write(&mutator, b"changed after prepare").unwrap();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                served_second_body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&served_second_body);
        });
        let url = format!("http://{addr}/Second.dll");
        let first = artifact_for("http://127.0.0.1:1/First.dll", &skipped_body, "First.dll");
        let second = artifact_for(&url, &second_body, "Second.dll");
        let rmod = mod_with_artifacts("com.example.changed", vec![first, second]);
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let version = Version::parse("1.0.0").unwrap();
        let error = manager
            .install(&rmod, &version, |_| {}, None)
            .await
            .unwrap_err();
        match error {
            Error::Artifact(message) => {
                assert!(message.contains("artifact destination changed during install"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        assert_eq!(
            std::fs::read(&skipped_file).unwrap(),
            b"changed after prepare".to_vec()
        );
        assert!(!base.join("rml_mods/Second.dll").exists());
        assert_no_temp_artifacts(&base);
        assert!(
            manager
                .store()
                .get("com.example.changed")
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn update_installs_new_version_and_deletes_removed_artifacts() {
        let base = temp_base("update");
        std::fs::create_dir_all(base.join("rml_mods")).unwrap();
        std::fs::write(base.join("rml_mods/Old.dll"), b"old removal").unwrap();
        std::fs::write(base.join("rml_mods/Shared.dll"), b"old shared").unwrap();
        let old_semver = Version::parse("1.0.0").unwrap();
        let new_semver = Version::parse("2.0.0").unwrap();
        let old_artifacts = vec![
            artifact_for("https://example.com/Old.dll", b"old removal", "Old.dll"),
            artifact_for(
                "https://example.com/Shared.dll",
                b"old shared",
                "Shared.dll",
            ),
        ];
        let shared_body = b"new shared".to_vec();
        let new_body = b"new artifact".to_vec();
        let shared_url = serve_once(shared_body.clone());
        let new_url = serve_once(new_body.clone());
        let new_artifacts = vec![
            artifact_for(&shared_url, &shared_body, "Shared.dll"),
            artifact_for(&new_url, &new_body, "New.dll"),
        ];
        let mut versions = BTreeMap::new();
        versions.insert(
            old_semver.clone(),
            ModVersion {
                semver: old_semver.clone(),
                artifacts: old_artifacts,
                ..Default::default()
            },
        );
        versions.insert(
            new_semver.clone(),
            ModVersion {
                semver: new_semver.clone(),
                artifacts: new_artifacts,
                ..Default::default()
            },
        );
        let mut rmod = Mod {
            id: "com.example.updater".into(),
            name: "Updater".into(),
            versions,
            installed_version: Some(old_semver),
            authors: vec![ModAuthor::unknown()],
            ..Default::default()
        };
        rmod.active = true;
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        manager
            .update(&rmod, &new_semver, |_| {}, None)
            .await
            .unwrap();
        assert!(!base.join("rml_mods/Old.dll").exists());
        assert_eq!(
            std::fs::read(base.join("rml_mods/Shared.dll")).unwrap(),
            shared_body
        );
        assert_eq!(
            std::fs::read(base.join("rml_mods/New.dll")).unwrap(),
            new_body
        );
        assert_no_temp_artifacts(&base);
        let stored = manager.store().get("com.example.updater").unwrap().unwrap();
        assert_eq!(stored.installed_version.unwrap(), new_semver);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn reconcile_unchanged_discovered_mods_do_not_write_again() {
        let base = temp_base("reconcile-batch");
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let semver = Version::parse("1.0.0").unwrap();
        let mut rmod = one_artifact_mod("https://example.com/Example.dll", b"body");
        rmod.installed_version = Some(semver.clone());
        rmod.active = true;
        let mut mods = ModIndex::new();
        mods.insert(rmod.id.clone(), rmod.clone());
        let mut installed = BTreeMap::new();
        installed.insert(rmod.id.clone(), semver.clone());
        let discovery = Discovery {
            installed,
            unknown_artifacts: HashMap::new(),
            unrecognized: ModIndex::new(),
        };

        let before = manager.store().total_changes();
        assert!(
            manager
                .reconcile_discovered(&mut mods, discovery)
                .unwrap()
                .is_empty()
        );
        assert_eq!(manager.store().total_changes(), before);
        assert_eq!(manager.store().get(&rmod.id).unwrap(), None);

        let mut uninstalled = rmod.clone();
        uninstalled.installed_version = None;
        let mut mods = ModIndex::new();
        mods.insert(uninstalled.id.clone(), uninstalled);
        let mut installed = BTreeMap::new();
        installed.insert(rmod.id.clone(), semver);
        let discovery = Discovery {
            installed,
            unknown_artifacts: HashMap::new(),
            unrecognized: ModIndex::new(),
        };
        assert!(
            manager
                .reconcile_discovered(&mut mods, discovery)
                .unwrap()
                .is_empty()
        );
        let after_first = manager.store().total_changes();
        assert!(after_first > before);
        assert_eq!(manager.store().get(&rmod.id).unwrap().unwrap(), rmod);

        let mut installed = BTreeMap::new();
        installed.insert(rmod.id.clone(), Version::parse("1.0.0").unwrap());
        let discovery = Discovery {
            installed,
            unknown_artifacts: HashMap::new(),
            unrecognized: ModIndex::new(),
        };
        assert!(
            manager
                .reconcile_discovered(&mut mods, discovery)
                .unwrap()
                .is_empty()
        );
        assert_eq!(manager.store().total_changes(), after_first);

        let mut changed = rmod.clone();
        changed.active = false;
        let mut changed_mods = ModIndex::new();
        changed_mods.insert(changed.id.clone(), changed.clone());
        let mut installed = BTreeMap::new();
        installed.insert(changed.id.clone(), Version::parse("1.0.0").unwrap());
        let discovery = Discovery {
            installed,
            unknown_artifacts: HashMap::new(),
            unrecognized: ModIndex::new(),
        };
        assert!(
            manager
                .reconcile_discovered(&mut changed_mods, discovery)
                .unwrap()
                .is_empty()
        );
        assert_eq!(manager.store().total_changes(), after_first);
        assert_eq!(manager.store().get(&rmod.id).unwrap().unwrap(), rmod);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn reconcile_applies_unknown_artifacts_and_moves_unrecognized() {
        let base = temp_base("reconcile-unknown");
        let manager = ModManager::new(
            &base,
            ModStore::open_in_memory().unwrap(),
            reqwest::Client::new(),
            ManifestConfig::default(),
        );
        let mut known = one_artifact_mod("https://example.com/Example.dll", b"body");
        let mut mods = ModIndex::new();
        mods.insert(known.id.clone(), known.clone());
        let artifact = ModArtifact::new_unrecognized("Example.dll", "rml_mods", &"b".repeat(64));
        let unrecognized = Mod::new_unrecognized("Extra.dll", "rml_mods", &"c".repeat(64));
        let mut installed = BTreeMap::new();
        installed.insert(known.id.clone(), unknown_version());
        let mut unknown_artifacts = HashMap::new();
        unknown_artifacts.insert(known.id.clone(), vec![artifact.clone()]);
        let mut unrecognized_map = ModIndex::new();
        unrecognized_map.insert(unrecognized.id.clone(), unrecognized.clone());

        let before = manager.store().total_changes();
        let removed = manager
            .reconcile_discovered(
                &mut mods,
                Discovery {
                    installed,
                    unknown_artifacts,
                    unrecognized: unrecognized_map,
                },
            )
            .unwrap();
        assert!(removed.is_empty());
        assert!(manager.store().total_changes() > before);
        known.installed_version = Some(unknown_version());
        known.versions.insert(
            unknown_version(),
            ModVersion::new_unrecognized_with_artifacts(vec![artifact]),
        );
        assert_eq!(mods.get(&known.id).unwrap(), &known);
        assert_eq!(mods.get(&unrecognized.id).unwrap(), &unrecognized);
        assert_eq!(manager.store().get(&known.id).unwrap().unwrap(), known);
        assert_eq!(
            manager.store().get(&unrecognized.id).unwrap().unwrap(),
            unrecognized
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[tokio::test]
    async fn with_idle_timeout_maps_elapsed_time_and_cancellation() {
        let timeout_error = with_idle_timeout(
            std::future::pending::<Result<()>>(),
            Duration::from_millis(10),
            None,
            "test",
        )
        .await
        .unwrap_err();
        assert!(matches!(timeout_error, Error::Timeout(_)));

        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let setter = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            setter.store(true, Ordering::Relaxed);
        });
        let cancel_error = with_idle_timeout(
            std::future::pending::<Result<()>>(),
            Duration::from_secs(5),
            Some(cancel.as_ref()),
            "test",
        )
        .await
        .unwrap_err();
        assert!(matches!(cancel_error, Error::Cancelled));
    }
}
