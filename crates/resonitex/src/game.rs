//! Resonite installation discovery and launch options.
//!
//! Resonite is normally installed through Steam (often the Windows build under
//! Proton), so the useful directories are found by reading Steam's library list
//! and by parsing the paths Resonite writes at the top of its own log. Nothing
//! here writes to the game directories.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// Only read by `steam_url` below, which the UI does not call yet.
#[allow(dead_code)]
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
    /// The boolean launch flags in command-line order.
    pub fn flags(&self) -> [bool; 10] {
        [
            self.screen,
            self.invisible,
            self.verbose,
            self.skip_intro,
            self.no_ui,
            self.kiosk,
            self.force_no_voice,
            self.force_lan_only,
            self.disable_platform_interfaces,
            self.no_auto_load_home,
        ]
    }

    /// Replaces the boolean launch flags from [`Self::flags`] order.
    pub fn set_flags(&mut self, flags: [bool; 10]) {
        [
            &mut self.screen,
            &mut self.invisible,
            &mut self.verbose,
            &mut self.skip_intro,
            &mut self.no_ui,
            &mut self.kiosk,
            &mut self.force_no_voice,
            &mut self.force_lan_only,
            &mut self.disable_platform_interfaces,
            &mut self.no_auto_load_home,
        ]
        .into_iter()
        .zip(flags)
        .for_each(|(slot, value)| *slot = value);
    }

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

        // The first lines of a regular log contain the exact paths, including
        // custom -DataPath/-CachePath/-LogsPath overrides. Prefer those.
        let (logs_dir, latest_log, header) = resolve_logs(game_dir.as_deref());
        if let Some(paths) = header {
            if let Some(path) = paths.data_path.filter(|path| path.is_dir()) {
                data_dir = Some(path);
            }
            if let Some(path) = paths.cache_path.filter(|path| path.is_dir()) {
                cache_dir = Some(path);
            }
        }

        let (latest_log, latest_log_modified, log_tail) = match latest_log {
            Some((path, modified)) => {
                let log_tail = tail(&path);
                (Some(path), Some(DateTime::<Utc>::from(modified)), log_tail)
            }
            None => (None, None, String::new()),
        };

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

    // Steam launch URL helper; no view links to the Steam page yet.
    #[allow(dead_code)]
    pub fn steam_url(&self) -> String {
        format!("steam://rungameid/{STEAM_APP_ID}")
    }
}

/// Per-user desktop entry written by [`register_url_handler`].
pub const URL_HANDLER_DESKTOP_FILE: &str = "resonite-protocol-handler.desktop";

/// URL schemes that Resonite's own protocol handler accepts.
pub const URL_HANDLER_SCHEMES: [&str; 4] = ["resrec", "ressession", "resdb", "lnl-nat"];

/// Quotes one value for the desktop entry `Exec` key.
///
/// Inside double quotes the desktop entry specification requires escaping
/// `"`, backtick, `$` and `\`, and literal percent signs become `%%` so they
/// are not mistaken for field codes.
fn desktop_exec_quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 4);
    quoted.push('"');
    for ch in value.chars() {
        match ch {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(ch);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Builds the XDG desktop entry that forwards Resonite URL schemes to the
/// game's own protocol handler, as described on the Resonite wiki.
pub fn url_handler_desktop_entry(game_dir: &Path) -> String {
    let dotnet = path_string(&game_dir.join("dotnet-runtime").join("dotnet"));
    let handler = path_string(
        &game_dir
            .join("Tools")
            .join("ResoniteProtocolHandler")
            .join("ResoniteProtocolHandler.dll"),
    );
    let mime: String = URL_HANDLER_SCHEMES
        .iter()
        .map(|scheme| format!("x-scheme-handler/{scheme}"))
        .collect::<Vec<_>>()
        .join(";");
    format!(
        "[Desktop Entry]\n\
         Name=Resonite\n\
         Exec={} {} %u\n\
         Icon=steam_icon_2519830\n\
         Terminal=false\n\
         NoDisplay=true\n\
         Type=Application\n\
         MimeType={mime}\n",
        desktop_exec_quote(&dotnet),
        desktop_exec_quote(&handler),
    )
}

#[cfg(target_os = "linux")]
fn url_handler_applications_dir() -> PathBuf {
    xdg_dir("XDG_DATA_HOME", home_dir().join(".local/share")).join("applications")
}

/// Returns the desktop file currently handling Resonite URL schemes, if any.
#[cfg(target_os = "linux")]
pub fn url_handler_status() -> Option<String> {
    for scheme in URL_HANDLER_SCHEMES {
        let query = format!("x-scheme-handler/{scheme}");
        let Ok(output) = std::process::Command::new("xdg-mime")
            .args(["query", "default", query.as_str()])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let handler = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !handler.is_empty() {
            return Some(handler);
        }
    }
    let desktop = url_handler_applications_dir().join(URL_HANDLER_DESKTOP_FILE);
    desktop
        .is_file()
        .then(|| URL_HANDLER_DESKTOP_FILE.to_string())
}

/// Writes a per-user desktop entry that routes Resonite URL schemes to the
/// game's protocol handler and refreshes the desktop/MIME caches. Returns the
/// path of the written desktop file.
#[cfg(target_os = "linux")]
pub fn register_url_handler(game_dir: &Path) -> Result<PathBuf, String> {
    let dotnet = game_dir.join("dotnet-runtime").join("dotnet");
    let handler = game_dir
        .join("Tools")
        .join("ResoniteProtocolHandler")
        .join("ResoniteProtocolHandler.dll");
    if !dotnet.is_file() {
        return Err(format!(
            "Resonite dotnet runtime not found: {}",
            dotnet.display()
        ));
    }
    if !handler.is_file() {
        return Err(format!(
            "Resonite protocol handler not found: {}",
            handler.display()
        ));
    }
    let dir = url_handler_applications_dir();
    fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let path = dir.join(URL_HANDLER_DESKTOP_FILE);
    fs::write(&path, url_handler_desktop_entry(game_dir))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    // Best effort: the desktop file is the actual handler; these tools only
    // refresh the caches so the change is picked up without logging out.
    let _ = std::process::Command::new("update-desktop-database")
        .arg(&dir)
        .output();
    for scheme in URL_HANDLER_SCHEMES {
        let query = format!("x-scheme-handler/{scheme}");
        let _ = std::process::Command::new("xdg-mime")
            .args(["default", URL_HANDLER_DESKTOP_FILE, query.as_str()])
            .output();
    }
    Ok(path)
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

fn newest_log(dir: &Path) -> Option<(PathBuf, SystemTime)> {
    let mut newest: Option<(PathBuf, SystemTime)> = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("log") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        if newest.as_ref().is_none_or(|(_, seen)| modified > *seen) {
            newest = Some((path, modified));
        }
    }
    newest
}

fn resolve_logs(
    game_dir: Option<&Path>,
) -> (
    Option<PathBuf>,
    Option<(PathBuf, SystemTime)>,
    Option<LogPaths>,
) {
    let mut logs_dir = game_dir.map(|dir| dir.join("Logs"));
    let mut latest = logs_dir.as_deref().and_then(newest_log);
    let header = latest.as_ref().and_then(|(path, _)| log_paths(path));
    if let Some(path) = header
        .as_ref()
        .and_then(|header| header.logs_path.as_deref())
        .filter(|path| path.is_dir())
    {
        logs_dir = Some(path.to_path_buf());
        latest = newest_log(path);
    }
    (logs_dir, latest, header)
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

fn select_home(home: Option<PathBuf>, profile: Option<PathBuf>) -> PathBuf {
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        return home;
    }
    if let Some(profile) = profile.filter(|path| path.is_absolute()) {
        return profile;
    }
    PathBuf::from(".")
}

fn home_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(windows)]
    let profile = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(windows))]
    let profile = None;
    select_home(home, profile)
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
    Ok(())
}

fn resolve_source(path: &Path, label: &str) -> Result<PathBuf, String> {
    if !path.is_dir() {
        return Err(format!("{label} directory not found: {}", path.display()));
    }
    fs::canonicalize(path).map_err(|error| {
        format!(
            "failed to resolve {label} directory {}: {error}",
            path.display()
        )
    })
}

fn resolve_destination(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|component| component == Component::ParentDir)
    {
        return Err(format!(
            "destination must not contain '..': {}",
            path.display()
        ));
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("{}: {error}", path.display()))?
            .join(path)
    };
    let mut missing: Vec<OsString> = Vec::new();
    let mut existing = absolute.as_path();
    let existing_metadata = loop {
        match fs::symlink_metadata(existing) {
            Ok(metadata) => break metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(name) = existing.file_name() else {
                    return Err(format!("{}: {error}", existing.display()));
                };
                missing.push(name.to_os_string());
                let Some(parent) = existing.parent() else {
                    return Err(format!("{}: {error}", existing.display()));
                };
                existing = parent;
            }
            Err(error) => return Err(format!("{}: {error}", existing.display())),
        }
    };
    if missing.is_empty() && existing_metadata.file_type().is_symlink() {
        return Err(format!(
            "destination must not be a symlink: {}",
            path.display()
        ));
    }
    let mut resolved =
        fs::canonicalize(existing).map_err(|error| format!("{}: {error}", existing.display()))?;
    for name in missing.iter().rev() {
        resolved.push(name);
    }
    Ok(resolved)
}

#[derive(Debug)]
struct ResolvedMigration {
    data_from: PathBuf,
    data_to: PathBuf,
    cache_from: PathBuf,
    cache_to: PathBuf,
}

fn validate_destination(destination: &Path) -> Result<(), String> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(format!(
                    "destination must not be a symlink: {}",
                    destination.display()
                ));
            }
            if !metadata.is_dir() {
                return Err(format!(
                    "destination is not a directory: {}",
                    destination.display()
                ));
            }
            non_empty_dir(destination)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("{}: {error}", destination.display())),
    }
    Ok(())
}

fn resolve_migration(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
) -> Result<ResolvedMigration, String> {
    let data_from = resolve_source(data_from, "data")?;
    let cache_from = resolve_source(cache_from, "cache")?;
    let data_to = resolve_destination(data_to)?;
    let cache_to = resolve_destination(cache_to)?;
    validate_migration_pair(&data_from, &data_to)?;
    validate_migration_pair(&cache_from, &cache_to)?;
    validate_destination(&data_to)?;
    validate_destination(&cache_to)?;
    if data_to == cache_to {
        return Err("data and cache destinations must be different".into());
    }
    if data_to.starts_with(&cache_to) || cache_to.starts_with(&data_to) {
        return Err("data and cache destinations must not be nested".into());
    }
    if data_to.starts_with(&cache_from) || cache_to.starts_with(&data_from) {
        return Err("the destinations overlap the opposite source directory".into());
    }
    Ok(ResolvedMigration {
        data_from,
        data_to,
        cache_from,
        cache_to,
    })
}

/// Validate a data/cache relocation without touching either directory.
pub fn validate_migration(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
) -> Result<(), String> {
    resolve_migration(data_from, data_to, cache_from, cache_to).map(|_| ())
}

fn tree_size(path: &Path) -> Result<u64, String> {
    let mut total = 0;
    for entry in fs::read_dir(path).map_err(|error| format!("{}: {error}", path.display()))? {
        let entry = entry.map_err(|error| format!("{}: {error}", path.display()))?;
        let entry_path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("{}: {error}", entry_path.display()))?;
        if file_type.is_symlink() {
            return Err(format!(
                "symlinks are not supported: {}",
                entry_path.display()
            ));
        }
        if file_type.is_dir() {
            total += tree_size(&entry_path)?;
        } else if file_type.is_file() {
            let metadata = entry
                .metadata()
                .map_err(|error| format!("{}: {error}", entry_path.display()))?;
            total += metadata.len();
        } else {
            return Err(format!("unsupported file type: {}", entry_path.display()));
        }
    }
    Ok(total)
}

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const PROGRESS_FILE_STEP: u64 = 128;

struct ProgressState {
    last_emit: Option<Instant>,
    files_since_emit: u64,
    last_label: String,
}

impl ProgressState {
    fn new() -> Self {
        Self {
            last_emit: None,
            files_since_emit: 0,
            last_label: String::new(),
        }
    }

    fn record_file(
        &mut self,
        path: &Path,
        copied: u64,
        total: u64,
        progress: &mut dyn FnMut(MigrationProgress),
    ) {
        self.files_since_emit += 1;
        let now = Instant::now();
        let should_emit = match self.last_emit {
            None => true,
            Some(last) => {
                self.files_since_emit >= PROGRESS_FILE_STEP
                    || now.duration_since(last) >= PROGRESS_INTERVAL
            }
        };
        if should_emit {
            self.last_label = path_string(path);
            progress(MigrationProgress {
                label: self.last_label.clone(),
                copied,
                total,
            });
            self.files_since_emit = 0;
            self.last_emit = Some(now);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn copy_tree(
    source: &Path,
    destination: &Path,
    total: u64,
    copied: &mut u64,
    files: &mut u64,
    progress_state: &mut ProgressState,
    progress: &mut dyn FnMut(MigrationProgress),
    copy_file: &mut dyn FnMut(&Path, &Path) -> io::Result<u64>,
) -> Result<(), String> {
    fs::create_dir_all(destination)
        .map_err(|error| format!("{}: {error}", destination.display()))?;
    for entry in fs::read_dir(source).map_err(|error| format!("{}: {error}", source.display()))? {
        let entry = entry.map_err(|error| format!("{}: {error}", source.display()))?;
        let from = entry.path();
        let to = destination.join(entry.file_name());
        let file_type = entry
            .file_type()
            .map_err(|error| format!("{}: {error}", from.display()))?;
        if file_type.is_symlink() {
            return Err(format!("symlinks are not supported: {}", from.display()));
        }
        if file_type.is_dir() {
            copy_tree(
                &from,
                &to,
                total,
                copied,
                files,
                progress_state,
                progress,
                copy_file,
            )?;
        } else if file_type.is_file() {
            let written = copy_file(&from, &to)
                .map_err(|error| format!("{} → {}: {error}", from.display(), to.display()))?;
            *copied += written;
            *files += 1;
            progress_state.record_file(&from, *copied, total, progress);
        } else {
            return Err(format!("unsupported file type: {}", from.display()));
        }
    }
    Ok(())
}

fn create_staging(destination: &Path) -> Result<PathBuf, String> {
    let name = destination
        .file_name()
        .ok_or_else(|| format!("invalid destination: {}", destination.display()))?;
    let parent = destination
        .parent()
        .ok_or_else(|| format!("invalid destination: {}", destination.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let mut staging_name = name.to_os_string();
    staging_name.push(format!(".resonitex-staging-{}", uuid::Uuid::new_v4()));
    let staging = parent.join(staging_name);
    fs::create_dir(&staging).map_err(|error| format!("{}: {error}", staging.display()))?;
    Ok(staging)
}

fn promote(
    staging: &Path,
    destination: &Path,
    pre_existed: bool,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    if pre_existed {
        fs::remove_dir(destination)
            .map_err(|error| format!("{}: {error}", destination.display()))?;
    }
    if let Err(error) = rename(staging, destination) {
        if pre_existed {
            let _ = fs::create_dir_all(destination);
        }
        return Err(format!(
            "{} → {}: {error}",
            staging.display(),
            destination.display()
        ));
    }
    Ok(())
}

fn migrate_directories_impl(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
    progress: &mut dyn FnMut(MigrationProgress),
    copy_file: &mut dyn FnMut(&Path, &Path) -> io::Result<u64>,
    rename: &mut dyn FnMut(&Path, &Path) -> io::Result<()>,
) -> Result<MigrationReport, String> {
    let migration = resolve_migration(data_from, data_to, cache_from, cache_to)?;
    let total = tree_size(&migration.data_from)? + tree_size(&migration.cache_from)?;
    let data_pre_existed = migration.data_to.is_dir();
    let cache_pre_existed = migration.cache_to.is_dir();

    let data_staging = create_staging(&migration.data_to)?;
    let cache_staging = match create_staging(&migration.cache_to) {
        Ok(staging) => staging,
        Err(error) => {
            let _ = fs::remove_dir_all(&data_staging);
            return Err(error);
        }
    };

    let mut report = MigrationReport::default();
    let mut copied = 0;
    let mut progress_state = ProgressState::new();
    let mut copy_result = copy_tree(
        &migration.data_from,
        &data_staging,
        total,
        &mut copied,
        &mut report.files,
        &mut progress_state,
        &mut *progress,
        &mut *copy_file,
    );
    if copy_result.is_ok() {
        copy_result = copy_tree(
            &migration.cache_from,
            &cache_staging,
            total,
            &mut copied,
            &mut report.files,
            &mut progress_state,
            &mut *progress,
            &mut *copy_file,
        );
    }
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&data_staging);
        let _ = fs::remove_dir_all(&cache_staging);
        return Err(error);
    }

    if let Err(error) = promote(&data_staging, &migration.data_to, data_pre_existed, rename) {
        let _ = fs::remove_dir_all(&data_staging);
        let _ = fs::remove_dir_all(&cache_staging);
        return Err(error);
    }
    if let Err(error) = promote(
        &cache_staging,
        &migration.cache_to,
        cache_pre_existed,
        rename,
    ) {
        let _ = fs::remove_dir_all(&migration.data_to);
        if data_pre_existed {
            let _ = fs::create_dir_all(&migration.data_to);
        }
        let _ = fs::remove_dir_all(&data_staging);
        let _ = fs::remove_dir_all(&cache_staging);
        return Err(error);
    }

    report.bytes = copied;
    if report.files > 0 {
        progress(MigrationProgress {
            label: progress_state.last_label,
            copied: report.bytes,
            total,
        });
    }
    Ok(report)
}

/// Copy the current data and cache directories to new locations.
///
/// This deliberately does not remove the originals: the user can verify the
/// copy first. Both source directories are read-only during this operation.
/// Copies are staged in hidden sibling directories named
/// `<destination>.resonitex-staging-<uuid>` and promoted only after both trees
/// finish copying. A crash can leave those hidden staging siblings behind;
/// they are not cleaned up automatically on the next run, while the
/// destinations stay untouched until promotion.
pub fn migrate_directories(
    data_from: &Path,
    data_to: &Path,
    cache_from: &Path,
    cache_to: &Path,
    mut progress: impl FnMut(MigrationProgress),
) -> Result<MigrationReport, String> {
    migrate_directories_impl(
        data_from,
        data_to,
        cache_from,
        cache_to,
        &mut progress,
        &mut |from, to| fs::copy(from, to),
        &mut |from, to| fs::rename(from, to),
    )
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

    #[cfg(target_os = "linux")]
    #[test]
    fn url_handler_desktop_entry_points_at_the_game_handler() {
        let entry = url_handler_desktop_entry(Path::new("/games/Resonite"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains(
            "Exec=\"/games/Resonite/dotnet-runtime/dotnet\" \"/games/Resonite/Tools/ResoniteProtocolHandler/ResoniteProtocolHandler.dll\" %u\n"
        ));
        assert!(entry.contains(
            "MimeType=x-scheme-handler/resrec;x-scheme-handler/ressession;x-scheme-handler/resdb;x-scheme-handler/lnl-nat\n"
        ));
        assert!(entry.contains("Icon=steam_icon_2519830\n"));
        assert!(entry.contains("NoDisplay=true\n"));
        assert!(entry.contains("Terminal=false\n"));
    }

    #[test]
    fn desktop_exec_quote_escapes_specials_and_spaces() {
        let quoted = desktop_exec_quote("a b/$c`d\"e%f\\g");
        assert_eq!(quoted, "\"a b/\\$c\\`d\\\"e%%f\\\\g\"");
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

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "resonitex-game-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn set_modified(path: &Path, modified: SystemTime) {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    fn staging_entries(dir: &Path) -> Vec<PathBuf> {
        fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.contains(".resonitex-staging-"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn newest_log_picks_the_newest_regular_log_file() {
        let root = temp_root("newest-log");
        let log_dir = root.join("Logs");
        fs::create_dir_all(&log_dir).unwrap();
        let older = log_dir.join("older.log");
        let newer = log_dir.join("newer.log");
        fs::write(&older, b"old").unwrap();
        fs::write(&newer, b"new").unwrap();
        fs::write(log_dir.join("recent.txt"), b"ignore").unwrap();
        fs::create_dir_all(log_dir.join("folder.log")).unwrap();
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        set_modified(&older, base);
        set_modified(&newer, base + Duration::from_secs(10));

        let (path, modified) = newest_log(&log_dir).unwrap();
        assert_eq!(path, newer);
        assert_eq!(modified, base + Duration::from_secs(10));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_logs_prefers_an_existing_header_logs_override() {
        let root = temp_root("resolve-logs");
        let game = root.join("game");
        let logs = game.join("Logs");
        let custom = root.join("custom");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(&custom).unwrap();
        fs::write(
            logs.join("game.log"),
            format!("LogsPath: {}\n", custom.display()),
        )
        .unwrap();
        let custom_log = custom.join("custom.log");
        fs::write(&custom_log, b"custom").unwrap();

        let (logs_dir, latest, header) = resolve_logs(Some(&game));
        assert_eq!(logs_dir, Some(custom.clone()));
        assert_eq!(latest.map(|(path, _)| path), Some(custom_log));
        let header = header.expect("header");
        assert_eq!(header.logs_path, Some(custom));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_logs_uses_an_empty_custom_log_directory() {
        let root = temp_root("resolve-logs-empty");
        let game = root.join("game");
        let logs = game.join("Logs");
        let custom = root.join("custom");
        fs::create_dir_all(&logs).unwrap();
        fs::create_dir_all(&custom).unwrap();
        fs::write(
            logs.join("game.log"),
            format!("LogsPath: {}\n", custom.display()),
        )
        .unwrap();

        let (logs_dir, latest, header) = resolve_logs(Some(&game));
        assert_eq!(logs_dir, Some(custom.clone()));
        assert!(latest.is_none());
        let header = header.expect("header");
        assert_eq!(header.logs_path, Some(custom));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_logs_falls_back_to_the_game_logs_directory() {
        let root = temp_root("resolve-logs-default");
        let game = root.join("game");
        let logs = game.join("Logs");
        fs::create_dir_all(&logs).unwrap();
        let log = logs.join("game.log");
        fs::write(&log, "DataPath: /somewhere/Data\n").unwrap();

        let (logs_dir, latest, header) = resolve_logs(Some(&game));
        assert_eq!(logs_dir, Some(logs));
        assert_eq!(latest.map(|(path, _)| path), Some(log));
        let header = header.expect("header");
        assert!(header.logs_path.is_none());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn resolve_logs_without_a_game_directory_returns_nothing() {
        assert_eq!(resolve_logs(None), (None, None, None));
    }

    #[test]
    fn migration_rejects_parent_dir_destinations() {
        let root = migration_case();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let error = validate_migration(
            &data_from,
            &root.join("new/../escaped/Data"),
            &cache_from,
            &root.join("new/Cache"),
        )
        .unwrap_err();
        assert!(error.contains("must not contain '..'"));
        assert!(!root.join("escaped").exists());
        let error = validate_migration(
            &data_from,
            &root.join("new/Data"),
            &cache_from,
            &root.join("new/../escaped/Cache"),
        )
        .unwrap_err();
        assert!(error.contains("must not contain '..'"));
        assert!(!root.join("escaped").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn migration_rejects_a_symlinked_destination_overlap() {
        use std::os::unix::fs::symlink;
        let root = migration_case();
        let link = root.join("link");
        symlink(root.join("old/Data"), &link).unwrap();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let data_to = link.join("new");
        let cache_to = root.join("new/Cache");
        let error = validate_migration(&data_from, &data_to, &cache_from, &cache_to).unwrap_err();
        assert!(error.contains("must not be inside the source"));
        assert!(!root.join("old/Data/new").exists());
        let error =
            migrate_directories(&data_from, &data_to, &cache_from, &cache_to, |_| {}).unwrap_err();
        assert!(error.contains("must not be inside the source"));
        assert!(!root.join("old/Data/new").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn migration_rejects_symlink_destinations() {
        use std::os::unix::fs::symlink;
        let root = migration_case();
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        let link = root.join("link-dest");
        symlink(&target, &link).unwrap();
        let error = validate_migration(
            &root.join("old/Data"),
            &link,
            &root.join("old/Cache"),
            &root.join("new/Cache"),
        )
        .unwrap_err();
        assert!(error.contains("must not be a symlink"));
        let broken = root.join("broken-link");
        symlink(root.join("missing-target"), &broken).unwrap();
        let error = validate_migration(
            &root.join("old/Data"),
            &root.join("new/Data"),
            &root.join("old/Cache"),
            &broken,
        )
        .unwrap_err();
        assert!(error.contains("must not be a symlink"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn migration_succeeds_into_existing_empty_destinations_without_leftovers() {
        let root = migration_case();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let data_to = root.join("new/Data");
        let cache_to = root.join("new/Cache");
        fs::create_dir_all(&data_to).unwrap();
        fs::create_dir_all(&cache_to).unwrap();
        let report =
            migrate_directories(&data_from, &data_to, &cache_from, &cache_to, |_| {}).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(report.bytes, 9);
        assert_eq!(fs::read(data_to.join("sub/item.txt")).unwrap(), b"data");
        assert_eq!(fs::read(cache_to.join("blob.bin")).unwrap(), b"cache");
        assert!(staging_entries(&root.join("new")).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn failed_copy_cleans_staging_and_can_retry() {
        let root = migration_case();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let data_to = root.join("new/Data");
        let cache_to = root.join("new/Cache");

        let mut calls = 0;
        let mut failing_copy = |from: &Path, to: &Path| -> io::Result<u64> {
            calls += 1;
            if calls == 2 {
                return Err(io::Error::other("injected copy failure"));
            }
            fs::copy(from, to)
        };
        let mut rename = |from: &Path, to: &Path| fs::rename(from, to);
        let error = migrate_directories_impl(
            &data_from,
            &data_to,
            &cache_from,
            &cache_to,
            &mut |_| {},
            &mut failing_copy,
            &mut rename,
        )
        .unwrap_err();
        assert!(error.contains("injected copy failure"));
        assert!(!data_to.exists());
        assert!(!cache_to.exists());
        assert!(staging_entries(&root.join("new")).is_empty());

        let report =
            migrate_directories(&data_from, &data_to, &cache_from, &cache_to, |_| {}).unwrap();
        assert_eq!(report.files, 2);
        assert_eq!(report.bytes, 9);
        assert_eq!(fs::read(data_to.join("sub/item.txt")).unwrap(), b"data");
        assert_eq!(fs::read(cache_to.join("blob.bin")).unwrap(), b"cache");
        assert!(staging_entries(&root.join("new")).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn failed_second_promote_rolls_back_the_first_destination() {
        let root = migration_case();
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        let data_to = root.join("new/Data");
        let cache_to = root.join("new/Cache");
        fs::create_dir_all(&data_to).unwrap();

        let mut rename_calls = 0;
        let mut failing_rename = |from: &Path, to: &Path| -> io::Result<()> {
            rename_calls += 1;
            if rename_calls == 2 {
                return Err(io::Error::other("injected rename failure"));
            }
            fs::rename(from, to)
        };
        let mut copy = |from: &Path, to: &Path| fs::copy(from, to);
        let error = migrate_directories_impl(
            &data_from,
            &data_to,
            &cache_from,
            &cache_to,
            &mut |_| {},
            &mut copy,
            &mut failing_rename,
        )
        .unwrap_err();
        assert!(error.contains("injected rename failure"));
        assert!(data_to.is_dir());
        assert_eq!(fs::read_dir(&data_to).unwrap().count(), 0);
        assert!(!cache_to.exists());
        assert!(staging_entries(&root.join("new")).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn migration_progress_is_throttled_for_many_small_files() {
        let root = temp_root("progress");
        let data_from = root.join("old/Data");
        let cache_from = root.join("old/Cache");
        fs::create_dir_all(data_from.join("many")).unwrap();
        fs::create_dir_all(&cache_from).unwrap();
        for index in 0..512 {
            fs::write(data_from.join("many").join(format!("{index}.txt")), b"x").unwrap();
        }
        let data_to = root.join("new/Data");
        let cache_to = root.join("new/Cache");
        let mut events = Vec::new();
        let report = migrate_directories(&data_from, &data_to, &cache_from, &cache_to, |event| {
            events.push(event);
        })
        .unwrap();
        assert_eq!(report.files, 512);
        assert_eq!(report.bytes, 512);
        assert!(events.len() < 512);
        assert!(
            events.len() <= 64,
            "unexpected progress event count: {}",
            events.len()
        );
        assert!(events.iter().all(|event| !event.label.is_empty()));
        let last = events.last().expect("final progress event");
        assert_eq!(last.copied, report.bytes);
        assert_eq!(last.total, report.bytes);
        assert!(last.label.ends_with(".txt"));
        let _ = fs::remove_dir_all(root);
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

    #[test]
    fn home_selection_prefers_absolute_home_then_profile_then_dot() {
        let root = std::env::temp_dir().join("resonitex-game-home");
        let home = root.join("home");
        let profile = root.join("profile");

        assert_eq!(select_home(Some(home.clone()), Some(profile.clone())), home);
        assert_eq!(select_home(None, Some(profile.clone())), profile);
        assert_eq!(select_home(None, None), PathBuf::from("."));
        assert_eq!(
            select_home(Some(PathBuf::from("")), Some(PathBuf::from("profile"))),
            PathBuf::from(".")
        );
        assert_eq!(
            select_home(Some(PathBuf::from("home")), Some(profile.clone())),
            profile
        );
    }
}
