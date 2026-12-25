use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::paths::destination_within;

pub const UNRECOGNIZED_GROUP: &str = "dev.gawdl3y.resolute.unrecognized";
pub const UNKNOWN_VERSION_TEXT: &str = "0.0.0-unknown";
pub const UNRECOGNIZED_ARTIFACT_BASE_URL: &str = "resolute://unrecognized/artifact";

pub type ModIndex = BTreeMap<String, Mod>;
pub type DependencyMap = HashMap<String, String>;

pub fn unknown_version() -> Version {
    Version::parse(UNKNOWN_VERSION_TEXT).expect("static semver")
}

pub fn unrecognized_id(install_location: &str, filename: &str) -> String {
    let artifact_path = Path::new(filename);
    let stem = artifact_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(filename);
    let slug = stem.replace(' ', "-");
    let mut hasher = Sha256::new();
    hasher.update(install_location.as_bytes());
    hasher.update(b"/");
    hasher.update(filename.as_bytes());
    let hash = hex::encode(hasher.finalize());
    format!("{UNRECOGNIZED_GROUP}.{slug}.{}", &hash[..8])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Mod {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub authors: Vec<ModAuthor>,
    pub source_location: Option<String>,
    pub website: Option<String>,
    pub tags: Option<Vec<String>>,
    pub flags: Option<Vec<String>>,
    pub platforms: Option<Vec<String>>,
    pub versions: BTreeMap<Version, ModVersion>,
    pub installed_version: Option<Version>,
    pub active: bool,
}

impl Mod {
    pub fn latest_semver(&self) -> Option<&Version> {
        self.versions.keys().next_back()
    }

    pub fn latest_version(&self) -> Option<&ModVersion> {
        self.versions.values().next_back()
    }

    pub fn has_update(&self) -> bool {
        let (Some(installed), Some(latest)) = (&self.installed_version, self.latest_semver())
        else {
            return false;
        };
        latest > installed
    }

    pub fn is_unrecognized(&self) -> bool {
        self.id.starts_with(UNRECOGNIZED_GROUP)
    }

    pub fn is_deprecated(&self) -> bool {
        self.flags
            .as_ref()
            .is_some_and(|flags| flags.iter().any(|flag| flag == "deprecated"))
    }

    pub fn is_installed(&self) -> bool {
        self.installed_version.is_some()
    }

    pub fn installed_version_data(&self) -> Option<&ModVersion> {
        self.installed_version
            .as_ref()
            .and_then(|version| self.versions.get(version))
    }

    pub fn selected_version(&self, selected: Option<&Version>) -> Option<&Version> {
        if let Some(selected) = selected
            && let Some((key, _)) = self.versions.get_key_value(selected)
        {
            return Some(key);
        }
        self.latest_semver()
    }

    pub fn new_unrecognized(filename: &str, install_location: &str, sha256: &str) -> Self {
        let artifact = ModArtifact::new_unrecognized(filename, install_location, sha256);
        let version = ModVersion::new_unrecognized(artifact);
        let semver = version.semver.clone();
        let artifact_path = Path::new(filename);
        let stem = artifact_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(filename);
        let mut versions = BTreeMap::new();
        versions.insert(semver.clone(), version);
        Self {
            id: unrecognized_id(install_location, filename),
            name: stem.to_owned(),
            description: format!("Unrecognized mod discovered in {install_location}"),
            category: "Unrecognized".to_owned(),
            authors: vec![ModAuthor::unknown()],
            source_location: None,
            website: None,
            tags: Some(vec!["unrecognized".to_owned()]),
            flags: None,
            platforms: None,
            versions,
            installed_version: Some(semver),
            active: true,
        }
    }
}

impl fmt::Display for Mod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ModAuthor {
    pub name: String,
    pub url: Option<String>,
    pub icon: Option<String>,
    pub support: Option<String>,
}

impl ModAuthor {
    pub fn unknown() -> Self {
        Self {
            name: "Unknown".to_owned(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModVersion {
    pub semver: Version,
    pub artifacts: Vec<ModArtifact>,
    pub dependencies: DependencyMap,
    pub conflicts: DependencyMap,
    pub release_url: Option<String>,
    pub changelog: Option<String>,
}

impl Default for ModVersion {
    fn default() -> Self {
        Self {
            semver: Version::new(0, 0, 0),
            artifacts: Vec::new(),
            dependencies: DependencyMap::new(),
            conflicts: DependencyMap::new(),
            release_url: None,
            changelog: None,
        }
    }
}

impl ModVersion {
    pub fn is_unrecognized(&self) -> bool {
        self.semver == unknown_version()
    }

    pub fn new_unrecognized(artifact: ModArtifact) -> Self {
        Self {
            semver: unknown_version(),
            artifacts: vec![artifact],
            dependencies: DependencyMap::new(),
            conflicts: DependencyMap::new(),
            release_url: None,
            changelog: None,
        }
    }

    pub fn new_unrecognized_with_artifacts(artifacts: Vec<ModArtifact>) -> Self {
        Self {
            semver: unknown_version(),
            artifacts,
            dependencies: DependencyMap::new(),
            conflicts: DependencyMap::new(),
            release_url: None,
            changelog: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ModArtifact {
    pub url: String,
    pub sha256: String,
    pub filename: Option<String>,
    pub install_location: Option<String>,
}

impl ModArtifact {
    /// Build an artifact whose URL is a marker for a file already on disk.
    pub fn new_unrecognized(filename: &str, install_location: &str, sha256: &str) -> Self {
        let install_location = if install_location.starts_with('/') {
            install_location.to_owned()
        } else {
            format!("/{install_location}")
        };
        let url = format!(
            "{UNRECOGNIZED_ARTIFACT_BASE_URL}{}/{}",
            install_location.trim_end_matches('/'),
            filename
        );
        Self {
            url,
            sha256: sha256.to_owned(),
            filename: Some(filename.to_owned()),
            install_location: Some(install_location),
        }
    }

    pub fn from_manifest(value: &crate::manifest::ManifestEntryArtifact, category: &str) -> Self {
        let install_location = value
            .install_location
            .clone()
            .or_else(|| (category == "Plugins").then(|| "/Libraries".to_owned()));
        Self {
            url: value.url.clone(),
            sha256: value.sha256.clone(),
            filename: value.filename.clone(),
            install_location,
        }
    }

    pub fn inferred_filename(&self) -> Option<String> {
        let url = reqwest::Url::parse(&self.url).ok()?;
        let segment = url.path_segments()?.next_back()?;
        (!segment.is_empty()).then(|| segment.to_owned())
    }

    pub fn usable_filename(&self) -> Result<String> {
        if let Some(filename) = self.filename.as_ref().filter(|name| !name.is_empty()) {
            crate::paths::validate_filename(filename)?;
            return Ok(filename.clone());
        }
        let inferred = self.inferred_filename().ok_or_else(|| {
            Error::Path(format!("unable to infer filename from url: {}", self.url))
        })?;
        crate::paths::validate_filename(&inferred)?;
        Ok(inferred)
    }

    pub fn dest_within(&self, base_path: impl AsRef<Path>) -> Result<PathBuf> {
        let filename = self.usable_filename()?;
        destination_within(
            base_path.as_ref(),
            self.install_location.as_deref(),
            &filename,
        )
    }

    pub fn is_unrecognized(&self) -> bool {
        self.url.starts_with(UNRECOGNIZED_ARTIFACT_BASE_URL)
    }

    pub fn tmp_dest(dest: impl AsRef<Path>) -> Result<PathBuf> {
        suffix_dest(dest.as_ref(), ".new")
    }

    pub fn old_dest(dest: impl AsRef<Path>) -> Result<PathBuf> {
        suffix_dest(dest.as_ref(), ".old")
    }

    pub fn display_name(&self) -> String {
        self.filename
            .clone()
            .or_else(|| self.inferred_filename())
            .unwrap_or_else(|| self.url.clone())
    }
}

fn suffix_dest(dest: &Path, suffix: &str) -> Result<PathBuf> {
    let Some(filename) = dest.file_name() else {
        return Err(Error::Path(format!(
            "unable to build temporary destination for {}",
            dest.display()
        )));
    };
    let mut filename = filename.to_os_string();
    filename.push(suffix);
    Ok(dest.with_file_name(filename))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artifact() -> ModArtifact {
        ModArtifact {
            url: "https://example.com/releases/Mod.dll".into(),
            sha256: "abc".into(),
            filename: None,
            install_location: None,
        }
    }

    #[test]
    fn infers_filename_and_default_destination() {
        let artifact = artifact();
        assert_eq!(artifact.usable_filename().unwrap(), "Mod.dll");
        assert_eq!(
            artifact.dest_within("/tmp/resonite").unwrap(),
            PathBuf::from("/tmp/resonite/rml_mods/Mod.dll")
        );
    }

    #[test]
    fn unknown_versions_sort_after_real_versions() {
        let mut m = Mod::default();
        m.versions.insert(
            Version::parse("1.0.0").unwrap(),
            ModVersion {
                semver: Version::parse("1.0.0").unwrap(),
                ..Default::default()
            },
        );
        m.versions.insert(unknown_version(), ModVersion::default());
        assert_eq!(m.latest_semver().unwrap().to_string(), "1.0.0");
        assert!(m.versions.contains_key(&unknown_version()));
    }

    #[test]
    fn unrecognized_ids_do_not_collide_for_same_stem() {
        let a = unrecognized_id("rml_mods", "Foo.dll");
        let b = unrecognized_id("rml_libs", "Foo.dll");
        assert_ne!(a, b);
        assert!(a.starts_with(UNRECOGNIZED_GROUP));
    }

    #[test]
    fn disabled_suffix_is_kept_as_real_filename() {
        let m = Mod::new_unrecognized("Foo.dll.disabled", "rml_mods", "abc");
        let artifact = &m.latest_version().unwrap().artifacts[0];
        assert_eq!(artifact.usable_filename().unwrap(), "Foo.dll.disabled");
        assert!(
            artifact
                .dest_within("/tmp/resonite")
                .unwrap()
                .ends_with("Foo.dll.disabled")
        );
    }

    #[test]
    fn usable_filename_rejects_traversal_while_display_name_never_fails() {
        for filename in ["../Mod.dll", "sub/Mod.dll", "sub\\Mod.dll", ".", ".."] {
            let artifact = ModArtifact {
                filename: Some(filename.to_owned()),
                ..artifact()
            };
            assert!(artifact.usable_filename().is_err(), "{filename:?}");
            assert!(artifact.dest_within("/tmp/resonite").is_err());
            assert_eq!(artifact.display_name(), filename);
        }
        let inferred = ModArtifact {
            url: "https://example.com/".into(),
            filename: None,
            ..artifact()
        };
        assert!(inferred.usable_filename().is_err());
        assert_eq!(inferred.display_name(), "https://example.com/");
    }

    #[test]
    fn models_compare_by_value() {
        let a = ModArtifact {
            filename: Some("Mod.dll".into()),
            ..artifact()
        };
        let b = a.clone();
        assert_eq!(a, b);
        let mut c = a.clone();
        c.sha256 = "different".into();
        assert_ne!(a, c);
    }
}
