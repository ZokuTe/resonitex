use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tracing::{debug, info, warn};

use crate::discover::discover_mods;
use crate::error::{Error, Result};
use crate::manifest::{self, ManifestClient, ManifestConfig};
use crate::models::{Mod, ModArtifact, ModIndex, ModVersion};
use crate::store::ModStore;

/// Emit progress at most once per this many downloaded bytes.
const PROGRESS_BYTES_STEP: u64 = 64 * 1024;
/// Emit progress at most once per this much wall-clock time.
const PROGRESS_TIME_STEP: Duration = Duration::from_millis(50);
/// Accumulate downloaded bytes into batches of this size before hashing on a
/// blocking worker.
const HASH_BATCH_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedMods {
    pub mods: ModIndex,
    /// Unrecognized records that were replaced by known mods during the merge.
    pub removed: Vec<Mod>,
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

struct PendingArtifact {
    final_dest: PathBuf,
    tmp_dest: PathBuf,
    old_dest: PathBuf,
}

struct AppliedArtifact {
    final_dest: PathBuf,
    old_dest: Option<PathBuf>,
}

/// Mod manager with a machine-level store, transactional installer, and
/// discovery. Callers are responsible for serializing operations that mutate
/// files for the same Resonite directory.
pub struct ModManager {
    base_dest: PathBuf,
    http: reqwest::Client,
    store: Arc<ModStore>,
    manifest: ManifestConfig,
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
        // Parsing, manifest model construction, store reads, and the merge all
        // touch JSON/SQLite and are moved off the async worker in one hop.
        run_blocking(move || {
            let data = client.parse(&json)?;
            let mut mods = manifest::load_manifest(data);
            let stored = store.load_all()?;
            let removed = merge_stored_into(&store, &mut mods, stored)?;
            Ok(LoadedMods { mods, removed })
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
            })?;
        if version_data.is_unrecognized() {
            return Err(Error::Artifact(
                "cannot install an unrecognized mod version".to_owned(),
            ));
        }
        let applied = self
            .apply_version_files(version_data, &progress, cancel)
            .await?;
        let mut installed = rmod.clone();
        installed.installed_version = Some(version.clone());
        installed.active = true;
        if let Some(version_data) = installed.versions.get(version).cloned() {
            installed.versions.insert(version.clone(), version_data);
        }
        let installed_id = installed.id.clone();
        let store = Arc::clone(&self.store);
        if let Err(error) = run_blocking(move || store.save(&installed)).await {
            rollback_applied(&applied).await;
            return Err(error);
        }
        delete_old_files(&applied).await;
        info!(id = %installed_id, %version, "installed mod version");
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
        let base = self.require_base().await?;
        let old = rmod
            .installed_version
            .as_ref()
            .ok_or_else(|| Error::NotInstalled(rmod.id.clone()))?;
        let old_version = rmod
            .versions
            .get(old)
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
            })?;
        if new_version.is_unrecognized() {
            return Err(Error::Artifact(
                "cannot update to an unrecognized mod version".to_owned(),
            ));
        }
        let old_artifacts = old_version.artifacts.clone();
        let new_artifacts = new_version.artifacts.clone();
        self.install(rmod, version, progress, cancel).await?;
        delete_diff(base, &old_artifacts, &new_artifacts).await?;
        info!(id = %rmod.id, from = %old, to = %version, "updated mod version");
        Ok(())
    }

    pub async fn uninstall(&self, rmod: &Mod) -> Result<()> {
        let base = self.require_base().await?;
        let version = rmod
            .installed_version
            .as_ref()
            .ok_or_else(|| Error::NotInstalled(rmod.id.clone()))?;
        let version_data = rmod
            .versions
            .get(version)
            .ok_or_else(|| Error::UnknownVersion {
                id: rmod.id.clone(),
                version: version.clone(),
            })?;
        let mut failures = Vec::new();
        for artifact in &version_data.artifacts {
            let path = match artifact.dest_within(base) {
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

    pub async fn discover(&self) -> Result<ModIndex> {
        let (discovered, _) = self.sync_discovered().await?;
        info!(count = discovered.len(), "discovered installed mods");
        Ok(discovered)
    }

    /// Scan the Resonite folders, save any installed/unrecognized mods, and
    /// remove records whose files disappeared. Used by the folder watcher so
    /// external add/delete/rename operations are reflected without a manual
    /// refresh.
    pub async fn sync(&self) -> Result<LoadedMods> {
        let (_, loaded) = self.sync_discovered().await?;
        Ok(loaded)
    }

    async fn sync_discovered(&self) -> Result<(ModIndex, LoadedMods)> {
        let base = self.require_base().await?.to_path_buf();
        let LoadedMods { mods, mut removed } = self.load_all(false).await?;
        let store = Arc::clone(&self.store);
        // Filesystem scanning/hashing and the reconciliation writes are one
        // contained blocking section.
        let (mods, discovered, stale_removed) = run_blocking(move || {
            let mut mods = mods;
            let scan_index = mods.clone();
            let discovered = discover_mods(&base, &scan_index)?;
            let stale_removed = reconcile_discovered_into(&store, &mut mods, &discovered)?;
            Ok((mods, discovered, stale_removed))
        })
        .await?;
        removed.extend(stale_removed);
        Ok((discovered, LoadedMods { mods, removed }))
    }

    #[cfg(test)]
    fn reconcile_discovered(&self, mods: &mut ModIndex, discovered: &ModIndex) -> Result<Vec<Mod>> {
        reconcile_discovered_into(&self.store, mods, discovered)
    }

    pub async fn hash_file(path: impl AsRef<Path> + Send + 'static) -> Result<String> {
        crate::discover::hash_file(path).await
    }

    async fn apply_version_files<F>(
        &self,
        version: &ModVersion,
        progress: &F,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<AppliedArtifact>>
    where
        F: Fn(InstallProgress) + Send + Sync,
    {
        let base = self.ensure_base()?;
        let count = version.artifacts.len();
        let mut pending = Vec::new();
        for (index, artifact) in version.artifacts.iter().enumerate() {
            if is_cancelled(cancel) {
                cleanup_pending(&pending).await;
                return Err(Error::Cancelled);
            }
            let final_dest = artifact.dest_within(base)?;
            let tmp_dest = ModArtifact::tmp_dest(&final_dest)?;
            let old_dest = ModArtifact::old_dest(&final_dest)?;
            if let Some(parent) = tmp_dest.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let filename = artifact.usable_filename()?;
            let result = self
                .download_artifact(
                    artifact, index, count, &filename, &tmp_dest, progress, cancel,
                )
                .await;
            if let Err(error) = result {
                let _ = tokio::fs::remove_file(&tmp_dest).await;
                cleanup_pending(&pending).await;
                return Err(error);
            }
            pending.push(PendingArtifact {
                final_dest,
                tmp_dest,
                old_dest,
            });
        }

        let mut applied: Vec<AppliedArtifact> = Vec::new();
        for item in &pending {
            if is_cancelled(cancel) {
                rollback_applied(&applied).await;
                cleanup_pending(&pending).await;
                return Err(Error::Cancelled);
            }
            let mut backup = None;
            if tokio::fs::try_exists(&item.final_dest)
                .await
                .unwrap_or(false)
            {
                if let Err(error) = tokio::fs::rename(&item.final_dest, &item.old_dest).await {
                    rollback_applied(&applied).await;
                    cleanup_pending(&pending).await;
                    return Err(Error::Io(error));
                }
                backup = Some(item.old_dest.clone());
            }
            if let Err(error) = tokio::fs::rename(&item.tmp_dest, &item.final_dest).await {
                if let Some(old_dest) = backup.as_ref() {
                    let _ = tokio::fs::rename(old_dest, &item.final_dest).await;
                }
                rollback_applied(&applied).await;
                cleanup_pending(&pending).await;
                return Err(Error::Io(error));
            }
            applied.push(AppliedArtifact {
                final_dest: item.final_dest.clone(),
                old_dest: backup,
            });
        }
        Ok(applied)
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
        let response = self.http.get(&artifact.url).send().await?;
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
            while let Some(chunk) = stream.next().await {
                if is_cancelled(cancel) {
                    return Err(Error::Cancelled);
                }
                let chunk = chunk?;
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

    // Keep unrecognized records visible unless they are repaired into a
    // known manifest mod below.
    for rmod in &unrecognized {
        mods.insert(rmod.id.clone(), rmod.clone());
    }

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
            .filter(|umod| !replaced.contains(&umod.id))
            .filter(|umod| {
                let Some(version) = umod.latest_version() else {
                    return false;
                };
                let names: Vec<String> = version
                    .artifacts
                    .iter()
                    .filter_map(|artifact| artifact.usable_filename().ok())
                    .collect();
                !names.is_empty() && names.iter().all(|name| expected.contains(name))
            })
            .cloned()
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
    discovered: &ModIndex,
) -> Result<Vec<Mod>> {
    for rmod in discovered.values() {
        store.save(rmod)?;
        mods.insert(rmod.id.clone(), rmod.clone());
    }

    let mut removed = Vec::new();
    let stale_unrecognized: Vec<String> = mods
        .values()
        .filter(|rmod| rmod.is_unrecognized() && !discovered.contains_key(&rmod.id))
        .map(|rmod| rmod.id.clone())
        .collect();
    for id in stale_unrecognized {
        if let Some(rmod) = mods.remove(&id) {
            store.remove(&id)?;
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
                && !discovered.contains_key(&rmod.id)
        })
        .map(|rmod| rmod.id.clone())
        .collect();
    for id in missing_installed {
        if let Some(rmod) = mods.get_mut(&id) {
            rmod.installed_version = None;
            rmod.active = false;
        }
        store.remove(&id)?;
    }
    Ok(removed)
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

async fn cleanup_pending(pending: &[PendingArtifact]) {
    for item in pending {
        let _ = tokio::fs::remove_file(&item.tmp_dest).await;
    }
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
    use std::collections::BTreeMap;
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
        let discovered = ModIndex::new();
        let removed = manager
            .reconcile_discovered(&mut mods, &discovered)
            .unwrap();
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
}
