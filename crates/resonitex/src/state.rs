use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use chrono::{DateTime, Utc};
use gpui::{
    App, AppContext, BorrowAppContext, ClipboardItem, Context, Entity, Focusable, Image,
    ImageFormat, Pixels, Point, RenderImage, ScrollHandle, Subscription, Window,
};
use resonite_api::Error as ApiError;
use resonite_api::models::{
    Contact, ContactStatus, Message, MessageType, OnlineStatus, Record, RecordKind, Session,
    SessionQuery, SessionType, Status, StorageQuota, User, WorldSearch,
};
use resonite_api::session_hash;

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
use crate::events::Event as CommunityEvent;
use crate::format;
use crate::i18n::{Language, Localizer};
use crate::mods::{ModAction, ModsEvent, ModsHandle};
use crate::net::{self, Command, ContactAction, Net, UploadStage};
use crate::prefs::{CloseAction, NotificationKind, NotificationSetting, Prefs};
use crate::store::{
    ContactMeta, Delivery, MessageKind, Store, StoredMessage, ThreadRow, invite_name, user_db_path,
};
use crate::theme;
use crate::ui::input::{Input, InputEvent, InputStyle, focus};

const MESSAGE_LIMIT: u32 = 600;
const WORLD_PAGE_SIZE: u32 = 60;
const ASSET_IMAGE_CONCURRENCY: usize = 12;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
pub enum ContactFilter {
    All,
    Online,
    Requests,
    Blocked,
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

    pub fn color(&self) -> gpui::Rgba {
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

pub enum UiEvent {
    Net(net::Event),
    Avatar {
        user_id: String,
        url: String,
        format: String,
        bytes: Vec<u8>,
    },
    AssetImage {
        url: String,
        format: String,
        bytes: Vec<u8>,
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
}

#[derive(Debug, Clone, Default)]
pub struct GameMigration {
    pub running: bool,
    pub label: String,
    pub copied: u64,
    pub total: u64,
    pub error: Option<String>,
}

pub struct Backend {
    pub runtime: tokio::runtime::Handle,
    pub net: Net,
    pub mods: ModsHandle,
    pub tx: Sender<UiEvent>,
    pub rx: Option<Receiver<UiEvent>>,
    pub prefs: Prefs,
    pub demo: bool,
}

#[derive(Clone)]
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

pub struct AudioOutput {
    _stream: rodio::MixerDeviceSink,
    player: rodio::Player,
}

#[derive(Default)]
pub struct AudioState {
    pub playing: Option<String>,
    pub loading: Option<String>,
    pub paused: bool,
    pub duration: Option<Duration>,
    pub error: Option<String>,
    pub cache: HashMap<String, Vec<u8>>,
    output: Option<AudioOutput>,
}

/// Keeps the closed window's view alive while Resonitex sits in the tray.
pub struct HiddenRoot(pub Option<Entity<Root>>);

impl gpui::Global for HiddenRoot {}

pub struct Root {
    pub(crate) screen: Screen,
    window_active: bool,
    started: bool,
    subscriptions: Vec<Subscription>,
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
    pub(crate) game_data_path: Entity<Input>,
    pub(crate) game_cache_path: Entity<Input>,
    pub(crate) game_logs_path: Entity<Input>,
    pub(crate) game_device: Entity<Input>,
    pub(crate) game_join: Entity<Input>,
    pub(crate) game_open: Entity<Input>,
    pub(crate) game_cloud_profile: Entity<Input>,
    pub(crate) game_migration: GameMigration,
    pub(crate) game_migration_confirm: bool,
    pub(crate) store: Option<Store>,
    pub(crate) net: Net,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) ui_tx: Sender<UiEvent>,
    pub(crate) ui_rx: Option<Receiver<UiEvent>>,

    pub(crate) me: Option<User>,
    pub(crate) me_id: String,
    pub(crate) telemetry: Option<(u64, u64)>,
    pub(crate) banner: Option<Banner>,
    banner_deadline: Option<std::time::Instant>,
    banner_seq: u64,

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
    pub(crate) inventory_parents: Vec<InventoryLocation>,
    pub(crate) inventory_path: String,
    pub(crate) inventory_records: Vec<Record>,
    pub(crate) inventory_loading: bool,
    pub(crate) inventory_error: Option<String>,
    pub(crate) inventory_selected: Option<String>,
    pub(crate) inventory_view: InventoryView,
    pub(crate) inventory_detail_open: bool,
    pub(crate) inventory_storage: Option<StorageQuota>,
    pub(crate) inventory_upload: Option<UploadView>,
    pub(crate) inventory_search: Entity<Input>,
    pub(crate) world_search: Entity<Input>,
    pub(crate) folder_input: Entity<Input>,
    pub(crate) delete_confirm: Entity<Input>,
    pub(crate) asset_images: HashMap<String, Arc<Image>>,
    pub(crate) asset_image_dims: HashMap<String, (u32, u32)>,
    pub(crate) asset_image_pending: HashSet<String>,
    pub(crate) asset_image_failed: HashSet<String>,
    asset_image_retries: HashMap<String, u8>,
    asset_image_retry_at: HashMap<String, std::time::Instant>,
    pub(crate) audio: AudioState,
    pub(crate) media_progress: Option<MediaProgressView>,
    pub(crate) voice_recorder: Option<crate::voice::VoiceRecorder>,

    pub(crate) mods: ModsHandle,
    pub(crate) mods_map: resonite_mod::ModIndex,
    pub(crate) mods_loaded: bool,
    pub(crate) mods_loading: bool,
    pub(crate) mods_error: Option<String>,
    pub(crate) mods_seq: u64,
    pub(crate) mods_filter: ModsFilter,
    pub(crate) mods_category: Option<String>,
    pub(crate) mods_search: Entity<Input>,
    pub(crate) mods_query: String,
    pub(crate) mods_selected: Option<String>,
    pub(crate) mods_selected_version: Option<semver::Version>,
    pub(crate) mods_operations: HashMap<String, ModAction>,
    pub(crate) mods_progress: Option<ModProgressView>,
    pub(crate) mods_discovering: bool,
    pub(crate) mods_discover_seq: u64,
    pub(crate) mods_syncing: bool,
    pub(crate) mods_sync_seq: u64,
    pub(crate) mods_batch_updating: bool,
    pub(crate) mods_batch_total: usize,
    pub(crate) mods_batch_done: usize,
    pub(crate) mods_cancelling: bool,
    pub(crate) mods_manifest_input: Entity<Input>,

    pub(crate) update: crate::update::UpdateState,
    pub(crate) status_data: Option<net::ServerStatusData>,
    pub(crate) status_loading: bool,
    status_incidents_seen: Option<HashSet<u64>>,
    pub(crate) status_error: Option<String>,
    status_seq: u64,

    pub(crate) world_category: WorldCategory,
    pub(crate) worlds: Vec<Record>,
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
    panorama_drag: Option<Point<Pixels>>,
    pub(crate) panorama_url: Option<String>,
    pub(crate) panorama_source: Option<Arc<crate::ui::panorama::Equirect>>,
    pub(crate) panorama_frame: Option<Arc<RenderImage>>,
    panorama_frame_at: Option<std::time::Instant>,

    pub(crate) discover_search: Entity<Input>,
    pub(crate) discover_source: DiscoverSource,
    pub(crate) discover_category: DiscoverCategory,
    pub(crate) discover_items: Vec<DiscoverItem>,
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
    pub(crate) thread_messages: Vec<StoredMessage>,
    pub(crate) thread_loading: bool,
    pub(crate) fetched_threads: HashSet<String>,
    pub(crate) detail_open: bool,

    pub(crate) events: Vec<crate::store::EventRow>,
    pub(crate) activity_tab: ActivityTab,
    pub(crate) community_events: Vec<CommunityEvent>,
    pub(crate) community_events_loading: bool,
    pub(crate) community_events_error: Option<String>,
    pub(crate) contact_filter: ContactFilter,
    pub(crate) activity_filter: ActivityFilter,
    pub(crate) user_menu_open: bool,
    pub(crate) note_editing: bool,

    pub(crate) chat_search: Entity<Input>,
    pub(crate) contact_search: Entity<Input>,
    pub(crate) composer: Entity<Input>,
    pub(crate) username_input: Entity<Input>,
    pub(crate) password_input: Entity<Input>,
    pub(crate) totp_input: Entity<Input>,
    pub(crate) add_search: Entity<Input>,
    pub(crate) note_input: Entity<Input>,
    pub(crate) tag_input: Entity<Input>,
    pub(crate) profile_tagline: Entity<Input>,
    pub(crate) profile_bio: Entity<Input>,
    pub(crate) profile_saving: bool,
    pub(crate) game_extra_args: Entity<Input>,
    pub(crate) game_migration_phrase: Entity<Input>,

    pub(crate) login_busy: bool,
    pub(crate) login_error: Option<String>,
    pub(crate) show_totp: bool,
    pub(crate) dialog: Dialog,
    pub(crate) add_results: Vec<User>,
    pub(crate) add_busy: bool,
    add_seq: u64,
    pub(crate) profile_requested: HashSet<String>,

    pub(crate) chat_scroll: ScrollHandle,
    pub(crate) avatars: HashMap<String, Arc<Image>>,
    pub(crate) avatar_pending: HashSet<String>,
}

impl Root {
    pub fn new(cx: &mut Context<Self>, backend: Backend) -> Self {
        let prefs = backend.prefs.clone();
        let me_id = prefs
            .auth
            .as_ref()
            .map(|a| a.user_id.clone())
            .unwrap_or_default();
        let store = prefs
            .auth
            .as_ref()
            .and_then(|a| Store::open(user_db_path(&a.user_id)).ok());
        let screen = if prefs.auth.is_some() {
            Screen::Main
        } else {
            Screen::Login
        };
        let mut root = Self::with_backend(cx, backend, store, me_id, screen);
        if let Some(auth) = prefs.auth.clone() {
            root.conn = ConnState::Connecting;
            root.net.send(Command::Resume { auth });
        }
        root
    }

    fn with_backend(
        cx: &mut Context<Self>,
        backend: Backend,
        store: Option<Store>,
        me_id: String,
        screen: Screen,
    ) -> Self {
        let debug = std::env::var("RESONITEX_DEBUG").is_ok();
        let prefs = backend.prefs.clone();
        if let Some(accent) = prefs.accent.as_deref() {
            theme::set_accent(theme::Accent::from_code(accent));
        }
        let language = prefs
            .language
            .as_deref()
            .and_then(Language::from_code)
            .unwrap_or_else(Language::detect);
        let l10n = Localizer::new(language);
        let placeholder_chat_search = l10n.text("placeholder-chat-search");
        let placeholder_contact_search = l10n.text("placeholder-contact-search");
        let placeholder_composer = l10n.text("placeholder-composer");
        let placeholder_username = l10n.text("placeholder-username");
        let placeholder_password = l10n.text("placeholder-password");
        let placeholder_totp = l10n.text("placeholder-totp");
        let placeholder_add_search = l10n.text("placeholder-add-search");
        let placeholder_note = l10n.text("placeholder-note");
        let placeholder_tag = l10n.text("placeholder-tag");
        let chat_search = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_chat_search,
                InputStyle {
                    height: theme::CONTROL_HEIGHT,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let contact_search = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_contact_search,
                InputStyle {
                    height: theme::CONTROL_HEIGHT,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let composer = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_composer,
                InputStyle {
                    height: 42.0,
                    font_size: 13.5,
                    padding_x: 14.0,
                    radius: 21.0,
                    ..Default::default()
                },
            )
        });
        let username_input = cx.new(|cx| {
            let mut input = Input::new(
                cx,
                placeholder_username,
                InputStyle {
                    height: 40.0,
                    font_size: 13.5,
                    padding_x: 12.0,
                    ..Default::default()
                },
            );
            input.set_text(backend.prefs.last_username.clone(), cx);
            input
        });
        let password_input = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_password,
                InputStyle {
                    height: 40.0,
                    font_size: 13.5,
                    padding_x: 12.0,
                    masked: true,
                    ..Default::default()
                },
            )
        });
        let totp_input = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_totp,
                InputStyle {
                    height: 40.0,
                    font_size: 13.5,
                    padding_x: 12.0,
                    ..Default::default()
                },
            )
        });
        let add_search = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_add_search,
                InputStyle {
                    height: 40.0,
                    font_size: 13.0,
                    padding_x: 14.0,
                    radius: 20.0,
                    ..Default::default()
                },
            )
        });
        let note_input = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_note,
                InputStyle {
                    height: 36.0,
                    font_size: 12.5,
                    padding_x: 10.0,
                    ..Default::default()
                },
            )
        });
        let tag_input = cx.new(|cx| {
            Input::new(
                cx,
                placeholder_tag,
                InputStyle {
                    height: 36.0,
                    font_size: 12.0,
                    padding_x: 12.0,
                    radius: 18.0,
                    ..Default::default()
                },
            )
        });
        let profile_tagline = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("profile-tagline-placeholder"),
                InputStyle {
                    height: 36.0,
                    font_size: 12.5,
                    padding_x: 10.0,
                    ..Default::default()
                },
            )
        });
        let profile_bio = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("profile-bio-placeholder"),
                InputStyle {
                    height: 36.0,
                    font_size: 12.5,
                    padding_x: 10.0,
                    ..Default::default()
                },
            )
        });
        let inventory_search = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("placeholder-inventory-search"),
                InputStyle {
                    height: theme::CONTROL_HEIGHT,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let world_search = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("placeholder-world-search"),
                InputStyle {
                    height: theme::CONTROL_HEIGHT,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let discover_search = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("discover-search-placeholder"),
                InputStyle {
                    height: theme::CONTROL_HEIGHT,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let mods_search = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("mods-search-placeholder"),
                InputStyle {
                    height: 40.0,
                    font_size: 13.0,
                    padding_x: 15.0,
                    radius: 20.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            )
        });
        let manifest_value = prefs.mods_manifest_url.clone().unwrap_or_default();
        let mods_manifest_input = cx.new(|cx| {
            let mut input = Input::new(
                cx,
                l10n.text("mods-manifest-placeholder"),
                InputStyle {
                    height: 38.0,
                    font_size: 12.0,
                    padding_x: 12.0,
                    radius: 12.0,
                    bg: theme::PANEL_SOFT,
                    border: theme::BORDER,
                    ..Default::default()
                },
            );
            if !manifest_value.is_empty() {
                input.set_text(manifest_value, cx);
            }
            input
        });
        let folder_input = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("placeholder-folder-name"),
                InputStyle {
                    height: 38.0,
                    font_size: 13.0,
                    padding_x: 11.0,
                    ..Default::default()
                },
            )
        });
        let delete_confirm = cx.new(|cx| {
            Input::new(
                cx,
                l10n.text("placeholder-delete-confirm"),
                InputStyle {
                    height: 36.0,
                    font_size: 12.5,
                    padding_x: 10.0,
                    ..Default::default()
                },
            )
        });
        let game = crate::game::GameInfo::detect();
        let game_launch = prefs.game_launch.clone();
        let game_data_placeholder = game
            .data_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| l10n.text("game-path-placeholder"));
        let game_cache_placeholder = game
            .cache_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| l10n.text("game-path-placeholder"));
        let game_logs_placeholder = game
            .logs_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| l10n.text("game-path-placeholder"));
        let game_data_path = make_game_input(cx, game_data_placeholder, &game_launch.data_path);
        let game_cache_path = make_game_input(cx, game_cache_placeholder, &game_launch.cache_path);
        let game_logs_path = make_game_input(cx, game_logs_placeholder, &game_launch.logs_path);
        let game_device = make_game_input(
            cx,
            l10n.text("game-device-placeholder"),
            &game_launch.device,
        );
        let game_join = make_game_input(cx, l10n.text("game-join-placeholder"), &game_launch.join);
        let game_open = make_game_input(cx, l10n.text("game-open-placeholder"), &game_launch.open);
        let game_cloud_profile = make_game_input(
            cx,
            l10n.text("game-cloud-placeholder"),
            &game_launch.cloud_profile,
        );
        let extra_value = game_launch.extra.clone();
        let game_extra_args = cx.new(|cx| {
            let mut input = Input::new(
                cx,
                l10n.text("placeholder-game-args"),
                InputStyle {
                    height: 36.0,
                    font_size: 12.5,
                    padding_x: 10.0,
                    ..Default::default()
                },
            );
            input.set_text(extra_value, cx);
            input
        });
        let game_migration_phrase =
            make_game_input(cx, l10n.text("game-migration-confirm-phrase"), "");

        let mut root = Self {
            screen,
            window_active: false,
            started: false,
            subscriptions: Vec::new(),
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
            sidebar_expanded: prefs.sidebar_expanded,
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
            game_launch,
            game_data_path,
            game_cache_path,
            game_logs_path,
            game_device,
            game_join,
            game_open,
            game_cloud_profile,
            game_migration: GameMigration::default(),
            game_migration_confirm: false,
            store,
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
            thread_messages: Vec::new(),
            thread_loading: false,
            fetched_threads: HashSet::new(),
            detail_open: true,
            inventory_owner: me_id.clone(),
            inventory_owner_name: None,
            inventory_root_path: "Inventory".into(),
            inventory_root_label: "Inventory".into(),
            inventory_read_only: false,
            inventory_parents: Vec::new(),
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
            inventory_search,
            world_search,
            folder_input,
            delete_confirm,
            asset_images: HashMap::new(),
            asset_image_dims: HashMap::new(),
            asset_image_pending: HashSet::new(),
            asset_image_failed: HashSet::new(),
            asset_image_retries: HashMap::new(),
            asset_image_retry_at: HashMap::new(),
            audio: AudioState::default(),
            media_progress: None,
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
            worlds: Vec::new(),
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
            panorama_drag: None,
            panorama_url: None,
            panorama_source: None,
            panorama_frame: None,
            panorama_frame_at: None,
            discover_search,
            discover_source: DiscoverSource::All,
            discover_category: DiscoverCategory::All,
            discover_items: Vec::new(),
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
            mods_search,
            mods_query: String::new(),
            mods_selected: None,
            mods_selected_version: None,
            mods_operations: HashMap::new(),
            mods_progress: None,
            mods_discovering: false,
            mods_discover_seq: 0,
            mods_syncing: false,
            mods_sync_seq: 0,
            mods_batch_updating: false,
            mods_batch_total: 0,
            mods_batch_done: 0,
            mods_cancelling: false,
            mods_manifest_input,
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
            community_events: Vec::new(),
            community_events_loading: false,
            community_events_error: None,
            contact_filter: ContactFilter::All,
            activity_filter: ActivityFilter::All,
            user_menu_open: false,
            note_editing: false,
            chat_search,
            contact_search,
            composer,
            username_input,
            password_input,
            totp_input,
            add_search,
            note_input,
            tag_input,
            profile_tagline,
            profile_bio,
            profile_saving: false,
            game_extra_args,
            game_migration_phrase,
            login_busy: false,
            login_error: None,
            show_totp: false,
            dialog: Dialog::None,
            add_results: Vec::new(),
            add_busy: false,
            add_seq: 0,
            profile_requested: HashSet::new(),
            chat_scroll: ScrollHandle::new(),
            avatars: HashMap::new(),
            avatar_pending: HashSet::new(),
        };
        if debug {
            root.banner = Some(Banner {
                text: root.l10n.text("notice-debug-build"),
                tone: BannerTone::Info,
            });
        }
        root.net.send(Command::SetOnlineStatus(root.online_status));

        cx.subscribe(&root.composer, |this, _, event, cx| match event {
            InputEvent::Submitted => this.send_current(cx),
            InputEvent::Changed => this.sync_composer_draft(cx),
        })
        .detach();
        cx.subscribe(&root.chat_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.contact_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.add_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                this.queue_add_search(cx);
            }
        })
        .detach();
        cx.subscribe(&root.note_input, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.save_note(cx);
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.tag_input, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.add_tag(cx);
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.inventory_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.world_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.reload_worlds(cx);
            }
        })
        .detach();
        cx.subscribe(&root.discover_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.run_discover_search(cx);
            } else if matches!(event, InputEvent::Changed) {
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&root.mods_search, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                this.mods_query = this.mods_search.read(cx).text().to_string();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&root.mods_manifest_input, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.save_mods_manifest(cx);
            }
        })
        .detach();
        cx.subscribe(&root.folder_input, |this, _, event, cx| {
            if matches!(event, InputEvent::Submitted) {
                this.create_folder(cx);
            }
            let _ = this;
        })
        .detach();
        cx.subscribe(&root.game_extra_args, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                this.save_game_options(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&root.game_migration_phrase, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            } else if matches!(event, InputEvent::Submitted) {
                this.confirm_game_migration(cx);
            }
        })
        .detach();
        for input in [
            root.game_data_path.clone(),
            root.game_cache_path.clone(),
            root.game_logs_path.clone(),
            root.game_device.clone(),
            root.game_join.clone(),
            root.game_open.clone(),
            root.game_cloud_profile.clone(),
        ] {
            cx.subscribe(&input, |this, _, event, cx| {
                if matches!(event, InputEvent::Changed) {
                    this.save_game_options(cx);
                    cx.notify();
                }
            })
            .detach();
        }
        cx.subscribe(&root.delete_confirm, |this, _, event, cx| {
            if matches!(event, InputEvent::Changed) {
                cx.notify();
            } else if matches!(event, InputEvent::Submitted) {
                if let Dialog::DeleteRecord { id } = this.dialog.clone() {
                    this.delete_inventory_record(id, cx);
                }
            }
        })
        .detach();

        root
    }

    pub fn demo(cx: &mut Context<Self>, backend: Backend) -> Self {
        let store = Store::in_memory().ok();
        let me_id = "U-Demo".to_string();
        let mut root = Self::with_backend(cx, backend, store, me_id, Screen::Main);
        root.conn = ConnState::Demo;
        root.demo = true;
        root
    }

    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.started {
            self.attach_window(window, cx);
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
                self.reload_thread(cx);
                self.mark_selected_read(cx);
            }
            self.events = self
                .store
                .as_ref()
                .map(|s| s.events(200))
                .unwrap_or_default();
            self.ensure_contact_selection();
            if self.page == Page::Worlds {
                self.reload_worlds(cx);
            }
            if self.page == Page::Discover {
                self.reload_discover(cx);
            }
            if self.page == Page::Status {
                self.load_server_status(cx);
            }
            if self.page == Page::Mods {
                self.load_demo_mods(cx);
            }
            if self.page == Page::Activity && self.activity_tab == ActivityTab::Events {
                self.load_community_events(cx);
            }
        }

        // These tickers follow the entity, not the window: while Resonitex is
        // in the tray the network and notifications must keep running.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let alive = this.update(cx, |root, cx| {
                    let mut changed = false;
                    if let Some(deadline) = root.banner_deadline {
                        if std::time::Instant::now() >= deadline {
                            root.banner = None;
                            root.banner_deadline = None;
                            changed = true;
                        }
                    }
                    // Rodio has no completion callback; its queue is empty once
                    // the decoded source has been fully consumed.
                    if root.audio.playing.is_some()
                        && root
                            .audio
                            .output
                            .as_ref()
                            .is_some_and(|output| output.player.empty())
                    {
                        root.audio.playing = None;
                        root.audio.paused = false;
                        root.audio.duration = None;
                        changed = true;
                    }
                    if root.voice_recorder.is_some() {
                        changed = true;
                    }
                    if changed {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        if let Some(rx) = self.ui_rx.take() {
            cx.spawn(async move |this, cx| {
                while let Ok(event) = rx.recv().await {
                    let alive = this.update(cx, |root, cx| {
                        root.on_ui_event(event, cx);
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        if !self.demo && self.prefs.auto_check_updates() {
            self.check_updates(cx);
        }

        if self.demo {
            self.load_cached(cx);
        } else if self.screen == Screen::Main {
            self.load_cached(cx);
            if self.page == Page::Inventory {
                self.load_inventory(cx);
            }
            if self.page == Page::Worlds {
                self.reload_worlds(cx);
            }
            if self.page == Page::Status {
                self.load_server_status(cx);
            }
            if self.page == Page::Mods {
                self.reload_mods(cx, false);
            }
            if self.page == Page::Activity && self.activity_tab == ActivityTab::Events {
                self.load_community_events(cx);
            }
        }

        self.attach_window(window, cx);
    }

    /// (Re)attach the persistent view to a window. Called once on startup and
    /// again when the tray opens a new window after a close-to-tray.
    pub(crate) fn attach_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.set_window_title("Resonitex");
        window.set_client_corner_radii(gpui::Corners::all(gpui::px(theme::WINDOW_RADIUS)));
        if let Some(tray) = cx.try_global::<crate::tray::TrayState>() {
            tray.set_accent();
        }
        self.window_active = window.is_window_active();

        let entity = cx.entity();
        window.on_window_should_close(cx, move |_window, cx| {
            let action = entity.read_with(cx, |root, _| root.prefs.close_action);
            let tray_available = cx
                .try_global::<crate::tray::TrayState>()
                .is_some_and(|tray| tray.available());
            tracing::debug!(?action, tray_available, "window close requested");
            if action == CloseAction::Tray && tray_available {
                let _ = entity.update(cx, |root, cx| {
                    root.window_active = false;
                    root.subscriptions.clear();
                    cx.notify();
                });
                cx.update_global::<HiddenRoot, _>(|hidden, _| hidden.0 = Some(entity.clone()));
                true
            } else {
                cx.quit();
                true
            }
        });

        let mut subscriptions = Vec::new();

        // Submissions that need the window for focus changes.
        let username = self.username_input.clone();
        let password = self.password_input.clone();
        subscriptions.push(cx.subscribe_in(
            &self.username_input,
            window,
            move |this, _, event, window, cx| {
                if matches!(event, InputEvent::Submitted) {
                    let _ = &username;
                    focus(&password, window, cx);
                    this.login_error = None;
                }
            },
        ));

        let password = self.password_input.clone();
        subscriptions.push(cx.subscribe_in(
            &self.password_input,
            window,
            move |this, _, event, window, cx| {
                if matches!(event, InputEvent::Submitted) {
                    let _ = &password;
                    if this.username_input.read(cx).text().trim().is_empty() {
                        focus(&this.username_input, window, cx);
                        this.login_error = Some(this.l10n.text("login-error-username-first"));
                        cx.notify();
                        return;
                    }
                    this.submit_login(window, cx);
                }
            },
        ));

        subscriptions.push(
            cx.subscribe_in(&self.totp_input, window, |this, _, event, _, cx| {
                if matches!(event, InputEvent::Submitted) {
                    this.submit_login_direct(cx);
                }
            }),
        );

        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            if this.window_active {
                this.mark_selected_read(cx);
            }
        }));

        subscriptions.push(cx.observe_keystrokes(|this, event, window, cx| {
            if this.page != Page::Inventory || this.screen != Screen::Main {
                return;
            }
            if !matches!(this.dialog, Dialog::None) || this.inventory_input_focused(window, cx) {
                return;
            }
            let keystroke = &event.keystroke;
            if !keystroke.modifiers.control || keystroke.modifiers.alt {
                return;
            }
            if keystroke.key.eq_ignore_ascii_case("c") {
                this.copy_inventory_selection(cx);
            } else if keystroke.key.eq_ignore_ascii_case("v") {
                this.paste_inventory_link(cx);
            }
        }));

        self.subscriptions = subscriptions;

        if self.screen == Screen::Login {
            focus(&self.username_input, window, cx);
        } else if self.page == Page::Chats {
            self.focus_composer(window, cx);
        }
    }

    fn on_ui_event(&mut self, event: UiEvent, cx: &mut Context<Self>) {
        match event {
            UiEvent::Net(event) => self.on_net(event, cx),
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
                cx.notify();
            }
            UiEvent::NotificationClicked { peer_id } => {
                self.selected_peer = Some(peer_id.clone());
                self.fetched_threads.remove(&peer_id);
                self.set_page(Page::Chats, cx);
                self.reload_thread(cx);
                if let Some(handle) = cx.windows().into_iter().next() {
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                }
                cx.notify();
            }
            UiEvent::Events(result) => {
                self.community_events_loading = false;
                match result {
                    Ok(events) => {
                        self.community_events = events;
                        self.community_events_error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "community events request failed");
                        self.community_events_error = Some(error);
                    }
                }
                cx.notify();
            }
            UiEvent::Discover { seq, result } => {
                if seq != self.discover_seq {
                    return;
                }
                self.discover_loading = false;
                match result {
                    Ok(items) => {
                        self.discover_items = items;
                        self.discover_error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "discover request failed");
                        self.discover_items.clear();
                        self.discover_error = Some(error);
                    }
                }
                if let Some(selected) = self.discover_selected.clone()
                    && !self
                        .discover_items
                        .iter()
                        .any(|item| item.key() == selected)
                {
                    self.discover_selected = None;
                }
                let thumbnails: Vec<String> = self
                    .discover_items
                    .iter()
                    .filter_map(|item| item.thumbnail.clone())
                    .collect();
                for url in thumbnails {
                    self.ensure_asset_image(&url);
                }
                cx.notify();
            }
            UiEvent::Mods(event) => self.on_mods_event(event, cx),
            UiEvent::ModsPathPicked(path) => {
                if let Some(path) = path {
                    self.prefs.mods_path = Some(path.display().to_string());
                    self.prefs.mods_auto_discovered = false;
                    self.prefs.save();
                    self.mods_loaded = false;
                    self.reload_mods(cx, false);
                }
                cx.notify();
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
                self.send_media_data(peer_id, filename, mime, data, duration_ms, cx);
            }
            UiEvent::Avatar {
                user_id,
                url,
                format,
                bytes,
            } => {
                self.avatar_pending.remove(&user_id);
                let image = decode_image(&format, &bytes);
                if let Some(image) = image {
                    if let Some(store) = &self.store {
                        store.save_avatar(&user_id, &url, &format, &bytes);
                    }
                    self.avatars.insert(user_id, Arc::new(image));
                    cx.notify();
                }
            }
            UiEvent::AssetImageFailed { url } => {
                self.asset_image_pending.remove(&url);
                self.retry_asset_image(url, cx);
            }
            UiEvent::AssetImage { url, format, bytes } => {
                self.asset_image_pending.remove(&url);
                if let Some(image) = decode_image(&format, &bytes) {
                    if let Some(store) = &self.store {
                        store.save_image(&url, &format, &bytes);
                    }
                    if let Some(dims) = crate::inventory::image_dimensions(&bytes) {
                        self.asset_image_dims.insert(url.clone(), dims);
                    }
                    self.asset_images.insert(url.clone(), Arc::new(image));
                    self.asset_image_retries.remove(&url);
                    self.asset_image_retry_at.remove(&url);
                    if self.panorama_url.as_deref() == Some(url.as_str()) {
                        self.prepare_panorama(cx);
                    }
                    cx.notify();
                } else {
                    tracing::debug!(%url, format, "asset image could not be decoded");
                    self.retry_asset_image(url, cx);
                }
            }
            UiEvent::UploadPicked(path) => {
                let Some(path) = path else {
                    return;
                };
                if self.inventory_path.is_empty() {
                    return;
                }
                self.inventory_upload = Some(UploadView {
                    stage: UploadStage::Reading,
                    done: 0,
                    total: 1,
                });
                self.net.send(Command::UploadInventory {
                    path: self.inventory_path.clone(),
                    local: path,
                });
                cx.notify();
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
                cx.notify();
            }
            UiEvent::AudioReady { id, url, bytes } => {
                self.audio.loading = None;
                self.audio.error = None;
                self.play_audio_bytes(&id, &url, bytes);
                cx.notify();
            }
            UiEvent::AudioFailed { id, error } => {
                if self.audio.loading.as_deref() == Some(id.as_str()) {
                    self.audio.loading = None;
                }
                self.audio.error = Some(error.clone());
                self.notify_error(error);
                cx.notify();
            }
            UiEvent::GamePathPicked { field, path } => {
                let text = path.display().to_string();
                match field {
                    crate::game::GamePathField::Data => self
                        .game_data_path
                        .update(cx, |input, cx| input.set_text(text, cx)),
                    crate::game::GamePathField::Cache => self
                        .game_cache_path
                        .update(cx, |input, cx| input.set_text(text, cx)),
                    crate::game::GamePathField::Logs => self
                        .game_logs_path
                        .update(cx, |input, cx| input.set_text(text, cx)),
                }
                self.save_game_options(cx);
                cx.notify();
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
                cx.notify();
            }
            UiEvent::GameMigrationDone {
                result,
                data_to,
                cache_to,
            } => {
                self.game_migration.running = false;
                match result {
                    Ok(report) => {
                        self.game_migration.copied = report.bytes;
                        self.game_migration.total = report.bytes;
                        self.game_migration.error = None;
                        let data_text = data_to.display().to_string();
                        let cache_text = cache_to.display().to_string();
                        self.game_data_path
                            .update(cx, |input, cx| input.set_text(data_text, cx));
                        self.game_cache_path
                            .update(cx, |input, cx| input.set_text(cache_text, cx));
                        self.game.data_dir = Some(data_to);
                        self.game.cache_dir = Some(cache_to);
                        self.game_migration_confirm = false;
                        self.save_game_options(cx);
                        let files = report.files.to_string();
                        let bytes = format::bytes(report.bytes);
                        self.notify_info(self.l10n.text_with(
                            "game-migration-done",
                            &[("files", files.as_str()), ("bytes", bytes.as_str())],
                        ));
                    }
                    Err(error) => {
                        self.game_migration.error = Some(error.clone());
                        self.notify_error(
                            self.l10n
                                .text_with("game-migration-failed", &[("error", error.as_str())]),
                        );
                    }
                }
                cx.notify();
            }
        }
    }

    fn on_net(&mut self, event: net::Event, cx: &mut Context<Self>) {
        match event {
            net::Event::LoginOk {
                user_id,
                token,
                username,
            } => {
                self.login_busy = false;
                self.login_error = None;
                self.password_input.update(cx, |input, cx| input.clear(cx));
                self.totp_input.update(cx, |input, cx| input.clear(cx));
                self.show_totp = false;
                self.prefs.set_auth(&user_id, &token, &username);
                self.store = Store::open(user_db_path(&user_id)).ok();
                self.me_id = user_id;
                self.reset_data();
                self.screen = Screen::Main;
                self.conn = ConnState::Connecting;
                self.load_cached(cx);
                if self.page == Page::Inventory {
                    self.load_inventory(cx);
                }
                if self.page == Page::Worlds {
                    self.reload_worlds(cx);
                }
                if self.page == Page::Discover {
                    self.reload_discover(cx);
                }
                if self.page == Page::Status {
                    self.load_server_status(cx);
                }
                if self.page == Page::Mods && !self.mods_loaded {
                    self.reload_mods(cx, false);
                }
                self.notify_info(self.l10n.text("notice-signed-in"));
            }
            net::Event::LoginFailed(error) => {
                self.login_busy = false;
                let raw = error.to_string().to_ascii_lowercase();
                self.show_totp =
                    raw.contains("totp") || raw.contains("2fa") || raw.contains("two-factor");
                self.login_error = Some(self.login_error_text(&error));
                cx.notify();
            }
            net::Event::LoggedOut => {
                self.prefs.clear_auth();
                self.reset_data();
                self.store = None;
                self.screen = Screen::Login;
                self.conn = ConnState::Offline;
                self.login_error = Some(self.l10n.text("login-error-session-expired"));
                self.banner = None;
            }
            net::Event::Me(user) => {
                if self.me_id.is_empty() {
                    self.me_id = user.id.clone();
                }
                if let Some(icon) = user.profile.as_ref().and_then(|p| p.icon_asset_url()) {
                    self.ensure_avatar(&user.id, &icon);
                }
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
                    self.profile_tagline.update(cx, |input, cx| {
                        input.set_text(profile.tagline.clone().unwrap_or_default(), cx)
                    });
                    self.profile_bio.update(cx, |input, cx| {
                        input.set_text(profile.description.clone().unwrap_or_default(), cx)
                    });
                }
                self.me = Some(user);
                self.screen = Screen::Main;
                cx.notify();
            }
            net::Event::Contacts(contacts) => {
                let first_load = !self.loaded_once;
                if let Some(store) = &self.store {
                    store.upsert_contacts(&contacts);
                }
                self.apply_contacts(contacts, first_load, self.window_active, cx);
                cx.notify();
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
                self.apply_contacts(contacts, false, self.window_active, cx);
            }
            net::Event::ContactsDone => {
                self.loaded_once = true;
                if matches!(self.conn, ConnState::Connecting) {
                    self.conn = ConnState::Connected;
                }
                cx.notify();
            }
            net::Event::Telemetry { users, sessions } => {
                self.telemetry = Some((users, sessions));
                cx.notify();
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
                    self.reload_thread(cx);
                    if self.window_active {
                        self.mark_selected_read(cx);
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
                cx.notify();
            }
            net::Event::Sent(message) => {
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, std::slice::from_ref(&message));
                }
                if self.selected_peer.as_deref() == Some(message.counter_party(&self.me_id)) {
                    self.reload_thread(cx);
                }
                self.refresh_threads();
                cx.notify();
            }
            net::Event::Read { ids, recipient } => {
                if let Some(store) = &self.store {
                    store.mark_read(&ids);
                }
                if self.selected_peer.as_deref() == Some(recipient.as_str()) {
                    self.reload_thread(cx);
                }
                cx.notify();
            }
            net::Event::Status(status) => {
                self.apply_status(status, self.window_active, cx);
            }
            net::Event::Session(session) => {
                if let Some(id) = session.session_id.clone() {
                    let known = self
                        .sessions_list
                        .iter()
                        .any(|known| known.session_id.as_deref() == Some(id.as_str()));
                    if let Some(index) = self
                        .sessions_list
                        .iter()
                        .position(|known| known.session_id.as_deref() == Some(id.as_str()))
                    {
                        self.sessions_list[index] = session.clone();
                    } else if session.is_live() {
                        self.sessions_list.push(session.clone());
                    }
                    if !known && session.is_live() {
                        self.log_session_event("event-session-opened", &session);
                    }
                    self.sessions.insert(id, session);
                    self.recompute_presence(cx);
                    cx.notify();
                }
            }
            net::Event::SessionRemoved(id) => {
                let removed = self
                    .sessions_list
                    .iter()
                    .find(|session| session.session_id.as_deref() == Some(id.as_str()))
                    .cloned();
                if let Some(session) = removed {
                    self.log_session_event("event-session-ended", &session);
                }
                self.sessions_list
                    .retain(|session| session.session_id.as_deref() != Some(id.as_str()));
                if self
                    .selected_session
                    .as_ref()
                    .is_some_and(|session| session.session_id.as_deref() == Some(id.as_str()))
                {
                    self.selected_session = None;
                }
                self.sessions.remove(&id);
                self.recompute_presence(cx);
                cx.notify();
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
                        self.reload_thread(cx);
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
                        self.reload_thread(cx);
                        self.mark_selected_read(cx);
                    }
                    self.refresh_threads();
                }
                cx.notify();
            }
            net::Event::ThreadFailed { peer_id, error } => {
                self.fetched_threads.remove(&peer_id);
                self.thread_loading = false;
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                if self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                    self.reload_thread(cx);
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::SearchResults { query, users } => {
                if query == self.add_search.read(cx).text().trim() {
                    self.add_busy = false;
                    self.add_results = users;
                } else if query.starts_with("U-") {
                    if let Some(user) = users.first() {
                        self.apply_user_profile(user, cx);
                    }
                }
                cx.notify();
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
                if reason.contains("401") || reason.contains("403") {
                    self.on_net(net::Event::LoggedOut, cx);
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
                cx.notify();
            }
            net::Event::SendFailed { id } => {
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Failed);
                }
                self.reload_thread(cx);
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
                cx.notify();
            }
            net::Event::MediaFailed { id, error } => {
                tracing::warn!(%error, %id, "media message failed");
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Failed);
                }
                self.media_progress = None;
                self.reload_thread(cx);
                self.notify_error(self.l10n.text("media-failed"));
                cx.notify();
            }
            net::Event::MediaSent { id, thumbnail } => {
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
                    self.reload_thread(cx);
                }
                cx.notify();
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
                cx.notify();
            }
            net::Event::ProfileFailed(error) => {
                self.profile_saving = false;
                tracing::warn!(%error, "profile update failed");
                self.notify_error(self.l10n.text("profile-save-failed"));
                cx.notify();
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
                    cx.notify();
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
                    cx.notify();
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
                cx.notify();
            }
            net::Event::InventoryLink {
                owner,
                owner_name,
                path,
                label,
            } => {
                self.inventory_owner = owner.clone();
                self.inventory_owner_name = (!owner_name.is_empty()).then_some(owner_name);
                self.inventory_read_only = owner != self.me_id;
                self.inventory_root_path = path.clone();
                self.inventory_path = path;
                self.inventory_root_label = label;
                self.inventory_records.clear();
                self.inventory_selected = None;
                self.inventory_storage = None;
                self.inventory_upload = None;
                self.load_inventory(cx);
                cx.notify();
            }
            net::Event::InventoryFailed { path, error } => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                let upload_failed = self.inventory_upload.is_some();
                self.inventory_upload = None;
                let text = self.error_text(&error);
                if upload_failed {
                    self.desktop_notify(
                        NotificationKind::InventoryUpload,
                        self.l10n.text("notifications-upload-failed-title"),
                        notification_text(&text, 180),
                        self.window_active,
                    );
                }
                if path == self.inventory_path {
                    self.inventory_loading = false;
                    self.inventory_error = Some(text.clone());
                    self.notify_error(text);
                }
                cx.notify();
            }
            net::Event::InventoryStorage(storage) => {
                self.inventory_storage = Some(storage);
                cx.notify();
            }
            net::Event::InventoryProgress {
                path,
                stage,
                done,
                total,
            } => {
                if path == self.inventory_path {
                    self.inventory_upload = Some(UploadView { stage, done, total });
                }
                cx.notify();
            }
            net::Event::InventoryUploaded { path, record } => {
                self.inventory_upload = None;
                if path == self.inventory_path {
                    let kind = record.kind();
                    self.inventory_selected = Some(record.id.clone());
                    self.load_inventory(cx);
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
                cx.notify();
            }
            net::Event::InventoryDeleted { path } => {
                self.inventory_upload = None;
                if path == self.inventory_path {
                    self.inventory_selected = None;
                    self.load_inventory(cx);
                    self.notify_info(self.l10n.text("inventory-deleted"));
                }
                cx.notify();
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
                            self.worlds.push(record);
                        }
                    }
                } else {
                    self.worlds = records;
                }
                self.finish_worlds_loaded(cx);
            }
            net::Event::MyWorlds { seq, records } => {
                if seq != self.worlds_seq {
                    return;
                }
                self.worlds_loading = false;
                self.worlds_error = None;
                self.worlds_offset = 0;
                self.worlds_has_more = false;
                let query = self.world_search.read(cx).text().trim().to_string();
                self.worlds = filter_and_sort_my_worlds(records, &query);
                self.finish_worlds_loaded(cx);
            }
            net::Event::WorldsFailed { seq, error } => {
                if seq != self.worlds_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                self.worlds_loading = false;
                self.sessions_loading = false;
                let text = self.error_text(&error);
                self.worlds_error = Some(text.clone());
                self.notify_error(text);
                cx.notify();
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
                cx.notify();
            }
            net::Event::WorldDetailFailed { seq, error } => {
                if seq != self.world_detail_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                self.world_detail_loading = false;
                let text = self.error_text(&error);
                self.notify_error(text);
                cx.notify();
            }
            net::Event::Sessions { seq, sessions } => {
                if seq != self.sessions_seq {
                    return;
                }
                self.sessions_loading = false;
                self.sessions_error = None;
                self.sessions_list = sessions;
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
                    if let Some(session) = self.visible_sessions(cx).first().cloned() {
                        self.open_session(session, cx);
                        self.world_preview_open = false;
                    }
                }
                cx.notify();
            }
            net::Event::SessionsFailed { seq, error } => {
                if seq != self.sessions_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                self.sessions_loading = false;
                let text = self.error_text(&error);
                self.sessions_error = Some(text.clone());
                self.notify_error(text);
                cx.notify();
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
                cx.notify();
            }
            net::Event::SessionDetailFailed { seq, error } => {
                if seq != self.session_detail_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
                    return;
                }
                self.session_detail_loading = false;
                let text = self.error_text(&error);
                self.notify_error(text);
                cx.notify();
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
                self.status_data = Some(status);
                cx.notify();
            }
            net::Event::ServerStatusFailed { seq, error } => {
                if seq != self.status_seq {
                    return;
                }
                self.status_loading = false;
                let text = self.error_text(&error);
                self.status_error = Some(text.clone());
                self.notify_error(text);
                cx.notify();
            }
            net::Event::Error(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut, cx);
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
        self.statuses.clear();
        self.sessions.clear();
        self.live_statuses.clear();
        self.threads.clear();
        self.thread_messages.clear();
        self.selected_peer = None;
        self.page_contact = None;
        self.fetched_threads.clear();
        self.loaded_once = false;
        self.contact_state.clear();
        self.events.clear();
        self.avatars.clear();
        self.avatar_pending.clear();
        self.asset_images.clear();
        self.asset_image_dims.clear();
        self.asset_image_pending.clear();
        self.asset_image_failed.clear();
        self.asset_image_retries.clear();
        self.asset_image_retry_at.clear();
        self.inventory_records.clear();
        self.inventory_owner = self.me_id.clone();
        self.inventory_owner_name = None;
        self.inventory_root_path = "Inventory".into();
        self.inventory_root_label = "Inventory".into();
        self.inventory_read_only = false;
        self.inventory_parents.clear();
        self.inventory_path = "Inventory".into();
        self.inventory_selected = None;
        self.inventory_loading = false;
        self.inventory_error = None;
        self.inventory_storage = None;
        self.inventory_upload = None;
        self.audio = AudioState::default();
        self.status_data = None;
        self.status_loading = false;
        self.status_error = None;
        self.status_incidents_seen = None;
        self.worlds.clear();
        self.worlds_loading = false;
        self.worlds_error = None;
        self.worlds_offset = 0;
        self.worlds_has_more = false;
        self.selected_world = None;
        self.world_preview_open = false;
        self.world_detail_loading = false;
        self.sessions_list.clear();
        self.sessions_loading = false;
        self.sessions_error = None;
        self.selected_session = None;
        self.session_detail_loading = false;
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_drag = None;
        self.panorama_url = None;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_frame_at = None;
        self.profile_requested.clear();
    }

    fn load_cached(&mut self, cx: &mut Context<Self>) {
        let Some(store) = &self.store else {
            return;
        };
        self.contacts = store.cached_contacts();
        self.events = store.events(200);
        self.rebuild_people();
        for contact in self.contacts.clone() {
            if let Some(url) = contact.profile.as_ref().and_then(|p| p.icon_asset_url()) {
                self.ensure_avatar(&contact.id, &url);
            }
        }
        self.refresh_threads();
        self.ensure_contact_selection();
        cx.notify();
    }

    fn apply_contacts(
        &mut self,
        contacts: Vec<Contact>,
        first_load: bool,
        window_active: bool,
        cx: &mut Context<Self>,
    ) {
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
        cx.notify();
    }

    pub(crate) fn rebuild_people(&mut self) {
        let mut people: HashMap<String, Person> = HashMap::new();
        for contact in &self.contacts {
            let (meta, presence, registered_at) = match self.people.get(&contact.id) {
                Some(existing) => (
                    existing.meta.clone(),
                    existing.presence.clone(),
                    existing.registered_at,
                ),
                None => (
                    self.store
                        .as_ref()
                        .map(|s| s.contact_meta(&contact.id))
                        .unwrap_or_default(),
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
    }

    fn apply_user_profile(&mut self, user: &User, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn apply_status(&mut self, status: Status, window_active: bool, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn recompute_presence(&mut self, cx: &mut Context<Self>) {
        self.recompute_presence_inner();
        cx.notify();
    }

    fn recompute_presence_inner(&mut self) {
        let ids: Vec<String> = self.people.keys().cloned().collect();
        for id in ids {
            let presence = self.resolve_presence(&id);
            if let Some(person) = self.people.get_mut(&id) {
                person.presence = presence;
            }
        }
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
            return;
        };
        if self.me_id.is_empty() {
            self.threads.clear();
            return;
        }
        let rows: Vec<ThreadRow> = store.threads(&self.me_id);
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

    pub(crate) fn select_peer(
        &mut self,
        peer: String,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let changed = self.selected_peer.as_deref() != Some(peer.as_str());
        if changed {
            self.stash_composer_draft(cx);
            let draft = self.composer_drafts.get(&peer).cloned().unwrap_or_default();
            self.composer
                .update(cx, |input, cx| input.set_text(draft, cx));
        }
        self.selected_peer = Some(peer.clone());
        self.page = Page::Chats;
        self.detail_open = true;
        self.note_editing = false;
        self.ensure_person(&peer);
        self.reload_thread(cx);
        self.mark_selected_read(cx);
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
        self.chat_scroll.scroll_to_bottom();
        if changed {
            if let Some(window) = window {
                self.focus_composer(window, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn open_thread(
        &mut self,
        peer: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_peer(peer, Some(window), cx);
    }

    pub(crate) fn reload_thread(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.selected_peer.clone() else {
            self.thread_messages.clear();
            return;
        };
        let Some(store) = &self.store else {
            self.thread_messages.clear();
            return;
        };
        self.thread_messages = store.messages_between(&peer, MESSAGE_LIMIT);
        self.chat_scroll.scroll_to_bottom();
        cx.notify();
    }

    pub(crate) fn mark_selected_read(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Chats {
            return;
        }
        let (Some(peer), Some(store)) = (self.selected_peer.clone(), &self.store) else {
            return;
        };
        let ids = store.unread_ids_from(&peer, &self.me_id);
        if ids.is_empty() {
            return;
        }
        store.mark_read(&ids);
        self.net.send(Command::MarkRead { peer_id: peer, ids });
        self.refresh_threads();
        cx.notify();
    }

    fn stash_composer_draft(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.read(cx).text().to_string();
        if text.is_empty() {
            self.composer_drafts.remove(&peer);
        } else {
            self.composer_drafts.insert(peer, text);
        }
    }

    fn sync_composer_draft(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.read(cx).text().to_string();
        if text.is_empty() {
            self.composer_drafts.remove(&peer);
        } else {
            self.composer_drafts.insert(peer, text);
        }
    }

    pub(crate) fn send_current(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.read(cx).text().trim().to_string();
        if text.is_empty() {
            return;
        }
        if self.send_to(&peer, &text, cx) {
            self.composer_drafts.remove(&peer);
            self.composer.update(cx, |input, cx| input.clear(cx));
        }
    }

    pub(crate) fn send_to(&mut self, peer: &str, text: &str, cx: &mut Context<Self>) -> bool {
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
            self.spawn_send_timeout(id, cx);
        }
        self.reload_thread(cx);
        self.refresh_threads();
        self.chat_scroll.scroll_to_bottom();
        cx.notify();
        true
    }

    pub(crate) fn save_profile(&mut self, cx: &mut Context<Self>) {
        if self.profile_saving {
            return;
        }
        let tagline = self.profile_tagline.read(cx).text().trim().to_string();
        let description = self.profile_bio.read(cx).text().trim().to_string();
        if self.demo {
            if let Some(me) = self.me.as_mut() {
                let profile = me.profile.get_or_insert_with(Default::default);
                profile.tagline = Some(tagline.clone()).filter(|value| !value.is_empty());
                profile.description = Some(description.clone()).filter(|value| !value.is_empty());
            }
            self.notify_info(self.l10n.text("profile-saved"));
            cx.notify();
            return;
        }
        self.profile_saving = true;
        self.net.send(Command::UpdateProfile {
            tagline: Some(tagline),
            description: Some(description),
        });
        cx.notify();
    }

    pub(crate) fn ensure_profile_worlds(&mut self, user_id: &str, cx: &mut Context<Self>) {
        if self.profile_worlds_for.as_deref() == Some(user_id) {
            return;
        }
        self.profile_worlds_for = Some(user_id.to_string());
        self.profile_worlds.clear();
        self.profile_worlds_error = None;
        if self.demo {
            self.profile_worlds_loading = false;
            cx.notify();
            return;
        }
        self.profile_worlds_loading = true;
        self.profile_worlds_seq += 1;
        self.net.send(Command::LoadUserWorlds {
            seq: self.profile_worlds_seq,
            user_id: user_id.to_string(),
        });
        cx.notify();
    }

    pub(crate) fn start_media_picker(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                .add_filter("Audio", &["wav", "ogg", "mp3", "flac"])
                .add_filter("All files", &["*"])
                .pick_file();
            if let Some(path) = path {
                let _ = tx.send_blocking(UiEvent::MediaPicked {
                    peer_id: peer,
                    path,
                });
            }
        });
        cx.notify();
    }

    pub(crate) fn toggle_voice(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            match recorder.stop() {
                Ok((data, duration_ms)) => {
                    self.send_media_data(
                        self.selected_peer.clone().unwrap_or_default(),
                        "voice.wav".into(),
                        "audio/wav".into(),
                        data,
                        Some(duration_ms),
                        cx,
                    );
                }
                Err(error) => {
                    tracing::warn!(%error, "voice recording failed");
                    self.notify_error(self.l10n.text("media-mic-unavailable"));
                }
            }
        } else {
            match crate::voice::VoiceRecorder::start() {
                Ok(recorder) => {
                    self.voice_recorder = Some(recorder);
                    self.notify_info(self.l10n.text("media-recording"));
                }
                Err(error) => {
                    tracing::warn!(%error, "could not start the microphone");
                    self.notify_error(self.l10n.text("media-mic-unavailable"));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn cancel_voice(&mut self, cx: &mut Context<Self>) {
        if let Some(recorder) = self.voice_recorder.take() {
            recorder.cancel();
            cx.notify();
        }
    }

    fn send_media_data(
        &mut self,
        peer_id: String,
        filename: String,
        mime: String,
        data: Vec<u8>,
        duration_ms: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if peer_id.is_empty() || self.me_id.is_empty() {
            return;
        }
        let limit = if duration_ms.is_some() {
            10 * 1024 * 1024
        } else {
            25 * 1024 * 1024
        };
        if data.len() > limit {
            self.notify_error(self.l10n.text("media-too-large"));
            return;
        }
        let id = format!("MSG-{}", uuid::Uuid::new_v4());
        let at = Utc::now();
        let machine_id = resonite_api::device_uid(&self.prefs.machine_id);
        let (upload, kind) = match crate::inventory::prepare_message_media(
            &self.me_id,
            &machine_id,
            &id,
            &filename,
            &mime,
            data,
            duration_ms,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                tracing::warn!(%error, "could not prepare media message");
                self.notify_error(self.l10n.text("media-failed"));
                return;
            }
        };
        // Show an image immediately from the bytes the user picked; the
        // source asset is not on the archive yet, so waiting for the remote
        // thumbnail would 404 during the upload and stay failed.
        if let Some(url) = upload
            .record
            .image_url()
            .or_else(|| upload.record.thumbnail_url())
            && let Some(asset) = upload.assets.first()
            && let Some(format) = detect_format(&asset.data, &url)
            && let Some(image) = decode_image(format, &asset.data)
        {
            if let Some(dims) = crate::inventory::image_dimensions(&asset.data) {
                self.asset_image_dims.insert(url.clone(), dims);
            }
            self.asset_images.insert(url.clone(), Arc::new(image));
            self.asset_image_failed.remove(&url);
            self.asset_image_retries.remove(&url);
            self.asset_image_retry_at.remove(&url);
        }
        let body = match serde_json::to_string(&upload.record) {
            Ok(body) => body,
            Err(error) => {
                tracing::warn!(%error, "could not serialize media record");
                self.notify_error(self.l10n.text("media-failed"));
                return;
            }
        };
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
            self.reload_thread(cx);
            self.refresh_threads();
            self.chat_scroll.scroll_to_bottom();
            cx.notify();
            return;
        }
        self.media_progress = Some(MediaProgressView {
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        self.net.send(Command::SendMedia {
            peer_id,
            id: id.clone(),
            at,
            upload,
            kind,
        });
        self.spawn_media_timeout(id, cx);
        self.reload_thread(cx);
        self.refresh_threads();
        self.chat_scroll.scroll_to_bottom();
        cx.notify();
    }

    fn spawn_media_timeout(&self, id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(120))
                .await;
            let _ = this.update(cx, |root, cx| {
                let failed = root
                    .store
                    .as_ref()
                    .map(|store| store.mark_failed_if_pending(&id))
                    .unwrap_or(false);
                if failed {
                    root.media_progress = None;
                    root.reload_thread(cx);
                    root.refresh_threads();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn spawn_send_timeout(&self, id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            let _ = this.update(cx, |root, cx| {
                let failed = root
                    .store
                    .as_ref()
                    .map(|store| store.mark_failed_if_pending(&id))
                    .unwrap_or(false);
                if failed {
                    root.reload_thread(cx);
                    root.refresh_threads();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn retry_message(&mut self, id: &str, cx: &mut Context<Self>) {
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
            self.spawn_send_timeout(id.to_string(), cx);
        }
        self.reload_thread(cx);
        self.refresh_threads();
        cx.notify();
    }

    pub(crate) fn load_server_status(&mut self, cx: &mut Context<Self>) {
        self.status_seq += 1;
        let seq = self.status_seq;
        self.status_loading = true;
        self.status_error = None;
        if self.demo {
            self.status_data = Some(crate::demo::server_status());
            self.status_loading = false;
        } else {
            self.net.send(Command::LoadServerStatus { seq });
        }
        cx.notify();
    }

    pub(crate) fn sessions_for_world(&self, world: &Record) -> Vec<Session> {
        let Some(owner) = world.owner_id.as_deref() else {
            return Vec::new();
        };
        self.sessions_list
            .iter()
            .filter(|session| {
                session.world_ref().is_some_and(|(session_owner, record)| {
                    session_owner == owner && record == world.id
                })
            })
            .cloned()
            .collect()
    }

    pub(crate) fn set_world_category(&mut self, category: WorldCategory, cx: &mut Context<Self>) {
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
        self.reload_worlds(cx);
    }

    pub(crate) fn reload_worlds(&mut self, cx: &mut Context<Self>) {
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
            self.load_demo_worlds(cx);
            return;
        }

        if self.world_category.is_sessions() {
            self.worlds_loading = false;
            self.load_sessions(cx, true);
        } else if self.world_category == WorldCategory::Mine {
            self.worlds.clear();
            self.load_sessions(cx, false);
            self.worlds_seq += 1;
            self.net.send(Command::LoadMyWorlds {
                seq: self.worlds_seq,
            });
        } else if self.world_category.is_group_worlds() {
            self.load_sessions(cx, false);
            self.worlds_seq += 1;
            self.net.send(Command::LoadGroupWorlds {
                seq: self.worlds_seq,
            });
        } else {
            self.load_sessions(cx, false);
            self.request_worlds(0, false, cx);
        }
        cx.notify();
    }

    fn request_worlds(&mut self, offset: u32, append: bool, cx: &mut Context<Self>) {
        self.worlds_seq += 1;
        self.worlds_offset = offset;
        if !append {
            self.worlds.clear();
        }
        self.worlds_loading = true;
        self.worlds_error = None;
        let search = self.world_search_request(cx, offset);
        self.net.send(Command::LoadWorlds {
            seq: self.worlds_seq,
            search,
            append,
        });
    }

    pub(crate) fn load_more_worlds(&mut self, cx: &mut Context<Self>) {
        if self.worlds_loading || self.world_category.is_sessions() {
            return;
        }
        if self.world_category.is_group_worlds() || self.world_category == WorldCategory::Mine {
            return;
        }
        self.request_worlds(self.worlds.len() as u32, true, cx);
        cx.notify();
    }

    fn finish_worlds_loaded(&mut self, cx: &mut Context<Self>) {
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
            self.open_world(record, cx);
            // Auto-selection fills the wide preview column, but it should not
            // open the compact master-detail page.
            self.world_preview_open = false;
        }
        cx.notify();
    }

    fn world_search_request(&self, cx: &mut Context<Self>, offset: u32) -> WorldSearch {
        let query = self.world_search.read(cx).text().trim().to_string();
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

    fn load_sessions(&mut self, cx: &mut Context<Self>, clear: bool) {
        if clear {
            self.sessions_list.clear();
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
        cx.notify();
    }

    pub(crate) fn visible_sessions(&self, cx: &App) -> Vec<Session> {
        let query = self.world_search.read(cx).text().trim().to_lowercase();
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
        sessions.sort_by(|a, b| {
            b.user_count()
                .cmp(&a.user_count())
                .then_with(|| a.name().to_lowercase().cmp(&b.name().to_lowercase()))
        });
        sessions
    }

    pub(crate) fn toggle_include_ended(&mut self, cx: &mut Context<Self>) {
        self.session_filters.include_ended = !self.session_filters.include_ended;
        if self.world_category.is_sessions() {
            self.reload_worlds(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn cycle_min_active_users(&mut self, cx: &mut Context<Self>) {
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
            self.reload_worlds(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn toggle_empty_headless(&mut self, cx: &mut Context<Self>) {
        self.session_filters.include_empty_headless = !self.session_filters.include_empty_headless;
        if self.world_category.is_sessions() {
            self.reload_worlds(cx);
        } else {
            cx.notify();
        }
    }

    pub(crate) fn open_world(&mut self, record: Record, cx: &mut Context<Self>) {
        self.selected_session = None;
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_url = None;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_frame_at = None;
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
        cx.notify();
    }

    pub(crate) fn open_session(&mut self, session: Session, cx: &mut Context<Self>) {
        self.selected_world = None;
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_url = None;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_frame_at = None;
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
        cx.notify();
    }

    pub(crate) fn close_world_preview(&mut self, cx: &mut Context<Self>) {
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.panorama_url = None;
        self.panorama_source = None;
        self.panorama_frame = None;
        self.panorama_frame_at = None;
        cx.notify();
    }

    pub(crate) fn panorama_drag_start(&mut self, at: Point<Pixels>) {
        self.panorama_drag = Some(at);
    }

    pub(crate) fn panorama_drag_move(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(previous) = self.panorama_drag else {
            return;
        };
        let dx: f32 = (at.x - previous.x).into();
        let dy: f32 = (at.y - previous.y).into();
        // Drag the photograph, not the camera: moving the pointer right shows
        // what is to the left, which is the natural scroll direction.
        self.panorama_yaw = (self.panorama_yaw - dx * 0.34).rem_euclid(360.0);
        self.panorama_pitch = (self.panorama_pitch + dy * 0.24).clamp(-55.0, 55.0);
        self.panorama_drag = Some(at);

        // A pointer can emit far more than 60 moves per second. Re-project at
        // most ~30 times while dragging; the release always renders the sharp
        // frame, so skipping intermediate frames is invisible.
        let due = self
            .panorama_frame_at
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(24));
        if due {
            self.render_panorama_frame(cx, true);
            // Do not repaint the whole explorer for pointer events that did
            // not produce a new panorama frame. At 120–240 Hz that alone was
            // the largest source of drag stutter.
            cx.notify();
        }
    }

    pub(crate) fn reset_panorama(&mut self, cx: &mut Context<Self>) {
        self.panorama_yaw = 0.0;
        self.panorama_pitch = 0.0;
        self.render_panorama_frame(cx, false);
        cx.notify();
    }

    pub(crate) fn prepare_panorama(&mut self, cx: &mut Context<Self>) {
        let Some(url) = self.preview_image_url() else {
            self.panorama_url = None;
            self.panorama_source = None;
            self.panorama_frame = None;
            return;
        };
        if self.panorama_url.as_deref() == Some(url.as_str())
            && self.panorama_source.is_some()
            && self.panorama_frame.is_some()
        {
            return;
        }
        self.panorama_url = Some(url.clone());
        self.panorama_source = None;
        self.panorama_frame = None;
        self.ensure_asset_image(&url);
        let Some(image) = self.asset_images.get(&url).cloned() else {
            return;
        };
        let Some(source) = crate::ui::panorama::Equirect::from_image(&image) else {
            return;
        };
        self.panorama_source = Some(Arc::new(source));
        self.render_panorama_frame(cx, false);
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

    fn render_panorama_frame(&mut self, _cx: &mut Context<Self>, dragging: bool) {
        let Some(source) = self.panorama_source.clone() else {
            return;
        };
        // While dragging, a small frame is upscaled behind the pointer; the
        // release always renders the sharp one. 256 wide keeps the CPU
        // projection near ~3 ms even on a low-power laptop.
        let (width, height) = if dragging { (256, 138) } else { (640, 345) };
        self.panorama_frame = Some(crate::ui::panorama::render(
            &source,
            self.panorama_yaw,
            self.panorama_pitch,
            82.0,
            width,
            height,
        ));
        self.panorama_frame_at = Some(std::time::Instant::now());
    }

    pub(crate) fn finish_panorama_drag(&mut self, cx: &mut Context<Self>) {
        self.panorama_drag = None;
        self.render_panorama_frame(cx, false);
        cx.notify();
    }

    pub(crate) fn copy_world_link(&mut self, world: &Record, cx: &mut Context<Self>) {
        if let Some(url) = world.resrec_url() {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            self.notify_info(self.l10n.text("worlds-link-copied"));
            cx.notify();
        }
    }

    pub(crate) fn copy_session_link(&mut self, session: &Session, cx: &mut Context<Self>) {
        if let Some(url) = session.session_url() {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            self.notify_info(self.l10n.text("worlds-link-copied"));
            cx.notify();
        }
    }

    pub(crate) fn launch_world(&mut self, world: &Record, cx: &mut Context<Self>) {
        if let Some(url) = world.resrec_url() {
            cx.open_url(&url);
        }
    }

    pub(crate) fn launch_session(&mut self, session: &Session, cx: &mut Context<Self>) {
        if let Some(url) = session.session_url() {
            cx.open_url(&url);
        }
    }

    pub(crate) fn open_world_web(&mut self, world: &Record, cx: &mut Context<Self>) {
        let Some(owner) = world.owner_id.as_deref() else {
            return;
        };
        cx.open_url(&format!(
            "https://go.resonite.com/world/{owner}/{}",
            world.id
        ));
    }

    pub(crate) fn open_session_web(&mut self, session: &Session, cx: &mut Context<Self>) {
        if let Some(id) = session.session_id.as_deref().filter(|id| !id.is_empty()) {
            cx.open_url(&format!("https://go.resonite.com/session/{id}"));
        }
    }

    fn load_demo_worlds(&mut self, cx: &mut Context<Self>) {
        self.worlds = crate::demo::worlds();
        self.worlds_loading = false;
        self.worlds_has_more = false;
        if self.world_category.is_sessions() {
            self.sessions_list = crate::demo::sessions();
        } else {
            self.sessions_list = crate::demo::sessions();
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
            if let Some(session) = self.visible_sessions(cx).first().cloned() {
                self.open_session(session, cx);
            }
        } else if let Some(record) = self.worlds.first().cloned() {
            self.open_world(record, cx);
        }
        cx.notify();
    }

    pub(crate) fn open_personal_inventory(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        self.inventory_owner = self.me_id.clone();
        self.inventory_owner_name = None;
        self.inventory_read_only = false;
        self.inventory_root_path = "Inventory".into();
        self.inventory_root_label = "Inventory".into();
        self.inventory_parents.clear();
        self.inventory_path = "Inventory".into();
        self.inventory_selected = None;
        self.inventory_records.clear();
        self.inventory_upload = None;
        self.load_inventory(cx);
    }

    fn inventory_input_focused(&self, window: &Window, cx: &App) -> bool {
        let Some(focused) = window.focused(cx) else {
            return false;
        };
        self.inventory_search.read(cx).focus_handle(cx).eq(&focused)
            || self.folder_input.read(cx).focus_handle(cx).eq(&focused)
    }

    pub(crate) fn copy_inventory_selection(&mut self, cx: &mut Context<Self>) {
        let Some(record) = self.inventory_selected.as_ref().and_then(|id| {
            self.inventory_records
                .iter()
                .find(|record| &record.id == id)
        }) else {
            return;
        };
        if let Some(url) = record.resrec_url() {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            self.notify_info(self.l10n.text("inventory-url-copied"));
            cx.notify();
        }
    }

    pub(crate) fn paste_inventory_link(&mut self, cx: &mut Context<Self>) {
        if self.inventory_read_only || self.demo {
            return;
        }
        let Some(text) = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .map(|text| text.trim().to_string())
        else {
            return;
        };
        if !text.starts_with("resrec:///") {
            return;
        }
        self.net.send(Command::PasteInventoryLink {
            path: self.inventory_path.clone(),
            uri: text,
        });
        cx.notify();
    }

    pub(crate) fn load_inventory(&mut self, cx: &mut Context<Self>) {
        self.inventory_loading = true;
        self.inventory_error = None;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { owner, path });
        if !self.inventory_read_only {
            self.net.send(Command::RefreshStorage);
        }
        cx.notify();
    }

    pub(crate) fn refresh_inventory(&mut self, cx: &mut Context<Self>) {
        self.load_inventory(cx);
    }

    pub(crate) fn open_inventory_path(&mut self, path: String, cx: &mut Context<Self>) {
        let path = if path.trim().is_empty() {
            "Inventory".to_string()
        } else {
            path.trim_matches('\\').to_string()
        };
        self.inventory_path = path;
        self.inventory_selected = None;
        self.inventory_records.clear();
        self.inventory_loading = true;
        self.inventory_error = None;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { owner, path });
        if !self.inventory_read_only {
            self.net.send(Command::RefreshStorage);
        }
        cx.notify();
    }

    fn current_inventory_locations(&self) -> Vec<InventoryLocation> {
        let mut locations = vec![InventoryLocation {
            label: self.inventory_root_label.clone(),
            owner: self.inventory_owner.clone(),
            owner_name: self.inventory_owner_name.clone(),
            root_path: self.inventory_root_path.clone(),
            root_label: self.inventory_root_label.clone(),
            read_only: self.inventory_read_only,
            path: self.inventory_root_path.clone(),
        }];
        let relative = self
            .inventory_path
            .strip_prefix(&self.inventory_root_path)
            .unwrap_or("")
            .trim_start_matches('\\');
        let mut absolute = self.inventory_root_path.clone();
        for segment in relative.split('\\').filter(|segment| !segment.is_empty()) {
            absolute = format!("{absolute}\\{segment}");
            locations.push(InventoryLocation {
                label: segment.to_string(),
                owner: self.inventory_owner.clone(),
                owner_name: self.inventory_owner_name.clone(),
                root_path: self.inventory_root_path.clone(),
                root_label: self.inventory_root_label.clone(),
                read_only: self.inventory_read_only,
                path: absolute.clone(),
            });
        }
        locations
    }

    pub(crate) fn open_inventory_location(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(location) = self.inventory_parents.get(index).cloned() else {
            return;
        };
        self.inventory_parents.truncate(index);
        self.inventory_owner = location.owner;
        self.inventory_owner_name = location.owner_name;
        self.inventory_root_path = location.root_path;
        self.inventory_root_label = location.root_label;
        self.inventory_read_only = location.read_only;
        self.inventory_path = location.path;
        self.inventory_records.clear();
        self.inventory_selected = None;
        self.inventory_upload = None;
        self.load_inventory(cx);
    }

    fn open_inventory_link(&mut self, record: &Record, cx: &mut Context<Self>) {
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
        let context = self.current_inventory_locations();
        self.inventory_parents.extend(context);
        self.net.send(Command::OpenInventoryLink { owner, target });
        self.inventory_loading = true;
        self.inventory_error = None;
        cx.notify();
    }

    pub(crate) fn inventory_up(&mut self, cx: &mut Context<Self>) {
        if self.inventory_path == self.inventory_root_path {
            return;
        }
        let path = self.inventory_path.clone();
        if let Some(parent) = inventory_parent(&path) {
            let parent = if parent.len() < self.inventory_root_path.len() {
                self.inventory_root_path.clone()
            } else {
                parent
            };
            self.open_inventory_path(parent, cx);
        }
    }

    pub(crate) fn select_inventory(&mut self, id: String, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    pub(crate) fn activate_inventory(&mut self, id: String, cx: &mut Context<Self>) {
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
            self.open_inventory_path(path, cx);
        } else if record.is_link() {
            self.open_inventory_link(&record, cx);
        } else {
            self.select_inventory(id, cx);
        }
    }

    pub(crate) fn set_inventory_view(&mut self, view: InventoryView, cx: &mut Context<Self>) {
        self.inventory_view = view;
        self.prefs.inventory_view = Some(view.code().to_string());
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn start_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inventory_read_only {
            return;
        }
        self.dialog = Dialog::NewFolder;
        self.folder_input.update(cx, |input, cx| input.clear(cx));
        focus(&self.folder_input, window, cx);
        cx.notify();
    }

    pub(crate) fn create_folder(&mut self, cx: &mut Context<Self>) {
        if self.inventory_read_only {
            return;
        }
        let name = self.folder_input.read(cx).text().trim().to_string();
        if name.is_empty() {
            return;
        }
        let path = self.inventory_path.clone();
        if self.demo {
            match crate::inventory::new_directory(&self.me_id, &path, &name) {
                Ok(record) => {
                    self.inventory_records.push(record);
                    self.dialog = Dialog::None;
                    self.notify_info(self.l10n.text("inventory-folder-created"));
                }
                Err(error) => self.notify_error(error),
            }
            cx.notify();
            return;
        }
        self.dialog = Dialog::None;
        self.net.send(Command::CreateFolder { path, name });
        cx.notify();
    }

    pub(crate) fn start_delete(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.inventory_read_only {
            return;
        }
        let is_folder = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .is_some_and(Record::is_directory);
        self.dialog = Dialog::DeleteRecord { id };
        self.delete_confirm.update(cx, |input, cx| input.clear(cx));
        if is_folder {
            focus(&self.delete_confirm, window, cx);
        } else {
            window.blur(cx);
        }
        cx.notify();
    }

    pub(crate) fn delete_inventory_record(&mut self, id: String, cx: &mut Context<Self>) {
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
                let typed = self.delete_confirm.read(cx).text().trim().to_string();
                if !typed.eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION) {
                    return;
                }
            }
        }
        self.dialog = Dialog::None;
        if self.demo {
            self.inventory_records.retain(|record| record.id != id);
            if self.inventory_selected.as_deref() == Some(id.as_str()) {
                self.inventory_selected = None;
            }
            self.notify_info(self.l10n.text("inventory-deleted"));
            cx.notify();
            return;
        }
        self.net.send(Command::DeleteRecord {
            path: self.inventory_path.clone(),
            id,
        });
        cx.notify();
    }

    pub(crate) fn pick_inventory_upload(&mut self, cx: &mut Context<Self>) {
        if self.inventory_read_only {
            return;
        }
        if self.demo {
            self.notify_info(self.l10n.text("inventory-upload-demo"));
            return;
        }
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new().pick_file();
            let _ = tx.send_blocking(UiEvent::UploadPicked(path));
        });
        cx.notify();
    }

    pub(crate) fn download_inventory_record(&mut self, id: &str, cx: &mut Context<Self>) {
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
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .set_file_name(name.clone())
                .save_file();
            if let Some(path) = path {
                let _ = tx.send_blocking(UiEvent::DownloadPicked { url, name, path });
            }
        });
        cx.notify();
    }

    fn retry_asset_image(&mut self, url: String, cx: &mut Context<Self>) {
        let attempts = self.asset_image_retries.entry(url.clone()).or_default();
        *attempts = attempts.saturating_add(1);
        if *attempts > 3 {
            tracing::debug!(%url, "asset image unavailable after retries");
            self.asset_image_retry_at.remove(&url);
            self.asset_image_failed.insert(url);
            cx.notify();
            return;
        }
        // 400 ms, 800 ms, 1600 ms. The retry gate is checked in
        // ensure_asset_image() so a render cannot start the request early.
        let delay = Duration::from_millis(400 * (1u64 << (*attempts - 1)));
        self.asset_image_retry_at
            .insert(url.clone(), std::time::Instant::now() + delay);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |root, cx| {
                root.asset_image_retry_at.remove(&url);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn ensure_asset_image(&mut self, url: &str) {
        if self.asset_images.contains_key(url)
            || self.asset_image_failed.contains(url)
            || self.asset_image_pending.contains(url)
        {
            return;
        }
        if let Some(store) = &self.store {
            if let Some((format, bytes)) = store.cached_image(url) {
                if let Some(image) = decode_image(&format, &bytes) {
                    if let Some(dims) = crate::inventory::image_dimensions(&bytes) {
                        self.asset_image_dims.insert(url.to_string(), dims);
                    }
                    self.asset_images.insert(url.to_string(), Arc::new(image));
                    self.asset_image_retries.remove(url);
                    return;
                }
            }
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
        let client = image_client().clone();
        let url = url.to_string();
        runtime.spawn(async move {
            let Some(fetch_url) = image_fetch_url(&url) else {
                let _ = tx.send(UiEvent::AssetImageFailed { url }).await;
                return;
            };
            let result = async {
                let response = client
                    .get(fetch_url)
                    .timeout(Duration::from_secs(20))
                    .send()
                    .await
                    .ok()?;
                if !response.status().is_success() {
                    return None;
                }
                let bytes = response.bytes().await.ok()?.to_vec();
                let format = detect_format(&bytes, &url)?;
                Some((bytes, format))
            }
            .await;
            if let Some((bytes, format)) = result {
                let _ = tx
                    .send(UiEvent::AssetImage {
                        url,
                        format: format.to_string(),
                        bytes,
                    })
                    .await;
            } else {
                let _ = tx.send(UiEvent::AssetImageFailed { url }).await;
            }
        });
    }

    pub(crate) fn toggle_audio_message(&mut self, id: &str, body: &str, cx: &mut Context<Self>) {
        if self.audio.playing.as_deref() == Some(id) && self.audio.output.is_some() {
            if let Some(output) = &self.audio.output {
                if self.audio.paused {
                    output.player.play();
                    self.audio.paused = false;
                } else {
                    output.player.pause();
                    self.audio.paused = true;
                }
            }
            cx.notify();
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
        if let Some(bytes) = self.audio.cache.get(&url).cloned() {
            self.play_audio_bytes(id, &url, bytes);
            cx.notify();
            return;
        }
        self.audio.loading = Some(id.to_string());
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        let id = id.to_string();
        runtime.spawn(async move {
            let result = async {
                let hash = asset_hash_from_url(&url)?;
                let response = reqwest::Client::new()
                    .get(format!("https://assets.resonite.com/{hash}"))
                    .header("User-Agent", "Resonitex/0.1.0")
                    .timeout(Duration::from_secs(30))
                    .send()
                    .await
                    .ok()?;
                if !response.status().is_success() {
                    return None;
                }
                Some(response.bytes().await.ok()?.to_vec())
            }
            .await;
            match result {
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
        cx.notify();
    }

    fn play_audio_bytes(&mut self, id: &str, url: &str, bytes: Vec<u8>) {
        self.audio.cache.insert(url.to_string(), bytes.clone());
        let stream = match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(stream) => stream,
            Err(error) => {
                self.audio.error = Some(error.to_string());
                return;
            }
        };
        let player = rodio::Player::connect_new(&stream.mixer());
        let hint = resonite_api::models::extension_of(url).unwrap_or_else(|| "ogg".into());
        let decoder = rodio::Decoder::builder()
            .with_data(std::io::Cursor::new(bytes.clone()))
            .with_byte_len(bytes.len() as u64)
            .with_hint(&hint)
            .build();
        let decoder = match decoder {
            Ok(decoder) => decoder,
            Err(error) => {
                self.audio.error = Some(error.to_string());
                return;
            }
        };
        let duration = rodio::Source::total_duration(&decoder);
        player.append(decoder);
        self.audio.output = Some(AudioOutput {
            _stream: stream,
            player,
        });
        self.audio.playing = Some(id.to_string());
        self.audio.paused = false;
        self.audio.duration = duration;
        self.audio.loading = None;
        self.audio.error = None;
    }

    pub(crate) fn submit_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let username = self.username_input.read(cx).text().trim().to_string();
        let password = self.password_input.read(cx).text().to_string();
        let totp = self
            .show_totp
            .then(|| self.totp_input.read(cx).text().trim().to_string());
        if username.is_empty() {
            self.login_error = Some(self.l10n.text("login-error-username"));
            focus(&self.username_input, window, cx);
            cx.notify();
            return;
        }
        if password.is_empty() {
            self.login_error = Some(self.l10n.text("login-error-password"));
            focus(&self.password_input, window, cx);
            cx.notify();
            return;
        }
        self.login_busy = true;
        self.login_error = None;
        self.net.send(Command::Login {
            username,
            password,
            totp: totp.filter(|t| !t.is_empty()),
            machine_id: self.prefs.machine_id.clone(),
        });
        cx.notify();
    }

    fn submit_login_direct(&mut self, cx: &mut Context<Self>) {
        let username = self.username_input.read(cx).text().trim().to_string();
        let password = self.password_input.read(cx).text().to_string();
        let totp = self.totp_input.read(cx).text().trim().to_string();
        if username.is_empty() || password.is_empty() {
            return;
        }
        self.login_busy = true;
        self.login_error = None;
        self.net.send(Command::Login {
            username,
            password,
            totp: (!totp.is_empty()).then_some(totp),
            machine_id: self.prefs.machine_id.clone(),
        });
        cx.notify();
    }

    pub(crate) fn save_note(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        let text = self.note_input.read(cx).text().trim().to_string();
        if let Some(store) = &self.store {
            store.set_meta_fields(&peer, Some(&text), None, None);
        }
        if let Some(person) = self.people.get_mut(&peer) {
            person.meta.note = text;
        }
        self.note_editing = false;
        self.notify_info(self.l10n.text("notice-note-saved"));
        cx.notify();
    }

    pub(crate) fn start_note_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        let note = self
            .people
            .get(&peer)
            .map(|p| p.meta.note.clone())
            .unwrap_or_default();
        self.note_input
            .update(cx, |input, cx| input.set_text(note, cx));
        self.note_editing = true;
        focus(&self.note_input, window, cx);
        cx.notify();
    }

    pub(crate) fn add_tag(&mut self, cx: &mut Context<Self>) {
        let Some(peer) = self.active_person_id() else {
            return;
        };
        let tag = self.tag_input.read(cx).text().trim().to_string();
        if tag.is_empty() {
            return;
        }
        if let Some(person) = self.people.get_mut(&peer) {
            if !person
                .meta
                .tags
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&tag))
            {
                person.meta.tags.push(tag);
                let tags = person.meta.tags.clone();
                if let Some(store) = &self.store {
                    store.set_meta_fields(&peer, None, Some(&tags), None);
                }
            }
        }
        self.tag_input.update(cx, |input, cx| input.clear(cx));
        cx.notify();
    }

    pub(crate) fn remove_tag(&mut self, peer: &str, tag: &str, cx: &mut Context<Self>) {
        if let Some(person) = self.people.get_mut(peer) {
            person.meta.tags.retain(|t| t != tag);
            let tags = person.meta.tags.clone();
            if let Some(store) = &self.store {
                store.set_meta_fields(peer, None, Some(&tags), None);
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_pin(&mut self, peer: &str, cx: &mut Context<Self>) {
        if let Some(person) = self.people.get_mut(peer) {
            person.meta.pinned = !person.meta.pinned;
            let pinned = person.meta.pinned;
            if let Some(store) = &self.store {
                store.set_meta_fields(peer, None, None, Some(pinned));
            }
        }
        self.refresh_threads();
        cx.notify();
    }

    pub(crate) fn contact_action(
        &mut self,
        peer: &str,
        action: ContactAction,
        cx: &mut Context<Self>,
    ) {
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
                self.notify_info(
                    self.l10n
                        .text_with("notice-blocked", &[("name", username.as_str())]),
                );
                cx.notify();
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
        cx.notify();
    }

    pub(crate) fn open_add_contact(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Dialog::AddContact;
        self.add_results.clear();
        self.add_busy = false;
        self.add_search.update(cx, |input, cx| input.clear(cx));
        focus(&self.add_search, window, cx);
        cx.notify();
    }

    fn queue_add_search(&mut self, cx: &mut Context<Self>) {
        let query = self.add_search.read(cx).text().trim().to_string();
        if query.is_empty() {
            self.add_results.clear();
            cx.notify();
            return;
        }
        self.add_busy = true;
        self.add_seq += 1;
        let seq = self.add_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(320))
                .await;
            let _ = this.update(cx, |root, _cx| {
                if root.add_seq == seq {
                    root.net.send(Command::SearchUsers { query });
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn request_profile(&mut self, user_id: &str) {
        if self.profile_requested.insert(user_id.to_string()) {
            self.net.send(Command::SearchUsers {
                query: user_id.to_string(),
            });
        }
    }

    pub(crate) fn ensure_avatar(&mut self, user_id: &str, url: &str) {
        if self.avatars.contains_key(user_id) || !self.avatar_pending.insert(user_id.to_string()) {
            return;
        }
        if let Some(store) = &self.store {
            if let Some((format, bytes)) = store.cached_avatar(user_id, url) {
                if let Some(image) = decode_image(&format, &bytes) {
                    self.avatars.insert(user_id.to_string(), Arc::new(image));
                    self.avatar_pending.remove(user_id);
                    return;
                }
            }
        }
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        let client = image_client().clone();
        let user_id = user_id.to_string();
        let url = url.to_string();
        runtime.spawn(async move {
            let result = async {
                let response = client
                    .get(&url)
                    .timeout(Duration::from_secs(20))
                    .send()
                    .await
                    .ok()?;
                if !response.status().is_success() {
                    return None;
                }
                let bytes = response.bytes().await.ok()?.to_vec();
                let format = detect_format(&bytes, &url)?;
                Some((bytes, format))
            }
            .await;
            if let Some((bytes, format)) = result {
                let _ = tx
                    .send(UiEvent::Avatar {
                        user_id,
                        url,
                        format: format.to_string(),
                        bytes,
                    })
                    .await;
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

    pub(crate) fn refresh_contacts(&mut self, cx: &mut Context<Self>) {
        self.net.send(Command::RefreshContacts);
        self.notify_info(self.l10n.text("notice-refreshing"));
        cx.notify();
    }

    pub(crate) fn active_person_id(&self) -> Option<String> {
        match self.page {
            Page::Chats => self.selected_peer.clone(),
            Page::Contacts => self
                .page_contact
                .clone()
                .or_else(|| self.selected_peer.clone()),
            _ => self.selected_peer.clone(),
        }
    }

    pub(crate) fn selected_person(&self) -> Option<&Person> {
        self.selected_peer
            .as_ref()
            .and_then(|id| self.people.get(id))
    }

    pub(crate) fn focus_composer(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Chats {
            return;
        }
        let input = self.composer.clone();
        focus(&input, window, cx);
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
        }
    }

    pub(crate) fn set_activity_tab(&mut self, tab: ActivityTab, cx: &mut Context<Self>) {
        self.activity_tab = tab;
        self.prefs.activity_tab = Some(tab.code().to_string());
        self.prefs.save();
        if tab == ActivityTab::Events && self.community_events.is_empty() {
            self.load_community_events(cx);
        }
        cx.notify();
    }

    pub(crate) fn load_community_events(&mut self, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    pub(crate) fn toggle_event_favorite(&mut self, id: String, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    pub(crate) fn refresh_events(&mut self) {
        if let Some(store) = &self.store {
            self.events = store.events(200);
        }
    }

    pub(crate) fn ensure_contact_selection(&mut self) {
        if self.page != Page::Contacts || self.page_contact.is_some() {
            return;
        }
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

    pub(crate) fn refresh_current_page(&mut self, cx: &mut Context<Self>) {
        match self.page {
            Page::Chats => {
                self.refresh_contacts(cx);
                if self.selected_peer.is_some() {
                    if let Some(peer) = self.selected_peer.clone() {
                        self.fetched_threads.remove(&peer);
                    }
                    self.reload_thread(cx);
                }
            }
            Page::Worlds => self.reload_worlds(cx),
            Page::Discover => self.reload_discover(cx),
            Page::Mods => self.reload_mods(cx, true),
            Page::Status => self.load_server_status(cx),
            Page::Inventory => self.refresh_inventory(cx),
            Page::Contacts => self.refresh_contacts(cx),
            Page::Activity => {
                self.refresh_events();
                if self.activity_tab == ActivityTab::Events {
                    self.load_community_events(cx);
                }
                cx.notify();
            }
            Page::Settings => {
                if self.settings_tab == SettingsTab::Game {
                    self.refresh_game_info(cx);
                } else {
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::Contacts {
            self.ensure_contact_selection();
        } else if page == Page::Chats {
            self.mark_selected_read(cx);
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
                self.load_community_events(cx);
            }
        }
        if page == Page::Inventory {
            self.load_inventory(cx);
        }
        if page == Page::Worlds && self.worlds.is_empty() && !self.worlds_loading {
            self.reload_worlds(cx);
        }
        if page == Page::Discover && self.discover_items.is_empty() && !self.discover_loading {
            self.reload_discover(cx);
        }
        if page == Page::Status && self.status_data.is_none() && !self.status_loading {
            self.load_server_status(cx);
        }
        if page == Page::Mods && !self.mods_loaded && !self.mods_loading && !self.mods_discovering {
            if self.demo {
                self.load_demo_mods(cx);
            } else {
                self.reload_mods(cx, false);
            }
        }
        cx.notify();
    }

    pub(crate) fn set_close_action(&mut self, action: CloseAction, cx: &mut Context<Self>) {
        let tray_available = cx
            .try_global::<crate::tray::TrayState>()
            .is_some_and(|tray| tray.available());
        if action == CloseAction::Tray && !tray_available {
            self.notify_error(self.l10n.text("tray-unavailable"));
            cx.notify();
            return;
        }
        self.prefs.close_action = action;
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_expanded = !self.sidebar_expanded;
        self.prefs.sidebar_expanded = self.sidebar_expanded;
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn sidebar_width(&self) -> f32 {
        if self.sidebar_expanded { 212.0 } else { 56.0 }
    }

    pub(crate) fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.settings_tab = tab;
        self.prefs.settings_tab = Some(tab.code().to_string());
        self.prefs.save();
        if tab == SettingsTab::Game {
            self.refresh_game_info(cx);
        }
        cx.notify();
    }

    pub(crate) fn set_online_status(&mut self, status: OnlineStatus, cx: &mut Context<Self>) {
        self.online_status = status;
        self.prefs.online_status = Some(status.code().to_string());
        self.prefs.save();
        self.net.send(Command::SetOnlineStatus(status));
        self.user_menu_open = false;
        cx.notify();
    }

    pub(crate) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if self.update.checking {
            return;
        }
        self.update.checking = true;
        self.update.error = None;
        cx.notify();

        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            let result = crate::update::check().await;
            let _ = tx.send(UiEvent::UpdateCheck(result)).await;
        });
    }

    pub(crate) fn set_auto_check_updates(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.prefs.check_updates_on_startup = Some(enabled);
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn set_discover_source(&mut self, source: DiscoverSource, cx: &mut Context<Self>) {
        if self.discover_source == source {
            return;
        }
        self.discover_source = source;
        self.reload_discover(cx);
    }

    pub(crate) fn set_discover_category(
        &mut self,
        category: DiscoverCategory,
        cx: &mut Context<Self>,
    ) {
        if self.discover_category == category {
            return;
        }
        self.discover_category = category;
        self.reload_discover(cx);
    }

    pub(crate) fn run_discover_search(&mut self, cx: &mut Context<Self>) {
        self.reload_discover(cx);
    }

    pub(crate) fn reload_discover(&mut self, cx: &mut Context<Self>) {
        self.asset_image_failed.clear();
        self.asset_image_retries.clear();
        self.asset_image_retry_at.clear();
        let query = self.discover_search.read(cx).text().trim().to_string();
        self.discover_query = query.clone();
        self.discover_selected = None;
        self.discover_error = None;
        self.discover_items.clear();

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
            self.discover_items = items;
            self.discover_loading = false;
            let thumbnails: Vec<String> = self
                .discover_items
                .iter()
                .filter_map(|item| item.thumbnail.clone())
                .collect();
            for url in thumbnails {
                self.ensure_asset_image(&url);
            }
            cx.notify();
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
        cx.notify();
    }

    pub(crate) fn select_discover(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(item) = self
            .discover_items
            .iter()
            .find(|item| item.key() == key)
            .cloned()
        else {
            return;
        };
        if let Some(url) = item.thumbnail.as_deref() {
            self.ensure_asset_image(url);
        }
        self.discover_selected = Some(key);
        cx.notify();
    }

    pub(crate) fn close_discover(&mut self, cx: &mut Context<Self>) {
        self.discover_selected = None;
        cx.notify();
    }

    pub(crate) fn copy_discover_record(&mut self, cx: &mut Context<Self>) {
        let Some(uri) = self
            .discover_selected
            .as_ref()
            .and_then(|key| self.discover_items.iter().find(|item| &item.key() == key))
            .and_then(DiscoverItem::record_uri)
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(uri));
        self.notify_info(self.l10n.text("discover-copied-record"));
        cx.notify();
    }

    pub(crate) fn open_discover_page(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self
            .discover_selected
            .as_ref()
            .and_then(|key| self.discover_items.iter().find(|item| &item.key() == key))
        else {
            return;
        };
        let Some(item_id) = item.item_id.as_deref() else {
            return;
        };
        let locale = match self.l10n.language() {
            Language::Ja => "ja",
            Language::En | Language::Zh => "en",
        };
        cx.open_url(&format!("https://uni-pocket.com/{locale}/items/{item_id}"));
    }

    pub(crate) fn set_accent(&mut self, accent: theme::Accent, cx: &mut Context<Self>) {
        theme::set_accent(accent);
        self.prefs.accent = Some(accent.code().to_string());
        self.prefs.save();
        if let Some(tray) = cx.try_global::<crate::tray::TrayState>() {
            tray.set_accent();
        }
        cx.notify();
    }

    pub(crate) fn refresh_game_info(&mut self, cx: &mut Context<Self>) {
        self.game.refresh();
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
        self.game_data_path
            .update(cx, |input, cx| input.set_placeholder(data, cx));
        self.game_cache_path
            .update(cx, |input, cx| input.set_placeholder(cache, cx));
        self.game_logs_path
            .update(cx, |input, cx| input.set_placeholder(logs, cx));
        cx.notify();
    }

    pub(crate) fn game_options(&self, cx: &App) -> crate::game::LaunchOptions {
        let mut options = self.game_launch.clone();
        options.data_path = self.game_data_path.read(cx).text().trim().to_string();
        options.cache_path = self.game_cache_path.read(cx).text().trim().to_string();
        options.logs_path = self.game_logs_path.read(cx).text().trim().to_string();
        options.device = self.game_device.read(cx).text().trim().to_string();
        options.join = self.game_join.read(cx).text().trim().to_string();
        options.open = self.game_open.read(cx).text().trim().to_string();
        options.cloud_profile = self.game_cloud_profile.read(cx).text().trim().to_string();
        options.load_assembly = if self.rml_launch_enabled() {
            crate::mods::RML_LAUNCH_ASSEMBLY.to_string()
        } else {
            String::new()
        };
        options.extra = self.game_extra_args.read(cx).text().trim().to_string();
        options
    }

    pub(crate) fn save_game_options(&mut self, cx: &App) {
        self.game_launch = self.game_options(cx);
        self.prefs.game_launch = self.game_launch.clone();
        self.prefs.save();
    }

    pub(crate) fn set_rml_launch(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.prefs.mods_rml_launch = Some(enabled);
        self.prefs.save();
        self.save_game_options(cx);
        cx.notify();
    }

    pub(crate) fn game_command(&self, cx: &App) -> String {
        self.game.launch_command(&self.game_options(cx))
    }

    pub(crate) fn pick_game_folder(
        &mut self,
        field: crate::game::GamePathField,
        cx: &mut Context<Self>,
    ) {
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new().pick_folder();
            if let Some(path) = path {
                let _ = tx.send_blocking(UiEvent::GamePathPicked { field, path });
            }
        });
        cx.notify();
    }

    pub(crate) fn open_game_migration_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.game_migration.running {
            return;
        }
        if !self.game_migration_confirm {
            self.notify_error(self.l10n.text("game-migration-not-confirmed"));
            cx.notify();
            return;
        }
        if self.game.data_dir.is_none() || self.game.cache_dir.is_none() {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            cx.notify();
            return;
        }
        let options = self.game_options(cx);
        if options.data_path.trim().is_empty() || options.cache_path.trim().is_empty() {
            self.notify_error(self.l10n.text("game-migration-needs-paths"));
            cx.notify();
            return;
        }
        self.game_migration_phrase
            .update(cx, |input, cx| input.set_text("", cx));
        self.dialog = Dialog::GameMigration;
        let input = self.game_migration_phrase.clone();
        focus(&input, window, cx);
        cx.notify();
    }

    pub(crate) fn confirm_game_migration(&mut self, cx: &mut Context<Self>) {
        let phrase = self.l10n.text("game-migration-confirm-phrase");
        let typed = self
            .game_migration_phrase
            .read(cx)
            .text()
            .trim()
            .to_string();
        if typed != phrase {
            self.notify_error(self.l10n.text("game-migration-phrase-mismatch"));
            cx.notify();
            return;
        }
        self.game_migration_phrase
            .update(cx, |input, cx| input.set_text("", cx));
        self.dialog = Dialog::None;
        self.start_game_migration(cx);
    }

    pub(crate) fn start_game_migration(&mut self, cx: &mut Context<Self>) {
        if self.game_migration.running {
            return;
        }
        if !self.game_migration_confirm {
            self.notify_error(self.l10n.text("game-migration-not-confirmed"));
            cx.notify();
            return;
        }
        let Some(data_from) = self.game.data_dir.clone() else {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            cx.notify();
            return;
        };
        let Some(cache_from) = self.game.cache_dir.clone() else {
            self.notify_error(self.l10n.text("game-migration-needs-source"));
            cx.notify();
            return;
        };
        let options = self.game_options(cx);
        let data_to = PathBuf::from(options.data_path.trim());
        let cache_to = PathBuf::from(options.cache_path.trim());
        if data_to.as_os_str().is_empty() || cache_to.as_os_str().is_empty() {
            self.notify_error(self.l10n.text("game-migration-needs-paths"));
            cx.notify();
            return;
        }
        if let Err(error) =
            crate::game::validate_migration(&data_from, &data_to, &cache_from, &cache_to)
        {
            self.notify_error(
                self.l10n
                    .text_with("game-migration-failed", &[("error", error.as_str())]),
            );
            cx.notify();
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
        cx.notify();
    }

    pub(crate) fn set_language(&mut self, choice: Option<Language>, cx: &mut Context<Self>) {
        self.prefs.language = choice.map(|language| language.code().to_string());
        self.prefs.save();
        let language = choice.unwrap_or_else(Language::detect);
        self.l10n = Localizer::new(language);
        if let Some(tray) = cx.try_global::<crate::tray::TrayState>() {
            tray.set_labels(self.l10n.text("tray-show"), self.l10n.text("tray-quit"));
        }
        self.apply_placeholders(cx);
        self.refresh_threads();
        if self.page == Page::Discover {
            self.reload_discover(cx);
        }
        cx.notify();
    }

    fn apply_placeholders(&mut self, cx: &mut Context<Self>) {
        let chat = self.l10n.text("placeholder-chat-search");
        let contacts = self.l10n.text("placeholder-contact-search");
        let composer = self.l10n.text("placeholder-composer");
        let username = self.l10n.text("placeholder-username");
        let password = self.l10n.text("placeholder-password");
        let totp = self.l10n.text("placeholder-totp");
        let add = self.l10n.text("placeholder-add-search");
        let note = self.l10n.text("placeholder-note");
        let tag = self.l10n.text("placeholder-tag");
        let profile_tagline = self.l10n.text("profile-tagline-placeholder");
        let profile_bio = self.l10n.text("profile-bio-placeholder");
        let inventory_search = self.l10n.text("placeholder-inventory-search");
        let world_search = self.l10n.text("placeholder-world-search");
        let discover_search = self.l10n.text("discover-search-placeholder");
        let folder_name = self.l10n.text("placeholder-folder-name");
        let delete_confirm = self.l10n.text("placeholder-delete-confirm");
        let game_args = self.l10n.text("placeholder-game-args");
        self.chat_search
            .update(cx, |input, cx| input.set_placeholder(chat, cx));
        self.contact_search
            .update(cx, |input, cx| input.set_placeholder(contacts, cx));
        self.composer
            .update(cx, |input, cx| input.set_placeholder(composer, cx));
        self.username_input
            .update(cx, |input, cx| input.set_placeholder(username, cx));
        self.password_input
            .update(cx, |input, cx| input.set_placeholder(password, cx));
        self.totp_input
            .update(cx, |input, cx| input.set_placeholder(totp, cx));
        self.add_search
            .update(cx, |input, cx| input.set_placeholder(add, cx));
        self.note_input
            .update(cx, |input, cx| input.set_placeholder(note, cx));
        self.tag_input
            .update(cx, |input, cx| input.set_placeholder(tag, cx));
        self.profile_tagline
            .update(cx, |input, cx| input.set_placeholder(profile_tagline, cx));
        self.profile_bio
            .update(cx, |input, cx| input.set_placeholder(profile_bio, cx));
        self.inventory_search
            .update(cx, |input, cx| input.set_placeholder(inventory_search, cx));
        self.world_search
            .update(cx, |input, cx| input.set_placeholder(world_search, cx));
        self.discover_search
            .update(cx, |input, cx| input.set_placeholder(discover_search, cx));
        let mods_search = self.l10n.text("mods-search-placeholder");
        self.mods_search
            .update(cx, |input, cx| input.set_placeholder(mods_search, cx));
        let mods_manifest = self.l10n.text("mods-manifest-placeholder");
        self.mods_manifest_input
            .update(cx, |input, cx| input.set_placeholder(mods_manifest, cx));
        self.folder_input
            .update(cx, |input, cx| input.set_placeholder(folder_name, cx));
        self.delete_confirm
            .update(cx, |input, cx| input.set_placeholder(delete_confirm, cx));
        self.game_extra_args
            .update(cx, |input, cx| input.set_placeholder(game_args, cx));
    }

    pub(crate) fn notify_info(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Info);
    }

    pub(crate) fn notify_error(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Error);
    }

    pub(crate) fn toggle_notification(
        &mut self,
        setting: NotificationSetting,
        cx: &mut Context<Self>,
    ) {
        let current = setting.get(&self.prefs.notifications);
        setting.set(&mut self.prefs.notifications, !current);
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn test_notification(&mut self, cx: &mut Context<Self>) {
        let summary = self.l10n.text("notifications-test-summary");
        let body = self.l10n.text("notifications-test-body");
        self.notifier.send_normal(summary, body);
        cx.notify();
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

    pub(crate) fn dismiss_banner(&mut self, cx: &mut Context<Self>) {
        self.banner = None;
        self.banner_deadline = None;
        self.banner_seq += 1;
        cx.notify();
    }

    pub(crate) fn store_path_label(&self) -> String {
        if self.demo {
            return self.l10n.text("settings-demo-path");
        }
        user_db_path(&self.me_id).display().to_string()
    }

    pub(crate) fn clear_history(&mut self, cx: &mut Context<Self>) {
        if let Some(store) = &self.store {
            store.clear_history();
        }
        self.thread_messages.clear();
        self.events.clear();
        self.refresh_threads();
        self.notify_info(self.l10n.text("notice-history-cleared"));
        cx.notify();
    }

    pub(crate) fn logout_stored(&mut self, cx: &mut Context<Self>) {
        self.prefs.clear_auth();
        self.net.send(Command::Logout);
        self.reset_data();
        self.store = None;
        self.screen = Screen::Login;
        self.conn = ConnState::Offline;
        self.login_busy = false;
        self.login_error = None;
        self.page = Page::Chats;
        cx.notify();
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

fn inventory_parent(path: &str) -> Option<String> {
    if path == "Inventory" {
        return None;
    }
    path.rsplit_once('\\')
        .map(|(parent, _)| {
            if parent.is_empty() {
                "Inventory".to_string()
            } else {
                parent.to_string()
            }
        })
        .or_else(|| Some("Inventory".to_string()))
}

pub(crate) fn parse_record(body: &str) -> Option<Record> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let record = value.get("record").cloned().unwrap_or(value);
    serde_json::from_value(record).ok()
}

fn image_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(16)
            .build()
            .unwrap_or_default()
    })
}

fn image_fetch_url(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    match parsed.host_str()? {
        "assets.resonite.com" => {
            let hash = parsed.path().trim_start_matches('/').split('/').next()?;
            if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
                Some(format!("https://assets.resonite.com/{hash}"))
            } else {
                None
            }
        }
        "thumbnails.resonite.com" => Some(parsed.to_string()),
        "cdn.discordapp.com" | "media.discordapp.net" => Some(parsed.to_string()),
        _ => None,
    }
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
    let response = reqwest::Client::new()
        .get(format!("https://assets.resonite.com/{hash}"))
        .header("User-Agent", "Resonitex/0.1.0")
        .timeout(std::time::Duration::from_secs(60))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Asset download failed ({})", response.status()));
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    std::fs::write(path, bytes).map_err(|error| error.to_string())
}

fn decode_image(format: &str, bytes: &[u8]) -> Option<Image> {
    let format = match format {
        "png" => ImageFormat::Png,
        "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        _ => return None,
    };
    Some(Image::from_bytes(format, bytes.to_vec()))
}

fn detect_format(bytes: &[u8], url: &str) -> Option<&'static str> {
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

fn make_game_input(cx: &mut Context<Root>, placeholder: String, value: &str) -> Entity<Input> {
    cx.new(|cx| {
        let mut input = Input::new(
            cx,
            placeholder,
            InputStyle {
                height: 32.0,
                font_size: 11.5,
                padding_x: 9.0,
                radius: 8.0,
                ..Default::default()
            },
        );
        if !value.is_empty() {
            input.set_text(value.to_string(), cx);
        }
        input
    })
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
