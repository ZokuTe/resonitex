//! Session-scoped disk spill for decoded media caches.
//!
//! Decoded bitmaps can grow to hundreds of megabytes over a long browsing
//! session. When a page becomes inactive or the window is hidden, the UI drops
//! its in-memory copies; assets are written here as they are decoded and read
//! back in a background worker the next time they are displayed. The directory
//! lives for one process session only: stale directories from crashed runs are
//! removed on startup and the active directory is removed when the process
//! exits.
//!
//! The default location is `std::env::temp_dir().join("resonitex-session")`
//! (honoring `TMPDIR`/`TEMP`, or overridden with `RESONITEX_SESSION_DIR`).
//! Note that the system temp directory is frequently backed by tmpfs, so in
//! that case these "disk" spill files still occupy RAM/tmpfs quota; the
//! per-kind byte budgets below bound that usage, and the directory and files
//! are created with private `0700`/`0600` permissions.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

use cpui::Bitmap;
use sha2::{Digest, Sha256};

use crate::media::AssetVariant;

const ASSET_MAGIC: &[u8; 4] = b"RAS1";
const AVATAR_MAGIC: &[u8; 4] = b"RAV1";
const TEMP_MAGIC: &[u8; 4] = b"RTP1";
const STATE_MAGIC: &[u8; 4] = b"RPS1";
const ENVELOPE_HEADER: usize = 4 + 4 + 32;
const STALE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MAX_SESSION_RGBA_BYTES: usize = 4 * 1024 * 1024;
/// Default total budget for page spill temp files, separate from decoded media.
pub const PAGE_SPILL_MAX_BYTES: u64 = 32 * 1024 * 1024;
/// Default entry cap for page spill temp files.
pub const PAGE_SPILL_MAX_ENTRIES: usize = 2048;
/// Per-file cap for page spill temp files.
pub const PAGE_SPILL_MAX_ITEM_BYTES: usize = 8 * 1024 * 1024;
/// Time-to-live for page spill temp files, enforced from file mtime.
pub const PAGE_SPILL_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Per-file cap for private state/draft files.
pub const PRIVATE_STATE_MAX_BYTES: usize = 1024 * 1024;
const PRIVATE_STATE_MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024;
const PRIVATE_STATE_MAX_ENTRIES: usize = 64;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static PENDING_CLEANUP: Mutex<usize> = Mutex::new(0);
static CLEANUP_DONE: Condvar = Condvar::new();

/// Per-kind spill budget and entry cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindLimit {
    pub max_bytes: u64,
    pub max_entries: usize,
}

impl KindLimit {
    pub const fn new(max_bytes: u64, max_entries: usize) -> Self {
        Self {
            max_bytes,
            max_entries,
        }
    }
}

/// Spill kind used for per-kind budgets and eviction isolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheKind {
    Asset,
    Avatar,
    Audio,
}

impl CacheKind {
    fn index(self) -> usize {
        match self {
            Self::Asset => 0,
            Self::Avatar => 1,
            Self::Audio => 2,
        }
    }
}

const PRODUCTION_LIMITS: [KindLimit; 3] = [
    KindLimit::new(160 * 1024 * 1024, 4096), // assets
    KindLimit::new(16 * 1024 * 1024, 1024),  // avatars
    KindLimit::new(64 * 1024 * 1024, 128),   // audio
];

struct CacheEntry {
    kind: CacheKind,
    len: u64,
    seq: u64,
}

struct CacheIndex {
    seq: u64,
    totals: [u64; 3],
    counts: [usize; 3],
    entries: HashMap<PathBuf, CacheEntry>,
}

impl Default for CacheIndex {
    fn default() -> Self {
        Self {
            seq: 0,
            totals: [0; 3],
            counts: [0; 3],
            entries: HashMap::new(),
        }
    }
}

/// Limits and TTL for the temporary page spill area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagePolicy {
    pub max_bytes: u64,
    pub max_entries: usize,
    pub max_item_bytes: usize,
    pub ttl: Duration,
}

impl Default for PagePolicy {
    fn default() -> Self {
        Self {
            max_bytes: PAGE_SPILL_MAX_BYTES,
            max_entries: PAGE_SPILL_MAX_ENTRIES,
            max_item_bytes: PAGE_SPILL_MAX_ITEM_BYTES,
            ttl: PAGE_SPILL_TTL,
        }
    }
}

impl PagePolicy {
    fn from_env_or_default() -> Self {
        let mut policy = Self::default();
        if let Ok(value) = std::env::var("RESONITEX_PAGE_SPILL_MAX_BYTES")
            && let Ok(parsed) = value.parse::<u64>()
            && parsed > 0
        {
            policy.max_bytes = parsed;
        }
        if let Ok(value) = std::env::var("RESONITEX_PAGE_SPILL_MAX_ENTRIES")
            && let Ok(parsed) = value.parse::<usize>()
            && parsed > 0
        {
            policy.max_entries = parsed;
        }
        if let Ok(value) = std::env::var("RESONITEX_PAGE_SPILL_MAX_ITEM_BYTES")
            && let Ok(parsed) = value.parse::<usize>()
            && parsed > 0
        {
            policy.max_item_bytes = parsed;
        }
        if let Ok(value) = std::env::var("RESONITEX_PAGE_SPILL_TTL_SECS")
            && let Ok(parsed) = value.parse::<u64>()
            && parsed > 0
        {
            policy.ttl = Duration::from_secs(parsed);
        }
        policy
    }
}

pub struct SessionCache {
    base: PathBuf,
    root: PathBuf,
    lock: Mutex<Option<File>>,
    closed: RwLock<bool>,
    index: Mutex<CacheIndex>,
    limits: [KindLimit; 3],
    page_policy: PagePolicy,
}

impl SessionCache {
    /// Creates a fresh directory under the session temp base and removes
    /// leftovers from earlier sessions.
    pub fn new() -> Self {
        Self::new_at(&session_base())
    }

    pub fn new_at(base: &Path) -> Self {
        Self::new_at_with_kind_limits(base, PRODUCTION_LIMITS)
    }

    #[allow(dead_code)]
    pub fn new_at_with_limits(base: &Path, max_bytes: u64, max_entries: usize) -> Self {
        Self::new_at_with_kind_limits(base, [KindLimit::new(max_bytes, max_entries); 3])
    }

    pub fn new_at_with_kind_limits(base: &Path, limits: [KindLimit; 3]) -> Self {
        Self::new_at_internal(base, limits, PagePolicy::from_env_or_default())
    }

    #[allow(dead_code)]
    pub fn new_at_with_page_policy(
        base: &Path,
        limits: [KindLimit; 3],
        page_policy: PagePolicy,
    ) -> Self {
        Self::new_at_internal(base, limits, page_policy)
    }

    fn new_at_internal(base: &Path, limits: [KindLimit; 3], page_policy: PagePolicy) -> Self {
        let _ = ensure_private_dir(base);
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let root = base.join(format!("s-{}-{}", std::process::id(), &nonce[..12]));
        for dir in [
            &root,
            &root.join("assets"),
            &root.join("avatars"),
            &root.join("audio"),
            &root.join("pages"),
            &root.join("state"),
        ] {
            let _ = ensure_private_dir(dir);
        }
        let lock = acquire_lock(&root);
        let cache = Self {
            base: base.to_path_buf(),
            root,
            lock: Mutex::new(lock),
            closed: RwLock::new(false),
            index: Mutex::new(CacheIndex::default()),
            limits,
            page_policy,
        };
        spawn_cleanup_stale(base.to_path_buf());
        cache
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Removes the session directory immediately, e.g. when the app is about
    /// to quit while background workers still hold an `Arc` to this cache.
    pub fn clear(&self) {
        self.close();
    }

    pub fn close(&self) {
        let mut closed = match self.closed.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if *closed {
            return;
        }
        *closed = true;
        if let Ok(mut index) = self.index.lock() {
            index.entries.clear();
            index.totals = [0; 3];
            index.counts = [0; 3];
        }
        if let Ok(mut lock) = self.lock.lock() {
            lock.take();
        }
        let root_name = self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("session");
        let tombstone_name = match root_name.strip_prefix("s-") {
            Some(rest) => format!("t-{rest}"),
            None => format!(
                "t-{}-{}",
                std::process::id(),
                TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
            ),
        };
        let tombstone = self.base.join(tombstone_name);
        match fs::rename(&self.root, &tombstone) {
            Ok(()) => queue_remove_all(vec![tombstone]),
            Err(error) => {
                tracing::debug!(
                    ?error,
                    root = %self.root.display(),
                    "could not rename session cache directory for removal"
                );
                queue_remove_all(vec![self.root.clone()]);
            }
        }
    }

    pub fn write_asset(
        &self,
        url: &str,
        variant: AssetVariant,
        bitmap: &Bitmap,
        dims: Option<(u32, u32)>,
    ) -> Option<()> {
        let (width, height) = bitmap.size();
        let rgba = bitmap.rgba();
        if rgba.len() > MAX_SESSION_RGBA_BYTES {
            return None;
        }
        let mut header = [0u8; 21];
        header[0..4].copy_from_slice(ASSET_MAGIC);
        let mut cursor = 4;
        match dims {
            Some((w, h)) => {
                header[cursor] = 1;
                cursor += 1;
                header[cursor..cursor + 4].copy_from_slice(&w.to_le_bytes());
                cursor += 4;
                header[cursor..cursor + 4].copy_from_slice(&h.to_le_bytes());
                cursor += 4;
            }
            None => {
                header[cursor] = 0;
                cursor += 1;
            }
        }
        header[cursor..cursor + 4].copy_from_slice(&width.to_le_bytes());
        cursor += 4;
        header[cursor..cursor + 4].copy_from_slice(&height.to_le_bytes());
        cursor += 4;
        let path = self.asset_path(url, variant);
        let parts: [&[u8]; 2] = [&header[..cursor], rgba];
        self.write_tracked(&path, CacheKind::Asset, &parts)
    }

    pub fn read_asset(
        &self,
        url: &str,
        variant: AssetVariant,
    ) -> Option<(Bitmap, Option<(u32, u32)>)> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.asset_path(url, variant);
        let mut file = File::open(&path).ok()?;
        let file_len = file.metadata().ok()?.len();
        let mut magic = [0u8; 4];
        file.read_exact(&mut magic).ok()?;
        if &magic != ASSET_MAGIC {
            return None;
        }
        let mut flag = [0u8; 1];
        file.read_exact(&mut flag).ok()?;
        let has_dims = match flag[0] {
            0 => false,
            1 => true,
            _ => return None,
        };
        let dims = if has_dims {
            let mut bytes = [0u8; 8];
            file.read_exact(&mut bytes).ok()?;
            let w = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let h = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            Some((w, h))
        } else {
            None
        };
        let mut size = [0u8; 8];
        file.read_exact(&mut size).ok()?;
        let width = u32::from_le_bytes([size[0], size[1], size[2], size[3]]);
        let height = u32::from_le_bytes([size[4], size[5], size[6], size[7]]);
        if width == 0 || height == 0 {
            return None;
        }
        let expected = expected_rgba_len(width, height)?;
        if expected > MAX_SESSION_RGBA_BYTES {
            return None;
        }
        let header_len = 4 + 1 + if has_dims { 8 } else { 0 } + 8;
        if file_len != header_len as u64 + expected as u64 {
            return None;
        }
        let mut pixels = vec![0u8; expected];
        file.read_exact(&mut pixels).ok()?;
        drop(file);
        let bitmap = Bitmap::from_rgba(width, height, pixels)?;
        self.touch(&path);
        drop(closed);
        Some((bitmap, dims))
    }

    pub fn write_avatar(&self, user_id: &str, url: &str, bitmap: &Bitmap) -> Option<()> {
        let (width, height) = bitmap.size();
        let rgba = bitmap.rgba();
        if rgba.len() > MAX_SESSION_RGBA_BYTES {
            return None;
        }
        let mut header = [0u8; 12];
        header[0..4].copy_from_slice(AVATAR_MAGIC);
        header[4..8].copy_from_slice(&width.to_le_bytes());
        header[8..12].copy_from_slice(&height.to_le_bytes());
        let path = self.avatar_path(user_id, url);
        let parts: [&[u8]; 2] = [&header, rgba];
        self.write_tracked(&path, CacheKind::Avatar, &parts)
    }

    pub fn read_avatar(&self, user_id: &str, url: &str) -> Option<Bitmap> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.avatar_path(user_id, url);
        let mut file = File::open(&path).ok()?;
        let file_len = file.metadata().ok()?.len();
        let mut header = [0u8; 12];
        file.read_exact(&mut header).ok()?;
        if &header[0..4] != AVATAR_MAGIC {
            return None;
        }
        let width = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let height = u32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        if width == 0 || height == 0 {
            return None;
        }
        let expected = expected_rgba_len(width, height)?;
        if expected > MAX_SESSION_RGBA_BYTES {
            return None;
        }
        if file_len != 12 + expected as u64 {
            return None;
        }
        let mut pixels = vec![0u8; expected];
        file.read_exact(&mut pixels).ok()?;
        drop(file);
        let bitmap = Bitmap::from_rgba(width, height, pixels)?;
        self.touch(&path);
        drop(closed);
        Some(bitmap)
    }

    pub fn write_audio(&self, url: &str, bytes: &[u8]) -> Option<()> {
        let path = self.audio_path(url);
        self.write_tracked(&path, CacheKind::Audio, &[bytes])
    }

    pub fn read_audio(&self, url: &str) -> Option<Vec<u8>> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.audio_path(url);
        let bytes = fs::read(&path).ok()?;
        self.touch(&path);
        drop(closed);
        Some(bytes)
    }

    /// Writes opaque page spill bytes under an isolated hashed namespace/key.
    /// The data is bounded by the page-spill policy and never counted against
    /// decoded image/avatar/audio budgets.
    pub fn write_temp(&self, namespace: &str, key: &str, bytes: &[u8]) -> Option<()> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        if bytes.len() > self.page_policy.max_item_bytes {
            return None;
        }
        let payload_len = ENVELOPE_HEADER.checked_add(bytes.len())?;
        if payload_len as u64 > self.page_policy.max_bytes {
            return None;
        }
        let path = self.temp_path(namespace, key);
        let header = envelope_header(TEMP_MAGIC, bytes)?;
        write_atomic_parts(&path, &[&header, bytes])?;
        self.enforce_page_budget(&path);
        drop(closed);
        Some(())
    }

    pub fn read_temp(&self, namespace: &str, key: &str) -> Option<Vec<u8>> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.temp_path(namespace, key);
        let bytes = read_envelope(
            &path,
            TEMP_MAGIC,
            self.page_policy.max_item_bytes,
            Some(self.page_policy.ttl),
        )?;
        drop(closed);
        Some(bytes)
    }

    pub fn remove_temp(&self, namespace: &str, key: &str) {
        let path = self.temp_path(namespace, key);
        let _ = remove_file_if_exists(&path);
    }

    pub fn has_temp(&self, namespace: &str, key: &str) -> bool {
        let Ok(closed) = self.closed.read() else {
            return false;
        };
        if *closed {
            return false;
        }
        let path = self.temp_path(namespace, key);
        let valid = read_envelope(
            &path,
            TEMP_MAGIC,
            self.page_policy.max_item_bytes,
            Some(self.page_policy.ttl),
        )
        .is_some();
        drop(closed);
        valid
    }

    /// Removes every temp file in a namespace without closing the cache, for
    /// example when leaving an account or clearing drafts for a page.
    pub fn clear_namespace(&self, namespace: &str) {
        let Ok(closed) = self.closed.read() else {
            return;
        };
        if *closed {
            return;
        }
        let dir = self.root.join("pages").join(key(namespace));
        let _ = fs::remove_dir_all(&dir);
        drop(closed);
    }

    /// Writes a small private state/draft blob under `root/state`.
    pub fn write_private_state(&self, name: &str, bytes: &[u8]) -> Option<()> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        if bytes.len() > PRIVATE_STATE_MAX_BYTES {
            return None;
        }
        let payload_len = ENVELOPE_HEADER.checked_add(bytes.len())?;
        if payload_len as u64 > PRIVATE_STATE_MAX_TOTAL_BYTES {
            return None;
        }
        let path = self.state_path(name);
        let header = envelope_header(STATE_MAGIC, bytes)?;
        write_atomic_parts(&path, &[&header, bytes])?;
        self.enforce_state_budget(&path);
        drop(closed);
        Some(())
    }

    pub fn read_private_state(&self, name: &str) -> Option<Vec<u8>> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.state_path(name);
        let bytes = read_envelope(&path, STATE_MAGIC, PRIVATE_STATE_MAX_BYTES, None)?;
        drop(closed);
        Some(bytes)
    }

    pub fn remove_private_state(&self, name: &str) {
        let path = self.state_path(name);
        let _ = remove_file_if_exists(&path);
    }

    /// Removes every private state/draft file without closing the cache.
    #[allow(dead_code)]
    pub fn clear_private_state(&self) {
        let Ok(closed) = self.closed.read() else {
            return;
        };
        if *closed {
            return;
        }
        let _ = fs::remove_dir_all(self.root.join("state"));
        drop(closed);
    }

    fn temp_path(&self, namespace: &str, key_value: &str) -> PathBuf {
        self.root
            .join("pages")
            .join(key(namespace))
            .join(key(key_value))
    }

    fn state_path(&self, name: &str) -> PathBuf {
        self.root.join("state").join(key(name))
    }

    fn enforce_page_budget(&self, protected: &Path) {
        let root = self.root.join("pages");
        let entries = scan_files(&root);
        let now = SystemTime::now();
        let ttl = self.page_policy.ttl;
        let mut kept: Vec<(SystemTime, PathBuf, u64)> = Vec::new();
        let mut total: u64 = 0;
        for (path, len, modified) in entries {
            let expired = modified.elapsed().map(|age| age > ttl).unwrap_or_else(|_| {
                now.duration_since(modified)
                    .map(|age| age > ttl)
                    .unwrap_or(false)
            });
            if expired && path != protected {
                let _ = fs::remove_file(&path);
                continue;
            }
            total = total.saturating_add(len);
            kept.push((modified, path, len));
        }
        if total <= self.page_policy.max_bytes && kept.len() <= self.page_policy.max_entries {
            return;
        }
        kept.sort_by_key(|(modified, _, _)| *modified);
        let mut count = kept.len();
        for (_, path, len) in kept {
            if total <= self.page_policy.max_bytes && count <= self.page_policy.max_entries {
                break;
            }
            if path == protected {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                count = count.saturating_sub(1);
            }
        }
    }

    fn enforce_state_budget(&self, protected: &Path) {
        let root = self.root.join("state");
        let entries = scan_files(&root);
        let mut kept: Vec<(SystemTime, PathBuf, u64)> = entries
            .into_iter()
            .map(|(path, len, modified)| (modified, path, len))
            .collect();
        let mut total: u64 = kept.iter().map(|(_, _, len)| *len).sum();
        if total <= PRIVATE_STATE_MAX_TOTAL_BYTES && kept.len() <= PRIVATE_STATE_MAX_ENTRIES {
            return;
        }
        kept.sort_by_key(|(modified, _, _)| *modified);
        let mut count = kept.len();
        for (_, path, len) in kept {
            if total <= PRIVATE_STATE_MAX_TOTAL_BYTES && count <= PRIVATE_STATE_MAX_ENTRIES {
                break;
            }
            if path == protected {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                count = count.saturating_sub(1);
            }
        }
    }

    fn write_tracked(&self, path: &Path, kind: CacheKind, parts: &[&[u8]]) -> Option<()> {
        let len: u64 = parts
            .iter()
            .map(|part| part.len() as u64)
            .try_fold(0u64, |total, len| total.checked_add(len))?;
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        write_atomic_parts(path, parts)?;
        self.record_write(path, kind, len);
        drop(closed);
        Some(())
    }

    fn record_write(&self, path: &Path, kind: CacheKind, len: u64) {
        let Ok(mut index) = self.index.lock() else {
            return;
        };
        index.seq = index.seq.wrapping_add(1);
        let seq = index.seq;
        if let Some(old) = index
            .entries
            .insert(path.to_path_buf(), CacheEntry { kind, len, seq })
        {
            let old_kind = old.kind.index();
            index.totals[old_kind] = index.totals[old_kind].saturating_sub(old.len);
            index.counts[old_kind] = index.counts[old_kind].saturating_sub(1);
        }
        let kind_index = kind.index();
        index.totals[kind_index] = index.totals[kind_index].saturating_add(len);
        index.counts[kind_index] = index.counts[kind_index].saturating_add(1);
        let limit = self.limits[kind_index];
        self.evict_locked(&mut index, kind, limit);
    }

    fn touch(&self, path: &Path) {
        let Ok(mut index) = self.index.lock() else {
            return;
        };
        let next = index.seq.wrapping_add(1);
        let tracked = match index.entries.get_mut(path) {
            Some(entry) => {
                entry.seq = next;
                true
            }
            None => false,
        };
        if tracked {
            index.seq = next;
        }
    }

    fn evict_locked(&self, index: &mut CacheIndex, kind: CacheKind, limit: KindLimit) {
        let kind_index = kind.index();
        while (index.totals[kind_index] > limit.max_bytes
            || index.counts[kind_index] > limit.max_entries)
            && index.counts[kind_index] > 1
        {
            let Some(oldest) = index
                .entries
                .iter()
                .filter(|(_, entry)| entry.kind == kind)
                .min_by_key(|(_, entry)| entry.seq)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            match fs::remove_file(&oldest) {
                Ok(()) => {
                    if let Some(entry) = index.entries.remove(&oldest) {
                        let entry_kind = entry.kind.index();
                        index.totals[entry_kind] =
                            index.totals[entry_kind].saturating_sub(entry.len);
                        index.counts[entry_kind] = index.counts[entry_kind].saturating_sub(1);
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        %error,
                        path = %oldest.display(),
                        "could not evict session cache entry"
                    );
                    break;
                }
            }
        }
    }

    fn asset_path(&self, url: &str, variant: AssetVariant) -> PathBuf {
        self.root
            .join("assets")
            .join(key_tagged(variant.cache_tag(), url))
    }

    fn avatar_path(&self, user_id: &str, url: &str) -> PathBuf {
        self.root
            .join("avatars")
            .join(key(&format!("{user_id}\0{url}")))
    }

    fn audio_path(&self, url: &str) -> PathBuf {
        self.root.join("audio").join(key(url))
    }
}

impl Default for SessionCache {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SessionCache {
    fn drop(&mut self) {
        self.close();
    }
}

fn session_base() -> PathBuf {
    base_from_env(std::env::var_os("RESONITEX_SESSION_DIR"))
}

fn base_from_env(override_dir: Option<OsString>) -> PathBuf {
    match override_dir {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => std::env::temp_dir().join("resonitex-session"),
    }
}

struct PendingGuard;

impl PendingGuard {
    fn acquire() -> Self {
        let mut pending = PENDING_CLEANUP
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *pending += 1;
        Self
    }
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let mut pending = PENDING_CLEANUP
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *pending = pending.saturating_sub(1);
        if *pending == 0 {
            CLEANUP_DONE.notify_all();
        }
    }
}

/// Waits for background cache cleanup tasks to finish or for `timeout` to
/// elapse. Returns true when no cleanup work remains pending.
pub(crate) fn wait_for_pending_cleanup(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut pending = PENDING_CLEANUP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    while *pending > 0 {
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        let (guard, result) = CLEANUP_DONE
            .wait_timeout(pending, deadline - now)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending = guard;
        if result.timed_out() && *pending > 0 {
            return false;
        }
    }
    true
}

fn remove_paths(paths: &[PathBuf]) {
    for path in paths {
        if let Err(error) = fs::remove_dir_all(path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(
                    %error,
                    path = %path.display(),
                    "could not remove session cache directory"
                );
            }
        }
    }
}

fn queue_remove_all(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let guard = PendingGuard::acquire();
    let worker_paths = paths.clone();
    let spawned = std::thread::Builder::new()
        .name("resonitex-cache-remove".into())
        .spawn(move || {
            let _guard = guard;
            remove_paths(&worker_paths);
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "could not spawn session cache cleanup thread");
        let _guard = PendingGuard::acquire();
        remove_paths(&paths);
    }
}

fn spawn_cleanup_stale(base: PathBuf) {
    let guard = PendingGuard::acquire();
    let worker_base = base.clone();
    let spawned = std::thread::Builder::new()
        .name("resonitex-cache-stale".into())
        .spawn(move || {
            let _guard = guard;
            let stale = stale_directories(&worker_base);
            remove_paths(&stale);
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "could not spawn stale session cache scan");
        let _guard = PendingGuard::acquire();
        let stale = stale_directories(&base);
        remove_paths(&stale);
    }
}

enum LockState {
    Unlocked,
    Held,
    Unknown,
}

fn lock_state(path: &Path) -> LockState {
    let Ok(file) = OpenOptions::new().read(true).write(true).open(path) else {
        return LockState::Unknown;
    };
    match file.try_lock() {
        Ok(()) => LockState::Unlocked,
        Err(std::fs::TryLockError::WouldBlock) => LockState::Held,
        Err(std::fs::TryLockError::Error(_)) => LockState::Unknown,
    }
}

fn acquire_lock(root: &Path) -> Option<File> {
    let path = root.join("lock");
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = match options.open(&path) {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(
                %error,
                path = %path.display(),
                "could not open session cache lock file"
            );
            return None;
        }
    };
    tighten_private_file(&path);
    match file.try_lock() {
        Ok(()) => Some(file),
        Err(error) => {
            tracing::warn!(
                error = ?error,
                path = %path.display(),
                "could not lock session cache directory"
            );
            None
        }
    }
}

fn stale_directories(base: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(base) else {
        return Vec::new();
    };
    let mut stale = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with("t-") {
            stale.push(path);
            continue;
        }
        let Some(rest) = name.strip_prefix("s-") else {
            continue;
        };
        let pid = rest
            .split('-')
            .next()
            .and_then(|value| value.parse::<u32>().ok());
        let is_stale = match lock_state(&path.join("lock")) {
            LockState::Unlocked => true,
            LockState::Held => false,
            LockState::Unknown => {
                let alive = pid.is_some_and(pid_alive);
                let expired = entry
                    .metadata()
                    .ok()
                    .and_then(|meta| meta.modified().ok())
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > STALE_AGE);
                !alive || expired
            }
        };
        if is_stale {
            stale.push(path);
        }
    }
    stale
}

fn envelope_header(magic: &[u8; 4], data: &[u8]) -> Option<Vec<u8>> {
    let len = u32::try_from(data.len()).ok()?;
    let mut digest = Sha256::new();
    digest.update(data);
    let hash = digest.finalize();
    let mut header = Vec::with_capacity(ENVELOPE_HEADER);
    header.extend_from_slice(magic);
    header.extend_from_slice(&len.to_le_bytes());
    header.extend_from_slice(&hash);
    Some(header)
}

fn decode_envelope(magic: &[u8; 4], bytes: &[u8], max_item_bytes: usize) -> Option<Vec<u8>> {
    if bytes.len() < ENVELOPE_HEADER {
        return None;
    }
    if &bytes[0..4] != magic {
        return None;
    }
    let len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if len > max_item_bytes {
        return None;
    }
    if bytes.len() != ENVELOPE_HEADER.checked_add(len)? {
        return None;
    }
    let expected = &bytes[8..40];
    let payload = &bytes[ENVELOPE_HEADER..];
    let mut digest = Sha256::new();
    digest.update(payload);
    let hash = digest.finalize();
    if hash.as_slice() != expected {
        return None;
    }
    Some(payload.to_vec())
}

fn read_bounded(path: &Path, max_len: u64) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(max_len.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > max_len {
        return None;
    }
    Some(bytes)
}

fn read_envelope(
    path: &Path,
    magic: &[u8; 4],
    max_item_bytes: usize,
    ttl: Option<Duration>,
) -> Option<Vec<u8>> {
    let metadata = fs::metadata(path).ok()?;
    if let Some(ttl) = ttl
        && let Ok(modified) = metadata.modified()
        && modified.elapsed().is_ok_and(|age| age > ttl)
    {
        let _ = remove_file_if_exists(path);
        return None;
    }
    let max_file_len = ENVELOPE_HEADER
        .checked_add(max_item_bytes)?
        .try_into()
        .ok()?;
    if metadata.len() > max_file_len || metadata.len() < ENVELOPE_HEADER as u64 {
        let _ = remove_file_if_exists(path);
        return None;
    }
    let Some(bytes) = read_bounded(path, max_file_len) else {
        let _ = remove_file_if_exists(path);
        return None;
    };
    let decoded = decode_envelope(magic, &bytes, max_item_bytes);
    if decoded.is_none() {
        let _ = remove_file_if_exists(path);
    }
    decoded
}

fn scan_files(root: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            out.extend(scan_files(&path));
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        out.push((path, metadata.len(), modified));
    }
    out
}

fn remove_file_if_exists(path: &Path) -> std::io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn key(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())[..32].to_string()
}

fn key_tagged(tag: &str, input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(tag.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())[..32].to_string()
}

fn expected_rgba_len(width: u32, height: u32) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)
}

fn ensure_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        if !path.is_dir() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(path)?;
        }
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

fn tighten_private_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

fn write_atomic_parts(path: &Path, parts: &[&[u8]]) -> Option<()> {
    let parent = path.parent()?;
    ensure_private_dir(parent).ok()?;
    let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path.file_name()?.to_os_string();
    tmp_name.push(format!(".tmp-{}-{counter}", std::process::id()));
    let tmp = parent.join(tmp_name);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = (|| -> std::io::Result<()> {
        let mut file = options.open(&tmp)?;
        tighten_private_file(&tmp);
        for part in parts {
            file.write_all(part)?;
        }
        file.flush()?;
        Ok(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    Some(())
}

#[cfg(target_os = "linux")]
fn pid_alive(pid: u32) -> bool {
    Path::new("/proc").join(pid.to_string()).exists()
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: the handle is checked for null and closed before returning.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut exit_code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut exit_code) != 0;
        CloseHandle(handle);
        ok && exit_code == STILL_ACTIVE as u32
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 performs only an existence/permission check.
    let result = unsafe { libc::kill(pid, 0) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(not(any(target_os = "linux", windows, unix)))]
fn pid_alive(_pid: u32) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_base(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "resonitex-session-cache-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn finish(base: &Path) {
        let _ = wait_for_pending_cleanup(Duration::from_secs(2));
        let _ = fs::remove_dir_all(base);
    }

    fn one_pixel() -> Bitmap {
        Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap()
    }

    fn two_pixel() -> Bitmap {
        Bitmap::from_rgba(2, 1, vec![0, 255, 0, 255, 0, 0, 255, 255]).unwrap()
    }

    fn tombstone_count(base: &Path) -> usize {
        fs::read_dir(base)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| {
                        entry
                            .file_name()
                            .to_str()
                            .is_some_and(|name| name.starts_with("t-"))
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    fn asset_and_avatar_round_trip_and_cleanup_on_drop() {
        let base = temp_base("roundtrip");
        let cache = SessionCache::new_at(&base);
        let root = cache.root().to_path_buf();
        let bitmap = Bitmap::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
        cache.write_asset(
            "https://example.test/a",
            AssetVariant::Original,
            &bitmap,
            Some((1920, 1080)),
        );
        cache.write_avatar("U-1", "https://example.test/a.png", &bitmap);
        cache.write_audio("https://example.test/sound.ogg", b"audio-bytes");

        let (loaded, dims) = cache
            .read_asset("https://example.test/a", AssetVariant::Original)
            .unwrap();
        assert_eq!(loaded.size(), (2, 1));
        assert_eq!(dims, Some((1920, 1080)));
        assert_eq!(
            cache
                .read_avatar("U-1", "https://example.test/a.png")
                .unwrap()
                .size(),
            (2, 1)
        );
        assert_eq!(
            cache.read_audio("https://example.test/sound.ogg").unwrap(),
            b"audio-bytes"
        );

        drop(cache);
        assert!(
            !root.exists(),
            "session cache directory must not outlive the session"
        );
        finish(&base);
    }

    #[test]
    fn asset_variants_round_trip_and_use_distinct_keys() {
        let base = temp_base("variants");
        let cache = SessionCache::new_at(&base);
        let url = "https://example.test/a";
        let original = one_pixel();
        let cover = two_pixel();
        let contain = Bitmap::from_rgba(3, 1, vec![7; 12]).unwrap();
        cache.write_asset(url, AssetVariant::Original, &original, None);
        cache.write_asset(url, AssetVariant::Cover, &cover, Some((3, 2)));
        cache.write_asset(url, AssetVariant::Contain, &contain, Some((4, 2)));
        assert_ne!(
            cache.asset_path(url, AssetVariant::Original),
            cache.asset_path(url, AssetVariant::Cover)
        );
        assert_ne!(
            cache.asset_path(url, AssetVariant::Cover),
            cache.asset_path(url, AssetVariant::Contain)
        );
        let (loaded, dims) = cache.read_asset(url, AssetVariant::Original).unwrap();
        assert_eq!(loaded, original);
        assert_eq!(dims, None);
        let (loaded, dims) = cache.read_asset(url, AssetVariant::Cover).unwrap();
        assert_eq!(loaded, cover);
        assert_eq!(dims, Some((3, 2)));
        let (loaded, dims) = cache.read_asset(url, AssetVariant::Contain).unwrap();
        assert_eq!(loaded, contain);
        assert_eq!(dims, Some((4, 2)));
        drop(cache);
        finish(&base);
    }

    #[test]
    fn stale_directories_are_cleaned_on_startup() {
        let base = temp_base("stale");
        let stale = base.join("s-4294967290-deadbeef");
        fs::create_dir_all(stale.join("assets")).unwrap();
        fs::write(stale.join("assets/old"), b"old").unwrap();
        let cache = SessionCache::new_at(&base);
        let _ = wait_for_pending_cleanup(Duration::from_secs(2));
        assert!(!stale.exists());
        assert!(cache.root().exists());
        drop(cache);
        finish(&base);
    }

    #[test]
    fn asset_headers_validate_lengths_and_dimensions() {
        let base = temp_base("headers");
        let cache = SessionCache::new_at(&base);
        let bitmap = one_pixel();
        assert_eq!(
            cache.write_asset("compact", AssetVariant::Original, &bitmap, None),
            Some(())
        );
        let path = cache.asset_path("compact", AssetVariant::Original);
        assert_eq!(fs::metadata(&path).unwrap().len(), 17);
        let (loaded, dims) = cache.read_asset("compact", AssetVariant::Original).unwrap();
        assert_eq!(loaded.size(), (1, 1));
        assert_eq!(dims, None);

        let corrupt_path = cache.asset_path("corrupt", AssetVariant::Original);
        fs::write(&corrupt_path, b"NOPE").unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );
        fs::write(&corrupt_path, b"RAS1\0").unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut huge = Vec::new();
        huge.extend_from_slice(ASSET_MAGIC);
        huge.push(0);
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&corrupt_path, huge).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut huge_with_dims = Vec::new();
        huge_with_dims.extend_from_slice(ASSET_MAGIC);
        huge_with_dims.push(1);
        huge_with_dims.extend_from_slice(&1u32.to_le_bytes());
        huge_with_dims.extend_from_slice(&1u32.to_le_bytes());
        huge_with_dims.extend_from_slice(&u32::MAX.to_le_bytes());
        huge_with_dims.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&corrupt_path, huge_with_dims).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        // Expected pixel bytes exceed MAX_SESSION_RGBA_BYTES (16 MiB > 4 MiB).
        let mut oversized = Vec::new();
        oversized.extend_from_slice(ASSET_MAGIC);
        oversized.push(0);
        oversized.extend_from_slice(&2048u32.to_le_bytes());
        oversized.extend_from_slice(&2048u32.to_le_bytes());
        fs::write(&corrupt_path, oversized).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut bad_flag = Vec::new();
        bad_flag.extend_from_slice(ASSET_MAGIC);
        bad_flag.push(2);
        bad_flag.extend_from_slice(&1u32.to_le_bytes());
        bad_flag.extend_from_slice(&1u32.to_le_bytes());
        fs::write(&corrupt_path, bad_flag).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut mismatch = Vec::new();
        mismatch.extend_from_slice(ASSET_MAGIC);
        mismatch.push(0);
        mismatch.extend_from_slice(&1u32.to_le_bytes());
        mismatch.extend_from_slice(&1u32.to_le_bytes());
        mismatch.extend_from_slice(&[0, 0, 0]);
        fs::write(&corrupt_path, mismatch).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut trailing = Vec::new();
        trailing.extend_from_slice(ASSET_MAGIC);
        trailing.push(0);
        trailing.extend_from_slice(&1u32.to_le_bytes());
        trailing.extend_from_slice(&1u32.to_le_bytes());
        trailing.extend_from_slice(&[0; 8]);
        fs::write(&corrupt_path, trailing).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let mut truncated = Vec::new();
        truncated.extend_from_slice(ASSET_MAGIC);
        truncated.push(0);
        truncated.extend_from_slice(&1u32.to_le_bytes());
        truncated.extend_from_slice(&1u32.to_le_bytes());
        fs::write(&corrupt_path, truncated).unwrap();
        assert!(
            cache
                .read_asset("corrupt", AssetVariant::Original)
                .is_none()
        );

        let avatar_path = cache.avatar_path("U-1", "huge");
        let mut huge_avatar = Vec::new();
        huge_avatar.extend_from_slice(AVATAR_MAGIC);
        huge_avatar.extend_from_slice(&u32::MAX.to_le_bytes());
        huge_avatar.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&avatar_path, huge_avatar).unwrap();
        assert!(cache.read_avatar("U-1", "huge").is_none());
        fs::write(&avatar_path, [0u8; 11]).unwrap();
        assert!(cache.read_avatar("U-1", "huge").is_none());

        let mut oversized_avatar = Vec::new();
        oversized_avatar.extend_from_slice(AVATAR_MAGIC);
        oversized_avatar.extend_from_slice(&2048u32.to_le_bytes());
        oversized_avatar.extend_from_slice(&2048u32.to_le_bytes());
        fs::write(&avatar_path, oversized_avatar).unwrap();
        assert!(cache.read_avatar("U-1", "huge").is_none());

        let mut trailing_avatar = Vec::new();
        trailing_avatar.extend_from_slice(AVATAR_MAGIC);
        trailing_avatar.extend_from_slice(&1u32.to_le_bytes());
        trailing_avatar.extend_from_slice(&1u32.to_le_bytes());
        trailing_avatar.extend_from_slice(&[0; 9]);
        fs::write(&avatar_path, trailing_avatar).unwrap();
        assert!(cache.read_avatar("U-1", "huge").is_none());

        drop(cache);
        finish(&base);
    }

    #[test]
    fn cache_limits_evict_oldest_and_reads_refresh_recency() {
        let base = temp_base("limits");
        let cache = SessionCache::new_at_with_limits(&base, 1_000_000, 2);
        assert_eq!(cache.write_audio("a", b"aaa"), Some(()));
        assert_eq!(cache.write_audio("b", b"bbb"), Some(()));
        assert_eq!(cache.write_audio("c", b"ccc"), Some(()));
        assert!(cache.read_audio("a").is_none());
        assert!(cache.read_audio("b").is_some());
        assert!(cache.read_audio("c").is_some());

        // Reading `b` makes it newer than `c`, so writing `d` evicts `c`.
        assert!(cache.read_audio("b").is_some());
        assert_eq!(cache.write_audio("d", b"ddd"), Some(()));
        assert!(cache.read_audio("b").is_some());
        assert!(cache.read_audio("c").is_none());
        assert!(cache.read_audio("d").is_some());

        cache.clear();
        assert!(cache.read_audio("b").is_none());
        assert_eq!(cache.write_audio("b", b"bbb"), None);
        assert!(cache.read_audio("b").is_none());
        drop(cache);
        finish(&base);

        let base = temp_base("limits-bytes");
        let cache = SessionCache::new_at_with_limits(&base, 1, 10);
        assert_eq!(cache.write_audio("a", b"123456"), Some(()));
        assert!(cache.read_audio("a").is_some());
        assert_eq!(cache.write_audio("b", b"abcdef"), Some(()));
        assert!(cache.read_audio("a").is_none());
        assert!(cache.read_audio("b").is_some());
        drop(cache);
        finish(&base);
    }

    #[test]
    fn per_kind_limits_isolate_bytes_and_entry_eviction() {
        let base = temp_base("kind-bytes");
        let cache = SessionCache::new_at_with_kind_limits(
            &base,
            [
                KindLimit::new(40, 10),   // assets: two ~17-byte 1x1 entries
                KindLimit::new(1024, 10), // avatars
                KindLimit::new(1024, 10), // audio
            ],
        );
        let one = one_pixel(); // 4 bytes
        assert_eq!(
            cache.write_asset("a", AssetVariant::Original, &one, None),
            Some(())
        );
        assert_eq!(
            cache.write_asset("b", AssetVariant::Original, &one, None),
            Some(())
        );
        cache.write_avatar("U-1", "avatar-1", &two_pixel());
        cache.write_audio("s-1", b"audio-bytes");
        assert_eq!(
            cache.write_asset("c", AssetVariant::Original, &one, None),
            Some(())
        );
        assert!(cache.read_asset("a", AssetVariant::Original).is_none());
        assert!(cache.read_asset("b", AssetVariant::Original).is_some());
        assert!(cache.read_asset("c", AssetVariant::Original).is_some());
        assert!(cache.read_avatar("U-1", "avatar-1").is_some());
        assert!(cache.read_audio("s-1").is_some());
        drop(cache);
        finish(&base);

        let base = temp_base("kind-entries");
        let cache = SessionCache::new_at_with_kind_limits(
            &base,
            [
                KindLimit::new(1024 * 1024, 2),
                KindLimit::new(1024 * 1024, 2),
                KindLimit::new(1024 * 1024, 2),
            ],
        );
        for url in ["a", "b", "c"] {
            cache.write_asset(url, AssetVariant::Original, &one, None);
        }
        assert!(cache.read_asset("a", AssetVariant::Original).is_none());
        assert!(cache.read_asset("b", AssetVariant::Original).is_some());
        assert!(cache.read_asset("c", AssetVariant::Original).is_some());
        for id in ["U-1", "U-2", "U-3"] {
            cache.write_avatar(id, "avatar", &two_pixel());
        }
        assert!(cache.read_avatar("U-1", "avatar").is_none());
        assert!(cache.read_avatar("U-2", "avatar").is_some());
        assert!(cache.read_avatar("U-3", "avatar").is_some());
        // Asset entries were not evicted by avatar churn.
        assert!(cache.read_asset("b", AssetVariant::Original).is_some());
        assert!(cache.read_asset("c", AssetVariant::Original).is_some());
        for url in ["s-1", "s-2", "s-3"] {
            cache.write_audio(url, b"audio");
        }
        assert!(cache.read_audio("s-1").is_none());
        assert!(cache.read_audio("s-2").is_some());
        assert!(cache.read_audio("s-3").is_some());
        assert!(cache.read_avatar("U-2", "avatar").is_some());
        assert!(cache.read_avatar("U-3", "avatar").is_some());
        drop(cache);
        finish(&base);
    }

    #[test]
    fn close_removes_root_and_tombstones() {
        let base = temp_base("close");
        let cache = SessionCache::new_at(&base);
        let root = cache.root().to_path_buf();
        assert_eq!(cache.write_audio("x", b"data"), Some(()));
        cache.write_asset("page", AssetVariant::Original, &one_pixel(), None);
        cache.clear();
        cache.clear();
        assert!(
            !root.exists(),
            "closed cache root must disappear immediately"
        );
        assert!(cache.read_audio("x").is_none());
        assert_eq!(cache.write_audio("x", b"data"), None);
        assert!(cache.read_asset("page", AssetVariant::Original).is_none());
        assert!(wait_for_pending_cleanup(Duration::from_secs(2)));
        assert_eq!(tombstone_count(&base), 0);
        assert!(base.exists());
        drop(cache);
        finish(&base);
    }

    #[test]
    fn drop_removes_root_immediately_and_leaves_no_tombstones() {
        let base = temp_base("drop-clean");
        let cache = SessionCache::new_at(&base);
        let root = cache.root().to_path_buf();
        assert_eq!(cache.write_audio("x", b"data"), Some(()));
        drop(cache);
        assert!(!root.exists());
        assert!(wait_for_pending_cleanup(Duration::from_secs(2)));
        assert_eq!(tombstone_count(&base), 0);
        assert!(base.exists());
        finish(&base);
    }

    #[test]
    fn lock_ownership_controls_stale_detection() {
        let base = temp_base("locks");
        let current = std::process::id();

        let unlocked = base.join(format!("s-{current}-live"));
        fs::create_dir_all(&unlocked).unwrap();
        fs::write(unlocked.join("lock"), b"").unwrap();
        assert!(stale_directories(&base).contains(&unlocked));

        let held = base.join("s-4294967295-dead");
        fs::create_dir_all(&held).unwrap();
        let lock_path = held.join("lock");
        fs::write(&lock_path, b"").unwrap();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        file.try_lock().unwrap();
        assert!(!stale_directories(&base).contains(&held));
        drop(file);
        assert!(stale_directories(&base).contains(&held));

        let missing = base.join("s-4294967295-nolock");
        fs::create_dir_all(&missing).unwrap();
        assert!(stale_directories(&base).contains(&missing));

        let tombstone = base.join("t-old");
        fs::create_dir_all(&tombstone).unwrap();
        assert!(stale_directories(&base).contains(&tombstone));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn environment_override_and_default_base_are_respected() {
        assert_eq!(
            base_from_env(None),
            std::env::temp_dir().join("resonitex-session")
        );
        assert_eq!(
            base_from_env(Some(OsString::new())),
            std::env::temp_dir().join("resonitex-session")
        );
        let override_dir = PathBuf::from("/custom/session-dir");
        assert_eq!(
            base_from_env(Some(override_dir.clone().into_os_string())),
            override_dir
        );

        let base = temp_base("override");
        let previous = std::env::var_os("RESONITEX_SESSION_DIR");
        // SAFETY: this unit test temporarily mutates a process environment
        // variable and restores it before doing filesystem cleanup.
        unsafe {
            std::env::set_var("RESONITEX_SESSION_DIR", &base);
        }
        let cache = SessionCache::new();
        // SAFETY: restores the previous environment value immediately.
        unsafe {
            match previous {
                Some(value) => std::env::set_var("RESONITEX_SESSION_DIR", value),
                None => std::env::remove_var("RESONITEX_SESSION_DIR"),
            }
        }
        assert!(cache.root().starts_with(&base));
        assert_eq!(
            cache
                .root()
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .split('-')
                .next(),
            Some("s")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&base), 0o700);
            assert_eq!(mode(cache.root()), 0o700);
            assert_eq!(mode(&cache.root().join("assets")), 0o700);
            assert_eq!(mode(&cache.root().join("lock")), 0o600);
        }
        drop(cache);
        finish(&base);
    }

    #[cfg(unix)]
    #[test]
    fn unix_permissions_are_private() {
        use std::os::unix::fs::PermissionsExt;

        let base = temp_base("permissions");
        let cache = SessionCache::new_at(&base);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&base), 0o700);
        assert_eq!(mode(cache.root()), 0o700);
        assert_eq!(mode(&cache.root().join("assets")), 0o700);
        assert_eq!(mode(&cache.root().join("avatars")), 0o700);
        assert_eq!(mode(&cache.root().join("audio")), 0o700);
        assert_eq!(mode(&cache.root().join("lock")), 0o600);

        cache.write_audio("audio", b"bytes");
        cache.write_asset("asset", AssetVariant::Original, &one_pixel(), Some((1, 1)));
        cache.write_avatar("U-1", "avatar", &one_pixel());
        assert_eq!(mode(&cache.audio_path("audio")), 0o600);
        assert_eq!(
            mode(&cache.asset_path("asset", AssetVariant::Original)),
            0o600
        );
        assert_eq!(mode(&cache.avatar_path("U-1", "avatar")), 0o600);

        drop(cache);
        finish(&base);
    }

    #[test]
    fn temp_spill_roundtrip_namespaces_hashes_and_clear() {
        let base = temp_base("temp-roundtrip");
        let cache = SessionCache::new_at(&base);
        let payload = b"page spill \x00\x01 payload";
        assert_eq!(
            cache.write_temp("inventory:user\0U-1", "grid:page=1", payload),
            Some(())
        );
        assert!(cache.has_temp("inventory:user\0U-1", "grid:page=1"));
        assert_eq!(
            cache
                .read_temp("inventory:user\0U-1", "grid:page=1")
                .as_deref(),
            Some(payload.as_slice())
        );
        assert!(!cache.has_temp("other-namespace", "grid:page=1"));
        assert!(cache.read_temp("other-namespace", "grid:page=1").is_none());

        // Hashed paths must not expose raw namespace or key strings.
        let path = cache.temp_path("inventory:user\0U-1", "grid:page=1");
        let rendered = path.to_string_lossy();
        assert!(!rendered.contains("inventory"));
        assert!(!rendered.contains("grid"));
        assert!(path.starts_with(cache.root().join("pages")));

        assert_eq!(
            cache.write_temp("other-namespace", "grid:page=1", b"other"),
            Some(())
        );
        cache.clear_namespace("inventory:user\0U-1");
        assert!(!cache.has_temp("inventory:user\0U-1", "grid:page=1"));
        assert!(
            cache
                .read_temp("inventory:user\0U-1", "grid:page=1")
                .is_none()
        );
        assert_eq!(
            cache.read_temp("other-namespace", "grid:page=1").as_deref(),
            Some(b"other".as_slice()),
            "clearing one namespace must keep other namespaces"
        );
        assert!(
            cache.root().exists(),
            "clear_namespace must not close the cache"
        );

        cache.remove_temp("other-namespace", "grid:page=1");
        assert!(!cache.has_temp("other-namespace", "grid:page=1"));
        assert_eq!(
            cache.write_temp("other-namespace", "grid:page=1", b"again"),
            Some(())
        );
        drop(cache);
        finish(&base);
    }

    #[test]
    fn temp_spill_ttl_expires_on_read_and_removes_file() {
        let base = temp_base("temp-ttl");
        let policy = PagePolicy {
            max_bytes: 1024 * 1024,
            max_entries: 64,
            max_item_bytes: 4096,
            ttl: Duration::from_millis(80),
        };
        let cache = SessionCache::new_at_internal(&base, PRODUCTION_LIMITS, policy);
        assert_eq!(cache.write_temp("page", "key", b"expiring"), Some(()));
        let path = cache.temp_path("page", "key");
        assert!(cache.has_temp("page", "key"));
        std::thread::sleep(Duration::from_millis(120));
        assert!(cache.read_temp("page", "key").is_none());
        assert!(!path.exists(), "expired spill file must be removed on read");
        assert!(!cache.has_temp("page", "key"));

        assert_eq!(cache.write_temp("page", "key2", b"expiring"), Some(()));
        let path2 = cache.temp_path("page", "key2");
        std::thread::sleep(Duration::from_millis(120));
        assert!(!cache.has_temp("page", "key2"));
        assert!(
            !path2.exists(),
            "expired spill file must be removed on has_temp"
        );
        drop(cache);
        finish(&base);
    }

    #[test]
    fn temp_spill_rejects_oversized_corrupt_and_enforces_budget() {
        let base = temp_base("temp-limits");
        let policy = PagePolicy {
            max_bytes: 120,
            max_entries: 3,
            max_item_bytes: 48,
            ttl: PAGE_SPILL_TTL,
        };
        let cache = SessionCache::new_at_internal(&base, PRODUCTION_LIMITS, policy);
        // Envelope adds 40 bytes, so 48 bytes payload is 88 bytes total.
        assert_eq!(cache.write_temp("ns", "a", &[1u8; 48]), Some(()));
        assert_eq!(
            cache.write_temp("ns", "oversized", &[2u8; 49]),
            None,
            "oversized payload must be rejected"
        );
        assert!(!cache.has_temp("ns", "oversized"));
        // A second entry exceeds the 120-byte budget and evicts the oldest.
        assert_eq!(cache.write_temp("ns", "b", &[3u8; 48]), Some(()));
        assert!(!cache.has_temp("ns", "a"));
        assert!(cache.has_temp("ns", "b"));

        // Corrupt magic/checksum and truncation are rejected and removed.
        let path = cache.temp_path("ns", "b");
        let mut corrupt = fs::read(&path).unwrap();
        corrupt[0] ^= 0xff;
        fs::write(&path, &corrupt).unwrap();
        assert!(cache.read_temp("ns", "b").is_none());
        assert!(!path.exists());

        assert_eq!(cache.write_temp("ns", "c", b"checksum"), Some(()));
        let path = cache.temp_path("ns", "c");
        let mut corrupt = fs::read(&path).unwrap();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0x55;
        fs::write(&path, &corrupt).unwrap();
        assert!(cache.read_temp("ns", "c").is_none());

        assert_eq!(cache.write_temp("ns", "d", b"truncated"), Some(()));
        let path = cache.temp_path("ns", "d");
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() - 2]).unwrap();
        assert!(cache.read_temp("ns", "d").is_none());

        // Entry cap eviction.
        let base2 = temp_base("temp-entries");
        let policy = PagePolicy {
            max_bytes: 4096,
            max_entries: 2,
            max_item_bytes: 128,
            ttl: PAGE_SPILL_TTL,
        };
        let cache2 = SessionCache::new_at_internal(&base2, PRODUCTION_LIMITS, policy);
        assert_eq!(cache2.write_temp("ns", "one", b"1"), Some(()));
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(cache2.write_temp("ns", "two", b"2"), Some(()));
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(cache2.write_temp("ns", "three", b"3"), Some(()));
        assert!(!cache2.has_temp("ns", "one"));
        assert!(cache2.has_temp("ns", "two"));
        assert!(cache2.has_temp("ns", "three"));
        drop(cache2);
        drop(cache);
        finish(&base);
        finish(&base2);
    }

    #[test]
    fn private_state_roundtrip_validates_bounds_and_drop_removes_state() {
        let base = temp_base("private-state");
        let cache = SessionCache::new_at(&base);
        let payload = b"drafts: {}\n";
        assert_eq!(cache.write_private_state("drafts", payload), Some(()));
        assert_eq!(
            cache.read_private_state("drafts").as_deref(),
            Some(payload.as_slice())
        );
        let path = cache.state_path("drafts");
        assert!(path.starts_with(cache.root().join("state")));
        assert!(!path.to_string_lossy().contains("drafts"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            let dir_mode = fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir_mode, 0o700);
        }

        assert_eq!(
            cache.write_private_state("too-big", &vec![0u8; PRIVATE_STATE_MAX_BYTES + 1]),
            None
        );
        assert!(cache.read_private_state("too-big").is_none());

        // Corrupt/truncated state is rejected.
        let mut bytes = fs::read(&path).unwrap();
        bytes[45] ^= 0x33;
        fs::write(&path, &bytes).unwrap();
        assert!(cache.read_private_state("drafts").is_none());

        assert_eq!(cache.write_private_state("drafts", payload), Some(()));
        cache.remove_private_state("drafts");
        assert!(cache.read_private_state("drafts").is_none());
        assert_eq!(cache.write_private_state("drafts", payload), Some(()));
        cache.clear_private_state();
        assert!(cache.read_private_state("drafts").is_none());
        drop(cache);
        finish(&base);
    }
}
