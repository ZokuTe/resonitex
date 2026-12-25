//! Session-scoped disk spill for decoded media caches.
//!
//! Decoded bitmaps can grow to hundreds of megabytes over a long browsing
//! session. When a page becomes inactive or the window is hidden, the UI drops
//! its in-memory copies; assets are written here as they are decoded and read
//! back in a background worker the next time they are displayed. The directory
//! lives for one process session only: stale directories from crashed runs are
//! removed on startup and the active directory is removed when the process
//! exits.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use cpui::Bitmap;
use sha2::{Digest, Sha256};

const ASSET_MAGIC: &[u8; 4] = b"RAS1";
const AVATAR_MAGIC: &[u8; 4] = b"RAV1";
const STALE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const DEFAULT_MAX_CACHE_BYTES: u64 = 256 * 1024 * 1024;
const DEFAULT_MAX_CACHE_ENTRIES: usize = 4096;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static PENDING_CLEANUP: Mutex<usize> = Mutex::new(0);
static CLEANUP_DONE: Condvar = Condvar::new();

#[derive(Default)]
struct CacheIndex {
    seq: u64,
    total_bytes: u64,
    entries: HashMap<PathBuf, (u64, u64)>,
}

pub struct SessionCache {
    base: PathBuf,
    root: PathBuf,
    lock: Mutex<Option<File>>,
    closed: RwLock<bool>,
    index: Mutex<CacheIndex>,
    max_bytes: u64,
    max_entries: usize,
}

impl SessionCache {
    /// Creates a fresh directory under the app cache directory and removes
    /// leftovers from earlier sessions.
    pub fn new() -> Self {
        Self::new_at(&crate::mods::cache_dir().join("session"))
    }

    pub fn new_at(base: &Path) -> Self {
        Self::new_at_with_limits(base, DEFAULT_MAX_CACHE_BYTES, DEFAULT_MAX_CACHE_ENTRIES)
    }

    pub(crate) fn new_at_with_limits(base: &Path, max_bytes: u64, max_entries: usize) -> Self {
        let _ = ensure_private_dir(base);
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let root = base.join(format!("s-{}-{}", std::process::id(), &nonce[..12]));
        for dir in [
            &root,
            &root.join("assets"),
            &root.join("avatars"),
            &root.join("audio"),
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
            max_bytes,
            max_entries,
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
            index.total_bytes = 0;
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

    pub fn write_asset(&self, url: &str, bitmap: &Bitmap, dims: Option<(u32, u32)>) -> Option<()> {
        let (width, height) = bitmap.size();
        let rgba = bitmap.rgba();
        let mut bytes = Vec::with_capacity(25 + rgba.len());
        bytes.extend_from_slice(ASSET_MAGIC);
        match dims {
            Some((w, h)) => {
                bytes.push(1);
                bytes.extend_from_slice(&w.to_le_bytes());
                bytes.extend_from_slice(&h.to_le_bytes());
            }
            None => bytes.push(0),
        }
        bytes.extend_from_slice(&width.to_le_bytes());
        bytes.extend_from_slice(&height.to_le_bytes());
        bytes.extend_from_slice(rgba);
        let path = self.asset_path(url);
        self.write_tracked(&path, &bytes)
    }

    pub fn read_asset(&self, url: &str) -> Option<(Bitmap, Option<(u32, u32)>)> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.asset_path(url);
        let bytes = fs::read(&path).ok()?;
        if bytes.len() < 13 || &bytes[..4] != ASSET_MAGIC {
            return None;
        }
        let has_dims = bytes[4] != 0;
        let mut cursor = 5;
        let dims = if has_dims {
            let w = read_u32(&bytes, &mut cursor)?;
            let h = read_u32(&bytes, &mut cursor)?;
            Some((w, h))
        } else {
            None
        };
        let width = read_u32(&bytes, &mut cursor)?;
        let height = read_u32(&bytes, &mut cursor)?;
        let expected = expected_rgba_len(width, height)?;
        let end = cursor.checked_add(expected)?;
        if bytes.len() != end {
            return None;
        }
        let bitmap = Bitmap::from_rgba(width, height, bytes[cursor..].to_vec())?;
        self.touch(&path);
        drop(closed);
        Some((bitmap, dims))
    }

    pub fn write_avatar(&self, user_id: &str, url: &str, bitmap: &Bitmap) -> Option<()> {
        let (width, height) = bitmap.size();
        let rgba = bitmap.rgba();
        let mut bytes = Vec::with_capacity(12 + rgba.len());
        bytes.extend_from_slice(AVATAR_MAGIC);
        bytes.extend_from_slice(&width.to_le_bytes());
        bytes.extend_from_slice(&height.to_le_bytes());
        bytes.extend_from_slice(rgba);
        let path = self.avatar_path(user_id, url);
        self.write_tracked(&path, &bytes)
    }

    pub fn read_avatar(&self, user_id: &str, url: &str) -> Option<Bitmap> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        let path = self.avatar_path(user_id, url);
        let bytes = fs::read(&path).ok()?;
        if bytes.len() < 12 || &bytes[..4] != AVATAR_MAGIC {
            return None;
        }
        let mut cursor = 4;
        let width = read_u32(&bytes, &mut cursor)?;
        let height = read_u32(&bytes, &mut cursor)?;
        let expected = expected_rgba_len(width, height)?;
        let end = cursor.checked_add(expected)?;
        if bytes.len() != end {
            return None;
        }
        let bitmap = Bitmap::from_rgba(width, height, bytes[cursor..].to_vec())?;
        self.touch(&path);
        drop(closed);
        Some(bitmap)
    }

    pub fn write_audio(&self, url: &str, bytes: &[u8]) -> Option<()> {
        let path = self.audio_path(url);
        self.write_tracked(&path, bytes)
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

    fn write_tracked(&self, path: &Path, bytes: &[u8]) -> Option<()> {
        let closed = self.closed.read().ok()?;
        if *closed {
            return None;
        }
        write_atomic(path, bytes)?;
        self.record_write(path, bytes.len() as u64);
        drop(closed);
        Some(())
    }

    fn record_write(&self, path: &Path, len: u64) {
        let Ok(mut index) = self.index.lock() else {
            return;
        };
        index.seq = index.seq.wrapping_add(1);
        let seq = index.seq;
        if let Some((old_len, _)) = index.entries.insert(path.to_path_buf(), (len, seq)) {
            index.total_bytes = index.total_bytes.saturating_sub(old_len);
        }
        index.total_bytes = index.total_bytes.saturating_add(len);
        self.evict_locked(&mut index);
    }

    fn touch(&self, path: &Path) {
        let Ok(mut index) = self.index.lock() else {
            return;
        };
        let next = index.seq.wrapping_add(1);
        let tracked = match index.entries.get_mut(path) {
            Some(entry) => {
                entry.1 = next;
                true
            }
            None => false,
        };
        if tracked {
            index.seq = next;
        }
    }

    fn evict_locked(&self, index: &mut CacheIndex) {
        while (index.total_bytes > self.max_bytes || index.entries.len() > self.max_entries)
            && index.entries.len() > 1
        {
            let Some(oldest) = index
                .entries
                .iter()
                .min_by_key(|(_, (_, seq))| *seq)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            match fs::remove_file(&oldest) {
                Ok(()) => {
                    if let Some((len, _)) = index.entries.remove(&oldest) {
                        index.total_bytes = index.total_bytes.saturating_sub(len);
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

    fn asset_path(&self, url: &str) -> PathBuf {
        self.root.join("assets").join(key(url))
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

fn key(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())[..32].to_string()
}

fn expected_rgba_len(width: u32, height: u32) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let end = cursor.checked_add(4)?;
    let slice = bytes.get(*cursor..end)?;
    *cursor = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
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

fn write_atomic(path: &Path, bytes: &[u8]) -> Option<()> {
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
        file.write_all(bytes)?;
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
        cache.write_asset("https://example.test/a", &bitmap, Some((1920, 1080)));
        cache.write_avatar("U-1", "https://example.test/a.png", &bitmap);
        cache.write_audio("https://example.test/sound.ogg", b"audio-bytes");

        let (loaded, dims) = cache.read_asset("https://example.test/a").unwrap();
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
        assert_eq!(cache.write_asset("compact", &bitmap, None), Some(()));
        let path = cache.asset_path("compact");
        assert_eq!(fs::metadata(&path).unwrap().len(), 17);
        let (loaded, dims) = cache.read_asset("compact").unwrap();
        assert_eq!(loaded.size(), (1, 1));
        assert_eq!(dims, None);

        let corrupt_path = cache.asset_path("corrupt");
        fs::write(&corrupt_path, b"NOPE").unwrap();
        assert!(cache.read_asset("corrupt").is_none());
        fs::write(&corrupt_path, b"RAS1\0").unwrap();
        assert!(cache.read_asset("corrupt").is_none());

        let mut huge = Vec::new();
        huge.extend_from_slice(ASSET_MAGIC);
        huge.push(0);
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&corrupt_path, huge).unwrap();
        assert!(cache.read_asset("corrupt").is_none());

        let mut huge_with_dims = Vec::new();
        huge_with_dims.extend_from_slice(ASSET_MAGIC);
        huge_with_dims.push(1);
        huge_with_dims.extend_from_slice(&1u32.to_le_bytes());
        huge_with_dims.extend_from_slice(&1u32.to_le_bytes());
        huge_with_dims.extend_from_slice(&u32::MAX.to_le_bytes());
        huge_with_dims.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&corrupt_path, huge_with_dims).unwrap();
        assert!(cache.read_asset("corrupt").is_none());

        let mut mismatch = Vec::new();
        mismatch.extend_from_slice(ASSET_MAGIC);
        mismatch.push(0);
        mismatch.extend_from_slice(&1u32.to_le_bytes());
        mismatch.extend_from_slice(&1u32.to_le_bytes());
        mismatch.extend_from_slice(&[0, 0, 0]);
        fs::write(&corrupt_path, mismatch).unwrap();
        assert!(cache.read_asset("corrupt").is_none());

        let avatar_path = cache.avatar_path("U-1", "huge");
        let mut huge_avatar = Vec::new();
        huge_avatar.extend_from_slice(AVATAR_MAGIC);
        huge_avatar.extend_from_slice(&u32::MAX.to_le_bytes());
        huge_avatar.extend_from_slice(&u32::MAX.to_le_bytes());
        fs::write(&avatar_path, huge_avatar).unwrap();
        assert!(cache.read_avatar("U-1", "huge").is_none());
        fs::write(&avatar_path, [0u8; 11]).unwrap();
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
    fn close_removes_root_and_tombstones() {
        let base = temp_base("close");
        let cache = SessionCache::new_at(&base);
        let root = cache.root().to_path_buf();
        assert_eq!(cache.write_audio("x", b"data"), Some(()));
        cache.write_asset("page", &one_pixel(), None);
        cache.clear();
        cache.clear();
        assert!(
            !root.exists(),
            "closed cache root must disappear immediately"
        );
        assert!(cache.read_audio("x").is_none());
        assert_eq!(cache.write_audio("x", b"data"), None);
        assert!(cache.read_asset("page").is_none());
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
        cache.write_asset("asset", &one_pixel(), Some((1, 1)));
        cache.write_avatar("U-1", "avatar", &one_pixel());
        assert_eq!(mode(&cache.audio_path("audio")), 0o600);
        assert_eq!(mode(&cache.asset_path("asset")), 0o600);
        assert_eq!(mode(&cache.avatar_path("U-1", "avatar")), 0o600);

        drop(cache);
        finish(&base);
    }
}
