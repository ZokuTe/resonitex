//! Image decoding, in-memory asset caches and cache hydration helpers.
//!
//! Everything in this module can run on a blocking worker thread: network
//! downloads stay on the Tokio runtime, while decoding, resizing, cover/contain
//! variants and SQLite/session-cache access run through `spawn_blocking` so the
//! render thread never parses or scales pixels.

// The variant cache API is consumed by the state migration; keep it available
// and warning-free while the legacy shims below are still in use.
#![allow(dead_code)]

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use cpui::Bitmap;

use crate::session_cache::SessionCache;
use crate::store::Store;
use crate::ui::widgets::CARD_MEDIA_ASPECT;

/// Maximum side length, in pixels, of a stored (asset) bitmap.
pub const ASSET_MAX_SIDE: u32 = 512;
/// Maximum side length of a full-screen preview bitmap.
pub const PREVIEW_MAX_SIDE: u32 = 4096;
/// Maximum side length, in pixels, of a decoded avatar bitmap.
pub const AVATAR_MAX_SIDE: u32 = 128;
/// In-memory byte budget for decoded asset variants. Large enough to hold a
/// full 4096x4096 preview bitmap alongside smaller thumbnails.
pub const ASSET_CACHE_BUDGET_BYTES: usize = 96 * 1024 * 1024;
/// In-memory byte budget for decoded avatars.
pub const AVATAR_CACHE_BUDGET_BYTES: usize = 8 * 1024 * 1024;

const DECODE_MAX_SIDE: u32 = 8192;
const DECODE_MAX_ALLOC_BYTES: u64 = 80 * 1024 * 1024;
const DECODE_CONCURRENCY: usize = 2;
const MAX_ASSET_RESPONSE_BYTES: usize = 25 * 1024 * 1024;
const MAX_THUMBNAIL_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_AVATAR_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_AUDIO_RESPONSE_BYTES: usize = 25 * 1024 * 1024;

/// Which derived representation of an asset is cached or requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AssetVariant {
    Original,
    Cover,
    Contain,
    /// High-resolution decode for the full-screen image viewer.
    Preview,
}

impl AssetVariant {
    /// Short tag used to separate variants in session-cache file hashes.
    pub(crate) fn cache_tag(self) -> &'static str {
        match self {
            Self::Original => "o",
            Self::Cover => "c",
            Self::Contain => "t",
            Self::Preview => "p",
        }
    }

    pub(crate) fn max_side(self) -> u32 {
        match self {
            Self::Preview => PREVIEW_MAX_SIDE,
            _ => ASSET_MAX_SIDE,
        }
    }
}

/// Cache key for one asset variant.
pub type AssetKey = (String, AssetVariant);

/// One decoded asset variant. Byte accounting is `width * height * 4`
/// (RGBA pixels only; allocator and struct overhead are excluded).
#[derive(Clone)]
pub struct AssetVariantEntry {
    pub bitmap: Bitmap,
    pub dims: Option<(u32, u32)>,
    pub variant: AssetVariant,
}

impl AssetVariantEntry {
    /// Builds a variant from an already decoded source bitmap. `Original`
    /// shares the source pixels (`Bitmap` is an `Arc` clone); the derived
    /// variants resize/crop only the requested representation.
    pub fn derived(source: &Bitmap, dims: Option<(u32, u32)>, variant: AssetVariant) -> Self {
        let bitmap = match variant {
            AssetVariant::Original | AssetVariant::Preview => source.clone(),
            AssetVariant::Cover => crate::ui::widgets::cover_bitmap(source, CARD_MEDIA_ASPECT),
            AssetVariant::Contain => crate::ui::widgets::contain_bitmap(source, CARD_MEDIA_ASPECT),
        };
        Self {
            bitmap,
            dims,
            variant,
        }
    }
}

/// Legacy full-variant entry retained for the current state/views transition.
/// New code should use [`AssetVariantEntry`] and request only one variant.
#[derive(Clone)]
pub struct AssetEntry {
    pub original: Bitmap,
    pub cover: Bitmap,
    pub contain: Bitmap,
    pub dims: Option<(u32, u32)>,
}

impl AssetEntry {
    pub fn new(original: Bitmap, dims: Option<(u32, u32)>) -> Self {
        let cover = crate::ui::widgets::cover_bitmap(&original, CARD_MEDIA_ASPECT);
        let contain = crate::ui::widgets::contain_bitmap(&original, CARD_MEDIA_ASPECT);
        Self {
            original,
            cover,
            contain,
            dims,
        }
    }

    /// Convenience associated entry point for callers transitioning to the
    /// variant API.
    pub fn derived(
        source: &Bitmap,
        dims: Option<(u32, u32)>,
        variant: AssetVariant,
    ) -> AssetVariantEntry {
        AssetVariantEntry::derived(source, dims, variant)
    }
}

#[derive(Clone)]
struct CacheSlot {
    bitmap: Bitmap,
    bytes: usize,
    tick: u64,
}

/// Bounded LRU cache of decoded asset variants, keyed by `(url, variant)`.
pub struct AssetCache {
    entries: HashMap<AssetKey, CacheSlot>,
    dims: HashMap<String, (u32, u32)>,
    total_bytes: usize,
    max_bytes: usize,
    tick: u64,
}

impl AssetCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            dims: HashMap::new(),
            total_bytes: 0,
            max_bytes,
            tick: 0,
        }
    }

    pub fn contains(&self, url: &str, variant: AssetVariant) -> bool {
        self.entries.contains_key(&(url.to_string(), variant))
    }

    /// Returns a clone of the cached bitmap and refreshes its recency.
    pub fn get(&mut self, url: &str, variant: AssetVariant) -> Option<Bitmap> {
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let slot = self.entries.get_mut(&(url.to_string(), variant))?;
        slot.tick = tick;
        Some(slot.bitmap.clone())
    }

    pub fn dims(&self, url: &str) -> Option<(u32, u32)> {
        self.dims.get(url).copied()
    }

    pub fn insert(&mut self, url: &str, entry: AssetVariantEntry) {
        let (width, height) = entry.bitmap.size();
        let bytes = bitmap_bytes(width, height);
        if bytes > self.max_bytes {
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        if let Some(dims) = entry.dims {
            self.dims.insert(url.to_string(), dims);
        }
        let key = (url.to_string(), entry.variant);
        if let Some(old) = self.entries.insert(
            key,
            CacheSlot {
                bitmap: entry.bitmap,
                bytes,
                tick,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        while self.total_bytes > self.max_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, slot)| slot.tick)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    pub fn remove_url(&mut self, url: &str) {
        self.entries.retain(|(key_url, _), slot| {
            if key_url == url {
                self.total_bytes = self.total_bytes.saturating_sub(slot.bytes);
                false
            } else {
                true
            }
        });
        self.dims.remove(url);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.dims.clear();
        self.total_bytes = 0;
    }

    pub fn len_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

struct AvatarSlot {
    url: String,
    bitmap: Bitmap,
    bytes: usize,
    used: Cell<u64>,
    seq: Cell<u64>,
}

/// Bounded LRU cache of decoded avatars keyed by user id. Reads take `&self`
/// so the UI can call `get` directly; recency is tracked through `Cell`s.
pub struct AvatarCache {
    entries: HashMap<String, AvatarSlot>,
    total_bytes: usize,
    max_bytes: usize,
    tick: Cell<u64>,
}

impl AvatarCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            max_bytes,
            tick: Cell::new(0),
        }
    }

    /// Returns the cached bitmap and refreshes its recency.
    pub fn get(&self, user_id: &str) -> Option<&Bitmap> {
        let slot = self.entries.get(user_id)?;
        let next = self.tick.get().wrapping_add(1);
        self.tick.set(next);
        slot.used.set(next);
        Some(&slot.bitmap)
    }

    /// Whether `user_id` currently has an avatar cached for exactly `url`.
    pub fn matches(&self, user_id: &str, url: &str) -> bool {
        self.entries
            .get(user_id)
            .is_some_and(|slot| slot.url == url)
    }

    pub fn insert(&mut self, user_id: &str, url: &str, bitmap: Bitmap) {
        let (width, height) = bitmap.size();
        let bytes = bitmap_bytes(width, height);
        if bytes > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries.remove(user_id) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        let next = self.tick.get().wrapping_add(1);
        self.tick.set(next);
        self.entries.insert(
            user_id.to_string(),
            AvatarSlot {
                url: url.to_string(),
                bitmap,
                bytes,
                used: Cell::new(next),
                seq: Cell::new(next),
            },
        );
        self.total_bytes = self.total_bytes.saturating_add(bytes);
        while self.total_bytes > self.max_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, slot)| (slot.used.get(), slot.seq.get()))
                .map(|(id, _)| id.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            }
        }
    }

    pub fn remove(&mut self, user_id: &str) {
        if let Some(removed) = self.entries.remove(user_id) {
            self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    pub fn len_bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn bitmap_bytes(width: u32, height: u32) -> usize {
    (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4)
}

/// Limits concurrent blocking image decoding across the app.
pub async fn decode_permit() -> tokio::sync::OwnedSemaphorePermit {
    static SEMAPHORE: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let semaphore =
        SEMAPHORE.get_or_init(|| Arc::new(tokio::sync::Semaphore::const_new(DECODE_CONCURRENCY)));
    semaphore
        .clone()
        .acquire_owned()
        .await
        .expect("decode semaphore is never closed")
}

fn append_limited(buf: &mut Vec<u8>, chunk: &[u8], limit: usize) -> bool {
    let Some(new_len) = buf.len().checked_add(chunk.len()) else {
        return false;
    };
    if new_len > limit {
        return false;
    }
    buf.extend_from_slice(chunk);
    true
}

async fn read_limited_body(mut response: reqwest::Response, limit: usize) -> Option<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return None;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if !append_limited(&mut body, &chunk, limit) {
            return None;
        }
    }
    Some(body)
}

type BackgroundStores = Mutex<HashMap<PathBuf, Arc<Mutex<Store>>>>;

fn background_stores() -> &'static BackgroundStores {
    static STORES: OnceLock<BackgroundStores> = OnceLock::new();
    STORES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Runs a short database operation on a pooled background `Store` connection.
/// Callers must keep decoding and other heavy work outside the closure so the
/// SQLite lock is held only for the query/write itself.
pub(crate) fn with_background_store<R>(path: &Path, f: impl FnOnce(&mut Store) -> R) -> Option<R> {
    let key = path.to_path_buf();
    let store = {
        let mut stores = background_stores()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(store) = stores.get(&key) {
            store.clone()
        } else {
            let opened = Store::open_background(&key)?;
            let store = Arc::new(Mutex::new(opened));
            stores.insert(key, store.clone());
            store
        }
    };
    let mut store = store
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Some(f(&mut store))
}

/// Drops all pooled background store connections, e.g. on logout.
pub fn clear_background_stores() {
    let mut stores = background_stores()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    stores.clear();
}

/// Loads one asset variant, preferring the session spill cache and then the
/// persistent compressed-source store. Only the requested variant is decoded
/// or derived, and only that variant is written to the session cache.
pub fn load_asset_cached_variant(
    url: &str,
    variant: AssetVariant,
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetVariantEntry> {
    if let Some((bitmap, dims)) = cache.read_asset(url, variant) {
        return Some(AssetVariantEntry {
            bitmap,
            dims,
            variant,
        });
    }
    if matches!(variant, AssetVariant::Cover | AssetVariant::Contain)
        && let Some((original, dims)) = cache.read_asset(url, AssetVariant::Original)
    {
        let entry = AssetVariantEntry::derived(&original, dims, variant);
        cache.write_asset(url, variant, &entry.bitmap, dims);
        return Some(entry);
    }
    let store_path = store_path?;
    let (format, bytes) = with_background_store(store_path, |store| store.cached_image(url))??;
    let source = decode_bitmap(&format, &bytes, variant.max_side())?;
    let dims = crate::inventory::image_dimensions(&bytes);
    let entry = AssetVariantEntry::derived(&source, dims, variant);
    cache.write_asset(url, variant, &entry.bitmap, dims);
    Some(entry)
}

/// Decodes freshly downloaded bytes once, derives only `variant`, writes that
/// variant to the session cache and optionally saves the compressed source to
/// the account store.
pub fn decode_and_store_asset_variant(
    url: &str,
    format: &str,
    bytes: &[u8],
    variant: AssetVariant,
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetVariantEntry> {
    let source = decode_bitmap(format, bytes, variant.max_side())?;
    let dims = crate::inventory::image_dimensions(bytes);
    let entry = AssetVariantEntry::derived(&source, dims, variant);
    cache.write_asset(url, variant, &entry.bitmap, dims);
    if let Some(store_path) = store_path {
        with_background_store(store_path, |store| store.save_image(url, format, bytes));
    }
    Some(entry)
}

/// Legacy loader retained for the current state/views transition. Loads the
/// original variant through the new core and expands the full variant set.
pub fn load_asset_cached(
    url: &str,
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetEntry> {
    let entry = load_asset_cached_variant(url, AssetVariant::Original, cache, store_path)?;
    Some(AssetEntry::new(entry.bitmap, entry.dims))
}

/// Legacy decoder retained for the current state/views transition. Decodes
/// and stores the original variant through the new core and expands variants.
pub fn decode_and_store_asset(
    url: &str,
    format: &str,
    bytes: &[u8],
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetEntry> {
    let entry = decode_and_store_asset_variant(
        url,
        format,
        bytes,
        AssetVariant::Original,
        cache,
        store_path,
    )?;
    Some(AssetEntry::new(entry.bitmap, entry.dims))
}

pub fn load_avatar_cached(
    user_id: &str,
    url: &str,
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<Bitmap> {
    if let Some(bitmap) = cache.read_avatar(user_id, url) {
        return Some(bitmap);
    }
    let store_path = store_path?;
    let (format, bytes) =
        with_background_store(store_path, |store| store.cached_avatar(user_id, url))??;
    let bitmap = decode_avatar(&format, &bytes)?;
    cache.write_avatar(user_id, url, &bitmap);
    Some(bitmap)
}

pub fn decode_and_store_avatar(
    user_id: &str,
    url: &str,
    format: &str,
    bytes: &[u8],
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<Bitmap> {
    let bitmap = decode_avatar(format, bytes)?;
    cache.write_avatar(user_id, url, &bitmap);
    if let Some(store_path) = store_path {
        with_background_store(store_path, |store| {
            store.save_avatar(user_id, url, format, bytes)
        });
    }
    Some(bitmap)
}

pub async fn fetch_asset_image(url: &str) -> Option<(Vec<u8>, &'static str)> {
    let fetch_url = image_fetch_url(url)?;
    let limit = asset_response_limit(&fetch_url);
    fetch_image(&fetch_url, url, limit).await
}

pub async fn fetch_avatar_image(url: &str) -> Option<(Vec<u8>, &'static str)> {
    let fetch_url = image_fetch_url(url)?;
    fetch_image(&fetch_url, url, MAX_AVATAR_RESPONSE_BYTES).await
}

pub async fn fetch_audio(url: &str) -> Option<Vec<u8>> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("assets.resonite.com") {
        return None;
    }
    let hash = parsed.path().trim_start_matches('/').split('/').next()?;
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let response = image_client()
        .get(format!("https://assets.resonite.com/{hash}"))
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    read_limited_body(response, MAX_AUDIO_RESPONSE_BYTES).await
}

fn asset_response_limit(fetch_url: &str) -> usize {
    let is_thumbnail = reqwest::Url::parse(fetch_url)
        .ok()
        .and_then(|url| url.host_str().map(|host| host == "thumbnails.resonite.com"))
        .unwrap_or(false);
    if is_thumbnail {
        MAX_THUMBNAIL_RESPONSE_BYTES
    } else {
        MAX_ASSET_RESPONSE_BYTES
    }
}

async fn fetch_image(
    fetch_url: &str,
    original_url: &str,
    limit: usize,
) -> Option<(Vec<u8>, &'static str)> {
    let response = image_client()
        .get(fetch_url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = read_limited_body(response, limit).await?;
    let format = detect_format(&bytes, original_url)?;
    Some((bytes, format))
}

pub fn image_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(16)
            .redirect(media_redirect_policy())
            .build()
            .expect("image client configuration is valid")
    })
}

/// Shared redirect policy for media clients: only follow https redirects to
/// the known media hosts, for at most three hops.
pub(crate) fn media_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 3 {
            attempt.error("too many redirects")
        } else if redirect_allowed(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("redirect target is not allowed")
        }
    })
}

fn is_asset_hash(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaHost {
    Assets,
    Thumbnails,
    DiscordCdn,
    DiscordMedia,
}

impl MediaHost {
    fn from_host(host: &str) -> Option<Self> {
        match host {
            "assets.resonite.com" => Some(Self::Assets),
            "thumbnails.resonite.com" => Some(Self::Thumbnails),
            "cdn.discordapp.com" => Some(Self::DiscordCdn),
            "media.discordapp.net" => Some(Self::DiscordMedia),
            _ => None,
        }
    }
}

/// Validates a fetchable image/audio URL and returns the canonical URL to
/// request. Only https URLs on the known media hosts are accepted; asset
/// URLs are normalized to `https://assets.resonite.com/<64-hex-hash>`.
fn media_url(url: &str) -> Option<reqwest::Url> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https"
        || parsed.port_or_known_default() != Some(443)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    match MediaHost::from_host(parsed.host_str()?)? {
        MediaHost::Assets => {
            let segment = parsed.path().strip_prefix('/')?;
            if segment.contains('/') || !is_asset_hash(segment) {
                return None;
            }
            let normalized = format!(
                "https://assets.resonite.com/{}",
                segment.to_ascii_lowercase()
            );
            reqwest::Url::parse(&normalized).ok()
        }
        MediaHost::Thumbnails | MediaHost::DiscordCdn | MediaHost::DiscordMedia => Some(parsed),
    }
}

fn image_fetch_url(url: &str) -> Option<String> {
    validated_media_url(url)
}

/// Canonical URL for a fetchable media resource, or `None` when the URL is
/// not on the known https media allow-list or has an invalid asset path.
pub(crate) fn validated_media_url(url: &str) -> Option<String> {
    media_url(url).map(|url| url.to_string())
}

/// Redirects must land on the same https media allow-list as direct fetches.
pub(crate) fn redirect_allowed(url: &reqwest::Url) -> bool {
    media_url(url.as_str()).is_some()
}

fn image_format(format: &str) -> Option<image::ImageFormat> {
    match format {
        "png" => Some(image::ImageFormat::Png),
        "jpeg" => Some(image::ImageFormat::Jpeg),
        "gif" => Some(image::ImageFormat::Gif),
        "webp" => Some(image::ImageFormat::WebP),
        _ => None,
    }
}

fn decode_dimensions_allowed(width: u32, height: u32) -> bool {
    if width == 0 || height == 0 || width > DECODE_MAX_SIDE || height > DECODE_MAX_SIDE {
        return false;
    }
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .is_some_and(|bytes| bytes <= DECODE_MAX_ALLOC_BYTES)
}

/// Decodes an allowed image format with strict pre-decode dimension checks
/// and decoder limits, downscaling so neither side exceeds `max_side`.
pub fn decode_bitmap(format: &str, bytes: &[u8], max_side: u32) -> Option<Bitmap> {
    let image_format = image_format(format)?;
    let probe = image::ImageReader::with_format(std::io::Cursor::new(bytes), image_format);
    let (width, height) = probe.into_dimensions().ok()?;
    if !decode_dimensions_allowed(width, height) {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), image_format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(DECODE_MAX_SIDE);
    limits.max_image_height = Some(DECODE_MAX_SIDE);
    limits.max_alloc = Some(DECODE_MAX_ALLOC_BYTES);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    let image = if image.width().max(image.height()) > max_side {
        image.resize(max_side, max_side, image::imageops::FilterType::CatmullRom)
    } else {
        image
    };
    let rgba = image.into_rgba8();
    let (width, height) = rgba.dimensions();
    Bitmap::from_rgba(width, height, rgba.into_raw())
}

pub fn decode_avatar(format: &str, bytes: &[u8]) -> Option<Bitmap> {
    decode_bitmap(format, bytes, AVATAR_MAX_SIDE)
}

pub fn decode_asset(format: &str, bytes: &[u8]) -> Option<Bitmap> {
    decode_bitmap(format, bytes, ASSET_MAX_SIDE)
}

pub fn detect_format(bytes: &[u8], url: &str) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        return Some("png");
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        return Some("jpeg");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("gif");
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if url.ends_with(".webp") {
        return Some("webp");
    }
    if url.ends_with(".png") {
        return Some("png");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED_PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    fn temp_base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "resonitex-media-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        base
    }

    #[test]
    fn decoded_asset_round_trips_through_the_session_cache() {
        let base = temp_base("roundtrip");
        let cache = SessionCache::new_at(&base);
        let entry =
            decode_and_store_asset("https://example.test/red.png", "png", RED_PNG, &cache, None)
                .expect("decode asset");
        assert_eq!(entry.original.size(), (1, 1));
        let loaded = load_asset_cached("https://example.test/red.png", &cache, None)
            .expect("load session cache");
        assert_eq!(loaded.original.size(), (1, 1));
        assert_eq!(loaded.dims, entry.dims);
        drop(cache);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn variant_loader_writes_only_the_requested_variant() {
        let base = temp_base("variants");
        let cache = SessionCache::new_at(&base);
        let url = "https://example.test/red.png";
        let original = decode_and_store_asset_variant(
            url,
            "png",
            RED_PNG,
            AssetVariant::Original,
            &cache,
            None,
        )
        .expect("decode original");
        assert_eq!(original.variant, AssetVariant::Original);
        assert!(cache.read_asset(url, AssetVariant::Original).is_some());
        assert!(cache.read_asset(url, AssetVariant::Contain).is_none());

        let contain = load_asset_cached_variant(url, AssetVariant::Contain, &cache, None)
            .expect("derive contain from original");
        assert_eq!(contain.variant, AssetVariant::Contain);
        assert_eq!(
            contain.bitmap,
            crate::ui::widgets::contain_bitmap(&original.bitmap, CARD_MEDIA_ASPECT)
        );
        assert_eq!(contain.dims, original.dims);
        assert!(cache.read_asset(url, AssetVariant::Contain).is_some());
        assert!(cache.read_asset(url, AssetVariant::Cover).is_none());

        let cover = load_asset_cached_variant(url, AssetVariant::Cover, &cache, None)
            .expect("derive cover from original");
        assert_eq!(
            cover.bitmap,
            crate::ui::widgets::cover_bitmap(&original.bitmap, CARD_MEDIA_ASPECT)
        );
        drop(cache);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn variant_loader_uses_background_store_when_session_misses() {
        let base = temp_base("store-load");
        let store_path = base.join("store.sqlite3");
        let store = Store::open(&store_path).expect("initialize store");
        drop(store);
        let cache = SessionCache::new_at(&base);
        let url = "https://example.test/store-red.png";
        let stored = decode_and_store_asset_variant(
            url,
            "png",
            RED_PNG,
            AssetVariant::Original,
            &cache,
            Some(&store_path),
        )
        .expect("store original");
        assert_eq!(stored.bitmap.size(), (1, 1));
        drop(cache);

        // A fresh session cache must hydrate from the persistent compressed source.
        let base2 = temp_base("store-load-2");
        let cache2 = SessionCache::new_at(&base2);
        let loaded =
            load_asset_cached_variant(url, AssetVariant::Cover, &cache2, Some(&store_path))
                .expect("load cover from store");
        assert_eq!(loaded.variant, AssetVariant::Cover);
        assert_eq!(
            loaded.bitmap,
            crate::ui::widgets::cover_bitmap(&stored.bitmap, CARD_MEDIA_ASPECT)
        );
        assert!(cache2.read_asset(url, AssetVariant::Cover).is_some());
        assert!(cache2.read_asset(url, AssetVariant::Original).is_none());
        clear_background_stores();
        drop(cache2);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&base2);
    }

    fn one_pixel() -> Bitmap {
        Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).expect("bitmap")
    }

    fn two_by_three() -> Bitmap {
        Bitmap::from_rgba(2, 3, vec![64; 2 * 3 * 4]).expect("bitmap")
    }

    #[test]
    fn derived_entry_matches_widget_variants() {
        let source = two_by_three();
        let dims = Some((2, 3));
        let original = AssetEntry::derived(&source, dims, AssetVariant::Original);
        assert_eq!(original.bitmap, source);
        assert_eq!(original.dims, dims);
        assert_eq!(original.variant, AssetVariant::Original);

        let cover = AssetEntry::derived(&source, dims, AssetVariant::Cover);
        assert_eq!(
            cover.bitmap,
            crate::ui::widgets::cover_bitmap(&source, CARD_MEDIA_ASPECT)
        );
        assert_eq!(cover.variant, AssetVariant::Cover);

        let contain = AssetEntry::derived(&source, dims, AssetVariant::Contain);
        assert_eq!(
            contain.bitmap,
            crate::ui::widgets::contain_bitmap(&source, CARD_MEDIA_ASPECT)
        );
        assert_eq!(contain.variant, AssetVariant::Contain);
    }

    #[test]
    fn asset_cache_tracks_dims_lru_bytes_and_single_entry_budget() {
        let source = two_by_three(); // 24 bytes
        let mut cache = AssetCache::new(48);
        let url = "https://example.test/a.png";
        cache.insert(
            url,
            AssetVariantEntry::derived(&source, Some((2, 3)), AssetVariant::Original),
        );
        assert!(cache.contains(url, AssetVariant::Original));
        assert_eq!(cache.dims(url), Some((2, 3)));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.len_bytes(), 24);
        assert_eq!(cache.get(url, AssetVariant::Original), Some(source.clone()));

        let other = "https://example.test/b.png";
        cache.insert(
            other,
            AssetVariantEntry::derived(&source, Some((2, 3)), AssetVariant::Original),
        );
        assert_eq!(cache.len_bytes(), 48);
        // Touch the first entry so the second becomes the LRU victim.
        assert!(cache.get(url, AssetVariant::Original).is_some());
        let third = "https://example.test/c.png";
        cache.insert(
            third,
            AssetVariantEntry::derived(&source, Some((2, 3)), AssetVariant::Original),
        );
        assert!(!cache.contains(other, AssetVariant::Original));
        assert!(cache.contains(url, AssetVariant::Original));
        assert!(cache.contains(third, AssetVariant::Original));
        assert_eq!(cache.len_bytes(), 48);

        // A single entry larger than the whole budget is skipped.
        let mut tiny = AssetCache::new(23);
        tiny.insert(
            url,
            AssetVariantEntry::derived(&source, None, AssetVariant::Original),
        );
        assert_eq!(tiny.len(), 0);
        assert_eq!(tiny.len_bytes(), 0);
        assert_eq!(tiny.dims(url), None);

        // Removing a URL drops every variant and its dims.
        let mut variants = AssetCache::new(1024);
        variants.insert(
            url,
            AssetVariantEntry::derived(&source, Some((2, 3)), AssetVariant::Original),
        );
        variants.insert(
            url,
            AssetVariantEntry::derived(&source, Some((2, 3)), AssetVariant::Contain),
        );
        assert!(variants.contains(url, AssetVariant::Original));
        assert!(variants.contains(url, AssetVariant::Contain));
        variants.remove_url(url);
        assert!(!variants.contains(url, AssetVariant::Original));
        assert!(!variants.contains(url, AssetVariant::Contain));
        assert_eq!(variants.dims(url), None);
        variants.clear();
        assert_eq!(variants.len(), 0);
        assert_eq!(variants.len_bytes(), 0);
        assert!(variants.is_empty());
    }

    #[test]
    fn avatar_cache_tracks_matches_bytes_and_lru() {
        let first = one_pixel(); // 4 bytes
        let second = two_by_three(); // 24 bytes
        let mut cache = AvatarCache::new(28);
        cache.insert("a", "url-a", first.clone());
        cache.insert("b", "url-b", second.clone());
        assert_eq!(cache.len_bytes(), 28);
        assert!(cache.matches("a", "url-a"));
        assert!(!cache.matches("a", "url-other"));
        assert!(!cache.matches("missing", "url-a"));
        assert_eq!(cache.get("a"), Some(&first));
        // `a` was just touched, so inserting `c` evicts `b`.
        cache.insert("c", "url-c", first.clone());
        assert!(!cache.matches("b", "url-b"));
        assert!(cache.matches("a", "url-a"));
        assert!(cache.matches("c", "url-c"));
        assert_eq!(cache.len_bytes(), 8);

        // Replacing the same user does not double count.
        cache.insert("a", "url-a2", second.clone());
        assert!(cache.matches("a", "url-a2"));
        assert_eq!(cache.len_bytes(), 28);

        // Oversized single entry is skipped.
        let mut tiny = AvatarCache::new(3);
        tiny.insert("x", "url-x", first.clone());
        assert_eq!(tiny.len_bytes(), 0);
        assert!(tiny.get("x").is_none());

        cache.remove("a");
        assert!(cache.matches("a", "url-a2") == false);
        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.len_bytes(), 0);
        assert!(cache.is_empty());
    }

    #[test]
    fn detects_supported_image_headers() {
        assert_eq!(
            detect_format(b"\x89PNG\r\n\x1a\n", "https://x/a"),
            Some("png")
        );
        assert_eq!(
            detect_format(&[0xff, 0xd8, 0xff], "https://x/a"),
            Some("jpeg")
        );
        assert_eq!(detect_format(b"GIF89a", "https://x/a"), Some("gif"));
        assert_eq!(
            detect_format(b"RIFFxxxxWEBPVP8 ", "https://x/a"),
            Some("webp")
        );
        assert_eq!(detect_format(b"nope", "https://x/a.png"), Some("png"));
        assert_eq!(detect_format(b"nope", "https://x/a.bin"), None);
    }

    #[test]
    fn append_limited_enforces_limit_and_leaves_buffer_unchanged() {
        let mut buf = Vec::new();
        assert!(append_limited(&mut buf, b"abc", 5));
        assert!(append_limited(&mut buf, b"de", 5));
        assert_eq!(buf, b"abcde");
        assert!(!append_limited(&mut buf, b"f", 5));
        assert_eq!(buf, b"abcde");
        assert!(!append_limited(&mut buf, b"toolong", 5));
        assert_eq!(buf, b"abcde");
    }

    fn bmp_bytes() -> Vec<u8> {
        let mut out = Vec::new();
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        image::codecs::bmp::BmpEncoder::new(&mut out)
            .encode(
                image.as_raw(),
                image.width(),
                image.height(),
                image::ExtendedColorType::Rgba8,
            )
            .expect("encode bmp");
        out
    }

    #[test]
    fn decode_bitmap_enforces_format_allow_list() {
        let bmp = bmp_bytes();
        assert!(decode_bitmap("png", &bmp, 512).is_none());
        assert!(decode_bitmap("webp", RED_PNG, 512).is_none());
        assert!(decode_bitmap("bmp", &bmp, 512).is_none());
        assert!(decode_bitmap("unknown", RED_PNG, 512).is_none());
        assert!(decode_bitmap("png", RED_PNG, 512).is_some());
    }

    #[test]
    fn decode_bitmap_rejects_oversized_dimensions_before_decode() {
        fn png_header(width: u32, height: u32) -> Vec<u8> {
            let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
            bytes.extend_from_slice(&13u32.to_be_bytes());
            bytes.extend_from_slice(b"IHDR");
            bytes.extend_from_slice(&width.to_be_bytes());
            bytes.extend_from_slice(&height.to_be_bytes());
            bytes.extend_from_slice(&[8, 2, 0, 0, 0]);
            bytes.extend_from_slice(&[0, 0, 0, 0]);
            bytes
        }
        // Side exceeds DECODE_MAX_SIDE.
        assert!(decode_bitmap("png", &png_header(9000, 1), 512).is_none());
        // Side fits 8192 but RGBA allocation exceeds 64 MiB.
        assert!(decode_bitmap("png", &png_header(5000, 5000), 512).is_none());
        // Zero dimension is rejected.
        assert!(decode_bitmap("png", &png_header(0, 1), 512).is_none());
    }

    #[test]
    fn decode_downscales_to_requested_max_side() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_pixel(600, 300, image::Rgba([9, 8, 7, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode png");
        let asset = decode_asset("png", &png).expect("asset");
        assert_eq!(asset.size().0.max(asset.size().1), ASSET_MAX_SIDE);
        let avatar = decode_avatar("png", &png).expect("avatar");
        assert_eq!(avatar.size().0.max(avatar.size().1), AVATAR_MAX_SIDE);
        assert!(avatar.size().0 <= AVATAR_MAX_SIDE && avatar.size().1 <= AVATAR_MAX_SIDE);

        let small = image::RgbaImage::from_pixel(300, 200, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(small)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode png");
        let asset = decode_asset("png", &png).expect("asset");
        assert_eq!(asset.size(), (300, 200));
    }

    #[test]
    fn preview_variant_keeps_more_detail_than_the_card_bitmap() {
        let mut png = Vec::new();
        let image = image::RgbaImage::from_pixel(800, 400, image::Rgba([9, 8, 7, 255]));
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode png");
        let base = temp_base("preview-variant");
        let cache = SessionCache::new_at(&base);
        let url = "https://example.test/preview.png";

        let original =
            decode_and_store_asset_variant(url, "png", &png, AssetVariant::Original, &cache, None)
                .expect("card variant");
        assert_eq!(original.bitmap.size(), (512, 256));

        let preview =
            decode_and_store_asset_variant(url, "png", &png, AssetVariant::Preview, &cache, None)
                .expect("preview variant");
        assert_eq!(preview.bitmap.size(), (800, 400));
        assert_eq!(preview.variant, AssetVariant::Preview);
        assert_eq!(AssetVariant::Preview.cache_tag(), "p");
        assert_eq!(AssetVariant::Preview.max_side(), 4096);
        assert!(ASSET_CACHE_BUDGET_BYTES > (PREVIEW_MAX_SIDE as usize).pow(2) * 4);

        // A cached card bitmap must not satisfy a high-resolution preview.
        let loaded = load_asset_cached_variant(url, AssetVariant::Preview, &cache, None)
            .expect("load preview cache");
        assert_eq!(loaded.bitmap.size(), (800, 400));
        drop(cache);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn response_limits_use_thumbnail_cap_for_thumbnails_host() {
        assert_eq!(
            asset_response_limit("https://thumbnails.resonite.com/thumb/abc.webp"),
            MAX_THUMBNAIL_RESPONSE_BYTES
        );
        let hash = "0123456789abcdef".repeat(4);
        assert_eq!(
            asset_response_limit(&format!("https://assets.resonite.com/{hash}")),
            MAX_ASSET_RESPONSE_BYTES
        );
        assert_eq!(MAX_AVATAR_RESPONSE_BYTES, 4 * 1024 * 1024);
        assert_eq!(MAX_AUDIO_RESPONSE_BYTES, 25 * 1024 * 1024);
    }

    fn hash64() -> String {
        "0123456789abcdef".repeat(4)
    }

    #[test]
    fn image_fetch_url_accepts_known_https_media_hosts() {
        let hash = hash64();
        assert_eq!(
            image_fetch_url(&format!("https://assets.resonite.com/{hash}")),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            image_fetch_url(&format!(
                "https://assets.resonite.com/{}",
                hash.to_uppercase()
            )),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            image_fetch_url(&format!("https://assets.resonite.com/{hash}?download=1")),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        assert_eq!(
            image_fetch_url(&format!("https://assets.resonite.com:443/{hash}")),
            Some(format!("https://assets.resonite.com/{hash}"))
        );
        for url in [
            "https://thumbnails.resonite.com/thumb/abc.webp",
            "https://cdn.discordapp.com/avatars/1/abc.png?size=128",
            "https://media.discordapp.net/attachments/1/2/abc.png",
        ] {
            assert_eq!(image_fetch_url(url), Some(url.to_string()), "{url}");
        }
    }

    #[test]
    fn image_fetch_url_rejects_non_https_unknown_hosts_and_local_targets() {
        let hash = hash64();
        for url in [
            format!("http://assets.resonite.com/{hash}"),
            "http://thumbnails.resonite.com/thumb/abc.webp".to_string(),
            format!("https://assets.resonite.com.evil.test/{hash}"),
            format!("https://localhost/{hash}"),
            format!("https://127.0.0.1/{hash}"),
            format!("https://[::1]/{hash}"),
            format!("https://10.0.0.1/{hash}"),
            format!("https://192.168.1.10/{hash}"),
            format!("https://169.254.169.254/latest/meta-data/{hash}"),
            "https://example.com/avatar.png".to_string(),
            format!("https://user:pass@assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com@evil.test/{hash}"),
            format!("https://assets.resonite.com:8443/{hash}"),
            "https://thumbnails.resonite.com:8080/thumb/abc.webp".to_string(),
            String::new(),
            "/relative/avatar.png".to_string(),
            format!("resdb:///{hash}.webp"),
            "https://".to_string(),
        ] {
            assert_eq!(image_fetch_url(&url), None, "{url}");
        }
    }

    #[test]
    fn image_fetch_url_rejects_invalid_asset_hashes_and_paths() {
        let hash = hash64();
        for url in [
            "https://assets.resonite.com/".to_string(),
            "https://assets.resonite.com/abc".to_string(),
            format!("https://assets.resonite.com/{}", &hash[1..]),
            format!("https://assets.resonite.com/{}g", &hash[1..]),
            format!("https://assets.resonite.com/{hash}.webp"),
            format!("https://assets.resonite.com/{hash}/extra"),
            format!("https://assets.resonite.com/{hash}/"),
            "https://assets.resonite.com/thumb/abc".to_string(),
        ] {
            assert_eq!(image_fetch_url(&url), None, "{url}");
        }
    }

    #[test]
    fn redirect_allowed_shares_the_media_allow_list() {
        let hash = hash64();
        for url in [
            format!("https://assets.resonite.com/{hash}"),
            "https://thumbnails.resonite.com/thumb/abc.webp".to_string(),
            "https://cdn.discordapp.com/avatars/1/abc.png?size=128".to_string(),
            "https://media.discordapp.net/attachments/1/2/abc.png".to_string(),
        ] {
            let parsed = reqwest::Url::parse(&url).expect("valid redirect url");
            assert!(redirect_allowed(&parsed), "{url}");
        }
        for url in [
            format!("http://assets.resonite.com/{hash}"),
            "https://example.com/avatar.png".to_string(),
            "https://localhost/avatar.png".to_string(),
            "https://127.0.0.1/avatar.png".to_string(),
            "https://[::1]/avatar.png".to_string(),
            "https://10.0.0.1/avatar.png".to_string(),
            format!("https://user:pass@assets.resonite.com/{hash}"),
            format!("https://assets.resonite.com:8443/{hash}"),
            format!("https://assets.resonite.com/{}", &hash[1..]),
            format!("https://assets.resonite.com/{hash}.webp"),
            format!("https://assets.resonite.com/{hash}/extra"),
            "https://thumbnails.resonite.com:8080/thumb/abc.webp".to_string(),
        ] {
            let parsed = reqwest::Url::parse(&url).expect("valid redirect url");
            assert!(!redirect_allowed(&parsed), "{url}");
        }
    }

    #[tokio::test]
    async fn fetch_helpers_reject_disallowed_urls_before_network() {
        let hash = hash64();
        assert!(
            fetch_avatar_image(&format!("http://assets.resonite.com/{hash}"))
                .await
                .is_none()
        );
        assert!(
            fetch_avatar_image("https://127.0.0.1/avatar.png")
                .await
                .is_none()
        );
        assert!(
            fetch_asset_image("https://example.com/asset.png")
                .await
                .is_none()
        );
        assert!(
            fetch_asset_image(&format!("https://assets.resonite.com/abc"))
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn decode_permit_can_be_acquired() {
        let permit = decode_permit().await;
        drop(permit);
    }
}
