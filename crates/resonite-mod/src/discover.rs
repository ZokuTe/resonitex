use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tracing::{debug, error, trace};

use crate::error::{Error, Result};
use crate::models::{Mod, ModArtifact, ModIndex, ModVersion, unknown_version};

/// Find installed mods under a Resonite directory.
///
/// 1. Match artifact paths and SHA-256 checksums (exact content).
/// 2. Scan `rml_mods` and `rml_libs` filenames, keeping unrecognized files as
///    first-class mods so they remain visible and removable.
pub fn discover_mods(base_path: &Path, index: &ModIndex) -> Result<ModIndex> {
    if !base_path.is_dir() {
        return Err(Error::MissingBase(base_path.to_path_buf()));
    }
    let mut checksums = HashMap::new();
    let mut discovered = mods_by_checksum_with_cache(base_path, index, &mut checksums)?;
    let by_name = mods_by_filename_with_cache(base_path, index, Some(&discovered), &mut checksums)?;
    discovered.extend(by_name);
    Ok(discovered)
}

pub fn mods_by_checksum(base_path: &Path, index: &ModIndex) -> Result<ModIndex> {
    let mut checksums = HashMap::new();
    mods_by_checksum_with_cache(base_path, index, &mut checksums)
}

fn mods_by_checksum_with_cache(
    base_path: &Path,
    index: &ModIndex,
    checksums: &mut HashMap<PathBuf, String>,
) -> Result<ModIndex> {
    let mut discovered = ModIndex::new();

    'mods: for (id, rmod) in index {
        for (semver, version) in rmod.versions.iter().rev() {
            trace!(%id, %semver, "checking installed mod version");
            if version.artifacts.is_empty() {
                continue;
            }
            let mut matches = true;
            for artifact in &version.artifacts {
                let path = match artifact.dest_within(base_path) {
                    Ok(path) => path,
                    Err(error) => {
                        trace!(%id, %semver, %error, "artifact destination unavailable");
                        matches = false;
                        break;
                    }
                };
                let actual = if let Some(cached) = checksums.get(&path) {
                    Some(cached.clone())
                } else {
                    match hash_file_sync(&path) {
                        Ok(hash) => {
                            checksums.insert(path.clone(), hash.clone());
                            Some(hash)
                        }
                        Err(_) => None,
                    }
                };
                let Some(actual) = actual else {
                    trace!(%id, %semver, path = %path.display(), "artifact file missing");
                    matches = false;
                    break;
                };
                if actual != artifact.sha256.to_lowercase() {
                    trace!(%id, %semver, path = %path.display(), expected = %artifact.sha256, actual = %actual, "artifact checksum mismatch");
                    matches = false;
                    break;
                }
            }
            if matches {
                debug!(%id, %semver, "discovered installed mod by checksum");
                let mut found = rmod.clone();
                found.installed_version = Some(semver.clone());
                discovered.insert(id.clone(), found);
                continue 'mods;
            }
        }
    }
    Ok(discovered)
}

pub fn mods_by_filename(
    base_path: &Path,
    index: &ModIndex,
    already_discovered: Option<&ModIndex>,
) -> Result<ModIndex> {
    let mut checksums = HashMap::new();
    mods_by_filename_with_cache(base_path, index, already_discovered, &mut checksums)
}

fn mods_by_filename_with_cache(
    base_path: &Path,
    index: &ModIndex,
    already_discovered: Option<&ModIndex>,
    checksums: &mut HashMap<PathBuf, String>,
) -> Result<ModIndex> {
    let mut discovered = ModIndex::new();
    let mut matched_names: HashSet<OsString> = HashSet::new();
    if let Some(already) = already_discovered {
        for rmod in already.values() {
            let Some(version) = rmod.installed_version_data() else {
                continue;
            };
            for artifact in &version.artifacts {
                if let Ok(name) = artifact.usable_filename() {
                    matched_names.insert(OsString::from(name));
                }
            }
        }
    }

    for dirname in ["rml_mods", "rml_libs"] {
        let path = base_path.join(dirname);
        let entries = match fs::read_dir(&path) {
            Ok(entries) => entries,
            Err(error) => {
                debug!(path = %path.display(), %error, "mod scan directory unavailable");
                continue;
            }
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();

        for artifact_path in files {
            let artifact_path = crate::paths::clean_path(&artifact_path);
            let Some(filename_os) = artifact_path.file_name().map(ToOwned::to_owned) else {
                continue;
            };
            if matched_names.contains(&filename_os) {
                continue;
            }
            let Some(filename) = filename_os.to_str() else {
                error!(path = %artifact_path.display(), "mod filename is not valid UTF-8");
                continue;
            };
            let sha256 = if let Some(cached) = checksums.get(&artifact_path) {
                cached.clone()
            } else {
                match hash_file_sync(&artifact_path) {
                    Ok(hash) => {
                        checksums.insert(artifact_path.clone(), hash.clone());
                        hash
                    }
                    Err(error) => {
                        error!(path = %artifact_path.display(), %error, "unable to hash discovered mod file");
                        continue;
                    }
                }
            };
            let artifact = ModArtifact::new_unrecognized(filename, dirname, &sha256);

            if let Some(known) = find_known_mod(index, &filename_os) {
                let mut rmod = known.clone();
                let unknown = unknown_version();
                let entry = rmod
                    .versions
                    .entry(unknown.clone())
                    .or_insert_with(|| ModVersion::new_unrecognized_with_artifacts(Vec::new()));
                if !entry
                    .artifacts
                    .iter()
                    .any(|existing| existing.url == artifact.url)
                {
                    entry.artifacts.push(artifact);
                }
                rmod.installed_version = Some(unknown);
                debug!(id = %rmod.id, filename, "discovered known mod by filename");
                let id = rmod.id.clone();
                discovered.insert(id, rmod);
                matched_names.insert(filename_os);
            } else {
                let rmod = Mod::new_unrecognized(filename, dirname, &sha256);
                debug!(id = %rmod.id, filename, "discovered unrecognized mod");
                let id = rmod.id.clone();
                discovered.insert(id, rmod);
                matched_names.insert(filename_os);
            }
        }
    }
    Ok(discovered)
}

fn find_known_mod<'a>(index: &'a ModIndex, filename: &OsString) -> Option<&'a Mod> {
    for rmod in index.values() {
        // Stored unrecognized records are re-derived from the filesystem so a
        // modified file gets a fresh checksum/id instead of keeping stale data.
        if rmod.is_unrecognized() {
            continue;
        }
        for version in rmod.versions.values().rev() {
            for artifact in &version.artifacts {
                if let Ok(name) = artifact.usable_filename()
                    && OsString::from(name) == *filename
                {
                    return Some(rmod);
                }
            }
        }
    }
    None
}

pub fn hash_file_sync(path: &Path) -> io::Result<String> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub async fn hash_file(path: impl AsRef<Path> + Send + 'static) -> Result<String> {
    let path = path.as_ref().to_path_buf();
    let metadata = tokio::fs::metadata(&path).await?;
    if !metadata.is_file() {
        return Err(Error::Path(format!(
            "hashing directories is not supported: {}",
            path.display()
        )));
    }
    tokio::task::spawn_blocking(move || hash_file_sync(&path))
        .await
        .map_err(|error| Error::Task(error.to_string()))?
        .map_err(Error::Io)
}

/// Build a test fixture-friendly index entry.
#[cfg(test)]
pub(crate) fn test_artifact(url: &str, sha256: &str, filename: &str) -> ModArtifact {
    ModArtifact {
        url: url.to_owned(),
        sha256: sha256.to_owned(),
        filename: Some(filename.to_owned()),
        install_location: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Mod, ModVersion};
    use semver::Version;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "resonite-mod-test-{}-{name}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn index_with_file(base: &Path, data: &[u8]) -> ModIndex {
        let mods_dir = base.join("rml_mods");
        fs::create_dir_all(&mods_dir).unwrap();
        let file = mods_dir.join("Example.dll");
        fs::write(&file, data).unwrap();
        let hash = hash_file_sync(&file).unwrap();
        let semver = Version::parse("1.0.0").unwrap();
        let version = ModVersion {
            semver: semver.clone(),
            artifacts: vec![test_artifact(
                "https://example.com/Example.dll",
                &hash,
                "Example.dll",
            )],
            ..Default::default()
        };
        let mut rmod = Mod {
            id: "com.example.mod".into(),
            name: "Example".into(),
            versions: BTreeMap::new(),
            ..Default::default()
        };
        rmod.versions.insert(semver, version);
        let mut index = ModIndex::new();
        index.insert(rmod.id.clone(), rmod);
        index
    }

    use std::collections::BTreeMap;

    #[test]
    fn modified_unrecognized_file_uses_the_new_checksum() {
        let base = temp_dir("modified-unrecognized");
        let mods_dir = base.join("rml_mods");
        fs::create_dir_all(&mods_dir).unwrap();
        let file = mods_dir.join("Unknown.dll");
        fs::write(&file, b"new bytes").unwrap();
        let new_hash = hash_file_sync(&file).unwrap();
        let old = Mod::new_unrecognized("Unknown.dll", "rml_mods", &"a".repeat(64));
        let mut index = ModIndex::new();
        index.insert(old.id.clone(), old);
        let found = discover_mods(&base, &index).unwrap();
        let entry = found.values().next().unwrap();
        assert_eq!(entry.id, index.values().next().unwrap().id);
        let artifact = &entry.latest_version().unwrap().artifacts[0];
        assert_eq!(artifact.sha256, new_hash);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn discovers_installed_mod_by_checksum() {
        let base = temp_dir("checksum");
        let index = index_with_file(&base, b"hello mod");
        let found = discover_mods(&base, &index).unwrap();
        let rmod = found.get("com.example.mod").unwrap();
        assert_eq!(
            rmod.installed_version.as_ref().unwrap().to_string(),
            "1.0.0"
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn filename_fallback_creates_unrecognized_mod() {
        let base = temp_dir("filename");
        let mods_dir = base.join("rml_mods");
        fs::create_dir_all(&mods_dir).unwrap();
        fs::write(mods_dir.join("Mystery.dll"), b"mystery").unwrap();
        let found = discover_mods(&base, &ModIndex::new()).unwrap();
        assert_eq!(found.len(), 1);
        let rmod = found.values().next().unwrap();
        assert!(rmod.is_unrecognized());
        assert_eq!(rmod.category, "Unrecognized");
        assert_eq!(
            rmod.latest_version().unwrap().artifacts[0]
                .filename
                .as_deref(),
            Some("Mystery.dll")
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn filename_fallback_marks_known_mod_as_unknown_version() {
        let base = temp_dir("known");
        let index = index_with_file(&base, b"different content");
        fs::write(base.join("rml_mods/Example.dll"), b"replaced content").unwrap();
        let found = discover_mods(&base, &index).unwrap();
        let rmod = found.get("com.example.mod").unwrap();
        assert_eq!(
            rmod.installed_version.as_ref().unwrap().to_string(),
            "0.0.0-unknown"
        );
        assert_eq!(rmod.latest_version().unwrap().semver.to_string(), "1.0.0");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn ignores_empty_artifact_versions() {
        let base = temp_dir("empty");
        let semver = Version::parse("9.9.9").unwrap();
        let version = ModVersion {
            semver: semver.clone(),
            ..Default::default()
        };
        let mut rmod = Mod {
            id: "com.example.empty".into(),
            name: "Empty".into(),
            ..Default::default()
        };
        rmod.versions.insert(semver, version);
        let mut index = ModIndex::new();
        index.insert(rmod.id.clone(), rmod);
        let found = mods_by_checksum(&base, &index).unwrap();
        assert!(found.is_empty());
        let _ = fs::remove_dir_all(base);
    }
}
