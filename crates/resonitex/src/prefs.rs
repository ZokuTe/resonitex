//! Install-wide settings and the stored session token.
//!
//! Kept outside the per-account database so the app can find out who was signed
//! in before opening that account's data.

#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};

use resonite_api::models::OnlineStatus;
use serde::de::Deserializer;
use serde::ser::{SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};

/// Service name under which the session token is stored in the system keyring.
const KEYRING_SERVICE: &str = "com.resonitex.Resonitex";

/// Small abstraction over the platform credential store so fallback and
/// migration behaviour can be tested without touching a real keyring.
trait SecretStore {
    /// Returns whether the token was saved in the keyring.
    fn store(&self, account: &str, token: &str) -> bool;
    fn load(&self, account: &str) -> Option<String>;
    fn delete(&self, account: &str);
}

struct KeyringStore;

impl SecretStore for KeyringStore {
    fn store(&self, account: &str, token: &str) -> bool {
        let entry = match keyring::v1::Entry::new(KEYRING_SERVICE, account) {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(
                    %error,
                    "system keyring unavailable; keeping session token in prefs.json"
                );
                return false;
            }
        };
        match entry.set_password(token) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(
                    %error,
                    "could not save session token in the system keyring; keeping it in prefs.json"
                );
                false
            }
        }
    }

    fn load(&self, account: &str) -> Option<String> {
        let entry = match keyring::v1::Entry::new(KEYRING_SERVICE, account) {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(
                    %error,
                    "could not access the system keyring while restoring the session"
                );
                return None;
            }
        };
        match entry.get_password() {
            Ok(token) if !token.is_empty() => Some(token),
            Ok(_) | Err(keyring::v1::Error::NoEntry) => None,
            Err(error) => {
                tracing::warn!(%error, "could not read session token from the system keyring");
                None
            }
        }
    }

    fn delete(&self, account: &str) {
        let entry = match keyring::v1::Entry::new(KEYRING_SERVICE, account) {
            Ok(entry) => entry,
            Err(error) => {
                tracing::warn!(
                    %error,
                    "could not access the system keyring while removing the session token"
                );
                return;
            }
        };
        match entry.delete_credential() {
            Ok(()) | Err(keyring::v1::Error::NoEntry) => {}
            Err(error) => {
                tracing::warn!(%error, "could not remove session token from the system keyring");
            }
        }
    }
}

/// What the window close button should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    /// Close the window and let CPUI quit with the last window.
    #[default]
    Quit,
    /// Keep the app alive and minimize the window to the tray.
    Tray,
}

impl CloseAction {
    pub const ALL: [Self; 2] = [Self::Quit, Self::Tray];

    pub fn code(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::Tray => "tray",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Quit => "appearance-close-quit",
            Self::Tray => "appearance-close-tray",
        }
    }
}

/// The least available presence status that still counts as an online
/// friend in the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FriendOnlineThreshold {
    /// Only friends looking to socialize.
    Sociable,
    /// Friends looking to socialize or online.
    #[default]
    Online,
    /// Also friends who are away.
    Away,
    /// Also friends who are busy.
    Busy,
}

impl FriendOnlineThreshold {
    pub const ALL: [Self; 4] = [Self::Sociable, Self::Online, Self::Away, Self::Busy];

    pub fn code(self) -> &'static str {
        match self {
            Self::Sociable => "sociable",
            Self::Online => "online",
            Self::Away => "away",
            Self::Busy => "busy",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "sociable" => Self::Sociable,
            "away" => Self::Away,
            "busy" => Self::Busy,
            _ => Self::Online,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Sociable => "presence-sociable",
            Self::Online => "presence-online",
            Self::Away => "presence-away",
            Self::Busy => "presence-busy",
        }
    }

    /// Whether `status` is at least as available as this threshold. Invisible
    /// and offline friends never count.
    pub fn includes(self, status: OnlineStatus) -> bool {
        let limit = match self {
            Self::Sociable => 0,
            Self::Online => 1,
            Self::Away => 2,
            Self::Busy => 3,
        };
        !matches!(status, OnlineStatus::Offline | OnlineStatus::Invisible) && status.rank() <= limit
    }
}

/// How the main window is framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowFrame {
    /// Use the desktop's own decoration behaviour. Linux tiling compositors
    /// that hide window decorations therefore get a borderless window.
    #[default]
    Auto,
    /// Draw Resonitex's own title bar and window controls.
    Custom,
    /// Leave decorations to the desktop so window-manager rules (including
    /// hiding decorations) apply.
    System,
}

impl WindowFrame {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Custom, Self::System];

    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Custom => "custom",
            Self::System => "system",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "custom" => Self::Custom,
            "system" => Self::System,
            _ => Self::Auto,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Auto => "appearance-window-frame-auto",
            Self::Custom => "appearance-window-frame-custom",
            Self::System => "appearance-window-frame-system",
        }
    }
}

/// On Linux, tiling compositors either draw no server-side decorations at all
/// or expect the user to hide them, so drawing our own frame would ignore the
/// user's desktop preference.
fn linux_desktop_hides_decorations() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_DESKTOP").unwrap_or_default();
    const HIDDEN: &[&str] = &[
        "hyprland",
        "sway",
        "river",
        "niri",
        "wayfire",
        "labwc",
        "bspwm",
        "dwm",
        "awesome",
        "qtile",
        "herbstluftwm",
        "xmonad",
        "spectrwm",
    ];
    desktop
        .split([':', ';'])
        .chain(session.split([':', ';']))
        .map(|part| part.trim().to_ascii_lowercase())
        .any(|part| HIDDEN.contains(&part.as_str()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAuth {
    pub user_id: String,
    /// The live token in memory. When `token_in_keyring` is set, `prefs.json`
    /// receives an empty string and the real secret lives in the keyring.
    pub token: String,
    pub username: String,
    pub(crate) token_in_keyring: bool,
}

impl Serialize for StoredAuth {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("StoredAuth", 3)?;
        state.serialize_field("user_id", &self.user_id)?;
        // Keep the field present for older versions that expect `token` to
        // deserialize, even when the secret is held by the keyring.
        let token = if self.token_in_keyring {
            ""
        } else {
            self.token.as_str()
        };
        state.serialize_field("token", token)?;
        state.serialize_field("username", &self.username)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for StoredAuth {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            user_id: String,
            #[serde(default)]
            token: String,
            #[serde(default)]
            username: String,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            user_id: raw.user_id,
            token: raw.token,
            username: raw.username,
            token_in_keyring: false,
        })
    }
}

/// Events that can be surfaced through the desktop notification daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    DirectMessage,
    SessionInvite,
    JoinRequest,
    ContactRequest,
    ContactAccepted,
    FriendOnline,
    FriendOffline,
    FriendSession,
    InventoryUpload,
    InventoryDownload,
    Connection,
    MessageFailed,
    StatusIncident,
}

/// One independent switch in Settings → Notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationSetting {
    Enabled,
    OnlyUnfocused,
    DirectMessages,
    SessionInvites,
    JoinRequests,
    ContactRequests,
    ContactAccepted,
    FriendOnline,
    FriendOffline,
    FriendSessions,
    InventoryUploads,
    InventoryDownloads,
    Connection,
    MessageFailed,
    StatusIncidents,
}

impl NotificationSetting {
    pub fn id(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::OnlyUnfocused => "only-unfocused",
            Self::DirectMessages => "direct-messages",
            Self::SessionInvites => "session-invites",
            Self::JoinRequests => "join-requests",
            Self::ContactRequests => "contact-requests",
            Self::ContactAccepted => "contact-accepted",
            Self::FriendOnline => "friend-online",
            Self::FriendOffline => "friend-offline",
            Self::FriendSessions => "friend-sessions",
            Self::InventoryUploads => "inventory-uploads",
            Self::InventoryDownloads => "inventory-downloads",
            Self::Connection => "connection",
            Self::MessageFailed => "message-failed",
            Self::StatusIncidents => "status-incidents",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Enabled => "notifications-enabled-label",
            Self::OnlyUnfocused => "notifications-only-unfocused-label",
            Self::DirectMessages => "notifications-direct-label",
            Self::SessionInvites => "notifications-session-invites-label",
            Self::JoinRequests => "notifications-join-requests-label",
            Self::ContactRequests => "notifications-contact-requests-label",
            Self::ContactAccepted => "notifications-contact-accepted-label",
            Self::FriendOnline => "notifications-friend-online-label",
            Self::FriendOffline => "notifications-friend-offline-label",
            Self::FriendSessions => "notifications-friend-sessions-label",
            Self::InventoryUploads => "notifications-uploads-label",
            Self::InventoryDownloads => "notifications-downloads-label",
            Self::Connection => "notifications-connection-label",
            Self::MessageFailed => "notifications-message-failed-label",
            Self::StatusIncidents => "notifications-incidents-label",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Enabled => "notifications-enabled-description",
            Self::OnlyUnfocused => "notifications-only-unfocused-description",
            Self::DirectMessages => "notifications-direct-description",
            Self::SessionInvites => "notifications-session-invites-description",
            Self::JoinRequests => "notifications-join-requests-description",
            Self::ContactRequests => "notifications-contact-requests-description",
            Self::ContactAccepted => "notifications-contact-accepted-description",
            Self::FriendOnline => "notifications-friend-online-description",
            Self::FriendOffline => "notifications-friend-offline-description",
            Self::FriendSessions => "notifications-friend-sessions-description",
            Self::InventoryUploads => "notifications-uploads-description",
            Self::InventoryDownloads => "notifications-downloads-description",
            Self::Connection => "notifications-connection-description",
            Self::MessageFailed => "notifications-message-failed-description",
            Self::StatusIncidents => "notifications-incidents-description",
        }
    }

    pub fn get(self, prefs: &NotificationPrefs) -> bool {
        match self {
            Self::Enabled => prefs.enabled,
            Self::OnlyUnfocused => prefs.only_when_unfocused,
            Self::DirectMessages => prefs.direct_messages,
            Self::SessionInvites => prefs.session_invites,
            Self::JoinRequests => prefs.join_requests,
            Self::ContactRequests => prefs.contact_requests,
            Self::ContactAccepted => prefs.contact_accepted,
            Self::FriendOnline => prefs.friend_online,
            Self::FriendOffline => prefs.friend_offline,
            Self::FriendSessions => prefs.friend_sessions,
            Self::InventoryUploads => prefs.inventory_uploads,
            Self::InventoryDownloads => prefs.inventory_downloads,
            Self::Connection => prefs.connection,
            Self::MessageFailed => prefs.message_failed,
            Self::StatusIncidents => prefs.status_incidents,
        }
    }

    pub fn set(self, prefs: &mut NotificationPrefs, value: bool) {
        match self {
            Self::Enabled => prefs.enabled = value,
            Self::OnlyUnfocused => prefs.only_when_unfocused = value,
            Self::DirectMessages => prefs.direct_messages = value,
            Self::SessionInvites => prefs.session_invites = value,
            Self::JoinRequests => prefs.join_requests = value,
            Self::ContactRequests => prefs.contact_requests = value,
            Self::ContactAccepted => prefs.contact_accepted = value,
            Self::FriendOnline => prefs.friend_online = value,
            Self::FriendOffline => prefs.friend_offline = value,
            Self::FriendSessions => prefs.friend_sessions = value,
            Self::InventoryUploads => prefs.inventory_uploads = value,
            Self::InventoryDownloads => prefs.inventory_downloads = value,
            Self::Connection => prefs.connection = value,
            Self::MessageFailed => prefs.message_failed = value,
            Self::StatusIncidents => prefs.status_incidents = value,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationPrefs {
    pub enabled: bool,
    /// Suppress notifications while the Resonitex window is focused.
    pub only_when_unfocused: bool,
    pub direct_messages: bool,
    pub session_invites: bool,
    pub join_requests: bool,
    pub contact_requests: bool,
    pub contact_accepted: bool,
    pub friend_online: bool,
    pub friend_offline: bool,
    pub friend_sessions: bool,
    pub inventory_uploads: bool,
    pub inventory_downloads: bool,
    pub connection: bool,
    pub message_failed: bool,
    pub status_incidents: bool,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            only_when_unfocused: true,
            direct_messages: true,
            session_invites: true,
            join_requests: true,
            contact_requests: true,
            contact_accepted: true,
            // Presence is useful but noisy; leave the fine-grained switches off
            // until the user asks for them.
            friend_online: false,
            friend_offline: false,
            friend_sessions: false,
            inventory_uploads: true,
            inventory_downloads: true,
            connection: true,
            message_failed: true,
            status_incidents: false,
        }
    }
}

impl NotificationPrefs {
    pub fn allows(&self, kind: NotificationKind) -> bool {
        if !self.enabled {
            return false;
        }
        match kind {
            NotificationKind::DirectMessage => self.direct_messages,
            NotificationKind::SessionInvite => self.session_invites,
            NotificationKind::JoinRequest => self.join_requests,
            NotificationKind::ContactRequest => self.contact_requests,
            NotificationKind::ContactAccepted => self.contact_accepted,
            NotificationKind::FriendOnline => self.friend_online,
            NotificationKind::FriendOffline => self.friend_offline,
            NotificationKind::FriendSession => self.friend_sessions,
            NotificationKind::InventoryUpload => self.inventory_uploads,
            NotificationKind::InventoryDownload => self.inventory_downloads,
            NotificationKind::Connection => self.connection,
            NotificationKind::MessageFailed => self.message_failed,
            NotificationKind::StatusIncident => self.status_incidents,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub machine_id: String,
    #[serde(default)]
    pub auth: Option<StoredAuth>,
    #[serde(default)]
    pub last_username: String,
    #[serde(default)]
    pub last_page: Option<String>,
    /// `None` follows the desktop locale; otherwise an explicit language code.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub inventory_view: Option<String>,
    #[serde(default)]
    pub world_category: Option<String>,
    #[serde(default)]
    pub notifications: NotificationPrefs,
    #[serde(default)]
    pub sidebar_expanded: Option<bool>,
    #[serde(default)]
    pub split_list_width: Option<f32>,
    #[serde(default)]
    pub settings_tab: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    /// `None` follows the system; otherwise `"light"` or `"dark"`.
    #[serde(default)]
    pub appearance: Option<String>,
    #[serde(default)]
    pub online_status: Option<String>,
    #[serde(default)]
    pub friend_online_threshold: Option<String>,
    /// Built-in theme id or `custom:<file-stem>`; `None` uses Flexoki.
    #[serde(default)]
    pub theme: Option<String>,
    /// Outermost window backdrop opacity, 0.0–1.0; `None` is fully opaque.
    #[serde(default)]
    pub window_opacity: Option<f32>,
    /// Sidebar and main-content background card opacity, 0.0–1.0.
    #[serde(default)]
    pub panel_opacity: Option<f32>,
    #[serde(default)]
    pub close_action: CloseAction,
    #[serde(default)]
    pub window_frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_updates_on_startup: Option<bool>,
    #[serde(default)]
    pub game_launch: crate::game::LaunchOptions,
    #[serde(default)]
    pub event_favorites: Vec<String>,
    #[serde(default)]
    pub activity_tab: Option<String>,
    /// Optional manual override for the Resonite install directory used by mod management.
    #[serde(default)]
    pub mods_path: Option<String>,
    /// Optional custom Resonite mod manifest URL.
    #[serde(default)]
    pub mods_manifest_url: Option<String>,
    #[serde(default)]
    pub mods_show_deprecated: bool,
    #[serde(default)]
    pub mods_auto_discovered: bool,
    /// Whether the launch command loads ResoniteModLoader. `None` enables it
    /// automatically when RML is present in the Resonite folder.
    #[serde(default)]
    pub mods_rml_launch: Option<bool>,
}

impl Prefs {
    pub fn auto_check_updates(&self) -> bool {
        self.check_updates_on_startup.unwrap_or(true)
    }

    pub fn theme_id(&self) -> &str {
        self.theme.as_deref().unwrap_or("flexoki")
    }

    pub fn window_opacity(&self) -> f32 {
        self.window_opacity.unwrap_or(1.0).clamp(0.0, 1.0)
    }

    pub fn panel_opacity(&self) -> f32 {
        self.panel_opacity.unwrap_or(1.0).clamp(0.0, 1.0)
    }

    pub fn friend_online_threshold(&self) -> FriendOnlineThreshold {
        self.friend_online_threshold
            .as_deref()
            .map(FriendOnlineThreshold::from_code)
            .unwrap_or_default()
    }

    pub fn window_frame(&self) -> WindowFrame {
        self.window_frame
            .as_deref()
            .map(WindowFrame::from_code)
            .unwrap_or_default()
    }

    /// Whether the window should let the desktop draw (or omit) decorations
    /// instead of drawing Resonitex's own title bar.
    pub fn uses_system_decorations(&self) -> bool {
        match self.window_frame() {
            WindowFrame::Custom => false,
            WindowFrame::System => true,
            WindowFrame::Auto => cfg!(target_os = "linux") && linux_desktop_hides_decorations(),
        }
    }

    pub fn path() -> PathBuf {
        let base = std::env::var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                PathBuf::from(home).join(".config")
            });
        base.join("resonitex/prefs.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path(), &KeyringStore)
    }

    fn load_from(path: &Path, store: &dyn SecretStore) -> Self {
        let mut prefs: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let mut dirty = false;
        if prefs.machine_id.is_empty() {
            prefs.machine_id = uuid::Uuid::new_v4().to_string();
            dirty = true;
        }
        if let Some(auth) = prefs.auth.as_mut() {
            if auth.token.is_empty() {
                if let Some(token) = store.load(&auth.user_id) {
                    auth.token = token;
                    auth.token_in_keyring = true;
                }
            } else if store.store(&auth.user_id, &auth.token) {
                // Migrate tokens written by older versions (or by a previous
                // plaintext fallback) out of prefs.json once the keyring works.
                auth.token_in_keyring = true;
                dirty = true;
            }
        }
        if dirty {
            prefs.save_to(path);
        }
        prefs
    }

    /// The stored session only when its token is available. Keyring metadata
    /// can outlive an unavailable keyring; that state behaves as signed out
    /// until the token can be read again.
    pub fn resolved_auth(&self) -> Option<&StoredAuth> {
        self.auth.as_ref().filter(|auth| !auth.token.is_empty())
    }

    pub fn save(&self) {
        self.save_to(&Self::path());
    }

    fn save_to(&self, path: &Path) {
        let Some(parent) = path.parent() else {
            return;
        };
        let _ = std::fs::create_dir_all(parent);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }

        let Ok(text) = serde_json::to_string_pretty(self) else {
            return;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let tmp = path.with_extension("json.tmp");
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(true).mode(0o600);
            if let Ok(mut file) = options.open(&tmp) {
                if file.write_all(text.as_bytes()).is_ok() {
                    let _ = file.sync_all();
                    let _ = std::fs::rename(&tmp, path);
                }
            }
        }
        #[cfg(not(unix))]
        {
            let _ = std::fs::write(path, text);
        }
    }

    pub fn set_auth(&mut self, user_id: &str, token: &str, username: &str) {
        self.set_auth_at(&Self::path(), &KeyringStore, user_id, token, username);
    }

    fn set_auth_at(
        &mut self,
        path: &Path,
        store: &dyn SecretStore,
        user_id: &str,
        token: &str,
        username: &str,
    ) {
        if let Some(previous) = self.auth.take() {
            if previous.token_in_keyring && previous.user_id != user_id {
                store.delete(&previous.user_id);
            }
        }
        let token_in_keyring = store.store(user_id, token);
        self.auth = Some(StoredAuth {
            user_id: user_id.to_string(),
            token: token.to_string(),
            username: username.to_string(),
            token_in_keyring,
        });
        self.last_username = username.to_string();
        self.save_to(path);
    }

    pub fn clear_auth(&mut self) {
        self.clear_auth_at(&Self::path(), &KeyringStore);
    }

    fn clear_auth_at(&mut self, path: &Path, store: &dyn SecretStore) {
        if let Some(previous) = self.auth.take() {
            if previous.token_in_keyring {
                store.delete(&previous.user_id);
            }
        }
        self.save_to(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_defaults_are_conservative() {
        let prefs = NotificationPrefs::default();
        assert!(prefs.enabled);
        assert!(prefs.only_when_unfocused);
        assert!(prefs.allows(NotificationKind::DirectMessage));
        assert!(prefs.allows(NotificationKind::ContactRequest));
        assert!(!prefs.allows(NotificationKind::FriendOnline));
        assert!(!prefs.allows(NotificationKind::FriendOffline));
    }

    #[test]
    fn older_prefs_without_notifications_still_load() {
        let prefs: Prefs =
            serde_json::from_str(r#"{"machine_id":"m","last_username":"x"}"#).unwrap();
        assert!(prefs.notifications.enabled);
        assert!(prefs.notifications.direct_messages);
        assert_eq!(prefs.close_action, CloseAction::Quit);
    }

    #[test]
    fn update_checks_default_on_and_can_be_disabled() {
        let prefs: Prefs = serde_json::from_str("{}").unwrap();
        assert!(prefs.auto_check_updates());

        let prefs: Prefs = serde_json::from_str(r#"{"check_updates_on_startup":false}"#).unwrap();
        assert!(!prefs.auto_check_updates());
    }

    #[test]
    fn close_action_round_trips_and_defaults_to_quit() {
        assert_eq!(CloseAction::default(), CloseAction::Quit);
        for action in CloseAction::ALL {
            let encoded = serde_json::to_string(&action).unwrap();
            let decoded: CloseAction = serde_json::from_str(&encoded).unwrap();
            assert_eq!(decoded, action);
        }
    }

    #[test]
    fn window_frame_modes_round_trip_and_respect_explicit_choice() {
        for mode in WindowFrame::ALL {
            assert_eq!(WindowFrame::from_code(mode.code()), mode);
            assert!(!mode.label_key().is_empty());
        }
        let custom = Prefs {
            window_frame: Some("custom".into()),
            ..Prefs::default()
        };
        assert!(!custom.uses_system_decorations());
        let system = Prefs {
            window_frame: Some("system".into()),
            ..Prefs::default()
        };
        assert!(system.uses_system_decorations());
        assert_eq!(WindowFrame::default(), WindowFrame::Auto);
    }

    #[test]
    fn theme_and_window_opacity_defaults_are_compatible() {
        let prefs: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(prefs.theme_id(), "flexoki");
        assert_eq!(prefs.window_opacity(), 1.0);
        let prefs: Prefs =
            serde_json::from_str(r#"{"theme":"nord","window_opacity":0.7}"#).unwrap();
        assert_eq!(prefs.theme_id(), "nord");
        assert!((prefs.window_opacity() - 0.7).abs() < 0.001);
        let clamped = Prefs {
            window_opacity: Some(-0.5),
            panel_opacity: Some(1.5),
            ..Prefs::default()
        };
        assert_eq!(clamped.window_opacity(), 0.0);
        assert_eq!(clamped.panel_opacity(), 1.0);
    }

    #[test]
    fn friend_online_threshold_round_trips_and_filters_by_availability() {
        assert_eq!(
            FriendOnlineThreshold::default(),
            FriendOnlineThreshold::Online
        );
        for threshold in FriendOnlineThreshold::ALL {
            assert_eq!(
                FriendOnlineThreshold::from_code(threshold.code()),
                threshold
            );
            assert!(!threshold.label_key().is_empty());
        }
        use OnlineStatus::*;
        assert!(FriendOnlineThreshold::Sociable.includes(Sociable));
        assert!(!FriendOnlineThreshold::Sociable.includes(Online));
        assert!(FriendOnlineThreshold::Online.includes(Sociable));
        assert!(FriendOnlineThreshold::Online.includes(Online));
        assert!(!FriendOnlineThreshold::Online.includes(Away));
        assert!(FriendOnlineThreshold::Away.includes(Away));
        assert!(!FriendOnlineThreshold::Away.includes(Busy));
        assert!(FriendOnlineThreshold::Busy.includes(Busy));
        assert!(!FriendOnlineThreshold::Busy.includes(Invisible));
        assert!(!FriendOnlineThreshold::Busy.includes(Offline));
    }

    #[test]
    fn master_switch_disables_every_category() {
        let prefs = NotificationPrefs {
            enabled: false,
            ..NotificationPrefs::default()
        };
        for kind in [
            NotificationKind::DirectMessage,
            NotificationKind::SessionInvite,
            NotificationKind::JoinRequest,
            NotificationKind::ContactRequest,
            NotificationKind::ContactAccepted,
            NotificationKind::FriendOnline,
            NotificationKind::FriendOffline,
            NotificationKind::FriendSession,
            NotificationKind::InventoryUpload,
            NotificationKind::InventoryDownload,
            NotificationKind::Connection,
            NotificationKind::MessageFailed,
            NotificationKind::StatusIncident,
        ] {
            assert!(!prefs.allows(kind), "{kind:?} should be disabled");
        }
    }

    #[test]
    fn every_switch_has_unique_keys() {
        let settings = [
            NotificationSetting::Enabled,
            NotificationSetting::OnlyUnfocused,
            NotificationSetting::DirectMessages,
            NotificationSetting::SessionInvites,
            NotificationSetting::JoinRequests,
            NotificationSetting::ContactRequests,
            NotificationSetting::ContactAccepted,
            NotificationSetting::FriendOnline,
            NotificationSetting::FriendOffline,
            NotificationSetting::FriendSessions,
            NotificationSetting::InventoryUploads,
            NotificationSetting::InventoryDownloads,
            NotificationSetting::Connection,
            NotificationSetting::MessageFailed,
            NotificationSetting::StatusIncidents,
        ];
        let mut ids = std::collections::HashSet::new();
        for setting in settings {
            assert!(ids.insert(setting.id()));
            assert!(!setting.label_key().is_empty());
            assert!(!setting.description_key().is_empty());
        }
    }

    #[derive(Default)]
    struct FakeStore {
        entries: std::sync::Mutex<std::collections::HashMap<String, String>>,
        available: std::sync::atomic::AtomicBool,
        fail_load: std::sync::atomic::AtomicBool,
    }

    impl FakeStore {
        fn available() -> Self {
            let store = Self::default();
            store
                .available
                .store(true, std::sync::atomic::Ordering::SeqCst);
            store
        }

        fn stored(&self, account: &str) -> Option<String> {
            self.entries.lock().unwrap().get(account).cloned()
        }
    }

    impl SecretStore for FakeStore {
        fn store(&self, account: &str, token: &str) -> bool {
            if !self.available.load(std::sync::atomic::Ordering::SeqCst) {
                return false;
            }
            self.entries
                .lock()
                .unwrap()
                .insert(account.to_string(), token.to_string());
            true
        }

        fn load(&self, account: &str) -> Option<String> {
            if !self.available.load(std::sync::atomic::Ordering::SeqCst)
                || self.fail_load.load(std::sync::atomic::Ordering::SeqCst)
            {
                return None;
            }
            self.entries.lock().unwrap().get(account).cloned()
        }

        fn delete(&self, account: &str) {
            if !self.available.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            self.entries.lock().unwrap().remove(account);
        }
    }

    struct TempPrefs(PathBuf);

    impl TempPrefs {
        fn new(name: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "resonitex-prefs-test-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                name
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir.join("prefs.json"))
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn text(&self) -> String {
            std::fs::read_to_string(&self.0).unwrap()
        }
    }

    impl Drop for TempPrefs {
        fn drop(&mut self) {
            if let Some(parent) = self.0.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }

    #[test]
    fn keyring_auth_round_trips_without_plaintext_token_on_disk() {
        let temp = TempPrefs::new("keyring-roundtrip");
        let store = FakeStore::available();
        let mut prefs = Prefs::default();
        prefs.set_auth_at(temp.path(), &store, "user-1", "secret-token", "Alice");

        assert_eq!(store.stored("user-1").as_deref(), Some("secret-token"));
        let disk = temp.text();
        assert!(!disk.contains("secret-token"));
        let json: serde_json::Value = serde_json::from_str(&disk).unwrap();
        assert_eq!(json["auth"]["token"], "");
        assert_eq!(json["auth"]["user_id"], "user-1");
        assert_eq!(json["auth"]["username"], "Alice");

        let mut loaded = Prefs::load_from(temp.path(), &store);
        let auth = loaded.resolved_auth().unwrap();
        assert_eq!(auth.token, "secret-token");
        assert_eq!(auth.user_id, "user-1");
        assert_eq!(auth.username, "Alice");
        assert!(auth.token_in_keyring);

        loaded.clear_auth_at(temp.path(), &store);
        assert!(store.stored("user-1").is_none());
        let reloaded = Prefs::load_from(temp.path(), &store);
        assert!(reloaded.auth.is_none());
        assert!(reloaded.resolved_auth().is_none());
    }

    #[test]
    fn keyring_failure_falls_back_to_plaintext_and_retries_migration() {
        let temp = TempPrefs::new("keyring-fallback");
        let unavailable = FakeStore::default();
        let mut prefs = Prefs::default();
        prefs.set_auth_at(temp.path(), &unavailable, "user-1", "secret-token", "Alice");

        assert!(unavailable.stored("user-1").is_none());
        assert!(temp.text().contains("secret-token"));

        let loaded = Prefs::load_from(temp.path(), &unavailable);
        let auth = loaded.resolved_auth().unwrap();
        assert_eq!(auth.token, "secret-token");
        assert!(!auth.token_in_keyring);
        // A failed migration attempt leaves the plaintext fallback in place.
        assert!(temp.text().contains("secret-token"));

        let working = FakeStore::available();
        let migrated = Prefs::load_from(temp.path(), &working);
        let auth = migrated.resolved_auth().unwrap();
        assert_eq!(auth.token, "secret-token");
        assert!(auth.token_in_keyring);
        assert_eq!(working.stored("user-1").as_deref(), Some("secret-token"));
        assert!(!temp.text().contains("secret-token"));
        let json: serde_json::Value = serde_json::from_str(&temp.text()).unwrap();
        assert_eq!(json["auth"]["token"], "");
    }

    #[test]
    fn legacy_plaintext_prefs_migrate_to_keyring_on_load() {
        let temp = TempPrefs::new("legacy-migration");
        std::fs::write(
            temp.path(),
            r#"{
              "machine_id": "m",
              "auth": {"user_id": "u1", "token": "legacy-secret", "username": "Old"},
              "last_username": "Old",
              "theme": "nord"
            }"#,
        )
        .unwrap();
        let store = FakeStore::available();
        let prefs = Prefs::load_from(temp.path(), &store);
        assert_eq!(prefs.theme_id(), "nord");
        let auth = prefs.resolved_auth().unwrap();
        assert_eq!(auth.token, "legacy-secret");
        assert_eq!(auth.username, "Old");
        assert!(auth.token_in_keyring);
        assert_eq!(store.stored("u1").as_deref(), Some("legacy-secret"));

        let disk = temp.text();
        assert!(!disk.contains("legacy-secret"));
        let json: serde_json::Value = serde_json::from_str(&disk).unwrap();
        assert_eq!(json["auth"]["token"], "");
        assert_eq!(json["theme"], "nord");

        let reloaded = Prefs::load_from(temp.path(), &store);
        assert_eq!(reloaded.resolved_auth().unwrap().token, "legacy-secret");
    }

    #[test]
    fn unavailable_keyring_leaves_session_signed_out_until_token_returns() {
        let temp = TempPrefs::new("keyring-unavailable");
        std::fs::write(
            temp.path(),
            r#"{
              "machine_id": "m",
              "auth": {"user_id": "u1", "token": "", "username": "Alice"}
            }"#,
        )
        .unwrap();
        let store = FakeStore::available();
        let prefs = Prefs::load_from(temp.path(), &store);
        assert!(prefs.resolved_auth().is_none());
        assert_eq!(prefs.auth.as_ref().unwrap().user_id, "u1");
        assert_eq!(prefs.auth.as_ref().unwrap().username, "Alice");
        assert!(!temp.text().contains("keyring-secret"));

        assert!(store.store("u1", "keyring-secret"));
        let prefs = Prefs::load_from(temp.path(), &store);
        assert_eq!(prefs.resolved_auth().unwrap().token, "keyring-secret");
    }

    #[test]
    fn replacing_or_clearing_account_removes_keyring_token() {
        let temp = TempPrefs::new("keyring-switch");
        let store = FakeStore::available();
        let mut prefs = Prefs::default();
        prefs.set_auth_at(temp.path(), &store, "u1", "token-1", "Alice");
        assert_eq!(store.stored("u1").as_deref(), Some("token-1"));

        prefs.set_auth_at(temp.path(), &store, "u2", "token-2", "Bob");
        assert!(store.stored("u1").is_none());
        assert_eq!(store.stored("u2").as_deref(), Some("token-2"));
        let disk = temp.text();
        assert!(!disk.contains("token-1"));
        assert!(!disk.contains("token-2"));
        assert_eq!(prefs.auth.as_ref().unwrap().user_id, "u2");

        prefs.clear_auth_at(temp.path(), &store);
        assert!(store.stored("u2").is_none());
    }

    #[test]
    fn keyring_backed_auth_keeps_compatible_token_field() {
        let auth = StoredAuth {
            user_id: "u".into(),
            token: "secret".into(),
            username: "n".into(),
            token_in_keyring: true,
        };
        let json: serde_json::Value = serde_json::to_value(&auth).unwrap();
        assert_eq!(json["token"], "");
        assert_eq!(json["user_id"], "u");
        assert_eq!(json["username"], "n");

        let legacy: StoredAuth =
            serde_json::from_str(r#"{"user_id":"u","token":"t","username":"n"}"#).unwrap();
        assert_eq!(legacy.token, "t");
        assert!(!legacy.token_in_keyring);
        let minimal: StoredAuth = serde_json::from_str(r#"{"user_id":"u"}"#).unwrap();
        assert_eq!(minimal.token, "");
        assert_eq!(minimal.username, "");
    }
}
