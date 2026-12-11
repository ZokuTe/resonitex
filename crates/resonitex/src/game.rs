//! Resonite installation discovery and launch options.
//!
//! Resonite is normally installed through Steam (often the Windows build under
//! Proton), so the useful directories are found by reading Steam's library list
//! and by parsing the paths Resonite writes at the top of its own log. Nothing
//! here writes to the game directories.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

const STEAM_APP_ID: &str = "2519830";
const GAME_DIR_NAME: &str = "Resonite";
const DATA_DIR_NAME: &str = "Yellow Dog Man Studios/Data";
const CACHE_DIR_NAME: &str = "Yellow Dog Man Studios/Cache";
const LOG_TAIL_BYTES: u64 = 48 * 1024;

#[derive(Debug, Clone, Default)]
pub struct GameInfo {
    pub game_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub logs_dir: Option<PathBuf>,
    pub latest_log: Option<PathBuf>,
    pub latest_log_modified: Option<DateTime<Utc>>,
    pub log_tail: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub screen: bool,
    pub invisible: bool,
    pub verbose: bool,
    pub skip_intro: bool,
    pub no_ui: bool,
    pub kiosk: bool,
    pub force_no_voice: bool,
    pub force_lan_only: bool,
    pub disable_platform_interfaces: bool,
    pub no_auto_load_home: bool,

    /// Values for arguments that take a path or a string. Empty means the
    /// argument is omitted, so Resonite keeps its default.
    pub data_path: String,
    pub cache_path: String,
    pub logs_path: String,
    pub device: String,
    pub join: String,
    pub open: String,
    pub cloud_profile: String,
    pub load_assembly: String,

    /// Free-form trailing arguments, kept verbatim.
    pub extra: String,
}

impl LaunchOptions {
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = Vec::new();
        for (enabled, flag) in [
            (self.screen, "-Screen"),
            (self.invisible, "-Invisible"),
            (self.verbose, "-Verbose"),
            (self.skip_intro, "-SkipIntroTutorial"),
            (self.no_ui, "-NoUI"),
            (self.kiosk, "-Kiosk"),
            (self.force_no_voice, "-ForceNoVoice"),
            (self.force_lan_only, "-ForceLANOnly"),
            (
                self.disable_platform_interfaces,
                "-DisablePlatformInterfaces",
            ),
            (self.no_auto_load_home, "-DoNotAutoLoadHome"),
        ] {
            if enabled {
                arguments.push(flag.to_string());
            }
        }

        for (flag, value) in [
            ("-DataPath", self.data_path.as_str()),
            ("-CachePath", self.cache_path.as_str()),
            ("-LogsPath", self.logs_path.as_str()),
            ("-Device", self.device.as_str()),
            ("-Join", self.join.as_str()),
            ("-Open", self.open.as_str()),
            ("-CloudProfile", self.cloud_profile.as_str()),
            ("-LoadAssembly", self.load_assembly.as_str()),
        ] {
            let value = value.trim();
            if !value.is_empty() {
                arguments.push(flag.to_string());
                arguments.push(quote_arg(value));
            }
        }

        let extra = self.extra.trim();
        if !extra.is_empty() {
            arguments.push(extra.to_string());
        }
        arguments
    }
}

/// The value options that can be chosen with a folder picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePathField {
    Data,
    Cache,
    Logs,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationProgress {
    pub label: String,
    pub copied: u64,
    pub total: u64,
}

impl GameInfo {
    pub fn detect() -> Self {
        let mut info = Self::default();
        info.refresh();
        info
    }

    pub fn refresh(&mut self) {
        let mut libraries = steam_libraries();
        libraries.sort();
        libraries.dedup();

        let game_dir = libraries
            .iter()
            .map(|library| library.join("steamapps/common").join(GAME_DIR_NAME))
            .find(|path| looks_like_game_dir(path));

        let mut data_dir = data_candidates().into_iter().find(|path| path.is_dir());
        let mut cache_dir = cache_candidates().into_iter().find(|path| path.is_dir());
        let mut logs_dir = game_dir.as_ref().map(|dir| dir.join("Logs"));
        let mut latest_log = logs_dir.as_ref().and_then(|dir| newest_log(dir));

        // The first lines of a regular log contain the exact paths, including
        // custom -DataPath/-CachePath/-LogsPath overrides. Prefer those.
        if let Some(log) = latest_log.as_ref() {
            if let Some(paths) = log_paths(log) {
                if paths.app_path.is_some() {
                    // AppPath is the installation directory, which is more
                    // precise than the library guess when the game was moved.
                    // Keep the validated directory if the logged one is absent.
                }
                if let Some(path) = paths.data_path.filter(|path| path.is_dir()) {
                    data_dir = Some(path);
                }
                if let Some(path) = paths.cache_path.filter(|path| path.is_dir()) {
                    cache_dir = Some(path);
                }
                if let Some(path) = paths.logs_path.filter(|path| path.is_dir()) {
                    latest_log = newest_log(&path);
                    logs_dir = Some(path);
                }
            }
        }

        // If the log derives a custom log directory, its newest file is the
        // useful one to show.
        if let Some(dir) = logs_dir.as_ref().filter(|dir| dir.is_dir()) {
            latest_log = newest_log(dir).or(latest_log);
        }

        let (latest_log_modified, log_tail) = latest_log
            .as_ref()
            .map(|path| {
                let modified = fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .ok()
                    .map(DateTime::<Utc>::from);
                (modified, tail(path))
            })
            .unwrap_or((None, String::new()));

        self.game_dir = game_dir;
        self.data_dir = data_dir;
        self.cache_dir = cache_dir;
        self.logs_dir = logs_dir;
        self.latest_log = latest_log;
        self.latest_log_modified = latest_log_modified;
        self.log_tail = log_tail;
    }

    /// Steam launch options. `%command%` is Steam's placeholder for the real
    /// executable command and must stay at the front of the line.
    pub fn launch_command(&self, options: &LaunchOptions) -> String {
        let mut parts = vec!["%command%".to_string()];
        parts.extend(options.arguments());
        parts.join(" ")
    }

    pub fn steam_url(&self) -> String {
        format!("steam://rungameid/{STEAM_APP_ID}")
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct LogPaths {
    app_path: Option<PathBuf>,
    data_path: Option<PathBuf>,
    cache_path: Option<PathBuf>,
    logs_path: Option<PathBuf>,
}

fn log_paths(path: &Path) -> Option<LogPaths> {
    let mut file = File::open(path).ok()?;
    let mut bytes = vec![0; 16 * 1024];
    let read = file.read(&mut bytes).ok()?;
    bytes.truncate(read);
    Some(parse_log_paths(&String::from_utf8_lossy(&bytes)))
}

fn parse_log_paths(text: &str) -> LogPaths {
    let mut paths = LogPaths::default();
    for line in text.lines().take(160) {
        if let Some(value) = field(line, "AppPath:") {
            paths.app_path = Some(PathBuf::from(value));
        } else if let Some(value) = field(line, "DataPath:") {
            paths.data_path = Some(PathBuf::from(value));
        } else if let Some(value) = field(line, "CachePath:") {
            paths.cache_path = Some(PathBuf::from(value));
        } else if let Some(value) = field(line, "LogsPath:") {
            paths.logs_path = Some(PathBuf::from(value));
        }
    }
    paths
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let rest = line.split_once(name)?.1.trim();
    (!rest.is_empty()).then_some(rest)
}

fn tail(path: &Path) -> String {
    let Ok(mut file) = File::open(path) else {
        return String::new();
    };
    let Ok(metadata) = file.metadata() else {
        return String::new();
    };
    let start = metadata.len().saturating_sub(LOG_TAIL_BYTES);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = if start > 0 {
        // Drop the first partial line after seeking into the middle.
        text.split_once('\n').map(|(_, rest)| rest).unwrap_or(&text)
    } else {
        &text
    };
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(120)..].join("\n")
}

fn newest_log(dir: &Path) -> Option<PathBuf> {
    let mut newest: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("log") {
            continue;
        }
        let Some(modified) = entry.metadata().ok().and_then(|meta| meta.modified().ok()) else {
            continue;
        };
        if newest.as_ref().is_none_or(|(seen, _)| modified > *seen) {
            newest = Some((modified, path));
        }
    }
    newest.map(|(_, path)| path)
}

fn looks_like_game_dir(dir: &Path) -> bool {
    dir.join("Resonite.exe").is_file()
        || dir.join("Resonite_Data").is_dir()
        || dir.join("Logs").is_dir()
}

fn steam_roots() -> Vec<PathBuf> {
    let home = home_dir();
    vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".steam/root"),
        home.join(".var/app/com.valvesoftware.Steam/data/Steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
}

fn steam_libraries() -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for root in steam_roots() {
        if !root.is_dir() {
            continue;
        }
        libraries.push(root.clone());
        let vdf = root.join("steamapps/libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(vdf) {
            for line in text.lines() {
                let line = line.trim();
                if !line.starts_with("\"path\"") {
                    continue;
                }
                if let Some(value) = quoted_value(line) {
                    libraries.push(PathBuf::from(value));
                }
            }
        }
    }
    libraries
}

fn quoted_value(line: &str) -> Option<String> {
    let first = line.find('"')?;
    let rest = &line[first + 1..];
    let second = rest.find('"')?;
    let rest = &rest[second + 1..];
    let third = rest.find('"')?;
    let rest = &rest[third + 1..];
    let fourth = rest.find('"')?;
    Some(rest[..fourth].replace("\\\\", "\\"))
}

fn data_candidates() -> Vec<PathBuf> {
    let home = home_dir();
    vec![
        xdg_dir("XDG_DATA_HOME", home.join(".local/share")).join(DATA_DIR_NAME),
        home.join(".var/app/com.valvesoftware.Steam/data")
            .join(DATA_DIR_NAME),
        home.join(".var/app/com.valvesoftware.Steam/.local/share")
            .join(DATA_DIR_NAME),
    ]
}

fn cache_candidates() -> Vec<PathBuf> {
    let home = home_dir();
    vec![
        xdg_dir("XDG_CACHE_HOME", home.join(".cache")).join(CACHE_DIR_NAME),
        home.join(".var/app/com.valvesoftware.Steam/cache")
            .join(CACHE_DIR_NAME),
    ]
}

fn xdg_dir(variable: &str, fallback: PathBuf) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(fallback)
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn quote_arg(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('"') && value.ends_with('"') {
        value.to_string()
    } else if value.chars().any(char::is_whitespace) {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

fn path_string(path: &Path) -> String {
    path.display().to_string()
}

fn non_empty_dir(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        let mut entries =
            fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))?;
        if entries.next().is_some() {
            return Err(format!("destination is not empty: {}", path.display()));
        }
    }
    Ok(())
}

fn validate_migration_pair(source: &Path, destination: &Path) -> Result<(), String> {
    if source == destination {
        return Err("source and destination are the same".into());
    }
    if destination.starts_with(source) || source.starts_with(destination) {
        return Err("destination must not be inside the source (or the reverse)".into());
    }
    if destination.exists() {
        if !destination.is_dir() {
            return Err(format!(
                "destination is not a directory: {}",
                destination.display()
            ));
        }
        non_empty_dir(destination)?;
    }
    Ok(())
}

/// Validate a data/cache relocation without touching either directory.
pub fn validate_migration(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
) -> Result<(), String> {
    if !data_from.is_dir() {
        return Err(format!("data directory not found: {}", data_from.display()));
    }
    if !cache_from.is_dir() {
        return Err(format!(
            "cache directory not found: {}",
            cache_from.display()
        ));
    }
    if data_to == cache_to {
        return Err("data and cache destinations must be different".into());
    }
    if data_to.starts_with(cache_to) || cache_to.starts_with(data_to) {
        return Err("data and cache destinations must not be nested".into());
    }
    validate_migration_pair(data_from, data_to)?;
    validate_migration_pair(cache_from, cache_to)?;
    if data_to.starts_with(cache_from) || cache_to.starts_with(data_from) {
        return Err("the destinations overlap the opposite source directory".into());
    }
    Ok(())
}

fn tree_size(path: &Path) -> Result<u64, String> {
    let mut total = 0;
    for entry in fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))? {
        let entry = entry.map_err(|error| format!("{}: {error}", path.display()))?;
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|error| format!("{}: {error}", entry.path().display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "symlinks are not supported: {}",
                entry.path().display()
            ));
        }
        if meta.is_dir() {
            total += tree_size(&entry.path())?;
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

fn copy_tree(
    source: &Path,
    destination: &Path,
    total: u64,
    copied: &mut u64,
    files: &mut u64,
    progress: &mut impl FnMut(MigrationProgress),
) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("{}: {error}", destination.display()))?;
    for entry in fs::read_dir(source).map_err(|error| format!("{}: {error}", source.display()))? {
        let entry = entry.map_err(|error| format!("{}: {error}", source.display()))?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let meta =
            fs::symlink_metadata(&from).map_err(|error| format!("{}: {error}", from.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("symlinks are not supported: {}", from.display()));
        }
        if meta.is_dir() {
            copy_tree(&from, &to, total, copied, files, progress)?;
        } else if meta.is_file() {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("{}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map_err(|error| format!("{} → {}: {error}", from.display(), to.display()))?;
            *copied += meta.len();
            *files += 1;
            progress(MigrationProgress {
                label: path_string(&from),
                copied: *copied,
                total,
            });
        }
    }
    Ok(())
}

/// Copy the current data and cache directories to new locations.
///
/// This deliberately does not remove the originals: the user can verify the
/// copy first. Both source directories are read-only during this operation.
pub fn migrate_directories(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
    mut progress: impl FnMut(MigrationProgress),
) -> Result<MigrationReport, String> {
    validate_migration(data_from, data_to, cache_from, cache_to)?;
    let total = tree_size(data_from)? + tree_size(cache_from)?;
    let mut report = MigrationReport::default();
    let mut copied = 0;
    copy_tree(
        data_from,
        data_to,
        total,
        &mut copied,
        &mut report.files,
        &mut progress,
    )?;
    copy_tree(
        cache_from,
        cache_to,
        total,
        &mut copied,
        &mut report.files,
        &mut progress,
    )?;
    report.bytes = copied;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_paths_from_a_resonite_log_header() {
        let paths = parse_log_paths(
            "AppPath: /games/Resonite\nDataPath: /home/me/.local/share/Yellow Dog Man Studios/Data\nCachePath: /home/me/.cache/Yellow Dog Man Studios/Cache\n",
        );
        assert_eq!(paths.app_path, Some(PathBuf::from("/games/Resonite")));
        assert_eq!(
            paths.data_path,
            Some(PathBuf::from(
                "/home/me/.local/share/Yellow Dog Man Studios/Data"
            ))
        );
        assert_eq!(
            paths.cache_path,
            Some(PathBuf::from(
                "/home/me/.cache/Yellow Dog Man Studios/Cache"
            ))
        );
    }

    #[test]
    fn builds_a_percent_command_launch_line() {
        let info = GameInfo::default();
        let command = info.launch_command(&LaunchOptions {
            screen: true,
            invisible: true,
            data_path: "/games/Resonite Data".into(),
            join: "Auto".into(),
            ..Default::default()
        });
        assert!(command.starts_with("%command% "));
        assert!(command.contains("-Screen"));
        assert!(command.contains("-Invisible"));
        assert!(command.contains("-DataPath \"/games/Resonite Data\""));
        assert!(command.ends_with("-Join Auto"));
    }

    #[test]
    fn launch_options_are_stable() {
        let options = LaunchOptions {
            screen: true,
            no_ui: true,
            ..Default::default()
        };
        assert_eq!(
            options.arguments(),
            vec!["-Screen".to_string(), "-NoUI".to_string()]
        );
    }

    fn migration_case() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "resonitex-migration-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("old/Data/sub")).unwrap();
        std::fs::create_dir_all(root.join("old/Cache")).unwrap();
        std::fs::write(root.join("old/Data/sub/item.txt"), b"data").unwrap();
        std::fs::write(root.join("old/Cache/blob.bin"), b"cache").unwrap();
        root
    }

    #[test]
    fn migration_copies_both_directories_and_keeps_the_sources() {
        let root = migration_case();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let data_to = root.join("new/Data");
        let cache_to = root.join("new/Cache");
        let report =
            migrate_directories(&data_from, &data_to, &cache_from, &cache_to, |_| {}).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(report.bytes, 9);
        assert_eq!(
            std::fs::read(data_to.join("sub/item.txt")).unwrap(),
            b"data"
        );
        assert_eq!(std::fs::read(cache_to.join("blob.bin")).unwrap(), b"cache");
        assert!(data_from.is_dir());
        assert!(cache_from.is_dir());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn migration_refuses_a_non_empty_destination() {
        let root = migration_case();
        let data_to = root.join("new/Data");
        std::fs::create_dir_all(&data_to).unwrap();
        std::fs::write(data_to.join("keep.txt"), b"keep").unwrap();
        let error = migrate_directories(
            &root.join("old/Data"),
            &data_to,
            &root.join("old/Cache"),
            &root.join("new/Cache"),
            |_| {},
        )
        .unwrap_err();
        assert!(error.contains("not empty"));
        assert!(data_to.join("keep.txt").is_file());
        let _ = std::fs::remove_dir_all(root);
    }
}
