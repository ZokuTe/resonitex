//! Disk-backed spool for pending upload payloads.
//!
//! Prepared uploads can hold several copies of the file bytes while they sit in
//! actor queues. Writing them to a private per-process temp directory keeps
//! only the small record/index metadata in RAM and lets the actor bound its
//! queues without keeping large payloads alive between stages.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use resonite_api::models::Record;
use serde::{Deserialize, Serialize};

use crate::inventory::{InventoryUpload, PreparedAsset};

pub(crate) const MAX_SPOOL_BYTES: usize = 128 * 1024 * 1024;
const STALE_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const RECORD_FILE: &str = "record.json";
const INDEX_FILE: &str = "index.json";
const ASSETS_DIR: &str = "assets";

/// Metadata for one spooled asset blob. `file` is relative to the spool
/// entry directory and always points inside `assets/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AssetMeta {
    pub(crate) hash: String,
    pub(crate) uri: String,
    pub(crate) bytes: u64,
    pub(crate) file: String,
}

#[derive(Default)]
struct RootBudget {
    used: usize,
    dirs: HashSet<PathBuf>,
}

static BUDGETS: OnceLock<Mutex<HashMap<PathBuf, RootBudget>>> = OnceLock::new();

fn budgets() -> &'static Mutex<HashMap<PathBuf, RootBudget>> {
    BUDGETS.get_or_init(|| Mutex::new(HashMap::new()))
}

static DEFAULT_ROOT: OnceLock<PathBuf> = OnceLock::new();

fn default_root() -> &'static PathBuf {
    DEFAULT_ROOT.get_or_init(|| {
        let pid = std::process::id();
        let nonce = uuid::Uuid::new_v4().simple();
        let root = std::env::temp_dir().join(format!("resonitex-spool-{pid}-{nonce}"));
        if let Err(error) = prepare_root(&root) {
            tracing::warn!(%error, path = %root.display(), "could not prepare upload spool root");
        }
        root
    })
}

fn prepare_root(root: &Path) -> io::Result<()> {
    create_private_dir_all(root)?;
    let cutoff = SystemTime::now()
        .checked_sub(STALE_AGE)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    if let Some(base) = root.parent() {
        cleanup_stale_dirs(base, cutoff, Some(root));
    }
    Ok(())
}

/// Best-effort cleanup of abandoned `resonitex-spool-*` directories under
/// `base` that were last modified before `cutoff`. The current root is skipped
/// explicitly even if its mtime looks old, and all errors are ignored.
fn cleanup_stale_dirs(base: &Path, cutoff: SystemTime, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("resonitex-spool-") {
            continue;
        }
        if keep.is_some_and(|keep| keep == path) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if modified < cutoff {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn create_private_dir_all(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn spool_error(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

fn unregister(root: &Path, dir: &Path, size: usize) {
    let Ok(mut budgets) = budgets().lock() else {
        return;
    };
    if let Some(budget) = budgets.get_mut(root)
        && budget.dirs.remove(dir)
    {
        budget.used = budget.used.saturating_sub(size);
    }
}

struct Inner {
    root: PathBuf,
    dir: PathBuf,
    size: usize,
    removed: AtomicBool,
}

impl Inner {
    fn cleanup(&self) {
        if self.removed.swap(true, Ordering::AcqRel) {
            return;
        }
        let _ = std::fs::remove_dir_all(&self.dir);
        unregister(&self.root, &self.dir, self.size);
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Handle to an upload written into the spool. Removing the handle's last
/// clone (or calling [`SpooledUpload::remove`]) deletes its directory and
/// releases its budget reservation.
#[derive(Clone)]
pub(crate) struct SpooledUpload {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for SpooledUpload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SpooledUpload")
            .field("dir", &self.inner.dir)
            .field("size", &self.inner.size)
            .finish()
    }
}

impl SpooledUpload {
    pub(crate) fn record(&self) -> io::Result<Record> {
        let bytes = std::fs::read(self.inner.dir.join(RECORD_FILE))?;
        serde_json::from_slice(&bytes).map_err(|error| spool_error(error.to_string()))
    }

    pub(crate) fn asset_meta(&self) -> io::Result<Vec<AssetMeta>> {
        let bytes = std::fs::read(self.inner.dir.join(INDEX_FILE))?;
        serde_json::from_slice(&bytes).map_err(|error| spool_error(error.to_string()))
    }

    pub(crate) fn asset_bytes(&self, index: usize) -> io::Result<Vec<u8>> {
        let meta = self.asset_meta()?;
        let meta = meta
            .get(index)
            .ok_or_else(|| spool_error(format!("spooled asset index {index} out of range")))?;
        let path = self.inner.dir.join(&meta.file);
        let bytes = std::fs::read(&path)?;
        if bytes.len() as u64 != meta.bytes {
            return Err(spool_error(format!(
                "spooled asset {index} size mismatch: expected {}, got {}",
                meta.bytes,
                bytes.len()
            )));
        }
        Ok(bytes)
    }

    // Explicit cleanup hook; the spool directory is removed on drop today, so nothing calls it.
    #[allow(dead_code)]
    pub(crate) fn remove(&self) {
        self.inner.cleanup();
    }

    #[cfg(test)]
    pub(crate) fn dir(&self) -> &Path {
        &self.inner.dir
    }

    #[cfg(test)]
    pub(crate) fn is_removed(&self) -> bool {
        self.inner.removed.load(Ordering::Acquire)
    }
}

/// Spool a prepared upload under the process-private spool root.
pub(crate) fn spool_upload(upload: InventoryUpload) -> io::Result<SpooledUpload> {
    let root = default_root();
    spool_upload_in_with_limit(root, upload, MAX_SPOOL_BYTES)
}

#[cfg(test)]
pub(crate) fn spool_upload_in(root: &Path, upload: InventoryUpload) -> io::Result<SpooledUpload> {
    spool_upload_in_with_limit(root, upload, MAX_SPOOL_BYTES)
}

fn spool_upload_in_with_limit(
    root: &Path,
    upload: InventoryUpload,
    limit: usize,
) -> io::Result<SpooledUpload> {
    let record_json =
        serde_json::to_vec(&upload.record).map_err(|error| spool_error(error.to_string()))?;
    let entry_name = format!("entry-{}", uuid::Uuid::new_v4().simple());
    let dir = root.join(&entry_name);

    let mut metas = Vec::with_capacity(upload.assets.len());
    let mut asset_json = 0usize;
    for (index, asset) in upload.assets.iter().enumerate() {
        let meta = AssetMeta {
            hash: asset.hash.clone(),
            uri: asset.uri.clone(),
            bytes: asset.bytes,
            file: format!("{ASSETS_DIR}/{index}.bin"),
        };
        // Account for the serialized index overhead as part of the budget so a
        // huge manifest cannot bypass the cap.
        asset_json += meta.hash.len() + meta.uri.len() + meta.file.len() + 64;
        metas.push(meta);
    }
    let index_json = serde_json::to_vec(&metas).map_err(|error| spool_error(error.to_string()))?;
    let payload_bytes: usize = upload
        .assets
        .iter()
        .map(|asset| asset.data.len())
        .sum::<usize>();
    let total_size = record_json
        .len()
        .saturating_add(index_json.len())
        .saturating_add(asset_json)
        .saturating_add(payload_bytes);
    if total_size > limit {
        return Err(spool_error("upload spool budget exceeded"));
    }

    {
        let mut budgets = budgets()
            .lock()
            .map_err(|_| spool_error("upload spool budget lock poisoned"))?;
        let budget = budgets.entry(root.to_path_buf()).or_default();
        if budget.used.saturating_add(total_size) > limit {
            return Err(spool_error("upload spool budget exceeded"));
        }
        budget.used += total_size;
        budget.dirs.insert(dir.clone());
    }

    let result = write_entry(root, &dir, &record_json, &index_json, &upload.assets);
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&dir);
        unregister(root, &dir, total_size);
        return Err(error);
    }

    Ok(SpooledUpload {
        inner: Arc::new(Inner {
            root: root.to_path_buf(),
            dir,
            size: total_size,
            removed: AtomicBool::new(false),
        }),
    })
}

fn write_entry(
    root: &Path,
    dir: &Path,
    record_json: &[u8],
    index_json: &[u8],
    assets: &[PreparedAsset],
) -> io::Result<()> {
    create_private_dir_all(root)?;
    create_private_dir_all(dir)?;
    create_private_dir_all(&dir.join(ASSETS_DIR))?;
    std::fs::write(dir.join(RECORD_FILE), record_json)?;
    std::fs::write(dir.join(INDEX_FILE), index_json)?;
    for (index, asset) in assets.iter().enumerate() {
        std::fs::write(
            dir.join(ASSETS_DIR).join(format!("{index}.bin")),
            &asset.data,
        )?;
    }
    Ok(())
}

/// Remove every spooled upload under the process-private root. Called on
/// logout/quit and when the actor is dropped; active handles become unusable
/// and clean up idempotently when dropped.
pub(crate) fn clear_spool() {
    if let Some(root) = DEFAULT_ROOT.get() {
        clear_spool_at(root);
    }
}

pub(crate) fn clear_spool_at(root: &Path) {
    let removed = budgets()
        .lock()
        .ok()
        .and_then(|mut budgets| budgets.remove(root));
    if let Some(budget) = removed {
        for dir in budget.dirs {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::prepare_upload;
    use std::sync::atomic::AtomicU64;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TestRoot {
        path: PathBuf,
    }

    impl TestRoot {
        fn new() -> Self {
            let id = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "resonitex-spool-test-{}-{}-{}",
                std::process::id(),
                id,
                uuid::Uuid::new_v4().simple()
            ));
            Self { path }
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn upload(name: &str, data: &[u8]) -> InventoryUpload {
        prepare_upload("U-1", "M-1", "Inventory", name, "text/plain", data.to_vec())
            .expect("prepare upload")
    }

    #[test]
    fn spool_roundtrip_reads_record_meta_and_assets() {
        let root = TestRoot::new();
        let original = upload("hello.txt", b"hello spool world");
        let expected_record = serde_json::to_value(&original.record).expect("record json");
        let expected_assets: Vec<_> = original
            .assets
            .iter()
            .map(|asset| (asset.hash.clone(), asset.uri.clone(), asset.data.clone()))
            .collect();

        let spool = spool_upload_in(&root.path, original).expect("spool");
        assert!(spool.dir().exists());
        assert_eq!(
            serde_json::to_value(spool.record().unwrap()).unwrap(),
            expected_record
        );
        let meta = spool.asset_meta().expect("meta");
        assert_eq!(meta.len(), expected_assets.len());
        for (index, (hash, uri, data)) in expected_assets.iter().enumerate() {
            assert_eq!(meta[index].hash, *hash);
            assert_eq!(meta[index].uri, *uri);
            assert_eq!(meta[index].bytes, data.len() as u64);
            assert_eq!(spool.asset_bytes(index).expect("asset bytes"), *data);
        }
        assert!(spool.asset_bytes(meta.len()).is_err());
    }

    #[test]
    fn remove_and_drop_delete_entry_directories() {
        let root = TestRoot::new();
        let first = spool_upload_in(&root.path, upload("a.txt", b"aaa")).expect("spool a");
        let first_dir = first.dir().to_path_buf();
        first.remove();
        assert!(!first_dir.exists());
        assert!(first.is_removed());
        // A second remove is a harmless no-op.
        first.remove();
        drop(first);

        let dir = {
            let second = spool_upload_in(&root.path, upload("b.txt", b"bbb")).expect("spool b");
            let dir = second.dir().to_path_buf();
            assert!(dir.exists());
            dir
        };
        assert!(!dir.exists());
    }

    #[test]
    fn spool_budget_rejects_overflow_and_releases_on_remove() {
        let root = TestRoot::new();
        let data = vec![7u8; 32 * 1024];
        let limit = 48 * 1024;

        let held = spool_upload_in_with_limit(&root.path, upload("a.txt", &data), limit)
            .expect("first fits");
        let rejected = spool_upload_in_with_limit(&root.path, upload("b.txt", &data), limit);
        assert!(rejected.is_err());
        assert_eq!(std::fs::read_dir(&root.path).unwrap().count(), 1);

        held.remove();
        spool_upload_in_with_limit(&root.path, upload("b.txt", &data), limit)
            .expect("budget released");
    }

    #[test]
    fn stale_cleanup_respects_cutoff_and_keeps_current_root() {
        let base = TestRoot::new();
        std::fs::create_dir_all(&base.path).unwrap();
        let stale = base.path.join("resonitex-spool-stale");
        let current = base.path.join("resonitex-spool-current");
        let unrelated = base.path.join("other-dir");
        for path in [&stale, &current, &unrelated] {
            std::fs::create_dir_all(path).unwrap();
        }
        // A cutoff in the past treats freshly created roots as recent.
        let past = SystemTime::now() - Duration::from_secs(60);
        cleanup_stale_dirs(&base.path, past, Some(&current));
        assert!(stale.exists());
        assert!(current.exists());
        assert!(unrelated.exists());

        // A cutoff in the future treats existing roots as stale, except the
        // explicitly kept current root and unrelated directories.
        let future = SystemTime::now() + Duration::from_secs(60);
        cleanup_stale_dirs(&base.path, future, Some(&current));
        assert!(!stale.exists());
        assert!(current.exists());
        assert!(unrelated.exists());
    }

    #[test]
    fn clear_spool_removes_tracked_entries_under_root() {
        let root = TestRoot::new();
        let spool = spool_upload_in(&root.path, upload("a.txt", b"aaa")).expect("spool");
        let dir = spool.dir().to_path_buf();
        assert!(dir.exists());
        clear_spool_at(&root.path);
        assert!(!dir.exists());
        assert!(!root.path.exists());
        // Dropping the stale handle must not panic or create anything.
        drop(spool);
        assert!(!dir.exists());
        // Root can be reused after clearing.
        let again = spool_upload_in(&root.path, upload("b.txt", b"bbb")).expect("reuse");
        assert!(again.dir().exists());
    }
}
