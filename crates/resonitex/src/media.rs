//! Image decoding and cache hydration helpers.
//!
//! Everything in this module can run on a blocking worker thread: network
//! downloads stay on the Tokio runtime, while decoding, resizing, cover/contain
//! variants and SQLite/session-cache access run through `spawn_blocking` so the
//! render thread never parses or scales pixels.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use cpui::Bitmap;

use crate::session_cache::SessionCache;
use crate::store::Store;

const MAX_IMAGE_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const MAX_AUDIO_RESPONSE_BYTES: usize = 25 * 1024 * 1024;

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

#[derive(Clone)]
pub struct AssetEntry {
    pub original: Bitmap,
    pub cover: Bitmap,
    pub contain: Bitmap,
    pub dims: Option<(u32, u32)>,
}

impl AssetEntry {
    pub fn new(original: Bitmap, dims: Option<(u32, u32)>) -> Self {
        let aspect = crate::ui::widgets::CARD_MEDIA_ASPECT;
        let cover = crate::ui::widgets::cover_bitmap(&original, aspect);
        let contain = crate::ui::widgets::contain_bitmap(&original, aspect);
        Self {
            original,
            cover,
            contain,
            dims,
        }
    }
}

/// Tries the session spill cache first, then the account's persistent image
/// cache; returns `None` on a miss so the caller can fetch from the network.
pub fn load_asset_cached(
    url: &str,
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetEntry> {
    if let Some((bitmap, dims)) = cache.read_asset(url) {
        return Some(AssetEntry::new(bitmap, dims));
    }
    let store_path = store_path?;
    let store = Store::open_background(store_path)?;
    let (format, bytes) = store.cached_image(url)?;
    let bitmap = decode_asset(&format, &bytes)?;
    let dims = crate::inventory::image_dimensions(&bytes);
    cache.write_asset(url, &bitmap, dims);
    Some(AssetEntry::new(bitmap, dims))
}

/// Decodes freshly downloaded bytes, stores them in the session and account
/// caches, and builds the display variants.
pub fn decode_and_store_asset(
    url: &str,
    format: &str,
    bytes: &[u8],
    cache: &SessionCache,
    store_path: Option<&Path>,
) -> Option<AssetEntry> {
    let bitmap = decode_asset(format, bytes)?;
    let dims = crate::inventory::image_dimensions(bytes);
    cache.write_asset(url, &bitmap, dims);
    if let Some(store_path) = store_path
        && let Some(store) = Store::open_background(store_path)
    {
        store.save_image(url, format, bytes);
    }
    Some(AssetEntry::new(bitmap, dims))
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
    let store = Store::open_background(store_path)?;
    let (format, bytes) = store.cached_avatar(user_id, url)?;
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
    if let Some(store_path) = store_path
        && let Some(store) = Store::open_background(store_path)
    {
        store.save_avatar(user_id, url, format, bytes);
    }
    Some(bitmap)
}

pub async fn fetch_asset_image(url: &str) -> Option<(Vec<u8>, &'static str)> {
    let fetch_url = image_fetch_url(url)?;
    fetch_image(&fetch_url, url).await
}

pub async fn fetch_avatar_image(url: &str) -> Option<(Vec<u8>, &'static str)> {
    let fetch_url = image_fetch_url(url)?;
    fetch_image(&fetch_url, url).await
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

async fn fetch_image(fetch_url: &str, original_url: &str) -> Option<(Vec<u8>, &'static str)> {
    let response = image_client()
        .get(fetch_url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = read_limited_body(response, MAX_IMAGE_RESPONSE_BYTES).await?;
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

pub fn decode_bitmap(format: &str, bytes: &[u8], max_side: u32) -> Option<Bitmap> {
    let image_format = match format {
        "png" => image::ImageFormat::Png,
        "jpeg" => image::ImageFormat::Jpeg,
        "gif" => image::ImageFormat::Gif,
        "webp" => image::ImageFormat::WebP,
        _ => return None,
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), image_format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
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
    decode_bitmap(format, bytes, 192)
}

pub fn decode_asset(format: &str, bytes: &[u8]) -> Option<Bitmap> {
    decode_bitmap(format, bytes, 512)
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

    #[test]
    fn decoded_asset_round_trips_through_the_session_cache() {
        let base =
            std::env::temp_dir().join(format!("resonitex-media-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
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
}
