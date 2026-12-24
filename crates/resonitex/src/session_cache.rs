//! Session-scoped disk spill for decoded media caches.
//!
//! Decoded bitmaps can grow to hundreds of megabytes over a long browsing
//! session. When a page becomes inactive or the window is hidden, the UI drops
//! its in-memory copies; assets are written here as they are decoded and read
//! back in a background worker the next time they are displayed. The directory
//! lives for one process session only: stale directories from crashed runs are
//! removed on startup and the active directory is removed when the process
//! exits.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use cpui::Bitmap;
use sha2::{Digest, Sha256};

const ASSET_MAGIC: &[u8; 4] = b"RAS1";
const AVATAR_MAGIC: &[u8; 4] = b"RAV1";
const STALE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct SessionCache {
    root: PathBuf,
}

impl SessionCache {
    /// Creates a fresh directory under the app cache directory and removes
    /// leftovers from earlier sessions.
    pub fn new() -> Self {
        Self::new_at(&crate::mods::cache_dir().join("session"))
    }

    pub fn new_at(base: &Path) -> Self {
        cleanup_stale(base);
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let root = base.join(format!("s-{}-{}", std::process::id(), &nonce[..12]));
        let _ = fs::create_dir_all(root.join("assets"));
        let _ = fs::create_dir_all(root.join("avatars"));
        let _ = fs::create_dir_all(root.join("audio"));
        Self { root }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Removes the session directory immediately, e.g. when the app is about
    /// to quit while background workers still hold an `Arc` to this cache.
    pub fn clear(&self) {
        let _ = fs::remove_dir_all(&self.root);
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
        write_atomic(&self.asset_path(url), &bytes)
    }

    pub fn read_asset(&self, url: &str) -> Option<(Bitmap, Option<(u32, u32)>)> {
        let bytes = fs::read(self.asset_path(url)).ok()?;
        if bytes.len() < 21 || &bytes[..4] != ASSET_MAGIC {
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
        let expected = width as usize * height as usize * 4;
        if bytes.len() != cursor + expected {
            return None;
        }
        let bitmap = Bitmap::from_rgba(width, height, bytes[cursor..].to_vec())?;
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
        write_atomic(&self.avatar_path(user_id, url), &bytes)
    }

    pub fn read_avatar(&self, user_id: &str, url: &str) -> Option<Bitmap> {
        let bytes = fs::read(self.avatar_path(user_id, url)).ok()?;
        if bytes.len() < 12 || &bytes[..4] != AVATAR_MAGIC {
            return None;
        }
        let mut cursor = 4;
        let width = read_u32(&bytes, &mut cursor)?;
        let height = read_u32(&bytes, &mut cursor)?;
        let expected = width as usize * height as usize * 4;
        if bytes.len() != cursor + expected {
            return None;
        }
        Bitmap::from_rgba(width, height, bytes[cursor..].to_vec())
    }

    pub fn write_audio(&self, url: &str, bytes: &[u8]) -> Option<()> {
        write_atomic(&self.audio_path(url), bytes)
    }

    pub fn read_audio(&self, url: &str) -> Option<Vec<u8>> {
        fs::read(self.audio_path(url)).ok()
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
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn key(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())[..32].to_string()
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let end = cursor.checked_add(4)?;
    let slice = bytes.get(*cursor..end)?;
    *cursor = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Option<()> {
    let parent = path.parent()?;
    fs::create_dir_all(parent).ok()?;
    let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path.file_name()?.to_os_string();
    tmp_name.push(format!(".tmp-{}-{counter}", std::process::id()));
    let tmp = parent.join(tmp_name);
    if fs::write(&tmp, bytes).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return None;
    }
    Some(())
}

fn cleanup_stale(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(pid) = name
            .strip_prefix("s-")
            .and_then(|rest| rest.split('-').next())
            .and_then(|value| value.parse::<u32>().ok())
        else {
            continue;
        };
        let alive = pid_alive(pid);
        let expired = entry
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > STALE_AGE);
        if !alive || expired {
            let _ = fs::remove_dir_all(path);
        }
    }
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
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn stale_directories_are_cleaned_on_startup() {
        let base = temp_base("stale");
        let stale = base.join("s-4294967290-deadbeef");
        fs::create_dir_all(stale.join("assets")).unwrap();
        fs::write(stale.join("assets/old"), b"old").unwrap();
        let cache = SessionCache::new_at(&base);
        assert!(!stale.exists());
        assert!(cache.root().exists());
        drop(cache);
        let _ = fs::remove_dir_all(&base);
    }
}
