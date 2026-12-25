use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use semver::Version;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::error::{Error, Result};
use crate::models::{Mod, ModArtifact, ModAuthor, ModIndex, ModVersion};

pub const MANIFEST_URL: &str = "https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json";
pub const DEFAULT_STALE_AFTER: Duration = Duration::from_secs(60 * 60 * 6);
pub const MANIFEST_TIMEOUT: Duration = Duration::from_secs(60);
const CACHE_SCHEMA_VERSION: u32 = 1;
static CACHE_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheEnvelope {
    schema_version: u32,
    url: String,
    manifest: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CacheEnvelopeRef<'a> {
    schema_version: u32,
    url: &'a str,
    manifest: &'a str,
}

#[derive(Debug, Clone)]
pub struct ManifestConfig {
    pub url: String,
    pub cache_path: Option<PathBuf>,
    pub cache_stale_after: Option<Duration>,
}

impl Default for ManifestConfig {
    fn default() -> Self {
        Self {
            url: MANIFEST_URL.to_owned(),
            cache_path: None,
            cache_stale_after: Some(DEFAULT_STALE_AFTER),
        }
    }
}

impl ManifestConfig {
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    pub fn with_cache(mut self, path: impl Into<PathBuf>) -> Self {
        self.cache_path = Some(path.into());
        self
    }

    pub fn with_stale_after(mut self, duration: Duration) -> Self {
        self.cache_stale_after = Some(duration);
        self
    }

    pub fn set_url(&mut self, url: Option<&str>) -> Result<()> {
        let candidate = url.map(str::trim).filter(|url| !url.is_empty());
        if let Some(url) = candidate {
            let parsed = reqwest::Url::parse(url)
                .map_err(|_| Error::Path(format!("invalid manifest URL: {url}")))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err(Error::Path(format!(
                    "manifest URL must use http or https: {url}"
                )));
            }
            self.url = parsed.to_string();
        } else {
            self.url = MANIFEST_URL.to_owned();
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ManifestClient {
    config: ManifestConfig,
    http: reqwest::Client,
}

impl ManifestClient {
    pub fn new(config: ManifestConfig, http: reqwest::Client) -> Self {
        Self { config, http }
    }

    /// Fetch the manifest and update the cache on success. A cache write
    /// failure is logged but does not discard a valid response.
    pub async fn download(&self) -> Result<String> {
        info!(url = %self.config.url, "downloading mod manifest");
        let json = tokio::time::timeout(MANIFEST_TIMEOUT, async {
            let response = self.http.get(&self.config.url).send().await?;
            let status = response.status();
            if !status.is_success() {
                return Err(Error::Http(status));
            }
            Ok::<String, Error>(response.text().await?)
        })
        .await
        .map_err(|_| {
            Error::Timeout(format!(
                "manifest download from {} timed out after {}s",
                self.config.url,
                MANIFEST_TIMEOUT.as_secs()
            ))
        })??;
        if let Some(cache) = self.config.cache_path.as_ref()
            && let Err(error) = write_cache(cache, &self.config.url, &json)
        {
            warn!(path = %cache.display(), %error, "unable to write manifest cache");
        }
        Ok(json)
    }

    /// Read a fresh cache, otherwise download. On a stale cache, a failed
    /// download falls back to the cached copy only when its URL matches.
    pub async fn retrieve(&self) -> Result<String> {
        let Some(cache) = self.config.cache_path.as_ref() else {
            return self.download().await;
        };
        let loaded = {
            let path = cache.clone();
            tokio::task::spawn_blocking(move || read_cache(&path)).await
        };
        let (envelope, meta) = match loaded {
            Ok(CacheLookup::Loaded { envelope, meta }) => (envelope, meta),
            Ok(CacheLookup::NotFound) => return self.download().await,
            Ok(CacheLookup::Io(error)) => {
                warn!(
                    path = %cache.display(),
                    %error,
                    "unable to read manifest cache; downloading"
                );
                return self.download().await;
            }
            Ok(CacheLookup::Invalid(error)) => {
                warn!(
                    path = %cache.display(),
                    %error,
                    "manifest cache format unrecognized; downloading"
                );
                return self.download().await;
            }
            Err(error) => {
                warn!(
                    path = %cache.display(),
                    %error,
                    "manifest cache read task failed; downloading"
                );
                return self.download().await;
            }
        };
        if envelope.schema_version != CACHE_SCHEMA_VERSION {
            warn!(
                path = %cache.display(),
                schema = envelope.schema_version,
                "manifest cache schema unsupported; downloading"
            );
            return self.download().await;
        }
        if envelope.url != self.config.url {
            warn!(
                path = %cache.display(),
                cached_url = %envelope.url,
                requested_url = %self.config.url,
                "manifest cache URL mismatch; downloading"
            );
            return self.download().await;
        }
        if let Some(stale_after) = self.config.cache_stale_after {
            let stale = meta
                .modified()
                .ok()
                .and_then(|modified| modified.checked_add(stale_after))
                .is_some_and(|threshold| SystemTime::now() > threshold);
            if stale {
                info!("manifest cache is stale; refreshing");
                match self.download().await {
                    Ok(json) => return Ok(json),
                    Err(error) => {
                        warn!(%error, "manifest refresh failed; using matching stale cache");
                        return Ok(envelope.manifest);
                    }
                }
            }
        }
        Ok(envelope.manifest)
    }

    pub fn parse(&self, json: &str) -> Result<ManifestData> {
        Ok(serde_json::from_str(json)?)
    }
}

enum CacheLookup {
    Loaded {
        envelope: CacheEnvelope,
        meta: std::fs::Metadata,
    },
    NotFound,
    Io(std::io::Error),
    Invalid(serde_json::Error),
}

fn read_cache(path: &Path) -> CacheLookup {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CacheLookup::NotFound;
        }
        Err(error) => return CacheLookup::Io(error),
    };
    let meta = match file.metadata() {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CacheLookup::NotFound;
        }
        Err(error) => return CacheLookup::Io(error),
    };
    let reader = BufReader::new(file);
    match serde_json::from_reader::<_, CacheEnvelope>(reader) {
        Ok(envelope) => CacheLookup::Loaded { envelope, meta },
        Err(error) if error.is_io() => {
            CacheLookup::Io(std::io::Error::new(std::io::ErrorKind::Other, error))
        }
        Err(error) => CacheLookup::Invalid(error),
    }
}

fn write_cache(path: &Path, url: &str, json: &str) -> std::io::Result<()> {
    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "manifest cache path has no filename",
        )
    })?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let seq = CACHE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = file_name.to_os_string();
    tmp_name.push(format!(".tmp.{}.{}", std::process::id(), seq));
    let tmp = path.with_file_name(tmp_name);
    let result = (|| -> std::io::Result<()> {
        let file = File::create(&tmp)?;
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(
            &mut writer,
            &CacheEnvelopeRef {
                schema_version: CACHE_SCHEMA_VERSION,
                url,
                manifest: json,
            },
        )
        .map_err(std::io::Error::other)?;
        writer.flush()?;
        drop(writer);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifestData {
    pub objects: HashMap<String, ManifestObject>,
    pub schema_version: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestObject {
    pub author: HashMap<String, ManifestAuthor>,
    pub entries: HashMap<String, ManifestEntry>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestAuthor {
    pub url: Option<String>,
    pub icon: Option<String>,
    pub support: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifestEntry {
    pub name: String,
    pub description: String,
    pub category: String,
    pub source_location: Option<String>,
    pub website: Option<String>,
    pub tags: Option<Vec<String>>,
    pub flags: Option<Vec<String>>,
    pub platforms: Option<Vec<String>>,
    pub additional_authors: Option<HashMap<String, ManifestAuthor>>,
    pub versions: HashMap<Version, ManifestEntryVersion>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifestEntryVersion {
    pub artifacts: Vec<ManifestEntryArtifact>,
    pub dependencies: Option<HashMap<String, ManifestDependency>>,
    pub conflicts: Option<HashMap<String, ManifestDependency>>,
    pub release_url: Option<String>,
    pub changelog: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ManifestEntryArtifact {
    pub url: String,
    pub sha256: String,
    pub filename: Option<String>,
    pub install_location: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ManifestDependency {
    pub version: String,
}

pub fn load_manifest(data: ManifestData) -> ModIndex {
    let mut index = ModIndex::new();
    for object in data.objects.into_values() {
        let group_authors = build_authors(object.author);
        for (id, entry) in object.entries {
            let mut authors = group_authors.clone();
            if let Some(additional) = entry.additional_authors {
                authors.extend(build_authors(additional));
            }
            authors.sort_by(|a, b| a.name.cmp(&b.name));

            let mut versions = BTreeMap::new();
            for (version, raw) in entry.versions {
                let dependencies = dependency_map(raw.dependencies);
                let conflicts = dependency_map(raw.conflicts);
                let artifacts = raw
                    .artifacts
                    .iter()
                    .map(|artifact| ModArtifact::from_manifest(artifact, &entry.category))
                    .collect();
                versions.insert(
                    version.clone(),
                    ModVersion {
                        semver: version,
                        artifacts,
                        dependencies,
                        conflicts,
                        release_url: raw.release_url,
                        changelog: raw.changelog,
                    },
                );
            }

            let rmod = Mod {
                id: id.clone(),
                name: entry.name,
                description: entry.description,
                category: entry.category,
                authors,
                source_location: entry.source_location,
                website: entry.website,
                tags: entry.tags,
                flags: entry.flags,
                platforms: entry.platforms,
                versions,
                installed_version: None,
                active: false,
            };
            index.insert(id, rmod);
        }
    }
    index
}

fn build_authors(authors: HashMap<String, ManifestAuthor>) -> Vec<ModAuthor> {
    authors
        .into_iter()
        .map(|(name, author)| ModAuthor {
            name,
            url: author.url,
            icon: author.icon,
            support: author.support,
        })
        .collect()
}

fn dependency_map(value: Option<HashMap<String, ManifestDependency>>) -> HashMap<String, String> {
    value
        .unwrap_or_default()
        .into_iter()
        .map(|(id, dependency)| (id, dependency.version))
        .collect()
}

impl Mod {
    #[cfg(test)]
    fn version(&self, text: &str) -> Option<&ModVersion> {
        let version = Version::parse(text).ok()?;
        self.versions.get(&version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
      "schemaVersion": "1",
      "objects": {
        "group": {
          "author": {"Group": {"url": "https://example.com"}},
          "entries": {
            "com.example.plugin": {
              "name": "Example Plugin",
              "description": "Does things",
              "category": "Plugins",
              "tags": ["tools"],
              "flags": ["deprecated"],
              "additionalAuthors": {"Extra": {}},
              "versions": {
                "1.2.3": {
                  "artifacts": [{
                    "url": "https://example.com/Example.dll",
                    "sha256": "ABC",
                    "filename": "Example.dll"
                  }],
                  "dependencies": {"com.example.dep": {"version": "^1.0"}},
                  "releaseUrl": "https://example.com/release"
                },
                "1.0.0": {"artifacts": []}
              }
            }
          }
        }
      }
    }"#;

    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    static NEXT_CACHE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    fn temp_cache(name: &str) -> PathBuf {
        let id = NEXT_CACHE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "resonite-mod-manifest-cache-{}-{name}-{id}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn write_envelope(path: &Path, url: &str, manifest: &str) {
        let envelope = CacheEnvelope {
            schema_version: CACHE_SCHEMA_VERSION,
            url: url.to_owned(),
            manifest: manifest.to_owned(),
        };
        std::fs::write(path, serde_json::to_vec(&envelope).unwrap()).unwrap();
    }

    fn serve_manifest_once(body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let body = body.as_bytes().to_vec();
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
        format!("http://{addr}/manifest.json")
    }

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn fresh_cache_is_used_without_network() {
        let path = temp_cache("fresh");
        let url = "http://127.0.0.1:1/manifest.json";
        write_envelope(&path, url, SAMPLE);
        let config = ManifestConfig::default().with_url(url).with_cache(&path);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fresh_cache_with_mismatched_url_downloads_and_errors_when_unreachable() {
        let path = temp_cache("mismatch");
        write_envelope(&path, "https://example.com/other.json", SAMPLE);
        let config = ManifestConfig::default()
            .with_url("http://127.0.0.1:1/manifest.json")
            .with_cache(&path)
            .with_stale_after(Duration::from_secs(3600));
        let client = ManifestClient::new(config, reqwest::Client::new());
        assert!(runtime().block_on(client.retrieve()).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stale_cache_with_matching_url_falls_back_when_refresh_fails() {
        let path = temp_cache("stale");
        let url = "http://127.0.0.1:1/manifest.json";
        write_envelope(&path, url, SAMPLE);
        std::thread::sleep(Duration::from_millis(10));
        let config = ManifestConfig::default()
            .with_url(url)
            .with_cache(&path)
            .with_stale_after(Duration::ZERO);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stale_cache_with_mismatched_url_does_not_fall_back() {
        let path = temp_cache("stale-mismatch");
        write_envelope(&path, "https://example.com/other.json", SAMPLE);
        std::thread::sleep(Duration::from_millis(10));
        let config = ManifestConfig::default()
            .with_url("http://127.0.0.1:1/manifest.json")
            .with_cache(&path)
            .with_stale_after(Duration::ZERO);
        let client = ManifestClient::new(config, reqwest::Client::new());
        assert!(runtime().block_on(client.retrieve()).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_raw_cache_is_ignored() {
        let path = temp_cache("legacy");
        std::fs::write(&path, SAMPLE).unwrap();
        let config = ManifestConfig::default()
            .with_url("http://127.0.0.1:1/manifest.json")
            .with_cache(&path)
            .with_stale_after(Duration::from_secs(3600));
        let client = ManifestClient::new(config, reqwest::Client::new());
        assert!(runtime().block_on(client.retrieve()).is_err());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn cache_round_trip_reads_written_envelope() {
        let path = temp_cache("roundtrip");
        let url = "http://127.0.0.1:1/manifest.json";
        write_cache(&path, url, SAMPLE).unwrap();
        let config = ManifestConfig::default().with_url(url).with_cache(&path);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stale_cache_round_trip_falls_back_to_cached_manifest() {
        let path = temp_cache("stale-roundtrip");
        let url = "http://127.0.0.1:1/manifest.json";
        write_cache(&path, url, SAMPLE).unwrap();
        std::thread::sleep(Duration::from_millis(10));
        let config = ManifestConfig::default()
            .with_url(url)
            .with_cache(&path)
            .with_stale_after(Duration::ZERO);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn successful_download_writes_url_tagged_envelope() {
        let path = temp_cache("download");
        let url = serve_manifest_once(SAMPLE);
        let config = ManifestConfig::default()
            .with_url(url.clone())
            .with_cache(&path);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.download()).unwrap();
        assert_eq!(json, SAMPLE);
        let envelope: CacheEnvelope =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(envelope.schema_version, 1);
        assert_eq!(envelope.url, url);
        assert_eq!(envelope.manifest, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stale_matching_cache_refresh_updates_cache_on_success() {
        let path = temp_cache("refresh");
        let url = serve_manifest_once(SAMPLE);
        write_envelope(&path, &url, r#"{"objects":{}}"#);
        std::thread::sleep(Duration::from_millis(10));
        let config = ManifestConfig::default()
            .with_url(url.clone())
            .with_cache(&path)
            .with_stale_after(Duration::ZERO);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let json = runtime().block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
        let envelope: CacheEnvelope =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(envelope.url, url);
        assert_eq!(envelope.manifest, SAMPLE);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejects_non_http_manifest_urls() {
        let mut config = ManifestConfig::default();
        assert!(config.set_url(Some("file:///tmp/manifest.json")).is_err());
        assert!(config.set_url(Some("not a url")).is_err());
        assert!(
            config
                .set_url(Some("https://example.com/manifest.json"))
                .is_ok()
        );
        assert!(config.set_url(None).is_ok());
        assert_eq!(config.url, MANIFEST_URL);
    }

    #[test]
    fn parses_and_builds_models() {
        let client = ManifestClient::new(ManifestConfig::default(), reqwest::Client::new());
        let data = client.parse(SAMPLE).unwrap();
        let index = load_manifest(data);
        let rmod = index.get("com.example.plugin").unwrap();
        assert_eq!(rmod.name, "Example Plugin");
        assert_eq!(rmod.authors.len(), 2);
        assert_eq!(rmod.version("1.2.3").unwrap().semver.to_string(), "1.2.3");
        assert_eq!(rmod.latest_semver().unwrap().to_string(), "1.2.3");
        assert_eq!(
            rmod.latest_version().unwrap().artifacts[0]
                .install_location
                .as_deref(),
            Some("/Libraries")
        );
        assert_eq!(
            rmod.latest_version().unwrap().dependencies["com.example.dep"],
            "^1.0"
        );
        assert!(rmod.is_deprecated());
        assert!(!rmod.has_update());
    }
}
