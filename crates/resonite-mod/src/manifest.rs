use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use semver::Version;
use serde::Deserialize;
use tracing::{info, warn};

use crate::error::{Error, Result};
use crate::models::{Mod, ModArtifact, ModAuthor, ModIndex, ModVersion};

pub const MANIFEST_URL: &str = "https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json";
pub const DEFAULT_STALE_AFTER: Duration = Duration::from_secs(60 * 60 * 6);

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
        let response = self.http.get(&self.config.url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Error::Http(status));
        }
        let json = response.text().await?;
        if let Some(cache) = self.config.cache_path.as_ref()
            && let Err(error) = write_cache(cache, &json).await
        {
            warn!(path = %cache.display(), %error, "unable to write manifest cache");
        }
        Ok(json)
    }

    /// Read a fresh cache, otherwise download. On a stale cache, a failed
    /// download falls back to the cached copy.
    pub async fn retrieve(&self) -> Result<String> {
        let Some(cache) = self.config.cache_path.as_ref() else {
            return self.download().await;
        };
        let meta = match tokio::fs::metadata(cache).await {
            Ok(meta) => meta,
            Err(error) => {
                warn!(path = %cache.display(), %error, "manifest cache unavailable; downloading");
                return self.download().await;
            }
        };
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
                    Err(error) => warn!(%error, "manifest refresh failed; using stale cache"),
                }
            }
        }
        match tokio::fs::read_to_string(cache).await {
            Ok(json) => Ok(json),
            Err(error) => {
                warn!(path = %cache.display(), %error, "unable to read manifest cache; downloading");
                self.download().await
            }
        }
    }

    pub fn parse(&self, json: &str) -> Result<ManifestData> {
        Ok(serde_json::from_str(json)?)
    }
}

async fn write_cache(path: &std::path::Path, json: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    tokio::fs::write(&tmp, json.as_bytes()).await?;
    if let Err(error) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(error);
    }
    Ok(())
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

    #[test]
    fn fresh_cache_is_used_without_network() {
        let path = std::env::temp_dir().join(format!(
            "resonite-mod-manifest-cache-{}.json",
            std::process::id()
        ));
        std::fs::write(&path, SAMPLE).unwrap();
        let config = ManifestConfig::default()
            .with_url("http://127.0.0.1:1/manifest.json")
            .with_cache(&path);
        let client = ManifestClient::new(config, reqwest::Client::new());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let json = runtime.block_on(client.retrieve()).unwrap();
        assert_eq!(json, SAMPLE);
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
