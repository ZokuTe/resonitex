use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use chrono::{DateTime, Utc};
use cpui::{Bitmap, Color, Ui, Waker};
use resonite_api::Error as ApiError;
use resonite_api::models::{
    Contact, ContactStatus, Message, MessageType, OnlineStatus, Record, RecordKind, Session,
    SessionInvite, SessionQuery, SessionType, Status, StorageQuota, User, WorldSearch,
};
use resonite_api::session_hash;

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
use crate::events::Event as CommunityEvent;
use crate::format;
use crate::i18n::{Language, Localizer};
use crate::media::AssetEntry;
use crate::mods::{ModAction, ModsEvent, ModsHandle};
use crate::net::{self, Command, ContactAction, Net, UploadStage};
use crate::prefs::{
    CloseAction, FriendOnlineThreshold, NotificationKind, NotificationSetting, Prefs,
};
use crate::session_cache::SessionCache;
use crate::store::{
    ContactMeta, Delivery, EventRow, MessageKind, Store, StoredMessage, ThreadRow, invite_name,
    user_db_path,
};
use crate::theme;

const MESSAGE_LIMIT: u32 = 600;
const WORLD_PAGE_SIZE: u32 = 60;
const ASSET_IMAGE_CONCURRENCY: usize = 12;
const AVATAR_CONCURRENCY: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Login,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Account,
    Appearance,
    Notifications,
    Game,
    Data,
    About,
}

impl SettingsTab {
    pub const ALL: [Self; 6] = [
        Self::Account,
        Self::Appearance,
        Self::Notifications,
        Self::Game,
        Self::Data,
        Self::About,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Appearance => "appearance",
            Self::Notifications => "notifications",
            Self::Game => "game",
            Self::Data => "data",
            Self::About => "about",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "appearance" => Self::Appearance,
            "notifications" => Self::Notifications,
            "game" => Self::Game,
            "data" => Self::Data,
            "about" => Self::About,
            _ => Self::Account,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Account => "users",
            Self::Appearance => "panel",
            Self::Notifications => "alert",
            Self::Game => "play",
            Self::Data => "file",
            Self::About => "settings",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Account => "settings-tab-account",
            Self::Appearance => "settings-tab-appearance",
            Self::Notifications => "settings-tab-notifications",
            Self::Game => "settings-tab-game",
            Self::Data => "settings-tab-data",
            Self::About => "settings-tab-about",
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Account => "settings-page-account",
            Self::Appearance => "settings-page-appearance",
            Self::Notifications => "settings-page-notifications",
            Self::Game => "settings-page-game",
            Self::Data => "settings-page-data",
            Self::About => "settings-page-about",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Account => "settings-page-account-description",
            Self::Appearance => "settings-page-appearance-description",
            Self::Notifications => "settings-page-notifications-description",
            Self::Game => "settings-page-game-description",
            Self::Data => "settings-page-data-description",
            Self::About => "settings-page-about-description",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Chats,
    Worlds,
    Discover,
    Mods,
    Status,
    Inventory,
    Contacts,
    Activity,
    Settings,
}

impl Page {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Chats => "chat",
            Self::Worlds => "world",
            Self::Discover => "compass",
            Self::Mods => "package",
            Self::Status => "server",
            Self::Inventory => "inbox",
            Self::Contacts => "users",
            Self::Activity => "activity",
            Self::Settings => "settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModsFilter {
    All,
    Installed,
    Updates,
}

impl ModsFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Installed, Self::Updates];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "mods-filter-all",
            Self::Installed => "mods-filter-installed",
            Self::Updates => "mods-filter-updates",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModProgressView {
    pub mod_id: String,
    pub name: String,
    pub version: String,
    pub progress: resonite_mod::InstallProgress,
}

/// The explorer's left-hand categories. Session categories are fetched from
/// `/sessions`; world categories use the paged record search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldCategory {
    All,
    Featured,
    Mmc26,
    Published,
    ActiveSessions,
    FriendSessions,
    HeadlessSessions,
    Social,
    Avatars,
    Games,
    Art,
    Tutorial,
    Education,
    Random,
    Mine,
    Groups,
}

impl WorldCategory {
    pub const ALL: [Self; 16] = [
        Self::All,
        Self::Featured,
        Self::Mmc26,
        Self::Published,
        Self::ActiveSessions,
        Self::FriendSessions,
        Self::HeadlessSessions,
        Self::Social,
        Self::Avatars,
        Self::Games,
        Self::Art,
        Self::Tutorial,
        Self::Education,
        Self::Random,
        Self::Mine,
        Self::Groups,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "worlds-cat-all",
            Self::Featured => "worlds-cat-featured",
            Self::Mmc26 => "worlds-cat-mmc26",
            Self::Published => "worlds-cat-published",
            Self::ActiveSessions => "worlds-cat-active-sessions",
            Self::FriendSessions => "worlds-cat-friend-sessions",
            Self::HeadlessSessions => "worlds-cat-headless",
            Self::Social => "worlds-cat-social",
            Self::Avatars => "worlds-cat-avatars",
            Self::Games => "worlds-cat-games",
            Self::Art => "worlds-cat-art",
            Self::Tutorial => "worlds-cat-tutorial",
            Self::Education => "worlds-cat-education",
            Self::Random => "worlds-cat-random",
            Self::Mine => "worlds-cat-mine",
            Self::Groups => "worlds-cat-groups",
        }
    }

    pub fn is_sessions(self) -> bool {
        matches!(
            self,
            Self::ActiveSessions | Self::FriendSessions | Self::HeadlessSessions
        )
    }

    pub fn is_group_worlds(self) -> bool {
        matches!(self, Self::Groups)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Featured => "featured",
            Self::Mmc26 => "mmc26",
            Self::Published => "published",
            Self::ActiveSessions => "active-sessions",
            Self::FriendSessions => "friend-sessions",
            Self::HeadlessSessions => "headless-sessions",
            Self::Social => "social",
            Self::Avatars => "avatars",
            Self::Games => "games",
            Self::Art => "art",
            Self::Tutorial => "tutorial",
            Self::Education => "education",
            Self::Random => "random",
            Self::Mine => "mine",
            Self::Groups => "groups",
        }
    }

    pub fn from_code(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|category| category.code() == code)
            .unwrap_or(Self::All)
    }

    pub fn tag(self) -> Option<&'static str> {
        match self {
            Self::Featured => Some("featured"),
            Self::Mmc26 => Some("mmc26"),
            Self::Social => Some("social"),
            Self::Avatars => Some("avatar"),
            Self::Games => Some("game"),
            Self::Art => Some("art"),
            Self::Tutorial => Some("tutorial"),
            Self::Education => Some("education"),
            _ => None,
        }
    }

    pub fn sort(self) -> &'static str {
        match self {
            Self::Random => "Random",
            Self::Mine | Self::Published => "LastUpdateDate",
            _ => "LastUpdateDate",
        }
    }
}

/// My worlds are the account's own uploaded world records. The public
/// paged search only returns published/listed worlds, so these come from the
/// account's records list instead and are filtered locally by name or tag.
fn filter_and_sort_my_worlds(mut records: Vec<Record>, query: &str) -> Vec<Record> {
    let query = query.trim().to_lowercase();
    records.retain(|record| {
        query.is_empty()
            || record.name.to_lowercase().contains(&query)
            || record
                .tags
                .iter()
                .any(|tag| tag.to_lowercase().contains(&query))
    });
    records.sort_by(|a, b| {
        b.last_modification_time
            .cmp(&a.last_modification_time)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    records
}

/// Session list filtering is client-side for the local categories and is
/// passed to the API for the common name/host/empty-headless switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionFilters {
    pub include_ended: bool,
    pub include_empty_headless: bool,
    pub min_active_users: u32,
}

impl Default for SessionFilters {
    fn default() -> Self {
        Self {
            include_ended: false,
            include_empty_headless: true,
            min_active_users: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityTab {
    Feed,
    Events,
}

impl ActivityTab {
    pub fn code(self) -> &'static str {
        match self {
            Self::Feed => "feed",
            Self::Events => "events",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "events" => Self::Events,
            _ => Self::Feed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum InventoryView {
    Icons,
    Details,
}

impl InventoryView {
    pub fn from_code(code: &str) -> Self {
        // `panes` was removed; keep the preference readable for old installs.
        match code {
            "details" => Self::Details,
            _ => Self::Icons,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Icons => "icons",
            Self::Details => "details",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityFilter {
    All,
    Presence,
    Contacts,
}

#[derive(Debug, Clone)]
pub enum ConnState {
    Offline,
    Connecting,
    Connected,
    Reconnecting(u64),
    Demo,
}

impl ConnState {
    pub fn label(&self, l10n: &Localizer) -> String {
        match self {
            Self::Offline => l10n.text("conn-offline"),
            Self::Connecting => l10n.text("conn-connecting"),
            Self::Connected => l10n.text("conn-connected"),
            Self::Reconnecting(secs) => l10n.text_with(
                "conn-reconnecting",
                &[("seconds", secs.to_string().as_str())],
            ),
            Self::Demo => l10n.text("conn-demo"),
        }
    }

    pub fn color(&self) -> Color {
        match self {
            Self::Connected => theme::c(theme::GREEN),
            Self::Connecting | Self::Reconnecting(_) => theme::c(theme::YELLOW),
            Self::Demo => theme::c(theme::BLUE),
            Self::Offline => theme::c(theme::RED),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PresenceView {
    pub status: OnlineStatus,
    pub online: bool,
    pub session_type: SessionType,
    pub session: Option<Session>,
    pub app_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Person {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub icon_url: Option<String>,
    pub registered_at: Option<DateTime<Utc>>,
    pub contact: Option<Contact>,
    pub meta: ContactMeta,
    pub presence: Option<PresenceView>,
}

impl Person {
    fn from_contact(contact: &Contact, meta: ContactMeta) -> Self {
        Self {
            id: contact.id.clone(),
            username: contact.username().to_string(),
            display_name: contact.display_name().to_string(),
            icon_url: contact.profile.as_ref().and_then(|p| p.icon_asset_url()),
            registered_at: None,
            contact: Some(contact.clone()),
            meta,
            presence: None,
        }
    }

    fn placeholder(id: &str) -> Self {
        Self {
            id: id.to_string(),
            username: id.to_string(),
            display_name: id.to_string(),
            icon_url: None,
            registered_at: None,
            contact: None,
            meta: ContactMeta::default(),
            presence: None,
        }
    }

    pub fn is_friend(&self) -> bool {
        self.contact
            .as_ref()
            .map(Contact::is_friend)
            .unwrap_or(false)
    }

    pub fn is_incoming(&self) -> bool {
        self.contact
            .as_ref()
            .map(Contact::is_incoming_request)
            .unwrap_or(false)
    }

    pub fn is_outgoing(&self) -> bool {
        self.contact
            .as_ref()
            .map(Contact::is_outgoing_request)
            .unwrap_or(false)
    }

    pub fn is_blocked(&self) -> bool {
        self.contact
            .as_ref()
            .is_some_and(|contact| contact.contact_status == ContactStatus::Blocked)
    }

    pub fn online(&self) -> bool {
        self.presence.as_ref().map(|p| p.online).unwrap_or(false)
    }

    pub fn initial(&self) -> String {
        let name = crate::ui::rtf::plain_text(&self.display_name);
        let name = name.trim();
        name.chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "?".into())
    }

    pub fn status_line(&self, l10n: &Localizer) -> String {
        match &self.presence {
            Some(p) if p.online => {
                let base = match p.status {
                    OnlineStatus::Away => l10n.text("presence-away"),
                    OnlineStatus::Busy => l10n.text("presence-busy"),
                    OnlineStatus::Sociable => l10n.text("presence-sociable"),
                    _ => {
                        if let Some(session) = &p.session {
                            match session.name.as_ref().filter(|n| !n.is_empty()) {
                                Some(name) => l10n
                                    .text_with("presence-in-session", &[("name", name.as_str())]),
                                None => l10n.text("presence-in-a-session"),
                            }
                        } else {
                            l10n.text("presence-online")
                        }
                    }
                };
                if p.status == OnlineStatus::Away || p.status == OnlineStatus::Busy {
                    if let Some(session) = &p.session {
                        if let Some(name) = session.name.as_ref().filter(|n| !n.is_empty()) {
                            return format!("{base} · {name}");
                        }
                    }
                }
                base
            }
            Some(_) => match self.meta.last_seen_online {
                Some(at) => {
                    let ago = format::ago(at, l10n);
                    l10n.text_with("presence-last-seen", &[("time", ago.as_str())])
                }
                None => l10n.text("presence-offline"),
            },
            None => match self.meta.last_seen_online {
                Some(at) => {
                    let ago = format::ago(at, l10n);
                    l10n.text_with("presence-last-seen", &[("time", ago.as_str())])
                }
                None => l10n.text("presence-offline"),
            },
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InvitePayload {
    pub name: Option<String>,
    pub description: Option<String>,
    pub meta: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum MessagePayload {
    Other,
    Invite(Option<InvitePayload>),
    Sound(Option<Record>),
    Object(Option<Record>),
}

#[derive(Debug, Clone, Default)]
pub struct ThreadMessages {
    pub messages: Vec<StoredMessage>,
    pub payloads: Vec<MessagePayload>,
}

impl ThreadMessages {
    pub fn new(messages: Vec<StoredMessage>) -> Self {
        let payloads = messages
            .iter()
            .map(|message| match message.kind() {
                MessageKind::Invite => MessagePayload::Invite(parse_invite_payload(&message.body)),
                MessageKind::Sound => MessagePayload::Sound(parse_record(&message.body)),
                MessageKind::Object => MessagePayload::Object(parse_record(&message.body)),
                _ => MessagePayload::Other,
            })
            .collect();
        Self { messages, payloads }
    }
}

fn parse_invite_payload(body: &str) -> Option<InvitePayload> {
    let invite: SessionInvite = serde_json::from_str(body).ok()?;
    let mut meta = String::new();
    if let Some(host) = &invite.host_username {
        meta.push('@');
        meta.push_str(host);
    }
    if let Some(users) = invite.active_users {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        use std::fmt::Write as _;
        let _ = write!(meta, "{}/{}", users, invite.max_users.unwrap_or(0));
    }
    if let Some(level) = &invite.access_level {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(level);
    }
    Some(InvitePayload {
        name: invite.name,
        description: invite.description,
        meta,
        url: invite
            .session_urls
            .into_iter()
            .next()
            .filter(|url| !url.is_empty()),
    })
}

#[derive(Debug, Clone)]
pub struct ThreadView {
    pub peer_id: String,
    pub name: String,
    pub preview: String,
    pub at: DateTime<Utc>,
    pub unread: u32,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
pub enum Dialog {
    None,
    AddContact,
    RemoveContact { peer_id: String },
    ClearHistory,
    NewFolder,
    DeleteRecord { id: String },
    GameMigration,
    UninstallMod { mod_id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerTone {
    Info,
    Error,
}

#[derive(Debug, Clone)]
pub struct Banner {
    pub text: String,
    pub tone: BannerTone,
}

pub(crate) struct CachedSnapshot {
    user_id: String,
    contacts: Vec<Contact>,
    events: Vec<EventRow>,
    meta: HashMap<String, ContactMeta>,
    threads: Vec<ThreadRow>,
}

#[derive(Debug, Clone)]
pub(crate) enum FileDialogRequest {
    Upload,
    Download { url: String, name: String },
    Media { peer_id: String },
    GamePath { field: crate::game::GamePathField },
    ModsPath,
}

pub enum UiEvent {
    Net(net::Event),
    CachedLoaded(CachedSnapshot),
    Avatar {
        user_id: String,
        url: String,
        image: Option<Bitmap>,
    },
    AssetImage {
        url: String,
        entry: AssetEntry,
    },
    AssetImageFailed {
        url: String,
    },
    UploadPicked(Option<PathBuf>),
    MediaPicked {
        peer_id: String,
        path: PathBuf,
    },
    MediaReady {
        peer_id: String,
        filename: String,
        mime: String,
        data: Vec<u8>,
        duration_ms: Option<u64>,
    },
    MediaPrepared {
        peer_id: String,
        id: String,
        at: DateTime<Utc>,
        result: Result<Box<PreparedMedia>, String>,
    },
    VoiceStarted(Result<crate::voice::VoiceRecorder, String>),
    VoiceClip(Result<(Vec<u8>, u64), crate::voice::VoiceError>),
    AudioStarted {
        id: String,
        duration: Option<Duration>,
    },
    AudioEnded {
        id: String,
    },
    PanoramaSource {
        url: String,
        generation: u64,
        result: Option<Arc<crate::ui::panorama::Equirect>>,
    },
    PanoramaFrame {
        generation: u64,
        seq: u64,
        frame: Option<Bitmap>,
    },
    DownloadPicked {
        url: String,
        name: String,
        path: PathBuf,
    },
    DownloadReady {
        name: String,
        path: PathBuf,
        error: Option<String>,
    },
    AudioReady {
        id: String,
        url: String,
        bytes: Vec<u8>,
    },
    AudioFailed {
        id: String,
        error: String,
    },
    GamePathPicked {
        field: crate::game::GamePathField,
        path: PathBuf,
    },
    GameMigrationProgress {
        label: String,
        copied: u64,
        total: u64,
    },
    GameMigrationDone {
        result: Result<crate::game::MigrationReport, String>,
        data_to: PathBuf,
        cache_to: PathBuf,
    },
    UpdateCheck(Result<Option<crate::update::UpdateInfo>, String>),
    NotificationClicked {
        peer_id: String,
    },
    Events(Result<Vec<CommunityEvent>, String>),
    Discover {
        seq: u64,
        result: Result<Vec<DiscoverItem>, String>,
    },
    Mods(ModsEvent),
    ModsPathPicked(Option<PathBuf>),
    RetryAsset(String),
    MediaTimeout(String),
    SendTimeout(String),
    AddSearch {
        seq: u64,
        query: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct GameMigration {
    pub running: bool,
    pub label: String,
    pub copied: u64,
    pub total: u64,
    pub error: Option<String>,
}

pub(crate) const GAME_SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Debounced persistence state for the Game settings tab.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PendingGameSave {
    pub(crate) dirty: bool,
    pub(crate) due: Option<Instant>,
    pub(crate) error_shown: bool,
}

impl PendingGameSave {
    pub(crate) fn mark(&mut self, now: Instant) {
        self.dirty = true;
        self.due = Some(now + GAME_SAVE_DEBOUNCE);
    }

    pub(crate) fn take_due(&mut self, now: Instant) -> bool {
        if self.dirty && self.due.is_some_and(|due| now >= due) {
            self.due = None;
            true
        } else {
            false
        }
    }

    pub(crate) fn succeeded(&mut self) {
        self.dirty = false;
        self.due = None;
        self.error_shown = false;
    }

    /// Records a failed save; returns true when the failure banner should be
    /// shown for this failure streak.
    pub(crate) fn failed(&mut self) -> bool {
        self.due = None;
        if self.error_shown {
            false
        } else {
            self.error_shown = true;
            true
        }
    }
}

pub struct Backend {
    pub runtime: tokio::runtime::Handle,
    pub net: Net,
    pub mods: ModsHandle,
    pub tx: Sender<UiEvent>,
    pub rx: Option<Receiver<UiEvent>>,
    pub prefs: Prefs,
    pub demo: bool,
    pub wake: Arc<Mutex<Option<Waker>>>,
    pub session_cache: Arc<SessionCache>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryLocation {
    pub label: String,
    pub owner: String,
    pub owner_name: Option<String>,
    pub root_path: String,
    pub root_label: String,
    pub read_only: bool,
    pub path: String,
}

pub struct UploadView {
    pub path: String,
    pub stage: UploadStage,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone)]
pub struct MediaProgressView {
    pub stage: UploadStage,
    pub done: u64,
    pub total: u64,
}

pub struct PreparedMedia {
    pub upload: crate::inventory::InventoryUpload,
    pub kind: crate::inventory::MessageMediaKind,
    pub body: String,
    pub preview: Option<(String, AssetEntry)>,
}

pub(crate) enum AudioCommand {
    Play {
        id: String,
        url: String,
        bytes: Vec<u8>,
    },
    Pause,
    Resume,
    Stop,
}

#[derive(Default)]
pub struct AudioState {
    pub playing: Option<String>,
    pub loading: Option<String>,
    pub paused: bool,
    pub duration: Option<Duration>,
    pub error: Option<String>,
    pub error_id: Option<String>,
    worker: Option<std::sync::mpsc::Sender<AudioCommand>>,
}

pub(crate) struct ModSearchEntry {
    pub(crate) fields: Vec<String>,
    pub(crate) sort_name: String,
    pub(crate) rank: u8,
}

pub(crate) struct ModsSnapshot {
    pub(crate) mods: Vec<resonite_mod::Mod>,
    pub(crate) by_id: HashMap<String, usize>,
    pub(crate) search: Vec<ModSearchEntry>,
    pub(crate) categories: Arc<Vec<String>>,
}

pub(crate) struct ModsViewCache {
    pub(crate) raw_query: String,
    pub(crate) query: String,
    pub(crate) filter: ModsFilter,
    pub(crate) category: Option<String>,
    pub(crate) show_deprecated: bool,
    pub(crate) revision: u64,
    pub(crate) snapshot: Arc<ModsSnapshot>,
    pub(crate) filtered: Arc<Vec<usize>>,
    pub(crate) visible_count: usize,
    pub(crate) installed_count: usize,
    pub(crate) updates_count: usize,
}

pub(crate) struct ModsDetailPrepared {
    pub(crate) version_choices: Vec<(semver::Version, String)>,
    pub(crate) authors: String,
    pub(crate) tags_platforms: Vec<String>,
}

pub(crate) struct ModsDetailCache {
    pub(crate) revision: u64,
    pub(crate) selected_id: String,
    pub(crate) language: Language,
    pub(crate) prepared: Arc<ModsDetailPrepared>,
}

pub(crate) struct ModsPathCache {
    pub(crate) effective: Option<PathBuf>,
    pub(crate) valid: bool,
}

pub(crate) struct ActivityViewCache {
    pub filter: ActivityFilter,
    pub language: Language,
    pub revision: u64,
    pub offset_seconds: i32,
    pub rows: Arc<Vec<(crate::store::EventRow, String)>>,
    pub feed: Arc<Vec<crate::views::activity::ActivityFeedRow>>,
}

pub(crate) struct WorldSessionsCache {
    pub owner: String,
    pub world_id: String,
    pub revision: u64,
    pub sessions: Arc<Vec<Session>>,
}

pub(crate) struct VisibleSessionsCache {
    pub category: crate::state::WorldCategory,
    pub search: String,
    pub filters: SessionFilters,
    pub sessions_revision: u64,
    pub people_revision: u64,
    pub sessions: Arc<Vec<Session>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoginField {
    Username,
    Password,
    Totp,
}

pub struct Root {
    pub(crate) screen: Screen,
    pub(crate) window_active: bool,
    pub(crate) window_hidden: bool,
    started: bool,
    pub(crate) pending_clipboard: Option<String>,
    pub(crate) focus_window_requested: bool,
    pub(crate) tray: Option<cpui_desktop::Tray>,
    pub(crate) tray_tried: bool,
    pub(crate) waker_set: Arc<Mutex<Option<Waker>>>,
    pub(crate) page: Page,
    pub(crate) conn: ConnState,
    pub(crate) demo: bool,

    pub(crate) prefs: Prefs,
    pub(crate) l10n: Localizer,
    pub(crate) notifier: crate::notify::Notifier,
    pub(crate) sidebar_expanded: bool,
    pub(crate) online_status: OnlineStatus,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) game: crate::game::GameInfo,
    pub(crate) game_launch: crate::game::LaunchOptions,
    pub(crate) game_save: PendingGameSave,
    pub(crate) rml_installed_cache: Option<bool>,
    pub(crate) game_command_cache: Option<String>,
    pub(crate) game_data_path: String,
    pub(crate) game_cache_path: String,
    pub(crate) game_logs_path: String,
    pub(crate) game_device: String,
    pub(crate) game_join: String,
    pub(crate) game_open: String,
    pub(crate) game_cloud_profile: String,
    pub(crate) game_migration: GameMigration,
    pub(crate) game_migration_confirm: bool,
    pub(crate) store: Option<Store>,
    pub(crate) message_count: Option<u64>,
    pub(crate) session_cache: Arc<SessionCache>,
    pub(crate) net: Net,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) ui_tx: Sender<UiEvent>,
    pub(crate) ui_rx: Option<Receiver<UiEvent>>,

    pub(crate) me: Option<User>,
    pub(crate) me_id: String,
    pub(crate) telemetry: Option<(u64, u64)>,
    pub(crate) banner: Option<Banner>,
    banner_deadline: Option<std::time::Instant>,
    pub(crate) banner_seq: u64,

    pub(crate) contacts: Vec<Contact>,
    pub(crate) people: HashMap<String, Person>,
    pub(crate) statuses: HashMap<String, Status>,
    pub(crate) sessions: HashMap<String, Session>,
    live_statuses: HashSet<String>,
    pub(crate) threads: Vec<ThreadView>,
    pub(crate) contact_state: HashMap<String, (bool, bool, bool)>,
    pub(crate) loaded_once: bool,

    pub(crate) inventory_owner: String,
    pub(crate) inventory_owner_name: Option<String>,
    pub(crate) inventory_root_path: String,
    pub(crate) inventory_root_label: String,
    pub(crate) inventory_read_only: bool,
    pub(crate) inventory_trail: Vec<InventoryLocation>,
    pub(crate) inventory_path: String,
    pub(crate) inventory_records: Vec<Record>,
    pub(crate) inventory_loading: bool,
    pub(crate) inventory_error: Option<String>,
    pub(crate) inventory_selected: Option<String>,
    pub(crate) inventory_view: InventoryView,
    pub(crate) inventory_detail_open: bool,
    pub(crate) inventory_storage: Option<StorageQuota>,
    pub(crate) inventory_upload: Option<UploadView>,
    pub(crate) inventory_search: String,
    pub(crate) single_instance: Option<cpui_desktop::SingleInstance>,
    pub(crate) applied_theme_key: Option<(Option<String>, Option<String>, Option<String>)>,
    pub(crate) theme_choices: Vec<theme::ThemeChoice>,
    pub(crate) theme_options: Vec<(String, String)>,
    pub(crate) window_opacity_dirty: bool,
    pub(crate) panel_opacity_dirty: bool,
    pub(crate) file_dialog_request: Option<FileDialogRequest>,
    pub(crate) file_dialog_active: Option<FileDialogRequest>,
    pub(crate) inventory_revision: u64,
    pub(crate) inventory_view_key: Option<(String, u64)>,
    pub(crate) inventory_view_records: Arc<Vec<Record>>,
    pub(crate) inventory_layout_cache: Option<crate::views::inventory::InventoryLayoutCache>,
    pub(crate) threads_revision: u64,
    pub(crate) thread_view_key: Option<(String, u64)>,
    pub(crate) thread_view_rows: Arc<Vec<ThreadView>>,
    pub(crate) page_labels: Option<Arc<crate::views::PageLabels>>,
    pub(crate) badge_cache: crate::views::BadgeCache,
    pub(crate) people_revision: u64,
    pub(crate) contact_view_key: Option<(String, u64, u64)>,
    pub(crate) contact_view_rows: Arc<Vec<crate::views::contacts::ContactListRow>>,
    pub(crate) contact_view_unread: Arc<HashMap<String, u32>>,
    pub(crate) mods_revision: u64,
    pub(crate) mods_view_cache: Option<ModsViewCache>,
    pub(crate) mods_detail_cache: Option<ModsDetailCache>,
    pub(crate) activity_revision: u64,
    pub(crate) activity_view_cache: Option<ActivityViewCache>,
    pub(crate) community_events_cache: Option<crate::views::activity::CommunityEventsCache>,
    pub(crate) sessions_revision: u64,
    pub(crate) visible_sessions_cache: Option<VisibleSessionsCache>,
    world_session_counts: Option<(u64, HashMap<String, HashMap<String, usize>>)>,
    world_sessions_cache: Option<WorldSessionsCache>,
    pub(crate) world_search: String,
    pub(crate) folder_input: String,
    pub(crate) delete_confirm: String,
    pub(crate) asset_images: HashMap<String, Bitmap>,
    /// Cover-cropped to [`crate::ui::widgets::CARD_MEDIA_ASPECT`] for card
    /// previews, so rendering a grid does not allocate bitmaps every frame.
    pub(crate) asset_covers: HashMap<String, Bitmap>,
    /// Fit-and-centered in a transparent thumbnail canvas for icons and
    /// transparent-background item images.
    pub(crate) asset_contains: HashMap<String, Bitmap>,
    pub(crate) asset_image_dims: HashMap<String, (u32, u32)>,
    pub(crate) asset_image_pending: HashSet<String>,
    pub(crate) asset_image_failed: HashSet<String>,
    asset_image_retries: HashMap<String, u8>,
    asset_image_retry_at: HashMap<String, std::time::Instant>,
    pub(crate) audio: AudioState,
    pub(crate) media_progress: Option<MediaProgressView>,
    pub(crate) media_pending_id: Option<String>,
    media_deadline: Option<std::time::Instant>,
    pub(crate) voice_recorder: Option<crate::voice::VoiceRecorder>,

    pub(crate) mods: ModsHandle,
    pub(crate) mods_map: resonite_mod::ModIndex,
    pub(crate) mods_loaded: bool,
    pub(crate) mods_loading: bool,
    pub(crate) mods_error: Option<String>,
    pub(crate) mods_seq: u64,
    pub(crate) mods_filter: ModsFilter,
    pub(crate) mods_category: Option<String>,
    pub(crate) mods_query: String,
    pub(crate) mods_selected: Option<String>,
    pub(crate) mods_selected_version: Option<semver::Version>,
    pub(crate) mods_operations: HashMap<String, ModAction>,
    pub(crate) mods_progress: Option<ModProgressView>,
    pub(crate) mods_discovering: bool,
    pub(crate) mods_discover_seq: u64,
    pub(crate) mods_syncing: bool,
    pub(crate) mods_folder_dirty: bool,
    pub(crate) mods_sync_seq: u64,
    pub(crate) mods_batch_updating: bool,
    pub(crate) mods_batch_ids: HashSet<String>,
    pub(crate) mods_path_cache: Option<ModsPathCache>,
    pub(crate) mods_cancelling: bool,
    pub(crate) mods_manifest_input: String,

    pub(crate) update: crate::update::UpdateState,
    pub(crate) status_data: Option<Arc<net::ServerStatusData>>,
    pub(crate) status_loading: bool,
    status_incidents_seen: Option<HashSet<u64>>,
    pub(crate) status_error: Option<String>,
    status_seq: u64,

    pub(crate) world_category: WorldCategory,
    pub(crate) worlds: Arc<Vec<Record>>,
    pub(crate) worlds_loading: bool,
    pub(crate) worlds_error: Option<String>,
    pub(crate) worlds_offset: u32,
    pub(crate) worlds_has_more: bool,
    worlds_seq: u64,
    pub(crate) selected_world: Option<Record>,
    pub(crate) world_preview_open: bool,
    pub(crate) world_detail_loading: bool,
    world_detail_seq: u64,
    pub(crate) sessions_list: Vec<Session>,
    pub(crate) sessions_loading: bool,
    pub(crate) sessions_error: Option<String>,
    sessions_seq: u64,
    pub(crate) session_filters: SessionFilters,
    pub(crate) selected_session: Option<Session>,
    pub(crate) session_detail_loading: bool,
    session_detail_seq: u64,
    pub(crate) panorama_yaw: f32,
    pub(crate) panorama_pitch: f32,
    pub(crate) panorama_fov: f32,
    pub(crate) panorama_drag: Option<(f32, f32, f32, f32)>,
    panorama_velocity: (f32, f32),
    panorama_last_move: Option<std::time::Instant>,
    panorama_inertia: bool,
    panorama_last_tick: Option<std::time::Instant>,
    pub(crate) panorama_url: Option<String>,
    pub(crate) panorama_source: Option<Arc<crate::ui::panorama::Equirect>>,
    pub(crate) panorama_frame: Option<Bitmap>,
    panorama_generation: u64,
    panorama_source_pending: bool,
    panorama_source_loading: bool,
    panorama_render_seq: u64,
    panorama_frame_seq: u64,
    panorama_render_inflight: bool,
    panorama_render_dirty: bool,
    panorama_render_dragging: bool,
    panorama_last_render_at: Option<std::time::Instant>,

    pub(crate) discover_search: String,
    pub(crate) discover_source: DiscoverSource,
    pub(crate) discover_category: DiscoverCategory,
    pub(crate) discover_items: Arc<Vec<DiscoverItem>>,
    pub(crate) discover_loading: bool,
    pub(crate) discover_error: Option<String>,
    pub(crate) discover_query: String,
    pub(crate) discover_selected: Option<String>,
    discover_seq: u64,

    pub(crate) profile_worlds: Vec<Record>,
    pub(crate) profile_worlds_for: Option<String>,
    pub(crate) profile_worlds_loading: bool,
    pub(crate) profile_worlds_error: Option<String>,
    profile_worlds_seq: u64,

    pub(crate) selected_peer: Option<String>,
    composer_drafts: HashMap<String, String>,
    pub(crate) page_contact: Option<String>,
    pub(crate) thread_messages: Arc<ThreadMessages>,
    pub(crate) thread_loading: bool,
    pub(crate) fetched_threads: HashSet<String>,
    pub(crate) detail_open: bool,

    pub(crate) events: Vec<crate::store::EventRow>,
    pub(crate) activity_tab: ActivityTab,
    pub(crate) community_events: Arc<Vec<CommunityEvent>>,
    pub(crate) community_events_loading: bool,
    pub(crate) community_events_error: Option<String>,
    pub(crate) activity_filter: ActivityFilter,
    pub(crate) user_menu_open: bool,
    pub(crate) note_editing: bool,
    pub(crate) note_edit_peer: Option<String>,

    pub(crate) chat_search: String,
    pub(crate) contact_search: String,
    pub(crate) composer: String,
    pub(crate) username_input: String,
    pub(crate) password_input: String,
    pub(crate) totp_input: String,
    pub(crate) add_search: String,
    pub(crate) note_input: String,
    pub(crate) tag_input: String,
    pub(crate) profile_tagline: String,
    pub(crate) profile_bio: String,
    pub(crate) profile_saving: bool,
    pub(crate) game_extra_args: String,
    pub(crate) game_migration_phrase: String,

    pub(crate) login_busy: bool,
    pub(crate) login_error: Option<String>,
    pub(crate) login_error_field: Option<LoginField>,
    pub(crate) login_focus: Option<LoginField>,
    pub(crate) show_totp: bool,
    pub(crate) show_password: bool,
    pub(crate) dialog: Dialog,
    pub(crate) dialog_shown: Option<&'static str>,
    pub(crate) update_calls: u32,
    pub(crate) toast_seq: u64,
    pub(crate) add_results: Vec<User>,
    pub(crate) add_busy: bool,
    add_seq: u64,
    pub(crate) profile_requested: HashSet<String>,

    pub(crate) avatars: HashMap<String, Bitmap>,
    pub(crate) avatar_pending: HashSet<String>,
    avatar_failed: HashSet<String>,
}

impl Root {
    pub fn attach_single_instance(&mut self, instance: cpui_desktop::SingleInstance) {
        self.single_instance = Some(instance);
    }

    pub(crate) fn copy_to_clipboard(&mut self, text: impl Into<String>) {
        self.pending_clipboard = Some(text.into());
    }

    fn spawn_event(&self, delay: Duration, make: impl FnOnce() -> UiEvent + Send + 'static) {
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let _ = tx.send(make()).await;
        });
    }

    pub fn new(backend: Backend) -> Self {
        let prefs = backend.prefs.clone();
        let auth = prefs.resolved_auth().cloned();
        let me_id = auth.as_ref().map(|a| a.user_id.clone()).unwrap_or_default();
        let (store, quarantined, unavailable) = match auth.as_ref() {
            Some(auth) => {
                let mut report = Store::open_recovering(&user_db_path(&auth.user_id));
                let store = report.store.take();
                let unavailable = store.is_none();
                (store, report.quarantined, unavailable)
            }
            None => (None, false, false),
        };
        let screen = if auth.is_some() {
            Screen::Main
        } else {
            Screen::Login
        };
        let mut root = Self::with_backend(backend, store, me_id, screen);
        if quarantined {
            let text = root.l10n.text("notice-store-quarantined");
            root.notify_error(text);
        } else if unavailable {
            let text = root.l10n.text("notice-store-unavailable");
            root.notify_error(text);
        }
        if let Some(auth) = auth {
            root.conn = ConnState::Connecting;
            root.net.send(Command::Resume { auth });
        }
        root
    }

    fn with_backend(backend: Backend, store: Option<Store>, me_id: String, screen: Screen) -> Self {
        let debug = std::env::var("RESONITEX_DEBUG").is_ok();
        let prefs = backend.prefs.clone();
        theme::set_theme(prefs.theme_id());
        if let Some(accent) = prefs.accent.as_deref() {
            theme::set_accent(theme::Accent::from_code(accent));
        }
        let theme_choices = theme::available_theme_choices();
        let theme_options = theme_choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.name.clone()))
            .collect();
        let language = prefs
            .language
            .as_deref()
            .and_then(Language::from_code)
            .unwrap_or_else(Language::detect);
        let l10n = Localizer::new(language);
        let game = crate::game::GameInfo::detect();
        let game_launch = prefs.game_launch.clone();
        let manifest_value = prefs.mods_manifest_url.clone().unwrap_or_default();
        let extra_value = game_launch.extra.clone();
        let initial_login_focus = Some(if prefs.last_username.trim().is_empty() {
            LoginField::Username
        } else {
            LoginField::Password
        });
        let mut root = Self {
            screen,
            window_active: false,
            window_hidden: false,
            started: false,
            pending_clipboard: None,
            focus_window_requested: false,
            tray: None,
            tray_tried: false,
            waker_set: backend.wake.clone(),
            page: prefs
                .last_page
                .as_deref()
                .and_then(|p| match p {
                    "worlds" => Some(Page::Worlds),
                    "discover" => Some(Page::Discover),
                    "mods" => Some(Page::Mods),
                    "status" => Some(Page::Status),
                    "inventory" => Some(Page::Inventory),
                    "contacts" => Some(Page::Contacts),
                    "activity" => Some(Page::Activity),
                    "settings" => Some(Page::Settings),
                    _ => Some(Page::Chats),
                })
                .unwrap_or(Page::Chats),
            conn: ConnState::Offline,
            demo: backend.demo,
            prefs: backend.prefs.clone(),
            l10n,
            notifier: crate::notify::Notifier::new(backend.tx.clone()),
            sidebar_expanded: prefs.sidebar_expanded.unwrap_or(true),
            online_status: prefs
                .online_status
                .as_deref()
                .map(OnlineStatus::from_code)
                .unwrap_or(OnlineStatus::Online),
            settings_tab: prefs
                .settings_tab
                .as_deref()
                .map(SettingsTab::from_code)
                .unwrap_or(SettingsTab::Account),
            game,
            game_launch: game_launch.clone(),
            game_save: PendingGameSave::default(),
            rml_installed_cache: None,
            game_command_cache: None,
            game_data_path: game_launch.data_path.clone(),
            game_cache_path: game_launch.cache_path.clone(),
            game_logs_path: game_launch.logs_path.clone(),
            game_device: game_launch.device.clone(),
            game_join: game_launch.join.clone(),
            game_open: game_launch.open.clone(),
            game_cloud_profile: game_launch.cloud_profile.clone(),
            game_migration: GameMigration::default(),
            game_migration_confirm: false,
            store,
            message_count: None,
            session_cache: backend.session_cache.clone(),
            net: backend.net.clone(),
            runtime: backend.runtime.clone(),
            ui_tx: backend.tx.clone(),
            ui_rx: backend.rx.clone(),
            me: None,
            me_id: me_id.clone(),
            telemetry: None,
            banner: None,
            banner_deadline: None,
            banner_seq: 0,
            contacts: Vec::new(),
            people: HashMap::new(),
            statuses: HashMap::new(),
            sessions: HashMap::new(),
            live_statuses: HashSet::new(),
            threads: Vec::new(),
            contact_state: HashMap::new(),
            loaded_once: false,
            selected_peer: None,
            composer_drafts: HashMap::new(),
            page_contact: None,
            thread_messages: Arc::new(ThreadMessages::default()),
            thread_loading: false,
            fetched_threads: HashSet::new(),
            detail_open: true,
            inventory_owner: me_id.clone(),
            inventory_owner_name: None,
            inventory_root_path: "Inventory".into(),
            inventory_root_label: "Inventory".into(),
            inventory_read_only: false,
            inventory_trail: vec![InventoryLocation {
                label: "Inventory".into(),
                owner: me_id.clone(),
                owner_name: None,
                root_path: "Inventory".into(),
                root_label: "Inventory".into(),
                read_only: false,
                path: "Inventory".into(),
            }],
            inventory_path: "Inventory".into(),
            inventory_records: Vec::new(),
            inventory_loading: false,
            inventory_error: None,
            inventory_selected: None,
            inventory_view: prefs
                .inventory_view
                .as_deref()
                .map(InventoryView::from_code)
                .unwrap_or(InventoryView::Icons),
            inventory_detail_open: true,
            inventory_storage: None,
            inventory_upload: None,
            inventory_search: String::new(),
            single_instance: None,
            applied_theme_key: None,
            theme_choices,
            theme_options,
            window_opacity_dirty: false,
            panel_opacity_dirty: false,
            file_dialog_request: None,
            file_dialog_active: None,
            inventory_revision: 0,
            inventory_view_key: None,
            inventory_view_records: Arc::new(Vec::new()),
            inventory_layout_cache: None,
            threads_revision: 0,
            thread_view_key: None,
            thread_view_rows: Arc::new(Vec::new()),
            page_labels: None,
            badge_cache: crate::views::BadgeCache::default(),
            people_revision: 0,
            contact_view_key: None,
            contact_view_rows: Arc::new(Vec::new()),
            contact_view_unread: Arc::new(HashMap::new()),
            mods_revision: 0,
            mods_view_cache: None,
            mods_detail_cache: None,
            activity_revision: 0,
            activity_view_cache: None,
            community_events_cache: None,
            sessions_revision: 0,
            visible_sessions_cache: None,
            world_session_counts: None,
            world_sessions_cache: None,
            world_search: String::new(),
            folder_input: String::new(),
            delete_confirm: String::new(),
            asset_images: HashMap::new(),
            asset_covers: HashMap::new(),
            asset_contains: HashMap::new(),
            asset_image_dims: HashMap::new(),
            asset_image_pending: HashSet::new(),
            asset_image_failed: HashSet::new(),
            asset_image_retries: HashMap::new(),
            asset_image_retry_at: HashMap::new(),
            audio: AudioState::default(),
            media_progress: None,
            media_pending_id: None,
            media_deadline: None,
            voice_recorder: None,
            update: crate::update::UpdateState::default(),
            status_data: None,
            status_loading: false,
            status_incidents_seen: None,
            status_error: None,
            status_seq: 0,
            world_category: prefs
                .world_category
                .as_deref()
                .map(WorldCategory::from_code)
                .unwrap_or(WorldCategory::All),
            worlds: Arc::new(Vec::new()),
            worlds_loading: false,
            worlds_error: None,
            worlds_offset: 0,
            worlds_has_more: false,
            worlds_seq: 0,
            selected_world: None,
            world_preview_open: false,
            world_detail_loading: false,
            world_detail_seq: 0,
            sessions_list: Vec::new(),
            sessions_loading: false,
            sessions_error: None,
            sessions_seq: 0,
            session_filters: SessionFilters::default(),
            selected_session: None,
            session_detail_loading: false,
            session_detail_seq: 0,
            panorama_yaw: 0.0,
            panorama_pitch: 0.0,
            panorama_fov: 82.0,
            panorama_drag: None,
            panorama_velocity: (0.0, 0.0),
            panorama_last_move: None,
            panorama_inertia: false,
            panorama_last_tick: None,
            panorama_url: None,
            panorama_source: None,
            panorama_frame: None,
            panorama_generation: 0,
            panorama_source_pending: false,
            panorama_source_loading: false,
            panorama_render_seq: 0,
            panorama_frame_seq: 0,
            panorama_render_inflight: false,
            panorama_render_dirty: false,
            panorama_render_dragging: false,
            panorama_last_render_at: None,
            discover_search: String::new(),
            discover_source: DiscoverSource::All,
            discover_category: DiscoverCategory::All,
            discover_items: Arc::new(Vec::new()),
            discover_loading: false,
            discover_error: None,
            discover_query: String::new(),
            discover_selected: None,
            discover_seq: 0,
            mods: backend.mods.clone(),
            mods_map: resonite_mod::ModIndex::new(),
            mods_loaded: false,
            mods_loading: false,
            mods_error: None,
            mods_seq: 0,
            mods_filter: ModsFilter::All,
            mods_category: None,
            mods_query: String::new(),
            mods_selected: None,
            mods_selected_version: None,
            mods_operations: HashMap::new(),
            mods_progress: None,
            mods_discovering: false,
            mods_discover_seq: 0,
            mods_syncing: false,
            mods_folder_dirty: false,
            mods_sync_seq: 0,
            mods_batch_updating: false,
            mods_batch_ids: HashSet::new(),
            mods_path_cache: None,
            mods_cancelling: false,
            mods_manifest_input: manifest_value,
            profile_worlds: Vec::new(),
            profile_worlds_for: None,
            profile_worlds_loading: false,
            profile_worlds_error: None,
            profile_worlds_seq: 0,
            events: Vec::new(),
            activity_tab: prefs
                .activity_tab
                .as_deref()
                .map(ActivityTab::from_code)
                .unwrap_or(ActivityTab::Feed),
            community_events: Arc::new(Vec::new()),
            community_events_loading: false,
            community_events_error: None,
            activity_filter: ActivityFilter::All,
            user_menu_open: false,
            note_editing: false,
            note_edit_peer: None,
            chat_search: String::new(),
            contact_search: String::new(),
            composer: String::new(),
            username_input: prefs.last_username.clone(),
            password_input: String::new(),
            totp_input: String::new(),
            add_search: String::new(),
            note_input: String::new(),
            tag_input: String::new(),
            profile_tagline: String::new(),
            profile_bio: String::new(),
            profile_saving: false,
            game_extra_args: extra_value,
            game_migration_phrase: String::new(),
            login_busy: false,
            login_error: None,
            login_error_field: None,
            login_focus: initial_login_focus,
            show_totp: false,
            show_password: false,
            dialog: Dialog::None,
            dialog_shown: None,
            update_calls: 0,
            toast_seq: 0,
            add_results: Vec::new(),
            add_busy: false,
            add_seq: 0,
            profile_requested: HashSet::new(),
            avatars: HashMap::new(),
            avatar_pending: HashSet::new(),
            avatar_failed: HashSet::new(),
        };
        if debug {
            root.banner = Some(Banner {
                text: root.l10n.text("notice-debug-build"),
                tone: BannerTone::Info,
            });
        }
        root.net.send(Command::SetOnlineStatus(root.online_status));

        root
    }

    pub fn demo(backend: Backend) -> Self {
        let store = Store::in_memory().ok();
        let me_id = "U-Demo".to_string();
        let mut root = Self::with_backend(backend, store, me_id, Screen::Main);
        root.conn = ConnState::Demo;
        root.demo = true;
        root
    }

    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;

        if self.demo {
            crate::demo::seed(self);
            self.rebuild_people();
            self.refresh_threads();
            if let Some(first) = self.threads.first() {
                let peer = first.peer_id.clone();
                self.selected_peer = Some(peer);
                self.reload_thread();
                if self.mark_selected_read() {
                    self.refresh_threads();
                }
            }
            self.events = self
                .store
                .as_ref()
                .map(|s| s.events(200))
                .unwrap_or_default();
            self.activity_revision = self.activity_revision.wrapping_add(1);
            self.ensure_contact_selection();
            if self.page == Page::Worlds {
                self.reload_worlds();
            }
            if self.page == Page::Discover {
                self.reload_discover();
            }
            if self.page == Page::Status {
                self.load_server_status();
            }
            if self.page == Page::Mods {
                self.load_demo_mods();
            }
            if self.page == Page::Activity && self.activity_tab == ActivityTab::Events {
                self.load_community_events();
            }
        }

        if !self.demo && self.prefs.auto_check_updates() {
            self.check_updates();
        }

        if self.demo {
            self.load_cached();
        } else if self.screen == Screen::Main {
            self.load_cached();
            if self.page == Page::Inventory {
                self.load_inventory();
            } else {
                self.net.send(Command::RefreshStorage);
            }
            if self.page == Page::Worlds {
                self.reload_worlds();
            }
            if self.page == Page::Status {
                self.load_server_status();
            }
            if self.page == Page::Mods {
                self.reload_mods(false);
            }
            if self.page == Page::Activity && self.activity_tab == ActivityTab::Events {
                self.load_community_events();
            }
        }
    }

    pub(crate) fn drain_ui_events(&mut self, budget: Option<usize>) -> bool {
        let mut processed = 0usize;
        let mut more = false;
        loop {
            if budget.is_some_and(|limit| processed >= limit) {
                more = true;
                break;
            }
            let event = match self.ui_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
                Some(event) => event,
                None => break,
            };
            self.on_ui_event(event);
            processed += 1;
        }
        more
    }

    /// Runs periodic UI work (banner expiry, audio completion, recording clock)
    /// and asks CPUI to wake again when it still has something to do.
    pub(crate) fn tick(&mut self, ui: &mut Ui<'_>) {
        let now = Instant::now();
        if self.game_save.take_due(now) {
            self.flush_game_options();
        }
        let panorama_moving = self.tick_panorama_inertia(now);
        let mut active = false;
        if let Some(deadline) = self.banner_deadline {
            if std::time::Instant::now() >= deadline {
                self.banner = None;
                self.banner_deadline = None;
            } else {
                active = true;
            }
        }
        if self
            .voice_recorder
            .as_ref()
            .is_some_and(|r| r.is_finished())
        {
            if let Some(recorder) = self.voice_recorder.take() {
                let tx = self.ui_tx.clone();
                std::thread::spawn(move || {
                    let result = recorder.stop();
                    let _ = tx.send_blocking(UiEvent::VoiceClip(result));
                });
            }
        }
        if self.voice_recorder.is_some() {
            active = true;
        }
        if panorama_moving {
            ui.request_repaint_after(Duration::from_millis(16));
        } else if active {
            ui.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub(crate) fn on_ui_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Net(event) => self.on_net(event),
            UiEvent::CachedLoaded(snapshot) => self.apply_cached_snapshot(snapshot),
            UiEvent::UpdateCheck(result) => {
                self.update.checking = false;
                self.update.checked = true;
                match result {
                    Ok(available) => {
                        self.update.available = available;
                        self.update.error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "update check failed");
                        self.update.available = None;
                        self.update.error = Some(error);
                    }
                }
            }
            UiEvent::NotificationClicked { peer_id } => {
                self.clear_person_editors();
                self.selected_peer = Some(peer_id.clone());
                self.fetched_threads.remove(&peer_id);
                self.set_page(Page::Chats);
                self.reload_thread();
                self.focus_window_requested = true;
            }
            UiEvent::Events(result) => {
                self.community_events_loading = false;
                match result {
                    Ok(events) => {
                        self.community_events = Arc::new(events);
                        self.community_events_error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "community events request failed");
                        self.community_events_error = Some(error);
                    }
                }
            }
            UiEvent::Discover { seq, result } => {
                if seq != self.discover_seq {
                    return;
                }
                self.discover_loading = false;
                match result {
                    Ok(items) => {
                        self.discover_items = Arc::new(items);
                        self.discover_error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "discover request failed");
                        Arc::make_mut(&mut self.discover_items).clear();
                        self.discover_error = Some(error);
                    }
                }
                if self.discover_selected.as_ref().is_some_and(|selected| {
                    !self
                        .discover_items
                        .iter()
                        .any(|item| item.matches_key(selected))
                }) {
                    self.discover_selected = None;
                }
                if self.page == Page::Discover {
                    let items = self.discover_items.clone();
                    for item in items.iter() {
                        if let Some(url) = item.thumbnail.as_deref() {
                            self.ensure_asset_image(url);
                        }
                    }
                }
            }
            UiEvent::Mods(event) => self.on_mods_event(event),
            UiEvent::ModsPathPicked(path) => {
                self.mods_path_cache = None;
                if let Some(path) = path {
                    self.prefs.mods_path = Some(path.display().to_string());
                    self.prefs.mods_auto_discovered = false;
                    self.prefs.save();
                    self.invalidate_game_derived();
                    self.mods_loaded = false;
                    self.reload_mods(false);
                }
            }
            UiEvent::MediaPicked { peer_id, path } => {
                let tx = self.ui_tx.clone();
                std::thread::spawn(move || {
                    let filename = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("attachment")
                        .to_string();
                    let mime = crate::inventory::mime_for(&filename).to_string();
                    if let Ok(metadata) = std::fs::metadata(&path) {
                        if metadata.len() > 25 * 1024 * 1024 {
                            tracing::warn!(path = %path.display(), "attachment is too large");
                            return;
                        }
                    }
                    match std::fs::read(&path) {
                        Ok(data) => {
                            let _ = tx.send_blocking(UiEvent::MediaReady {
                                peer_id,
                                filename,
                                mime,
                                data,
                                duration_ms: None,
                            });
                        }
                        Err(error) => {
                            tracing::warn!(%error, "could not read attachment");
                        }
                    }
                });
            }
            UiEvent::MediaReady {
                peer_id,
                filename,
                mime,
                data,
                duration_ms,
            } => {
                self.prepare_media_async(peer_id, filename, mime, data, duration_ms);
            }
            UiEvent::MediaPrepared {
                peer_id,
                id,
                at,
                result,
            } => {
                self.finish_prepared_media(peer_id, id, at, result);
            }
            UiEvent::VoiceStarted(result) => match result {
                Ok(recorder) => {
                    self.voice_recorder = Some(recorder);
                    self.notify_info(self.l10n.text("media-recording"));
                }
                Err(error) => {
                    tracing::warn!(%error, "could not start the microphone");
                    self.notify_error(self.l10n.text("media-mic-unavailable"));
                }
            },
            UiEvent::VoiceClip(result) => {
                let peer = self.selected_peer.clone().unwrap_or_default();
                match result {
                    Ok((data, duration_ms)) => {
                        self.prepare_media_async(
                            peer,
                            "voice.wav".into(),
                            "audio/wav".into(),
                            data,
                            Some(duration_ms),
                        );
                    }
                    Err(crate::voice::VoiceError::TooLong) => {
                        tracing::warn!("voice recording exceeded the maximum size");
                        self.notify_error(self.l10n.text("media-too-large"));
                    }
                    Err(crate::voice::VoiceError::Mic(error)) => {
                        tracing::warn!(%error, "voice recording failed");
                        self.notify_error(self.l10n.text("media-mic-unavailable"));
                    }
                }
            }
            UiEvent::Avatar {
                user_id,
                url,
                image,
            } => {
                self.avatar_pending.remove(&user_id);
                match image {
                    Some(image) => {
                        if !self.window_hidden {
                            self.avatars.insert(user_id, image);
                        }
                    }
                    None => {
                        if !self.window_hidden {
                            self.avatar_failed.insert(format!("{user_id}\0{url}"));
                        }
                    }
                }
            }
            UiEvent::AssetImageFailed { url } => {
                self.asset_image_pending.remove(&url);
                if !self.window_hidden && self.asset_image_is_relevant(&url) {
                    self.retry_asset_image(url);
                }
            }
            UiEvent::AssetImage { url, entry } => {
                self.asset_image_pending.remove(&url);
                self.asset_image_retries.remove(&url);
                self.asset_image_retry_at.remove(&url);
                self.asset_image_failed.remove(&url);
                if !self.window_hidden && self.asset_image_is_relevant(&url) {
                    let dims = entry.dims;
                    if let Some(dims) = dims {
                        self.asset_image_dims.insert(url.clone(), dims);
                    }
                    self.asset_images.insert(url.clone(), entry.original);
                    self.asset_covers.insert(url.clone(), entry.cover);
                    self.asset_contains.insert(url.clone(), entry.contain);
                    if self.panorama_url.as_deref() == Some(url.as_str()) {
                        self.prepare_panorama();
                    }
                }
            }
            UiEvent::UploadPicked(local) => {
                let Some(local) = local else {
                    return;
                };
                if self.inventory_path.is_empty() {
                    return;
                }
                let path = self.inventory_path.clone();
                self.inventory_upload = Some(UploadView {
                    path: path.clone(),
                    stage: UploadStage::Reading,
                    done: 0,
                    total: 1,
                });
                self.net.send(Command::UploadInventory { path, local });
            }
            UiEvent::DownloadPicked { url, name, path } => {
                let runtime = self.runtime.clone();
                let tx = self.ui_tx.clone();
                runtime.spawn(async move {
                    let result = download_asset(&url, &path).await;
                    let _ = tx
                        .send(UiEvent::DownloadReady {
                            name,
                            path,
                            error: result.err(),
                        })
                        .await;
                });
            }
            UiEvent::DownloadReady { name, path, error } => {
                if let Some(error) = error {
                    self.notify_error(error.clone());
                    self.desktop_notify(
                        NotificationKind::InventoryDownload,
                        self.l10n.text("notifications-download-failed-title"),
                        notification_text(&name, 120),
                        self.window_active,
                    );
                } else {
                    self.notify_info(self.l10n.text_with(
                        "inventory-downloaded",
                        &[
                            ("name", name.as_str()),
                            ("path", path.display().to_string().as_str()),
                        ],
                    ));
                    self.desktop_notify(
                        NotificationKind::InventoryDownload,
                        self.l10n.text("notifications-download-title"),
                        notification_text(&name, 120),
                        self.window_active,
                    );
                }
            }
            UiEvent::AudioReady { id, url, bytes } => {
                if self.audio.loading.as_deref() != Some(id.as_str()) {
                    return;
                }
                self.ensure_audio_worker();
                let Some(worker) = &self.audio.worker else {
                    self.audio.loading = None;
                    self.audio.error = Some("Audio output unavailable.".into());
                    self.audio.error_id = Some(id);
                    return;
                };
                if worker
                    .send(AudioCommand::Play {
                        id: id.clone(),
                        url,
                        bytes,
                    })
                    .is_err()
                {
                    self.audio.loading = None;
                    self.audio.error = Some("Audio output unavailable.".into());
                    self.audio.error_id = Some(id);
                }
            }
            UiEvent::AudioStarted { id, duration } => {
                if self.audio.loading.as_deref() != Some(id.as_str()) {
                    return;
                }
                self.audio.loading = None;
                self.audio.playing = Some(id);
                self.audio.paused = false;
                self.audio.duration = duration;
                self.audio.error = None;
                self.audio.error_id = None;
            }
            UiEvent::AudioEnded { id } => {
                if self.audio.playing.as_deref() == Some(id.as_str()) {
                    self.audio.playing = None;
                    self.audio.paused = false;
                    self.audio.duration = None;
                }
            }
            UiEvent::AudioFailed { id, error } => {
                let loading = self.audio.loading.as_deref() == Some(id.as_str());
                let playing = self.audio.playing.as_deref() == Some(id.as_str());
                if !loading && !playing {
                    return;
                }
                if loading {
                    self.audio.loading = None;
                }
                if playing {
                    self.audio.playing = None;
                    self.audio.paused = false;
                    self.audio.duration = None;
                }
                self.audio.error = Some(error.clone());
                self.audio.error_id = Some(id);
                self.notify_error(error);
            }
            UiEvent::PanoramaSource {
                url,
                generation,
                result,
            } => {
                if generation != self.panorama_generation
                    || self.panorama_url.as_deref() != Some(url.as_str())
                    || !self.panorama_source_loading
                {
                    return;
                }
                self.panorama_source_pending = false;
                self.panorama_source_loading = false;
                if let Some(source) = result {
                    self.panorama_source = Some(source);
                    self.panorama_frame = None;
                    self.panorama_frame_seq = 0;
                    self.panorama_render_seq = 0;
                    self.panorama_render_inflight = false;
                    self.panorama_render_dirty = false;
                    self.request_panorama_frame(self.panorama_drag.is_some());
                }
            }
            UiEvent::PanoramaFrame {
                generation,
                seq,
                frame,
            } => {
                if generation != self.panorama_generation {
                    return;
                }
                self.panorama_render_inflight = false;
                if let Some(frame) = frame
                    && seq >= self.panorama_frame_seq
                {
                    self.panorama_frame = Some(frame);
                    self.panorama_frame_seq = seq;
                }
                if self.panorama_source.is_some() {
                    self.start_panorama_render_if_idle();
                } else {
                    self.panorama_render_dirty = false;
                }
            }
            UiEvent::GamePathPicked { field, path } => {
                let text = path.display().to_string();
                match field {
                    crate::game::GamePathField::Data => self.game_data_path = text,
                    crate::game::GamePathField::Cache => self.game_cache_path = text,
                    crate::game::GamePathField::Logs => self.game_logs_path = text,
                }
                self.mark_game_options_changed();
                self.flush_game_options();
            }
            UiEvent::GameMigrationProgress {
                label,
                copied,
                total,
            } => {
                self.game_migration.running = true;
                self.game_migration.label = label;
                self.game_migration.copied = copied;
                self.game_migration.total = total;
            }
            UiEvent::GameMigrationDone {
                result,
                data_to,
                cache_to,
            } => {
                self.invalidate_game_derived();
                self.game_migration.running = false;
                match result {
                    Ok(report) => {
                        self.game_migration.copied = report.bytes;
                        self.game_migration.total = report.bytes;
                        self.game_migration.error = None;
                        let data_text = data_to.display().to_string();
                        let cache_text = cache_to.display().to_string();
                        self.game_data_path = data_text;
                        self.game_cache_path = cache_text;
                        self.game.data_dir = Some(data_to);
                        self.game.cache_dir = Some(cache_to);
                        self.game_migration_confirm = false;
                        let files = report.files.to_string();
                        let bytes = format::bytes(report.bytes);
                        self.notify_info(self.l10n.text_with(
                            "game-migration-done",
                            &[("files", files.as_str()), ("bytes", bytes.as_str())],
                        ));
                        self.mark_game_options_changed();
                        self.flush_game_options();
                    }
                    Err(error) => {
                        self.game_migration.error = Some(error.clone());
                        self.notify_error(
                            self.l10n
                                .text_with("game-migration-failed", &[("error", error.as_str())]),
                        );
                    }
                }
            }
            UiEvent::RetryAsset(url) => {
                self.asset_image_retry_at.remove(&url);
            }
            UiEvent::MediaTimeout(id) => {
                let active = self.media_pending_id.as_deref() == Some(id.as_str());
                if active
                    && self
                        .media_deadline
                        .is_some_and(|deadline| std::time::Instant::now() < deadline)
                {
                    return;
                }
                let failed = self
                    .store
                    .as_ref()
                    .map(|store| store.mark_failed_if_pending(&id))
                    .unwrap_or(false);
                if active {
                    self.media_pending_id = None;
                    self.media_deadline = None;
                    self.media_progress = None;
                    self.reload_thread();
                    self.refresh_threads();
                } else if failed && self.media_pending_id.is_none() {
                    self.media_deadline = None;
                    self.media_progress = None;
                    self.reload_thread();
                    self.refresh_threads();
                }
            }
            UiEvent::SendTimeout(id) => {
                let failed = self
                    .store
                    .as_ref()
                    .map(|store| store.mark_failed_if_pending(&id))
                    .unwrap_or(false);
                if failed {
                    self.reload_thread();
                    self.refresh_threads();
                }
            }
            UiEvent::AddSearch { seq, query } => {
                if self.add_seq == seq {
                    self.net.send(Command::SearchUsers { query });
                }
            }
        }
    }

    fn on_net(&mut self, event: net::Event) {
        match event {
            net::Event::LoginOk {
                user_id,
                token,
                username,
            } => {
                self.login_busy = false;
                self.login_error = None;
                self.reset_login_form();
                self.prefs.set_auth(&user_id, &token, &username);
                let mut report = Store::open_recovering(&user_db_path(&user_id));
                self.store = report.store.take();
                let store_problem = if report.quarantined {
                    let text = self.l10n.text("notice-store-quarantined");
                    self.notify_error(text);
                    true
                } else if self.store.is_none() {
                    let text = self.l10n.text("notice-store-unavailable");
                    self.notify_error(text);
                    true
                } else {
                    false
                };
                self.me_id = user_id;
                self.reset_data();
                self.screen = Screen::Main;
                self.conn = ConnState::Connecting;
                self.load_cached();
                if self.page == Page::Inventory {
                    self.load_inventory();
                } else {
                    self.net.send(Command::RefreshStorage);
                }
                if self.page == Page::Worlds {
                    self.reload_worlds();
                }
                if self.page == Page::Discover {
                    self.reload_discover();
                }
                if self.page == Page::Status {
                    self.load_server_status();
                }
                if self.page == Page::Mods && !self.mods_loaded {
                    self.reload_mods(false);
                }
                if !store_problem {
                    self.notify_info(self.l10n.text("notice-signed-in"));
                }
            }
            net::Event::LoginFailed(error) => {
                self.login_busy = false;
                let raw = error.to_string().to_ascii_lowercase();
                let totp_related =
                    raw.contains("totp") || raw.contains("2fa") || raw.contains("two-factor");
                if totp_related {
                    self.show_totp = true;
                    self.totp_input.clear();
                    self.login_focus = Some(LoginField::Totp);
                }
                self.login_error = Some(self.login_error_text(&error));
                self.login_error_field = totp_related.then_some(LoginField::Totp);
            }
            net::Event::LoggedOut => {
                let was_signed_in = self.screen != Screen::Login;
                self.prefs.clear_auth();
                self.reset_data();
                self.store = None;
                self.screen = Screen::Login;
                self.conn = ConnState::Offline;
                self.login_busy = false;
                self.reset_login_form();
                if was_signed_in {
                    self.login_error = Some(self.l10n.text("login-error-session-expired"));
                }
                self.banner = None;
            }
            net::Event::Me(user) => {
                if self.me_id.is_empty() {
                    self.me_id = user.id.clone();
                }
                if let Some(icon) = user.profile.as_ref().and_then(|p| p.icon_asset_url()) {
                    self.ensure_avatar(&user.id, &icon);
                }
                self.people_revision = self.people_revision.wrapping_add(1);
                self.people.insert(
                    user.id.clone(),
                    Person {
                        id: user.id.clone(),
                        username: user.username.clone(),
                        display_name: user.display_name().to_string(),
                        icon_url: user.profile.as_ref().and_then(|p| p.icon_asset_url()),
                        registered_at: user.registration_date,
                        contact: None,
                        meta: ContactMeta::default(),
                        presence: None,
                    },
                );
                if let Some(profile) = user.profile.as_ref() {
                    self.profile_tagline = profile.tagline.clone().unwrap_or_default();
                    self.profile_bio = profile.description.clone().unwrap_or_default();
                }
                self.me = Some(user);
                self.screen = Screen::Main;
            }
            net::Event::Contacts(contacts) => {
                let first_load = !self.loaded_once;
                if let Some(store) = &self.store {
                    store.upsert_contacts(&contacts);
                }
                self.apply_contacts(contacts, first_load, self.window_active);
            }
            net::Event::ContactUpdated(contact) => {
                if let Some(store) = &self.store {
                    store.upsert_contacts(std::slice::from_ref(&contact));
                }
                let mut contacts = self.contacts.clone();
                if let Some(existing) = contacts.iter_mut().find(|c| c.id == contact.id) {
                    *existing = contact;
                } else {
                    contacts.push(contact);
                }
                self.apply_contacts(contacts, false, self.window_active);
            }
            net::Event::ContactsDone => {
                self.loaded_once = true;
                if matches!(self.conn, ConnState::Connecting) {
                    self.conn = ConnState::Connected;
                }
            }
            net::Event::Telemetry { users, sessions } => {
                self.telemetry = Some((users, sessions));
            }
            net::Event::Incoming(message) => {
                let peer = message.counter_party(&self.me_id).to_string();
                let unknown = !self.people.contains_key(&peer);
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, std::slice::from_ref(&message));
                }
                self.ensure_person(&peer);
                if unknown {
                    self.request_profile(&peer);
                }
                let active_thread =
                    self.window_active && self.selected_peer.as_deref() == Some(peer.as_str());
                if self.selected_peer.as_deref() == Some(peer.as_str()) {
                    self.reload_thread();
                    if self.window_active {
                        self.mark_selected_read();
                    }
                }
                if !active_thread {
                    let kind = match message.message_type {
                        MessageType::SessionInvite => NotificationKind::SessionInvite,
                        MessageType::InviteRequest => NotificationKind::JoinRequest,
                        _ => NotificationKind::DirectMessage,
                    };
                    let summary = self.person_for_notification(&peer);
                    let body = self.message_notification_preview(&message);
                    let body = if body.trim().is_empty() {
                        self.l10n.text("notifications-empty-message")
                    } else {
                        body
                    };
                    self.desktop_notify_message(kind, summary, body, &peer, self.window_active);
                }
                self.refresh_threads();
            }
            net::Event::Sent(message) => {
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, std::slice::from_ref(&message));
                }
                if self.selected_peer.as_deref() == Some(message.counter_party(&self.me_id)) {
                    self.reload_thread();
                }
                self.refresh_threads();
            }
            net::Event::Read { ids, recipient } => {
                if let Some(store) = &self.store {
                    store.mark_read(&ids);
                }
                if self.selected_peer.as_deref() == Some(recipient.as_str()) {
                    self.reload_thread();
                }
            }
            net::Event::Status(status) => {
                self.apply_status(status, self.window_active);
            }
            net::Event::Session(session) => {
                if let Some(id) = session.session_id.clone() {
                    let position = self
                        .sessions_list
                        .iter()
                        .position(|known| known.session_id.as_deref() == Some(id.as_str()));
                    let known = position.is_some();
                    if let Some(index) = position {
                        self.sessions_list[index] = session.clone();
                        self.sessions_revision = self.sessions_revision.wrapping_add(1);
                    } else if session.is_live() {
                        self.sessions_list.push(session.clone());
                        self.sessions_revision = self.sessions_revision.wrapping_add(1);
                    }
                    if !known && session.is_live() {
                        self.log_session_event("event-session-opened", &session);
                    }
                    self.sessions.insert(id, session);
                    self.recompute_presence();
                }
            }
            net::Event::SessionRemoved(id) => {
                if let Some(index) = self
                    .sessions_list
                    .iter()
                    .position(|session| session.session_id.as_deref() == Some(id.as_str()))
                {
                    let session = self.sessions_list.remove(index);
                    self.sessions_revision = self.sessions_revision.wrapping_add(1);
                    self.log_session_event("event-session-ended", &session);
                }
                if self
                    .selected_session
                    .as_ref()
                    .is_some_and(|session| session.session_id.as_deref() == Some(id.as_str()))
                {
                    self.selected_session = None;
                }
                self.sessions.remove(&id);
                self.recompute_presence();
            }
            net::Event::Thread { peer_id, messages } => {
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, &messages);
                    if peer_id.is_empty() {
                        store.fail_stale_pending(Utc::now().timestamp_millis() - 30_000);
                        let confirmed: HashSet<String> =
                            messages.iter().map(|m| m.id.clone()).collect();
                        store.fail_unconfirmed_outgoing(
                            &self.me_id,
                            Utc::now().timestamp_millis() - 86_400_000,
                            &confirmed,
                        );
                    }
                }
                if peer_id.is_empty() {
                    self.refresh_threads();
                    if self.selected_peer.is_some() {
                        self.reload_thread();
                    }
                    for message in &messages {
                        let peer = message.counter_party(&self.me_id).to_string();
                        if !self.people.contains_key(&peer) {
                            self.ensure_person(&peer);
                        }
                    }
                } else {
                    self.thread_loading = false;
                    if self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                        self.reload_thread();
                        self.mark_selected_read();
                    }
                    self.refresh_threads();
                }
            }
            net::Event::ThreadFailed { peer_id, error } => {
                self.fetched_threads.remove(&peer_id);
                self.thread_loading = false;
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                if self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                    self.reload_thread();
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::SearchResults { query, users } => {
                if query == self.add_search.trim() {
                    self.add_busy = false;
                    self.add_results = users;
                } else if query.starts_with("U-") {
                    if let Some(user) = users.first() {
                        self.apply_user_profile(user);
                    }
                }
            }
            net::Event::HubConnected => {
                let recovered =
                    matches!(self.conn, ConnState::Offline | ConnState::Reconnecting(_));
                self.conn = ConnState::Connected;
                self.notify_info(self.l10n.text("notice-connected"));
                if recovered {
                    self.desktop_notify(
                        NotificationKind::Connection,
                        self.l10n.text("notifications-reconnected-title"),
                        self.l10n.text("notifications-reconnected-body"),
                        self.window_active,
                    );
                }
            }
            net::Event::HubDisconnected(reason) => {
                if net::is_auth_reason(&reason) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.conn = ConnState::Offline;
                tracing::warn!(%reason, "hub disconnected");
                self.notify_error(self.l10n.text("notice-connection-lost"));
                self.desktop_notify(
                    NotificationKind::Connection,
                    self.l10n.text("notifications-disconnected-title"),
                    self.l10n.text("notifications-disconnected-body"),
                    self.window_active,
                );
            }
            net::Event::Reconnecting(secs) => {
                self.conn = ConnState::Reconnecting(secs);
            }
            net::Event::SendFailed { id } => {
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Failed);
                }
                self.reload_thread();
                self.refresh_threads();
                self.notify_error(self.l10n.text("notice-message-failed"));
                self.desktop_notify(
                    NotificationKind::MessageFailed,
                    self.l10n.text("notifications-message-failed-title"),
                    self.l10n.text("notifications-message-failed-body"),
                    self.window_active,
                );
            }
            net::Event::MediaProgress { stage, done, total } => {
                self.media_progress = Some(MediaProgressView { stage, done, total });
                if let Some(id) = self.media_pending_id.clone() {
                    self.media_deadline =
                        Some(std::time::Instant::now() + Duration::from_secs(120));
                    self.spawn_media_timeout(id);
                }
            }
            net::Event::MediaFailed { id, error } => {
                tracing::warn!(%error, %id, "media message failed");
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Failed);
                }
                self.media_pending_id = None;
                self.media_deadline = None;
                self.media_progress = None;
                self.reload_thread();
                self.notify_error(self.l10n.text("media-failed"));
            }
            net::Event::MediaSent { id, thumbnail } => {
                self.media_pending_id = None;
                self.media_deadline = None;
                self.media_progress = None;
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Sent);
                }
                if let Some(url) = thumbnail {
                    self.asset_image_failed.remove(&url);
                    self.asset_image_retries.remove(&url);
                    self.asset_image_retry_at.remove(&url);
                    self.ensure_asset_image(&url);
                }
                if self.selected_peer.is_some() {
                    self.reload_thread();
                }
            }
            net::Event::ProfileUpdated {
                tagline,
                description,
            } => {
                self.profile_saving = false;
                if let Some(me) = self.me.as_mut() {
                    let profile = me.profile.get_or_insert_with(Default::default);
                    profile.tagline = tagline;
                    profile.description = description;
                }
                self.notify_info(self.l10n.text("profile-saved"));
            }
            net::Event::ProfileFailed(error) => {
                self.profile_saving = false;
                tracing::warn!(%error, "profile update failed");
                self.notify_error(self.l10n.text("profile-save-failed"));
            }
            net::Event::UserWorlds {
                seq,
                user_id,
                records,
            } => {
                if seq == self.profile_worlds_seq
                    && self.profile_worlds_for.as_deref() == Some(user_id.as_str())
                {
                    self.profile_worlds_loading = false;
                    self.profile_worlds_error = None;
                    self.profile_worlds = records;
                    let thumbnails: Vec<String> = self
                        .profile_worlds
                        .iter()
                        .filter_map(|record| record.thumbnail_url())
                        .collect();
                    for url in thumbnails {
                        self.ensure_asset_image(&url);
                    }
                }
            }
            net::Event::UserWorldsFailed {
                seq,
                user_id,
                error,
            } => {
                if seq == self.profile_worlds_seq
                    && self.profile_worlds_for.as_deref() == Some(user_id.as_str())
                {
                    self.profile_worlds_loading = false;
                    self.profile_worlds_error = Some(error.to_string());
                }
            }
            net::Event::Inventory {
                owner,
                path,
                records,
            } => {
                if owner == self.inventory_owner && path == self.inventory_path {
                    self.inventory_loading = false;
                    self.inventory_error = None;
                    self.inventory_records = records;
                    self.inventory_revision = self.inventory_revision.wrapping_add(1);
                    if self.inventory_owner_name.is_none() {
                        self.inventory_owner_name = self
                            .inventory_records
                            .iter()
                            .find_map(|record| record.owner_name.clone());
                    }
                    for record in self.inventory_records.clone() {
                        if let Some(url) = record.thumbnail_url() {
                            self.ensure_asset_image(&url);
                        }
                    }
                    if let Some(id) = self.inventory_selected.clone() {
                        if !self.inventory_records.iter().any(|record| record.id == id) {
                            self.inventory_selected = None;
                        }
                    }
                }
            }
            net::Event::InventoryLink {
                owner,
                owner_name,
                path,
                label,
            } => {
                self.sync_inventory_trail();
                self.inventory_owner = owner.clone();
                self.inventory_owner_name = (!owner_name.is_empty()).then_some(owner_name);
                self.inventory_read_only = owner != self.me_id;
                self.inventory_root_path = path.clone();
                self.inventory_path = path;
                self.inventory_root_label = label;
                let target = self.inventory_root_location();
                if self.inventory_trail.last() != Some(&target) {
                    self.inventory_trail.push(target);
                }
                self.inventory_records.clear();
                self.inventory_revision = self.inventory_revision.wrapping_add(1);
                self.inventory_selected = None;
                self.inventory_storage = None;
                self.inventory_upload = None;
                self.load_inventory();
            }
            net::Event::InventoryFailed { path, error } => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                let upload_failed = self
                    .inventory_upload
                    .as_ref()
                    .is_some_and(|upload| upload.path == path);
                if upload_failed {
                    self.inventory_upload = None;
                }
                let text = self.error_text(&error);
                if upload_failed {
                    self.desktop_notify(
                        NotificationKind::InventoryUpload,
                        self.l10n.text("notifications-upload-failed-title"),
                        notification_text(&text, 180),
                        self.window_active,
                    );
                }
                if path == self.inventory_path || path.starts_with("R-") {
                    self.inventory_loading = false;
                    self.inventory_error = Some(text.clone());
                    self.notify_error(text);
                }
            }
            net::Event::InventoryStorage(storage) => {
                self.inventory_storage = Some(storage);
            }
            net::Event::InventoryProgress {
                path,
                stage,
                done,
                total,
            } => {
                if path == self.inventory_path {
                    self.inventory_upload = Some(UploadView {
                        path: path.clone(),
                        stage,
                        done,
                        total,
                    });
                }
            }
            net::Event::InventoryUploaded { path, record } => {
                if self
                    .inventory_upload
                    .as_ref()
                    .is_some_and(|upload| upload.path == path)
                {
                    self.inventory_upload = None;
                }
                if path == self.inventory_path {
                    let kind = record.kind();
                    self.inventory_selected = Some(record.id.clone());
                    self.load_inventory();
                    let text = if kind == RecordKind::Directory {
                        self.l10n.text("inventory-folder-created")
                    } else if kind == RecordKind::Link {
                        self.l10n.text("inventory-link-saved")
                    } else {
                        self.l10n.text("inventory-uploaded")
                    };
                    self.notify_info(text);
                }
                if record.kind() != RecordKind::Directory {
                    self.desktop_notify(
                        NotificationKind::InventoryUpload,
                        self.l10n.text("notifications-upload-title"),
                        notification_text(&record.name, 120),
                        self.window_active,
                    );
                }
            }
            net::Event::InventoryDeleted { path } => {
                if self
                    .inventory_upload
                    .as_ref()
                    .is_some_and(|upload| upload.path == path)
                {
                    self.inventory_upload = None;
                }
                if path == self.inventory_path {
                    self.inventory_selected = None;
                    self.load_inventory();
                    self.notify_info(self.l10n.text("inventory-deleted"));
                }
            }
            net::Event::Worlds {
                seq,
                mut records,
                has_more_results,
                append,
            } => {
                if seq != self.worlds_seq {
                    return;
                }
                self.worlds_loading = false;
                self.worlds_error = None;
                self.worlds_has_more = has_more_results;
                if self.world_category == WorldCategory::Published {
                    records.retain(|record| record.is_public);
                }
                if append {
                    for record in records {
                        if !self.worlds.iter().any(|seen| seen.id == record.id) {
                            Arc::make_mut(&mut self.worlds).push(record);
                        }
                    }
                } else {
                    self.worlds = Arc::new(records);
                }
                self.finish_worlds_loaded();
            }
            net::Event::MyWorlds { seq, records } => {
                if seq != self.worlds_seq {
                    return;
                }
                self.worlds_loading = false;
                self.worlds_error = None;
                self.worlds_offset = 0;
                self.worlds_has_more = false;
                let query = self.world_search.trim().to_string();
                self.worlds = Arc::new(filter_and_sort_my_worlds(records, &query));
                self.finish_worlds_loaded();
            }
            net::Event::WorldsFailed { seq, error } => {
                if seq != self.worlds_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.worlds_loading = false;
                self.sessions_loading = false;
                let text = self.error_text(&error);
                self.worlds_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::WorldDetail { seq, record } => {
                if seq != self.world_detail_seq {
                    return;
                }
                if let Some(url) = record.thumbnail_url() {
                    self.ensure_asset_image(&url);
                }
                self.world_detail_loading = false;
                self.selected_world = Some(record);
            }
            net::Event::WorldDetailFailed { seq, error } => {
                if seq != self.world_detail_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.world_detail_loading = false;
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::Sessions { seq, sessions } => {
                if seq != self.sessions_seq {
                    return;
                }
                self.sessions_loading = false;
                self.sessions_error = None;
                self.sessions_list = sessions;
                self.sessions_revision = self.sessions_revision.wrapping_add(1);
                let thumbnails: Vec<String> = self
                    .sessions_list
                    .iter()
                    .filter_map(|session| session.thumbnail())
                    .collect();
                for url in thumbnails {
                    self.ensure_asset_image(&url);
                }
                if self.world_category.is_sessions()
                    && self.selected_world.is_none()
                    && self.selected_session.is_none()
                {
                    if let Some(session) = self.visible_sessions().first().cloned() {
                        self.open_session(session);
                        self.world_preview_open = false;
                    }
                }
            }
            net::Event::SessionsFailed { seq, error } => {
                if seq != self.sessions_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.sessions_loading = false;
                let text = self.error_text(&error);
                self.sessions_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::SessionDetail { seq, session } => {
                if seq != self.session_detail_seq {
                    return;
                }
                if let Some(url) = session.thumbnail() {
                    self.ensure_asset_image(&url);
                }
                self.session_detail_loading = false;
                self.selected_session = Some(session);
            }
            net::Event::SessionDetailFailed { seq, error } => {
                if seq != self.session_detail_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.session_detail_loading = false;
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::ServerStatus { seq, status } => {
                if seq != self.status_seq {
                    return;
                }
                self.status_loading = false;
                self.status_error = None;
                let incidents: Vec<(u64, String, String)> = status
                    .feed
                    .as_ref()
                    .map(|feed| {
                        feed.incident_history
                            .iter()
                            .chain(feed.page.incidents.iter())
                            .filter(|incident| incident.active)
                            .filter_map(|incident| {
                                let id = incident.id?;
                                let body = incident
                                    .content
                                    .as_deref()
                                    .map(|content| notification_text(content, 180))
                                    .unwrap_or_default();
                                Some((id, crate::ui::rtf::plain_text(&incident.title), body))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let first_snapshot = self.status_incidents_seen.is_none();
                let seen = self.status_incidents_seen.get_or_insert_with(HashSet::new);
                let fresh: Vec<(u64, String, String)> = incidents
                    .into_iter()
                    .filter(|(id, _, _)| seen.insert(*id))
                    .collect();
                if !first_snapshot {
                    for (_, title, body) in fresh {
                        self.desktop_notify(
                            NotificationKind::StatusIncident,
                            self.l10n.text("notifications-incident-title"),
                            format!("{title}{}{body}", if body.is_empty() { "" } else { " — " }),
                            self.window_active,
                        );
                    }
                }
                self.status_data = Some(Arc::new(status));
            }
            net::Event::ServerStatusFailed { seq, error } => {
                if seq != self.status_seq {
                    return;
                }
                self.status_loading = false;
                let text = self.error_text(&error);
                self.status_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::Error(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
        }
    }

    fn reset_data(&mut self) {
        self.contacts.clear();
        self.people.clear();
        self.people_revision = self.people_revision.wrapping_add(1);
        self.statuses.clear();
        self.sessions.clear();
        self.live_statuses.clear();
        self.threads.clear();
        self.threads_revision = self.threads_revision.wrapping_add(1);
        self.thread_messages = Arc::new(ThreadMessages::default());
        self.selected_peer = None;
        self.page_contact = None;
        self.clear_person_editors();
        self.fetched_threads.clear();
        self.loaded_once = false;
        self.contact_state.clear();
        self.events.clear();
        self.avatars.clear();
        self.avatar_pending.clear();
        self.avatar_failed.clear();
        self.asset_images.clear();
        self.asset_covers.clear();
        self.asset_contains.clear();
        self.asset_image_dims.clear();
        self.asset_image_pending.clear();
        self.asset_image_failed.clear();
        self.asset_image_retries.clear();
        self.asset_image_retry_at.clear();
        self.message_count = None;
        self.inventory_records.clear();
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_owner = self.me_id.clone();
        self.inventory_owner_name = None;
        self.inventory_root_path = "Inventory".into();
        self.inventory_root_label = "Inventory".into();
        self.inventory_read_only = false;
        self.inventory_path = "Inventory".into();
        self.inventory_trail.clear();
        self.inventory_trail.push(self.inventory_root_location());
        self.inventory_selected = None;
        self.inventory_loading = false;
        self.inventory_error = None;
        self.inventory_storage = None;
        self.inventory_upload = None;
        self.audio = AudioState::default();
        self.media_progress = None;
        self.media_pending_id = None;
        self.media_deadline = None;
        self.status_data = None;
        self.status_loading = false;
        self.status_error = None;
        self.status_incidents_seen = None;
        Arc::make_mut(&mut self.worlds).clear();
        self.worlds_loading = false;
        self.worlds_error = None;
        self.worlds_offset = 0;
        self.worlds_has_more = false;
        self.selected_world = None;
        self.world_preview_open = false;
        self.world_detail_loading = false;
        self.sessions_list.clear();
        self.sessions_revision = self.sessions_revision.wrapping_add(1);
        self.sessions_loading = false;
        self.sessions_error = None;
        self.selected_session = None;
        self.session_detail_loading = false;
        self.reset_panorama_state();
        self.profile_requested.clear();
    }

    fn load_cached(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        if let Some(path) = store.path().map(PathBuf::from) {
            let me_id = self.me_id.clone();
            let user_id = me_id.clone();
            let tx = self.ui_tx.clone();
            let runtime = self.runtime.clone();
            runtime.spawn(async move {
                let snapshot = tokio::task::spawn_blocking(move || -> Option<CachedSnapshot> {
                    let store = Store::open_background(&path)?;
                    let contacts = store.cached_contacts();
                    let events = store.events(200);
                    let meta = store.contact_meta_all();
                    let threads = if me_id.is_empty() {
                        Vec::new()
                    } else {
                        store.threads(&me_id)
                    };
                    Some(CachedSnapshot {
                        user_id,
                        contacts,
                        events,
                        meta,
                        threads,
                    })
                })
                .await
                .ok()
                .flatten();
                if let Some(snapshot) = snapshot {
                    let _ = tx.send(UiEvent::CachedLoaded(snapshot)).await;
                }
            });
            return;
        }
        // The in-memory demo store is tiny and has no background connection.
        let contacts = store.cached_contacts();
        let events = store.events(200);
        let meta = store.contact_meta_all();
        let threads = if self.me_id.is_empty() {
            Vec::new()
        } else {
            store.threads(&self.me_id)
        };
        let user_id = self.me_id.clone();
        self.apply_cached_snapshot(CachedSnapshot {
            user_id,
            contacts,
            events,
            meta,
            threads,
        });
    }

    fn apply_cached_snapshot(&mut self, snapshot: CachedSnapshot) {
        let CachedSnapshot {
            user_id,
            contacts,
            events,
            meta,
            threads,
        } = snapshot;
        if self.me_id.is_empty() || self.me_id != user_id {
            return;
        }
        if !self.loaded_once {
            self.contacts = contacts;
            self.rebuild_people_with(meta);
            self.refresh_threads_from(threads);
            self.ensure_contact_selection();
        }
        if self.events.is_empty() {
            self.events = events;
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
        for contact in self.contacts.clone() {
            if let Some(url) = contact.profile.as_ref().and_then(|p| p.icon_asset_url()) {
                self.ensure_avatar(&contact.id, &url);
            }
        }
    }

    fn apply_contacts(&mut self, contacts: Vec<Contact>, first_load: bool, window_active: bool) {
        let previous = self.contact_state.clone();
        self.contacts = contacts;
        self.rebuild_people();
        self.refresh_threads();
        if !first_load && !previous.is_empty() {
            self.log_contact_changes(&previous, window_active);
        }
        for contact in self.contacts.clone() {
            if let Some(url) = contact.profile.as_ref().and_then(|p| p.icon_asset_url()) {
                self.ensure_avatar(&contact.id, &url);
            }
        }
        self.loaded_once = true;
        self.ensure_contact_selection();
    }

    pub(crate) fn rebuild_people(&mut self) {
        let stored_meta = self
            .store
            .as_ref()
            .map(Store::contact_meta_all)
            .unwrap_or_default();
        self.rebuild_people_with(stored_meta);
    }

    fn rebuild_people_with(&mut self, stored_meta: HashMap<String, ContactMeta>) {
        let mut people: HashMap<String, Person> = HashMap::new();
        for contact in &self.contacts {
            let (meta, presence, registered_at) = match self.people.get(&contact.id) {
                Some(existing) => (
                    existing.meta.clone(),
                    existing.presence.clone(),
                    existing.registered_at,
                ),
                None => (
                    stored_meta.get(&contact.id).cloned().unwrap_or_default(),
                    None,
                    None,
                ),
            };
            let mut person = Person::from_contact(contact, meta);
            person.presence = presence;
            person.registered_at = registered_at;
            if person.presence.is_none() {
                if let Some(status) = &contact.user_status {
                    self.statuses.insert(contact.id.clone(), status.clone());
                }
            }
            people.insert(contact.id.clone(), person);
        }
        for (id, person) in &self.people {
            if !people.contains_key(id) {
                people.insert(id.clone(), person.clone());
            }
        }
        self.people = people;
        self.people_revision = self.people_revision.wrapping_add(1);
        self.recompute_presence_inner();
        self.update_contact_state();
    }

    fn update_contact_state(&mut self) {
        self.contact_state = self
            .contacts
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    (
                        c.is_friend(),
                        c.is_incoming_request(),
                        c.is_outgoing_request(),
                    ),
                )
            })
            .collect();
    }

    fn log_contact_changes(
        &mut self,
        previous: &HashMap<String, (bool, bool, bool)>,
        window_active: bool,
    ) {
        let mut changes = Vec::new();
        let mut notifications = Vec::new();
        for (id, &(friend, incoming, outgoing)) in &self.contact_state {
            let Some(&(old_friend, old_incoming, old_outgoing)) = previous.get(id) else {
                continue;
            };
            let name = self
                .people
                .get(id)
                .map(|p| p.display_name.clone())
                .unwrap_or_else(|| id.clone());
            if incoming && !old_incoming {
                changes.push(("contact", id.clone(), "event-contact-request", name.clone()));
                notifications.push((
                    NotificationKind::ContactRequest,
                    name.clone(),
                    self.l10n.text("notifications-contact-request-body"),
                ));
            }
            if friend && !old_friend {
                let key = if old_incoming {
                    "event-contact-accepted-incoming"
                } else if old_outgoing {
                    "event-contact-accepted-outgoing"
                } else {
                    "event-contact-added"
                };
                changes.push(("contact", id.clone(), key, name.clone()));
                notifications.push((
                    NotificationKind::ContactAccepted,
                    name.clone(),
                    self.l10n.text("notifications-contact-accepted-body"),
                ));
            }
            if old_friend && !friend {
                changes.push(("contact", id.clone(), "event-contact-removed", name.clone()));
            }
            let _ = outgoing;
        }
        for (kind, id, key, name) in changes {
            self.log_event(kind, Some(&id), key, &[("name", name)]);
        }
        for (kind, summary, body) in notifications {
            self.desktop_notify(kind, summary, body, window_active);
        }
    }

    pub(crate) fn ensure_person(&mut self, id: &str) {
        if self.people.contains_key(id) {
            return;
        }
        if let Some(contact) = self.contacts.iter().find(|c| c.id == id) {
            let meta = self
                .store
                .as_ref()
                .map(|s| s.contact_meta(id))
                .unwrap_or_default();
            let mut person = Person::from_contact(contact, meta);
            person.presence = self.resolve_presence(id);
            self.people.insert(id.to_string(), person);
        } else {
            self.people.insert(id.to_string(), Person::placeholder(id));
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn apply_user_profile(&mut self, user: &User) {
        self.ensure_person(&user.id);
        if let Some(person) = self.people.get_mut(&user.id) {
            person.registered_at = user.registration_date;
            if person.contact.is_none() {
                person.username = user.username.clone();
                person.display_name = user.display_name().to_string();
                person.icon_url = user.profile.as_ref().and_then(|p| p.icon_asset_url());
            }
        }
        if let Some(url) = user.profile.as_ref().and_then(|p| p.icon_asset_url()) {
            self.ensure_avatar(&user.id, &url);
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn apply_status(&mut self, status: Status, window_active: bool) {
        let id = status.user_id.clone();
        let previous_online = self.statuses.get(&id).map(|s| s.online_status.is_online());
        let previous_session = self
            .people
            .get(&id)
            .and_then(|p| p.presence.as_ref())
            .and_then(|p| p.session.as_ref())
            .and_then(|s| s.session_id.clone());
        self.statuses.insert(id.clone(), status);
        // The first live status per user is a baseline, not a transition; this
        // keeps cached contact snapshots from filling the log on every launch.
        let first_live = self.live_statuses.insert(id.clone());
        let presence = self.resolve_presence(&id);
        if let Some(person) = self.people.get_mut(&id) {
            person.presence = presence.clone();
        }
        if let Some(presence) = &presence {
            let now_online = presence.online;
            if let Some(was_online) = previous_online {
                if was_online != now_online && !first_live {
                    let friend_name = self
                        .people
                        .get(&id)
                        .filter(|person| person.is_friend() && id != "U-Resonite")
                        .map(|person| crate::ui::rtf::plain_text(&person.display_name));
                    if let Some(friend_name) = friend_name {
                        let key = if now_online {
                            "event-online"
                        } else {
                            "event-offline"
                        };
                        self.log_event(
                            "presence",
                            Some(&id),
                            key,
                            &[("name", friend_name.clone())],
                        );
                        let kind = if now_online {
                            NotificationKind::FriendOnline
                        } else {
                            NotificationKind::FriendOffline
                        };
                        let body = if now_online {
                            self.l10n.text("notifications-online-body")
                        } else {
                            self.l10n.text("notifications-offline-body")
                        };
                        self.desktop_notify(kind, friend_name, body, window_active);
                        if now_online {
                            if let Some(store) = &self.store {
                                store.touch_seen_online(&id, Utc::now());
                            }
                        }
                    }
                } else if now_online && !first_live {
                    let session_id = presence.session.as_ref().and_then(|s| s.session_id.clone());
                    if session_id != previous_session {
                        let session_name = presence
                            .session
                            .as_ref()
                            .and_then(|session| session.name.as_ref())
                            .filter(|name| !name.is_empty())
                            .cloned();
                        let friend_name = self
                            .people
                            .get(&id)
                            .filter(|person| person.is_friend())
                            .map(|person| crate::ui::rtf::plain_text(&person.display_name));
                        if let (Some(session_name), Some(friend_name)) = (session_name, friend_name)
                        {
                            self.log_event(
                                "presence",
                                Some(&id),
                                "event-session",
                                &[
                                    ("name", friend_name.clone()),
                                    ("session", session_name.clone()),
                                ],
                            );
                            self.desktop_notify(
                                NotificationKind::FriendSession,
                                friend_name,
                                self.l10n.text_with(
                                    "notifications-session-body",
                                    &[("session", session_name.as_str())],
                                ),
                                window_active,
                            );
                        }
                    }
                }
            }
            if now_online {
                if let Some(store) = &self.store {
                    store.touch_seen_online(&id, Utc::now());
                }
            }
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn recompute_presence(&mut self) {
        self.recompute_presence_inner();
    }

    fn recompute_presence_inner(&mut self) {
        let ids: Vec<String> = self.people.keys().cloned().collect();
        for id in ids {
            let presence = self.resolve_presence(&id);
            if let Some(person) = self.people.get_mut(&id) {
                person.presence = presence;
            }
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn resolve_presence(&self, user_id: &str) -> Option<PresenceView> {
        let status = self.statuses.get(user_id)?;
        let mut session = None;
        if status.current_session_index >= 0 {
            if let Some(meta) = status.sessions.get(status.current_session_index as usize) {
                for candidate in self.sessions.values() {
                    if let Some(session_id) = candidate.session_id.as_deref() {
                        if session_hash(session_id, &status.hash_salt)
                            .eq_ignore_ascii_case(&meta.session_hash)
                        {
                            session = Some(candidate.clone());
                            break;
                        }
                    }
                }
            }
        }
        Some(PresenceView {
            status: status.online_status,
            online: status.online_status.is_online(),
            session_type: status.session_type,
            session,
            app_version: status.app_version.clone(),
        })
    }

    pub(crate) fn refresh_threads(&mut self) {
        let Some(store) = &self.store else {
            self.threads.clear();
            self.threads_revision = self.threads_revision.wrapping_add(1);
            return;
        };
        if self.me_id.is_empty() {
            self.threads.clear();
            self.threads_revision = self.threads_revision.wrapping_add(1);
            return;
        }
        let rows: Vec<ThreadRow> = store.threads(&self.me_id);
        self.refresh_threads_from(rows);
    }

    pub(crate) fn filtered_threads(&mut self) -> Arc<Vec<ThreadView>> {
        let revision = self.threads_revision;
        if let Some((query, cached_revision)) = &self.thread_view_key
            && *cached_revision == revision
            && query == self.chat_search.as_str()
        {
            return self.thread_view_rows.clone();
        }
        let query = self.chat_search.trim().to_lowercase();
        let rows: Vec<ThreadView> = self
            .threads
            .iter()
            .filter(|thread| {
                query.is_empty()
                    || crate::ui::rtf::plain_text(&thread.name)
                        .to_lowercase()
                        .contains(&query)
                    || crate::ui::rtf::plain_text(&thread.preview)
                        .to_lowercase()
                        .contains(&query)
            })
            .cloned()
            .collect();
        self.thread_view_rows = Arc::new(rows);
        self.thread_view_key = Some((self.chat_search.clone(), revision));
        self.thread_view_rows.clone()
    }

    fn refresh_threads_from(&mut self, rows: Vec<ThreadRow>) {
        self.threads_revision = self.threads_revision.wrapping_add(1);
        self.message_count = None;
        let mut threads: Vec<ThreadView> = rows
            .into_iter()
            .map(|row| {
                let person = self.people.get(&row.peer_id);
                let name = person
                    .map(|p| p.display_name.clone())
                    .unwrap_or_else(|| row.peer_id.clone());
                let preview = match MessageKind::from_wire(&row.last_kind) {
                    MessageKind::Text => row
                        .last_body
                        .split('\n')
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    MessageKind::Invite => match invite_name(&row.last_body) {
                        Some(name) => self
                            .l10n
                            .text_with("preview-session-invite", &[("name", name.as_str())]),
                        None => self.l10n.text("preview-session-invite-noname"),
                    },
                    MessageKind::Sound => self.l10n.text("preview-voice"),
                    MessageKind::Object => match parse_record(&row.last_body) {
                        Some(record) => self
                            .l10n
                            .text_with("preview-item-named", &[("name", record.name.as_str())]),
                        None => self.l10n.text("preview-item"),
                    },
                    MessageKind::InviteRequest => self.l10n.text("preview-join"),
                    MessageKind::Credit => self.l10n.text("preview-credit"),
                    MessageKind::Other => self.l10n.text("preview-unsupported"),
                };
                let preview = if row.last_sender == self.me_id {
                    self.l10n
                        .text_with("chats-you-preview", &[("preview", preview.as_str())])
                } else {
                    preview
                };
                ThreadView {
                    peer_id: row.peer_id,
                    name,
                    preview,
                    at: row.last_at,
                    unread: row.unread,
                    pinned: person.map(|p| p.meta.pinned).unwrap_or(false),
                }
            })
            .collect();
        threads.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.at.cmp(&a.at))
                .then_with(|| {
                    crate::ui::rtf::plain_text(&a.name)
                        .to_lowercase()
                        .cmp(&crate::ui::rtf::plain_text(&b.name).to_lowercase())
                })
        });
        self.threads = threads;
    }

    pub(crate) fn select_peer(&mut self, peer: String) {
        let changed = self.selected_peer.as_deref() != Some(peer.as_str());
        if changed {
            self.stash_composer_draft();
            let draft = self.composer_drafts.get(&peer).cloned().unwrap_or_default();
            self.composer = draft;
        }
        self.selected_peer = Some(peer.clone());
        if changed {
            self.evict_asset_caches();
        }
        self.page = Page::Chats;
        self.detail_open = true;
        self.clear_person_editors();
        self.ensure_person(&peer);
        self.reload_thread();
        if self.mark_selected_read() {
            self.refresh_threads();
        }
        self.thread_loading = !self.fetched_threads.contains(&peer);
        if !self.fetched_threads.contains(&peer) {
            self.fetched_threads.insert(peer.clone());
            self.net.send(Command::LoadThread {
                peer_id: peer.clone(),
            });
        }
        if let Some(person) = self.people.get(&peer) {
            if person.contact.is_none() && person.username == peer {
                self.request_profile(&peer);
            }
        }
    }

    pub(crate) fn open_thread(&mut self, peer: String) {
        self.select_peer(peer);
    }

    pub(crate) fn reload_thread(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            self.thread_messages = Arc::new(ThreadMessages::default());
            return;
        };
        let Some(store) = &self.store else {
            self.thread_messages = Arc::new(ThreadMessages::default());
            return;
        };
        self.thread_messages = Arc::new(ThreadMessages::new(
            store.messages_between(&peer, MESSAGE_LIMIT),
        ));
    }

    pub(crate) fn mark_selected_read(&mut self) -> bool {
        if self.page != Page::Chats {
            return false;
        }
        let (Some(peer), Some(store)) = (self.selected_peer.clone(), &self.store) else {
            return false;
        };
        let ids = store.unread_ids_from(&peer, &self.me_id);
        if ids.is_empty() {
            return false;
        }
        store.mark_read(&ids);
        self.net.send(Command::MarkRead { peer_id: peer, ids });
        true
    }

    fn stash_composer_draft(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.to_string();
        if text.is_empty() {
            self.composer_drafts.remove(&peer);
        } else {
            self.composer_drafts.insert(peer, text);
        }
    }

    pub(crate) fn sync_composer_draft(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.to_string();
        if text.is_empty() {
            self.composer_drafts.remove(&peer);
        } else {
            self.composer_drafts.insert(peer, text);
        }
    }

    pub(crate) fn send_current(&mut self) {
        if self.voice_recorder.is_some() {
            return;
        }
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.trim().to_string();
        if text.is_empty() {
            return;
        }
        if self.send_to(&peer, &text) {
            self.composer_drafts.remove(&peer);
            self.composer.clear();
        }
    }

    pub(crate) fn send_to(&mut self, peer: &str, text: &str) -> bool {
        if self.me_id.is_empty() || text.trim().is_empty() {
            return false;
        }
        let text = text.trim().to_string();
        let at = Utc::now();
        let id = format!("MSG-{}", uuid::Uuid::new_v4());
        let delivery = if self.demo {
            Delivery::Sent
        } else {
            Delivery::Pending
        };
        if let Some(store) = &self.store {
            store.insert_outgoing(&self.me_id, peer, &text, &id, at, delivery);
        }
        if !self.demo {
            self.net.send(Command::SendText {
                peer_id: peer.to_string(),
                body: text,
                id: id.clone(),
                at,
            });
            self.spawn_send_timeout(id);
        }
        self.reload_thread();
        self.refresh_threads();
        true
    }

    pub(crate) fn save_profile(&mut self) {
        if self.profile_saving {
            return;
        }
        let tagline = self.profile_tagline.trim().to_string();
        let description = self.profile_bio.trim().to_string();
        if self.demo {
            if let Some(me) = self.me.as_mut() {
                let profile = me.profile.get_or_insert_with(Default::default);
                profile.tagline = Some(tagline.clone()).filter(|value| !value.is_empty());
                profile.description = Some(description.clone()).filter(|value| !value.is_empty());
            }
            self.notify_info(self.l10n.text("profile-saved"));
            return;
        }
        self.profile_saving = true;
        self.net.send(Command::UpdateProfile {
            tagline: Some(tagline),
            description: Some(description),
        });
    }

    pub(crate) fn ensure_profile_worlds(&mut self, user_id: &str) {
        if self.profile_worlds_for.as_deref() == Some(user_id) {
            return;
        }
        self.profile_worlds_for = Some(user_id.to_string());
        self.profile_worlds.clear();
        self.profile_worlds_error = None;
        if self.demo {
            self.profile_worlds_loading = false;
            return;
        }
        self.profile_worlds_loading = true;
        self.profile_worlds_seq += 1;
        self.net.send(Command::LoadUserWorlds {
            seq: self.profile_worlds_seq,
            user_id: user_id.to_string(),
        });
    }

    pub(crate) fn start_media_picker(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        self.file_dialog_request = Some(FileDialogRequest::Media { peer_id: peer });
    }

    pub(crate) fn toggle_voice(&mut self) {
        let tx = self.ui_tx.clone();
        if let Some(recorder) = self.voice_recorder.take() {
            std::thread::spawn(move || {
                let result = recorder.stop();
                let _ = tx.send_blocking(UiEvent::VoiceClip(result));
            });
        } else {
            std::thread::spawn(move || {
                let result = crate::voice::VoiceRecorder::start();
                let _ = tx.send_blocking(UiEvent::VoiceStarted(result));
            });
        }
    }

    pub(crate) fn cancel_voice(&mut self) {
        if let Some(recorder) = self.voice_recorder.take() {
            std::thread::spawn(move || recorder.cancel());
        }
    }

    fn prepare_media_async(
        &mut self,
        peer_id: String,
        filename: String,
        mime: String,
        data: Vec<u8>,
        duration_ms: Option<u64>,
    ) {
        if peer_id.is_empty() || self.me_id.is_empty() {
            return;
        }
        let limit = if duration_ms.is_some() {
            crate::voice::MAX_VOICE_WAV_BYTES
        } else {
            25 * 1024 * 1024
        };
        if data.len() > limit {
            self.notify_error(self.l10n.text("media-too-large"));
            return;
        }
        let id = format!("MSG-{}", uuid::Uuid::new_v4());
        let at = Utc::now();
        let id_for_worker = id.clone();
        let machine_id = resonite_api::device_uid(&self.prefs.machine_id);
        let me_id = self.me_id.clone();
        let session_cache = self.session_cache.clone();
        let store_path = self
            .store
            .as_ref()
            .and_then(|store| store.path())
            .map(PathBuf::from);
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        self.media_progress = Some(MediaProgressView {
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        runtime.spawn(async move {
            let result =
                tokio::task::spawn_blocking(move || -> Result<Box<PreparedMedia>, String> {
                    let (upload, kind) = crate::inventory::prepare_message_media(
                        &me_id,
                        &machine_id,
                        &id_for_worker,
                        &filename,
                        &mime,
                        data,
                        duration_ms,
                    )?;
                    // Show an image immediately from the bytes the user picked;
                    // the source asset is not on the archive yet, so waiting for
                    // the remote thumbnail would 404 during upload.
                    let preview = upload
                        .record
                        .image_url()
                        .or_else(|| upload.record.thumbnail_url())
                        .and_then(|url| {
                            let asset = upload.assets.first()?;
                            let format = crate::media::detect_format(&asset.data, &url)?;
                            let entry = crate::media::decode_and_store_asset(
                                &url,
                                format,
                                &asset.data,
                                &session_cache,
                                store_path.as_deref(),
                            )?;
                            Some((url, entry))
                        });
                    let body = serde_json::to_string(&upload.record).map_err(|e| e.to_string())?;
                    Ok(Box::new(PreparedMedia {
                        upload,
                        kind,
                        body,
                        preview,
                    }))
                })
                .await;
            let result = match result {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            let _ = tx
                .send(UiEvent::MediaPrepared {
                    peer_id,
                    id,
                    at,
                    result,
                })
                .await;
        });
    }

    fn finish_prepared_media(
        &mut self,
        peer_id: String,
        id: String,
        at: DateTime<Utc>,
        result: Result<Box<PreparedMedia>, String>,
    ) {
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                tracing::warn!(%error, "could not prepare media message");
                self.media_progress = None;
                self.notify_error(self.l10n.text("media-failed"));
                return;
            }
        };
        let PreparedMedia {
            upload,
            kind,
            body,
            preview,
        } = *prepared;
        if let Some((url, entry)) = preview {
            self.asset_image_failed.remove(&url);
            self.asset_image_retries.remove(&url);
            self.asset_image_retry_at.remove(&url);
            if !self.window_hidden {
                if let Some(dims) = entry.dims {
                    self.asset_image_dims.insert(url.clone(), dims);
                }
                self.asset_images.insert(url.clone(), entry.original);
                self.asset_covers.insert(url.clone(), entry.cover);
                self.asset_contains.insert(url.clone(), entry.contain);
            }
        }
        let wire_kind = if kind == crate::inventory::MessageMediaKind::Voice {
            "Sound"
        } else {
            "Object"
        };
        if let Some(store) = &self.store {
            store.insert_outgoing_kind(
                &self.me_id,
                &peer_id,
                &body,
                &id,
                at,
                Delivery::Pending,
                wire_kind,
            );
        }
        if self.demo {
            if let Some(store) = &self.store {
                store.mark_delivery(&id, Delivery::Sent);
            }
            self.media_progress = None;
            self.reload_thread();
            self.refresh_threads();
            return;
        }
        self.media_progress = Some(MediaProgressView {
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        self.media_pending_id = Some(id.clone());
        self.media_deadline = Some(std::time::Instant::now() + Duration::from_secs(120));
        self.net.send(Command::SendMedia {
            peer_id,
            id: id.clone(),
            at,
            upload,
            kind,
        });
        self.spawn_media_timeout(id);
        self.reload_thread();
        self.refresh_threads();
    }

    fn spawn_media_timeout(&self, id: String) {
        self.spawn_event(Duration::from_secs(120), move || UiEvent::MediaTimeout(id));
    }

    fn spawn_send_timeout(&self, id: String) {
        self.spawn_event(Duration::from_secs(8), move || UiEvent::SendTimeout(id));
    }

    pub(crate) fn retry_message(&mut self, id: &str) {
        let Some((peer, body, at)) = self
            .store
            .as_ref()
            .and_then(|store| store.retry_message(id))
        else {
            return;
        };
        if !self.demo {
            self.net.send(Command::SendText {
                peer_id: peer,
                body,
                id: id.to_string(),
                at,
            });
            self.spawn_send_timeout(id.to_string());
        }
        self.reload_thread();
        self.refresh_threads();
    }

    pub(crate) fn load_server_status(&mut self) {
        self.status_seq += 1;
        let seq = self.status_seq;
        self.status_loading = true;
        self.status_error = None;
        if self.demo {
            self.status_data = Some(Arc::new(crate::demo::server_status()));
            self.status_loading = false;
        } else {
            self.net.send(Command::LoadServerStatus { seq });
        }
    }

    pub(crate) fn session_count_for_world(&mut self, world: &Record) -> usize {
        let revision = self.sessions_revision;
        if self
            .world_session_counts
            .as_ref()
            .is_none_or(|(cached, _)| *cached != revision)
        {
            let mut counts: HashMap<String, HashMap<String, usize>> = HashMap::new();
            for session in &self.sessions_list {
                if let Some((owner, record)) = session.world_ref() {
                    *counts
                        .entry(owner.to_string())
                        .or_default()
                        .entry(record.to_string())
                        .or_default() += 1;
                }
            }
            self.world_session_counts = Some((revision, counts));
        }
        let Some(owner) = world.owner_id.as_deref() else {
            return 0;
        };
        self.world_session_counts
            .as_ref()
            .and_then(|(_, counts)| counts.get(owner))
            .and_then(|records| records.get(&world.id))
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn sessions_for_world(&mut self, world: &Record) -> Arc<Vec<Session>> {
        let Some(owner) = world.owner_id.as_deref() else {
            return Arc::new(Vec::new());
        };
        let revision = self.sessions_revision;
        if let Some(cache) = &self.world_sessions_cache
            && cache.revision == revision
            && cache.owner == owner
            && cache.world_id == world.id
        {
            return cache.sessions.clone();
        }
        let sessions: Vec<Session> = self
            .sessions_list
            .iter()
            .filter(|session| {
                session.world_ref().is_some_and(|(session_owner, record)| {
                    session_owner == owner && record == world.id
                })
            })
            .cloned()
            .collect();
        let sessions = Arc::new(sessions);
        self.world_sessions_cache = Some(WorldSessionsCache {
            owner: owner.to_string(),
            world_id: world.id.clone(),
            revision,
            sessions: sessions.clone(),
        });
        sessions
    }

    pub(crate) fn set_world_category(&mut self, category: WorldCategory) {
        if self.world_category == category {
            return;
        }
        self.world_category = category;
        self.prefs.world_category = Some(category.code().to_string());
        self.prefs.save();
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.reload_worlds();
    }

    pub(crate) fn reload_worlds(&mut self) {
        self.asset_image_failed.clear();
        self.asset_image_retries.clear();
        self.asset_image_retry_at.clear();
        self.worlds_offset = 0;
        self.worlds_has_more = false;
        self.worlds_error = None;
        self.worlds_loading = true;
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;

        if self.demo {
            self.load_demo_worlds();
            return;
        }

        if self.world_category.is_sessions() {
            self.worlds_loading = false;
            self.load_sessions(true);
        } else if self.world_category == WorldCategory::Mine {
            Arc::make_mut(&mut self.worlds).clear();
            self.load_sessions(false);
            self.worlds_seq += 1;
            self.net.send(Command::LoadMyWorlds {
                seq: self.worlds_seq,
            });
        } else if self.world_category.is_group_worlds() {
            self.load_sessions(false);
            self.worlds_seq += 1;
            self.net.send(Command::LoadGroupWorlds {
                seq: self.worlds_seq,
            });
        } else {
            self.load_sessions(false);
            self.request_worlds(0, false);
        }
    }

    fn request_worlds(&mut self, offset: u32, append: bool) {
        self.worlds_seq += 1;
        self.worlds_offset = offset;
        if !append {
            Arc::make_mut(&mut self.worlds).clear();
        }
        self.worlds_loading = true;
        self.worlds_error = None;
        let search = self.world_search_request(offset);
        self.net.send(Command::LoadWorlds {
            seq: self.worlds_seq,
            search,
            append,
        });
    }

    pub(crate) fn previous_worlds_page(&mut self) {
        if self.worlds_loading || self.worlds_offset == 0 {
            return;
        }
        self.request_worlds(self.worlds_offset.saturating_sub(WORLD_PAGE_SIZE), false);
    }

    pub(crate) fn load_more_worlds(&mut self) {
        if self.worlds_loading || self.world_category.is_sessions() {
            return;
        }
        if self.world_category.is_group_worlds() || self.world_category == WorldCategory::Mine {
            return;
        }
        self.request_worlds(self.worlds.len() as u32, true);
    }

    fn finish_worlds_loaded(&mut self) {
        let thumbnails: Vec<String> = self
            .worlds
            .iter()
            .filter_map(|record| record.thumbnail_url())
            .collect();
        for url in thumbnails {
            self.ensure_asset_image(&url);
        }
        if self.selected_world.is_none()
            && self.selected_session.is_none()
            && !self.world_category.is_sessions()
            && let Some(record) = self.worlds.first().cloned()
        {
            self.open_world(record);
            // Auto-selection fills the wide preview column, but it should not
            // open the compact master-detail page.
            self.world_preview_open = false;
        }
    }

    fn world_search_request(&self, offset: u32) -> WorldSearch {
        let query = self.world_search.trim().to_string();
        let mut tags = Vec::new();
        if let Some(tag) = self.world_category.tag() {
            tags.push(tag.to_string());
        }
        if !query.is_empty() {
            tags.push(query.to_lowercase());
        }
        WorldSearch {
            required_tags: tags,
            sort_direction: "Descending".into(),
            sort_by: self.world_category.sort().into(),
            count: WORLD_PAGE_SIZE,
            offset,
            record_type: "world".into(),
            owner_id: None,
        }
    }

    fn load_sessions(&mut self, clear: bool) {
        if clear {
            self.sessions_list.clear();
            self.sessions_revision = self.sessions_revision.wrapping_add(1);
        }
        self.sessions_seq += 1;
        let seq = self.sessions_seq;
        self.sessions_loading = true;
        self.sessions_error = None;
        let query = SessionQuery {
            include_ended: self.session_filters.include_ended,
            include_empty_headless: self.session_filters.include_empty_headless,
            min_active_users: (self.session_filters.min_active_users > 0)
                .then_some(self.session_filters.min_active_users),
            ..SessionQuery::default()
        };
        self.net.send(Command::LoadSessions { seq, query });
    }

    pub(crate) fn visible_sessions(&mut self) -> Arc<Vec<Session>> {
        let revision = self.sessions_revision;
        let people_revision = self.people_revision;
        if let Some(cache) = &self.visible_sessions_cache
            && cache.category == self.world_category
            && cache.search == self.world_search
            && cache.filters == self.session_filters
            && cache.sessions_revision == revision
            && cache.people_revision == people_revision
        {
            return cache.sessions.clone();
        }
        let query = self.world_search.trim().to_lowercase();
        let friends: HashSet<String> = self
            .contacts
            .iter()
            .filter(|contact| contact.is_friend())
            .map(|contact| contact.id.clone())
            .collect();
        let mut sessions: Vec<Session> = self
            .sessions_list
            .iter()
            .filter(|session| session.is_live() || self.session_filters.include_ended)
            .filter(|session| {
                !self.world_category.is_sessions()
                    || match self.world_category {
                        WorldCategory::FriendSessions => {
                            session
                                .host_user_id
                                .as_ref()
                                .is_some_and(|id| friends.contains(id))
                                || session.session_users.iter().any(|user| {
                                    user.user_id.as_ref().is_some_and(|id| friends.contains(id))
                                })
                        }
                        WorldCategory::HeadlessSessions => session.headless_host,
                        _ => true,
                    }
            })
            .filter(|session| {
                if self.session_filters.min_active_users == 0 {
                    return true;
                }
                session.user_count() >= self.session_filters.min_active_users
            })
            .filter(|session| {
                query.is_empty()
                    || session.name().to_lowercase().contains(&query)
                    || session.host().to_lowercase().contains(&query)
                    || session
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        sessions.sort_by_cached_key(|session| {
            (
                std::cmp::Reverse(session.user_count()),
                session.name().to_lowercase(),
            )
        });
        let sessions = Arc::new(sessions);
        self.visible_sessions_cache = Some(VisibleSessionsCache {
            category: self.world_category,
            search: self.world_search.clone(),
            filters: self.session_filters,
            sessions_revision: revision,
            people_revision,
            sessions: sessions.clone(),
        });
        sessions
    }

    pub(crate) fn toggle_include_ended(&mut self) {
        self.session_filters.include_ended = !self.session_filters.include_ended;
        if self.world_category.is_sessions() {
            self.reload_worlds();
        } else {
        }
    }

    pub(crate) fn cycle_min_active_users(&mut self) {
        self.session_filters.min_active_users = match self.session_filters.min_active_users {
            0 => 1,
            1 => 2,
            2 => 4,
            4 => 8,
            _ => 0,
        };
        if self.session_filters.min_active_users > 0 {
            self.session_filters.include_empty_headless = false;
        }
        if self.world_category.is_sessions() {
            self.reload_worlds();
        } else {
        }
    }

    pub(crate) fn toggle_empty_headless(&mut self) {
        self.session_filters.include_empty_headless = !self.session_filters.include_empty_headless;
        if self.world_category.is_sessions() {
            self.reload_worlds();
        } else {
        }
    }

    pub(crate) fn open_world(&mut self, record: Record) {
        self.selected_session = None;
        self.reset_panorama_state();
        if let Some(url) = record.thumbnail_url() {
            self.ensure_asset_image(&url);
        }
        self.selected_world = Some(record.clone());
        self.world_preview_open = true;
        let Some(owner) = record.owner_id.clone() else {
            return;
        };
        self.world_detail_seq += 1;
        let seq = self.world_detail_seq;
        self.world_detail_loading = !self.demo;
        if !self.demo {
            self.net.send(Command::LoadWorldDetail {
                seq,
                owner,
                id: record.id,
            });
        }
    }

    pub(crate) fn open_session(&mut self, session: Session) {
        self.selected_world = None;
        self.reset_panorama_state();
        if let Some(url) = session.thumbnail() {
            self.ensure_asset_image(&url);
        }
        self.world_preview_open = true;
        let Some(id) = session.session_id.clone().filter(|id| !id.is_empty()) else {
            self.selected_session = Some(session);
            return;
        };
        self.selected_session = Some(session);
        self.session_detail_seq += 1;
        let seq = self.session_detail_seq;
        self.session_detail_loading = !self.demo;
        if !self.demo {
            self.net.send(Command::LoadSession { seq, id });
        }
    }

    pub(crate) fn close_world_preview(&mut self) {
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;
        self.reset_panorama_state();
    }

    fn reset_panorama_state(&mut self) {
        self.panorama_generation = self.panorama_generation.wrapping_add(1);
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_fov = 82.0;
        self.panorama_drag = None;
        self.panorama_velocity = (0.0, 0.0);
        self.panorama_last_move = None;
        self.panorama_inertia = false;
        self.panorama_last_tick = None;
        self.panorama_url = None;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_source_pending = false;
        self.panorama_source_loading = false;
        self.panorama_render_seq = 0;
        self.panorama_frame_seq = 0;
        self.panorama_render_inflight = false;
        self.panorama_render_dirty = false;
        self.panorama_render_dragging = false;
        self.panorama_last_render_at = None;
    }

    pub(crate) fn panorama_drag_start(&mut self, x: f32, y: f32) {
        self.panorama_drag = Some((x, y, self.panorama_yaw, self.panorama_pitch));
        self.panorama_velocity = (0.0, 0.0);
        self.panorama_last_move = Some(std::time::Instant::now());
        self.panorama_inertia = false;
    }

    pub(crate) fn panorama_drag_move(&mut self, x: f32, y: f32) {
        let Some((start_x, start_y, start_yaw, start_pitch)) = self.panorama_drag else {
            return;
        };
        let dx = x - start_x;
        let dy = y - start_y;
        let raw_yaw = start_yaw - dx * 0.34;
        let yaw = raw_yaw.rem_euclid(360.0);
        let pitch = (start_pitch + dy * 0.24).clamp(-55.0, 55.0);
        if (yaw - self.panorama_yaw).abs() < 0.0001 && (pitch - self.panorama_pitch).abs() < 0.0001
        {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(previous) = self.panorama_last_move {
            let dt = now.duration_since(previous).as_secs_f32();
            if dt >= 0.004 {
                let mut delta_yaw = yaw - self.panorama_yaw;
                if delta_yaw > 180.0 {
                    delta_yaw -= 360.0;
                } else if delta_yaw < -180.0 {
                    delta_yaw += 360.0;
                }
                let delta_pitch = pitch - self.panorama_pitch;
                let instant = (delta_yaw / dt, delta_pitch / dt);
                self.panorama_velocity = (
                    self.panorama_velocity.0 * 0.45 + instant.0 * 0.55,
                    self.panorama_velocity.1 * 0.45 + instant.1 * 0.55,
                );
            }
        }
        self.panorama_last_move = Some(now);
        self.panorama_yaw = yaw;
        self.panorama_pitch = pitch;
        self.request_panorama_frame(true);
    }

    pub(crate) fn reset_panorama(&mut self) {
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_fov = 82.0;
        self.panorama_inertia = false;
        self.panorama_velocity = (0.0, 0.0);
        self.request_panorama_frame(false);
    }

    pub(crate) fn panorama_pinch(&mut self, factor: f32) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let fov = (self.panorama_fov / factor).clamp(35.0, 110.0);
        if (fov - self.panorama_fov).abs() > 0.01 {
            self.panorama_fov = fov;
            self.request_panorama_frame(false);
        }
    }

    fn tick_panorama_inertia(&mut self, now: std::time::Instant) -> bool {
        if !self.panorama_inertia || self.panorama_source.is_none() {
            self.panorama_inertia = false;
            return false;
        }
        let dt = self
            .panorama_last_tick
            .map(|at| now.duration_since(at).as_secs_f32())
            .unwrap_or(1.0 / 60.0)
            .clamp(0.001, 0.05);
        self.panorama_last_tick = Some(now);
        self.panorama_yaw = (self.panorama_yaw + self.panorama_velocity.0 * dt).rem_euclid(360.0);
        self.panorama_pitch =
            (self.panorama_pitch + self.panorama_velocity.1 * dt).clamp(-55.0, 55.0);
        let decay = (-dt * 5.0).exp();
        self.panorama_velocity = (
            self.panorama_velocity.0 * decay,
            self.panorama_velocity.1 * decay,
        );
        let speed = self.panorama_velocity.0.hypot(self.panorama_velocity.1);
        if speed < 4.0 {
            self.panorama_inertia = false;
            self.request_panorama_frame(false);
            return false;
        }
        self.request_panorama_frame(true);
        true
    }

    pub(crate) fn prepare_panorama(&mut self) {
        let Some(url) = self.preview_image_url() else {
            self.panorama_url = None;
            self.panorama_source = None;
            self.panorama_frame = None;
            self.panorama_source_pending = false;
            self.panorama_source_loading = false;
            return;
        };
        if self.panorama_url.as_deref() == Some(url.as_str()) {
            if self.panorama_source.is_some() && self.panorama_frame.is_some() {
                return;
            }
            if !self.panorama_source_pending && !self.panorama_source_loading {
                // Source creation already failed for this image.
                return;
            }
        }
        if self.panorama_url.as_deref() != Some(url.as_str()) {
            self.reset_panorama_state();
            self.panorama_url = Some(url.clone());
            self.panorama_source_pending = true;
        }
        self.ensure_asset_image(&url);
        if self.panorama_source_loading {
            return;
        }
        let Some(image) = self.asset_images.get(&url).cloned() else {
            return;
        };
        self.start_panorama_source(url, image);
    }

    fn start_panorama_source(&mut self, url: String, image: Bitmap) {
        self.panorama_generation = self.panorama_generation.wrapping_add(1);
        let generation = self.panorama_generation;
        self.panorama_source_loading = true;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_frame_seq = 0;
        self.panorama_render_seq = 0;
        self.panorama_render_inflight = false;
        self.panorama_render_dirty = false;
        self.panorama_last_render_at = None;
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                crate::ui::panorama::Equirect::from_bitmap(&image).map(Arc::new)
            })
            .await
            .ok()
            .flatten();
            let _ = tx
                .send(UiEvent::PanoramaSource {
                    url,
                    generation,
                    result,
                })
                .await;
        });
    }

    pub(crate) fn panorama_is_loading(&self) -> bool {
        self.panorama_source_pending
            || self.panorama_source_loading
            || (self.panorama_source.is_some()
                && self.panorama_frame.is_none()
                && self.panorama_render_inflight)
    }

    fn preview_image_url(&self) -> Option<String> {
        self.selected_world
            .as_ref()
            .and_then(|world| world.thumbnail_url())
            .or_else(|| {
                self.selected_session
                    .as_ref()
                    .and_then(|session| session.thumbnail())
            })
    }

    fn request_panorama_frame(&mut self, dragging: bool) {
        if self.panorama_source.is_none() {
            return;
        }
        self.panorama_render_dragging = dragging;
        self.panorama_render_dirty = true;
        self.start_panorama_render_if_idle();
    }

    /// Starts one render for the newest requested orientation. While a render
    /// is in flight, pointer moves only mark the target dirty; each completed
    /// frame is shown immediately before the next render begins, so dragging
    /// stays responsive without flooding the CPU.
    fn start_panorama_render_if_idle(&mut self) {
        if self.panorama_render_inflight || !self.panorama_render_dirty {
            return;
        }
        let Some(source) = self.panorama_source.clone() else {
            self.panorama_render_dirty = false;
            return;
        };
        self.panorama_render_dirty = false;
        self.panorama_render_inflight = true;
        self.panorama_render_seq = self.panorama_render_seq.wrapping_add(1);
        let seq = self.panorama_render_seq;
        let generation = self.panorama_generation;
        let dragging = self.panorama_render_dragging;
        let yaw = self.panorama_yaw;
        let pitch = self.panorama_pitch;
        let fov = self.panorama_fov;
        let (width, height) = if dragging { (256, 138) } else { (640, 345) };
        // Cap drag previews at about 60 fps so a high-polling mouse cannot
        // flood the worker even though each preview frame is sub-millisecond.
        let delay = if dragging {
            self.panorama_last_render_at.and_then(|at| {
                let frame_time = Duration::from_millis(16);
                frame_time.checked_sub(at.elapsed())
            })
        } else {
            None
        };
        self.panorama_last_render_at = dragging.then(std::time::Instant::now);
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
            let frame = tokio::task::spawn_blocking(move || {
                crate::ui::panorama::render(&source, yaw, pitch, fov, width, height)
            })
            .await
            .ok();
            let _ = tx
                .send(UiEvent::PanoramaFrame {
                    generation,
                    seq,
                    frame,
                })
                .await;
        });
    }

    pub(crate) fn finish_panorama_drag(&mut self) {
        self.panorama_drag = None;
        let speed = self.panorama_velocity.0.hypot(self.panorama_velocity.1);
        if speed > 25.0 {
            self.panorama_inertia = true;
            self.panorama_last_tick = Some(std::time::Instant::now());
        } else {
            self.panorama_inertia = false;
            self.request_panorama_frame(false);
        }
    }

    pub(crate) fn copy_world_link(&mut self, world: &Record) {
        if let Some(url) = world.resrec_url() {
            self.copy_to_clipboard(url);
            self.notify_info(self.l10n.text("worlds-link-copied"));
        }
    }

    pub(crate) fn copy_session_link(&mut self, session: &Session) {
        if let Some(url) = session.session_url() {
            self.copy_to_clipboard(url);
            self.notify_info(self.l10n.text("worlds-link-copied"));
        }
    }

    pub(crate) fn launch_world(&mut self, world: &Record) {
        if let Some(url) = world.resrec_url() {
            open_external(url);
        }
    }

    pub(crate) fn launch_session(&mut self, session: &Session) {
        if let Some(url) = session.session_url() {
            open_external(url);
        }
    }

    pub(crate) fn open_world_web(&mut self, world: &Record) {
        let Some(owner) = world.owner_id.as_deref() else {
            return;
        };
        open_external(format!(
            "https://go.resonite.com/world/{owner}/{}",
            world.id
        ));
    }

    pub(crate) fn open_session_web(&mut self, session: &Session) {
        if let Some(id) = session.session_id.as_deref().filter(|id| !id.is_empty()) {
            open_external(format!("https://go.resonite.com/session/{id}"));
        }
    }

    fn load_demo_worlds(&mut self) {
        self.worlds = Arc::new(crate::demo::worlds());
        self.worlds_loading = false;
        self.worlds_has_more = false;
        if self.world_category.is_sessions() {
            self.sessions_list = crate::demo::sessions();
            self.sessions_revision = self.sessions_revision.wrapping_add(1);
        } else {
            self.sessions_list = crate::demo::sessions();
            self.sessions_revision = self.sessions_revision.wrapping_add(1);
        }
        let world_thumbs: Vec<String> = self
            .worlds
            .iter()
            .filter_map(|record| record.thumbnail_url())
            .collect();
        for url in world_thumbs {
            self.ensure_asset_image(&url);
        }
        let session_thumbs: Vec<String> = self
            .sessions_list
            .iter()
            .filter_map(|session| session.thumbnail())
            .collect();
        for url in session_thumbs {
            self.ensure_asset_image(&url);
        }
        if self.world_category.is_sessions() {
            if let Some(session) = self.visible_sessions().first().cloned() {
                self.open_session(session);
            }
        } else if let Some(record) = self.worlds.first().cloned() {
            self.open_world(record);
        }
    }

    pub(crate) fn inventory_view_records(&mut self) -> Arc<Vec<Record>> {
        let revision = self.inventory_revision;
        if let Some((search, cached_revision)) = &self.inventory_view_key
            && *cached_revision == revision
            && search == self.inventory_search.as_str()
        {
            return self.inventory_view_records.clone();
        }
        let query = self.inventory_search.trim().to_lowercase();
        {
            let mut records: Vec<Record> = self
                .inventory_records
                .iter()
                .filter(|record| {
                    query.is_empty()
                        || record.name.to_lowercase().contains(&query)
                        || record
                            .tags
                            .iter()
                            .any(|tag| tag.to_lowercase().contains(&query))
                })
                .cloned()
                .collect();
            records
                .sort_by_cached_key(|record| (!record.is_directory(), record.name.to_lowercase()));
            self.inventory_view_records = Arc::new(records);
            self.inventory_view_key = Some((self.inventory_search.clone(), revision));
        }
        self.inventory_view_records.clone()
    }

    pub(crate) fn open_personal_inventory(&mut self) {
        if self.demo {
            return;
        }
        self.inventory_owner = self.me_id.clone();
        self.inventory_owner_name = None;
        self.inventory_read_only = false;
        self.inventory_root_path = "Inventory".into();
        self.inventory_root_label = "Inventory".into();
        self.inventory_path = "Inventory".into();
        self.inventory_trail.clear();
        self.inventory_trail.push(self.inventory_root_location());
        self.inventory_selected = None;
        self.inventory_records.clear();
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_upload = None;
        self.load_inventory();
    }

    pub(crate) fn copy_inventory_selection(&mut self) {
        let Some(record) = self.inventory_selected.as_ref().and_then(|id| {
            self.inventory_records
                .iter()
                .find(|record| &record.id == id)
        }) else {
            return;
        };
        if let Some(url) = record.resrec_url() {
            self.copy_to_clipboard(url);
            self.notify_info(self.l10n.text("inventory-url-copied"));
        }
    }

    pub(crate) fn paste_inventory_link(&mut self, clipboard: Option<String>) {
        if self.inventory_read_only || self.demo {
            return;
        }
        let Some(text) = clipboard.map(|text| text.trim().to_string()) else {
            return;
        };
        if !text.starts_with("resrec:///") {
            return;
        }
        self.net.send(Command::PasteInventoryLink {
            path: self.inventory_path.clone(),
            uri: text,
        });
    }

    pub(crate) fn load_inventory(&mut self) {
        self.inventory_loading = true;
        self.inventory_error = None;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { owner, path });
        if !self.inventory_read_only {
            self.net.send(Command::RefreshStorage);
        }
    }

    pub(crate) fn refresh_inventory(&mut self) {
        self.load_inventory();
    }

    pub(crate) fn open_inventory_path(&mut self, path: String) {
        let path = if path.trim().is_empty() {
            "Inventory".to_string()
        } else {
            path.trim_matches('\\').to_string()
        };
        self.inventory_path = path;
        self.sync_inventory_trail();
        self.inventory_selected = None;
        self.inventory_records.clear();
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_loading = true;
        self.inventory_error = None;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { owner, path });
        if !self.inventory_read_only {
            self.net.send(Command::RefreshStorage);
        }
    }

    fn inventory_root_location(&self) -> InventoryLocation {
        InventoryLocation {
            label: self.inventory_root_label.clone(),
            owner: self.inventory_owner.clone(),
            owner_name: self.inventory_owner_name.clone(),
            root_path: self.inventory_root_path.clone(),
            root_label: self.inventory_root_label.clone(),
            read_only: self.inventory_read_only,
            path: self.inventory_root_path.clone(),
        }
    }

    fn inventory_relative_segments(&self) -> Vec<String> {
        let relative = self
            .inventory_path
            .strip_prefix(&self.inventory_root_path)
            .unwrap_or("")
            .trim_start_matches('\\');
        relative
            .split('\\')
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Keep `inventory_trail` in sync with the directory currently loaded.
    /// The trail is a single canonical breadcrumb chain (current directory
    /// included) that can cross link roots, so every navigation operation can
    /// truncate or extend it without duplicating roots.
    fn sync_inventory_trail(&mut self) {
        let root = self.inventory_root_location();
        let root_index = self.inventory_trail.iter().rposition(|location| {
            location.owner == root.owner
                && location.read_only == root.read_only
                && location.root_path == root.root_path
                && location.path == root.root_path
        });
        match root_index {
            Some(index) => {
                self.inventory_trail.truncate(index + 1);
                self.inventory_trail[index] = root;
            }
            None => self.inventory_trail.push(root),
        }
        let mut absolute = self.inventory_root_path.clone();
        for segment in self.inventory_relative_segments() {
            absolute = format!("{absolute}\\{segment}");
            self.inventory_trail.push(InventoryLocation {
                label: segment,
                owner: self.inventory_owner.clone(),
                owner_name: self.inventory_owner_name.clone(),
                root_path: self.inventory_root_path.clone(),
                root_label: self.inventory_root_label.clone(),
                read_only: self.inventory_read_only,
                path: absolute.clone(),
            });
        }
    }

    pub(crate) fn open_inventory_location(&mut self, index: usize) {
        if index + 1 >= self.inventory_trail.len() {
            return;
        }
        let Some(location) = self.inventory_trail.get(index).cloned() else {
            return;
        };
        self.inventory_trail.truncate(index + 1);
        self.inventory_owner = location.owner;
        self.inventory_owner_name = location.owner_name;
        self.inventory_root_path = location.root_path;
        self.inventory_root_label = location.root_label;
        self.inventory_read_only = location.read_only;
        self.inventory_path = location.path;
        self.inventory_records.clear();
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_selected = None;
        self.inventory_upload = None;
        self.load_inventory();
    }

    fn open_inventory_link(&mut self, record: &Record) {
        if self.demo {
            self.notify_info(self.l10n.text("inventory-demo-link"));
            return;
        }
        let Some(uri) = record.asset_uri.as_deref() else {
            self.notify_info(self.l10n.text("inventory-link-hint"));
            return;
        };
        let Some((owner, target)) = net::parse_resrec(uri) else {
            self.notify_info(self.l10n.text("inventory-link-hint"));
            return;
        };
        self.net.send(Command::OpenInventoryLink { owner, target });
        self.inventory_loading = true;
        self.inventory_error = None;
    }

    pub(crate) fn inventory_up(&mut self) {
        let Some(index) = self.inventory_trail.len().checked_sub(2) else {
            return;
        };
        self.open_inventory_location(index);
    }

    pub(crate) fn select_inventory(&mut self, id: String) {
        self.inventory_selected = Some(id.clone());
        if let Some(record) = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
        {
            if let Some(url) = record.thumbnail_url() {
                self.ensure_asset_image(&url);
            }
        }
    }

    pub(crate) fn activate_inventory(&mut self, id: String) {
        let Some(record) = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
        else {
            return;
        };
        if record.is_directory() {
            let parent = record
                .path
                .clone()
                .unwrap_or_else(|| self.inventory_path.clone());
            let path = if parent.is_empty() {
                record.name.clone()
            } else {
                format!("{parent}\\{}", record.name)
            };
            self.open_inventory_path(path);
        } else if record.is_link() {
            self.open_inventory_link(&record);
        } else {
            self.select_inventory(id);
        }
    }

    pub(crate) fn set_inventory_view(&mut self, view: InventoryView) {
        self.inventory_view = view;
        self.prefs.inventory_view = Some(view.code().to_string());
        self.prefs.save();
    }

    pub(crate) fn start_new_folder(&mut self) {
        if self.inventory_read_only {
            return;
        }
        self.dialog = Dialog::NewFolder;
        self.folder_input.clear();
    }

    pub(crate) fn create_folder(&mut self) {
        if self.inventory_read_only {
            return;
        }
        let name = self.folder_input.trim().to_string();
        if name.is_empty() {
            return;
        }
        let path = self.inventory_path.clone();
        if self.demo {
            match crate::inventory::new_directory(&self.me_id, &path, &name) {
                Ok(record) => {
                    self.inventory_records.push(record);
                    self.inventory_revision = self.inventory_revision.wrapping_add(1);
                    self.dialog = Dialog::None;
                    self.notify_info(self.l10n.text("inventory-folder-created"));
                }
                Err(error) => self.notify_error(error),
            }
            return;
        }
        self.dialog = Dialog::None;
        self.net.send(Command::CreateFolder { path, name });
    }

    pub(crate) fn start_delete(&mut self, id: String) {
        if self.inventory_read_only {
            return;
        }
        let is_folder = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .is_some_and(Record::is_directory);
        self.dialog = Dialog::DeleteRecord { id };
        self.delete_confirm.clear();
        let _ = is_folder;
    }

    pub(crate) fn delete_inventory_record(&mut self, id: String) {
        if self.inventory_read_only {
            return;
        }
        if let Some(record) = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
        {
            if record.is_directory() {
                let typed = self.delete_confirm.trim().to_string();
                if !typed.eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION) {
                    return;
                }
            }
        }
        self.dialog = Dialog::None;
        if self.demo {
            self.inventory_records.retain(|record| record.id != id);
            self.inventory_revision = self.inventory_revision.wrapping_add(1);
            if self.inventory_selected.as_deref() == Some(id.as_str()) {
                self.inventory_selected = None;
            }
            self.notify_info(self.l10n.text("inventory-deleted"));
            return;
        }
        self.net.send(Command::DeleteRecord {
            path: self.inventory_path.clone(),
            id,
        });
    }

    pub(crate) fn pick_inventory_upload(&mut self) {
        if self.inventory_read_only {
            return;
        }
        if self.demo {
            self.notify_info(self.l10n.text("inventory-upload-demo"));
            return;
        }
        self.file_dialog_request = Some(FileDialogRequest::Upload);
    }

    pub(crate) fn download_inventory_record(&mut self, id: &str) {
        let Some(record) = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
        else {
            return;
        };
        let Some(uri) = record.download_uri() else {
            self.notify_error(self.l10n.text("inventory-no-download"));
            return;
        };
        let Some(url) = resonite_api::models::asset_url(&uri) else {
            self.notify_error(self.l10n.text("inventory-no-download"));
            return;
        };
        let name = record.download_name();
        self.file_dialog_request = Some(FileDialogRequest::Download { url, name });
    }

    fn asset_image_is_relevant(&self, url: &str) -> bool {
        self.page != Page::Discover
            || self
                .discover_items
                .iter()
                .any(|item| item.thumbnail.as_deref() == Some(url))
    }

    fn prune_asset_urls(&mut self, urls: &HashSet<String>) {
        for url in urls {
            self.asset_images.remove(url);
            self.asset_covers.remove(url);
            self.asset_contains.remove(url);
            self.asset_image_dims.remove(url);
        }
    }

    fn retry_asset_image(&mut self, url: String) {
        let attempts = self.asset_image_retries.entry(url.clone()).or_default();
        *attempts = attempts.saturating_add(1);
        if *attempts > 3 {
            tracing::debug!(%url, "asset image unavailable after retries");
            self.asset_image_retry_at.remove(&url);
            self.asset_image_failed.insert(url);
            return;
        }
        // 400 ms, 800 ms, 1600 ms. The retry gate is checked in
        // ensure_asset_image() so a render cannot start the request early.
        let delay = Duration::from_millis(400 * (1u64 << (*attempts - 1)));
        self.asset_image_retry_at
            .insert(url.clone(), std::time::Instant::now() + delay);
        self.spawn_event(delay, move || UiEvent::RetryAsset(url));
    }

    /// Drops decoded bitmaps from memory. They were written to the session
    /// cache as they were decoded, so the next render can load them back off
    /// the UI thread without a network request.
    pub(crate) fn evict_media_caches(&mut self) {
        self.asset_images.clear();
        self.asset_covers.clear();
        self.asset_contains.clear();
        self.asset_image_dims.clear();
        self.avatars.clear();
        self.reset_panorama_state();
    }

    pub(crate) fn evict_asset_caches(&mut self) {
        self.asset_images.clear();
        self.asset_covers.clear();
        self.asset_contains.clear();
        self.asset_image_dims.clear();
        self.reset_panorama_state();
    }

    pub(crate) fn suspend_media_caches(&mut self) {
        self.evict_media_caches();
    }

    pub(crate) fn ensure_asset_image(&mut self, url: &str) {
        if self.window_hidden
            || self.asset_images.contains_key(url)
            || self.asset_image_failed.contains(url)
            || self.asset_image_pending.contains(url)
        {
            return;
        }
        if let Some(at) = self.asset_image_retry_at.get(url) {
            if std::time::Instant::now() < *at {
                return;
            }
            self.asset_image_retry_at.remove(url);
        }
        // Each completion pushes a notify, which lets the next batch start.
        // Keeping the first screenful small avoids opening dozens of TLS
        // connections at once and losing a few thumbnails to transient errors.
        if self.asset_image_pending.len() >= ASSET_IMAGE_CONCURRENCY {
            return;
        }
        self.asset_image_pending.insert(url.to_string());
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        let cache = self.session_cache.clone();
        let store_path = self
            .store
            .as_ref()
            .and_then(|store| store.path())
            .map(PathBuf::from);
        let url = url.to_string();
        runtime.spawn(async move {
            let url_for_cache = url.clone();
            let cache_for_load = cache.clone();
            let store_for_load = store_path.clone();
            let cached = tokio::task::spawn_blocking(move || {
                crate::media::load_asset_cached(
                    &url_for_cache,
                    &cache_for_load,
                    store_for_load.as_deref(),
                )
            })
            .await
            .ok()
            .flatten();
            if let Some(entry) = cached {
                let _ = tx.send(UiEvent::AssetImage { url, entry }).await;
                return;
            }
            match crate::media::fetch_asset_image(&url).await {
                Some((bytes, format)) => {
                    let url_for_decode = url.clone();
                    let cache_for_decode = cache.clone();
                    let store_for_decode = store_path.clone();
                    let format = format.to_string();
                    let decoded = tokio::task::spawn_blocking(move || {
                        crate::media::decode_and_store_asset(
                            &url_for_decode,
                            &format,
                            &bytes,
                            &cache_for_decode,
                            store_for_decode.as_deref(),
                        )
                    })
                    .await
                    .ok()
                    .flatten();
                    match decoded {
                        Some(entry) => {
                            let _ = tx.send(UiEvent::AssetImage { url, entry }).await;
                        }
                        None => {
                            tracing::debug!(%url, "asset image could not be decoded");
                            let _ = tx.send(UiEvent::AssetImageFailed { url }).await;
                        }
                    }
                }
                None => {
                    let _ = tx.send(UiEvent::AssetImageFailed { url }).await;
                }
            }
        });
    }

    pub(crate) fn toggle_audio_message(&mut self, id: &str, body: &str) {
        if self.audio.playing.as_deref() == Some(id) {
            let command = if self.audio.paused {
                AudioCommand::Resume
            } else {
                AudioCommand::Pause
            };
            if self
                .audio
                .worker
                .as_ref()
                .is_some_and(|worker| worker.send(command).is_ok())
            {
                self.audio.paused = !self.audio.paused;
            }
            return;
        }
        if self.audio.loading.as_deref() == Some(id) {
            return;
        }
        let Some(record) = parse_record(body) else {
            self.notify_error(self.l10n.text("message-audio-unavailable"));
            return;
        };
        let Some(uri) = record.asset_uri else {
            self.notify_error(self.l10n.text("message-audio-unavailable"));
            return;
        };
        let Some(url) = resonite_api::models::asset_url(&uri) else {
            self.notify_error(self.l10n.text("message-audio-unavailable"));
            return;
        };
        self.audio.playing = None;
        self.audio.paused = false;
        self.audio.duration = None;
        self.audio.error = None;
        self.audio.error_id = None;
        if let Some(worker) = &self.audio.worker {
            let _ = worker.send(AudioCommand::Stop);
        }
        self.audio.loading = Some(id.to_string());
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        let cache = self.session_cache.clone();
        let id = id.to_string();
        runtime.spawn(async move {
            let url_for_cache = url.clone();
            let cache_for_load = cache.clone();
            let mut bytes =
                tokio::task::spawn_blocking(move || cache_for_load.read_audio(&url_for_cache))
                    .await
                    .ok()
                    .flatten();
            if bytes.is_none() {
                bytes = crate::media::fetch_audio(&url).await;
                if let Some(data) = bytes {
                    let url_for_cache = url.clone();
                    let cache_for_store = cache.clone();
                    bytes = tokio::task::spawn_blocking(move || {
                        cache_for_store.write_audio(&url_for_cache, &data);
                        data
                    })
                    .await
                    .ok();
                }
            }
            match bytes {
                Some(bytes) => {
                    let _ = tx.send(UiEvent::AudioReady { id, url, bytes }).await;
                }
                None => {
                    let _ = tx
                        .send(UiEvent::AudioFailed {
                            id,
                            error: "Audio could not be downloaded.".into(),
                        })
                        .await;
                }
            }
        });
    }

    fn ensure_audio_worker(&mut self) {
        if self.audio.worker.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ui_tx = self.ui_tx.clone();
        match std::thread::Builder::new()
            .name("resonitex-audio".into())
            .spawn(move || audio_worker_thread(rx, ui_tx))
        {
            Ok(_) => self.audio.worker = Some(tx),
            Err(error) => {
                tracing::warn!(%error, "could not start the audio worker");
                self.audio.error = Some(error.to_string());
            }
        }
    }

    pub(crate) fn login_field_error(&mut self, key: &str, field: LoginField) {
        self.login_error = Some(self.l10n.text(key));
        self.login_error_field = Some(field);
        self.login_focus = Some(field);
    }

    pub(crate) fn clear_login_error(&mut self) {
        self.login_error = None;
        self.login_error_field = None;
    }

    pub(crate) fn submit_login(&mut self) {
        if self.login_busy {
            return;
        }
        let username = self.username_input.trim().to_string();
        let password = self.password_input.to_string();
        let totp = self.show_totp.then(|| self.totp_input.trim().to_string());
        if username.is_empty() {
            self.login_field_error("login-error-username", LoginField::Username);
            return;
        }
        if password.is_empty() {
            self.login_field_error("login-error-password", LoginField::Password);
            return;
        }
        if self.show_totp && totp.as_deref().is_none_or(|code| code.is_empty()) {
            self.login_field_error("login-error-totp", LoginField::Totp);
            return;
        }
        self.login_busy = true;
        self.clear_login_error();
        self.login_focus = None;
        self.net.send(Command::Login {
            username,
            password,
            totp: totp.filter(|t| !t.is_empty()),
            machine_id: self.prefs.machine_id.clone(),
        });
    }

    fn end_note_edit(&mut self) {
        self.note_editing = false;
        self.note_edit_peer = None;
    }

    pub(crate) fn cancel_note_edit(&mut self) {
        self.end_note_edit();
        self.note_input.clear();
    }

    pub(crate) fn clear_person_editors(&mut self) {
        self.end_note_edit();
        self.tag_input.clear();
    }

    pub(crate) fn open_contact(&mut self, peer: String) {
        self.clear_person_editors();
        self.page_contact = Some(peer);
        self.set_page(Page::Contacts);
    }

    pub(crate) fn save_note(&mut self) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        if !self.note_editing || self.note_edit_peer.as_deref() != Some(peer.as_str()) {
            self.end_note_edit();
            return;
        }
        let text = self.note_input.trim().to_string();
        if let Some(store) = &self.store {
            if let Err(error) = store.set_meta_fields(&peer, Some(&text), None, None) {
                tracing::warn!(%error, "could not save note");
                let message = self.l10n.text("error-store-save");
                self.notify_error(message);
                return;
            }
        }
        if let Some(person) = self.people.get_mut(&peer) {
            person.meta.note = text;
        }
        self.people_revision = self.people_revision.wrapping_add(1);
        self.end_note_edit();
        self.notify_info(self.l10n.text("notice-note-saved"));
    }

    pub(crate) fn start_note_edit(&mut self) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        let note = self
            .people
            .get(&peer)
            .map(|p| p.meta.note.clone())
            .unwrap_or_default();
        self.note_input = note;
        self.note_edit_peer = Some(peer);
        self.note_editing = true;
    }

    pub(crate) fn add_tag(&mut self) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        let tag = self.tag_input.trim().to_string();
        if tag.is_empty() {
            return;
        }
        let Some(mut tags) = self
            .people
            .get(&peer)
            .map(|person| person.meta.tags.clone())
        else {
            self.tag_input.clear();
            return;
        };
        if tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
            self.tag_input.clear();
            return;
        }
        tags.push(tag);
        if let Some(store) = &self.store {
            if let Err(error) = store.set_meta_fields(&peer, None, Some(&tags), None) {
                tracing::warn!(%error, "could not add tag");
                let message = self.l10n.text("error-store-save");
                self.notify_error(message);
                return;
            }
        }
        if let Some(person) = self.people.get_mut(&peer) {
            person.meta.tags = tags;
        }
        self.people_revision = self.people_revision.wrapping_add(1);
        self.tag_input.clear();
    }

    pub(crate) fn remove_tag(&mut self, peer: &str, tag: &str) {
        let Some(mut tags) = self.people.get(peer).map(|person| person.meta.tags.clone()) else {
            return;
        };
        tags.retain(|t| t != tag);
        if let Some(store) = &self.store {
            if let Err(error) = store.set_meta_fields(peer, None, Some(&tags), None) {
                tracing::warn!(%error, "could not remove tag");
                let message = self.l10n.text("error-store-save");
                self.notify_error(message);
                return;
            }
        }
        if let Some(person) = self.people.get_mut(peer) {
            person.meta.tags = tags;
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    pub(crate) fn toggle_pin(&mut self, peer: &str) {
        let Some(pinned) = self.people.get(peer).map(|person| !person.meta.pinned) else {
            self.refresh_threads();
            return;
        };
        if let Some(store) = &self.store {
            if let Err(error) = store.set_meta_fields(peer, None, None, Some(pinned)) {
                tracing::warn!(%error, "could not toggle pinned contact");
                let message = self.l10n.text("error-store-save");
                self.notify_error(message);
                return;
            }
        }
        if let Some(person) = self.people.get_mut(peer) {
            person.meta.pinned = pinned;
        }
        self.people_revision = self.people_revision.wrapping_add(1);
        self.refresh_threads();
    }

    pub(crate) fn contact_action(&mut self, peer: &str, action: ContactAction) {
        let username = self
            .people
            .get(peer)
            .map(|p| p.username.clone())
            .unwrap_or_else(|| peer.to_string());
        if self.demo {
            if action == ContactAction::Block {
                if let Some(contact) = self.contacts.iter_mut().find(|c| c.id == peer) {
                    contact.contact_status = ContactStatus::Blocked;
                    contact.is_accepted = false;
                }
                if let Some(person) = self.people.get_mut(peer) {
                    person.contact = self.contacts.iter().find(|c| c.id == peer).cloned();
                }
                self.people_revision = self.people_revision.wrapping_add(1);
                self.notify_info(
                    self.l10n
                        .text_with("notice-blocked", &[("name", username.as_str())]),
                );
                return;
            }
        }
        self.net.send(Command::ContactAction {
            peer_id: peer.to_string(),
            username: username.clone(),
            action,
        });
        let text = match action {
            ContactAction::Add => self
                .l10n
                .text_with("notice-contact-request", &[("name", username.as_str())]),
            ContactAction::Accept => self
                .l10n
                .text_with("notice-accepted", &[("name", username.as_str())]),
            ContactAction::Ignore => self.l10n.text("notice-request-ignored"),
            ContactAction::Remove => self
                .l10n
                .text_with("notice-removed", &[("name", username.as_str())]),
            ContactAction::Block => self
                .l10n
                .text_with("notice-blocked", &[("name", username.as_str())]),
        };
        self.notify_info(text);
        self.dialog = Dialog::None;
    }

    pub(crate) fn open_add_contact(&mut self) {
        self.dialog = Dialog::AddContact;
        self.add_results.clear();
        self.add_busy = false;
        self.add_search.clear();
    }

    pub(crate) fn queue_add_search(&mut self) {
        let query = self.add_search.trim().to_string();
        if query.is_empty() {
            self.add_results.clear();
            return;
        }
        self.add_busy = true;
        self.add_seq += 1;
        let seq = self.add_seq;
        self.spawn_event(Duration::from_millis(320), move || UiEvent::AddSearch {
            seq,
            query,
        });
    }

    fn request_profile(&mut self, user_id: &str) {
        if self.profile_requested.insert(user_id.to_string()) {
            self.net.send(Command::SearchUsers {
                query: user_id.to_string(),
            });
        }
    }

    pub(crate) fn ensure_person_avatar(&mut self, person: &Person) {
        if let Some(url) = person.icon_url.as_deref() {
            self.ensure_avatar(&person.id, url);
        }
    }

    pub(crate) fn ensure_person_avatar_by_id(&mut self, user_id: &str) {
        let url = self
            .people
            .get(user_id)
            .and_then(|person| person.icon_url.clone());
        if let Some(url) = url {
            self.ensure_avatar(user_id, &url);
        }
    }

    pub(crate) fn ensure_avatar(&mut self, user_id: &str, url: &str) {
        if self.window_hidden
            || self.avatars.contains_key(user_id)
            || self.avatar_pending.contains(user_id)
            || self.avatar_failed.contains(&format!("{user_id}\0{url}"))
            || self.avatar_pending.len() >= AVATAR_CONCURRENCY
        {
            return;
        }
        self.avatar_pending.insert(user_id.to_string());
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        let cache = self.session_cache.clone();
        let store_path = self
            .store
            .as_ref()
            .and_then(|store| store.path())
            .map(PathBuf::from);
        let user_id = user_id.to_string();
        let url = url.to_string();
        runtime.spawn(async move {
            let user_for_cache = user_id.clone();
            let url_for_cache = url.clone();
            let cache_for_load = cache.clone();
            let store_for_load = store_path.clone();
            let cached = tokio::task::spawn_blocking(move || {
                crate::media::load_avatar_cached(
                    &user_for_cache,
                    &url_for_cache,
                    &cache_for_load,
                    store_for_load.as_deref(),
                )
            })
            .await
            .ok()
            .flatten();
            if let Some(image) = cached {
                let _ = tx
                    .send(UiEvent::Avatar {
                        user_id,
                        url,
                        image: Some(image),
                    })
                    .await;
                return;
            }
            match crate::media::fetch_avatar_image(&url).await {
                Some((bytes, format)) => {
                    let user_for_decode = user_id.clone();
                    let url_for_decode = url.clone();
                    let cache_for_decode = cache.clone();
                    let store_for_decode = store_path.clone();
                    let format = format.to_string();
                    let decoded = tokio::task::spawn_blocking(move || {
                        crate::media::decode_and_store_avatar(
                            &user_for_decode,
                            &url_for_decode,
                            &format,
                            &bytes,
                            &cache_for_decode,
                            store_for_decode.as_deref(),
                        )
                    })
                    .await
                    .ok()
                    .flatten();
                    let _ = tx
                        .send(UiEvent::Avatar {
                            user_id,
                            url,
                            image: decoded,
                        })
                        .await;
                }
                None => {
                    let _ = tx
                        .send(UiEvent::Avatar {
                            user_id,
                            url,
                            image: None,
                        })
                        .await;
                }
            }
        });
    }

    /// Ask for a contact's profile if we have never seen it.
    pub(crate) fn maybe_fetch_profile(&mut self, user_id: &str) {
        // Contacts carry profile data but not the account registration date;
        // ask `/users/{id}` lazily when the details panel is opened.
        let missing = self
            .people
            .get(user_id)
            .map(|p| p.registered_at.is_none() || (p.contact.is_none() && p.username == user_id))
            .unwrap_or(true);
        if missing {
            self.request_profile(user_id);
        }
    }

    pub(crate) fn refresh_contacts(&mut self) {
        self.net.send(Command::RefreshContacts);
        self.notify_info(self.l10n.text("notice-refreshing"));
    }

    pub(crate) fn active_person_id(&self) -> Option<String> {
        match self.page {
            Page::Chats => self.selected_peer.clone(),
            Page::Contacts => self.page_contact.clone(),
            _ => self.selected_peer.clone(),
        }
    }

    pub(crate) fn me_person(&self) -> Option<Person> {
        self.me.as_ref().map(|user| Person {
            id: user.id.clone(),
            username: user.username.clone(),
            display_name: user.display_name().to_string(),
            icon_url: user.profile.as_ref().and_then(|p| p.icon_asset_url()),
            registered_at: user.registration_date,
            contact: None,
            meta: ContactMeta::default(),
            presence: Some(PresenceView {
                status: self.online_status,
                online: matches!(self.conn, ConnState::Connected | ConnState::Demo)
                    && self.online_status.is_online(),
                session_type: SessionType::Unknown,
                session: None,
                app_version: None,
            }),
        })
    }

    pub(crate) fn selected_person(&self) -> Option<&Person> {
        self.selected_peer
            .as_ref()
            .and_then(|id| self.people.get(id))
    }

    pub(crate) fn unread_total(&self) -> u32 {
        self.threads.iter().map(|t| t.unread).sum()
    }

    pub(crate) fn online_contacts(&self) -> usize {
        self.people
            .values()
            .filter(|p| p.is_friend() && p.online())
            .count()
    }

    fn log_session_event(&mut self, key: &str, session: &Session) {
        let Some((friend_id, friend_name)) = session.session_users.iter().find_map(|user| {
            let id = user.user_id.as_deref()?;
            let person = self.people.get(id)?;
            if !person.is_friend() {
                return None;
            }
            Some((
                id.to_string(),
                crate::ui::rtf::plain_text(&person.display_name),
            ))
        }) else {
            return;
        };
        let session_name = crate::ui::rtf::plain_text(session.name());
        self.log_event(
            "presence",
            Some(&friend_id),
            key,
            &[("name", friend_name), ("session", session_name)],
        );
    }

    fn log_event(&mut self, kind: &str, user_id: Option<&str>, key: &str, args: &[(&str, String)]) {
        let pairs: Vec<(&str, &str)> = args
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let detail = self.l10n.text_with(key, &pairs);
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        let json = serde_json::to_string(&map).ok();
        if let Some(store) = &self.store {
            store.log_event(kind, user_id, &detail, Some(key), json.as_deref());
            self.events = store.events(200);
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
    }

    pub(crate) fn set_activity_tab(&mut self, tab: ActivityTab) {
        self.activity_tab = tab;
        self.prefs.activity_tab = Some(tab.code().to_string());
        self.prefs.save();
        if tab == ActivityTab::Events && self.community_events.is_empty() {
            self.load_community_events();
        }
    }

    pub(crate) fn load_community_events(&mut self) {
        if self.demo {
            self.community_events = Arc::new(crate::demo::community_events());
            self.community_events_loading = false;
            self.community_events_error = None;
            return;
        }
        if self.community_events_loading {
            return;
        }
        self.community_events_loading = true;
        self.community_events_error = None;
        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            let result = crate::events::fetch().await;
            let _ = tx.send(UiEvent::Events(result)).await;
        });
    }

    pub(crate) fn toggle_event_favorite(&mut self, id: String) {
        if let Some(index) = self
            .prefs
            .event_favorites
            .iter()
            .position(|item| item == &id)
        {
            self.prefs.event_favorites.remove(index);
        } else {
            self.prefs.event_favorites.push(id);
        }
        self.prefs.save();
    }

    pub(crate) fn refresh_events(&mut self) {
        if let Some(store) = &self.store {
            self.events = store.events(200);
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
    }

    pub(crate) fn ensure_contact_selection(&mut self) {
        if self.page != Page::Contacts || self.page_contact.is_some() {
            return;
        }
        self.clear_person_editors();
        let mut people: Vec<Person> = self
            .people
            .values()
            .filter(|p| p.contact.is_some())
            .cloned()
            .collect();
        people.sort_by(|a, b| {
            b.meta
                .pinned
                .cmp(&a.meta.pinned)
                .then_with(|| b.online().cmp(&a.online()))
                .then_with(|| {
                    crate::ui::rtf::plain_text(&a.display_name)
                        .to_lowercase()
                        .cmp(&crate::ui::rtf::plain_text(&b.display_name).to_lowercase())
                })
        });
        self.page_contact = people.first().map(|p| p.id.clone());
    }

    pub(crate) fn refresh_current_page(&mut self) {
        match self.page {
            Page::Chats => {
                self.refresh_contacts();
                if self.selected_peer.is_some() {
                    if let Some(peer) = self.selected_peer.clone() {
                        self.fetched_threads.remove(&peer);
                    }
                    self.reload_thread();
                }
            }
            Page::Worlds => self.reload_worlds(),
            Page::Discover => self.reload_discover(),
            Page::Mods => self.reload_mods(true),
            Page::Status => self.load_server_status(),
            Page::Inventory => self.refresh_inventory(),
            Page::Contacts => self.refresh_contacts(),
            Page::Activity => {
                self.refresh_events();
                if self.activity_tab == ActivityTab::Events {
                    self.load_community_events();
                }
            }
            Page::Settings => {
                if self.settings_tab == SettingsTab::Game {
                    self.refresh_game_info();
                } else {
                }
            }
        }
    }

    pub(crate) fn set_page(&mut self, page: Page) {
        if self.page == Page::Settings && page != Page::Settings {
            self.flush_game_options();
        }
        if self.page != page {
            self.clear_person_editors();
            self.evict_media_caches();
        }
        self.page = page;
        if page == Page::Contacts {
            self.ensure_contact_selection();
        } else if page == Page::Chats {
            if self.mark_selected_read() {
                self.refresh_threads();
            }
        }
        self.user_menu_open = false;
        self.prefs.last_page = Some(
            match page {
                Page::Chats => "chats",
                Page::Worlds => "worlds",
                Page::Discover => "discover",
                Page::Mods => "mods",
                Page::Status => "status",
                Page::Inventory => "inventory",
                Page::Contacts => "contacts",
                Page::Activity => "activity",
                Page::Settings => "settings",
            }
            .into(),
        );
        self.prefs.save();
        if page == Page::Activity {
            self.refresh_events();
            if self.activity_tab == ActivityTab::Events && self.community_events.is_empty() {
                self.load_community_events();
            }
        }
        if page == Page::Inventory && !self.demo {
            self.load_inventory();
        }
        if page == Page::Worlds && self.worlds.is_empty() && !self.worlds_loading {
            self.reload_worlds();
        }
        if page == Page::Discover && self.discover_items.is_empty() && !self.discover_loading {
            self.reload_discover();
        }
        if page == Page::Status && self.status_data.is_none() && !self.status_loading {
            self.load_server_status();
        }
        if page == Page::Mods {
            self.mods_path_cache = None;
            if !self.mods_loaded && !self.mods_loading && !self.mods_discovering {
                if self.demo {
                    self.load_demo_mods();
                } else {
                    self.reload_mods(false);
                }
            }
        }
    }

    pub(crate) fn set_close_action(&mut self, action: CloseAction) {
        let tray_available = self.tray.is_some();
        if action == CloseAction::Tray && !tray_available {
            self.notify_error(self.l10n.text("tray-unavailable"));
            return;
        }
        self.prefs.close_action = action;
        self.prefs.save();
    }

    pub(crate) fn set_window_frame(&mut self, frame: crate::prefs::WindowFrame) {
        self.prefs.window_frame = Some(frame.code().to_string());
        self.prefs.save();
    }

    pub(crate) fn set_friend_online_threshold(&mut self, threshold: FriendOnlineThreshold) {
        self.prefs.friend_online_threshold = Some(threshold.code().to_string());
        self.prefs.save();
    }

    pub(crate) fn online_friend_count(&self) -> usize {
        let threshold = self.prefs.friend_online_threshold();
        self.people
            .values()
            .filter(|person| {
                person.is_friend()
                    && person.presence.as_ref().is_some_and(|presence| {
                        presence.online && threshold.includes(presence.status)
                    })
            })
            .count()
    }

    pub(crate) fn toggle_sidebar(&mut self) {
        self.sidebar_expanded = !self.sidebar_expanded;
        self.prefs.sidebar_expanded = Some(self.sidebar_expanded);
        self.prefs.save();
    }

    pub(crate) fn sidebar_width(&self) -> f32 {
        if self.sidebar_expanded { 184.0 } else { 52.0 }
    }

    pub(crate) fn set_settings_tab(&mut self, tab: SettingsTab) {
        if self.settings_tab == SettingsTab::Game && tab != SettingsTab::Game {
            self.flush_game_options();
        }
        self.settings_tab = tab;
        self.prefs.settings_tab = Some(tab.code().to_string());
        self.prefs.save();
        if tab == SettingsTab::Game {
            self.refresh_game_info();
        }
        if tab == SettingsTab::Appearance {
            self.refresh_theme_choices();
        }
    }

    pub(crate) fn set_online_status(&mut self, status: OnlineStatus) {
        self.online_status = status;
        self.prefs.online_status = Some(status.code().to_string());
        self.prefs.save();
        self.net.send(Command::SetOnlineStatus(status));
        self.user_menu_open = false;
    }

    pub(crate) fn check_updates(&mut self) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.error = None;

        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            let result = crate::update::check().await;
            let _ = tx.send(UiEvent::UpdateCheck(result)).await;
        });
    }

    pub(crate) fn set_auto_check_updates(&mut self, enabled: bool) {
        self.prefs.check_updates_on_startup = Some(enabled);
        self.prefs.save();
    }

    pub(crate) fn set_discover_source(&mut self, source: DiscoverSource) {
        if self.discover_source == source {
            return;
        }
        self.discover_source = source;
        self.reload_discover();
    }

    pub(crate) fn set_discover_category(&mut self, category: DiscoverCategory) {
        if self.discover_category == category {
            return;
        }
        self.discover_category = category;
        self.reload_discover();
    }

    pub(crate) fn run_discover_search(&mut self) {
        self.reload_discover();
    }

    pub(crate) fn reload_discover(&mut self) {
        if self.page == Page::Discover {
            let previous: HashSet<String> = self
                .discover_items
                .iter()
                .filter_map(|item| item.thumbnail.clone())
                .collect();
            self.prune_asset_urls(&previous);
        }
        self.asset_image_failed.clear();
        self.asset_image_retries.clear();
        self.asset_image_retry_at.clear();
        let query = self.discover_search.trim().to_string();
        self.discover_query = query.clone();
        self.discover_selected = None;
        self.discover_error = None;
        Arc::make_mut(&mut self.discover_items).clear();

        if self.demo {
            let mut items = crate::discover::demo_items(self.l10n.language());
            items.retain(|item| match self.discover_source {
                DiscoverSource::All => true,
                DiscoverSource::UniPocket => item.source_unipocket,
                DiscoverSource::ResDex => item.source_resdex,
            });
            if self.discover_category != DiscoverCategory::All {
                items.retain(|item| item.category() == self.discover_category);
            }
            self.discover_items = Arc::new(items);
            self.discover_loading = false;
            if self.page == Page::Discover {
                let items = self.discover_items.clone();
                for item in items.iter() {
                    if let Some(url) = item.thumbnail.as_deref() {
                        self.ensure_asset_image(url);
                    }
                }
            }
            return;
        }

        self.discover_seq += 1;
        let seq = self.discover_seq;
        let source = self.discover_source;
        let category = self.discover_category;
        let language = self.l10n.language();
        let tx = self.ui_tx.clone();
        self.discover_loading = true;
        self.runtime.spawn(async move {
            let result = crate::discover::load(query, source, category, language).await;
            let _ = tx.send(UiEvent::Discover { seq, result }).await;
        });
    }

    pub(crate) fn select_discover(&mut self, key: String) {
        let items = self.discover_items.clone();
        let Some(item) = items.iter().find(|item| item.matches_key(&key)) else {
            return;
        };
        if let Some(url) = item.thumbnail.as_deref() {
            self.ensure_asset_image(url);
        }
        self.discover_selected = Some(key);
    }

    pub(crate) fn close_discover(&mut self) {
        self.discover_selected = None;
    }

    pub(crate) fn copy_discover_record(&mut self) {
        let Some(uri) = self
            .discover_selected
            .as_deref()
            .and_then(|key| {
                self.discover_items
                    .iter()
                    .find(|item| item.matches_key(key))
            })
            .and_then(DiscoverItem::record_uri)
        else {
            return;
        };
        self.copy_to_clipboard(uri);
        self.notify_info(self.l10n.text("discover-copied-record"));
    }

    pub(crate) fn open_discover_page(&mut self) {
        let Some(item) = self.discover_selected.as_deref().and_then(|key| {
            self.discover_items
                .iter()
                .find(|item| item.matches_key(key))
        }) else {
            return;
        };
        let Some(item_id) = item.item_id.as_deref() else {
            return;
        };
        let locale = match self.l10n.language() {
            Language::Ja => "ja",
            Language::En | Language::Zh => "en",
        };
        open_external(format!("https://uni-pocket.com/{locale}/items/{item_id}"));
    }

    pub(crate) fn set_appearance(&mut self, appearance: Option<&str>) {
        self.prefs.appearance = appearance.map(str::to_string);
        self.prefs.save();
    }

    pub(crate) fn set_accent(&mut self, accent: theme::Accent) {
        theme::set_accent(accent);
        self.prefs.accent = Some(accent.code().to_string());
        self.prefs.save();
        crate::tray::set_accent(self.tray.as_ref());
    }

    pub(crate) fn set_theme(&mut self, id: &str) {
        if theme::set_theme(id) {
            self.prefs.theme = Some(id.to_string());
            self.prefs.save();
            crate::tray::set_accent(self.tray.as_ref());
        } else {
            self.prefs.theme = None;
            if let Err(error) = self.prefs.try_save() {
                tracing::warn!(%error, "could not save preferences after theme fallback");
            }
            self.rebuild_theme_choices();
            self.applied_theme_key = None;
            self.notify_error(self.l10n.text("appearance-palette-fallback"));
            crate::tray::set_accent(self.tray.as_ref());
        }
    }

    fn rebuild_theme_choices(&mut self) {
        let choices = theme::available_theme_choices();
        self.theme_options = choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.name.clone()))
            .collect();
        self.theme_choices = choices;
    }

    pub(crate) fn refresh_theme_choices(&mut self) {
        let choices = theme::available_theme_choices();
        let active = theme::active_theme_id();
        let requested = self.prefs.theme_id().to_string();
        let active_missing = !choices.iter().any(|choice| choice.id == active);
        let requested_missing = !choices.iter().any(|choice| choice.id == requested);
        if active_missing || requested_missing {
            theme::set_theme("flexoki");
            if self.prefs.theme.is_some() {
                self.prefs.theme = None;
                if let Err(error) = self.prefs.try_save() {
                    tracing::warn!(%error, "could not save preferences after theme fallback");
                }
            }
            self.notify_error(self.l10n.text("appearance-palette-fallback"));
            crate::tray::set_accent(self.tray.as_ref());
        } else {
            theme::set_theme(&active);
        }
        self.theme_options = choices
            .iter()
            .map(|choice| (choice.id.clone(), choice.name.clone()))
            .collect();
        self.theme_choices = choices;
        self.applied_theme_key = None;
    }

    pub(crate) fn set_window_opacity(&mut self, opacity: f32) {
        self.prefs.window_opacity = Some(opacity.clamp(0.0, 1.0));
        self.window_opacity_dirty = true;
    }

    pub(crate) fn set_panel_opacity(&mut self, opacity: f32) {
        self.prefs.panel_opacity = Some(opacity.clamp(0.0, 1.0));
        self.panel_opacity_dirty = true;
    }

    pub(crate) fn refresh_game_info(&mut self) {
        if self.game_save.dirty {
            self.flush_game_options();
        }
        self.game.refresh();
        self.mods_path_cache = None;
        let fallback = self.l10n.text("game-path-placeholder");
        let data = self
            .game
            .data_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| fallback.clone());
        let cache = self
            .game
            .cache_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| fallback.clone());
        let logs = self
            .game
            .logs_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or(fallback);
        let _ = (data, cache, logs);
        self.invalidate_game_derived();
    }

    pub(crate) fn invalidate_game_derived(&mut self) {
        self.rml_installed_cache = None;
        self.game_command_cache = None;
    }

    pub(crate) fn mark_game_options_changed(&mut self) {
        self.invalidate_game_derived();
        self.game_save.mark(Instant::now());
    }

    pub(crate) fn pending_game_save(&self) -> Option<Instant> {
        if self.game_save.dirty {
            self.game_save.due
        } else {
            None
        }
    }

    pub(crate) fn game_options(&mut self) -> crate::game::LaunchOptions {
        let mut options = self.game_launch.clone();
        options.data_path = self.game_data_path.trim().to_string();
        options.cache_path = self.game_cache_path.trim().to_string();
        options.logs_path = self.game_logs_path.trim().to_string();
        options.device = self.game_device.trim().to_string();
        options.join = self.game_join.trim().to_string();
        options.open = self.game_open.trim().to_string();
        options.cloud_profile = self.game_cloud_profile.trim().to_string();
        options.load_assembly = if self.rml_launch_enabled() {
            crate::mods::RML_LAUNCH_ASSEMBLY.to_string()
        } else {
            String::new()
        };
        options.extra = self.game_extra_args.trim().to_string();
        options
    }

    pub(crate) fn sync_game_options_into_prefs(&mut self) {
        self.game_launch = self.game_options();
        self.prefs.game_launch = self.game_launch.clone();
    }

    pub(crate) fn finish_game_save(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.game_save.succeeded(),
            Err(error) => {
                tracing::warn!(%error, "could not save game options");
                if self.game_save.failed() {
                    let text = self
                        .l10n
                        .text_with("game-save-failed", &[("error", error.as_str())]);
                    self.notify_error(text);
                }
            }
        }
    }

    pub(crate) fn flush_game_options_using<F>(&mut self, save: F)
    where
        F: FnOnce(&Prefs) -> Result<(), String>,
    {
        if !self.game_save.dirty {
            return;
        }
        self.sync_game_options_into_prefs();
        let result = save(&self.prefs);
        self.finish_game_save(result);
    }

    pub(crate) fn flush_game_options(&mut self) {
        self.flush_game_options_using(|prefs| prefs.try_save());
    }

    pub(crate) fn set_rml_launch(&mut self, enabled: bool) {
        self.prefs.mods_rml_launch = Some(enabled);
        self.mark_game_options_changed();
        self.flush_game_options();
    }

    pub(crate) fn game_command(&mut self) -> String {
        if let Some(cached) = &self.game_command_cache {
            return cached.clone();
        }
        let options = self.game_options();
        let command = self.game.launch_command(&options);
        self.game_command_cache = Some(command.clone());
        command
    }

    pub(crate) fn pick_game_folder(&mut self, field: crate::game::GamePathField) {
        self.file_dialog_request = Some(FileDialogRequest::GamePath { field });
    }

    pub(crate) fn open_game_migration_dialog(&mut self) {
        if self.game_migration.running {
            return;
        }
        if !self.game_migration_confirm {
            self.notify_error(self.l10n.text("game-migration-not-confirmed"));
            return;
        }
        if self.game.data_dir.is_none() || self.game.cache_dir.is_none() {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            return;
        }
        let options = self.game_options();
        if options.data_path.trim().is_empty() || options.cache_path.trim().is_empty() {
            self.notify_error(self.l10n.text("game-migration-needs-paths"));
            return;
        }
        self.game_migration_phrase.clear();
        self.dialog = Dialog::GameMigration;
    }

    pub(crate) fn confirm_game_migration(&mut self) {
        let phrase = self.l10n.text("game-migration-confirm-phrase");
        let typed = self.game_migration_phrase.trim().to_string();
        if typed != phrase {
            self.notify_error(self.l10n.text("game-migration-phrase-mismatch"));
            return;
        }
        self.game_migration_phrase.clear();
        self.dialog = Dialog::None;
        self.start_game_migration();
    }

    pub(crate) fn start_game_migration(&mut self) {
        if self.game_migration.running {
            return;
        }
        if !self.game_migration_confirm {
            self.notify_error(self.l10n.text("game-migration-not-confirmed"));
            return;
        }
        let Some(data_from) = self.game.data_dir.clone() else {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            return;
        };
        let Some(cache_from) = self.game.cache_dir.clone() else {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            return;
        };
        let options = self.game_options();
        let data_to = PathBuf::from(options.data_path.trim());
        let cache_to = PathBuf::from(options.cache_path.trim());
        if data_to.as_os_str().is_empty() || cache_to.as_os_str().is_empty() {
            self.notify_error(self.l10n.text("game-migration-needs-paths"));
            return;
        }
        if let Err(error) =
            crate::game::validate_migration(&data_from, &data_to, &cache_from, &cache_to)
        {
            self.notify_error(
                self.l10n
                    .text_with("game-migration-failed", &[("error", error.as_str())]),
            );
            return;
        }

        self.game_migration = GameMigration {
            running: true,
            label: String::new(),
            copied: 0,
            total: 0,
            error: None,
        };
        let tx = self.ui_tx.clone();
        let data_to_for_task = data_to.clone();
        let cache_to_for_task = cache_to.clone();
        std::thread::spawn(move || {
            let result = crate::game::migrate_directories(
                &data_from,
                &data_to_for_task,
                &cache_from,
                &cache_to_for_task,
                |progress| {
                    let _ = tx.send_blocking(UiEvent::GameMigrationProgress {
                        label: progress.label,
                        copied: progress.copied,
                        total: progress.total,
                    });
                },
            );
            let _ = tx.send_blocking(UiEvent::GameMigrationDone {
                result,
                data_to: data_to_for_task,
                cache_to: cache_to_for_task,
            });
        });
    }

    pub(crate) fn set_language(&mut self, choice: Option<Language>) {
        self.prefs.language = choice.map(|language| language.code().to_string());
        self.prefs.save();
        let language = choice.unwrap_or_else(Language::detect);
        self.l10n = Localizer::new(language);
        self.page_labels = None;
        crate::tray::set_labels(
            self.tray.as_ref(),
            &self.l10n.text("tray-show"),
            &self.l10n.text("tray-quit"),
        );
        self.refresh_threads();
        if self.page == Page::Discover {
            self.reload_discover();
        }
    }

    pub(crate) fn notify_info(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Info);
    }

    pub(crate) fn notify_error(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Error);
    }

    pub(crate) fn toggle_notification(&mut self, setting: NotificationSetting) {
        let current = setting.get(&self.prefs.notifications);
        setting.set(&mut self.prefs.notifications, !current);
        self.prefs.save();
    }

    pub(crate) fn test_notification(&mut self) {
        let summary = self.l10n.text("notifications-test-summary");
        let body = self.l10n.text("notifications-test-body");
        self.notifier.send_normal(summary, body);
    }

    /// Deliver a desktop notification when the category and focus policy allow
    /// it. `window_active` is captured by the caller from the current window.
    fn desktop_notify(
        &self,
        kind: NotificationKind,
        summary: impl Into<String>,
        body: impl Into<String>,
        window_active: bool,
    ) {
        if self.demo {
            return;
        }
        let prefs = &self.prefs.notifications;
        if !prefs.allows(kind) {
            return;
        }
        if prefs.only_when_unfocused && window_active {
            return;
        }
        let urgency = match kind {
            NotificationKind::FriendOnline
            | NotificationKind::FriendOffline
            | NotificationKind::FriendSession
            | NotificationKind::InventoryUpload
            | NotificationKind::InventoryDownload => notify_rust::Urgency::Low,
            _ => notify_rust::Urgency::Normal,
        };
        self.notifier.send(summary, body, urgency);
    }

    fn desktop_notify_message(
        &self,
        kind: NotificationKind,
        summary: impl Into<String>,
        body: impl Into<String>,
        peer_id: &str,
        window_active: bool,
    ) {
        if self.demo {
            return;
        }
        let prefs = &self.prefs.notifications;
        if !prefs.allows(kind) {
            return;
        }
        if prefs.only_when_unfocused && window_active {
            return;
        }
        let avatar = self
            .people
            .get(peer_id)
            .and_then(|person| person.icon_url.as_deref())
            .and_then(resonite_api::models::asset_url);
        self.notifier
            .send_message(summary, body, peer_id, avatar, notify_rust::Urgency::Normal);
    }

    fn person_for_notification(&self, id: &str) -> String {
        self.people
            .get(id)
            .map(|person| crate::ui::rtf::plain_text(&person.display_name))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| id.to_string())
    }

    fn message_notification_preview(&self, message: &Message) -> String {
        let preview = match message.message_type {
            MessageType::Text => message.text().unwrap_or_default().to_string(),
            MessageType::SessionInvite => match message.invite() {
                Some(invite) => match invite.name {
                    Some(name) if !name.trim().is_empty() => self.l10n.text_with(
                        "notifications-session-invite-body",
                        &[("name", name.as_str())],
                    ),
                    _ => self.l10n.text("notifications-session-invite-noname"),
                },
                None => self.l10n.text("notifications-session-invite-noname"),
            },
            MessageType::InviteRequest => self.l10n.text("notifications-join-request-body"),
            MessageType::Sound => self.l10n.text("preview-voice"),
            MessageType::Object => match message.content.as_str().and_then(parse_record) {
                Some(record) => self
                    .l10n
                    .text_with("preview-item-named", &[("name", record.name.as_str())]),
                None => self.l10n.text("preview-item"),
            },
            MessageType::CreditTransfer => self.l10n.text("preview-credit"),
            _ => self.l10n.text("preview-unsupported"),
        };
        notification_text(&preview, 160)
    }

    fn set_banner(&mut self, text: String, tone: BannerTone) {
        self.banner_seq += 1;
        self.banner = Some(Banner { text, tone });
        self.banner_deadline = Some(std::time::Instant::now() + Duration::from_secs(4));
    }

    pub(crate) fn dismiss_banner(&mut self) {
        self.banner = None;
        self.banner_deadline = None;
        self.banner_seq += 1;
    }

    pub(crate) fn store_path_label(&self) -> String {
        if self.demo {
            return self.l10n.text("settings-demo-path");
        }
        user_db_path(&self.me_id).display().to_string()
    }

    pub(crate) fn clear_history(&mut self) {
        let store_path = self
            .store
            .as_ref()
            .and_then(|store| store.path().map(PathBuf::from));
        if let Some(store) = &self.store {
            if let Err(error) = store.clear_history() {
                tracing::warn!(%error, "could not clear store history");
                let message = self.l10n.text("error-store-clear");
                self.notify_error(message);
                return;
            }
        }
        self.thread_messages = Arc::new(ThreadMessages::default());
        self.events.clear();
        self.message_count = None;
        self.refresh_threads();
        self.notify_info(self.l10n.text("notice-history-cleared"));
        if let Some(path) = store_path {
            if self.demo {
                if let Err(error) = Store::compact_database(&path) {
                    tracing::warn!(%error, path = %path.display(), "store compaction failed");
                }
            } else {
                let runtime = self.runtime.clone();
                runtime.spawn(async move {
                    let log_path = path.clone();
                    match tokio::task::spawn_blocking(move || Store::compact_database(&path)).await
                    {
                        Ok(Ok(())) => {
                            tracing::debug!(path = %log_path.display(), "compacted store database")
                        }
                        Ok(Err(error)) => tracing::warn!(
                            %error,
                            path = %log_path.display(),
                            "store compaction failed"
                        ),
                        Err(error) => tracing::warn!(%error, "store compaction task failed"),
                    }
                });
            }
        }
    }

    pub(crate) fn logout_stored(&mut self) {
        self.prefs.clear_auth();
        self.net.send(Command::Logout);
        self.reset_data();
        self.store = None;
        self.screen = Screen::Login;
        self.conn = ConnState::Offline;
        self.login_busy = false;
        self.login_error = None;
        self.reset_login_form();
        self.page = Page::Chats;
    }

    fn reset_login_form(&mut self) {
        self.password_input.clear();
        self.totp_input.clear();
        self.show_totp = false;
        self.show_password = false;
        self.login_error = None;
        self.login_error_field = None;
        self.login_focus = Some(if self.username_input.trim().is_empty() {
            LoginField::Username
        } else {
            LoginField::Password
        });
    }
}

fn notification_text(raw: &str, limit: usize) -> String {
    let plain = crate::ui::rtf::plain_text(raw);
    let mut text = String::new();
    for word in plain.split_whitespace() {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word);
    }
    if text.chars().count() > limit {
        let mut short: String = text.chars().take(limit).collect();
        short.push('…');
        short
    } else {
        text
    }
}

pub(crate) fn parse_record(body: &str) -> Option<Record> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let record = value.get("record").cloned().unwrap_or(value);
    serde_json::from_value(record).ok()
}

struct AudioPlayback {
    _stream: rodio::MixerDeviceSink,
    player: rodio::Player,
}

fn open_playback(url: &str, bytes: Vec<u8>) -> Result<(AudioPlayback, Option<Duration>), String> {
    let stream =
        rodio::DeviceSinkBuilder::open_default_sink().map_err(|error| error.to_string())?;
    let player = rodio::Player::connect_new(&stream.mixer());
    let hint = resonite_api::models::extension_of(url).unwrap_or_else(|| "ogg".into());
    let len = bytes.len() as u64;
    let decoder = rodio::Decoder::builder()
        .with_data(std::io::Cursor::new(bytes))
        .with_byte_len(len)
        .with_hint(&hint)
        .build()
        .map_err(|error| error.to_string())?;
    let duration = rodio::Source::total_duration(&decoder);
    player.append(decoder);
    Ok((
        AudioPlayback {
            _stream: stream,
            player,
        },
        duration,
    ))
}

fn audio_worker_thread(rx: std::sync::mpsc::Receiver<AudioCommand>, tx: Sender<UiEvent>) {
    let mut active: Option<(String, AudioPlayback)> = None;
    loop {
        let command = if active.is_some() {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(command) => Some(command),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if active
                        .as_ref()
                        .is_some_and(|(_, playback)| playback.player.empty())
                    {
                        let (id, _) = active.take().expect("active playback");
                        let _ = tx.send_blocking(UiEvent::AudioEnded { id });
                    }
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        match command {
            Some(AudioCommand::Play { id, url, bytes }) => {
                active = None;
                match open_playback(&url, bytes) {
                    Ok((playback, duration)) => {
                        let _ = tx.send_blocking(UiEvent::AudioStarted {
                            id: id.clone(),
                            duration,
                        });
                        active = Some((id, playback));
                    }
                    Err(error) => {
                        let _ = tx.send_blocking(UiEvent::AudioFailed { id, error });
                    }
                }
            }
            Some(AudioCommand::Pause) => {
                if let Some((_, playback)) = active.as_ref() {
                    playback.player.pause();
                }
            }
            Some(AudioCommand::Resume) => {
                if let Some((_, playback)) = active.as_ref() {
                    playback.player.play();
                }
            }
            Some(AudioCommand::Stop) => active = None,
            None => {}
        }
    }
}

/// Opens a URL or folder without blocking the render thread (on Linux
/// `xdg-open` may wait on the desktop portal or D-Bus).
pub(crate) fn open_external(target: impl AsRef<std::ffi::OsStr> + Send + 'static) {
    let target = target.as_ref().to_os_string();
    let _ = std::thread::Builder::new()
        .name("resonitex-open".into())
        .spawn(move || {
            let _ = open::that(target);
        });
}

pub(crate) fn asset_hash_from_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("assets.resonite.com") {
        return None;
    }
    let hash = parsed.path().trim_start_matches('/').split('/').next()?;
    if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hash.to_string())
    } else {
        None
    }
}

async fn download_asset(url: &str, path: &std::path::Path) -> std::result::Result<(), String> {
    let hash = asset_hash_from_url(url).ok_or_else(|| "Invalid asset URL".to_string())?;
    let response = crate::media::image_client()
        .get(format!("https://assets.resonite.com/{hash}"))
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Asset download failed ({})", response.status()));
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    tokio::fs::write(path, bytes)
        .await
        .map_err(|error| error.to_string())
}

impl Root {
    fn login_error_text(&self, error: &ApiError) -> String {
        let raw = error.to_string().to_ascii_lowercase();
        if raw.contains("invalidcredentials") {
            self.l10n.text("login-error-invalid")
        } else if raw.contains("totprequired") {
            self.l10n.text("login-error-totp-required")
        } else if raw.contains("totpinvalid") || raw.contains("invalidtotp") {
            self.l10n.text("login-error-totp-invalid")
        } else if raw.contains("totp") || raw.contains("2fa") {
            self.l10n.text("login-error-totp")
        } else if matches!(error, ApiError::Api { status, .. } if *status == 401 || *status == 403)
        {
            self.l10n.text("login-error-rejected")
        } else if matches!(error, ApiError::Network(_)) {
            self.l10n.text("login-error-network")
        } else {
            self.error_text(error)
        }
    }

    fn error_text(&self, error: &ApiError) -> String {
        match error {
            ApiError::Network(detail) => {
                tracing::warn!(%detail, "could not reach the Resonite API");
                self.l10n.text("error-network")
            }
            ApiError::Decode(detail) => {
                tracing::warn!(%detail, "could not decode a Resonite response");
                self.l10n.text("error-decode")
            }
            ApiError::Api { status, body } => {
                let status = status.to_string();
                let body = body.trim();
                if body.is_empty() {
                    self.l10n
                        .text_with("error-http", &[("status", status.as_str())])
                } else {
                    self.l10n.text_with(
                        "error-http-body",
                        &[("status", status.as_str()), ("body", body)],
                    )
                }
            }
            ApiError::Hub(detail) => {
                tracing::warn!(%detail, "hub request failed");
                self.l10n.text("error-hub")
            }
            ApiError::Local(detail) => {
                tracing::warn!(%detail, "local inventory operation failed");
                detail.clone()
            }
            ApiError::NotSignedIn => self.l10n.text("error-not-signed-in"),
        }
    }
}

#[cfg(test)]
mod worlds_tests {
    use super::*;

    fn world(
        id: &str,
        name: &str,
        public: bool,
        listed: bool,
        modified: &str,
        tags: &[&str],
    ) -> Record {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": "U-me",
            "name": name,
            "recordType": "world",
            "tags": tags,
            "isPublic": public,
            "isListed": listed,
            "lastModificationTime": modified,
        }))
        .unwrap()
    }

    #[test]
    fn uploaded_worlds_include_unpublished_and_filter_by_name_or_tag() {
        let records = vec![
            world(
                "R-private",
                "Secret Build",
                false,
                false,
                "2026-01-02T00:00:00Z",
                &["wip"],
            ),
            world(
                "R-published",
                "Modern House",
                true,
                true,
                "2026-01-03T00:00:00Z",
                &["home"],
            ),
            world(
                "R-home",
                "My Home",
                true,
                false,
                "2026-01-01T00:00:00Z",
                &["cozy"],
            ),
        ];
        let all = filter_and_sort_my_worlds(records.clone(), "");
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].id, "R-published");
        assert_eq!(all[1].id, "R-private");
        assert!(all.iter().any(|record| record.id == "R-home"));
        assert!(
            all.iter()
                .any(|record| !record.is_public || !record.is_listed)
        );

        let by_name = filter_and_sort_my_worlds(records.clone(), "secret");
        assert_eq!(by_name.len(), 1);
        assert_eq!(by_name[0].id, "R-private");

        let by_tag = filter_and_sort_my_worlds(records, "COZY");
        assert_eq!(by_tag.len(), 1);
        assert_eq!(by_tag[0].id, "R-home");
    }
}

#[cfg(test)]
mod panorama_state_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    fn wait_until(root: &mut Root, done: impl Fn(&Root) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            root.drain_ui_events(None);
            if done(root) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for panorama frame"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn drag_displays_intermediate_frames_and_settles_without_spinning() {
        let (mut root, _runtime) = demo_root();
        let (width, height) = (64u32, 32u32);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                pixels[i] = (x * 255 / width) as u8;
                pixels[i + 1] = (y * 255 / height) as u8;
                pixels[i + 2] = 120;
                pixels[i + 3] = 255;
            }
        }
        let image = Bitmap::from_rgba(width, height, pixels).unwrap();
        root.panorama_generation = 7;
        root.panorama_url = Some("test://world".into());
        root.panorama_source = Some(Arc::new(
            crate::ui::panorama::Equirect::from_bitmap(&image).unwrap(),
        ));
        root.panorama_frame = Some(Bitmap::from_rgba(2, 1, vec![0u8; 8]).unwrap());
        root.panorama_source_pending = false;
        root.panorama_source_loading = false;
        root.panorama_render_inflight = false;
        root.panorama_render_dirty = false;
        root.panorama_last_render_at = None;

        root.panorama_drag_start(0.0, 0.0);
        root.panorama_drag_move(100.0, 0.0);
        // Move again while the first preview is in flight. The completed
        // intermediate frame must still be displayed before the next render.
        root.panorama_drag_move(200.0, 0.0);
        wait_until(&mut root, |root| {
            root.panorama_frame
                .as_ref()
                .is_some_and(|frame| frame.size() == (256, 138))
        });
        let first_preview = root.panorama_frame.clone().unwrap();
        wait_until(&mut root, |root| {
            root.panorama_frame.as_ref().is_some_and(|frame| {
                frame.size() == (256, 138) && frame.rgba() != first_preview.rgba()
            })
        });

        root.finish_panorama_drag();
        wait_until(&mut root, |root| {
            root.panorama_frame
                .as_ref()
                .is_some_and(|frame| frame.size() == (640, 345))
        });
        for _ in 0..5 {
            root.drain_ui_events(None);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!root.panorama_render_inflight);
        assert!(!root.panorama_render_dirty);
    }
}

#[cfg(test)]
mod inventory_navigation_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    fn labels(root: &Root) -> Vec<String> {
        root.inventory_trail
            .iter()
            .map(|location| location.label.clone())
            .collect()
    }

    fn link_event(root: &mut Root, owner: &str, path: &str, label: &str) {
        root.on_net(net::Event::InventoryLink {
            owner: owner.into(),
            owner_name: owner.into(),
            path: path.into(),
            label: label.into(),
        });
    }

    #[test]
    fn breadcrumb_does_not_duplicate_after_link_back_and_repeat() {
        let (mut root, _runtime) = demo_root();
        let me = root.me_id.clone();

        // Enter a shared folder (a directory in the current root), then follow
        // a hyperlink folder inside it.
        root.open_inventory_path("Inventory\\Shared".into());
        assert_eq!(labels(&root), vec!["Inventory", "Shared"]);

        link_event(
            &mut root,
            "U-Share",
            "Inventory\\LinkedTarget",
            "LinkedTarget",
        );
        assert_eq!(labels(&root), vec!["Inventory", "Shared", "LinkedTarget"]);
        assert_eq!(root.inventory_root_path, "Inventory\\LinkedTarget");
        assert_eq!(root.inventory_path, "Inventory\\LinkedTarget");

        // Step back one level via the Shared breadcrumb. This must restore the
        // directory inside the personal root without repeating "Inventory".
        root.open_inventory_location(1);
        assert_eq!(labels(&root), vec!["Inventory", "Shared"]);
        assert_eq!(root.inventory_root_path, "Inventory");
        assert_eq!(root.inventory_path, "Inventory\\Shared");
        assert_eq!(root.inventory_owner, me);

        // Repeating the link/back round trip must keep the breadcrumb stable.
        for _ in 0..6 {
            link_event(
                &mut root,
                "U-Share",
                "Inventory\\LinkedTarget",
                "LinkedTarget",
            );
            assert_eq!(labels(&root), vec!["Inventory", "Shared", "LinkedTarget"]);
            root.open_inventory_location(1);
            assert_eq!(labels(&root), vec!["Inventory", "Shared"]);
            assert_eq!(root.inventory_root_path, "Inventory");
            assert_eq!(root.inventory_path, "Inventory\\Shared");
        }
    }

    #[test]
    fn nested_link_roots_unwind_one_breadcrumb_at_a_time() {
        let (mut root, _runtime) = demo_root();

        link_event(&mut root, "U-Share", "Inventory\\SharedRoot", "SharedRoot");
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot"]);
        assert_eq!(root.inventory_root_path, "Inventory\\SharedRoot");
        assert!(root.inventory_read_only);

        link_event(&mut root, "U-Link", "Inventory\\LinkTarget", "LinkTarget");
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot", "LinkTarget"]);
        assert_eq!(root.inventory_root_path, "Inventory\\LinkTarget");

        // Going back once returns to the shared folder's root, restoring its
        // owner, root metadata and read-only state.
        root.inventory_up();
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot"]);
        assert_eq!(root.inventory_root_path, "Inventory\\SharedRoot");
        assert_eq!(root.inventory_owner, "U-Share");
        assert!(root.inventory_read_only);

        // Going back again returns to the personal inventory root.
        root.inventory_up();
        assert_eq!(labels(&root), vec!["Inventory"]);
        assert_eq!(root.inventory_path, "Inventory");
        assert_eq!(root.inventory_owner, "U-Demo");
        assert!(!root.inventory_read_only);

        // At the personal root there is nowhere further up.
        root.inventory_up();
        assert_eq!(labels(&root), vec!["Inventory"]);
    }

    #[test]
    fn directory_navigation_rewrites_only_relative_trail_entries() {
        let (mut root, _runtime) = demo_root();

        link_event(&mut root, "U-Share", "Inventory\\SharedRoot", "SharedRoot");
        root.open_inventory_path("Inventory\\SharedRoot\\Sub".into());
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot", "Sub"]);

        root.open_inventory_path("Inventory\\SharedRoot\\Sub\\Deep".into());
        assert_eq!(
            labels(&root),
            vec!["Inventory", "SharedRoot", "Sub", "Deep"]
        );

        // Clicking the Sub breadcrumb restores it and drops Deep.
        root.open_inventory_location(2);
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot", "Sub"]);
        assert_eq!(root.inventory_path, "Inventory\\SharedRoot\\Sub");
        assert_eq!(root.inventory_root_path, "Inventory\\SharedRoot");

        // Clicking the root breadcrumb returns to the link root.
        root.open_inventory_location(1);
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot"]);
        assert_eq!(root.inventory_path, "Inventory\\SharedRoot");
        assert_eq!(root.inventory_root_path, "Inventory\\SharedRoot");

        // Re-entering a subdirectory after truncation must not keep stale
        // deeper crumbs around, and repeating does not grow the trail.
        for _ in 0..4 {
            root.open_inventory_path("Inventory\\SharedRoot\\Sub".into());
            assert_eq!(labels(&root), vec!["Inventory", "SharedRoot", "Sub"]);
            root.open_inventory_location(1);
            assert_eq!(labels(&root), vec!["Inventory", "SharedRoot"]);
        }
    }

    #[test]
    fn link_to_current_location_does_not_duplicate_crumb() {
        let (mut root, _runtime) = demo_root();
        link_event(&mut root, "U-Share", "Inventory\\SharedRoot", "SharedRoot");
        link_event(&mut root, "U-Share", "Inventory\\SharedRoot", "SharedRoot");
        assert_eq!(labels(&root), vec!["Inventory", "SharedRoot"]);
    }
}
#[cfg(test)]
mod demo_isolation_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net: Net::offline(),
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    #[test]
    fn demo_community_events_load_without_spawning_a_fetch() {
        let (mut root, _runtime) = demo_root();
        root.load_community_events();
        assert!(!root.community_events_loading);
        assert!(root.community_events_error.is_none());
        assert!((3..=4).contains(&root.community_events.len()));
        assert!(
            root.community_events
                .iter()
                .all(|event| event.id.starts_with("demo-event-"))
        );
        assert!(
            root.community_events
                .iter()
                .all(|event| event.web_url().is_none() && event.image_url().is_none())
        );
    }

    #[test]
    fn demo_discover_has_no_remote_thumbnails_to_fetch() {
        let (mut root, _runtime) = demo_root();
        root.reload_discover();
        assert!(!root.discover_loading);
        assert!(!root.discover_items.is_empty());
        assert!(
            root.discover_items
                .iter()
                .all(|item| item.thumbnail.is_none())
        );
        assert!(root.asset_image_pending.is_empty());
    }
}

#[cfg(test)]
mod cpui_harness_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    fn demo_harness(
        setup: Setup,
        page: Page,
        tab: Option<SettingsTab>,
    ) -> (Harness<Root>, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root.start();
        root.page = page;
        if let Some(tab) = tab {
            root.settings_tab = tab;
        }
        (Harness::with(setup, root), runtime)
    }

    #[test]
    fn inventory_controls_and_search_are_accessible() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory, None);
        harness.app.inventory_selected = None;
        harness.frame();
        let search_label = harness.app.l10n.text("placeholder-inventory-search");
        let input = harness.get(Role::TextInput, &search_label);
        assert_eq!(input.name(), Some(search_label.as_str()));
        let refresh_label = harness.app.l10n.text("common-refresh");
        harness.get(Role::Button, &refresh_label);
        for button in harness.all(Role::Button) {
            assert!(
                button.name().is_some_and(|name| !name.is_empty()),
                "every icon-only button must carry an accessible name"
            );
        }
    }

    #[test]
    fn inventory_breadcrumb_is_native_navigation_and_clickable() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory, None);
        harness.app.inventory_selected = None;
        harness.app.open_inventory_path("Inventory\\Shared".into());
        harness.frame();
        harness.get(Role::Navigation, "Breadcrumb");
        assert!(
            harness
                .all(Role::Label)
                .iter()
                .any(|label| label.name() == Some("Shared"))
        );
        let inventory_links: Vec<_> = harness
            .all(Role::Link)
            .into_iter()
            .filter(|link| link.name() == Some("Inventory"))
            .collect();
        let breadcrumb = inventory_links
            .into_iter()
            .min_by(|a, b| a.rect().y.total_cmp(&b.rect().y))
            .expect("breadcrumb and sidebar both name the root");
        harness.click_at(breadcrumb.center());
        assert_eq!(harness.app.inventory_trail.len(), 1);
        assert_eq!(harness.app.inventory_path, "Inventory");
        assert_eq!(harness.app.inventory_trail[0].label, "Inventory");
    }

    #[test]
    fn settings_inputs_and_switches_carry_translated_labels() {
        let (harness, _runtime) = demo_harness(
            Setup::new().size(1160.0, 680.0),
            Page::Settings,
            Some(SettingsTab::Notifications),
        );
        let switch_label = harness.app.l10n.text("notifications-enabled-label");
        harness.get(Role::Switch, &switch_label);
        let (mut harness, _runtime) = demo_harness(
            Setup::new().size(1280.0, 1200.0),
            Page::Settings,
            Some(SettingsTab::Account),
        );
        let tagline_label = harness.app.l10n.text("profile-tagline");
        harness.get(Role::TextInput, &tagline_label);
        let bio_label = harness.app.l10n.text("profile-bio");
        harness.get(Role::MultilineTextInput, &bio_label);
        let _ = &mut harness;
    }

    #[test]
    fn narrow_window_with_motion_settles_without_breaking() {
        let (mut harness, _runtime) = demo_harness(
            Setup::new().size(1280.0, 720.0).motion(true),
            Page::Inventory,
            None,
        );
        harness.app.inventory_selected = None;
        harness.frame();
        harness.advance(Duration::from_millis(300));
        let refresh_label = harness.app.l10n.text("common-refresh");
        harness.get(Role::Button, &refresh_label);
    }
    #[test]
    fn every_page_renders_with_demo_data_and_named_controls() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 800.0), Page::Chats, None);
        for page in [
            Page::Chats,
            Page::Contacts,
            Page::Worlds,
            Page::Discover,
            Page::Inventory,
            Page::Mods,
            Page::Activity,
            Page::Status,
            Page::Settings,
        ] {
            harness.app.page = page;
            harness.frame();
            if page == Page::Inventory {
                harness.app.inventory_selected = None;
                harness.frame();
            }
            for button in harness.all(Role::Button) {
                assert!(
                    button.name().is_some_and(|name| !name.is_empty()),
                    "{page:?} shows an unnamed button"
                );
            }
        }
    }
    #[test]
    fn audio_error_is_shown_inline_and_not_reused_for_other_messages() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 1000.0), Page::Chats, None);
        harness.app.audio.error = Some("speaker unavailable".into());
        harness.app.audio.error_id = Some("MSG-demo-17".into());
        harness.frame();
        assert!(
            harness
                .all(Role::Label)
                .iter()
                .any(|label| label.name() == Some("speaker unavailable")),
            "the active sound message should show its inline error"
        );
        harness.app.audio.error_id = Some("MSG-demo-05".into());
        harness.frame();
        assert!(
            harness
                .all(Role::Label)
                .iter()
                .all(|label| label.name() != Some("speaker unavailable")),
            "a stale audio error must not leak into another message"
        );
    }

    #[test]
    fn toggle_audio_message_ignores_requests_while_the_same_clip_is_loading() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 1000.0), Page::Chats, None);
        harness.frame();
        let body = harness
            .app
            .thread_messages
            .messages
            .iter()
            .find(|message| message.id == "MSG-demo-17")
            .expect("demo sound message")
            .body
            .clone();
        harness.app.audio.loading = Some("MSG-demo-17".into());
        harness.app.audio.error = Some("existing error".into());
        harness.app.audio.error_id = Some("MSG-demo-05".into());
        harness.app.toggle_audio_message("MSG-demo-17", &body);
        assert_eq!(harness.app.audio.loading.as_deref(), Some("MSG-demo-17"));
        assert_eq!(harness.app.audio.error.as_deref(), Some("existing error"));
        assert_eq!(harness.app.audio.error_id.as_deref(), Some("MSG-demo-05"));
        assert!(harness.app.banner.is_none());
    }

    #[test]
    fn login_page_has_accessible_form_controls() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats, None);
        harness.app.screen = Screen::Login;
        harness.app.l10n = Localizer::new(Language::En);
        harness.frame();
        let username = harness.app.l10n.text("login-username");
        let password = harness.app.l10n.text("login-password");
        let submit = harness.app.l10n.text("login-submit");
        let reveal = harness.app.l10n.text("login-show-password");
        harness.get(Role::TextInput, &username);
        let focused = harness
            .focused()
            .and_then(|element| element.name().map(str::to_owned));
        assert_eq!(
            focused.as_deref(),
            Some(username.as_str()),
            "username should start focused"
        );
        harness.get(Role::PasswordInput, &password);
        harness.get(Role::Button, &submit);
        harness.get(Role::Button, &reveal);
        for button in harness.all(Role::Button) {
            assert!(
                button.name().is_some_and(|name| !name.is_empty()),
                "login page shows an unnamed button"
            );
        }
    }

    #[test]
    fn compact_inventory_unresolved_selection_falls_back_to_list_ui() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(820.0, 720.0), Page::Inventory, None);
        harness.app.inventory_selected = Some("R-missing".into());
        harness.app.inventory_error = Some("failed".into());
        harness.app.inventory_loading = false;
        harness.frame();
        let retry = harness.app.l10n.text("common-retry");
        harness.get(Role::Button, &retry);
        let search = harness.app.l10n.text("placeholder-inventory-search");
        harness.get(Role::TextInput, &search);
    }

    #[test]
    fn compact_discover_detail_requests_thumbnail() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(900.0, 700.0), Page::Discover, None);
        let url = "https://example.invalid/compact-detail.png".to_string();
        let item = DiscoverItem {
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            title: "Compact Detail".into(),
            thumbnail: Some(url.clone()),
            ..Default::default()
        };
        harness.app.discover_items = Arc::new(vec![item]);
        harness.app.discover_selected = Some("U-1/R-1".into());
        harness.app.asset_images.clear();
        harness.app.asset_covers.clear();
        harness.app.asset_contains.clear();
        harness.app.asset_image_dims.clear();
        harness.app.asset_image_pending.clear();
        harness.app.asset_image_failed.clear();
        harness.app.asset_image_retries.clear();
        harness.app.asset_image_retry_at.clear();
        harness.frame();
        assert!(
            harness.app.asset_image_pending.contains(&url)
                || harness.app.asset_images.contains_key(&url)
                || harness.app.asset_image_retries.contains_key(&url)
                || harness.app.asset_image_failed.contains(&url),
            "compact detail must request its thumbnail"
        );
    }

    #[test]
    fn unrecognized_mod_detail_has_no_primary_reinstall_action() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 800.0), Page::Mods, None);
        harness.app.demo = false;
        harness.app.mods_loaded = true;
        harness.app.mods_loading = false;
        harness.app.mods_error = None;
        let rmod =
            resonite_mod::Mod::new_unrecognized("LegacyShader.dll", "rml_mods", &"b".repeat(64));
        let id = rmod.id.clone();
        let mut map = resonite_mod::ModIndex::new();
        map.insert(id.clone(), rmod);
        harness.app.mods_map = map;
        harness.app.mods_revision = harness.app.mods_revision.wrapping_add(1);
        harness.app.mods_selected = Some(id);
        harness.app.mods_selected_version = None;
        harness.app.mods_operations.clear();
        harness.app.mods_view_cache = None;
        harness.app.mods_detail_cache = None;
        harness.app.mods_path_cache = None;
        let install = harness.app.l10n.text("mods-install");
        let reinstall = harness.app.l10n.text("mods-reinstall");
        let update = harness.app.l10n.text("mods-update");
        let uninstall = harness.app.l10n.text("mods-uninstall");
        harness.frame();
        assert!(
            harness.find(Role::Button, &install).is_none(),
            "unrecognized detail must not offer install"
        );
        assert!(
            harness.find(Role::Button, &reinstall).is_none(),
            "unrecognized detail must not offer reinstall"
        );
        assert!(
            harness.find(Role::Button, &update).is_none(),
            "unrecognized detail must not offer update"
        );
        assert!(
            harness
                .all(Role::Button)
                .iter()
                .any(|button| button.name() == Some(uninstall.as_str())),
            "unrecognized detail keeps uninstall"
        );
    }

    #[test]
    fn mods_path_warning_uses_cached_validity() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 800.0), Page::Mods, None);
        harness.app.demo = false;
        harness.app.mods_loaded = true;
        harness.app.mods_map = resonite_mod::ModIndex::new();
        harness.app.mods_view_cache = None;
        harness.app.mods_detail_cache = None;
        let missing = std::env::temp_dir().join("resonitex-missing-mods-path-test");
        let missing_text = missing.display().to_string();
        harness.app.prefs.mods_path = Some(missing_text.clone());
        harness.app.mods_path_cache = Some(ModsPathCache {
            effective: Some(missing.clone()),
            valid: true,
        });
        harness.frame();
        assert!(
            harness.all(Role::Alert).is_empty(),
            "a cached valid path must not be re-statted per frame"
        );
        harness.app.mods_path_cache = None;
        harness.frame();
        assert!(
            !harness.all(Role::Alert).is_empty(),
            "an invalid path must show the warning"
        );
        let title = harness.app.l10n.text("mods-path-invalid");
        assert!(
            harness
                .all(Role::Alert)
                .iter()
                .any(|alert| alert.name() == Some(title.as_str())),
            "warning should name the invalid path"
        );
    }
}

#[cfg(test)]
mod view_scope_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    fn person(id: &str, note: &str) -> Person {
        let mut person = Person::placeholder(id);
        person.meta.note = note.to_string();
        person
    }

    fn seed_contacts(root: &mut Root) {
        root.people.insert("U-A".into(), person("U-A", "note A"));
        root.people.insert("U-B".into(), person("U-B", "note B"));
        root.page = Page::Contacts;
        root.page_contact = Some("U-A".into());
        root.tag_input = "draft-tag".into();
        root.start_note_edit();
    }

    fn assert_editors_cleared(root: &Root) {
        assert!(!root.note_editing);
        assert_eq!(root.note_edit_peer, None);
        assert!(root.tag_input.is_empty());
    }

    fn assert_notes_untouched(root: &Root) {
        assert_eq!(root.people.get("U-A").unwrap().meta.note, "note A");
        assert_eq!(root.people.get("U-B").unwrap().meta.note, "note B");
        assert_eq!(root.store.as_ref().unwrap().contact_meta("U-B").note, "");
    }

    fn session(id: &str, owner: &str, record: &str) -> Session {
        serde_json::from_value(serde_json::json!({
            "sessionId": id,
            "name": id,
            "hostUserId": "U-host",
            "hostUsername": "Host",
            "hasEnded": false,
            "isValid": true,
            "correspondingWorldId": { "ownerId": owner, "recordId": record }
        }))
        .expect("session")
    }

    fn world(id: &str, owner: &str) -> Record {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": owner,
            "name": id,
            "recordType": "world"
        }))
        .expect("world")
    }

    #[test]
    fn open_contact_clears_editors_and_stale_save_does_not_write() {
        let (mut root, _runtime) = demo_root();
        seed_contacts(&mut root);
        assert!(root.note_editing);
        assert_eq!(root.note_edit_peer.as_deref(), Some("U-A"));
        assert_eq!(root.note_input, "note A");

        root.open_contact("U-B".into());
        assert_editors_cleared(&root);
        assert_eq!(root.page, Page::Contacts);
        assert_eq!(root.page_contact.as_deref(), Some("U-B"));

        root.note_input = "stale draft".into();
        root.save_note();
        assert_notes_untouched(&root);
    }

    #[test]
    fn set_page_away_and_open_contact_clears_editors() {
        let (mut root, _runtime) = demo_root();
        seed_contacts(&mut root);
        root.set_page(Page::Activity);
        assert_editors_cleared(&root);
        root.open_contact("U-B".into());
        assert_editors_cleared(&root);
        assert_eq!(root.page_contact.as_deref(), Some("U-B"));
        root.note_input = "stale draft".into();
        root.save_note();
        assert_notes_untouched(&root);
    }

    #[test]
    fn select_peer_clears_editors() {
        let (mut root, _runtime) = demo_root();
        seed_contacts(&mut root);
        root.select_peer("U-B".into());
        assert_editors_cleared(&root);
        root.note_input = "stale draft".into();
        root.save_note();
        assert_notes_untouched(&root);
    }

    #[test]
    fn notification_click_clears_editors() {
        let (mut root, _runtime) = demo_root();
        seed_contacts(&mut root);
        root.on_ui_event(UiEvent::NotificationClicked {
            peer_id: "U-B".into(),
        });
        assert_editors_cleared(&root);
        assert_eq!(root.selected_peer.as_deref(), Some("U-B"));
        root.note_input = "stale draft".into();
        root.save_note();
        assert_notes_untouched(&root);
    }

    #[test]
    fn save_note_rejects_mismatched_edit_target() {
        let (mut root, _runtime) = demo_root();
        root.people.insert("U-A".into(), person("U-A", "note A"));
        root.people.insert("U-B".into(), person("U-B", "note B"));
        root.page = Page::Contacts;
        root.page_contact = Some("U-B".into());
        root.note_editing = true;
        root.note_edit_peer = Some("U-A".into());
        root.note_input = "wrong target".into();
        root.save_note();
        assert_editors_cleared(&root);
        assert_notes_untouched(&root);
    }

    #[test]
    fn save_note_saves_matching_target_without_clearing_tags() {
        let (mut root, _runtime) = demo_root();
        root.people.insert("U-A".into(), person("U-A", "note A"));
        root.page = Page::Contacts;
        root.page_contact = Some("U-A".into());
        root.tag_input = "keep-tag".into();
        root.start_note_edit();
        root.note_input = "updated note".into();
        root.save_note();
        assert!(!root.note_editing);
        assert_eq!(root.note_edit_peer, None);
        assert_eq!(root.tag_input, "keep-tag");
        assert_eq!(root.people.get("U-A").unwrap().meta.note, "updated note");
        assert_eq!(
            root.store.as_ref().unwrap().contact_meta("U-A").note,
            "updated note"
        );
    }

    #[test]
    fn active_person_id_on_contacts_ignores_selected_peer() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Contacts;
        root.page_contact = None;
        root.selected_peer = Some("U-A".into());
        assert_eq!(root.active_person_id(), None);
        root.page_contact = Some("U-B".into());
        assert_eq!(root.active_person_id().as_deref(), Some("U-B"));
    }

    #[test]
    fn upload_state_is_scoped_to_its_path() {
        let (mut root, _runtime) = demo_root();
        root.inventory_path = "Inventory\\Current".into();
        root.inventory_upload = Some(UploadView {
            path: "Inventory\\Other".into(),
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        root.open_inventory_path("Inventory\\Current".into());
        assert!(root.inventory_upload.is_some());
        root.on_net(net::Event::InventoryProgress {
            path: "Inventory\\Other".into(),
            stage: UploadStage::Uploading,
            done: 2,
            total: 4,
        });
        assert_eq!(root.inventory_upload.as_ref().unwrap().done, 0);
        root.on_net(net::Event::InventoryFailed {
            path: "Inventory\\Current".into(),
            error: resonite_api::Error::Local("denied".into()),
        });
        assert!(
            root.inventory_upload
                .as_ref()
                .is_some_and(|upload| upload.path == "Inventory\\Other")
        );
        let record: Record = serde_json::from_value(serde_json::json!({
            "id": "R-1",
            "name": "Thing",
            "recordType": "object"
        }))
        .expect("record");
        root.on_net(net::Event::InventoryUploaded {
            path: "Inventory\\Current".into(),
            record,
        });
        assert!(
            root.inventory_upload
                .as_ref()
                .is_some_and(|upload| upload.path == "Inventory\\Other")
        );
        root.on_net(net::Event::InventoryDeleted {
            path: "Inventory\\Current".into(),
        });
        assert!(
            root.inventory_upload
                .as_ref()
                .is_some_and(|upload| upload.path == "Inventory\\Other")
        );

        root.inventory_path = "Inventory\\Other".into();
        root.on_net(net::Event::InventoryProgress {
            path: "Inventory\\Other".into(),
            stage: UploadStage::Uploading,
            done: 3,
            total: 4,
        });
        let upload = root.inventory_upload.as_ref().unwrap();
        assert_eq!(upload.path, "Inventory\\Other");
        assert_eq!(upload.stage, UploadStage::Uploading);
        assert_eq!(upload.done, 3);
        root.on_net(net::Event::InventoryFailed {
            path: "Inventory\\Other".into(),
            error: resonite_api::Error::Local("denied".into()),
        });
        assert!(root.inventory_upload.is_none());
    }

    #[test]
    fn session_counts_and_lists_follow_updates_and_removals() {
        let (mut root, _runtime) = demo_root();
        let target = world("R-w", "U-o");
        assert_eq!(root.session_count_for_world(&target), 0);
        assert!(root.sessions_for_world(&target).is_empty());

        root.on_net(net::Event::Session(session("S-1", "U-o", "R-w")));
        assert_eq!(root.session_count_for_world(&target), 1);
        let first = root.sessions_for_world(&target);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].name(), "S-1");

        root.on_net(net::Event::Session(session("S-2", "U-o", "R-w")));
        assert_eq!(root.session_count_for_world(&target), 2);
        assert_eq!(root.sessions_for_world(&target).len(), 2);

        let mut updated = session("S-1", "U-o", "R-w");
        updated.name = Some("Renamed".into());
        root.on_net(net::Event::Session(updated));
        assert_eq!(root.session_count_for_world(&target), 2);
        let refreshed = root.sessions_for_world(&target);
        assert_eq!(refreshed.len(), 2);
        assert!(refreshed.iter().any(|session| session.name() == "Renamed"));

        root.on_net(net::Event::Session(session("S-3", "U-o", "R-other")));
        assert_eq!(root.session_count_for_world(&target), 2);
        assert_eq!(root.session_count_for_world(&world("R-other", "U-o")), 1);

        root.on_net(net::Event::SessionRemoved("S-1".into()));
        assert_eq!(root.session_count_for_world(&target), 1);
        let remaining = root.sessions_for_world(&target);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].name(), "S-2");
        assert_eq!(root.session_count_for_world(&world("R-other", "U-o")), 1);
    }

    #[test]
    fn community_event_cards_cache_is_stable_across_favorite_changes() {
        let (mut root, _runtime) = demo_root();
        let event: CommunityEvent = serde_json::from_value(serde_json::json!({
            "id": "E-1",
            "name": "Party",
            "description": "Hello",
            "communityName": "Resonite",
            "startTime": "2026-01-02T15:30:00Z",
            "endTime": "2026-01-02T17:00:00Z"
        }))
        .expect("event");
        root.community_events = Arc::new(vec![event]);
        let first = root.community_event_cards();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].title, "Party");
        root.prefs.event_favorites.push("E-1".into());
        let second = root.community_event_cards();
        assert!(
            Arc::ptr_eq(&first, &second),
            "favorite state must be read dynamically instead of rebuilding cached cards"
        );
    }
}

#[cfg(test)]
mod thread_messages_tests {
    use super::*;

    fn stored(id: &str, kind: &str, body: &str) -> StoredMessage {
        StoredMessage {
            id: id.into(),
            sender_id: "U-peer".into(),
            kind: kind.into(),
            body: body.into(),
            sent_at: Utc::now(),
            read_at: None,
            delivery: Delivery::Sent,
        }
    }

    #[test]
    fn parses_invite_sound_and_object_payloads_and_caches_failures() {
        let invite_json = serde_json::json!({
            "name": "Driftwood Station",
            "description": "A quiet platform",
            "hostUsername": "aster",
            "activeUsers": 4,
            "maxUsers": 32,
            "accessLevel": "Anyone",
            "sessionUrls": ["lnl-nat://demo/session"]
        });
        let sound_json = serde_json::json!({
            "id": "R-sound",
            "name": "Voice memo",
            "recordType": "audio"
        });
        let object_json = serde_json::json!({
            "id": "R-object",
            "name": "Nox plush",
            "recordType": "object"
        });
        let messages = vec![
            stored("m-invite", "SessionInvite", &invite_json.to_string()),
            stored("m-invite-bad", "SessionInvite", "{not json"),
            stored("m-sound", "Sound", &sound_json.to_string()),
            stored("m-sound-bad", "Sound", "{"),
            stored("m-object", "Object", &object_json.to_string()),
            stored("m-object-bad", "Object", "{"),
            stored("m-text", "Text", "hello"),
        ];
        let thread = ThreadMessages::new(messages);
        assert_eq!(thread.payloads.len(), 7);
        match &thread.payloads[0] {
            MessagePayload::Invite(Some(invite)) => {
                assert_eq!(invite.name.as_deref(), Some("Driftwood Station"));
                assert_eq!(invite.description.as_deref(), Some("A quiet platform"));
                assert_eq!(invite.meta, "@aster · 4/32 · Anyone");
                assert_eq!(invite.url.as_deref(), Some("lnl-nat://demo/session"));
            }
            other => panic!("expected parsed invite, got {other:?}"),
        }
        assert!(matches!(&thread.payloads[1], MessagePayload::Invite(None)));
        match &thread.payloads[2] {
            MessagePayload::Sound(Some(record)) => assert_eq!(record.name, "Voice memo"),
            other => panic!("expected parsed sound, got {other:?}"),
        }
        assert!(matches!(&thread.payloads[3], MessagePayload::Sound(None)));
        match &thread.payloads[4] {
            MessagePayload::Object(Some(record)) => assert_eq!(record.name, "Nox plush"),
            other => panic!("expected parsed object, got {other:?}"),
        }
        assert!(matches!(&thread.payloads[5], MessagePayload::Object(None)));
        assert!(matches!(&thread.payloads[6], MessagePayload::Other));
    }
}

#[cfg(test)]
mod game_save_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    #[test]
    fn debounce_mark_resets_deadline_until_due() {
        let start = Instant::now();
        let mut pending = PendingGameSave::default();
        pending.mark(start);
        assert_eq!(pending.due, Some(start + GAME_SAVE_DEBOUNCE));
        let later = start + Duration::from_millis(100);
        pending.mark(later);
        assert_eq!(pending.due, Some(later + GAME_SAVE_DEBOUNCE));
        assert!(!pending.take_due(start + Duration::from_millis(450)));
        assert!(pending.take_due(later + GAME_SAVE_DEBOUNCE));
        assert_eq!(pending.due, None);
        assert!(pending.dirty);
    }

    #[test]
    fn multiple_marks_trigger_one_save_and_update_prefs() {
        let (mut root, _runtime) = demo_root();
        root.game.game_dir = None;
        root.game_data_path = "  /first  ".into();
        root.mark_game_options_changed();
        root.game_data_path = " /second ".into();
        root.game_extra_args = " -Screen ".into();
        root.mark_game_options_changed();
        assert!(root.pending_game_save().is_some());

        let mut saves = 0;
        root.flush_game_options_using(|prefs| {
            saves += 1;
            assert_eq!(prefs.game_launch.data_path, "/second");
            assert_eq!(prefs.game_launch.extra, "-Screen");
            Ok(())
        });
        assert_eq!(saves, 1);
        assert!(!root.game_save.dirty);
        assert_eq!(root.game_save.due, None);
        assert_eq!(root.prefs.game_launch.data_path, "/second");
        assert_eq!(root.game_launch.data_path, "/second");
        assert!(root.pending_game_save().is_none());

        // A clean flush is a no-op.
        let mut extra_saves = 0;
        root.flush_game_options_using(|_| {
            extra_saves += 1;
            Ok(())
        });
        assert_eq!(extra_saves, 0);
    }

    #[test]
    fn failed_save_keeps_dirty_and_shows_one_banner_per_streak() {
        let (mut root, _runtime) = demo_root();
        root.game.game_dir = None;
        root.game_data_path = "/bad".into();
        root.mark_game_options_changed();
        let before = root.banner_seq;

        root.flush_game_options_using(|_| Err("disk full".into()));
        assert!(root.game_save.dirty);
        assert_eq!(root.game_save.due, None);
        assert!(root.game_save.error_shown);
        assert_eq!(root.banner_seq, before + 1);
        let banner = root.banner.as_ref().expect("banner");
        assert!(banner.text.contains("disk full"));
        assert_eq!(banner.tone, BannerTone::Error);

        // Another failure in the same streak stays quiet.
        root.mark_game_options_changed();
        root.flush_game_options_using(|_| Err("still full".into()));
        assert!(root.game_save.dirty);
        assert_eq!(root.banner_seq, before + 1);

        // Success clears dirty and resets the failure streak.
        root.mark_game_options_changed();
        root.flush_game_options_using(|_| Ok(()));
        assert!(!root.game_save.dirty);
        assert!(!root.game_save.error_shown);
        assert_eq!(root.banner_seq, before + 1);

        // A later failure shows a fresh banner.
        root.mark_game_options_changed();
        root.flush_game_options_using(|_| Err("again".into()));
        assert!(root.game_save.dirty);
        assert_eq!(root.banner_seq, before + 2);
    }

    #[test]
    fn game_derived_caches_hit_and_invalidate() {
        let (mut root, _runtime) = demo_root();
        root.game.game_dir = None;
        root.game.data_dir = None;
        root.game.cache_dir = None;
        root.game.logs_dir = None;
        root.mods_map = resonite_mod::ModIndex::new();
        root.prefs.mods_path = None;
        root.invalidate_game_derived();

        root.game_extra_args = "-A".into();
        root.mark_game_options_changed();
        let first = root.game_command();
        assert!(first.contains("-A"));
        root.game_extra_args = "-B".into();
        assert_eq!(root.game_command(), first, "cached command is reused");

        root.mark_game_options_changed();
        let second = root.game_command();
        assert!(second.contains("-B"));
        assert_ne!(second, first);

        // rml_installed caches the filesystem result until invalidated.
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "resonitex-rml-cache-{}-{unique}",
            std::process::id()
        ));
        let libraries = dir.join("Libraries");
        std::fs::create_dir_all(&libraries).unwrap();
        root.game.game_dir = Some(dir.clone());
        root.invalidate_game_derived();
        assert!(!root.rml_installed());
        assert_eq!(root.rml_installed_cache, Some(false));

        std::fs::write(libraries.join("ResoniteModLoader.dll"), b"").unwrap();
        assert!(
            !root.rml_installed(),
            "cached result ignores the new file until invalidated"
        );
        root.mark_game_options_changed();
        assert!(root.rml_installed());
        assert_eq!(root.rml_installed_cache, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod discover_asset_tests {
    use super::*;
    use std::time::Instant;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    fn thumbnail_item(owner_id: &str, record_id: &str, thumbnail: &str) -> DiscoverItem {
        DiscoverItem {
            owner_id: owner_id.into(),
            record_id: Some(record_id.into()),
            title: "Item".into(),
            thumbnail: Some(thumbnail.into()),
            ..Default::default()
        }
    }

    fn bitmap() -> Bitmap {
        Bitmap::from_rgba(2, 2, vec![128; 16]).unwrap()
    }

    fn asset_entry() -> AssetEntry {
        let bitmap = bitmap();
        AssetEntry {
            original: bitmap.clone(),
            cover: bitmap.clone(),
            contain: bitmap,
            dims: Some((2, 2)),
        }
    }

    #[test]
    fn reload_discover_prunes_previous_thumbnails_on_discover_page() {
        let (mut root, _runtime) = demo_root();
        root.window_hidden = true;
        root.page = Page::Discover;
        let previous_url = "https://example.invalid/previous.png".to_string();
        let other_url = "https://example.invalid/other.png".to_string();
        root.discover_items = Arc::new(vec![thumbnail_item("U-1", "R-1", &previous_url)]);
        for url in [&previous_url, &other_url] {
            root.asset_images.insert(url.clone(), bitmap());
            root.asset_covers.insert(url.clone(), bitmap());
            root.asset_contains.insert(url.clone(), bitmap());
            root.asset_image_dims.insert(url.clone(), (2, 2));
        }
        root.reload_discover();
        assert!(!root.asset_images.contains_key(&previous_url));
        assert!(!root.asset_covers.contains_key(&previous_url));
        assert!(!root.asset_contains.contains_key(&previous_url));
        assert!(!root.asset_image_dims.contains_key(&previous_url));
        assert!(root.asset_images.contains_key(&other_url));
        assert!(root.asset_covers.contains_key(&other_url));
        assert!(root.asset_contains.contains_key(&other_url));
        assert!(root.asset_image_dims.contains_key(&other_url));
        assert!(!root.discover_items.is_empty());
    }

    #[test]
    fn stale_discover_asset_completions_are_dropped_and_cleared() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Discover;
        let current_url = "https://example.invalid/current.png".to_string();
        let stale_url = "https://example.invalid/stale.png".to_string();
        root.discover_items = Arc::new(vec![thumbnail_item("U-1", "R-1", &current_url)]);
        root.asset_image_pending.insert(stale_url.clone());
        root.asset_image_retries.insert(stale_url.clone(), 2);
        root.asset_image_retry_at
            .insert(stale_url.clone(), Instant::now());
        root.asset_image_failed.insert(stale_url.clone());
        root.on_ui_event(UiEvent::AssetImage {
            url: stale_url.clone(),
            entry: asset_entry(),
        });
        assert!(!root.asset_image_pending.contains(&stale_url));
        assert!(!root.asset_image_retries.contains_key(&stale_url));
        assert!(!root.asset_image_retry_at.contains_key(&stale_url));
        assert!(!root.asset_image_failed.contains(&stale_url));
        assert!(!root.asset_images.contains_key(&stale_url));
        assert!(!root.asset_covers.contains_key(&stale_url));
        assert!(!root.asset_contains.contains_key(&stale_url));
        assert!(!root.asset_image_dims.contains_key(&stale_url));

        root.asset_image_pending.insert(current_url.clone());
        root.asset_image_retries.insert(current_url.clone(), 1);
        root.asset_image_retry_at
            .insert(current_url.clone(), Instant::now());
        root.asset_image_failed.insert(current_url.clone());
        root.on_ui_event(UiEvent::AssetImage {
            url: current_url.clone(),
            entry: asset_entry(),
        });
        assert!(!root.asset_image_pending.contains(&current_url));
        assert!(!root.asset_image_retries.contains_key(&current_url));
        assert!(!root.asset_image_retry_at.contains_key(&current_url));
        assert!(!root.asset_image_failed.contains(&current_url));
        assert!(root.asset_images.contains_key(&current_url));
        assert!(root.asset_covers.contains_key(&current_url));
        assert!(root.asset_contains.contains_key(&current_url));
        assert_eq!(root.asset_image_dims.get(&current_url), Some(&(2, 2)));

        root.asset_image_pending.insert(stale_url.clone());
        root.on_ui_event(UiEvent::AssetImageFailed {
            url: stale_url.clone(),
        });
        assert!(!root.asset_image_pending.contains(&stale_url));
        assert!(!root.asset_image_retries.contains_key(&stale_url));
        assert!(!root.asset_image_retry_at.contains_key(&stale_url));
        assert!(!root.asset_image_failed.contains(&stale_url));

        root.window_hidden = true;
        root.asset_images.remove(&current_url);
        root.asset_covers.remove(&current_url);
        root.asset_contains.remove(&current_url);
        root.asset_image_dims.remove(&current_url);
        root.asset_image_pending.insert(current_url.clone());
        root.asset_image_failed.insert(current_url.clone());
        root.asset_image_retries.insert(current_url.clone(), 1);
        root.asset_image_retry_at
            .insert(current_url.clone(), Instant::now());
        root.on_ui_event(UiEvent::AssetImage {
            url: current_url.clone(),
            entry: asset_entry(),
        });
        assert!(!root.asset_image_pending.contains(&current_url));
        assert!(!root.asset_image_failed.contains(&current_url));
        assert!(!root.asset_image_retries.contains_key(&current_url));
        assert!(!root.asset_image_retry_at.contains_key(&current_url));
        assert!(!root.asset_images.contains_key(&current_url));
        assert!(!root.asset_contains.contains_key(&current_url));
    }

    #[test]
    fn discover_results_prefetch_only_while_on_discover_page() {
        let (mut root, _runtime) = demo_root();
        let url = "https://example.invalid/prefetch.png".to_string();
        let items = vec![thumbnail_item("U-1", "R-1", &url)];
        root.discover_seq = 7;
        root.page = Page::Chats;
        root.on_ui_event(UiEvent::Discover {
            seq: 7,
            result: Ok(items.clone()),
        });
        assert_eq!(root.discover_items.len(), 1);
        assert!(!root.asset_image_pending.contains(&url));
        root.page = Page::Discover;
        root.on_ui_event(UiEvent::Discover {
            seq: 7,
            result: Ok(items),
        });
        assert!(root.asset_image_pending.contains(&url));
    }
}

#[cfg(test)]
mod media_state_tests {
    use super::*;

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::default(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: Arc::new(SessionCache::new()),
        };
        (Root::demo(backend), runtime)
    }

    fn progress() -> Option<MediaProgressView> {
        Some(MediaProgressView {
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        })
    }

    #[test]
    fn reset_data_clears_media_progress_and_pending() {
        let (mut root, _runtime) = demo_root();
        root.media_progress = progress();
        root.media_pending_id = Some("MSG-1".into());
        root.media_deadline = Some(std::time::Instant::now() + Duration::from_secs(120));
        root.reset_data();
        assert!(root.media_progress.is_none());
        assert!(root.media_pending_id.is_none());
        assert!(root.media_deadline.is_none());
    }

    #[test]
    fn timeout_for_pending_media_clears_progress_without_store() {
        let (mut root, _runtime) = demo_root();
        root.store = None;
        root.media_pending_id = Some("MSG-1".into());
        root.media_progress = progress();
        root.media_deadline = Some(std::time::Instant::now() - Duration::from_secs(1));
        root.on_ui_event(UiEvent::MediaTimeout("MSG-1".into()));
        assert!(root.media_pending_id.is_none());
        assert!(root.media_progress.is_none());
        assert!(root.media_deadline.is_none());
    }

    #[test]
    fn timeout_for_active_message_marks_it_failed() {
        let (mut root, _runtime) = demo_root();
        let id = "MSG-active";
        let me = root.me_id.clone();
        root.store.as_ref().expect("store").insert_outgoing_kind(
            &me,
            "U-peer",
            "body",
            id,
            Utc::now(),
            Delivery::Pending,
            "Object",
        );
        root.media_pending_id = Some(id.into());
        root.media_progress = progress();
        root.media_deadline = Some(std::time::Instant::now() - Duration::from_secs(1));
        root.on_ui_event(UiEvent::MediaTimeout(id.into()));
        assert!(root.media_pending_id.is_none());
        assert!(root.media_progress.is_none());
        let messages = root
            .store
            .as_ref()
            .expect("store")
            .messages_between("U-peer", 10);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].delivery, Delivery::Failed);
    }

    #[test]
    fn mismatched_timeout_does_not_clear_newer_active_progress() {
        let (mut root, _runtime) = demo_root();
        let me = root.me_id.clone();
        root.store.as_ref().expect("store").insert_outgoing_kind(
            &me,
            "U-peer",
            "old",
            "MSG-old",
            Utc::now(),
            Delivery::Pending,
            "Object",
        );
        root.media_pending_id = Some("MSG-new".into());
        root.media_progress = progress();
        root.media_deadline = Some(std::time::Instant::now() + Duration::from_secs(120));
        root.on_ui_event(UiEvent::MediaTimeout("MSG-old".into()));
        assert_eq!(root.media_pending_id.as_deref(), Some("MSG-new"));
        assert!(root.media_progress.is_some());
        assert!(root.media_deadline.is_some());
    }

    #[test]
    fn renewed_deadline_suppresses_stale_timeout() {
        let (mut root, _runtime) = demo_root();
        root.media_pending_id = Some("MSG-1".into());
        root.media_progress = progress();
        root.media_deadline = Some(std::time::Instant::now() + Duration::from_secs(120));
        root.on_ui_event(UiEvent::MediaTimeout("MSG-1".into()));
        assert_eq!(root.media_pending_id.as_deref(), Some("MSG-1"));
        assert!(root.media_progress.is_some());
    }

    #[test]
    fn media_progress_renews_the_active_deadline() {
        let (mut root, _runtime) = demo_root();
        root.media_pending_id = Some("MSG-1".into());
        root.media_deadline = Some(std::time::Instant::now() - Duration::from_secs(1));
        root.on_net(net::Event::MediaProgress {
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        });
        assert!(
            root.media_deadline
                .is_some_and(|deadline| deadline > std::time::Instant::now())
        );
        assert!(root.media_progress.is_some());
    }

    #[test]
    fn inventory_link_failure_clears_inventory_loading() {
        let (mut root, _runtime) = demo_root();
        root.inventory_loading = true;
        root.inventory_error = None;
        root.on_net(net::Event::InventoryFailed {
            path: "R-123".into(),
            error: ApiError::Local("link loop".into()),
        });
        assert!(!root.inventory_loading);
        assert_eq!(root.inventory_error.as_deref(), Some("link loop"));
        assert!(root.inventory_upload.is_none());
    }
}
