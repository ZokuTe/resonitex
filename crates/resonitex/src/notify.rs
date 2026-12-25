//! Desktop notifications through the freedesktop notification daemon.
//!
//! `notify-rust` talks to D-Bus synchronously. Sending from a small, lazily
//! started worker pool keeps a slow or missing daemon from blocking rendering,
//! and serialising `.show()` calls avoids racing two shows in the same client.
//!
//! Message notifications are grouped per contact, carry the contact avatar
//! when it has already been cached (misses are prefetched in the background),
//! and send [`UiEvent::NotificationClicked`] back to the UI when the body is
//! activated.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use notify_rust::{Notification, NotificationResponse, Timeout, Urgency};

use crate::state::UiEvent;

const MAX_IN_FLIGHT: usize = 4;
const MAX_AVATAR_BYTES: u64 = 4 * 1024 * 1024;
const AVATAR_QUEUE_SIZE: usize = 32;
const AVATAR_FAILED_TTL: Duration = Duration::from_secs(5 * 60);
const AVATAR_FAILED_CAP: usize = 256;
const AVATAR_PRUNE_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const AVATAR_TEMP_PRUNE_AGE: Duration = Duration::from_secs(60 * 60);
const AVATAR_MAX_SIDE: u32 = 4096;
const AVATAR_MAX_ALLOC: u64 = 64 * 1024 * 1024;
static AVATAR_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Debug)]
struct Request {
    summary: String,
    body: String,
    urgency: Urgency,
    peer_id: Option<String>,
    avatar_url: Option<String>,
}

pub struct Notifier {
    events: async_channel::Sender<UiEvent>,
    avatars: Arc<AvatarCache>,
    show_lock: Arc<Mutex<()>>,
    tx: Mutex<Option<Sender<Request>>>,
}

impl Notifier {
    /// Creates a notifier without starting any background threads. The worker
    /// pool is spawned on the first request that needs delivering.
    pub fn new(events: async_channel::Sender<UiEvent>) -> Self {
        Self {
            events,
            avatars: Arc::new(AvatarCache::new()),
            show_lock: Arc::new(Mutex::new(())),
            tx: Mutex::new(None),
        }
    }

    /// Queue a notification. This never blocks the caller and silently drops
    /// the request if the workers are unavailable.
    pub fn send(&self, summary: impl Into<String>, body: impl Into<String>, urgency: Urgency) {
        self.send_request(summary, body, urgency, None, None);
    }

    pub fn send_message(
        &self,
        summary: impl Into<String>,
        body: impl Into<String>,
        peer_id: impl Into<String>,
        avatar_url: Option<String>,
        urgency: Urgency,
    ) {
        self.send_request(summary, body, urgency, Some(peer_id.into()), avatar_url);
    }

    fn send_request(
        &self,
        summary: impl Into<String>,
        body: impl Into<String>,
        urgency: Urgency,
        peer_id: Option<String>,
        avatar_url: Option<String>,
    ) {
        let summary = summary.into();
        let body = body.into();
        if summary.trim().is_empty() {
            return;
        }
        let Some(tx) = self.ensure_pool() else {
            return;
        };
        let request = Request {
            summary,
            body,
            urgency,
            peer_id,
            avatar_url,
        };
        if let Err(error) = tx.send(request) {
            tracing::warn!(%error, "could not queue the desktop notification");
        }
    }

    fn ensure_pool(&self) -> Option<Sender<Request>> {
        let mut guard = lock(&self.tx);
        if let Some(tx) = guard.as_ref() {
            return Some(tx.clone());
        }
        let (tx, rx) = mpsc::channel::<Request>();
        let rx = Arc::new(Mutex::new(rx));
        let mut started = 0usize;
        for index in 0..MAX_IN_FLIGHT {
            let rx = rx.clone();
            let events = self.events.clone();
            let show_lock = self.show_lock.clone();
            let avatars = self.avatars.clone();
            let spawned = thread::Builder::new()
                .name(format!("resonitex-notifications-{index}"))
                .stack_size(512 * 1024)
                .spawn(move || worker_loop(rx, events, show_lock, avatars));
            match spawned {
                Ok(_) => started += 1,
                Err(error) => {
                    tracing::warn!(%error, worker = index, "could not start notification worker");
                }
            }
        }
        if started == 0 {
            tracing::error!("could not start any notification workers");
            return None;
        }
        *guard = Some(tx.clone());
        Some(tx)
    }

    pub fn send_normal(&self, summary: impl Into<String>, body: impl Into<String>) {
        self.send(summary, body, Urgency::Normal);
    }
}

fn worker_loop(
    rx: Arc<Mutex<Receiver<Request>>>,
    events: async_channel::Sender<UiEvent>,
    show_lock: Arc<Mutex<()>>,
    avatars: Arc<AvatarCache>,
) {
    loop {
        let request = {
            let guard = lock(&rx);
            guard.recv()
        };
        let Ok(request) = request else {
            break;
        };
        show_one(request, &events, &show_lock, &avatars);
    }
}

fn show_one(
    request: Request,
    events: &async_channel::Sender<UiEvent>,
    show_lock: &Mutex<()>,
    avatars: &AvatarCache,
) {
    let mut notification = Notification::new();
    notification
        .appname("Resonitex")
        .summary(&request.summary)
        .body(&request.body)
        .urgency(request.urgency)
        .timeout(Timeout::Milliseconds(if request.urgency == Urgency::Low {
            4500
        } else {
            6500
        }));
    if let Some(peer_id) = &request.peer_id {
        notification
            .id(stable_id(peer_id))
            .action("default", "Open");
    }
    let missed_avatar = match request.avatar_url.as_deref() {
        Some(url) => match avatars.cached_path(url) {
            Some(path) => {
                notification.image_path(&path.to_string_lossy());
                None
            }
            None => Some(url.to_string()),
        },
        None => None,
    };
    let shown = {
        let _guard = lock(show_lock);
        notification.show()
    };
    if let Some(url) = missed_avatar.as_deref() {
        avatars.prefetch(url);
    }
    let handle = match shown {
        Ok(handle) => handle,
        Err(error) => {
            tracing::warn!(%error, "desktop notification could not be shown");
            return;
        }
    };
    let Some(peer_id) = request.peer_id else {
        return;
    };
    let events = events.clone();
    let _ = handle.wait_for_response(move |response: &NotificationResponse| {
        let clicked = matches!(
            response,
            NotificationResponse::Default | NotificationResponse::Action(_)
        );
        if clicked {
            let _ = events.send_blocking(UiEvent::NotificationClicked {
                peer_id: peer_id.clone(),
            });
        }
    });
}

fn stable_id(peer_id: &str) -> u32 {
    let mut hasher = DefaultHasher::new();
    peer_id.hash(&mut hasher);
    hasher.finish() as u32
}

fn normalize_avatar_url(raw: &str) -> Option<String> {
    let url = resonite_api::models::asset_url(raw)?;
    let normalized = crate::media::validated_media_url(&url)?;
    let parsed = reqwest::Url::parse(&normalized).ok()?;
    matches!(
        parsed.host_str(),
        Some("assets.resonite.com") | Some("thumbnails.resonite.com")
    )
    .then_some(normalized)
}

fn avatar_file_name(normalized_url: &str) -> String {
    let mut hasher = DefaultHasher::new();
    normalized_url.hash(&mut hasher);
    format!("{:016x}.png", hasher.finish())
}

struct AvatarCache {
    dir: Arc<PathBuf>,
    client: Arc<OnceLock<reqwest::blocking::Client>>,
    failed: Arc<Mutex<HashMap<String, Instant>>>,
    queued: Arc<Mutex<HashSet<String>>>,
    prefetch_tx: Mutex<Option<SyncSender<String>>>,
}

impl AvatarCache {
    fn new() -> Self {
        Self::new_at(std::env::temp_dir().join("resonitex-notifications"))
    }

    fn new_at(dir: PathBuf) -> Self {
        Self {
            dir: Arc::new(dir),
            client: Arc::new(OnceLock::new()),
            failed: Arc::new(Mutex::new(HashMap::new())),
            queued: Arc::new(Mutex::new(HashSet::new())),
            prefetch_tx: Mutex::new(None),
        }
    }

    fn cached_path(&self, raw: &str) -> Option<PathBuf> {
        let url = normalize_avatar_url(raw)?;
        let path = self.dir.join(avatar_file_name(&url));
        path.is_file().then_some(path)
    }

    fn failed_at(&self, url: &str, now: Instant) -> bool {
        let mut failed = lock(&self.failed);
        let fresh = failed
            .get(url)
            .is_some_and(|recorded| failure_is_fresh(*recorded, now));
        if !fresh {
            failed.remove(url);
        }
        fresh
    }

    #[cfg(test)]
    fn mark_failed_at(&self, url: &str, now: Instant) {
        let mut failed = lock(&self.failed);
        mark_failure(&mut failed, url, now);
    }

    fn prefetch(&self, raw: &str) {
        if self.failed_at(raw, Instant::now()) {
            return;
        }
        let Some(url) = normalize_avatar_url(raw) else {
            mark_failure(&mut lock(&self.failed), raw, Instant::now());
            return;
        };
        let path = self.dir.join(avatar_file_name(&url));
        if path.is_file() {
            return;
        }
        if self.failed_at(&url, Instant::now()) {
            return;
        }
        {
            let mut queued = lock(&self.queued);
            if !queued.insert(url.clone()) {
                return;
            }
        }
        let Some(tx) = self.ensure_worker() else {
            lock(&self.queued).remove(&url);
            return;
        };
        match tx.try_send(url.clone()) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Full(_)) => {
                lock(&self.queued).remove(&url);
            }
            Err(mpsc::TrySendError::Disconnected(_)) => {
                lock(&self.queued).remove(&url);
                *lock(&self.prefetch_tx) = None;
            }
        }
    }

    fn ensure_worker(&self) -> Option<SyncSender<String>> {
        let mut guard = lock(&self.prefetch_tx);
        if let Some(tx) = guard.as_ref() {
            return Some(tx.clone());
        }
        let dir = (*self.dir).clone();
        let client = self.client.clone();
        let failed = self.failed.clone();
        let queued = self.queued.clone();
        let (tx, rx) = mpsc::sync_channel::<String>(AVATAR_QUEUE_SIZE);
        let spawned = thread::Builder::new()
            .name("resonitex-notification-avatars".into())
            .stack_size(1024 * 1024)
            .spawn(move || avatar_worker(dir, client, failed, queued, rx));
        match spawned {
            Ok(_) => {
                *guard = Some(tx.clone());
                Some(tx)
            }
            Err(error) => {
                tracing::warn!(%error, "could not start the notification avatar worker");
                None
            }
        }
    }
}

fn failure_is_fresh(recorded: Instant, now: Instant) -> bool {
    now.saturating_duration_since(recorded) < AVATAR_FAILED_TTL
}

fn prune_failures(failed: &mut HashMap<String, Instant>, now: Instant) {
    failed.retain(|_, recorded| failure_is_fresh(*recorded, now));
}

fn mark_failure(failed: &mut HashMap<String, Instant>, url: &str, now: Instant) {
    prune_failures(failed, now);
    if failed.len() >= AVATAR_FAILED_CAP && !failed.contains_key(url) {
        if let Some(oldest) = failed
            .iter()
            .min_by_key(|(_, recorded)| **recorded)
            .map(|(url, _)| url.clone())
        {
            failed.remove(&oldest);
        }
    }
    failed.insert(url.to_string(), now);
}

fn avatar_worker(
    dir: PathBuf,
    client: Arc<OnceLock<reqwest::blocking::Client>>,
    failed: Arc<Mutex<HashMap<String, Instant>>>,
    queued: Arc<Mutex<HashSet<String>>>,
    rx: Receiver<String>,
) {
    if let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::warn!(
            %error,
            dir = %dir.display(),
            "could not create notification avatar directory"
        );
    }
    prune_avatar_cache(&dir);
    while let Ok(raw_url) = rx.recv() {
        let Some(url) = normalize_avatar_url(&raw_url) else {
            mark_failure(&mut lock(&failed), &raw_url, Instant::now());
            lock(&queued).remove(&raw_url);
            continue;
        };
        let final_path = dir.join(avatar_file_name(&url));
        let fetched = if final_path.is_file() {
            true
        } else {
            fetch_avatar(&dir, &client, &url).is_some()
        };
        {
            let mut failures = lock(&failed);
            if fetched {
                failures.remove(&url);
            } else {
                mark_failure(&mut failures, &url, Instant::now());
            }
        }
        lock(&queued).remove(&raw_url);
        lock(&queued).remove(&url);
    }
}

fn blocking_client(cell: &OnceLock<reqwest::blocking::Client>) -> &reqwest::blocking::Client {
    cell.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(5))
            .redirect(crate::media::media_redirect_policy())
            .build()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "failed to build notification HTTP client");
                reqwest::blocking::Client::new()
            })
    })
}

fn read_limited<R: Read>(mut reader: R, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("response exceeds {limit} bytes"),
        ));
    }
    Ok(bytes)
}

fn fetch_avatar(
    dir: &Path,
    client: &OnceLock<reqwest::blocking::Client>,
    url: &str,
) -> Option<PathBuf> {
    let fetch_url = normalize_avatar_url(url)?;
    let response = blocking_client(client).get(&fetch_url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_AVATAR_BYTES)
    {
        return None;
    }
    let bytes = read_limited(response, MAX_AVATAR_BYTES).ok()?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(AVATAR_MAX_SIDE);
    limits.max_image_height = Some(AVATAR_MAX_SIDE);
    limits.max_alloc = Some(AVATAR_MAX_ALLOC);
    reader.limits(limits);
    let image = reader.decode().ok()?.to_rgba8();
    save_avatar_atomic(dir, &avatar_file_name(&fetch_url), &image)
}

fn save_avatar_atomic(dir: &Path, name: &str, image: &image::RgbaImage) -> Option<PathBuf> {
    if let Err(error) = std::fs::create_dir_all(dir) {
        tracing::warn!(
            %error,
            dir = %dir.display(),
            "could not create notification avatar directory"
        );
        return None;
    }
    let final_path = dir.join(name);
    let stem = name.strip_suffix(".png").unwrap_or(name);
    let temp_path = dir.join(format!(
        ".{}-{}-{}.tmp.png",
        stem,
        std::process::id(),
        AVATAR_TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if let Err(error) = image.save_with_format(&temp_path, image::ImageFormat::Png) {
        tracing::warn!(%error, path = %temp_path.display(), "could not save notification avatar");
        let _ = std::fs::remove_file(&temp_path);
        return None;
    }
    match std::fs::rename(&temp_path, &final_path) {
        Ok(()) => Some(final_path),
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            if final_path.is_file() {
                Some(final_path)
            } else {
                tracing::warn!(
                    %error,
                    path = %final_path.display(),
                    "could not move notification avatar into place"
                );
                None
            }
        }
    }
}

fn prune_avatar_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let Some(age) = now.duration_since(modified).ok() else {
            continue;
        };
        let expired = if name.ends_with(".tmp.png") {
            age > AVATAR_TEMP_PRUNE_AGE
        } else if name.ends_with(".png") {
            age > AVATAR_PRUNE_AGE
        } else {
            false
        };
        if expired {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "resonitex-notify-test-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn set_age(path: &Path, age: Duration) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_times(std::fs::FileTimes::new().set_modified(SystemTime::now() - age))
            .unwrap();
    }

    #[test]
    fn notifier_starts_without_workers_or_threads() {
        let (tx, _rx) = async_channel::unbounded();
        let notifier = Notifier::new(tx);
        assert!(lock(&notifier.tx).is_none());
        notifier.send("   ", "ignored", Urgency::Normal);
        assert!(lock(&notifier.tx).is_none());
    }

    #[test]
    fn read_limited_accepts_boundary_and_rejects_overflow() {
        let data = vec![7u8; 16];
        let ok = read_limited(std::io::Cursor::new(&data), 16).unwrap();
        assert_eq!(ok, data);
        let roomy = read_limited(std::io::Cursor::new(&data), 32).unwrap();
        assert_eq!(roomy, data);
        assert!(read_limited(std::io::Cursor::new(&data), 15).is_err());
    }

    #[test]
    fn atomic_save_writes_a_valid_png_without_leaving_temp_files() {
        let temp = TempDir::new("atomic-save");
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        let name = "0123456789abcdef.png";
        let path = save_avatar_atomic(temp.path(), name, &image).expect("save avatar");
        assert_eq!(path, temp.path().join(name));
        assert!(path.is_file());
        let decoded = image::open(&path).expect("decode saved avatar");
        assert_eq!((decoded.width(), decoded.height()), (2, 2));
        let leftovers: Vec<_> = std::fs::read_dir(temp.path())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with('.') || name.ends_with(".tmp.png"))
            .collect();
        assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");

        // A failing rename removes the temp file and leaves no partial PNG.
        let blocked = "fedcba9876543210.png";
        std::fs::create_dir(temp.path().join(blocked)).unwrap();
        assert!(save_avatar_atomic(temp.path(), blocked, &image).is_none());
        assert!(temp.path().join(blocked).is_dir());
        let leftovers = std::fs::read_dir(temp.path())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp.png"))
            .count();
        assert_eq!(leftovers, 0);
    }

    fn hash64() -> String {
        "0123456789abcdef".repeat(4)
    }

    #[test]
    fn avatar_urls_are_normalized_and_restricted_to_asset_hosts() {
        let hash = hash64();
        assert_eq!(
            normalize_avatar_url(&format!("resdb:///{hash}.webp")),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            normalize_avatar_url(&format!(
                "https://assets.resonite.com/{}",
                hash.to_uppercase()
            )),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            normalize_avatar_url(&format!("https://assets.resonite.com/{hash}?download=1")),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            normalize_avatar_url("https://thumbnails.resonite.com/thumb.png"),
            Some("https://thumbnails.resonite.com/thumb.png".into())
        );
        for url in [
            "http://assets.resonite.com/abc".to_string(),
            format!("http://assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com/{}", &hash[1..]),
            "https://assets.resonite.com/abc".to_string(),
            format!("https://assets.resonite.com/{hash}/extra"),
            format!("https://user:pass@assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com:8443/{hash}"),
            "https://evil.example/avatar.png".to_string(),
            "https://localhost/avatar.png".to_string(),
            "https://127.0.0.1/avatar.png".to_string(),
            "https://cdn.discordapp.com/avatars/1/abc.png".to_string(),
        ] {
            assert!(normalize_avatar_url(&url).is_none(), "{url}");
        }

        let temp = TempDir::new("invalid-prefetch");
        let cache = AvatarCache::new_at(temp.path().to_path_buf());
        cache.prefetch("https://evil.example/avatar.png");
        assert!(lock(&cache.prefetch_tx).is_none());
        assert!(lock(&cache.queued).is_empty());
        assert!(lock(&cache.failed).contains_key("https://evil.example/avatar.png"));
        // A marked invalid URL stays in the negative cache without spawning a worker.
        cache.prefetch("https://evil.example/avatar.png");
        assert!(lock(&cache.prefetch_tx).is_none());
        assert!(lock(&cache.queued).is_empty());
    }

    #[test]
    fn avatar_redirect_targets_use_media_allow_list() {
        let hash = hash64();
        for url in [
            format!("https://assets.resonite.com/{hash}"),
            "https://thumbnails.resonite.com/thumb/abc.png".to_string(),
            "https://cdn.discordapp.com/avatars/1/abc.png".to_string(),
            "https://media.discordapp.net/attachments/1/2/abc.png".to_string(),
        ] {
            let parsed = reqwest::Url::parse(&url).expect("valid redirect url");
            assert!(crate::media::redirect_allowed(&parsed), "{url}");
        }
        for url in [
            format!("http://assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com/{}", &hash[1..]),
            format!("https://assets.resonite.com/{hash}/extra"),
            format!("https://user:pass@assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com:8443/{hash}"),
            "https://evil.example/avatar.png".to_string(),
            "https://localhost/avatar.png".to_string(),
            "https://127.0.0.1/avatar.png".to_string(),
            "https://[::1]/avatar.png".to_string(),
            "https://169.254.169.254/latest/meta-data/".to_string(),
        ] {
            let parsed = reqwest::Url::parse(&url).expect("valid redirect url");
            assert!(!crate::media::redirect_allowed(&parsed), "{url}");
        }
    }

    #[test]
    fn fetch_avatar_rejects_invalid_urls_before_creating_a_client() {
        let temp = TempDir::new("fetch-invalid");
        let client = OnceLock::new();
        let hash = hash64();
        for url in [
            format!("http://assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com/{}", &hash[1..]),
            format!("https://assets.resonite.com/{hash}/extra"),
            format!("https://user:pass@assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com:8443/{hash}"),
            "https://evil.example/avatar.png".to_string(),
            "https://localhost/avatar.png".to_string(),
            "https://127.0.0.1/avatar.png".to_string(),
            "https://cdn.discordapp.com/avatars/1/abc.png".to_string(),
            "resdb:///abc.webp".to_string(),
        ] {
            assert!(fetch_avatar(temp.path(), &client, &url).is_none(), "{url}");
            assert!(
                client.get().is_none(),
                "invalid URL {url} initialized the HTTP client"
            );
        }
        assert!(std::fs::read_dir(temp.path()).unwrap().next().is_none());
    }

    #[test]
    fn avatar_worker_marks_invalid_urls_failed_without_fetching() {
        let temp = TempDir::new("worker-invalid");
        let dir = temp.path().to_path_buf();
        let client = Arc::new(OnceLock::new());
        let failed = Arc::new(Mutex::new(HashMap::new()));
        let queued = Arc::new(Mutex::new(HashSet::new()));
        let (tx, rx) = mpsc::sync_channel(4);
        let worker = {
            let dir = dir.clone();
            let client = client.clone();
            let failed = failed.clone();
            let queued = queued.clone();
            thread::spawn(move || avatar_worker(dir, client, failed, queued, rx))
        };
        let invalid = "https://evil.example/avatar.png".to_string();
        tx.send(invalid.clone()).unwrap();
        drop(tx);
        worker.join().expect("avatar worker joins");
        assert!(lock(&failed).contains_key(&invalid));
        assert!(lock(&queued).is_empty());
        assert!(client.get().is_none());
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    }

    #[test]
    fn negative_cache_skips_until_expiry() {
        let temp = TempDir::new("negative-cache");
        let cache = AvatarCache::new_at(temp.path().to_path_buf());
        let raw = format!("resdb:///{}.webp", hash64());
        let url = normalize_avatar_url(&raw).unwrap();
        assert_eq!(url, format!("https://assets.resonite.com/{}", hash64()));
        let now = Instant::now();
        cache.mark_failed_at(&url, now);
        assert!(cache.failed_at(&url, now + AVATAR_FAILED_TTL - Duration::from_millis(1)));
        assert!(!cache.failed_at(&url, now + AVATAR_FAILED_TTL));

        // A fresh failure prevents prefetch from spawning the worker.
        cache.mark_failed_at(&url, Instant::now());
        cache.prefetch(&raw);
        assert!(lock(&cache.prefetch_tx).is_none());
        assert!(lock(&cache.queued).is_empty());
    }

    #[test]
    fn negative_cache_is_capped() {
        let temp = TempDir::new("negative-cap");
        let cache = AvatarCache::new_at(temp.path().to_path_buf());
        let now = Instant::now();
        for index in 0..(AVATAR_FAILED_CAP + 32) {
            cache.mark_failed_at(
                &format!("https://assets.resonite.com/{index}"),
                now + Duration::from_millis(index as u64),
            );
        }
        assert!(lock(&cache.failed).len() <= AVATAR_FAILED_CAP);
    }

    #[test]
    fn prune_removes_old_files_and_keeps_fresh_ones() {
        let temp = TempDir::new("prune");
        let dir = temp.path();
        let old_png = dir.join("old.png");
        let fresh_png = dir.join("fresh.png");
        let old_tmp = dir.join(".abc-1-1.tmp.png");
        let fresh_tmp = dir.join(".abc-1-2.tmp.png");
        let old_other = dir.join("notes.txt");
        let folder_png = dir.join("folder.png");
        for path in [&old_png, &fresh_png, &old_tmp, &fresh_tmp, &old_other] {
            std::fs::write(path, b"data").unwrap();
        }
        std::fs::create_dir(&folder_png).unwrap();
        set_age(&old_png, AVATAR_PRUNE_AGE + Duration::from_secs(3600));
        set_age(&fresh_png, Duration::from_secs(24 * 3600));
        set_age(&old_tmp, AVATAR_TEMP_PRUNE_AGE + Duration::from_secs(600));
        set_age(&fresh_tmp, Duration::from_secs(30 * 60));
        set_age(&old_other, AVATAR_PRUNE_AGE + Duration::from_secs(3600));

        prune_avatar_cache(dir);

        assert!(!old_png.exists());
        assert!(fresh_png.exists());
        assert!(!old_tmp.exists());
        assert!(fresh_tmp.exists());
        assert!(old_other.exists());
        assert!(folder_png.is_dir());
    }

    #[test]
    fn cached_path_only_returns_regular_files() {
        let temp = TempDir::new("cached-path");
        let cache = AvatarCache::new_at(temp.path().to_path_buf());
        let url = format!("https://assets.resonite.com/{}", hash64());
        let path = temp.path().join(avatar_file_name(&url));
        std::fs::create_dir(&path).unwrap();
        assert!(cache.cached_path(&url).is_none());

        let file_url = format!(
            "https://assets.resonite.com/{}",
            "fedcba9876543210".repeat(4)
        );
        let file_path = temp.path().join(avatar_file_name(&file_url));
        std::fs::write(&file_path, b"placeholder").unwrap();
        assert_eq!(cache.cached_path(&file_url), Some(file_path));
    }
}
