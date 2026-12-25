use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use semver::Version;
use sha2::{Digest, Sha256};
use tracing::{debug, error, trace};

use crate::error::{Error, Result};
use crate::models::{Mod, ModArtifact, ModIndex, ModVersion, unknown_version};

#[derive(Debug, Clone, Default)]
pub struct Discovery {
    pub installed: BTreeMap<String, Version>,
    pub unknown_artifacts: HashMap<String, Vec<ModArtifact>>,
    pub unrecognized: ModIndex,
}

/// Find installed mods under a Resonite directory.
///
/// 1. Match artifact paths and SHA-256 checksums (exact content).
/// 2. Scan `rml_mods` and `rml_libs` filenames, keeping unrecognized files as
///    first-class mods so they remain visible and removable.
pub fn discover_mods(base_path: &Path, index: &ModIndex) -> Result<Discovery> {
    if !base_path.is_dir() {
        return Err(Error::MissingBase(base_path.to_path_buf()));
    }
    let mut checksums = HashMap::new();
    let mut installed = BTreeMap::new();
    checksum_pass(base_path, index, &mut checksums, &mut installed)?;
    let mut matched_names = matched_names_for_installed(index, &installed);
    let mut unknown_artifacts = HashMap::new();
    let mut unrecognized = ModIndex::new();
    filename_pass(
        base_path,
        index,
        &mut checksums,
        &mut matched_names,
        &mut installed,
        &mut unknown_artifacts,
        &mut unrecognized,
    )?;
    Ok(Discovery {
        installed,
        unknown_artifacts,
        unrecognized,
    })
}

pub fn mods_by_checksum(base_path: &Path, index: &ModIndex) -> Result<ModIndex> {
    let mut checksums = HashMap::new();
    let mut installed = BTreeMap::new();
    checksum_pass(base_path, index, &mut checksums, &mut installed)?;
    Ok(installed_mods(index, &installed))
}

fn checksum_pass(
    base_path: &Path,
    index: &ModIndex,
    checksums: &mut HashMap<PathBuf, String>,
    installed: &mut BTreeMap<String, Version>,
) -> Result<()> {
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
                installed.insert(id.clone(), semver.clone());
                continue 'mods;
            }
        }
    }
    Ok(())
}

pub fn mods_by_filename(
    base_path: &Path,
    index: &ModIndex,
    already_discovered: Option<&ModIndex>,
) -> Result<ModIndex> {
    let mut checksums = HashMap::new();
    let mut matched_names = already_discovered
        .map(matched_names_from_mods)
        .unwrap_or_default();
    let mut installed = BTreeMap::new();
    let mut unknown_artifacts = HashMap::new();
    let mut unrecognized = ModIndex::new();
    filename_pass(
        base_path,
        index,
        &mut checksums,
        &mut matched_names,
        &mut installed,
        &mut unknown_artifacts,
        &mut unrecognized,
    )?;
    let mut result = installed_mods(index, &installed);
    for (id, artifacts) in unknown_artifacts {
        if let Some(rmod) = result.get_mut(&id) {
            merge_unknown_artifacts(rmod, artifacts);
        }
    }
    result.extend(unrecognized);
    Ok(result)
}

fn matched_names_for_installed(
    index: &ModIndex,
    installed: &BTreeMap<String, Version>,
) -> HashSet<OsString> {
    let mut matched_names = HashSet::new();
    for (id, version) in installed {
        let Some(version_data) = index.get(id).and_then(|rmod| rmod.versions.get(version)) else {
            continue;
        };
        for artifact in &version_data.artifacts {
            if let Ok(name) = artifact.usable_filename() {
                matched_names.insert(OsString::from(name));
            }
        }
    }
    matched_names
}

fn matched_names_from_mods(mods: &ModIndex) -> HashSet<OsString> {
    let mut matched_names = HashSet::new();
    for rmod in mods.values() {
        let Some(version) = rmod.installed_version_data() else {
            continue;
        };
        for artifact in &version.artifacts {
            if let Ok(name) = artifact.usable_filename() {
                matched_names.insert(OsString::from(name));
            }
        }
    }
    matched_names
}

fn installed_mods(index: &ModIndex, installed: &BTreeMap<String, Version>) -> ModIndex {
    let mut mods = ModIndex::new();
    for (id, version) in installed {
        if let Some(rmod) = index.get(id) {
            let mut found = rmod.clone();
            found.installed_version = Some(version.clone());
            mods.insert(id.clone(), found);
        }
    }
    mods
}

fn merge_unknown_artifacts(rmod: &mut Mod, artifacts: Vec<ModArtifact>) {
    let unknown = unknown_version();
    if !rmod.versions.contains_key(&unknown) {
        rmod.versions.insert(
            unknown.clone(),
            ModVersion::new_unrecognized_with_artifacts(Vec::new()),
        );
    }
    let entry = rmod
        .versions
        .get_mut(&unknown)
        .expect("unknown version inserted");
    for artifact in artifacts {
        if !entry
            .artifacts
            .iter()
            .any(|existing| existing.url == artifact.url)
        {
            entry.artifacts.push(artifact);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn filename_pass(
    base_path: &Path,
    index: &ModIndex,
    checksums: &mut HashMap<PathBuf, String>,
    matched_names: &mut HashSet<OsString>,
    installed: &mut BTreeMap<String, Version>,
    unknown_artifacts: &mut HashMap<String, Vec<ModArtifact>>,
    unrecognized: &mut ModIndex,
) -> Result<()> {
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
                let id = known.id.clone();
                let unknown = unknown_version();
                installed.insert(id.clone(), unknown);
                let artifacts = unknown_artifacts.entry(id.clone()).or_default();
                if !artifacts
                    .iter()
                    .any(|existing| existing.url == artifact.url)
                {
                    artifacts.push(artifact);
                }
                debug!(id = %id, filename, "discovered known mod by filename");
                matched_names.insert(filename_os);
            } else {
                let rmod = Mod::new_unrecognized(filename, dirname, &sha256);
                debug!(id = %rmod.id, filename, "discovered unrecognized mod");
                let id = rmod.id.clone();
                unrecognized.insert(id, rmod);
                matched_names.insert(filename_os);
            }
        }
    }
    Ok(())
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
        assert!(found.installed.is_empty());
        assert!(found.unknown_artifacts.is_empty());
        let entry = found.unrecognized.values().next().unwrap();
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
        assert_eq!(
            found.installed.get("com.example.mod").unwrap().to_string(),
            "1.0.0"
        );
        assert!(found.unknown_artifacts.is_empty());
        assert!(found.unrecognized.is_empty());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn filename_fallback_creates_unrecognized_mod() {
        let base = temp_dir("filename");
        let mods_dir = base.join("rml_mods");
        fs::create_dir_all(&mods_dir).unwrap();
        fs::write(mods_dir.join("Mystery.dll"), b"mystery").unwrap();
        let found = discover_mods(&base, &ModIndex::new()).unwrap();
        assert!(found.installed.is_empty());
        assert!(found.unknown_artifacts.is_empty());
        assert_eq!(found.unrecognized.len(), 1);
        let rmod = found.unrecognized.values().next().unwrap();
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
        assert_eq!(
            found.installed.get("com.example.mod").unwrap().to_string(),
            "0.0.0-unknown"
        );
        let artifacts = found.unknown_artifacts.get("com.example.mod").unwrap();
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].filename.as_deref(), Some("Example.dll"));
        assert_eq!(
            artifacts[0].sha256,
            hash_file_sync(&base.join("rml_mods/Example.dll")).unwrap()
        );
        assert!(found.unrecognized.is_empty());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn known_filename_collects_unknown_artifacts_without_duplicates() {
        let base = temp_dir("known-multi");
        let mods_dir = base.join("rml_mods");
        fs::create_dir_all(&mods_dir).unwrap();
        fs::write(mods_dir.join("One.dll"), b"one").unwrap();
        fs::write(mods_dir.join("Two.dll"), b"two").unwrap();
        let semver = Version::parse("1.0.0").unwrap();
        let version = ModVersion {
            semver: semver.clone(),
            artifacts: vec![
                test_artifact("https://example.com/One.dll", &"0".repeat(64), "One.dll"),
                test_artifact("https://example.com/Two.dll", &"0".repeat(64), "Two.dll"),
            ],
            ..Default::default()
        };
        let mut rmod = Mod {
            id: "com.example.multi".into(),
            name: "Multi".into(),
            versions: BTreeMap::new(),
            ..Default::default()
        };
        rmod.versions.insert(semver, version);
        let mut index = ModIndex::new();
        index.insert(rmod.id.clone(), rmod);
        let found = discover_mods(&base, &index).unwrap();
        assert_eq!(
            found
                .installed
                .get("com.example.multi")
                .unwrap()
                .to_string(),
            "0.0.0-unknown"
        );
        let artifacts = found.unknown_artifacts.get("com.example.multi").unwrap();
        let mut names: Vec<&str> = artifacts
            .iter()
            .filter_map(|artifact| artifact.filename.as_deref())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["One.dll", "Two.dll"]);
        assert!(found.unrecognized.is_empty());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn mixed_known_and_unrecognized_filenames_are_classified() {
        let base = temp_dir("mixed");
        let index = index_with_file(&base, b"different content");
        fs::write(base.join("rml_mods/Example.dll"), b"replaced content").unwrap();
        fs::write(base.join("rml_mods/Mystery.dll"), b"mystery").unwrap();
        let found = discover_mods(&base, &index).unwrap();
        assert_eq!(
            found.installed.get("com.example.mod").unwrap().to_string(),
            "0.0.0-unknown"
        );
        assert_eq!(found.unknown_artifacts.len(), 1);
        assert_eq!(found.unrecognized.len(), 1);
        let unrecognized = found.unrecognized.values().next().unwrap();
        assert!(unrecognized.is_unrecognized());
        assert_eq!(
            unrecognized.latest_version().unwrap().artifacts[0]
                .filename
                .as_deref(),
            Some("Mystery.dll")
        );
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
