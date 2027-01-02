use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use chrono::{DateTime, Utc};
use cpui::{Bitmap, Color, Sort, Ui, Waker};
use resonite_api::Error as ApiError;
use resonite_api::models::{
    Contact, ContactStatus, Message, MessageType, OnlineStatus, Record, RecordKind, Session,
    SessionInvite, SessionQuery, SessionType, Status, StorageQuota, User, WorldSearch,
};
use resonite_api::session_hash;

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
#[cfg(test)]
use crate::events::Event as CommunityEvent;
use crate::format;
use crate::i18n::{Language, Localizer};
use crate::media::AssetVariant;
use crate::mods::{ModAction, ModsEvent, ModsHandle};
use crate::net::{self, Command, ContactAction, Net, UploadStage};
use crate::prefs::{
    CloseAction, FriendOnlineThreshold, NotificationKind, NotificationSetting, Prefs, StoredAuth,
};
use crate::session_cache::SessionCache;
use crate::store::{
    ContactMeta, Delivery, EventRow, MessageKind, Store, StoredMessage, ThreadRow, invite_name,
    user_db_path,
};
use crate::theme;

mod background;
mod task_actions;
mod task_sources_media;
mod task_sources_mods_auth;

const MESSAGE_LIMIT: u32 = 600;
pub(crate) const THREAD_PREVIEW_MAX_CHARS: usize = 160;
pub(crate) const THREAD_NAME_MAX_CHARS: usize = 128;
const WORLD_PAGE_SIZE: u32 = 60;
const ASSET_IMAGE_CONCURRENCY: usize = 8;
const AVATAR_CONCURRENCY: usize = 8;
pub(crate) const STATUS_INCIDENT_LIMIT: usize = 12;
pub(crate) const STATUS_NEWS_LIMIT: usize = 8;

pub(crate) struct StatusViewHandle(Arc<dyn std::any::Any + Send + Sync>);

impl StatusViewHandle {
    pub(crate) fn new<T: std::any::Any + Send + Sync>(view: Arc<T>) -> Self {
        Self(view)
    }

    pub(crate) fn downcast<T: std::any::Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.0.clone().downcast::<T>().ok()
    }
}

struct StatusViewCacheEntry {
    data: Weak<net::ServerStatusData>,
    language: Language,
    view: StatusViewHandle,
}

thread_local! {
    static STATUS_VIEW_CACHE: std::cell::RefCell<Option<StatusViewCacheEntry>> =
        const { std::cell::RefCell::new(None) };
}

pub(crate) fn status_view_cache_lookup(
    data: &Arc<net::ServerStatusData>,
    language: Language,
) -> Option<StatusViewHandle> {
    STATUS_VIEW_CACHE.with(|cache| {
        let mut guard = cache.borrow_mut();
        let hit = guard.as_ref().and_then(|entry| {
            (entry.language == language
                && entry
                    .data
                    .upgrade()
                    .is_some_and(|cached| Arc::ptr_eq(&cached, data)))
            .then(|| StatusViewHandle(entry.view.0.clone()))
        });
        if hit.is_none() {
            *guard = None;
        }
        hit
    })
}

pub(crate) fn status_view_cache_store(
    data: &Arc<net::ServerStatusData>,
    language: Language,
    view: StatusViewHandle,
) {
    STATUS_VIEW_CACHE.with(|cache| {
        *cache.borrow_mut() = Some(StatusViewCacheEntry {
            data: Arc::downgrade(data),
            language,
            view,
        });
    });
}

pub(crate) fn clear_status_view_cache() {
    STATUS_VIEW_CACHE.with(|cache| {
        *cache.borrow_mut() = None;
    });
}

fn trim_server_status_for_storage(status: &mut net::ServerStatusData) {
    if let Some(feed) = status.feed.as_mut() {
        let monitor_ids: HashSet<u64> = feed
            .page
            .public_group_list
            .iter()
            .flat_map(|group| group.monitor_list.iter().map(|monitor| monitor.id))
            .collect();
        feed.heartbeat_list.retain(|id, _| monitor_ids.contains(id));
        for beats in feed.heartbeat_list.values_mut() {
            let limit = resonite_api::status::MAX_HEARTBEATS_PER_MONITOR;
            if beats.len() > limit {
                let start = beats.len() - limit;
                beats.drain(..start);
            }
        }
        feed.uptime_list.retain(|id, _| monitor_ids.contains(id));
        feed.incident_history.truncate(STATUS_INCIDENT_LIMIT);
        feed.page.incidents.truncate(STATUS_INCIDENT_LIMIT);
        feed.page.maintenance_list.truncate(STATUS_INCIDENT_LIMIT);
    }
    status.news.truncate(STATUS_NEWS_LIMIT);
}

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
    Favorites,
    Recent,
}

impl WorldCategory {
    pub const ALL: [Self; 18] = [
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
        Self::Favorites,
        Self::Recent,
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
            Self::Favorites => "worlds-cat-favorites",
            Self::Recent => "worlds-cat-recent",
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

    /// Locally stored categories: favorites and recently viewed worlds.
    pub fn is_local(self) -> bool {
        matches!(self, Self::Favorites | Self::Recent)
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
            Self::Favorites => "favorites",
            Self::Recent => "recent",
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
    pub session: Option<Arc<Session>>,
    pub app_version: Option<String>,
}

fn contact_flags(contact: &Contact) -> (bool, bool, bool) {
    (
        contact.is_friend(),
        contact.is_incoming_request(),
        contact.is_outgoing_request(),
    )
}

fn session_identity(
    session: Option<&Arc<Session>>,
) -> Option<(
    Option<&str>,
    Option<&str>,
    Option<&str>,
    Option<&str>,
    Option<&str>,
)> {
    session.map(|session| {
        (
            session.session_id.as_deref(),
            session.name.as_deref(),
            session.host_username.as_deref(),
            session.host_user_id.as_deref(),
            session.thumbnail_url.as_deref(),
        )
    })
}

fn presence_changed(old: Option<&PresenceView>, new: Option<&PresenceView>) -> bool {
    match (old, new) {
        (None, None) => false,
        (Some(old), Some(new)) => {
            old.status != new.status
                || old.online != new.online
                || old.session_type != new.session_type
                || old.app_version != new.app_version
                || session_identity(old.session.as_ref()) != session_identity(new.session.as_ref())
        }
        _ => true,
    }
}

/// The freshest server-side timestamp on a status snapshot, if any.
fn status_timestamp(status: &Status) -> Option<DateTime<Utc>> {
    match (status.last_status_change, status.last_presence_timestamp) {
        (Some(changed), Some(presence)) => Some(changed.max(presence)),
        (changed, presence) => changed.or(presence),
    }
}

/// Whether `candidate` is at least as fresh as `existing`. Statuses without
/// timestamps cannot be ordered, so a snapshot still replaces them to repair
/// stale cached state; a timestamped status is never replaced by an older one.
fn status_is_at_least_as_fresh(candidate: &Status, existing: &Status) -> bool {
    match (status_timestamp(candidate), status_timestamp(existing)) {
        (Some(new), Some(old)) => new >= old,
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => true,
    }
}

/// Merge the status snapshot carried by a contact (REST contacts refresh or a
/// hub `InitializeContacts` / `ContactAddedOrUpdated` payload) into `statuses`.
/// Reconnect snapshots are the only complete presence refresh the client gets,
/// so they must be able to correct a status missed while disconnected; the
/// timestamp check keeps an older snapshot from overwriting a newer live
/// `ReceiveStatusUpdate`.
fn merge_status_snapshot(
    statuses: &mut HashMap<String, Status>,
    user_id: &str,
    candidate: Option<&Status>,
) -> bool {
    let Some(candidate) = candidate else {
        return false;
    };
    let mut candidate = candidate.clone();
    candidate.user_id = user_id.to_string();
    match statuses.get(user_id) {
        Some(existing) if !status_is_at_least_as_fresh(&candidate, existing) => false,
        _ => {
            statuses.insert(user_id.to_string(), candidate);
            true
        }
    }
}

/// Session names come from the session list, which is dropped while the app is
/// suspended. When a status still points at the previously resolved session
/// and the list is unavailable, keep the known session instead of showing a
/// bare "Online" until the list is fetched again.
fn presence_with_carried_session(
    mut resolved: Option<PresenceView>,
    status: Option<&Status>,
    previous: Option<&PresenceView>,
) -> Option<PresenceView> {
    let (Some(presence), Some(status), Some(previous)) = (resolved.as_mut(), status, previous)
    else {
        return resolved;
    };
    if !presence.online || presence.session.is_some() || !status.online_status.is_online() {
        return resolved;
    }
    if status.current_session_index < 0 {
        return resolved;
    }
    let Some(meta) = status.sessions.get(status.current_session_index as usize) else {
        return resolved;
    };
    let Some(session) = previous.session.as_ref() else {
        return resolved;
    };
    let Some(previous_id) = session.session_id.as_deref() else {
        return resolved;
    };
    if session_hash(previous_id, &status.hash_salt).eq_ignore_ascii_case(&meta.session_hash) {
        presence.session = Some(Arc::clone(session));
    }
    resolved
}

#[derive(Debug, Clone)]
pub struct Person {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub icon_url: Option<String>,
    pub registered_at: Option<DateTime<Utc>>,
    pub contact: Option<Arc<Contact>>,
    pub meta: ContactMeta,
    pub presence: Option<PresenceView>,
}

impl Person {
    pub(crate) fn from_contact(contact: Arc<Contact>, meta: ContactMeta) -> Self {
        let id = contact.id.clone();
        let username = contact.username().to_string();
        let display_name = contact.display_name().to_string();
        let icon_url = contact.profile.as_ref().and_then(|p| p.icon_asset_url());
        Self {
            id,
            username,
            display_name,
            icon_url,
            registered_at: None,
            contact: Some(contact),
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
            .as_deref()
            .map(Contact::is_friend)
            .unwrap_or(false)
    }

    pub fn is_incoming(&self) -> bool {
        self.contact
            .as_deref()
            .map(Contact::is_incoming_request)
            .unwrap_or(false)
    }

    pub fn is_outgoing(&self) -> bool {
        self.contact
            .as_deref()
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

    // Avatar initial fallback; views render avatar images instead of letters for now.
    #[allow(dead_code)]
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
pub struct ObjectPayload {
    pub name: String,
    pub kind: RecordKind,
    pub size_bytes: u64,
    pub preview_url: Option<String>,
    pub original_url: Option<String>,
    pub source_url: Option<String>,
    pub download_url: Option<String>,
    pub download_name: String,
    pub resrec_url: Option<String>,
}

impl ObjectPayload {
    pub(crate) fn from_record(record: Record) -> Self {
        let original_url = record.image_url();
        let download_url = record
            .download_uri()
            .and_then(|uri| resonite_api::models::asset_url(&uri));
        Self {
            name: record.name.clone(),
            kind: record.kind(),
            size_bytes: record.size_bytes(),
            preview_url: original_url.clone().or_else(|| record.thumbnail_url()),
            original_url,
            source_url: record.asset_url(),
            download_url,
            download_name: record.download_name(),
            resrec_url: record.resrec_url(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum MessagePayload {
    Other,
    Invite(Option<InvitePayload>),
    Sound(Option<String>),
    Object(Option<ObjectPayload>),
}

#[derive(Debug, Clone, Default)]
pub struct ThreadMessages {
    pub messages: Vec<StoredMessage>,
    pub payloads: Vec<OnceLock<MessagePayload>>,
}

impl ThreadMessages {
    pub fn new(messages: Vec<StoredMessage>) -> Self {
        let payloads = (0..messages.len()).map(|_| OnceLock::new()).collect();
        Self { messages, payloads }
    }

    /// Returns the parsed payload for a message, parsing it on first use.
    pub fn payload(&self, index: usize) -> &MessagePayload {
        self.payloads[index].get_or_init(|| Self::payload_for(&self.messages[index]))
    }

    pub(crate) fn payload_for(message: &StoredMessage) -> MessagePayload {
        match message.kind() {
            MessageKind::Invite => MessagePayload::Invite(parse_invite_payload(&message.body)),
            MessageKind::Sound => {
                MessagePayload::Sound(parse_record(&message.body).map(|record| record.name))
            }
            MessageKind::Object => {
                MessagePayload::Object(parse_record(&message.body).map(ObjectPayload::from_record))
            }
            _ => MessagePayload::Other,
        }
    }

    /// Update or insert one message while keeping payloads aligned, order by
    /// `sent_at`, and the page capped to the newest messages.
    pub(crate) fn upsert(&mut self, message: StoredMessage) {
        if let Some(index) = self
            .messages
            .iter()
            .position(|known| known.id == message.id)
        {
            self.messages[index] = message;
            self.payloads[index] = OnceLock::new();
            return;
        }
        let index = self
            .messages
            .partition_point(|existing| existing.sent_at <= message.sent_at);
        self.messages.insert(index, message);
        self.payloads.insert(index, OnceLock::new());
        if self.messages.len() > MESSAGE_LIMIT as usize {
            let excess = self.messages.len() - MESSAGE_LIMIT as usize;
            self.messages.drain(..excess);
            self.payloads.drain(..excess);
        }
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

/// The message a composer is currently quoting in its reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplyTarget {
    pub message_id: String,
    pub snippet: String,
}

/// Formats a reply's quoted line in Resonite rich text. Direct chats need no
/// sender name, so the quote is just an accent bar and an italic, muted
/// snippet. Named template colours render the same in Resonite and here.
pub(crate) fn reply_quote_body(snippet: &str, text: &str) -> String {
    let snippet = snippet.replace('<', "<noparse><</noparse>");
    format!("<color=mid.cyan>▎</color> <i><color=neutrals.midlight>{snippet}</color></i>\n{text}")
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProfileWorldLink {
    pub id: String,
    pub name: String,
    pub owner_id: Option<String>,
}

impl ProfileWorldLink {
    pub(crate) fn from_record(record: Record) -> Self {
        Self {
            id: record.id,
            name: record.name,
            owner_id: record.owner_id,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Dialog {
    None,
    AddContact,
    RemoveContact { peer_id: String },
    ClearHistory,
    NewFolder,
    DeleteRecord { id: String, all_records: bool },
    DeleteMany,
    MoveRecord { id: String },
    GameMigration,
}

/// Whether the original image behind a chat item has been resolved yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OriginalImageState {
    #[default]
    Idle,
    Loading,
    Ready,
    NotImage,
    Failed,
}

/// State of the full-window image viewer opened from a chat image.
#[derive(Debug, Clone)]
pub(crate) struct ImagePreview {
    pub(crate) url: String,
    pub(crate) title: String,
    /// Full object payload URL, used to inspect and unpack wrapped images.
    pub(crate) source_url: Option<String>,
    /// Known source image URL from the record tags, when present.
    pub(crate) original_url: Option<String>,
    /// Fallback source-file URL when the record already exposes one.
    pub(crate) download_url: Option<String>,
    pub(crate) download_name: String,
    pub(crate) original_state: OriginalImageState,
    pub(crate) original_request: Option<u64>,
    /// Scale relative to the fit-to-window size; 1.0 fits the image.
    pub(crate) zoom: f32,
    /// Offset in logical pixels from the centred position.
    pub(crate) pan: (f32, f32),
    /// Clear the underlying page's focus once when the viewer opens, so typed
    /// keys cannot reach the hidden composer while its own buttons stay
    /// keyboard-focusable.
    pub(crate) clear_focus: bool,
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
    generation: u64,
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
    ImageSavePath,
    ModsPath,
}

pub enum UiEvent {
    Net(net::Event),
    CachedLoaded(CachedSnapshot),
    Avatar {
        generation: u64,
        user_id: String,
        url: String,
        image: Option<Bitmap>,
    },
    AssetImage {
        generation: u64,
        url: String,
        variant: AssetVariant,
        entry: crate::media::AssetVariantEntry,
    },
    AssetImageFailed {
        generation: u64,
        url: String,
        variant: AssetVariant,
    },
    UploadPicked(Option<PathBuf>),
    MediaPicked {
        peer_id: String,
        path: PathBuf,
    },
    MediaReady {
        generation: u64,
        peer_id: String,
        filename: String,
        mime: String,
        data: Vec<u8>,
        duration_ms: Option<u64>,
        source_path: Option<PathBuf>,
    },
    MediaPickFailed {
        generation: u64,
        peer_id: String,
        path: PathBuf,
        filename: String,
        too_large: bool,
        error: String,
    },
    MediaPrepared {
        generation: u64,
        peer_id: String,
        id: String,
        at: DateTime<Utc>,
        task_id: Option<crate::tasks::TaskId>,
        result: Result<Box<PreparedMedia>, String>,
    },
    VoiceStarted {
        generation: u64,
        token: u64,
        peer_id: String,
        result: Result<crate::voice::VoiceRecorder, String>,
    },
    VoiceClip {
        generation: u64,
        token: u64,
        peer_id: String,
        result: Result<(Vec<u8>, u64), crate::voice::VoiceError>,
    },
    AudioStarted {
        request: u64,
        id: String,
        duration: Option<Duration>,
    },
    AudioEnded {
        request: u64,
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
        task_id: Option<crate::tasks::TaskId>,
    },
    OriginalImageReady {
        request: u64,
        result: Result<Option<String>, String>,
    },
    PreviewImageSaved {
        result: Result<Option<PathBuf>, String>,
        task_id: Option<crate::tasks::TaskId>,
    },
    AudioReady {
        request: u64,
        id: String,
        url: String,
        bytes: Vec<u8>,
    },
    AudioFailed {
        request: u64,
        id: String,
        error: String,
    },
    GamePathPicked {
        field: crate::game::GamePathField,
        path: PathBuf,
    },
    GameMigrationProgress {
        token: u64,
        label: String,
        copied: u64,
        total: u64,
    },
    GameMigrationDone {
        token: u64,
        result: Result<crate::game::MigrationReport, String>,
        data_to: PathBuf,
        cache_to: PathBuf,
    },
    UrlHandlerStatus(Option<String>),
    UrlHandlerRegistered {
        result: Result<PathBuf, String>,
        status: Option<String>,
    },
    UpdateCheck(Result<Option<crate::update::UpdateInfo>, String>),
    NotificationClicked {
        peer_id: String,
    },
    Events {
        seq: u64,
        generation: u64,
        language: Language,
        offset_seconds: i32,
        result: Result<Vec<crate::views::activity::CommunityEventCard>, String>,
    },
    Discover {
        seq: u64,
        generation: u64,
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
    PageRestored {
        generation: u64,
        seq: u64,
        page: Page,
        scope_key: String,
        result: Result<RestoredPage, String>,
    },
    AllocTrim {
        seq: u64,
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

/// State of the Linux URL handler registration shown in Settings -> Game.
#[derive(Debug, Clone, Default)]
pub struct UrlHandlerState {
    pub checked: bool,
    pub checking: bool,
    pub registering: bool,
    pub handler: Option<String>,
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

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InventoryLocation {
    pub label: String,
    pub owner: String,
    pub owner_name: Option<String>,
    pub root_path: String,
    pub root_label: String,
    pub read_only: bool,
    pub path: String,
}

pub(crate) struct InventoryListView {
    pub(crate) search: String,
    pub(crate) sort: Option<Sort>,
    pub(crate) revision: u64,
    pub(crate) order: Arc<Vec<usize>>,
    pub(crate) folders: Arc<Vec<usize>>,
    pub(crate) files: Arc<Vec<usize>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AllRecordsFilter {
    All,
    Visible,
    BrokenPath,
    MessageItem,
    Special,
    Deleted,
}

impl AllRecordsFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Visible,
        Self::BrokenPath,
        Self::MessageItem,
        Self::Special,
        Self::Deleted,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "all-records-filter-all",
            Self::Visible => "all-records-filter-visible",
            Self::BrokenPath => "all-records-filter-broken",
            Self::MessageItem => "all-records-filter-message",
            Self::Special => "all-records-filter-special",
            Self::Deleted => "all-records-filter-deleted",
        }
    }

    pub fn hint_key(self) -> &'static str {
        match self {
            Self::All => "all-records-filter-all-hint",
            Self::Visible => "all-records-filter-visible-hint",
            Self::BrokenPath => "all-records-filter-broken-hint",
            Self::MessageItem => "all-records-filter-message-hint",
            Self::Special => "all-records-filter-special-hint",
            Self::Deleted => "all-records-filter-deleted-hint",
        }
    }

    pub fn matches(self, category: crate::inventory::RecordCategory) -> bool {
        match self {
            Self::All => true,
            Self::Visible => category == crate::inventory::RecordCategory::Visible,
            Self::BrokenPath => category == crate::inventory::RecordCategory::BrokenPath,
            Self::MessageItem => category == crate::inventory::RecordCategory::MessageItem,
            Self::Special => category == crate::inventory::RecordCategory::Special,
            Self::Deleted => category == crate::inventory::RecordCategory::Deleted,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct AllRecordsCounts {
    pub(crate) total: usize,
    pub(crate) visible: usize,
    pub(crate) broken_path: usize,
    pub(crate) message_items: usize,
    pub(crate) special: usize,
    pub(crate) deleted: usize,
}

pub(crate) struct AllRecordsListView {
    pub(crate) revision: u64,
    pub(crate) filter: AllRecordsFilter,
    pub(crate) search: String,
    pub(crate) order: Arc<Vec<usize>>,
    pub(crate) categories: Arc<Vec<crate::inventory::RecordCategory>>,
    pub(crate) folders: Arc<Vec<String>>,
    pub(crate) reachable: Arc<std::collections::BTreeSet<String>>,
    pub(crate) counts: AllRecordsCounts,
}

const INVENTORY_SPILL_SCHEMA: u32 = 1;
const INVENTORY_SPILL_MAX_BYTES: usize = 4 * 1024 * 1024;
const DISCOVER_SPILL_SCHEMA: u32 = 1;
const DISCOVER_SPILL_MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(serde::Serialize)]
struct InventorySpillRef<'a> {
    schema: u32,
    generation: u64,
    owner: &'a str,
    owner_name: &'a Option<String>,
    root_path: &'a str,
    root_label: &'a str,
    read_only: bool,
    path: &'a str,
    trail: &'a [InventoryLocation],
    view: InventoryView,
    search: &'a str,
    records: &'a [Record],
}

#[derive(serde::Deserialize)]
pub(crate) struct InventorySpill {
    pub(crate) schema: u32,
    pub(crate) generation: u64,
    pub(crate) owner: String,
    pub(crate) owner_name: Option<String>,
    pub(crate) root_path: String,
    pub(crate) root_label: String,
    pub(crate) read_only: bool,
    pub(crate) path: String,
    pub(crate) trail: Vec<InventoryLocation>,
    pub(crate) view: InventoryView,
    pub(crate) search: String,
    pub(crate) records: Vec<Record>,
}

pub(crate) enum RestoredPage {
    Inventory(InventorySpill),
    Discover(crate::discover::DiscoverSpill),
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
    pub preview: Option<(String, crate::media::AssetVariantEntry)>,
}

pub(crate) enum AudioCommand {
    Play {
        request: u64,
        id: String,
        url: String,
        bytes: Vec<u8>,
    },
    Pause,
    Resume,
    Stop,
    Shutdown,
}

#[derive(Default)]
pub struct AudioState {
    pub request: u64,
    pub playing: Option<String>,
    pub loading: Option<String>,
    pub paused: bool,
    pub duration: Option<Duration>,
    pub error: Option<String>,
    pub error_id: Option<String>,
    worker: Option<std::sync::mpsc::Sender<AudioCommand>>,
    /// Serializes sender probes/sends with the worker's idle-exit decision so
    /// a command can never be queued into a worker that is dropping its
    /// receiver.
    worker_gate: Arc<Mutex<()>>,
}

pub(crate) struct ModSearchEntry {
    pub(crate) fields: Vec<String>,
}

pub(crate) struct ModsRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description_first_line: String,
    pub(crate) first_author: String,
    pub(crate) category: String,
    pub(crate) tags_preview: Vec<String>,
    pub(crate) latest: Option<semver::Version>,
    pub(crate) installed: Option<semver::Version>,
    pub(crate) has_update: bool,
    pub(crate) unrecognized: bool,
    pub(crate) deprecated: bool,
}

impl ModsRow {
    pub(crate) fn is_installed(&self) -> bool {
        self.installed.is_some()
    }
}

pub(crate) struct ModsSnapshot {
    pub(crate) rows: Vec<ModsRow>,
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
    pub(crate) search: Option<Arc<Vec<ModSearchEntry>>>,
    pub(crate) filtered: Arc<Vec<usize>>,
    pub(crate) visible_count: usize,
    pub(crate) installed_count: usize,
    pub(crate) updates_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrereqInfo {
    pub(crate) installed: Option<semver::Version>,
    pub(crate) latest: Option<semver::Version>,
    pub(crate) state: Option<crate::mods::PrereqState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ModsPrereqSummary {
    pub(crate) rml: PrereqInfo,
    pub(crate) harmony: PrereqInfo,
}

impl ModsPrereqSummary {
    pub(crate) fn from_map(map: &resonite_mod::ModIndex) -> Self {
        let info = |id: &str| {
            let Some(rmod) = map.get(id) else {
                return PrereqInfo::default();
            };
            PrereqInfo {
                installed: rmod.installed_version.clone(),
                latest: rmod.latest_semver().cloned(),
                state: crate::mods::prereq_state(rmod),
            }
        };
        Self {
            rml: info(crate::mods::RML_MOD_ID),
            harmony: info(crate::mods::HARMONY_MOD_ID),
        }
    }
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
    pub(crate) rmod: Arc<resonite_mod::Mod>,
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
    pub indices: Arc<Vec<usize>>,
    pub localized: Arc<Vec<String>>,
    pub feed: Arc<Vec<crate::views::activity::ActivityFeedRow>>,
}

pub(crate) struct WorldSessionsCache {
    pub owner: String,
    pub world_id: String,
    pub revision: u64,
    pub sessions: Arc<Vec<Arc<Session>>>,
}

struct PresenceSessionCacheEntry {
    revision: u64,
    hash_salt: String,
    expected_hash: String,
    session: Option<Arc<Session>>,
}

pub(crate) struct VisibleSessionsCache {
    pub category: crate::state::WorldCategory,
    pub search: String,
    pub filters: SessionFilters,
    pub sessions_revision: u64,
    pub contacts_revision: u64,
    pub sessions: Arc<Vec<Arc<Session>>>,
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
    pub(crate) lifecycle: crate::lifecycle::LifecycleMachine,
    pub(crate) background: background::BackgroundState,
    // Task state is private so views/UI only read it through `Root::tasks()`.
    // State child modules may use `self.tasks` for start/update calls, but
    // terminal/retry/dismiss/clear mutations go through the `Root` wrappers in
    // `state/task_actions.rs` so action callbacks are pruned consistently.
    tasks: crate::tasks::TaskCenter,
    // Action callbacks are private too; only `state/task_actions.rs` (a child
    // module) and its tests touch them through the task wrappers.
    task_actions: HashMap<crate::tasks::TaskId, crate::tasks::TaskActions>,
    pub(crate) task_sources: task_sources_media::MediaTaskSources,
    // Task source integration state (see `state/task_sources_mods_auth.rs`).
    mods_task_ids: HashMap<String, crate::tasks::TaskId>,
    mods_sync_task: Option<crate::tasks::TaskId>,
    login_task: Option<task_sources_mods_auth::LoginTaskState>,
    mods_task_progress: HashMap<String, task_sources_mods_auth::ModsProgressTracker>,
    pub(crate) started: bool,
    handler_depth: usize,
    in_drain: bool,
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
    pub(crate) split_list_width: f32,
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
    pub(crate) url_handler: UrlHandlerState,
    pub(crate) store: Option<Store>,
    pub(crate) message_count: Option<u64>,
    pub(crate) session_cache: Arc<SessionCache>,
    pub(crate) net: Net,
    pub(crate) runtime: tokio::runtime::Handle,
    pub(crate) ui_tx: Sender<UiEvent>,
    pub(crate) ui_rx: Option<Receiver<UiEvent>>,

    pub(crate) data_generation: u64,
    pub(crate) me: Option<User>,
    pub(crate) me_id: String,
    pub(crate) telemetry: Option<(u64, u64)>,
    pub(crate) banner: Option<Banner>,
    banner_deadline: Option<std::time::Instant>,
    pub(crate) banner_seq: u64,

    pub(crate) contacts: Vec<Arc<Contact>>,
    pub(crate) people: HashMap<String, Arc<Person>>,
    pub(crate) statuses: HashMap<String, Status>,
    pub(crate) sessions: HashMap<String, Arc<Session>>,
    opened_session_ids: HashSet<String>,
    ended_session_ids: HashSet<String>,
    presence_session_ids: HashMap<String, String>,
    live_statuses: HashSet<String>,
    presence_session_cache: HashMap<String, PresenceSessionCacheEntry>,
    pub(crate) threads: Vec<Arc<ThreadView>>,
    pub(crate) contact_state: HashMap<String, (bool, bool, bool)>,
    pub(crate) loaded_once: bool,

    pub(crate) inventory_owner: String,
    pub(crate) inventory_owner_name: Option<String>,
    pub(crate) inventory_root_path: String,
    pub(crate) inventory_root_label: String,
    pub(crate) inventory_read_only: bool,
    pub(crate) inventory_trail: Vec<InventoryLocation>,
    pub(crate) inventory_path: String,
    pub(crate) inventory_records: Arc<Vec<Record>>,
    pub(crate) inventory_loading: bool,
    pub(crate) inventory_error: Option<String>,
    pub(crate) inventory_selected: Option<String>,
    pub(crate) inventory_view: InventoryView,
    pub(crate) inventory_detail_open: bool,
    pub(crate) inventory_storage: Option<StorageQuota>,
    pub(crate) inventory_upload: Option<UploadView>,
    pub(crate) inventory_search: String,
    pub(crate) inventory_sort: Option<Sort>,
    pub(crate) inventory_all_records: bool,
    pub(crate) all_records: Arc<Vec<Record>>,
    pub(crate) all_records_loading: bool,
    pub(crate) all_records_error: Option<String>,
    pub(crate) all_records_selected: Option<String>,
    pub(crate) all_records_checked: BTreeSet<String>,
    pub(crate) delete_many_roots: Vec<String>,
    pub(crate) delete_many_plan: Vec<String>,
    pub(crate) all_records_filter: AllRecordsFilter,
    pub(crate) all_records_search: String,
    pub(crate) all_records_revision: u64,
    all_records_seq: u64,
    all_records_action_seq: u64,
    all_records_seeded: bool,
    pub(crate) all_records_list_view: Option<AllRecordsListView>,
    pub(crate) all_records_busy: bool,
    pub(crate) move_folder_search: String,
    pub(crate) move_folder_choice: Option<String>,
    pub(crate) delete_stage: u8,
    pub(crate) delete_ack: bool,
    pub(crate) single_instance: Option<cpui_desktop::SingleInstance>,
    pub(crate) applied_theme_key: Option<(Option<String>, Option<String>, Option<String>)>,
    pub(crate) theme_options: Vec<(String, String)>,
    pub(crate) theme_choices_loaded: bool,
    pub(crate) window_opacity_dirty: bool,
    pub(crate) panel_opacity_dirty: bool,
    pub(crate) file_dialog_request: Option<FileDialogRequest>,
    pub(crate) file_dialog_active: Option<FileDialogRequest>,
    pub(crate) inventory_revision: u64,
    inventory_seq: u64,
    pub(crate) inventory_list_view: Option<InventoryListView>,
    pub(crate) threads_revision: u64,
    threads_dirty: bool,
    pub(crate) thread_view_key: Option<(String, u64)>,
    pub(crate) thread_view_rows: Arc<Vec<Arc<ThreadView>>>,
    pub(crate) page_labels: Option<Arc<crate::views::PageLabels>>,
    pub(crate) badge_cache: crate::views::BadgeCache,
    pub(crate) people_revision: u64,
    pub(crate) contacts_revision: u64,
    pub(crate) contact_view_key: Option<(String, u64, u64)>,
    pub(crate) contact_view_rows: Arc<Vec<crate::views::contacts::ContactListRow>>,
    pub(crate) contact_view_unread: Arc<HashMap<String, u32>>,
    pub(crate) mods_revision: u64,
    pub(crate) mods_view_cache: Option<ModsViewCache>,
    pub(crate) mods_detail_cache: Option<ModsDetailCache>,
    pub(crate) activity_revision: u64,
    activity_dirty: bool,
    events_dirty: bool,
    pub(crate) activity_view_cache: Option<ActivityViewCache>,
    pub(crate) community_events_cache: Option<crate::views::activity::CommunityEventsCache>,
    pub(crate) sessions_revision: u64,
    pub(crate) visible_sessions_cache: Option<VisibleSessionsCache>,
    world_session_counts: Option<(u64, HashMap<String, HashMap<String, usize>>)>,
    world_sessions_cache: Option<WorldSessionsCache>,
    pub(crate) world_search: String,
    pub(crate) folder_input: String,
    pub(crate) delete_confirm: String,
    pub(crate) asset_cache: crate::media::AssetCache,
    pub(crate) asset_image_pending: HashSet<crate::media::AssetKey>,
    pub(crate) asset_generation: u64,
    pub(crate) asset_image_failed: HashSet<String>,
    asset_image_retries: HashMap<String, u8>,
    asset_image_retry_at: HashMap<String, std::time::Instant>,
    pub(crate) audio: AudioState,
    audio_request_seq: u64,
    audio_latest: Arc<AtomicU64>,
    pub(crate) media_progress: Option<MediaProgressView>,
    media_progress_shown_id: Option<String>,
    media_progress_by_id: HashMap<String, MediaProgressView>,
    media_pending: HashMap<String, std::time::Instant>,
    pub(crate) voice_recorder: Option<crate::voice::VoiceRecorder>,
    voice_pending: Option<u64>,
    voice_peer: Option<String>,
    voice_seq: u64,

    pub(crate) mods: ModsHandle,
    pub(crate) mods_map: resonite_mod::ModIndex,
    pub(crate) mods_prereq: ModsPrereqSummary,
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
    pub(crate) mods_cancelling: HashSet<String>,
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
    pub(crate) worlds_pending_offset: Option<u32>,
    pub(crate) worlds_has_more: bool,
    pub(crate) worlds_scroll_to_top: bool,
    worlds_seq: u64,
    pub(crate) selected_world: Option<Arc<Record>>,
    pub(crate) world_preview_open: bool,
    pub(crate) world_detail_loading: bool,
    world_detail_seq: u64,
    pub(crate) sessions_list: Vec<Arc<Session>>,
    pub(crate) sessions_loading: bool,
    pub(crate) sessions_error: Option<String>,
    sessions_seq: u64,
    pub(crate) session_filters: SessionFilters,
    pub(crate) selected_session: Option<Arc<Session>>,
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

    pub(crate) profile_worlds: Vec<ProfileWorldLink>,
    pub(crate) profile_worlds_for: Option<String>,
    pub(crate) profile_worlds_loading: bool,
    pub(crate) profile_worlds_error: Option<String>,
    profile_worlds_seq: u64,

    pub(crate) selected_peer: Option<String>,
    composer_drafts: HashMap<String, String>,
    pub(crate) chat_search_open: bool,
    pub(crate) chat_search_query: String,
    pub(crate) chat_search_applied: String,
    pub(crate) chat_search_matches: Vec<usize>,
    pub(crate) chat_search_index: usize,
    pub(crate) chat_search_focus: bool,
    pub(crate) chat_search_scroll_to: Option<usize>,
    pub(crate) reply_target: Option<ReplyTarget>,
    pub(crate) palette_open: bool,
    pub(crate) palette_query: String,
    pub(crate) palette_index: usize,
    pub(crate) palette_focus: bool,
    pub(crate) palette_scroll_to: Option<usize>,
    pub(crate) world_favorites: Vec<Record>,
    pub(crate) world_recents: Vec<Record>,
    pub(crate) adding_account: bool,
    pub(crate) page_contact: Option<String>,
    pub(crate) thread_messages: Arc<ThreadMessages>,
    pub(crate) thread_loading: bool,
    pub(crate) fetched_threads: HashSet<String>,
    pub(crate) detail_open: bool,

    pub(crate) events: Vec<crate::store::EventRow>,
    pub(crate) activity_tab: ActivityTab,
    pub(crate) community_events_loading: bool,
    pub(crate) community_events_error: Option<String>,
    pub(crate) community_events_request: Option<(Language, i32)>,
    community_events_seq: u64,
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
    pub(crate) image_preview: Option<ImagePreview>,
    image_preview_seq: u64,
    pub(crate) image_save_path: String,
    pub(crate) update_calls: u32,
    pub(crate) toast_seq: u64,
    pub(crate) add_results: Vec<User>,
    pub(crate) add_busy: bool,
    add_seq: u64,
    pub(crate) profile_requested: HashSet<String>,

    pub(crate) avatars: crate::media::AvatarCache,
    pub(crate) avatar_pending: HashMap<String, String>,
    pub(crate) avatar_generation: u64,
    avatar_failed: HashMap<String, String>,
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
        root.load_composer_drafts();
        root.load_world_lists();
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

    fn with_backend(
        mut backend: Backend,
        store: Option<Store>,
        me_id: String,
        screen: Screen,
    ) -> Self {
        // Demo and test roots must never write the user's real preferences or
        // touch the system keyring.
        if backend.demo {
            backend.prefs.disable_persistence();
        }
        let debug = std::env::var("RESONITEX_DEBUG").is_ok();
        let prefs = backend.prefs.clone();
        theme::set_theme(prefs.theme_id());
        if let Some(accent) = prefs.accent.as_deref() {
            theme::set_accent(theme::Accent::from_code(accent));
        }
        // Only built-ins are listed at startup; custom theme files are scanned
        // lazily when the Appearance settings tab is shown or reloaded.
        let theme_options = theme::builtin_theme_choices()
            .into_iter()
            .map(|choice| (choice.id, choice.name))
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
            lifecycle: crate::lifecycle::LifecycleMachine::new(),
            background: background::BackgroundState::default(),
            tasks: crate::tasks::TaskCenter::default(),
            task_actions: HashMap::new(),
            task_sources: task_sources_media::MediaTaskSources::default(),
            mods_task_ids: HashMap::new(),
            mods_sync_task: None,
            login_task: None,
            mods_task_progress: HashMap::new(),
            started: false,
            handler_depth: 0,
            in_drain: false,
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
            split_list_width: prefs.split_list_width.unwrap_or(304.0).clamp(220.0, 460.0),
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
            url_handler: UrlHandlerState::default(),
            store,
            message_count: None,
            session_cache: backend.session_cache.clone(),
            net: backend.net.clone(),
            runtime: backend.runtime.clone(),
            ui_tx: backend.tx.clone(),
            ui_rx: backend.rx.clone(),
            data_generation: 0,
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
            opened_session_ids: HashSet::new(),
            ended_session_ids: HashSet::new(),
            presence_session_ids: HashMap::new(),
            live_statuses: HashSet::new(),
            presence_session_cache: HashMap::new(),
            threads: Vec::new(),
            contact_state: HashMap::new(),
            loaded_once: false,
            selected_peer: None,
            composer_drafts: HashMap::new(),
            chat_search_open: false,
            chat_search_query: String::new(),
            chat_search_applied: String::new(),
            chat_search_matches: Vec::new(),
            chat_search_index: 0,
            chat_search_focus: false,
            chat_search_scroll_to: None,
            reply_target: None,
            palette_open: false,
            palette_query: String::new(),
            palette_index: 0,
            palette_focus: false,
            palette_scroll_to: None,
            world_favorites: Vec::new(),
            world_recents: Vec::new(),
            adding_account: false,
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
            inventory_records: Arc::new(Vec::new()),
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
            inventory_sort: None,
            inventory_all_records: false,
            all_records: Arc::new(Vec::new()),
            all_records_loading: false,
            all_records_error: None,
            all_records_selected: None,
            all_records_checked: BTreeSet::new(),
            delete_many_roots: Vec::new(),
            delete_many_plan: Vec::new(),
            all_records_filter: AllRecordsFilter::All,
            all_records_search: String::new(),
            all_records_revision: 0,
            all_records_seq: 0,
            all_records_action_seq: 0,
            all_records_seeded: false,
            all_records_list_view: None,
            all_records_busy: false,
            move_folder_search: String::new(),
            move_folder_choice: None,
            delete_stage: 1,
            delete_ack: false,
            single_instance: None,
            applied_theme_key: None,
            theme_options,
            theme_choices_loaded: false,
            window_opacity_dirty: false,
            panel_opacity_dirty: false,
            file_dialog_request: None,
            file_dialog_active: None,
            inventory_revision: 0,
            inventory_seq: 0,
            inventory_list_view: None,
            threads_revision: 0,
            threads_dirty: false,
            thread_view_key: None,
            thread_view_rows: Arc::new(Vec::new()),
            page_labels: None,
            badge_cache: crate::views::BadgeCache::default(),
            people_revision: 0,
            contacts_revision: 0,
            contact_view_key: None,
            contact_view_rows: Arc::new(Vec::new()),
            contact_view_unread: Arc::new(HashMap::new()),
            mods_revision: 0,
            mods_view_cache: None,
            mods_detail_cache: None,
            activity_revision: 0,
            activity_dirty: false,
            events_dirty: false,
            activity_view_cache: None,
            community_events_cache: None,
            sessions_revision: 0,
            visible_sessions_cache: None,
            world_session_counts: None,
            world_sessions_cache: None,
            world_search: String::new(),
            folder_input: String::new(),
            delete_confirm: String::new(),
            asset_cache: crate::media::AssetCache::new(crate::media::ASSET_CACHE_BUDGET_BYTES),
            asset_image_pending: HashSet::new(),
            asset_generation: 0,
            asset_image_failed: HashSet::new(),
            asset_image_retries: HashMap::new(),
            asset_image_retry_at: HashMap::new(),
            audio: AudioState::default(),
            audio_request_seq: 0,
            audio_latest: Arc::new(AtomicU64::new(0)),
            media_progress: None,
            media_progress_shown_id: None,
            media_progress_by_id: HashMap::new(),
            media_pending: HashMap::new(),
            voice_recorder: None,
            voice_pending: None,
            voice_peer: None,
            voice_seq: 0,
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
            worlds_pending_offset: None,
            worlds_has_more: false,
            worlds_scroll_to_top: false,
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
            mods_prereq: ModsPrereqSummary::default(),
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
            mods_cancelling: HashSet::new(),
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
            community_events_loading: false,
            community_events_error: None,
            community_events_request: None,
            community_events_seq: 0,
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
            image_preview: None,
            image_preview_seq: 0,
            image_save_path: prefs.image_save_dir.clone().unwrap_or_default(),
            update_calls: 0,
            toast_seq: 0,
            add_results: Vec::new(),
            add_busy: false,
            add_seq: 0,
            profile_requested: HashSet::new(),
            avatars: crate::media::AvatarCache::new(crate::media::AVATAR_CACHE_BUDGET_BYTES),
            avatar_pending: HashMap::new(),
            avatar_generation: 0,
            avatar_failed: HashMap::new(),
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

    pub fn demo(mut backend: Backend) -> Self {
        backend.prefs.disable_persistence();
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
                self.ensure_inventory_loaded();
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
        let was_draining = self.in_drain;
        self.in_drain = true;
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
        self.in_drain = was_draining;
        if processed > 0 && !self.in_drain {
            self.flush_deferred_work();
        }
        more
    }

    pub(crate) fn request_threads_refresh(&mut self) {
        self.threads_dirty = true;
    }

    pub(crate) fn flush_deferred_work(&mut self) {
        if self.window_hidden {
            return;
        }
        if self.threads_dirty {
            self.refresh_threads();
        }
        if self.activity_dirty {
            self.activity_dirty = false;
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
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
                let generation = self.data_generation;
                let token = self.voice_seq;
                let peer_id = self.voice_peer.take().unwrap_or_default();
                if self.window_hidden || self.page != Page::Chats {
                    self.voice_pending = None;
                    std::thread::spawn(move || recorder.cancel());
                } else {
                    let tx = self.ui_tx.clone();
                    std::thread::spawn(move || {
                        let result = recorder.stop();
                        let _ = tx.send_blocking(UiEvent::VoiceClip {
                            generation,
                            token,
                            peer_id,
                            result,
                        });
                    });
                }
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
        self.handler_depth += 1;
        self.handle_ui_event(event);
        self.handler_depth -= 1;
        if self.handler_depth == 0 && !self.in_drain {
            self.flush_deferred_work();
        }
    }

    fn handle_ui_event(&mut self, event: UiEvent) {
        match event {
            UiEvent::Net(event) => self.on_net(event),
            UiEvent::CachedLoaded(snapshot) => self.apply_cached_snapshot(snapshot),
            UiEvent::UpdateCheck(result) => {
                self.update.checking = false;
                self.update.checked = true;
                match result {
                    Ok(available) => {
                        if let Some(update) = available.as_ref() {
                            self.notify_update_available(update);
                        }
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
                let resumed = self.prepare_notification_click();
                self.clear_person_editors();
                if self.selected_peer.as_deref() != Some(peer_id.as_str()) {
                    self.clear_profile_worlds();
                }
                self.selected_peer = Some(peer_id.clone());
                self.fetched_threads.remove(&peer_id);
                self.set_page(Page::Chats);
                self.reload_thread();
                self.focus_window_requested = true;
                if resumed {
                    self.finish_notification_click(&peer_id);
                    self.clear_person_editors();
                }
            }
            UiEvent::Events {
                seq,
                generation,
                language,
                offset_seconds,
                result,
            } => {
                if generation != self.data_generation || seq != self.community_events_seq {
                    return;
                }
                self.community_events_loading = false;
                if self.window_hidden
                    || self.page != Page::Activity
                    || self.activity_tab != ActivityTab::Events
                {
                    return;
                }
                if language != self.l10n.language()
                    || offset_seconds != format::local_offset_seconds()
                {
                    return;
                }
                match result {
                    Ok(cards) => {
                        self.community_events_cache =
                            Some(crate::views::activity::CommunityEventsCache {
                                language,
                                offset_seconds,
                                cards: Arc::new(cards),
                            });
                        self.community_events_error = None;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "community events request failed");
                        self.community_events_error = Some(error);
                    }
                }
            }
            UiEvent::Discover {
                seq,
                generation,
                result,
            } => {
                if generation != self.data_generation || seq != self.discover_seq {
                    return;
                }
                self.discover_loading = false;
                if self.window_hidden || self.page != Page::Discover {
                    return;
                }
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
                self.spawn_media_pick_read(peer_id, path);
            }
            UiEvent::MediaPickFailed {
                generation,
                peer_id,
                path,
                filename,
                too_large,
                error,
            } => {
                if generation != self.data_generation {
                    return;
                }
                let source = task_sources_media::ChatUploadSource::File {
                    peer_id,
                    path,
                    filename,
                };
                let task_id = self.start_chat_upload_task(source);
                let error = if too_large {
                    self.l10n.text("media-too-large")
                } else {
                    error
                };
                self.fail_chat_upload_prepare(Some(task_id), &error);
                self.notify_error(if too_large {
                    self.l10n.text("media-too-large")
                } else {
                    self.l10n.text("media-failed")
                });
            }
            UiEvent::MediaReady {
                generation,
                peer_id,
                filename,
                mime,
                data,
                duration_ms,
                source_path,
            } => {
                if generation != self.data_generation {
                    return;
                }
                self.prepare_media_async(peer_id, filename, mime, data, duration_ms, source_path);
            }
            UiEvent::MediaPrepared {
                generation,
                peer_id,
                id,
                at,
                task_id,
                result,
            } => {
                if generation != self.data_generation {
                    return;
                }
                self.finish_prepared_media(peer_id, id, at, task_id, result);
            }
            UiEvent::VoiceStarted {
                generation,
                token,
                peer_id,
                result,
            } => {
                if generation != self.data_generation
                    || self.voice_pending != Some(token)
                    || token != self.voice_seq
                    || self.window_hidden
                    || self.page != Page::Chats
                {
                    if let Ok(recorder) = result {
                        std::thread::spawn(move || recorder.cancel());
                    }
                    return;
                }
                self.voice_pending = None;
                match result {
                    Ok(recorder) => {
                        self.voice_recorder = Some(recorder);
                        self.voice_peer = Some(peer_id);
                        self.notify_info(self.l10n.text("media-recording"));
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not start the microphone");
                        self.notify_error(self.l10n.text("media-mic-unavailable"));
                    }
                }
            }
            UiEvent::VoiceClip {
                generation,
                token,
                peer_id,
                result,
            } => {
                if generation != self.data_generation
                    || token != self.voice_seq
                    || self.window_hidden
                    || self.page != Page::Chats
                {
                    return;
                }
                match result {
                    Ok((data, duration_ms)) => {
                        self.prepare_media_async(
                            peer_id,
                            "voice.wav".into(),
                            "audio/wav".into(),
                            data,
                            Some(duration_ms),
                            None,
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
                generation,
                user_id,
                url,
                image,
            } => {
                if generation != self.avatar_generation {
                    return;
                }
                if self.avatar_pending.get(&user_id).map(String::as_str) != Some(url.as_str()) {
                    return;
                }
                self.avatar_pending.remove(&user_id);
                match image {
                    Some(image) => {
                        self.avatar_failed.remove(&user_id);
                        if !self.window_hidden {
                            self.avatars.insert(&user_id, &url, image);
                        }
                    }
                    None => {
                        if !self.window_hidden {
                            self.avatar_failed.insert(user_id, url);
                        }
                    }
                }
            }
            UiEvent::AssetImageFailed {
                generation,
                url,
                variant,
            } => {
                if generation != self.asset_generation {
                    return;
                }
                let was_pending = self.asset_image_pending.remove(&(url.clone(), variant));
                if was_pending && !self.window_hidden && self.asset_image_is_relevant(&url) {
                    self.retry_asset_image(url);
                }
            }
            UiEvent::AssetImage {
                generation,
                url,
                variant,
                entry,
            } => {
                if generation != self.asset_generation {
                    return;
                }
                self.asset_image_pending.remove(&(url.clone(), variant));
                self.asset_image_retries.remove(&url);
                self.asset_image_retry_at.remove(&url);
                self.asset_image_failed.remove(&url);
                if !self.window_hidden && self.asset_image_is_relevant(&url) {
                    self.asset_cache.insert(
                        &url,
                        crate::media::AssetVariantEntry {
                            bitmap: entry.bitmap,
                            dims: entry.dims,
                            variant,
                        },
                    );
                    if self.panorama_url.as_deref() == Some(url.as_str())
                        && variant == AssetVariant::Original
                    {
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
                self.begin_inventory_upload(path, local);
            }
            UiEvent::DownloadPicked { url, name, path } => {
                self.begin_download_picked(url, name, path);
            }
            UiEvent::DownloadReady {
                name,
                path,
                error,
                task_id,
            } => {
                self.on_download_ready_task(task_id, error.as_deref());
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
            UiEvent::OriginalImageReady { request, result } => {
                let Some(preview) = self.image_preview.as_mut() else {
                    return;
                };
                if preview.original_request != Some(request) {
                    return;
                }
                preview.original_request = None;
                match result {
                    Ok(Some(url)) => {
                        preview.url = url.clone();
                        preview.original_url = Some(url);
                        preview.original_state = OriginalImageState::Ready;
                        preview.zoom = 1.0;
                        preview.pan = (0.0, 0.0);
                    }
                    Ok(None) => {
                        preview.original_state = OriginalImageState::NotImage;
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not inspect item source for an image");
                        preview.original_state = OriginalImageState::Failed;
                    }
                }
            }
            UiEvent::PreviewImageSaved { result, task_id } => {
                self.on_preview_image_save_task(task_id, &result);
                match result {
                    Ok(Some(path)) => {
                        let path = path.display().to_string();
                        let text = self
                            .l10n
                            .text_with("image-saved", &[("path", path.as_str())]);
                        self.notify_info(text);
                    }
                    Ok(None) => {
                        self.notify_error(self.l10n.text("image-not-image"));
                        if let Some(preview) = self.image_preview.as_mut() {
                            preview.original_state = OriginalImageState::NotImage;
                            preview.original_request = None;
                        }
                    }
                    Err(error) => {
                        let text = self
                            .l10n
                            .text_with("image-save-failed", &[("error", error.as_str())]);
                        self.notify_error(text);
                        if let Some(preview) = self.image_preview.as_mut() {
                            preview.original_state = OriginalImageState::Failed;
                            preview.original_request = None;
                        }
                    }
                }
            }
            UiEvent::AudioReady {
                request,
                id,
                url,
                bytes,
            } => {
                if request != self.audio.request
                    || self.audio.loading.as_deref() != Some(id.as_str())
                    || self.window_hidden
                    || self.page != Page::Chats
                {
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
                        request,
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
            UiEvent::AudioStarted {
                request,
                id,
                duration,
            } => {
                if request != self.audio.request
                    || self.audio.loading.as_deref() != Some(id.as_str())
                    || self.window_hidden
                    || self.page != Page::Chats
                {
                    return;
                }
                self.audio.loading = None;
                self.audio.playing = Some(id);
                self.audio.paused = false;
                self.audio.duration = duration;
                self.audio.error = None;
                self.audio.error_id = None;
            }
            UiEvent::AudioEnded { request, id } => {
                if request != self.audio.request || self.window_hidden || self.page != Page::Chats {
                    return;
                }
                if self.audio.playing.as_deref() == Some(id.as_str()) {
                    self.audio.playing = None;
                    self.audio.paused = false;
                    self.audio.duration = None;
                }
            }
            UiEvent::AudioFailed { request, id, error } => {
                if request != self.audio.request || self.window_hidden || self.page != Page::Chats {
                    return;
                }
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
                token,
                label,
                copied,
                total,
            } => {
                if !self.task_sources.migration_token_active(token) {
                    return;
                }
                self.game_migration.running = true;
                self.game_migration.label = label.clone();
                self.game_migration.copied = copied;
                self.game_migration.total = total;
                self.on_migration_progress(&label, copied, total);
            }
            UiEvent::GameMigrationDone {
                token,
                result,
                data_to,
                cache_to,
            } => {
                self.task_sources.finish_migration_worker(token);
                if !self.task_sources.migration_token_active(token) {
                    return;
                }
                self.invalidate_game_derived();
                self.game_migration.running = false;
                match result {
                    Ok(report) => {
                        self.finish_migration_task(report.bytes);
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
                        self.fail_migration_task(&error);
                        self.game_migration.error = Some(error.clone());
                        self.notify_error(
                            self.l10n
                                .text_with("game-migration-failed", &[("error", error.as_str())]),
                        );
                    }
                }
            }
            UiEvent::UrlHandlerStatus(status) => {
                self.url_handler.checking = false;
                self.url_handler.checked = true;
                self.url_handler.handler = status;
            }
            UiEvent::UrlHandlerRegistered { result, status } => {
                self.url_handler.registering = false;
                self.url_handler.checked = true;
                self.url_handler.handler = status;
                match result {
                    Ok(_) => self.notify_info(self.l10n.text("game-url-handler-done")),
                    Err(error) => {
                        let text = self
                            .l10n
                            .text_with("game-url-handler-failed", &[("error", error.as_str())]);
                        self.notify_error(text);
                    }
                }
            }
            UiEvent::RetryAsset(url) => {
                self.asset_image_retry_at.remove(&url);
            }
            UiEvent::MediaTimeout(id) => {
                // Late timeouts for an already finished/unknown message are
                // ignored; never let them fail a newer upload.
                let Some(deadline) = self.media_pending.get(&id).copied() else {
                    return;
                };
                if std::time::Instant::now() < deadline {
                    return;
                }
                self.media_pending.remove(&id);
                if let Some(store) = &self.store {
                    store.mark_failed_if_pending(&id);
                }
                self.fail_chat_upload_timeout(&id);
                self.clear_media_progress_for(&id);
                if self.chats_visible() {
                    self.reload_thread();
                } else {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
            }
            UiEvent::SendTimeout(id) => {
                let failed = self
                    .store
                    .as_ref()
                    .map(|store| store.mark_failed_if_pending(&id))
                    .unwrap_or(false);
                if failed {
                    if self.chats_visible() {
                        self.reload_thread();
                    } else {
                        self.thread_view_key = None;
                    }
                    self.request_threads_refresh();
                }
            }
            UiEvent::AddSearch { seq, query } => {
                if self.add_seq == seq {
                    self.net.send(Command::SearchUsers { query });
                }
            }
            UiEvent::PageRestored {
                generation,
                seq,
                page,
                scope_key,
                result,
            } => match page {
                Page::Inventory => {
                    self.on_inventory_restored(generation, seq, scope_key, result);
                }
                Page::Discover => {
                    self.on_discover_restored(generation, seq, scope_key, result);
                }
                _ => {}
            },
            UiEvent::AllocTrim { seq } => self.handle_alloc_trim(seq),
        }
    }

    fn on_net(&mut self, event: net::Event) {
        self.handler_depth += 1;
        self.handle_net(event);
        self.handler_depth -= 1;
        if self.handler_depth == 0 && !self.in_drain {
            self.flush_deferred_work();
        }
    }

    fn handle_net(&mut self, event: net::Event) {
        match event {
            net::Event::LoginOk {
                user_id,
                token,
                username,
            } => {
                self.login_busy = false;
                self.login_error = None;
                self.reset_login_form();
                self.on_login_ok_task();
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
                self.adding_account = false;
                self.load_composer_drafts();
                self.load_world_lists();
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
                let text = self.login_error_text(&error);
                self.login_error = Some(text.clone());
                self.login_error_field = totp_related.then_some(LoginField::Totp);
                self.fail_login_task(text);
            }
            net::Event::LoggedOut => {
                let was_signed_in = self.screen != Screen::Login;
                let expired = self.l10n.text("login-error-session-expired");
                self.fail_login_task(expired);
                self.adding_account = false;
                self.prefs.clear_auth();
                self.store = None;
                if !self.me_id.is_empty() {
                    self.session_cache
                        .clear_namespace(&format!("account:{}", self.me_id));
                }
                self.me_id.clear();
                self.reset_data();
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
                self.people_revision = self.people_revision.wrapping_add(1);
                self.people.insert(
                    user.id.clone(),
                    Arc::new(Person {
                        id: user.id.clone(),
                        username: user.username.clone(),
                        display_name: user.display_name().to_string(),
                        icon_url: user.profile.as_ref().and_then(|p| p.icon_asset_url()),
                        registered_at: user.registration_date,
                        contact: None,
                        meta: ContactMeta::default(),
                        presence: None,
                    }),
                );
                if let Some(profile) = user.profile.as_ref() {
                    self.profile_tagline = profile.tagline.clone().unwrap_or_default();
                    self.profile_bio = profile.description.clone().unwrap_or_default();
                }
                self.me = Some(user);
                self.screen = Screen::Main;
                self.on_login_me_task();
            }
            net::Event::MeFailed(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                let text = self.error_text(&error);
                self.fail_login_task(text.clone());
                self.notify_error(text);
            }
            net::Event::Contacts(contacts) => {
                let first_load = !self.loaded_once;
                if let Some(store) = &self.store {
                    store.upsert_contacts(&contacts);
                }
                self.apply_contacts(contacts, first_load, self.window_active);
            }
            net::Event::ContactUpdated(contact) => {
                self.apply_contact_update(contact, self.window_active);
            }
            net::Event::ContactsDone => {
                self.loaded_once = true;
                if matches!(self.conn, ConnState::Connecting) {
                    self.conn = ConnState::Connected;
                }
                self.on_login_contacts_done_task();
            }
            net::Event::ContactsFailed(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                let text = self.error_text(&error);
                self.fail_login_task(text.clone());
                self.notify_error(text);
            }
            net::Event::Telemetry { users, sessions } => {
                self.telemetry = Some((users, sessions));
            }
            net::Event::Incoming(message) => {
                let peer = message.counter_party(&self.me_id).to_string();
                let visible_chats = self.chats_visible();
                let unknown = !self.people.contains_key(&peer);
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, std::slice::from_ref(&message));
                }
                self.ensure_person(&peer);
                if unknown && visible_chats {
                    self.request_profile(&peer);
                }
                let active_thread = visible_chats
                    && self.window_active
                    && self.selected_peer.as_deref() == Some(peer.as_str());
                if visible_chats && self.selected_peer.as_deref() == Some(peer.as_str()) {
                    self.patch_open_thread(&message);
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
                if !visible_chats {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
            }
            net::Event::Sent(message) => {
                if let Some(store) = &self.store {
                    store.upsert_messages(&self.me_id, std::slice::from_ref(&message));
                }
                let visible_chats = self.chats_visible();
                if visible_chats
                    && self.selected_peer.as_deref() == Some(message.counter_party(&self.me_id))
                {
                    self.patch_open_thread(&message);
                }
                if !visible_chats {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
            }
            net::Event::Read { ids, recipient } => {
                if let Some(store) = &self.store {
                    store.mark_read(&ids);
                }
                let visible_chats = self.chats_visible();
                let selected = self.selected_peer.as_deref() == Some(recipient.as_str());
                let in_current = visible_chats
                    && !selected
                    && self
                        .thread_messages
                        .messages
                        .iter()
                        .any(|message| ids.iter().any(|id| id == &message.id));
                if visible_chats && (selected || in_current) {
                    self.reload_thread();
                }
                if !visible_chats {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
            }
            net::Event::Status(status) => {
                self.apply_status(status, self.window_active);
            }
            net::Event::Session(session) => {
                if let Some(id) = session.session_id.clone() {
                    // Hub `ReceiveSessionUpdate` payloads can be partial (they
                    // often omit `isValid`/`headlessHost`, whose defaults are
                    // false). Merge them into the known session instead of
                    // replacing it, otherwise a live headless session would be
                    // treated as invalid and vanish from the list.
                    let existing = self.sessions.get(&id).cloned().or_else(|| {
                        self.sessions_list.iter().find_map(|known| {
                            (known.session_id.as_deref() == Some(id.as_str()))
                                .then(|| Arc::clone(known))
                        })
                    });
                    let session = Arc::new(match existing.as_deref() {
                        Some(existing) => merge_session_update(existing, session),
                        None => session,
                    });
                    let position = self
                        .sessions_list
                        .iter()
                        .position(|known| known.session_id.as_deref() == Some(id.as_str()));
                    if let Some(index) = position {
                        self.sessions_list[index] = Arc::clone(&session);
                    } else if session.is_live() {
                        self.sessions_list.push(Arc::clone(&session));
                    }
                    // The hub re-sends `ReceiveSessionUpdate` on status
                    // refreshes, not only when a session starts, and page
                    // caches (including `sessions_list`) are cleared when
                    // leaving Worlds. Remember opened ids independently so
                    // repeated updates never log the same opening twice.
                    if session.is_live()
                        && !self.opened_session_ids.contains(&id)
                        && self.log_session_event("event-session-opened", &session)
                    {
                        self.opened_session_ids.insert(id.clone());
                    }
                    self.sessions.insert(id.clone(), session);
                    self.bump_sessions_revision();
                    let affected = self.presence_affected_by_session(&id, true);
                    self.recompute_presence_ids(&affected);
                }
            }
            net::Event::SessionRemoved(id) => {
                // On a session list page, verify removals against the
                // authoritative `/sessions` snapshot instead of dropping the
                // row immediately. The hub can emit transient/duplicate
                // `RemoveSession` events for a still-live session (observed
                // with multi-region headless hosts sharing one session id),
                // which otherwise makes the list flicker.
                if self.page == Page::Worlds
                    && self.world_category.is_sessions()
                    && !self.window_hidden
                {
                    // The list row is verified against `/sessions` before it
                    // disappears, but activity history and presence must not
                    // miss the ending (a friend may still be online in another
                    // world or browsing).
                    if let Some(index) = self
                        .sessions_list
                        .iter()
                        .position(|session| session.session_id.as_deref() == Some(id.as_str()))
                    {
                        let session = Arc::clone(&self.sessions_list[index]);
                        if !self.ended_session_ids.contains(&id)
                            && self.log_session_event("event-session-ended", &session)
                        {
                            self.ended_session_ids.insert(id.clone());
                        }
                    }
                    if self.sessions.remove(&id).is_some() {
                        self.bump_sessions_revision();
                        let affected = self.presence_affected_by_session(&id, false);
                        self.recompute_presence_ids(&affected);
                    }
                    self.load_sessions(false);
                    return;
                }
                let mut sessions_changed = false;
                if let Some(index) = self
                    .sessions_list
                    .iter()
                    .position(|session| session.session_id.as_deref() == Some(id.as_str()))
                {
                    let session = self.sessions_list.remove(index);
                    sessions_changed = true;
                    // Duplicate or transient `RemoveSession` events are
                    // common; log a session ending only once.
                    if !self.ended_session_ids.contains(&id)
                        && self.log_session_event("event-session-ended", &session)
                    {
                        self.ended_session_ids.insert(id.clone());
                    }
                }
                if self
                    .selected_session
                    .as_ref()
                    .is_some_and(|session| session.session_id.as_deref() == Some(id.as_str()))
                {
                    self.selected_session = None;
                }
                if self.sessions.remove(&id).is_some() {
                    sessions_changed = true;
                }
                if sessions_changed {
                    self.bump_sessions_revision();
                }
                let affected = self.presence_affected_by_session(&id, false);
                self.recompute_presence_ids(&affected);
            }
            net::Event::Thread { peer_id, messages } => {
                let visible_chats = self.chats_visible();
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
                    self.on_login_threads_loaded_task();
                    for message in &messages {
                        let peer = message.counter_party(&self.me_id).to_string();
                        if !self.people.contains_key(&peer) {
                            self.ensure_person(&peer);
                        }
                    }
                    if visible_chats && self.selected_peer.is_some() {
                        self.reload_thread();
                    } else if !visible_chats {
                        self.thread_view_key = None;
                    }
                    self.request_threads_refresh();
                } else {
                    if self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                        self.thread_loading = false;
                    }
                    if visible_chats && self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                        self.reload_thread();
                        self.mark_selected_read();
                    } else {
                        self.thread_view_key = None;
                    }
                    self.request_threads_refresh();
                }
            }
            net::Event::ThreadFailed { peer_id, error } => {
                let visible_chats = self.chats_visible();
                self.fetched_threads.remove(&peer_id);
                if self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                    self.thread_loading = false;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                if visible_chats && self.selected_peer.as_deref() == Some(peer_id.as_str()) {
                    self.reload_thread();
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::ThreadsFailed(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                let text = self.error_text(&error);
                self.fail_login_task(text.clone());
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
                let visible_chats = self.chats_visible();
                if visible_chats {
                    self.reload_thread();
                } else {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
                self.notify_error(self.l10n.text("notice-message-failed"));
                self.desktop_notify(
                    NotificationKind::MessageFailed,
                    self.l10n.text("notifications-message-failed-title"),
                    self.l10n.text("notifications-message-failed-body"),
                    self.window_active,
                );
            }
            net::Event::MediaProgress {
                id,
                stage,
                done,
                total,
            } => {
                if !self.task_sources.chat_upload_message_known(&id)
                    && !self.media_pending.contains_key(&id)
                {
                    return;
                }
                let progress = MediaProgressView { stage, done, total };
                self.set_media_progress_for(&id, progress);
                self.on_chat_upload_progress(&id, stage, done, total);
                if self.media_pending.contains_key(&id) {
                    self.refresh_media_pending(&id);
                    self.spawn_media_timeout(id);
                }
            }
            net::Event::MediaFailed { id, error } => {
                tracing::warn!(%error, %id, "media message failed");
                self.on_chat_upload_failed(&id, &error);
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Failed);
                }
                self.media_pending.remove(&id);
                self.clear_media_progress_for(&id);
                let visible_chats = self.chats_visible();
                if visible_chats {
                    self.reload_thread();
                } else {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
                self.notify_error(self.l10n.text("media-failed"));
            }
            net::Event::MediaSent { id, thumbnail } => {
                self.on_chat_upload_sent(&id);
                self.media_pending.remove(&id);
                self.clear_media_progress_for(&id);
                if let Some(store) = &self.store {
                    store.mark_delivery(&id, Delivery::Sent);
                }
                let visible_chats = self.chats_visible();
                if let Some(url) = thumbnail {
                    self.asset_image_failed.remove(&url);
                    self.asset_image_retries.remove(&url);
                    self.asset_image_retry_at.remove(&url);
                    if visible_chats {
                        self.ensure_asset_image(&url, AssetVariant::Original);
                    }
                }
                if visible_chats && self.selected_peer.is_some() {
                    self.reload_thread();
                } else if !visible_chats {
                    self.thread_view_key = None;
                }
                self.request_threads_refresh();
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
                if seq != self.profile_worlds_seq
                    || self.profile_worlds_for.as_deref() != Some(user_id.as_str())
                {
                    return;
                }
                self.profile_worlds_loading = false;
                if self.active_profile_id() != Some(user_id.as_str()) {
                    return;
                }
                self.profile_worlds_error = None;
                self.profile_worlds = records
                    .into_iter()
                    .map(ProfileWorldLink::from_record)
                    .collect();
            }
            net::Event::UserWorldsFailed {
                seq,
                user_id,
                error,
            } => {
                if seq != self.profile_worlds_seq
                    || self.profile_worlds_for.as_deref() != Some(user_id.as_str())
                {
                    return;
                }
                self.profile_worlds_loading = false;
                if self.active_profile_id() != Some(user_id.as_str()) {
                    return;
                }
                self.profile_worlds_error = Some(error.to_string());
            }
            net::Event::Inventory {
                seq,
                owner,
                path,
                records,
            } => {
                if seq != self.inventory_seq {
                    return;
                }
                self.on_login_storage_loaded_task();
                if self.window_hidden || self.page != Page::Inventory {
                    self.inventory_loading = false;
                    return;
                }
                self.inventory_loading = false;
                if owner == self.inventory_owner && path == self.inventory_path {
                    self.inventory_error = None;
                    self.inventory_records = Arc::new(records);
                    self.inventory_revision = self.inventory_revision.wrapping_add(1);
                    if self.inventory_owner_name.is_none() {
                        self.inventory_owner_name = self
                            .inventory_records
                            .iter()
                            .find_map(|record| record.owner_name.clone());
                    }
                    if let Some(id) = self.inventory_selected.clone() {
                        if !self.inventory_records.iter().any(|record| record.id == id) {
                            self.inventory_selected = None;
                        }
                    }
                }
            }
            net::Event::InventoryLoadFailed { seq, path, error } => {
                if seq != self.inventory_seq {
                    return;
                }
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                if self.login_task.is_some() {
                    let text = self.error_text(&error);
                    self.fail_login_task(text);
                }
                self.inventory_loading = false;
                if self.window_hidden || self.page != Page::Inventory {
                    return;
                }
                if path == self.inventory_path {
                    let text = self.error_text(&error);
                    self.inventory_error = Some(text.clone());
                    self.notify_error(text);
                }
            }
            net::Event::AllRecords { seq, records } => {
                if seq != self.all_records_seq {
                    return;
                }
                self.all_records_loading = false;
                self.all_records_busy = false;
                if self.window_hidden || self.page != Page::Inventory || !self.inventory_all_records
                {
                    return;
                }
                self.all_records_error = None;
                self.all_records = Arc::new(records);
                self.all_records_revision = self.all_records_revision.wrapping_add(1);
                self.all_records_list_view = None;
                let existing: HashSet<&str> = self
                    .all_records
                    .iter()
                    .map(|record| record.id.as_str())
                    .collect();
                self.all_records_checked
                    .retain(|id| existing.contains(id.as_str()));
                if let Some(id) = self.all_records_selected.clone()
                    && !self.all_records.iter().any(|record| record.id == id)
                {
                    self.all_records_selected = None;
                }
            }
            net::Event::AllRecordsFailed { seq, error } => {
                if seq != self.all_records_seq {
                    return;
                }
                self.all_records_busy = false;
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                self.all_records_loading = false;
                if self.window_hidden || self.page != Page::Inventory || !self.inventory_all_records
                {
                    return;
                }
                let text = self.error_text(&error);
                self.all_records_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::RecordAction { seq, kind, error } => {
                if seq != self.all_records_action_seq {
                    self.cancel_record_action_task(seq);
                    return;
                }
                if let Some(error) = error {
                    if net::is_auth_error(&error) {
                        self.on_net(net::Event::LoggedOut);
                        return;
                    }
                    let text = self.error_text(&error);
                    self.fail_record_action_task(seq, &text);
                    self.notify_error(text);
                } else {
                    self.finish_record_action_task(seq);
                    let key = match kind {
                        net::RecordActionKind::Move => "all-records-moved",
                        net::RecordActionKind::Repair => "all-records-repaired",
                        net::RecordActionKind::Delete => "all-records-deleted",
                    };
                    self.notify_info(self.l10n.text(key));
                }
                if !self.window_hidden && self.page == Page::Inventory && self.inventory_all_records
                {
                    // Keep the busy flag until the refreshed list arrives.
                    self.load_all_records();
                } else {
                    self.all_records_busy = false;
                    if !self.window_hidden && self.page == Page::Inventory && !self.demo {
                        self.load_inventory();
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
                self.inventory_records = Arc::new(Vec::new());
                self.inventory_list_view = None;
                self.inventory_revision = self.inventory_revision.wrapping_add(1);
                self.inventory_selected = None;
                self.inventory_storage = None;
                self.inventory_upload = None;
                self.inventory_all_records = false;
                self.all_records_selected = None;
                self.all_records_checked.clear();
                self.delete_many_roots.clear();
                self.delete_many_plan.clear();
                self.all_records_list_view = None;
                self.all_records_seq = self.all_records_seq.wrapping_add(1);
                self.load_inventory();
            }
            net::Event::InventoryFailed {
                upload_id,
                path,
                error,
            } => {
                if upload_id
                    .is_some_and(|upload_id| !self.task_sources.inventory_upload_known(upload_id))
                {
                    return;
                }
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
                if let Some(upload_id) = upload_id {
                    self.fail_inventory_upload(upload_id, &text);
                }
                if upload_failed || upload_id.is_some() {
                    self.desktop_notify(
                        NotificationKind::InventoryUpload,
                        self.l10n.text("notifications-upload-failed-title"),
                        notification_text(&text, 180),
                        self.window_active,
                    );
                }
                if !self.window_hidden
                    && self.page == Page::Inventory
                    && (path == self.inventory_path || path.starts_with("R-"))
                {
                    self.inventory_loading = false;
                    self.inventory_error = Some(text.clone());
                    self.notify_error(text);
                }
            }
            net::Event::InventoryStorage(storage) => {
                self.inventory_storage = Some(storage);
                self.on_login_storage_loaded_task();
            }
            net::Event::StorageFailed(error) => {
                if net::is_auth_error(&error) {
                    self.on_net(net::Event::LoggedOut);
                    return;
                }
                if self.login_task.is_some() {
                    let text = self.error_text(&error);
                    self.fail_login_task(text.clone());
                    self.notify_error(text);
                } else {
                    tracing::warn!(%error, "account storage refresh failed");
                }
            }
            net::Event::InventoryProgress {
                upload_id,
                path,
                stage,
                done,
                total,
            } => {
                if upload_id
                    .is_some_and(|upload_id| !self.task_sources.inventory_upload_known(upload_id))
                {
                    return;
                }
                if let Some(upload_id) = upload_id {
                    self.on_inventory_upload_progress(upload_id, stage, done, total);
                }
                if path == self.inventory_path {
                    self.inventory_upload = Some(UploadView {
                        path: path.clone(),
                        stage,
                        done,
                        total,
                    });
                }
            }
            net::Event::InventoryUploaded {
                upload_id,
                path,
                record,
            } => {
                if upload_id
                    .is_some_and(|upload_id| !self.task_sources.inventory_upload_known(upload_id))
                {
                    return;
                }
                if let Some(upload_id) = upload_id {
                    self.finish_inventory_upload(upload_id);
                }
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
                if self.window_hidden || self.page != Page::Worlds {
                    self.worlds_loading = false;
                    self.worlds_pending_offset = None;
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
                    self.worlds_offset = self
                        .worlds_pending_offset
                        .take()
                        .unwrap_or(self.worlds_offset);
                    let records = Arc::new(records);
                    let current_id = self.selected_world.as_ref().map(|world| world.id.clone());
                    if let Some(current_id) = current_id {
                        self.selected_world = records
                            .iter()
                            .find(|record| record.id == current_id)
                            .cloned()
                            .map(Arc::new);
                    }
                    self.worlds = records;
                }
                self.finish_worlds_loaded();
            }
            net::Event::MyWorlds { seq, records } => {
                if seq != self.worlds_seq {
                    return;
                }
                if self.window_hidden || self.page != Page::Worlds {
                    self.worlds_loading = false;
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
                self.worlds_pending_offset = None;
                self.sessions_loading = false;
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                let text = self.error_text(&error);
                self.worlds_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::WorldDetail { seq, record } => {
                if seq != self.world_detail_seq {
                    return;
                }
                self.world_detail_loading = false;
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                self.selected_world = Some(Arc::new(record));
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
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::Sessions { seq, sessions } => {
                if seq != self.sessions_seq {
                    return;
                }
                self.sessions_loading = false;
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                self.sessions_error = None;
                let sessions: Vec<Arc<Session>> = sessions.into_iter().map(Arc::new).collect();
                self.sessions = sessions
                    .iter()
                    .filter_map(|session| Some((session.session_id.clone()?, Arc::clone(session))))
                    .collect();
                self.opened_session_ids
                    .extend(self.sessions.keys().cloned());
                self.sessions_list = sessions;
                if self.selected_session.as_ref().is_some_and(|selected| {
                    !self
                        .sessions_list
                        .iter()
                        .any(|session| session.session_id == selected.session_id)
                }) {
                    self.selected_session = None;
                }
                self.bump_sessions_revision();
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
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                let text = self.error_text(&error);
                self.sessions_error = Some(text.clone());
                self.notify_error(text);
            }
            net::Event::SessionDetail { seq, session } => {
                if seq != self.session_detail_seq {
                    return;
                }
                self.session_detail_loading = false;
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                self.selected_session = Some(Arc::new(session));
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
                if self.window_hidden || self.page != Page::Worlds {
                    return;
                }
                let text = self.error_text(&error);
                self.notify_error(text);
            }
            net::Event::ServerStatus { seq, status } => {
                if seq != self.status_seq {
                    return;
                }
                self.status_loading = false;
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
                if self.page == Page::Status && !self.window_hidden {
                    self.status_error = None;
                    let mut status = status;
                    trim_server_status_for_storage(&mut status);
                    self.status_data = Some(Arc::new(status));
                }
            }
            net::Event::ServerStatusFailed { seq, error } => {
                if seq != self.status_seq {
                    return;
                }
                self.status_loading = false;
                if self.window_hidden || self.page != Page::Status {
                    return;
                }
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
        self.data_generation = self.data_generation.wrapping_add(1);
        let previous_account = self.me_id.clone();
        if !previous_account.is_empty() {
            self.session_cache
                .clear_namespace(&format!("account:{previous_account}"));
        }
        self.session_cache.clear_private_state();
        self.session_cache.clear_namespace("demo-inventory");
        self.reset_background_drafts_state();
        crate::media::clear_background_stores();

        self.threads_dirty = false;
        self.activity_dirty = false;
        self.events_dirty = false;
        self.me = None;
        self.profile_tagline = String::new();
        self.profile_bio = String::new();
        self.profile_saving = false;
        self.profile_requested = HashSet::new();
        self.clear_profile_worlds();
        self.contacts = Vec::new();
        self.people = HashMap::new();
        self.people_revision = self.people_revision.wrapping_add(1);
        self.contacts_revision = self.contacts_revision.wrapping_add(1);
        self.statuses = HashMap::new();
        self.sessions = HashMap::new();
        self.opened_session_ids.clear();
        self.ended_session_ids.clear();
        self.presence_session_ids.clear();
        self.live_statuses = HashSet::new();
        self.presence_session_cache = HashMap::new();
        self.threads = Vec::new();
        self.threads_revision = self.threads_revision.wrapping_add(1);
        self.thread_view_key = None;
        self.thread_view_rows = Arc::new(Vec::new());
        self.thread_messages = Arc::new(ThreadMessages::default());
        self.thread_loading = false;
        self.selected_peer = None;
        self.page_contact = None;
        self.detail_open = true;
        self.clear_person_editors();
        self.note_input = String::new();
        self.folder_input = String::new();
        self.delete_confirm = String::new();
        self.delete_stage = 1;
        self.delete_ack = false;
        self.composer_drafts = HashMap::new();
        self.chat_search_open = false;
        self.chat_search_query.clear();
        self.chat_search_applied.clear();
        self.chat_search_matches.clear();
        self.chat_search_index = 0;
        self.chat_search_focus = false;
        self.chat_search_scroll_to = None;
        self.reply_target = None;
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_index = 0;
        self.palette_focus = false;
        self.palette_scroll_to = None;
        self.world_favorites.clear();
        self.world_recents.clear();
        self.composer = String::new();
        self.add_results = Vec::new();
        self.add_search = String::new();
        self.add_busy = false;
        self.add_seq = self.add_seq.wrapping_add(1);
        self.dialog = Dialog::None;
        self.dialog_shown = None;
        self.image_preview = None;
        self.image_save_path = self.prefs.image_save_dir.clone().unwrap_or_default();
        self.file_dialog_request = None;
        self.file_dialog_active = None;
        self.fetched_threads = HashSet::new();
        self.loaded_once = false;
        self.contact_state = HashMap::new();
        self.contact_view_key = None;
        self.contact_view_rows = Arc::new(Vec::new());
        self.contact_view_unread = Arc::new(HashMap::new());
        self.visible_sessions_cache = None;
        self.world_session_counts = None;
        self.world_sessions_cache = None;
        self.events = Vec::new();
        self.activity_revision = self.activity_revision.wrapping_add(1);
        self.activity_view_cache = None;
        self.community_events_cache = None;
        self.community_events_request = None;
        self.community_events_loading = false;
        self.community_events_error = None;
        self.community_events_seq = self.community_events_seq.wrapping_add(1);
        self.evict_media_caches();
        self.message_count = None;
        self.telemetry = None;

        self.inventory_records = Arc::new(Vec::new());
        self.inventory_list_view = None;
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_seq = self.inventory_seq.wrapping_add(1);
        self.inventory_owner = self.me_id.clone();
        self.inventory_owner_name = None;
        self.inventory_root_path = "Inventory".into();
        self.inventory_root_label = "Inventory".into();
        self.inventory_read_only = false;
        self.inventory_path = "Inventory".into();
        let inventory_root = self.inventory_root_location();
        self.inventory_trail = vec![inventory_root];
        self.inventory_selected = None;
        self.inventory_loading = false;
        self.inventory_error = None;
        self.inventory_storage = None;
        self.inventory_upload = None;
        self.inventory_search = String::new();
        self.inventory_sort = None;
        self.inventory_all_records = false;
        self.all_records = Arc::new(Vec::new());
        self.all_records_loading = false;
        self.all_records_error = None;
        self.all_records_selected = None;
        self.all_records_checked = BTreeSet::new();
        self.delete_many_roots = Vec::new();
        self.delete_many_plan = Vec::new();
        self.all_records_filter = AllRecordsFilter::All;
        self.all_records_search = String::new();
        self.all_records_revision = self.all_records_revision.wrapping_add(1);
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.all_records_action_seq = self.all_records_action_seq.wrapping_add(1);
        self.all_records_seeded = false;
        self.all_records_list_view = None;
        self.all_records_busy = false;
        self.move_folder_search = String::new();
        self.move_folder_choice = None;
        self.inventory_view = self
            .prefs
            .inventory_view
            .as_deref()
            .map(InventoryView::from_code)
            .unwrap_or(InventoryView::Icons);
        self.inventory_detail_open = true;

        self.stop_voice_recording();
        self.stop_audio_playback();
        self.media_progress = None;
        self.media_progress_shown_id = None;
        self.media_progress_by_id.clear();
        self.media_pending.clear();

        clear_status_view_cache();
        self.status_data = None;
        self.status_loading = false;
        self.status_error = None;
        self.status_incidents_seen = None;
        self.status_seq = self.status_seq.wrapping_add(1);

        self.worlds = Arc::new(Vec::new());
        self.worlds_loading = false;
        self.worlds_error = None;
        self.worlds_offset = 0;
        self.worlds_pending_offset = None;
        self.worlds_has_more = false;
        self.worlds_scroll_to_top = false;
        self.worlds_seq = self.worlds_seq.wrapping_add(1);
        self.selected_world = None;
        self.world_preview_open = false;
        self.world_detail_loading = false;
        self.world_detail_seq = self.world_detail_seq.wrapping_add(1);
        self.sessions_list = Vec::new();
        self.sessions_loading = false;
        self.sessions_error = None;
        self.sessions_seq = self.sessions_seq.wrapping_add(1);
        self.selected_session = None;
        self.session_detail_loading = false;
        self.session_detail_seq = self.session_detail_seq.wrapping_add(1);
        self.bump_sessions_revision();
        self.reset_panorama_state();

        self.discover_items = Arc::new(Vec::new());
        self.discover_selected = None;
        self.discover_loading = false;
        self.discover_error = None;
        self.discover_seq = self.discover_seq.wrapping_add(1);

        self.cleanup_mods_auth_tasks_on_reset();
        self.mods.stop_watching();
        self.mods.invalidate_pending();
        self.mods_map = resonite_mod::ModIndex::new();
        self.mods_prereq = ModsPrereqSummary::default();
        self.mods_view_cache = None;
        self.mods_detail_cache = None;
        self.mods_path_cache = None;
        self.mods_loaded = false;
        self.mods_loading = false;
        self.mods_error = None;
        self.mods_discovering = false;
        self.mods_syncing = false;
        self.mods_folder_dirty = false;
        self.mods_progress = None;
        self.mods_cancelling.clear();
        self.mods_batch_updating = false;
        self.mods_batch_ids = HashSet::new();
        self.mods_seq = self.mods_seq.wrapping_add(1);
        self.mods_discover_seq = self.mods_discover_seq.wrapping_add(1);
        self.mods_sync_seq = self.mods_sync_seq.wrapping_add(1);
        self.mods_revision = self.mods_revision.wrapping_add(1);

        self.banner = None;
        self.banner_deadline = None;
        self.user_menu_open = false;
        self.note_editing = false;
        self.note_edit_peer = None;
        self.cleanup_task_sources_on_reset();
    }

    fn load_cached(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        if let Some(path) = store.path().map(PathBuf::from) {
            let generation = self.data_generation;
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
                        generation,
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
        let generation = self.data_generation;
        self.apply_cached_snapshot(CachedSnapshot {
            generation,
            user_id,
            contacts,
            events,
            meta,
            threads,
        });
    }

    fn apply_cached_snapshot(&mut self, snapshot: CachedSnapshot) {
        let CachedSnapshot {
            generation,
            user_id,
            contacts,
            events,
            meta,
            threads,
        } = snapshot;
        if generation != self.data_generation || self.me_id.is_empty() || self.me_id != user_id {
            return;
        }
        if !self.loaded_once {
            self.contacts = contacts.into_iter().map(Arc::new).collect();
            self.contacts_revision = self.contacts_revision.wrapping_add(1);
            self.rebuild_people_with(meta);
            if self.window_hidden {
                self.threads_dirty = true;
            } else {
                self.refresh_threads_from(threads);
            }
            self.ensure_contact_selection();
        }
        if self.window_hidden {
            if !events.is_empty() {
                self.events_dirty = true;
            }
            return;
        }
        if self.events.is_empty() {
            self.events = events;
            self.activity_dirty = false;
            self.activity_revision = self.activity_revision.wrapping_add(1);
        } else {
            let mut merged = std::mem::take(&mut self.events);
            let mut known: HashSet<i64> = merged.iter().map(|event| event.id).collect();
            for event in events {
                if known.insert(event.id) {
                    merged.push(event);
                }
            }
            merged.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
            merged.truncate(200);
            self.events = merged;
            self.activity_dirty = false;
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
    }

    fn apply_contacts(&mut self, contacts: Vec<Contact>, first_load: bool, window_active: bool) {
        let previous = std::mem::take(&mut self.contact_state);
        let contacts: Vec<Arc<Contact>> = contacts.into_iter().map(Arc::new).collect();
        self.contacts = contacts;
        self.contacts_revision = self.contacts_revision.wrapping_add(1);
        let mut state = HashMap::with_capacity(self.contacts.len());
        let mut transitions = Vec::new();
        for contact in &self.contacts {
            let flags = contact_flags(contact);
            if !first_load
                && let Some(&old) = previous.get(&contact.id)
                && old != flags
            {
                transitions.push((contact.id.clone(), old, flags));
            }
            state.insert(contact.id.clone(), flags);
        }
        self.contact_state = state;
        self.rebuild_people();
        self.request_threads_refresh();
        for (id, old, new) in transitions {
            let name = self
                .people
                .get(&id)
                .map(|person| person.display_name.clone())
                .unwrap_or_else(|| id.clone());
            self.log_contact_transition(&id, old, new, name, window_active);
        }
        self.loaded_once = true;
        self.ensure_contact_selection();
    }

    fn apply_contact_update(&mut self, contact: Contact, window_active: bool) {
        let contact = Arc::new(contact);
        if let Some(store) = &self.store {
            store.upsert_contacts(std::slice::from_ref(contact.as_ref()));
        }
        let id = contact.id.clone();
        let old_flags = self.contact_state.get(&id).copied();
        let old_person = self.people.get(&id).cloned();
        let old_presence = old_person
            .as_ref()
            .and_then(|person| person.presence.clone());
        if let Some(existing) = self.contacts.iter_mut().find(|known| known.id == id) {
            *existing = Arc::clone(&contact);
        } else {
            self.contacts.push(Arc::clone(&contact));
        }
        let flags = contact_flags(&contact);
        self.contact_state.insert(id.clone(), flags);
        self.contacts_revision = self.contacts_revision.wrapping_add(1);
        let (meta, presence, registered_at) = match &old_person {
            Some(existing) => (
                existing.meta.clone(),
                existing.presence.clone(),
                existing.registered_at,
            ),
            None => (
                self.store
                    .as_ref()
                    .map(|store| store.contact_meta(&id))
                    .unwrap_or_default(),
                None,
                None,
            ),
        };
        let mut person = Person::from_contact(Arc::clone(&contact), meta);
        person.presence = presence;
        person.registered_at = registered_at;
        merge_status_snapshot(&mut self.statuses, &id, contact.user_status.as_ref());
        let new_username = person.username.clone();
        let new_display_name = person.display_name.clone();
        let new_icon_url = person.icon_url.clone();
        self.people.insert(id.clone(), Arc::new(person));
        let resolved = self.resolve_presence(&id);
        let resolved =
            presence_with_carried_session(resolved, self.statuses.get(&id), old_presence.as_ref());
        let mut changed = old_person.is_none()
            || old_flags != Some(flags)
            || presence_changed(old_presence.as_ref(), resolved.as_ref());
        if let Some(old) = &old_person {
            changed |= old.username != new_username
                || old.display_name != new_display_name
                || old.icon_url != new_icon_url
                || old.registered_at != registered_at
                || old.contact.as_ref().is_none_or(|old_contact| {
                    old_contact.contact_status != contact.contact_status
                        || old_contact.is_accepted != contact.is_accepted
                });
        }
        if let Some(current) = self.people.get_mut(&id) {
            Arc::make_mut(current).presence = resolved;
        }
        if changed {
            self.people_revision = self.people_revision.wrapping_add(1);
        }
        if let Some(old) = old_flags
            && old != flags
        {
            let name = self
                .people
                .get(&id)
                .map(|person| person.display_name.clone())
                .unwrap_or_else(|| id.clone());
            self.log_contact_transition(&id, old, flags, name, window_active);
        }
        self.loaded_once = true;
        self.ensure_contact_selection();
        self.request_threads_refresh();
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
        let old_people = std::mem::take(&mut self.people);
        let mut people: HashMap<String, Arc<Person>> = HashMap::with_capacity(self.contacts.len());
        let mut contact_ids: HashSet<String> = HashSet::with_capacity(self.contacts.len());
        for contact in &self.contacts {
            let id = contact.id.clone();
            contact_ids.insert(id.clone());
            let (meta, presence, registered_at) = match old_people.get(&id) {
                Some(existing) => (
                    existing.meta.clone(),
                    existing.presence.clone(),
                    existing.registered_at,
                ),
                None => (
                    stored_meta.get(&id).cloned().unwrap_or_default(),
                    None,
                    None,
                ),
            };
            let mut person = Person::from_contact(Arc::clone(contact), meta);
            person.presence = presence;
            person.registered_at = registered_at;
            merge_status_snapshot(&mut self.statuses, &id, contact.user_status.as_ref());
            people.insert(id, Arc::new(person));
        }
        let thread_peers: HashSet<&str> = self.threads.iter().map(|t| t.peer_id.as_str()).collect();
        let active_profile = self.active_profile_id().map(str::to_string);
        for (id, person) in &old_people {
            if people.contains_key(id) {
                continue;
            }
            let keep = *id == self.me_id
                || self.selected_peer.as_deref() == Some(id.as_str())
                || self.page_contact.as_deref() == Some(id.as_str())
                || active_profile.as_deref() == Some(id.as_str())
                || thread_peers.contains(id.as_str());
            if !keep {
                continue;
            }
            let carried = Person {
                id: person.id.clone(),
                username: person.username.clone(),
                display_name: person.display_name.clone(),
                icon_url: person.icon_url.clone(),
                registered_at: person.registered_at,
                contact: None,
                meta: person.meta.clone(),
                presence: person.presence.clone(),
            };
            people.insert(id.clone(), Arc::new(carried));
        }
        drop(thread_peers);
        self.people = people;
        self.statuses
            .retain(|id, _| contact_ids.contains(id) || *id == self.me_id);
        let status_ids: HashSet<String> = self.statuses.keys().cloned().collect();
        self.live_statuses.retain(|id| status_ids.contains(id));
        self.people_revision = self.people_revision.wrapping_add(1);
        self.recompute_presence_inner();
        self.update_contact_state();
    }

    fn update_contact_state(&mut self) {
        self.contact_state = self
            .contacts
            .iter()
            .map(|c| (c.id.clone(), contact_flags(c)))
            .collect();
    }

    fn log_contact_transition(
        &mut self,
        id: &str,
        old_flags: (bool, bool, bool),
        new_flags: (bool, bool, bool),
        name: String,
        window_active: bool,
    ) {
        let (old_friend, old_incoming, old_outgoing) = old_flags;
        let (friend, incoming, _outgoing) = new_flags;
        if incoming && !old_incoming {
            self.log_event(
                "contact",
                Some(id),
                "event-contact-request",
                &[("name", name.clone())],
            );
            let body = self.l10n.text("notifications-contact-request-body");
            self.desktop_notify(
                NotificationKind::ContactRequest,
                name.clone(),
                body,
                window_active,
            );
        }
        if friend && !old_friend {
            let key = if old_incoming {
                "event-contact-accepted-incoming"
            } else if old_outgoing {
                "event-contact-accepted-outgoing"
            } else {
                "event-contact-added"
            };
            self.log_event("contact", Some(id), key, &[("name", name.clone())]);
            let body = self.l10n.text("notifications-contact-accepted-body");
            self.desktop_notify(
                NotificationKind::ContactAccepted,
                name.clone(),
                body,
                window_active,
            );
        }
        if old_friend && !friend {
            self.log_event(
                "contact",
                Some(id),
                "event-contact-removed",
                &[("name", name)],
            );
        }
    }

    pub(crate) fn ensure_person(&mut self, id: &str) {
        if self.people.contains_key(id) {
            return;
        }
        let contact = self
            .contacts
            .iter()
            .find(|contact| contact.id == id)
            .cloned();
        if let Some(contact) = contact {
            let meta = self
                .store
                .as_ref()
                .map(|s| s.contact_meta(id))
                .unwrap_or_default();
            let mut person = Person::from_contact(contact, meta);
            person.presence = self.resolve_presence(id);
            self.people.insert(id.to_string(), Arc::new(person));
        } else {
            self.people
                .insert(id.to_string(), Arc::new(Person::placeholder(id)));
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn apply_user_profile(&mut self, user: &User) {
        self.ensure_person(&user.id);
        if let Some(person) = self.people.get_mut(&user.id) {
            let person = Arc::make_mut(person);
            person.registered_at = user.registration_date;
            if person.contact.is_none() {
                person.username = user.username.clone();
                person.display_name = user.display_name().to_string();
                person.icon_url = user.profile.as_ref().and_then(|p| p.icon_asset_url());
            }
        }
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    fn apply_status(&mut self, status: Status, window_active: bool) {
        let id = status.user_id.clone();
        let status_explicit_no_session = status.current_session_index < 0;
        let previous_online = self.statuses.get(&id).map(|s| s.online_status.is_online());
        let old_presence = self.people.get(&id).and_then(|p| p.presence.clone());
        let previous_session = self.presence_session_ids.get(&id).cloned().or_else(|| {
            old_presence
                .as_ref()
                .and_then(|p| p.session.as_ref())
                .and_then(|s| s.session_id.clone())
        });
        self.statuses.insert(id.clone(), status);
        // The first live status per user is a baseline, not a transition; this
        // keeps cached contact snapshots from filling the log on every launch.
        let first_live = self.live_statuses.insert(id.clone());
        let resolved = self.resolve_presence(&id);
        let presence =
            presence_with_carried_session(resolved, self.statuses.get(&id), old_presence.as_ref());
        if !self.people.contains_key(&id) {
            self.presence_session_cache.remove(&id);
            self.presence_session_ids.remove(&id);
        }
        let mut presence_diff = false;
        if let Some(person) = self.people.get_mut(&id) {
            presence_diff = presence_changed(person.presence.as_ref(), presence.as_ref());
            Arc::make_mut(person).presence = presence.clone();
        }
        if presence_diff {
            self.people_revision = self.people_revision.wrapping_add(1);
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
                    }
                } else if now_online && !first_live {
                    let session_id = presence.session.as_ref().and_then(|s| s.session_id.clone());
                    if session_id.is_some() && session_id != previous_session {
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
        }
        if let Some(session_id) = presence
            .as_ref()
            .and_then(|presence| presence.session.as_ref())
            .and_then(|session| session.session_id.clone())
        {
            self.presence_session_ids.insert(id.clone(), session_id);
        } else if presence.as_ref().is_none_or(|presence| !presence.online)
            || status_explicit_no_session
        {
            // Keep the last session id through partial status updates that
            // omit session metadata; only a genuinely offline or explicitly
            // session-less status resets it.
            self.presence_session_ids.remove(&id);
        }
        let is_contact = self
            .people
            .get(&id)
            .and_then(|person| person.contact.as_ref())
            .is_some();
        let now_online = presence.as_ref().is_some_and(|presence| presence.online);
        if is_contact
            && ((now_online && previous_online != Some(true))
                || (!now_online && previous_online == Some(true)))
        {
            let now = Utc::now();
            if let Some(store) = &self.store {
                store.touch_seen_online(&id, now);
            }
            let mut meta_changed = false;
            if let Some(person) = self.people.get_mut(&id)
                && let person = Arc::make_mut(person)
                && person.meta.last_seen_online != Some(now)
            {
                person.meta.last_seen_online = Some(now);
                meta_changed = true;
            }
            if meta_changed {
                self.people_revision = self.people_revision.wrapping_add(1);
            }
        }
    }

    fn recompute_presence_inner(&mut self) {
        let ids: Vec<String> = self.people.keys().cloned().collect();
        self.recompute_presence_ids(&ids);
        self.presence_session_cache
            .retain(|id, _| self.people.contains_key(id));
        self.presence_session_ids
            .retain(|id, _| self.people.contains_key(id));
    }

    fn recompute_presence_ids(&mut self, ids: &[String]) {
        let mut changed = false;
        let mut sessions: Vec<(String, Option<String>)> = Vec::new();
        for id in ids {
            if !self.people.contains_key(id) {
                self.presence_session_cache.remove(id);
                self.presence_session_ids.remove(id);
                continue;
            }
            let presence = self.resolve_presence(id);
            let session_id = presence
                .as_ref()
                .and_then(|presence| presence.session.as_ref())
                .and_then(|session| session.session_id.clone());
            let offline = presence.as_ref().is_none_or(|presence| !presence.online);
            if let Some(person) = self.people.get_mut(id) {
                if presence_changed(person.presence.as_ref(), presence.as_ref()) {
                    Arc::make_mut(person).presence = presence;
                    changed = true;
                }
            }
            if session_id.is_some() || offline {
                sessions.push((id.clone(), session_id));
            }
        }
        for (id, session_id) in sessions {
            if let Some(session_id) = session_id {
                self.presence_session_ids.insert(id, session_id);
            } else {
                self.presence_session_ids.remove(&id);
            }
        }
        if changed {
            self.people_revision = self.people_revision.wrapping_add(1);
        }
    }

    fn bump_sessions_revision(&mut self) {
        self.sessions_revision = self.sessions_revision.wrapping_add(1);
        self.presence_session_cache.clear();
    }

    fn presence_affected_by_session(&self, session_id: &str, include_added: bool) -> Vec<String> {
        let mut ids = Vec::new();
        for (id, person) in &self.people {
            let current = person
                .presence
                .as_ref()
                .and_then(|presence| presence.session.as_ref())
                .and_then(|session| session.session_id.as_deref());
            if current == Some(session_id) {
                ids.push(id.clone());
                continue;
            }
            if include_added && current.is_none() {
                let Some(status) = self.statuses.get(id) else {
                    continue;
                };
                if status.current_session_index < 0 {
                    continue;
                }
                let Some(meta) = status.sessions.get(status.current_session_index as usize) else {
                    continue;
                };
                if session_hash(session_id, &status.hash_salt)
                    .eq_ignore_ascii_case(&meta.session_hash)
                {
                    ids.push(id.clone());
                }
            }
        }
        ids
    }

    fn resolve_presence(&mut self, user_id: &str) -> Option<PresenceView> {
        let (online_status, session_type, app_version, session_request) =
            match self.statuses.get(user_id) {
                Some(status) => {
                    let session_request =
                        if status.online_status.is_online() && status.current_session_index >= 0 {
                            status
                                .sessions
                                .get(status.current_session_index as usize)
                                .map(|meta| (status.hash_salt.clone(), meta.session_hash.clone()))
                        } else {
                            None
                        };
                    (
                        status.online_status,
                        status.session_type,
                        status.app_version.clone(),
                        session_request,
                    )
                }
                None => {
                    self.presence_session_cache.remove(user_id);
                    return None;
                }
            };
        let session = if let Some((hash_salt, expected_hash)) = session_request {
            let cached = self
                .presence_session_cache
                .get(user_id)
                .filter(|entry| {
                    entry.revision == self.sessions_revision
                        && entry.hash_salt == hash_salt
                        && entry.expected_hash == expected_hash
                })
                .map(|entry| entry.session.clone());
            if let Some(cached) = cached {
                cached
            } else {
                let found = self.sessions.values().find_map(|candidate| {
                    let session_id = candidate.session_id.as_deref()?;
                    session_hash(session_id, &hash_salt)
                        .eq_ignore_ascii_case(&expected_hash)
                        .then(|| Arc::clone(candidate))
                });
                self.presence_session_cache.insert(
                    user_id.to_string(),
                    PresenceSessionCacheEntry {
                        revision: self.sessions_revision,
                        hash_salt,
                        expected_hash,
                        session: found.clone(),
                    },
                );
                found
            }
        } else {
            self.presence_session_cache.remove(user_id);
            None
        };
        Some(PresenceView {
            status: online_status,
            online: online_status.is_online(),
            session_type,
            session,
            app_version,
        })
    }

    pub(crate) fn refresh_threads(&mut self) {
        let Some(store) = &self.store else {
            self.threads.clear();
            self.threads_revision = self.threads_revision.wrapping_add(1);
            self.threads_dirty = false;
            return;
        };
        if self.me_id.is_empty() {
            self.threads.clear();
            self.threads_revision = self.threads_revision.wrapping_add(1);
            self.threads_dirty = false;
            return;
        }
        let rows: Vec<ThreadRow> = store.threads(&self.me_id);
        self.refresh_threads_from(rows);
    }

    pub(crate) fn filtered_threads(&mut self) -> Arc<Vec<Arc<ThreadView>>> {
        let revision = self.threads_revision;
        if let Some((query, cached_revision)) = &self.thread_view_key
            && *cached_revision == revision
            && query == self.chat_search.as_str()
        {
            return self.thread_view_rows.clone();
        }
        let query = self.chat_search.trim().to_lowercase();
        let mut content_matches: HashMap<String, String> = HashMap::new();
        if !query.is_empty()
            && let Some(store) = &self.store
        {
            let raw_query = self.chat_search.trim();
            for hit in store.search_messages(raw_query, 400) {
                content_matches
                    .entry(hit.peer_id)
                    .or_insert_with(|| search_snippet(&hit.body, raw_query));
            }
        }
        let rows: Vec<Arc<ThreadView>> = self
            .threads
            .iter()
            .filter_map(|thread| {
                if query.is_empty() {
                    return Some(thread.clone());
                }
                let name_match = crate::ui::rtf::plain_text(&thread.name)
                    .to_lowercase()
                    .contains(&query);
                let preview_match = crate::ui::rtf::plain_text(&thread.preview)
                    .to_lowercase()
                    .contains(&query);
                let content_snippet = content_matches.get(&thread.peer_id);
                if name_match || preview_match || content_snippet.is_some() {
                    if let Some(snippet) = content_snippet {
                        let mut updated = (**thread).clone();
                        updated.preview = snippet.clone();
                        Some(Arc::new(updated))
                    } else {
                        Some(thread.clone())
                    }
                } else {
                    None
                }
            })
            .collect();
        self.thread_view_rows = Arc::new(rows);
        self.thread_view_key = Some((self.chat_search.clone(), revision));
        self.thread_view_rows.clone()
    }

    fn refresh_threads_from(&mut self, rows: Vec<ThreadRow>) {
        self.threads_revision = self.threads_revision.wrapping_add(1);
        self.threads_dirty = false;
        self.message_count = None;
        let mut threads: Vec<(String, ThreadView)> = rows
            .into_iter()
            .map(|row| {
                let person = self.people.get(&row.peer_id);
                let name = person
                    .map(|p| p.display_name.clone())
                    .unwrap_or_else(|| row.peer_id.clone());
                let name = cap_thread_name(&name);
                let preview = match MessageKind::from_wire(&row.last_kind) {
                    MessageKind::Text => {
                        row.last_body.lines().next().unwrap_or_default().to_string()
                    }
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
                let preview = truncate_chars(
                    &crate::ui::rtf::plain_text(&preview),
                    THREAD_PREVIEW_MAX_CHARS,
                );
                let sort_name = crate::ui::rtf::plain_text(&name).to_lowercase();
                (
                    sort_name,
                    ThreadView {
                        peer_id: row.peer_id,
                        name,
                        preview,
                        at: row.last_at,
                        unread: row.unread,
                        pinned: person.map(|p| p.meta.pinned).unwrap_or(false),
                    },
                )
            })
            .collect();
        threads.sort_by(|a, b| {
            b.1.pinned
                .cmp(&a.1.pinned)
                .then_with(|| b.1.at.cmp(&a.1.at))
                .then_with(|| a.0.cmp(&b.0))
        });
        self.threads = threads
            .into_iter()
            .map(|(_, thread)| Arc::new(thread))
            .collect();
    }

    pub(crate) fn select_peer(&mut self, peer: String) {
        let changed = self.selected_peer.as_deref() != Some(peer.as_str());
        if changed {
            self.clear_profile_worlds();
            self.stash_composer_draft();
            let draft = self.composer_drafts.get(&peer).cloned().unwrap_or_default();
            self.composer = draft;
            self.close_chat_search();
            self.reply_target = None;
        }
        self.selected_peer = Some(peer.clone());
        if self.page != Page::Chats {
            let old = self.page;
            self.clear_page_caches(old);
            self.evict_media_caches();
            self.stop_audio_playback();
            self.stop_voice_recording();
        } else if changed {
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

    fn patch_open_thread(&mut self, message: &Message) {
        let Some(selected) = self.selected_peer.as_deref() else {
            return;
        };
        if selected != message.counter_party(&self.me_id) {
            return;
        }
        let body = match &message.content {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        let stored = StoredMessage {
            id: message.id.clone(),
            sender_id: message.sender_id.clone(),
            kind: crate::store::wire_kind(&message.message_type).to_string(),
            body,
            sent_at: message.sent_at().unwrap_or_else(Utc::now),
            read_at: message.read_time,
            delivery: Delivery::Sent,
        };
        Arc::make_mut(&mut self.thread_messages).upsert(stored);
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
        self.save_composer_draft(&peer, &text);
    }

    pub(crate) fn sync_composer_draft(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            return;
        };
        let text = self.composer.to_string();
        self.save_composer_draft(&peer, &text);
    }

    fn save_composer_draft(&mut self, peer: &str, text: &str) {
        if text.is_empty() {
            self.composer_drafts.remove(peer);
        } else {
            self.composer_drafts
                .insert(peer.to_string(), text.to_string());
        }
        if let Some(store) = &self.store {
            store.set_draft(peer, text);
        }
    }

    /// Loads saved composer drafts for the signed-in account from its store.
    pub(crate) fn load_composer_drafts(&mut self) {
        self.composer_drafts = self
            .store
            .as_ref()
            .map(|store| store.drafts())
            .unwrap_or_default();
    }

    /// Loads the account's favorite and recently viewed worlds from its store.
    pub(crate) fn load_world_lists(&mut self) {
        if let Some(store) = &self.store {
            self.world_favorites = store.world_favorites();
            self.world_recents = store.world_recents();
        } else {
            self.world_favorites.clear();
            self.world_recents.clear();
        }
    }

    pub(crate) fn is_world_favorite(&self, id: &str) -> bool {
        self.world_favorites.iter().any(|record| record.id == id)
    }

    pub(crate) fn toggle_world_favorite(&mut self, record: &Record) {
        let favorite = self.store.as_ref().map_or_else(
            || !self.is_world_favorite(&record.id),
            |store| !store.world_favorite(&record.id),
        );
        if let Some(store) = &self.store {
            store.set_world_favorite(record, favorite);
        }
        self.world_favorites.retain(|saved| saved.id != record.id);
        if favorite {
            self.world_favorites.insert(0, record.clone());
            self.notify_info(self.l10n.text("worlds-favorite-added"));
        } else {
            self.notify_info(self.l10n.text("worlds-favorite-removed"));
        }
        if self.world_category == WorldCategory::Favorites {
            self.refresh_local_worlds();
        }
    }

    /// Opens a world the user chose explicitly and records it in recent views.
    pub(crate) fn view_world(&mut self, record: impl Into<Arc<Record>>) {
        let record = record.into();
        self.record_world_view(record.as_ref());
        self.open_world(record);
    }

    fn record_world_view(&mut self, record: &Record) {
        if let Some(store) = &self.store {
            store.record_world_recent(record);
        }
        self.world_recents.retain(|saved| saved.id != record.id);
        self.world_recents.insert(0, record.clone());
        if self.world_recents.len() > 30 {
            self.world_recents.truncate(30);
        }
        if self.world_category == WorldCategory::Recent {
            self.refresh_local_worlds();
        }
    }

    /// Rebuilds the visible list for locally stored world categories without
    /// clearing the current selection.
    fn refresh_local_worlds(&mut self) {
        if !self.world_category.is_local() {
            return;
        }
        let source = match self.world_category {
            WorldCategory::Favorites => &self.world_favorites,
            _ => &self.world_recents,
        };
        let query = self.world_search.trim().to_lowercase();
        let worlds: Vec<Record> = source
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
        self.worlds = Arc::new(worlds);
    }

    pub(crate) fn open_chat_search(&mut self) {
        if self.screen != Screen::Main || self.page != Page::Chats || self.selected_peer.is_none() {
            return;
        }
        self.chat_search_open = true;
        self.chat_search_focus = true;
    }

    pub(crate) fn close_chat_search(&mut self) {
        self.chat_search_open = false;
        self.chat_search_query.clear();
        self.chat_search_applied.clear();
        self.chat_search_matches.clear();
        self.chat_search_index = 0;
        self.chat_search_focus = false;
        self.chat_search_scroll_to = None;
    }

    pub(crate) fn open_palette(&mut self) {
        if self.screen != Screen::Main {
            return;
        }
        self.palette_open = true;
        self.palette_focus = true;
        self.palette_query.clear();
        self.palette_index = 0;
        self.palette_scroll_to = None;
    }

    pub(crate) fn close_palette(&mut self) {
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_index = 0;
        self.palette_focus = false;
        self.palette_scroll_to = None;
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
        let body = match &self.reply_target {
            Some(reply) => reply_quote_body(&reply.snippet, &text),
            None => text,
        };
        if self.send_to(&peer, &body) {
            self.save_composer_draft(&peer, "");
            self.reply_target = None;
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

    pub(crate) fn clear_profile_worlds(&mut self) {
        self.profile_worlds.clear();
        self.profile_worlds_for = None;
        self.profile_worlds_loading = false;
        self.profile_worlds_error = None;
        self.profile_worlds_seq = self.profile_worlds_seq.wrapping_add(1);
    }

    pub(crate) fn active_profile_id(&self) -> Option<&str> {
        if self.window_hidden || self.screen != Screen::Main {
            return None;
        }
        match self.page {
            Page::Contacts => self.page_contact.as_deref(),
            Page::Chats if self.detail_open => self.selected_peer.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn ensure_profile_worlds(&mut self, user_id: &str) {
        if self.window_hidden || self.active_profile_id() != Some(user_id) {
            return;
        }
        if self.profile_worlds_for.as_deref() == Some(user_id) {
            return;
        }
        self.profile_worlds_for = Some(user_id.to_string());
        self.profile_worlds.clear();
        self.profile_worlds_error = None;
        self.profile_worlds_seq = self.profile_worlds_seq.wrapping_add(1);
        if self.demo {
            self.profile_worlds_loading = false;
            return;
        }
        self.profile_worlds_loading = true;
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

    /// Attach a clipboard image to the open conversation through the regular
    /// media preparation and upload pipeline, without a temporary file.
    pub(crate) fn attach_clipboard_image(&mut self, peer_id: String, image: cpui::ClipboardImage) {
        if peer_id.is_empty() || self.me_id.is_empty() {
            return;
        }
        self.prepare_media_async(
            peer_id,
            "Clipboard image.png".to_string(),
            "image/png".to_string(),
            image.into_png(),
            None,
            None,
        );
    }

    pub(crate) fn toggle_voice(&mut self) {
        let tx = self.ui_tx.clone();
        if let Some(recorder) = self.voice_recorder.take() {
            let generation = self.data_generation;
            let token = self.voice_seq;
            let peer_id = self.voice_peer.take().unwrap_or_default();
            std::thread::spawn(move || {
                let result = recorder.stop();
                let _ = tx.send_blocking(UiEvent::VoiceClip {
                    generation,
                    token,
                    peer_id,
                    result,
                });
            });
            return;
        }
        if self.voice_pending.is_some() {
            return;
        }
        let Some(peer_id) = self.selected_peer.clone() else {
            return;
        };
        self.voice_seq = self.voice_seq.wrapping_add(1);
        let token = self.voice_seq;
        self.voice_pending = Some(token);
        let generation = self.data_generation;
        std::thread::spawn(move || {
            let result = crate::voice::VoiceRecorder::start();
            let _ = tx.send_blocking(UiEvent::VoiceStarted {
                generation,
                token,
                peer_id,
                result,
            });
        });
    }

    pub(crate) fn cancel_voice(&mut self) {
        self.stop_voice_recording();
    }

    /// Cancels any pending or active voice recording and invalidates stale
    /// start/clip completions.
    pub(crate) fn stop_voice_recording(&mut self) {
        self.voice_seq = self.voice_seq.wrapping_add(1);
        self.voice_pending = None;
        self.voice_peer = None;
        if let Some(recorder) = self.voice_recorder.take() {
            std::thread::spawn(move || recorder.cancel());
        }
    }

    /// Stops audio playback, releases the worker and invalidates stale audio
    /// completions. The worker is respawned lazily on the next play request.
    pub(crate) fn stop_audio_playback(&mut self) {
        self.audio_request_seq = self.audio_request_seq.wrapping_add(1);
        self.audio_latest
            .store(self.audio_request_seq, Ordering::Relaxed);
        if let Some(worker) = self.audio.worker.take() {
            let _ = worker.send(AudioCommand::Stop);
            let _ = worker.send(AudioCommand::Shutdown);
        }
        self.audio = AudioState::default();
    }

    fn chats_visible(&self) -> bool {
        !self.window_hidden && self.page == Page::Chats
    }

    fn set_media_progress_for(&mut self, id: &str, progress: MediaProgressView) {
        self.media_progress_by_id
            .insert(id.to_string(), progress.clone());
        self.media_progress = Some(progress);
        self.media_progress_shown_id = Some(id.to_string());
    }

    fn clear_media_progress_for(&mut self, id: &str) {
        self.media_progress_by_id.remove(id);
        if self.media_progress_shown_id.as_deref() != Some(id) {
            return;
        }
        let next = self
            .media_progress_by_id
            .iter()
            .next()
            .map(|(next_id, view)| (next_id.clone(), view.clone()));
        if let Some((next_id, view)) = next {
            self.media_progress = Some(view);
            self.media_progress_shown_id = Some(next_id);
        } else {
            self.media_progress = None;
            self.media_progress_shown_id = None;
        }
    }

    fn refresh_media_pending(&mut self, id: &str) {
        if let Some(deadline) = self.media_pending.get_mut(id) {
            *deadline = Instant::now() + Duration::from_secs(120);
        }
    }

    fn prepare_media_async(
        &mut self,
        peer_id: String,
        filename: String,
        mime: String,
        data: Vec<u8>,
        duration_ms: Option<u64>,
        source_path: Option<PathBuf>,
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
            let error = self.l10n.text("media-too-large");
            if let Some(path) = source_path {
                let source = task_sources_media::ChatUploadSource::File {
                    peer_id,
                    path,
                    filename,
                };
                let task_id = self.start_chat_upload_task(source);
                self.fail_chat_upload_prepare(Some(task_id), &error);
            } else {
                self.fail_chat_upload_without_retry(&filename, &error);
            }
            self.notify_error(error);
            return;
        }
        let (source, worker_data) = match source_path {
            Some(path) => (
                task_sources_media::ChatUploadSource::File {
                    peer_id: peer_id.clone(),
                    path,
                    filename: filename.clone(),
                },
                data,
            ),
            None => {
                let shared = Arc::new(data);
                (
                    task_sources_media::ChatUploadSource::Bytes {
                        peer_id: peer_id.clone(),
                        filename: filename.clone(),
                        mime: mime.clone(),
                        data: Arc::clone(&shared),
                        duration_ms,
                    },
                    (*shared).clone(),
                )
            }
        };
        let id = format!("MSG-{}", uuid::Uuid::new_v4());
        let task_id = self.start_chat_upload_task(source);
        let at = Utc::now();
        let generation = self.data_generation;
        let id_for_worker = id.clone();
        let machine_id = resonite_api::device_uid(&self.prefs.machine_id);
        let me_id = self.me_id.clone();
        let session_cache = self.session_cache.clone();
        let is_image = mime.starts_with("image/");
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        self.set_media_progress_for(
            &id,
            MediaProgressView {
                stage: UploadStage::Reading,
                done: 0,
                total: 1,
            },
        );
        runtime.spawn(async move {
            let decode_permit = if is_image {
                Some(crate::media::decode_permit().await)
            } else {
                None
            };
            let result =
                tokio::task::spawn_blocking(move || -> Result<Box<PreparedMedia>, String> {
                    let (upload, kind) = crate::inventory::prepare_message_media(
                        &me_id,
                        &machine_id,
                        &id_for_worker,
                        &filename,
                        &mime,
                        worker_data,
                        duration_ms,
                    )?;
                    // Show an image immediately from the bytes the user picked;
                    // the source asset is not on the archive yet, so waiting for
                    // the remote thumbnail would 404 during upload. The preview
                    // source is not persisted to the account store.
                    let preview = upload
                        .record
                        .image_url()
                        .or_else(|| upload.record.thumbnail_url())
                        .and_then(|url| {
                            let asset = upload.assets.first()?;
                            let format = crate::media::detect_format(&asset.data, &url)?;
                            let entry = crate::media::decode_and_store_asset_variant(
                                &url,
                                format,
                                &asset.data,
                                AssetVariant::Original,
                                &session_cache,
                                None,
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
            drop(decode_permit);
            let result = match result {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            let _ = tx
                .send(UiEvent::MediaPrepared {
                    generation,
                    peer_id,
                    id,
                    at,
                    task_id: Some(task_id),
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
        task_id: Option<crate::tasks::TaskId>,
        result: Result<Box<PreparedMedia>, String>,
    ) {
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                tracing::warn!(%error, "could not prepare media message");
                self.fail_chat_upload_prepare(task_id, &error);
                self.clear_media_progress_for(&id);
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
                self.asset_cache.insert(&url, entry);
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
            self.finish_chat_upload_on_demo(task_id);
            self.clear_media_progress_for(&id);
            self.reload_thread();
            self.refresh_threads();
            return;
        }
        self.attach_chat_upload_message(task_id, &id);
        self.set_media_progress_for(
            &id,
            MediaProgressView {
                stage: UploadStage::Reading,
                done: 0,
                total: 1,
            },
        );
        self.media_pending.insert(
            id.clone(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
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

    pub(crate) fn sessions_for_world(&mut self, world: &Record) -> Arc<Vec<Arc<Session>>> {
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
        let sessions: Vec<Arc<Session>> = self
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
        self.worlds_pending_offset = None;
        self.worlds_has_more = false;
        self.worlds_scroll_to_top = false;
        self.worlds_error = None;
        self.worlds_loading = true;
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;

        if self.demo {
            self.load_demo_worlds();
            return;
        }

        if self.world_category.is_local() {
            self.refresh_local_worlds();
            self.worlds_loading = false;
            self.worlds_has_more = false;
            self.worlds_seq += 1;
            self.finish_worlds_loaded();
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

    fn request_worlds(&mut self, offset: u32, keep_previous: bool) {
        self.worlds_seq += 1;
        self.worlds_pending_offset = Some(offset);
        if !keep_previous {
            self.worlds_offset = offset;
            self.worlds = Arc::new(Vec::new());
            self.selected_world = None;
            self.world_preview_open = false;
        }
        self.worlds_loading = true;
        self.worlds_error = None;
        self.worlds_scroll_to_top = true;
        let search = self.world_search_request(offset);
        self.net.send(Command::LoadWorlds {
            seq: self.worlds_seq,
            search,
            append: false,
        });
    }

    pub(crate) fn previous_worlds_page(&mut self) {
        if self.worlds_loading || self.worlds_offset == 0 {
            return;
        }
        self.request_worlds(self.worlds_offset.saturating_sub(WORLD_PAGE_SIZE), true);
    }

    pub(crate) fn next_worlds_page(&mut self) {
        if self.worlds_loading
            || !self.worlds_has_more
            || self.world_category.is_sessions()
            || self.world_category.is_group_worlds()
            || self.world_category == WorldCategory::Mine
        {
            return;
        }
        self.request_worlds(self.worlds_offset.saturating_add(WORLD_PAGE_SIZE), true);
    }

    fn finish_worlds_loaded(&mut self) {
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
        build_world_search(self.world_category, &self.world_search, offset)
    }

    fn load_sessions(&mut self, clear: bool) {
        if clear {
            self.sessions_list.clear();
            self.bump_sessions_revision();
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

    pub(crate) fn visible_sessions(&mut self) -> Arc<Vec<Arc<Session>>> {
        let revision = self.sessions_revision;
        let contacts_revision = self.contacts_revision;
        if let Some(cache) = &self.visible_sessions_cache
            && cache.category == self.world_category
            && cache.search == self.world_search
            && cache.filters == self.session_filters
            && cache.sessions_revision == revision
            && cache.contacts_revision == contacts_revision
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
        let mut sessions: Vec<Arc<Session>> = self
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
            contacts_revision,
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

    pub(crate) fn open_world(&mut self, record: impl Into<Arc<Record>>) {
        let record = record.into();
        let owner = record.owner_id.clone();
        let id = record.id.clone();
        self.selected_session = None;
        self.reset_panorama_state();
        self.selected_world = Some(record);
        self.world_preview_open = true;
        let Some(owner) = owner else {
            return;
        };
        self.world_detail_seq += 1;
        let seq = self.world_detail_seq;
        self.world_detail_loading = !self.demo;
        if !self.demo {
            self.net.send(Command::LoadWorldDetail { seq, owner, id });
        }
    }

    pub(crate) fn open_session(&mut self, session: impl Into<Arc<Session>>) {
        let session = session.into();
        let id = session.session_id.clone().filter(|id| !id.is_empty());
        self.selected_world = None;
        self.reset_panorama_state();
        self.world_preview_open = true;
        let Some(id) = id else {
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
        self.ensure_asset_image(&url, AssetVariant::Original);
        if self.panorama_source_loading {
            return;
        }
        let Some(image) = self.asset_image(&url, AssetVariant::Original) else {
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
        if self.world_category.is_local() {
            self.worlds_loading = false;
            self.worlds_has_more = false;
            self.refresh_local_worlds();
            self.finish_worlds_loaded();
            return;
        }
        self.worlds = Arc::new(crate::demo::worlds());
        self.worlds_loading = false;
        self.worlds_has_more = false;
        let sessions: Vec<Arc<Session>> =
            crate::demo::sessions().into_iter().map(Arc::new).collect();
        self.opened_session_ids.extend(
            sessions
                .iter()
                .filter_map(|session| session.session_id.clone()),
        );
        self.sessions_list = sessions;
        self.bump_sessions_revision();
        if self.world_category.is_sessions() {
            if let Some(session) = self.visible_sessions().first().cloned() {
                self.open_session(session);
            }
        } else if let Some(record) = self.worlds.first().cloned() {
            self.open_world(record);
        }
    }

    pub(crate) fn inventory_list_view(
        &mut self,
    ) -> (Arc<Vec<usize>>, Arc<Vec<usize>>, Arc<Vec<usize>>) {
        let revision = self.inventory_revision;
        let sort = self.inventory_sort;
        if let Some(view) = &self.inventory_list_view
            && view.revision == revision
            && view.search == self.inventory_search
            && view.sort == sort
        {
            return (view.order.clone(), view.folders.clone(), view.files.clone());
        }
        let records = self.inventory_records.clone();
        let query = self.inventory_search.trim().to_lowercase();
        let mut order: Vec<usize> = records
            .iter()
            .enumerate()
            .filter(|(_, record)| {
                query.is_empty()
                    || record.name.to_lowercase().contains(&query)
                    || record
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
            })
            .map(|(index, _)| index)
            .collect();
        let l10n = &self.l10n;
        order.sort_by(|&a, &b| {
            let left = &records[a];
            let right = &records[b];
            // Folders stay grouped ahead of files whichever column sorts them.
            let group_order = (!left.is_directory()).cmp(&(!right.is_directory()));
            let mut order = match sort {
                Some(sort) => {
                    let ordering = match sort.column {
                        0 => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
                        1 => crate::views::inventory::record_type_label(l10n, left.kind())
                            .to_lowercase()
                            .cmp(
                                &crate::views::inventory::record_type_label(l10n, right.kind())
                                    .to_lowercase(),
                            ),
                        2 => left
                            .last_modification_time
                            .cmp(&right.last_modification_time),
                        3 => left.size_bytes().cmp(&right.size_bytes()),
                        _ => std::cmp::Ordering::Equal,
                    };
                    sort.order(ordering)
                }
                None => left.name.to_lowercase().cmp(&right.name.to_lowercase()),
            };
            if order == std::cmp::Ordering::Equal {
                order = left
                    .name
                    .to_lowercase()
                    .cmp(&right.name.to_lowercase())
                    .then_with(|| left.id.cmp(&right.id));
            }
            group_order.then(order)
        });
        let folders: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&index| {
                let record = &records[index];
                record.is_directory() || record.is_link()
            })
            .collect();
        let files: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&index| {
                let record = &records[index];
                !record.is_directory() && !record.is_link()
            })
            .collect();
        let order = Arc::new(order);
        let folders = Arc::new(folders);
        let files = Arc::new(files);
        self.inventory_list_view = Some(InventoryListView {
            search: self.inventory_search.clone(),
            sort,
            revision,
            order: order.clone(),
            folders: folders.clone(),
            files: files.clone(),
        });
        (order, folders, files)
    }

    fn inventory_spill_namespace(&self) -> String {
        format!("account:{}", self.me_id)
    }

    fn inventory_scope_key(&self) -> String {
        let scope = format!(
            "{}\0{}\0{}\0{}\0{}\0{}",
            self.inventory_owner,
            self.inventory_root_path,
            self.inventory_path,
            self.inventory_search,
            self.inventory_view.code(),
            self.inventory_read_only
        );
        session_hash(&scope, "inventory-page")
    }

    fn spill_real_inventory(&self) {
        if self.demo || self.inventory_records.is_empty() {
            return;
        }
        let snapshot = InventorySpillRef {
            schema: INVENTORY_SPILL_SCHEMA,
            generation: self.data_generation,
            owner: &self.inventory_owner,
            owner_name: &self.inventory_owner_name,
            root_path: &self.inventory_root_path,
            root_label: &self.inventory_root_label,
            read_only: self.inventory_read_only,
            path: &self.inventory_path,
            trail: &self.inventory_trail,
            view: self.inventory_view,
            search: &self.inventory_search,
            records: self.inventory_records.as_slice(),
        };
        let Ok(bytes) = serde_json::to_vec(&snapshot) else {
            return;
        };
        if bytes.len() > INVENTORY_SPILL_MAX_BYTES {
            return;
        }
        self.session_cache.write_temp(
            &self.inventory_spill_namespace(),
            &self.inventory_scope_key(),
            &bytes,
        );
    }

    fn start_inventory_restore(&mut self) -> bool {
        if self.demo {
            return false;
        }
        let namespace = self.inventory_spill_namespace();
        let scope_key = self.inventory_scope_key();
        if !self.session_cache.has_temp(&namespace, &scope_key) {
            return false;
        }
        self.inventory_seq = self.inventory_seq.wrapping_add(1);
        let seq = self.inventory_seq;
        self.inventory_loading = true;
        self.inventory_error = None;
        let generation = self.data_generation;
        let cache = self.session_cache.clone();
        let tx = self.ui_tx.clone();
        let event_scope = scope_key.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || -> Result<RestoredPage, String> {
                let Some(bytes) = cache.read_temp(&namespace, &scope_key) else {
                    return Err("missing".into());
                };
                cache.remove_temp(&namespace, &scope_key);
                let snapshot: InventorySpill =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if snapshot.schema != INVENTORY_SPILL_SCHEMA {
                    return Err("schema mismatch".into());
                }
                Ok(RestoredPage::Inventory(snapshot))
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            let _ = tx
                .send(UiEvent::PageRestored {
                    generation,
                    seq,
                    page: Page::Inventory,
                    scope_key: event_scope,
                    result,
                })
                .await;
        });
        true
    }

    fn ensure_inventory_loaded(&mut self) {
        if self.demo {
            self.restore_demo_inventory();
            return;
        }
        if self.inventory_records.is_empty()
            && !self.inventory_loading
            && !self.start_inventory_restore()
        {
            self.load_inventory();
        }
    }

    fn on_inventory_restored(
        &mut self,
        generation: u64,
        seq: u64,
        scope_key: String,
        result: Result<RestoredPage, String>,
    ) {
        if generation != self.data_generation || seq != self.inventory_seq {
            return;
        }
        if self.window_hidden || self.page != Page::Inventory {
            self.inventory_loading = false;
            return;
        }
        let snapshot = match result {
            Ok(RestoredPage::Inventory(snapshot)) => snapshot,
            Ok(RestoredPage::Discover(_)) | Err(_) => {
                self.inventory_loading = false;
                self.load_inventory();
                return;
            }
        };
        let valid = snapshot.schema == INVENTORY_SPILL_SCHEMA
            && snapshot.generation == self.data_generation
            && snapshot.owner == self.inventory_owner
            && snapshot.root_path == self.inventory_root_path
            && snapshot.path == self.inventory_path
            && snapshot.search == self.inventory_search
            && snapshot.view == self.inventory_view
            && scope_key == self.inventory_scope_key();
        if !valid {
            self.inventory_loading = false;
            self.load_inventory();
            return;
        }
        self.inventory_owner_name = snapshot.owner_name;
        self.inventory_root_label = snapshot.root_label;
        self.inventory_read_only = snapshot.read_only;
        self.inventory_trail = snapshot.trail;
        self.inventory_records = Arc::new(snapshot.records);
        self.inventory_selected = None;
        self.inventory_storage = None;
        self.inventory_upload = None;
        self.inventory_list_view = None;
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_loading = false;
        // Show the restored snapshot first, then refresh it in the background.
        self.load_inventory();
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
        self.inventory_records = Arc::new(Vec::new());
        self.inventory_list_view = None;
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_upload = None;
        self.inventory_all_records = false;
        self.all_records_selected = None;
        self.all_records_list_view = None;
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.load_inventory();
    }

    pub(crate) fn copy_inventory_selection(&mut self) {
        let selected = if self.inventory_all_records {
            self.all_records_selected.clone()
        } else {
            self.inventory_selected.clone()
        };
        let Some(id) = selected else {
            return;
        };
        let record = if self.inventory_all_records {
            self.all_records.iter().find(|record| record.id == id)
        } else {
            self.inventory_records.iter().find(|record| record.id == id)
        };
        let Some(record) = record else {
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
        self.inventory_seq = self.inventory_seq.wrapping_add(1);
        let seq = self.inventory_seq;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { seq, owner, path });
        if !self.inventory_read_only {
            self.net.send(Command::RefreshStorage);
        }
    }

    pub(crate) fn refresh_inventory(&mut self) {
        if self.inventory_all_records {
            self.load_all_records();
        } else {
            self.load_inventory();
        }
    }

    pub(crate) fn move_block_key(record: &Record) -> Option<&'static str> {
        if record.is_deleted {
            Some("all-records-move-deleted")
        } else if crate::inventory::is_message_item(record) {
            Some("all-records-move-message")
        } else if record.is_directory() {
            Some("all-records-move-directory")
        } else if record
            .path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .is_none()
        {
            Some("all-records-move-special")
        } else {
            None
        }
    }

    pub(crate) fn open_all_records(&mut self) {
        if self.inventory_read_only || self.inventory_owner != self.me_id {
            return;
        }
        self.inventory_all_records = true;
        self.all_records_selected = None;
        self.all_records_checked.clear();
        self.delete_many_roots.clear();
        self.delete_many_plan.clear();
        self.all_records_search.clear();
        self.all_records_filter = AllRecordsFilter::All;
        self.all_records_error = None;
        self.all_records_list_view = None;
        self.close_dialog_state();
        if self.demo {
            if !self.all_records_seeded {
                self.all_records = Arc::new(crate::demo::all_records(
                    &self.inventory_records,
                    &self.me_id,
                ));
                self.all_records_seeded = true;
                self.all_records_revision = self.all_records_revision.wrapping_add(1);
            }
            self.all_records_loading = false;
        } else {
            self.all_records = Arc::new(Vec::new());
            self.load_all_records();
        }
    }

    pub(crate) fn close_all_records(&mut self) {
        if !self.inventory_all_records {
            return;
        }
        self.inventory_all_records = false;
        self.all_records_selected = None;
        self.all_records_checked.clear();
        self.delete_many_roots.clear();
        self.delete_many_plan.clear();
        self.all_records_search.clear();
        self.all_records_filter = AllRecordsFilter::All;
        self.all_records_error = None;
        self.all_records_loading = false;
        self.all_records_list_view = None;
        if !self.demo {
            self.all_records = Arc::new(Vec::new());
            self.all_records_seeded = false;
        }
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.all_records_revision = self.all_records_revision.wrapping_add(1);
        self.move_folder_search.clear();
        self.move_folder_choice = None;
        self.close_dialog_state();
        self.load_inventory();
    }

    pub(crate) fn close_dialog_state(&mut self) {
        if !matches!(self.dialog, Dialog::None) {
            self.dialog = Dialog::None;
        }
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
        self.delete_many_roots.clear();
        self.delete_many_plan.clear();
        self.move_folder_search.clear();
        self.move_folder_choice = None;
    }

    pub(crate) fn load_all_records(&mut self) {
        if self.demo {
            if !self.all_records_seeded {
                self.all_records = Arc::new(crate::demo::all_records(
                    &self.inventory_records,
                    &self.me_id,
                ));
                self.all_records_seeded = true;
            }
            self.all_records_loading = false;
            self.all_records_error = None;
            self.all_records_busy = false;
            self.all_records_revision = self.all_records_revision.wrapping_add(1);
            self.all_records_list_view = None;
            return;
        }
        self.all_records_loading = true;
        self.all_records_error = None;
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        let seq = self.all_records_seq;
        self.net.send(Command::LoadAllRecords { seq });
        self.net.send(Command::RefreshStorage);
    }

    pub(crate) fn all_records_view(
        &mut self,
    ) -> (
        Arc<Vec<usize>>,
        Arc<Vec<crate::inventory::RecordCategory>>,
        AllRecordsCounts,
    ) {
        let revision = self.all_records_revision;
        let filter = self.all_records_filter;
        let search = self.all_records_search.clone();
        if let Some(view) = &self.all_records_list_view
            && view.revision == revision
            && view.filter == filter
            && view.search == search
        {
            return (view.order.clone(), view.categories.clone(), view.counts);
        }
        let records = self.all_records.clone();
        let reachable = Arc::new(crate::inventory::reachable_folders(&records));
        let categories: Vec<crate::inventory::RecordCategory> = records
            .iter()
            .map(|record| crate::inventory::record_category(record, &reachable))
            .collect();
        let mut counts = AllRecordsCounts {
            total: records.len(),
            ..AllRecordsCounts::default()
        };
        for category in &categories {
            match category {
                crate::inventory::RecordCategory::Visible => counts.visible += 1,
                crate::inventory::RecordCategory::BrokenPath => counts.broken_path += 1,
                crate::inventory::RecordCategory::MessageItem => counts.message_items += 1,
                crate::inventory::RecordCategory::Special => counts.special += 1,
                crate::inventory::RecordCategory::Deleted => counts.deleted += 1,
            }
        }
        let folders: Vec<String> = reachable.iter().cloned().collect();
        let query = search.trim().to_lowercase();
        let mut order: Vec<usize> = records
            .iter()
            .enumerate()
            .filter(|(index, record)| {
                filter.matches(categories[*index])
                    && (query.is_empty()
                        || record.name.to_lowercase().contains(&query)
                        || record
                            .path
                            .as_deref()
                            .is_some_and(|path| path.to_lowercase().contains(&query))
                        || record.id.to_lowercase().contains(&query)
                        || record
                            .tags
                            .iter()
                            .any(|tag| tag.to_lowercase().contains(&query)))
            })
            .map(|(index, _)| index)
            .collect();
        order.sort_by(|&a, &b| {
            let left = &records[a];
            let right = &records[b];
            categories[a]
                .sort_rank()
                .cmp(&categories[b].sort_rank())
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        let order = Arc::new(order);
        let categories = Arc::new(categories);
        self.all_records_list_view = Some(AllRecordsListView {
            revision,
            filter,
            search,
            order: order.clone(),
            categories: categories.clone(),
            folders: Arc::new(folders),
            reachable,
            counts,
        });
        (order, categories, counts)
    }

    pub(crate) fn all_records_folders(&mut self) -> Arc<Vec<String>> {
        let _ = self.all_records_view();
        self.all_records_list_view
            .as_ref()
            .map(|view| view.folders.clone())
            .unwrap_or_default()
    }

    pub(crate) fn all_records_reachable(&mut self) -> Arc<std::collections::BTreeSet<String>> {
        let _ = self.all_records_view();
        self.all_records_list_view
            .as_ref()
            .map(|view| view.reachable.clone())
            .unwrap_or_default()
    }

    fn next_record_action_seq(&mut self) -> u64 {
        // Starting a record action supersedes any in-flight list refresh so a
        // stale AllRecords response cannot clear busy for the new operation.
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.all_records_loading = false;
        self.all_records_action_seq = self.all_records_action_seq.wrapping_add(1);
        self.all_records_action_seq
    }

    pub(crate) fn record_by_id(&self, id: &str) -> Option<Record> {
        self.all_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
            .or_else(|| {
                self.inventory_records
                    .iter()
                    .find(|record| record.id == id)
                    .cloned()
            })
    }

    pub(crate) fn delete_record_ids(&self, id: &str, all_records: bool) -> Vec<String> {
        if all_records {
            crate::inventory::delete_order(&self.all_records, id)
        } else {
            vec![id.to_string()]
        }
    }

    pub(crate) fn start_move_record(&mut self, id: String) {
        if self.all_records_busy {
            return;
        }
        let Some(record) = self.record_by_id(&id) else {
            return;
        };
        if Self::move_block_key(&record).is_some() {
            return;
        }
        self.dialog = Dialog::MoveRecord { id };
        self.move_folder_search.clear();
        self.move_folder_choice = None;
    }

    pub(crate) fn move_all_record(&mut self, id: String, target_path: String) {
        if self.all_records_busy {
            return;
        }
        let Some(record) = self
            .all_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
        else {
            return;
        };
        if Self::move_block_key(&record).is_some() {
            return;
        }
        let reachable = crate::inventory::reachable_folders(&self.all_records);
        if !reachable.contains(&target_path) {
            return;
        }
        self.close_dialog_state();
        if record.path.as_deref() == Some(target_path.as_str()) {
            return;
        }
        if self.demo {
            let now = Utc::now();
            if let Some(saved) = Arc::make_mut(&mut self.all_records)
                .iter_mut()
                .find(|record| record.id == id)
            {
                saved.path = Some(target_path.clone());
                saved.last_modification_time = Some(now);
                let version = saved.version.get_or_insert_with(Default::default);
                version.local_version = version.local_version.saturating_add(1);
                version.last_modifying_user_id = Some(self.me_id.clone());
            }
            if let Some(saved) = Arc::make_mut(&mut self.inventory_records)
                .iter_mut()
                .find(|record| record.id == id)
            {
                saved.path = Some(target_path);
                saved.last_modification_time = Some(now);
            }
            self.all_records_revision = self.all_records_revision.wrapping_add(1);
            self.all_records_list_view = None;
            self.inventory_revision = self.inventory_revision.wrapping_add(1);
            self.inventory_list_view = None;
            self.notify_info(self.l10n.text("all-records-moved"));
            return;
        }
        self.all_records_busy = true;
        let seq = self.next_record_action_seq();
        self.start_move_record_task(seq, &id);
        self.net.send(Command::MoveRecord {
            seq,
            id,
            path: target_path,
        });
    }

    fn repair_folders_for(&self, id: &str) -> Result<Vec<(String, String)>, &'static str> {
        let Some(record) = self.all_records.iter().find(|record| record.id == id) else {
            return Err("all-records-repair-unavailable");
        };
        if record.is_deleted || crate::inventory::is_message_item(record) {
            return Err("all-records-repair-unavailable");
        }
        let Some(path) = record
            .path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        else {
            return Err("all-records-repair-unavailable");
        };
        let folders = crate::inventory::missing_ancestors(&self.all_records, path);
        if folders.is_empty() {
            return Err("all-records-repair-unavailable");
        }
        Ok(folders)
    }

    pub(crate) fn repair_all_record_path(&mut self, id: &str) {
        if self.all_records_busy {
            return;
        }
        let Ok(folders) = self.repair_folders_for(id) else {
            return;
        };
        self.run_repair_record_path(id, folders);
    }

    /// Retries a failed repair without clobbering an active action's busy
    /// state. Any in-flight post-failure refresh is superseded first, and
    /// validation failures leave a fresh failed task visible.
    pub(crate) fn retry_repair_record_path(&mut self, id: &str, snapshot: &[(String, String)]) {
        if self.task_sources.record_action_active() {
            let error = self.l10n.text("all-records-busy-reason");
            self.start_failed_repair_retry_task(id, snapshot.to_vec(), &error);
            return;
        }
        // Invalidate any pending AllRecords refresh so its late response is
        // ignored and cannot clear busy for the retried operation.
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.all_records_loading = false;
        self.all_records_busy = false;
        // Recompute from the current record list when it is still loaded;
        // otherwise fall back to the missing-folder snapshot captured when the
        // original repair task started so retry works from other pages too.
        let folders = match self.repair_folders_for(id) {
            Ok(folders) => folders,
            // Only fall back to the captured missing-folder list when the
            // all-records list itself is gone (we left Inventory), not when a
            // still-loaded list says the record is deleted or ineligible.
            Err(_) if !snapshot.is_empty() && !self.inventory_all_records => snapshot.to_vec(),
            Err(key) => {
                let error = self.l10n.text(key);
                self.start_failed_repair_retry_task(id, snapshot.to_vec(), &error);
                return;
            }
        };
        self.run_repair_record_path(id, folders);
    }

    fn run_repair_record_path(&mut self, id: &str, folders: Vec<(String, String)>) {
        if self.demo {
            let current_path = self.inventory_path.clone();
            let mut created = Vec::new();
            for (parent, name) in folders {
                match crate::inventory::new_directory(&self.me_id, &parent, &name) {
                    Ok(directory) => created.push(directory),
                    Err(error) => {
                        self.notify_error(error);
                        return;
                    }
                }
            }
            for directory in &created {
                if directory.path.as_deref() == Some(current_path.as_str()) {
                    Arc::make_mut(&mut self.inventory_records).push(directory.clone());
                }
            }
            Arc::make_mut(&mut self.all_records).extend(created);
            self.all_records_revision = self.all_records_revision.wrapping_add(1);
            self.all_records_list_view = None;
            self.inventory_revision = self.inventory_revision.wrapping_add(1);
            self.inventory_list_view = None;
            self.notify_info(self.l10n.text("all-records-repaired"));
            return;
        }
        let folder_count = folders.len() as u64;
        self.all_records_busy = true;
        let seq = self.next_record_action_seq();
        let snapshot = folders.clone();
        self.start_repair_record_task_with_folders(seq, id, folder_count, snapshot);
        self.net.send(Command::EnsureFolders { seq, folders });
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
        self.inventory_records = Arc::new(Vec::new());
        self.inventory_list_view = None;
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_loading = true;
        self.inventory_error = None;
        self.inventory_seq = self.inventory_seq.wrapping_add(1);
        let seq = self.inventory_seq;
        let path = self.inventory_path.clone();
        let owner = self.inventory_owner.clone();
        self.net.send(Command::LoadInventory { seq, owner, path });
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
        self.inventory_records = Arc::new(Vec::new());
        self.inventory_list_view = None;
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
        self.inventory_selected = Some(id);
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
                    Arc::make_mut(&mut self.inventory_records).push(record);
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
        self.dialog = Dialog::DeleteRecord {
            id,
            all_records: false,
        };
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
    }

    pub(crate) fn start_delete_all(&mut self, id: String) {
        if !self.inventory_all_records
            || self.all_records_busy
            || !self.all_records.iter().any(|record| record.id == id)
        {
            return;
        }
        self.dialog = Dialog::DeleteRecord {
            id,
            all_records: true,
        };
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
    }

    pub(crate) fn confirm_delete(&mut self, id: String, all_records: bool) {
        if self.delete_stage != 3
            || !self.delete_ack
            || !self
                .delete_confirm
                .trim()
                .eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION)
            || !matches!(
                &self.dialog,
                Dialog::DeleteRecord {
                    id: dialog_id,
                    all_records: dialog_all_records,
                } if *dialog_id == id && *dialog_all_records == all_records
            )
        {
            return;
        }
        if all_records {
            if !self.inventory_all_records || self.all_records_busy {
                return;
            }
        } else if self.inventory_read_only {
            return;
        }
        let is_folder = self
            .record_by_id(&id)
            .is_some_and(|record| record.is_directory());
        let ids = self.delete_record_ids(&id, all_records);
        if all_records {
            self.all_records_checked
                .retain(|checked| !ids.contains(checked));
        }
        if self
            .all_records_selected
            .as_ref()
            .is_some_and(|selected| ids.contains(selected))
        {
            self.all_records_selected = None;
        }
        self.dialog = Dialog::None;
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
        if self.demo {
            if all_records {
                Arc::make_mut(&mut self.all_records).retain(|record| !ids.contains(&record.id));
                Arc::make_mut(&mut self.inventory_records)
                    .retain(|record| !ids.contains(&record.id));
                if self
                    .all_records_selected
                    .as_ref()
                    .is_some_and(|selected| ids.contains(selected))
                {
                    self.all_records_selected = None;
                }
                if self
                    .inventory_selected
                    .as_ref()
                    .is_some_and(|selected| ids.contains(selected))
                {
                    self.inventory_selected = None;
                }
                self.all_records_revision = self.all_records_revision.wrapping_add(1);
                self.all_records_list_view = None;
                self.inventory_revision = self.inventory_revision.wrapping_add(1);
                self.inventory_list_view = None;
                self.notify_info(self.l10n.text("all-records-deleted"));
            } else {
                Arc::make_mut(&mut self.inventory_records).retain(|record| record.id != id);
                self.inventory_revision = self.inventory_revision.wrapping_add(1);
                self.inventory_list_view = None;
                if self.inventory_selected.as_deref() == Some(id.as_str()) {
                    self.inventory_selected = None;
                }
                self.notify_info(self.l10n.text("inventory-deleted"));
            }
            return;
        }
        if all_records {
            self.all_records_busy = true;
            let seq = self.next_record_action_seq();
            let total = ids.len() as u64;
            self.start_delete_record_task(seq, &id, total);
            self.net.send(Command::DeleteRecords { seq, ids });
        } else if is_folder {
            self.net.send(Command::DeleteFolder {
                path: self.inventory_path.clone(),
                id,
            });
        } else {
            self.net.send(Command::DeleteRecord {
                path: self.inventory_path.clone(),
                id,
            });
        }
    }

    pub(crate) fn select_all_visible_all_records(&mut self) {
        if !self.inventory_all_records || self.all_records_busy {
            return;
        }
        let (order, _, _) = self.all_records_view();
        let records = self.all_records.clone();
        for &index in order.iter() {
            if let Some(record) = records.get(index) {
                self.all_records_checked.insert(record.id.clone());
            }
        }
        if self.all_records_selected.is_none() {
            self.all_records_selected = order
                .first()
                .and_then(|&index| records.get(index))
                .map(|record| record.id.clone());
        }
    }

    pub(crate) fn clear_all_records_selection(&mut self) {
        self.all_records_checked.clear();
        self.all_records_selected = None;
    }

    pub(crate) fn start_delete_selected_many(&mut self) {
        if !self.inventory_all_records || self.all_records_busy {
            return;
        }
        let roots: Vec<String> = self
            .all_records
            .iter()
            .filter(|record| self.all_records_checked.contains(&record.id))
            .map(|record| record.id.clone())
            .collect();
        if roots.is_empty() {
            return;
        }
        let plan = crate::inventory::delete_order_many(&self.all_records, &roots);
        if plan.is_empty() {
            return;
        }
        self.delete_many_roots = roots;
        self.delete_many_plan = plan;
        self.dialog = Dialog::DeleteMany;
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
    }

    pub(crate) fn confirm_delete_many(&mut self) {
        if self.delete_stage != 3
            || !self.delete_ack
            || !self
                .delete_confirm
                .trim()
                .eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION)
            || !matches!(self.dialog, Dialog::DeleteMany)
            || !self.inventory_all_records
            || self.all_records_busy
            || self.delete_many_plan.is_empty()
        {
            return;
        }
        let plan = std::mem::take(&mut self.delete_many_plan);
        self.delete_many_roots.clear();
        self.dialog = Dialog::None;
        self.delete_stage = 1;
        self.delete_ack = false;
        self.delete_confirm.clear();
        let plan_set: HashSet<String> = plan.iter().cloned().collect();
        if self
            .all_records_selected
            .as_ref()
            .is_some_and(|selected| plan_set.contains(selected))
        {
            self.all_records_selected = None;
        }
        if self
            .inventory_selected
            .as_ref()
            .is_some_and(|selected| plan_set.contains(selected))
        {
            self.inventory_selected = None;
        }
        if self.demo {
            Arc::make_mut(&mut self.all_records).retain(|record| !plan_set.contains(&record.id));
            Arc::make_mut(&mut self.inventory_records)
                .retain(|record| !plan_set.contains(&record.id));
            self.all_records_checked.retain(|id| !plan_set.contains(id));
            self.all_records_revision = self.all_records_revision.wrapping_add(1);
            self.all_records_list_view = None;
            self.inventory_revision = self.inventory_revision.wrapping_add(1);
            self.inventory_list_view = None;
            self.notify_info(self.l10n.text("all-records-deleted-many"));
            return;
        }
        self.all_records_busy = true;
        let seq = self.next_record_action_seq();
        let total = plan.len() as u64;
        self.start_delete_many_task(seq, total);
        self.net.send(Command::DeleteRecords { seq, ids: plan });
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

    pub(crate) fn start_preview_original(&mut self, preview: &mut ImagePreview) {
        if matches!(
            preview.original_state,
            OriginalImageState::Loading | OriginalImageState::Ready
        ) {
            return;
        }
        if let Some(original_url) = preview.original_url.clone() {
            if original_url != preview.url {
                preview.url = original_url;
                preview.zoom = 1.0;
                preview.pan = (0.0, 0.0);
            }
            preview.original_state = OriginalImageState::Ready;
            return;
        }
        let Some(source_url) = preview.source_url.clone() else {
            preview.original_state = OriginalImageState::NotImage;
            return;
        };
        self.image_preview_seq = self.image_preview_seq.wrapping_add(1);
        let request = self.image_preview_seq;
        preview.original_state = OriginalImageState::Loading;
        preview.original_request = Some(request);
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            let result = async {
                let (_, inspection) = read_object_source(&source_url).await?;
                let media = inspection?;
                match media.image_uri {
                    Some(uri) => {
                        let url = resonite_api::models::asset_url(&uri)
                            .ok_or_else(|| "Invalid image asset URI".to_string())?;
                        Ok(Some(url))
                    }
                    None => Ok(None),
                }
            }
            .await;
            let _ = tx
                .send(UiEvent::OriginalImageReady { request, result })
                .await;
        });
    }

    /// Start an asynchronous save of the original image behind an item. Returns
    /// false when the record has no object source and the caller should fall
    /// back to saving the currently decoded (thumbnail) bitmap.
    pub(crate) fn save_preview_original(&mut self, preview: &ImagePreview, title: &str) -> bool {
        if preview.original_state == OriginalImageState::NotImage {
            self.notify_error(self.l10n.text("image-not-image"));
            return true;
        }
        let source_url = preview.source_url.clone();
        let original_url = preview.original_url.clone();
        let download_url = preview.download_url.clone();
        if source_url.is_none() && original_url.is_none() && download_url.is_none() {
            return false;
        }
        let dir = self.prefs.image_save_dir();
        let title = {
            let name = preview.download_name.trim();
            if name.is_empty() {
                title.to_string()
            } else {
                strip_filename_extension(name).to_string()
            }
        };
        self.begin_preview_image_save(source_url, original_url, download_url, dir, title);
        true
    }

    /// Download an item's source file directly into the system Downloads folder.
    pub(crate) fn download_object_to_downloads(&mut self, object: &ObjectPayload) {
        let source_url = object.source_url.clone();
        let download_url = object.download_url.clone();
        if source_url.is_none() && download_url.is_none() {
            self.notify_error(self.l10n.text("inventory-no-download"));
            return;
        }
        let title = {
            let plain = crate::ui::rtf::plain_text(&object.name);
            if plain.trim().is_empty() {
                self.l10n.text("message-item")
            } else {
                plain
            }
        };
        let dir = crate::prefs::default_downloads_dir();
        self.begin_object_download(source_url, download_url, title, dir);
    }

    pub(crate) fn download_inventory_record(&mut self, id: &str) {
        let Some(record) = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned()
            .or_else(|| {
                self.all_records
                    .iter()
                    .find(|record| record.id == id)
                    .cloned()
            })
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
            self.asset_cache.remove_url(url);
            self.asset_image_pending
                .retain(|(pending, _)| pending != url);
            self.asset_image_failed.remove(url);
            self.asset_image_retries.remove(url);
            self.asset_image_retry_at.remove(url);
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
        self.evict_asset_caches();
        self.avatars = crate::media::AvatarCache::new(crate::media::AVATAR_CACHE_BUDGET_BYTES);
        self.avatar_pending = HashMap::new();
        self.avatar_failed = HashMap::new();
        self.avatar_generation = self.avatar_generation.wrapping_add(1);
        crate::ui::rtf::clear_caches();
    }

    pub(crate) fn evict_asset_caches(&mut self) {
        self.asset_cache = crate::media::AssetCache::new(crate::media::ASSET_CACHE_BUDGET_BYTES);
        self.asset_image_pending = HashSet::new();
        self.asset_image_failed = HashSet::new();
        self.asset_image_retries = HashMap::new();
        self.asset_image_retry_at = HashMap::new();
        self.asset_generation = self.asset_generation.wrapping_add(1);
        self.reset_panorama_state();
    }

    pub(crate) fn clear_page_caches(&mut self, page: Page) {
        match page {
            Page::Chats => self.clear_chats_caches(),
            Page::Contacts => self.clear_contacts_caches(),
            Page::Worlds => self.clear_worlds_caches(),
            Page::Discover => self.clear_discover_caches(),
            Page::Inventory => self.clear_inventory_caches(),
            Page::Activity => self.clear_activity_caches(),
            Page::Mods => self.clear_mods_caches(),
            Page::Status => self.clear_status_caches(),
            Page::Settings => self.clear_settings_caches(),
        }
    }

    pub(crate) fn clear_chats_caches(&mut self) {
        self.thread_messages = Arc::new(ThreadMessages::default());
        self.thread_view_key = None;
        self.thread_view_rows = Arc::new(Vec::new());
        self.fetched_threads = HashSet::new();
        self.thread_loading = false;
        self.clear_profile_worlds();
    }

    pub(crate) fn clear_contacts_caches(&mut self) {
        self.contact_view_key = None;
        self.contact_view_rows = Arc::new(Vec::new());
        self.contact_view_unread = Arc::new(HashMap::new());
        self.contacts_revision = self.contacts_revision.wrapping_add(1);
        self.clear_profile_worlds();
    }

    pub(crate) fn clear_worlds_caches(&mut self) {
        self.worlds = Arc::new(Vec::new());
        self.worlds_loading = false;
        self.worlds_error = None;
        self.worlds_offset = 0;
        self.worlds_has_more = false;
        self.worlds_scroll_to_top = false;
        self.worlds_seq = self.worlds_seq.wrapping_add(1);
        self.selected_world = None;
        self.selected_session = None;
        self.world_preview_open = false;
        self.world_detail_loading = false;
        self.world_detail_seq = self.world_detail_seq.wrapping_add(1);
        self.sessions = HashMap::new();
        self.sessions_list = Vec::new();
        self.sessions_loading = false;
        self.sessions_error = None;
        self.sessions_seq = self.sessions_seq.wrapping_add(1);
        self.session_detail_loading = false;
        self.session_detail_seq = self.session_detail_seq.wrapping_add(1);
        self.visible_sessions_cache = None;
        self.world_session_counts = None;
        self.world_sessions_cache = None;
        self.bump_sessions_revision();
        self.reset_panorama_state();
    }

    pub(crate) fn clear_discover_caches(&mut self) {
        if !self.demo && !self.discover_items.is_empty() {
            self.spill_discover();
        }
        self.discover_items = Arc::new(Vec::new());
        self.discover_selected = None;
        self.discover_loading = false;
        self.discover_error = None;
        self.discover_seq = self.discover_seq.wrapping_add(1);
    }

    fn discover_scope_key(&self) -> String {
        let source = match self.discover_source {
            DiscoverSource::All => "all",
            DiscoverSource::UniPocket => "unipocket",
            DiscoverSource::ResDex => "resdex",
        };
        let category = match self.discover_category {
            DiscoverCategory::All => "all",
            DiscoverCategory::Avatars => "avatars",
            DiscoverCategory::Models => "models",
            DiscoverCategory::Worlds => "worlds",
            DiscoverCategory::Audio => "audio",
            DiscoverCategory::Visuals => "visuals",
            DiscoverCategory::Other => "other",
        };
        let scope = format!(
            "{}\0{}\0{}\0{}",
            self.discover_query,
            source,
            category,
            self.l10n.language().code()
        );
        session_hash(&scope, "discover-page")
    }

    fn spill_discover(&self) {
        if self.demo || self.discover_items.is_empty() {
            return;
        }
        let snapshot = crate::discover::DiscoverSpill {
            schema: DISCOVER_SPILL_SCHEMA,
            generation: self.data_generation,
            query: self.discover_query.clone(),
            source: self.discover_source,
            category: self.discover_category,
            language: self.l10n.language().code().to_string(),
            items: self.discover_items.as_ref().clone(),
        };
        let Ok(bytes) = serde_json::to_vec(&snapshot) else {
            return;
        };
        if bytes.len() > DISCOVER_SPILL_MAX_BYTES {
            return;
        }
        self.session_cache.write_temp(
            &format!("account:{}", self.me_id),
            &self.discover_scope_key(),
            &bytes,
        );
    }

    fn start_discover_restore(&mut self) -> bool {
        if self.demo {
            return false;
        }
        let namespace = format!("account:{}", self.me_id);
        let scope_key = self.discover_scope_key();
        if !self.session_cache.has_temp(&namespace, &scope_key) {
            return false;
        }
        self.discover_seq = self.discover_seq.wrapping_add(1);
        let seq = self.discover_seq;
        self.discover_loading = true;
        self.discover_error = None;
        let generation = self.data_generation;
        let cache = self.session_cache.clone();
        let tx = self.ui_tx.clone();
        let event_scope = scope_key.clone();
        self.runtime.spawn(async move {
            let result = tokio::task::spawn_blocking(move || -> Result<RestoredPage, String> {
                let Some(bytes) = cache.read_temp(&namespace, &scope_key) else {
                    return Err("missing".into());
                };
                cache.remove_temp(&namespace, &scope_key);
                let snapshot: crate::discover::DiscoverSpill =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                if snapshot.schema != DISCOVER_SPILL_SCHEMA {
                    return Err("schema mismatch".into());
                }
                Ok(RestoredPage::Discover(snapshot))
            })
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
            let _ = tx
                .send(UiEvent::PageRestored {
                    generation,
                    seq,
                    page: Page::Discover,
                    scope_key: event_scope,
                    result,
                })
                .await;
        });
        true
    }

    fn on_discover_restored(
        &mut self,
        generation: u64,
        seq: u64,
        scope_key: String,
        result: Result<RestoredPage, String>,
    ) {
        if generation != self.data_generation || seq != self.discover_seq {
            return;
        }
        if self.window_hidden || self.page != Page::Discover {
            self.discover_loading = false;
            return;
        }
        let snapshot = match result {
            Ok(RestoredPage::Discover(snapshot)) => snapshot,
            Ok(RestoredPage::Inventory(_)) | Err(_) => {
                self.discover_loading = false;
                self.reload_discover();
                return;
            }
        };
        let valid = snapshot.schema == DISCOVER_SPILL_SCHEMA
            && snapshot.generation == self.data_generation
            && snapshot.query == self.discover_query
            && snapshot.source == self.discover_source
            && snapshot.category == self.discover_category
            && snapshot.language == self.l10n.language().code()
            && scope_key == self.discover_scope_key();
        if !valid {
            self.discover_loading = false;
            self.reload_discover();
            return;
        }
        self.discover_items = Arc::new(snapshot.items);
        self.discover_error = None;
        self.discover_loading = false;
        if self.discover_selected.as_ref().is_some_and(|selected| {
            !self
                .discover_items
                .iter()
                .any(|item| item.matches_key(selected))
        }) {
            self.discover_selected = None;
        }
    }

    pub(crate) fn clear_inventory_caches(&mut self) {
        if self.demo {
            if !self.inventory_records.is_empty() {
                self.spill_demo_inventory();
            }
        } else {
            self.spill_real_inventory();
        }
        self.inventory_records = Arc::new(Vec::new());
        self.inventory_list_view = None;
        self.inventory_storage = None;
        self.inventory_selected = None;
        self.inventory_loading = false;
        self.inventory_error = None;
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
        self.inventory_seq = self.inventory_seq.wrapping_add(1);
        self.inventory_all_records = false;
        self.all_records = Arc::new(Vec::new());
        self.all_records_loading = false;
        self.all_records_error = None;
        self.all_records_selected = None;
        self.all_records_checked = BTreeSet::new();
        self.delete_many_roots = Vec::new();
        self.delete_many_plan = Vec::new();
        self.all_records_filter = AllRecordsFilter::All;
        self.all_records_search = String::new();
        self.all_records_revision = self.all_records_revision.wrapping_add(1);
        self.all_records_seq = self.all_records_seq.wrapping_add(1);
        self.all_records_seeded = false;
        self.all_records_list_view = None;
        self.move_folder_search = String::new();
        self.move_folder_choice = None;
    }

    fn spill_demo_inventory(&self) {
        if !self.demo {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(self.inventory_records.as_slice()) else {
            return;
        };
        self.session_cache
            .write_temp("demo-inventory", &self.inventory_path, &bytes);
    }

    fn restore_demo_inventory(&mut self) {
        if !self.demo || !self.inventory_records.is_empty() {
            return;
        }
        let Some(bytes) = self
            .session_cache
            .read_temp("demo-inventory", &self.inventory_path)
        else {
            return;
        };
        let Ok(records) = serde_json::from_slice::<Vec<Record>>(&bytes) else {
            return;
        };
        self.inventory_records = Arc::new(records);
        self.inventory_revision = self.inventory_revision.wrapping_add(1);
    }

    pub(crate) fn clear_activity_caches(&mut self) {
        self.events = Vec::new();
        self.activity_view_cache = None;
        self.clear_community_events();
        self.activity_dirty = false;
        self.events_dirty = false;
        self.activity_revision = self.activity_revision.wrapping_add(1);
    }

    pub(crate) fn clear_community_events(&mut self) {
        self.community_events_cache = None;
        self.community_events_request = None;
        self.community_events_loading = false;
        self.community_events_error = None;
        self.community_events_seq = self.community_events_seq.wrapping_add(1);
    }

    pub(crate) fn clear_mods_caches(&mut self) {
        self.supersede_mods_sync(true);
        self.mods.stop_watching();
        self.mods.invalidate_pending();
        self.refresh_mods_prereq_summary();
        self.mods_map = resonite_mod::ModIndex::new();
        self.mods_view_cache = None;
        self.mods_detail_cache = None;
        self.mods_path_cache = None;
        self.mods_loaded = false;
        self.mods_loading = false;
        self.mods_error = None;
        self.mods_discovering = false;
        self.mods_syncing = false;
        self.mods_seq = self.mods_seq.wrapping_add(1);
        self.mods_discover_seq = self.mods_discover_seq.wrapping_add(1);
        self.mods_sync_seq = self.mods_sync_seq.wrapping_add(1);
        self.mods_revision = self.mods_revision.wrapping_add(1);
        if !self.mods_operations.is_empty() {
            self.mods_folder_dirty = true;
        }
    }

    pub(crate) fn clear_status_caches(&mut self) {
        clear_status_view_cache();
        self.status_data = None;
        self.status_loading = false;
        self.status_error = None;
        self.status_seq = self.status_seq.wrapping_add(1);
    }

    pub(crate) fn clear_settings_caches(&mut self) {}

    /// Drops all heavy in-memory state when the window is hidden or
    /// minimized, leaving only account identity, contacts, prefs, store and
    /// notification services alive. Restoring calls [`Self::resume_session`]
    /// to reload the visible page lazily.
    pub(crate) fn suspend_session(&mut self) {
        self.stop_audio_playback();
        self.stop_voice_recording();
        self.evict_media_caches();
        crate::ui::rtf::clear_caches();
        for page in [
            Page::Chats,
            Page::Worlds,
            Page::Discover,
            Page::Mods,
            Page::Status,
            Page::Inventory,
            Page::Contacts,
            Page::Activity,
            Page::Settings,
        ] {
            self.clear_page_caches(page);
        }
        self.threads = Vec::new();
        self.threads_revision = self.threads_revision.wrapping_add(1);
        self.threads_dirty = true;
        self.thread_view_key = None;
        self.thread_view_rows = Arc::new(Vec::new());
        self.events = Vec::new();
        self.activity_dirty = false;
        self.events_dirty = true;
        self.activity_revision = self.activity_revision.wrapping_add(1);
        self.activity_view_cache = None;
        self.community_events_cache = None;
        self.community_events_request = None;
        self.community_events_loading = false;
        self.community_events_error = None;
        self.status_data = None;
        self.clear_profile_worlds();
        self.fetched_threads = HashSet::new();
        self.sessions = HashMap::new();
        self.sessions_list = Vec::new();
        self.visible_sessions_cache = None;
        self.world_session_counts = None;
        self.world_sessions_cache = None;
        self.profile_requested = HashSet::new();
        self.presence_session_cache = HashMap::new();

        let me_id = self.me_id.clone();
        let selected_peer = self.selected_peer.clone();
        let page_contact = self.page_contact.clone();
        let contact_ids: HashSet<String> = self
            .contacts
            .iter()
            .map(|contact| contact.id.clone())
            .collect();
        self.people.retain(|id, person| {
            person.contact.is_some()
                || *id == me_id
                || selected_peer.as_deref() == Some(id.as_str())
                || page_contact.as_deref() == Some(id.as_str())
        });
        self.statuses.retain(|id, _| {
            contact_ids.contains(id)
                || *id == me_id
                || selected_peer.as_deref() == Some(id.as_str())
                || page_contact.as_deref() == Some(id.as_str())
        });
        let status_ids: HashSet<String> = self.statuses.keys().cloned().collect();
        self.live_statuses.retain(|id| status_ids.contains(id));
        self.people.shrink_to_fit();
        self.statuses.shrink_to_fit();
        self.live_statuses.shrink_to_fit();
        self.people_revision = self.people_revision.wrapping_add(1);
    }

    /// Alias kept for existing call sites/tests.
    // No current caller uses the alias; kept so older call sites and tests keep their name.
    #[allow(dead_code)]
    pub(crate) fn suspend_media_caches(&mut self) {
        self.suspend_session();
    }

    /// Reloads the current page and thread after returning from the background.
    pub(crate) fn resume_session(&mut self) {
        if self.window_hidden || self.screen != Screen::Main {
            return;
        }
        // Presence can have gone stale while suspended (OS sleep or a network
        // flap may have silently killed the hub socket). Ask for a fresh
        // status snapshot; a reconnect does the same through `InitializeContacts`.
        self.net.send(Command::RefreshPresence);
        if self.threads_dirty {
            self.refresh_threads();
        }
        match self.page {
            Page::Chats => {
                self.reload_open_thread_after_enter();
            }
            Page::Contacts => self.ensure_contact_selection(),
            Page::Worlds => {
                if self.worlds.is_empty()
                    && self.sessions_list.is_empty()
                    && !self.worlds_loading
                    && !self.sessions_loading
                {
                    self.reload_worlds();
                }
            }
            Page::Inventory => {
                if self.inventory_records.is_empty() && !self.inventory_loading {
                    self.ensure_inventory_loaded();
                }
            }
            Page::Discover => {
                if self.discover_items.is_empty()
                    && !self.discover_loading
                    && !self.start_discover_restore()
                {
                    self.reload_discover();
                }
            }
            Page::Activity => {
                self.refresh_events();
                if self.activity_tab == ActivityTab::Events
                    && self.community_events_cache.is_none()
                    && !self.community_events_loading
                {
                    self.load_community_events();
                }
            }
            Page::Mods => {
                self.mods_path_cache = None;
                if !self.mods_loaded && !self.mods_loading && !self.mods_discovering {
                    if self.demo {
                        self.load_demo_mods();
                    } else {
                        self.reload_mods(false);
                    }
                }
            }
            Page::Status => {
                if self.status_data.is_none() && !self.status_loading {
                    self.load_server_status();
                }
            }
            Page::Settings => {}
        }
    }

    // Alias for `resume_session`; kept for callers that still use the background name.
    #[allow(dead_code)]
    pub(crate) fn resume_after_background(&mut self) {
        self.resume_session();
    }

    pub(crate) fn asset_image(&mut self, url: &str, variant: AssetVariant) -> Option<Bitmap> {
        self.asset_cache.get(url, variant)
    }

    pub(crate) fn has_asset_image(&self, url: &str, variant: AssetVariant) -> bool {
        self.asset_cache.contains(url, variant)
    }

    pub(crate) fn asset_image_dims(&self, url: &str) -> Option<(u32, u32)> {
        self.asset_cache.dims(url)
    }

    pub(crate) fn ensure_asset_image(&mut self, url: &str, variant: AssetVariant) {
        if self.window_hidden
            || self.asset_cache.contains(url, variant)
            || self.asset_image_failed.contains(url)
            || self
                .asset_image_pending
                .contains(&(url.to_string(), variant))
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
        self.asset_image_pending.insert((url.to_string(), variant));
        let generation = self.asset_generation;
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
            let cached = {
                let _permit = crate::media::decode_permit().await;
                tokio::task::spawn_blocking(move || {
                    crate::media::load_asset_cached_variant(
                        &url_for_cache,
                        variant,
                        &cache_for_load,
                        store_for_load.as_deref(),
                    )
                })
                .await
                .ok()
                .flatten()
            };
            if let Some(entry) = cached {
                let _ = tx
                    .send(UiEvent::AssetImage {
                        generation,
                        url,
                        variant,
                        entry,
                    })
                    .await;
                return;
            }
            match crate::media::fetch_asset_image(&url).await {
                Some((bytes, format)) => {
                    let url_for_decode = url.clone();
                    let cache_for_decode = cache.clone();
                    let store_for_decode = store_path.clone();
                    let format = format.to_string();
                    let decoded = {
                        let _permit = crate::media::decode_permit().await;
                        tokio::task::spawn_blocking(move || {
                            crate::media::decode_and_store_asset_variant(
                                &url_for_decode,
                                &format,
                                &bytes,
                                variant,
                                &cache_for_decode,
                                store_for_decode.as_deref(),
                            )
                        })
                        .await
                        .ok()
                        .flatten()
                    };
                    match decoded {
                        Some(entry) => {
                            let _ = tx
                                .send(UiEvent::AssetImage {
                                    generation,
                                    url,
                                    variant,
                                    entry,
                                })
                                .await;
                        }
                        None => {
                            tracing::debug!(%url, "asset image could not be decoded");
                            let _ = tx
                                .send(UiEvent::AssetImageFailed {
                                    generation,
                                    url,
                                    variant,
                                })
                                .await;
                        }
                    }
                }
                None => {
                    let _ = tx
                        .send(UiEvent::AssetImageFailed {
                            generation,
                            url,
                            variant,
                        })
                        .await;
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
            match self
                .audio
                .worker
                .as_ref()
                .map(|worker| worker.send(command))
            {
                Some(Ok(())) => self.audio.paused = !self.audio.paused,
                _ => {
                    // The worker exited while idle; clear the dead playback so
                    // the next tap starts a fresh load instead of getting stuck.
                    self.audio.worker = None;
                    self.audio.playing = None;
                    self.audio.paused = false;
                }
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
        self.audio_request_seq = self.audio_request_seq.wrapping_add(1);
        let request = self.audio_request_seq;
        self.audio.request = request;
        self.audio_latest.store(request, Ordering::Relaxed);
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
                    let _ = tx
                        .send(UiEvent::AudioReady {
                            request,
                            id,
                            url,
                            bytes,
                        })
                        .await;
                }
                None => {
                    let _ = tx
                        .send(UiEvent::AudioFailed {
                            request,
                            id,
                            error: "Audio could not be downloaded.".into(),
                        })
                        .await;
                }
            }
        });
    }

    fn ensure_audio_worker(&mut self) {
        if let Some(worker) = self.audio.worker.as_ref() {
            // Workers exit after 45s of inactivity. Probe under the worker gate
            // so an exit decision and this send cannot interleave. A Stop probe
            // is harmless before a new Play.
            let alive = {
                let _gate = self
                    .audio
                    .worker_gate
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                worker.send(AudioCommand::Stop).is_ok()
            };
            if alive {
                return;
            }
            self.audio.worker = None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ui_tx = self.ui_tx.clone();
        let latest = self.audio_latest.clone();
        let worker_gate = Arc::clone(&self.audio.worker_gate);
        match std::thread::Builder::new()
            .name("resonitex-audio".into())
            .spawn(move || audio_worker_thread(rx, ui_tx, latest, worker_gate))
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
        self.start_sign_in_task(&username);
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
        if self.page_contact.as_deref() != Some(peer.as_str()) {
            self.clear_profile_worlds();
        }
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
            Arc::make_mut(person).meta.note = text;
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
            Arc::make_mut(person).meta.tags = tags;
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
            Arc::make_mut(person).meta.tags = tags;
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
            Arc::make_mut(person).meta.pinned = pinned;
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
                    let contact = Arc::make_mut(contact);
                    contact.contact_status = ContactStatus::Blocked;
                    contact.is_accepted = false;
                }
                let updated = self.contacts.iter().find(|c| c.id == peer).cloned();
                if let Some(person) = self.people.get_mut(peer) {
                    Arc::make_mut(person).contact = updated;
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
            || self.avatars.matches(user_id, url)
            || self.avatar_pending.get(user_id).map(String::as_str) == Some(url)
            || self
                .avatar_failed
                .get(user_id)
                .is_some_and(|failed| failed == url)
        {
            return;
        }
        let replaces_pending = self.avatar_pending.contains_key(user_id);
        if !replaces_pending && self.avatar_pending.len() >= AVATAR_CONCURRENCY {
            return;
        }
        self.avatar_pending
            .insert(user_id.to_string(), url.to_string());
        let generation = self.avatar_generation;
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
            let cached = {
                let _permit = crate::media::decode_permit().await;
                tokio::task::spawn_blocking(move || {
                    crate::media::load_avatar_cached(
                        &user_for_cache,
                        &url_for_cache,
                        &cache_for_load,
                        store_for_load.as_deref(),
                    )
                })
                .await
                .ok()
                .flatten()
            };
            if let Some(image) = cached {
                let _ = tx
                    .send(UiEvent::Avatar {
                        generation,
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
                    let decoded = {
                        let _permit = crate::media::decode_permit().await;
                        tokio::task::spawn_blocking(move || {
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
                        .flatten()
                    };
                    let _ = tx
                        .send(UiEvent::Avatar {
                            generation,
                            user_id,
                            url,
                            image: decoded,
                        })
                        .await;
                }
                None => {
                    let _ = tx
                        .send(UiEvent::Avatar {
                            generation,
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
        self.net.send(Command::RefreshPresence);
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

    // Convenience accessor for the selected person; views look the person up in `self.people` directly.
    #[allow(dead_code)]
    pub(crate) fn selected_person(&self) -> Option<&Person> {
        self.selected_peer
            .as_ref()
            .and_then(|id| self.people.get(id))
            .map(Arc::as_ref)
    }

    pub(crate) fn unread_total(&self) -> u32 {
        self.threads.iter().map(|t| t.unread).sum()
    }

    // Count helper for the sidebar/status summary; no view calls it yet.
    #[allow(dead_code)]
    pub(crate) fn online_contacts(&self) -> usize {
        self.people
            .values()
            .filter(|p| p.is_friend() && p.online())
            .count()
    }

    fn log_session_event(&mut self, key: &str, session: &Session) -> bool {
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
            return false;
        };
        let session_id = session.session_id.clone().unwrap_or_default();
        if !session_id.is_empty()
            && self
                .store
                .as_ref()
                .is_some_and(|store| store.has_event_i18n_arg(key, "sessionId", &session_id))
        {
            return true;
        }
        let session_name = crate::ui::rtf::plain_text(session.name());
        self.log_event(
            "presence",
            Some(&friend_id),
            key,
            &[
                ("name", friend_name),
                ("session", session_name),
                ("sessionId", session_id),
            ],
        );
        true
    }

    fn log_event(&mut self, kind: &str, user_id: Option<&str>, key: &str, args: &[(&str, String)]) {
        let pairs: Vec<(&str, &str)> = args
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        let detail = self.l10n.text_with(key, &pairs);
        let map: HashMap<&str, &str> = pairs.iter().copied().collect();
        let json = serde_json::to_string(&map).ok();
        let row = self.store.as_ref().and_then(|store| {
            store.log_event_row(kind, user_id, &detail, Some(key), json.as_deref())
        });
        if let Some(row) = row {
            let visible = !self.window_hidden
                && self.page == Page::Activity
                && self.activity_tab == ActivityTab::Feed;
            if visible {
                let position = self.events.partition_point(|existing| {
                    existing.at > row.at || (existing.at == row.at && existing.id > row.id)
                });
                self.events.insert(position, row);
                self.events.truncate(200);
                self.activity_view_cache = None;
                self.activity_dirty = true;
            } else {
                self.events_dirty = true;
            }
        }
    }

    pub(crate) fn set_activity_tab(&mut self, tab: ActivityTab) {
        let changed = self.activity_tab != tab;
        if changed {
            // Switching tabs drops the previous tab's rows and caches; each
            // tab reloads lazily from SQLite or the events feed.
            self.events = Vec::new();
            self.activity_view_cache = None;
            self.activity_dirty = false;
            self.events_dirty = true;
            self.clear_community_events();
        }
        self.activity_tab = tab;
        self.prefs.activity_tab = Some(tab.code().to_string());
        self.prefs.save();
        if !self.window_hidden && self.page == Page::Activity {
            if tab == ActivityTab::Feed {
                self.refresh_events();
            } else if self.community_events_cache.is_none() && !self.community_events_loading {
                self.load_community_events();
            }
        }
    }

    pub(crate) fn load_community_events(&mut self) {
        if self.community_events_loading {
            return;
        }
        self.community_events_seq = self.community_events_seq.wrapping_add(1);
        let seq = self.community_events_seq;
        let language = self.l10n.language();
        let offset_seconds = format::local_offset_seconds();
        self.community_events_request = Some((language, offset_seconds));
        if self.demo {
            let cards = crate::views::activity::build_event_cards(
                &crate::demo::community_events(),
                language,
                offset_seconds,
            );
            self.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
                language,
                offset_seconds,
                cards: Arc::new(cards),
            });
            self.community_events_loading = false;
            self.community_events_error = None;
            return;
        }
        let generation = self.data_generation;
        self.community_events_loading = true;
        self.community_events_error = None;
        let tx = self.ui_tx.clone();
        self.runtime.spawn(async move {
            let result = crate::events::fetch().await;
            let result = match result {
                Ok(events) => tokio::task::spawn_blocking(move || {
                    crate::views::activity::build_event_cards(&events, language, offset_seconds)
                })
                .await
                .map_err(|error| error.to_string()),
                Err(error) => Err(error),
            };
            let _ = tx
                .send(UiEvent::Events {
                    seq,
                    generation,
                    language,
                    offset_seconds,
                    result,
                })
                .await;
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
        if self.window_hidden {
            self.events_dirty = true;
            return;
        }
        let events = self.store.as_ref().map(|store| store.events(200));
        if let Some(events) = events {
            self.events = events;
            self.activity_dirty = false;
            self.events_dirty = false;
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
    }

    pub(crate) fn ensure_contact_selection(&mut self) {
        if self.page != Page::Contacts || self.page_contact.is_some() {
            return;
        }
        self.clear_person_editors();
        let mut best: Option<&Arc<Person>> = None;
        for person in self.people.values() {
            if person.contact.is_none() {
                continue;
            }
            if best.is_none_or(|current| contact_selection_cmp(person, current).is_lt()) {
                best = Some(person);
            }
        }
        let selected = best.map(|person| person.id.clone());
        self.page_contact = selected;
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

    fn reload_open_thread_after_enter(&mut self) {
        let Some(peer) = self.selected_peer.clone() else {
            self.thread_messages = Arc::new(ThreadMessages::default());
            self.thread_loading = false;
            return;
        };
        self.reload_thread();
        let needs_fetch = !self.fetched_threads.contains(&peer);
        self.thread_loading = needs_fetch && !self.demo && self.thread_messages.messages.is_empty();
        if needs_fetch {
            self.fetched_threads.insert(peer.clone());
            self.net.send(Command::LoadThread {
                peer_id: peer.clone(),
            });
        }
        if !self.window_hidden
            && self
                .people
                .get(&peer)
                .is_some_and(|person| person.contact.is_none() && person.username == peer)
        {
            self.request_profile(&peer);
        }
        if self.mark_selected_read() {
            self.refresh_threads();
        }
    }

    pub(crate) fn set_page(&mut self, page: Page) {
        if self.page == Page::Settings && page != Page::Settings {
            self.flush_game_options();
        }
        if self.page != page {
            let old = self.page;
            self.image_preview = None;
            self.clear_page_caches(old);
            self.evict_media_caches();
            self.stop_audio_playback();
            self.stop_voice_recording();
            self.clear_person_editors();
        }
        self.page = page;
        if page == Page::Contacts {
            self.ensure_contact_selection();
        } else if page == Page::Chats {
            self.reload_open_thread_after_enter();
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
            if self.activity_tab == ActivityTab::Events
                && self.community_events_cache.is_none()
                && !self.community_events_loading
            {
                self.load_community_events();
            }
        }
        if page == Page::Inventory {
            if self.inventory_records.is_empty() && !self.inventory_loading {
                self.ensure_inventory_loaded();
            } else {
                self.load_inventory();
            }
        }
        if page == Page::Worlds && !self.worlds_loading && !self.sessions_loading {
            let empty = if self.world_category.is_sessions() {
                self.sessions_list.is_empty()
            } else {
                self.worlds.is_empty()
            };
            if empty {
                self.reload_worlds();
            }
        }
        if page == Page::Discover
            && self.discover_items.is_empty()
            && !self.discover_loading
            && !self.start_discover_restore()
        {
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

    // Width helper superseded by the inline `52.0..184.0` interpolation in views/mod.rs.
    #[allow(dead_code)]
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

    /// Announce a newly found release as a desktop notification. The startup
    /// check usually finishes while the window is focused, so update notices
    /// intentionally ignore the "only when unfocused" policy; the master
    /// desktop-notifications switch still applies.
    fn notify_update_available(&self, update: &crate::update::UpdateInfo) {
        if self.demo || !self.prefs.notifications.enabled {
            return;
        }
        let summary = self.l10n.text("notifications-update-title");
        let body = self.l10n.text_with(
            "notifications-update-body",
            &[("version", update.version.as_str())],
        );
        #[cfg(test)]
        {
            self.background.record_notification(summary, body, None);
        }
        #[cfg(not(test))]
        {
            self.notifier.send_normal(summary, body);
        }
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

        self.discover_seq = self.discover_seq.wrapping_add(1);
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
            return;
        }

        let seq = self.discover_seq;
        let generation = self.data_generation;
        let source = self.discover_source;
        let category = self.discover_category;
        let language = self.l10n.language();
        let tx = self.ui_tx.clone();
        self.discover_loading = true;
        self.runtime.spawn(async move {
            let result = crate::discover::load(query, source, category, language).await;
            let _ = tx
                .send(UiEvent::Discover {
                    seq,
                    generation,
                    result,
                })
                .await;
        });
    }

    pub(crate) fn select_discover(&mut self, key: String) {
        let items = self.discover_items.clone();
        if !items.iter().any(|item| item.matches_key(&key)) {
            return;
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
        // Fallback only needs built-ins immediately; custom themes are picked
        // up again the next time the Appearance tab rescans.
        self.theme_options = theme::builtin_theme_choices()
            .into_iter()
            .map(|choice| (choice.id, choice.name))
            .collect();
        self.theme_choices_loaded = false;
    }

    fn apply_theme_choices(&mut self, choices: Vec<theme::ThemeChoice>) {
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
            .into_iter()
            .map(|choice| (choice.id, choice.name))
            .collect();
        self.theme_choices_loaded = true;
        self.applied_theme_key = None;
    }

    pub(crate) fn refresh_theme_choices(&mut self) {
        let choices = theme::available_theme_choices();
        self.apply_theme_choices(choices);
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
        self.refresh_url_handler_status();
    }

    pub(crate) fn refresh_url_handler_status(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if self.demo {
                self.url_handler.checked = true;
                return;
            }
            if self.url_handler.checking || self.url_handler.registering {
                return;
            }
            self.url_handler.checking = true;
            let tx = self.ui_tx.clone();
            std::thread::spawn(move || {
                let status = crate::game::url_handler_status();
                let _ = tx.send_blocking(UiEvent::UrlHandlerStatus(status));
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.url_handler.checked = true;
        }
    }

    pub(crate) fn register_url_handler(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if self.demo || self.url_handler.registering {
                return;
            }
            let Some(game_dir) = self.game.game_dir.clone() else {
                self.notify_error(self.l10n.text("game-url-handler-no-game"));
                return;
            };
            self.url_handler.registering = true;
            let tx = self.ui_tx.clone();
            std::thread::spawn(move || {
                let result = crate::game::register_url_handler(&game_dir);
                let status = crate::game::url_handler_status();
                let _ = tx.send_blocking(UiEvent::UrlHandlerRegistered { result, status });
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = &self.url_handler;
        }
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

    pub(crate) fn pick_image_save_folder(&mut self) {
        self.file_dialog_request = Some(FileDialogRequest::ImageSavePath);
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
        self.begin_game_migration(data_from, cache_from, data_to, cache_to);
    }

    pub(crate) fn set_language(&mut self, choice: Option<Language>) {
        self.prefs.language = choice.map(|language| language.code().to_string());
        self.prefs.save();
        let language = choice.unwrap_or_else(Language::detect);
        self.l10n = Localizer::new(language);
        self.page_labels = None;
        clear_status_view_cache();
        crate::tray::set_labels(
            self.tray.as_ref(),
            &self.l10n.text("tray-show"),
            &self.l10n.text("tray-quit"),
        );
        self.refresh_threads();
        if self.page == Page::Discover {
            self.reload_discover();
        }
        if self.page == Page::Activity && self.activity_tab == ActivityTab::Events {
            if self.community_events_cache.is_some() || self.community_events_request.is_some() {
                self.clear_community_events();
                if !self.window_hidden {
                    self.load_community_events();
                }
            }
        }
    }

    pub(crate) fn notify_info(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Info);
    }

    pub(crate) fn notify_error(&mut self, text: impl Into<String>) {
        self.set_banner(text.into(), BannerTone::Error);
    }

    // Helper to flip one notification setting; the settings view writes the preferences through the setting itself.
    #[allow(dead_code)]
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
        let window_active = window_active && !self.window_hidden;
        let prefs = &self.prefs.notifications;
        if !prefs.allows(kind) {
            return;
        }
        if prefs.only_when_unfocused && window_active {
            return;
        }
        let summary = summary.into();
        let body = body.into();
        #[cfg(test)]
        {
            self.background.record_notification(summary, body, None);
            return;
        }
        #[cfg(not(test))]
        {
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
        let window_active = window_active && !self.window_hidden;
        let prefs = &self.prefs.notifications;
        if !prefs.allows(kind) {
            return;
        }
        if prefs.only_when_unfocused && window_active {
            return;
        }
        let summary = summary.into();
        let body = body.into();
        #[cfg(test)]
        {
            self.background
                .record_notification(summary, body, Some(peer_id.to_string()));
            return;
        }
        #[cfg(not(test))]
        {
            let avatar = self
                .people
                .get(peer_id)
                .and_then(|person| person.icon_url.as_deref())
                .and_then(resonite_api::models::asset_url);
            let action_label = self.l10n.text("notifications-open-action");
            self.notifier.send_message(
                summary,
                body,
                peer_id,
                avatar,
                notify_rust::Urgency::Normal,
                action_label,
            );
        }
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

    // Banner clear helper; banners also expire on their own deadline, so only tests dismiss one early.
    #[allow(dead_code)]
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
        self.thread_view_key = None;
        self.thread_view_rows = Arc::new(Vec::new());
        self.events = Vec::new();
        self.activity_view_cache = None;
        self.events_dirty = false;
        self.activity_dirty = false;
        self.activity_revision = self.activity_revision.wrapping_add(1);
        self.message_count = None;
        crate::ui::rtf::clear_caches();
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
        self.cancel_login_task();
        self.adding_account = false;
        self.prefs.clear_auth();
        self.net.send(Command::Logout);
        self.store = None;
        if !self.me_id.is_empty() {
            self.session_cache
                .clear_namespace(&format!("account:{}", self.me_id));
        }
        self.session_cache.clear_private_state();
        self.me_id.clear();
        self.reset_data();
        crate::ui::rtf::clear_caches();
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

    /// Stops the current account's session locally and clears all in-memory
    /// account state without touching the saved account list.
    fn leave_account_data(&mut self) {
        if !self.me_id.is_empty() {
            self.session_cache
                .clear_namespace(&format!("account:{}", self.me_id));
        }
        self.session_cache.clear_private_state();
        self.store = None;
        self.me_id.clear();
        self.reset_data();
        crate::ui::rtf::clear_caches();
    }

    /// Opens the account's local store, loads cached data and starts its
    /// network session. Used when switching accounts or returning from the
    /// add-account login screen.
    fn enter_account(&mut self, auth: &StoredAuth) {
        let mut report = Store::open_recovering(&user_db_path(&auth.user_id));
        self.store = report.store.take();
        if report.quarantined {
            let text = self.l10n.text("notice-store-quarantined");
            self.notify_error(text);
        } else if self.store.is_none() {
            let text = self.l10n.text("notice-store-unavailable");
            self.notify_error(text);
        }
        self.me_id = auth.user_id.clone();
        self.adding_account = false;
        self.load_composer_drafts();
        self.load_world_lists();
        self.screen = Screen::Main;
        self.conn = ConnState::Connecting;
        self.login_busy = false;
        self.login_error = None;
        self.net.send(Command::Resume { auth: auth.clone() });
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
        if self.page == Page::Contacts {
            self.refresh_contacts();
        }
        if self.page == Page::Chats {
            self.reload_open_thread_after_enter();
        }
    }

    pub(crate) fn switch_account(&mut self, user_id: &str) {
        if self.demo || self.screen != Screen::Main || self.login_busy || self.me_id == user_id {
            return;
        }
        let Some(auth) = self.prefs.switch_account(user_id) else {
            self.notify_error(self.l10n.text("account-switch-unavailable"));
            return;
        };
        self.start_switch_account_task();
        self.net.send(Command::Detach);
        self.leave_account_data();
        self.enter_account(&auth);
        let name = auth.username.clone();
        let text = self
            .l10n
            .text_with("account-switched", &[("name", name.as_str())]);
        self.notify_info(text);
    }

    pub(crate) fn continue_saved_account(&mut self, user_id: &str) {
        if self.demo || self.login_busy {
            return;
        }
        let Some(auth) = self.prefs.switch_account(user_id) else {
            self.notify_error(self.l10n.text("account-switch-unavailable"));
            return;
        };
        self.start_continue_saved_account_task(&auth.username);
        self.adding_account = false;
        self.leave_account_data();
        self.enter_account(&auth);
    }

    pub(crate) fn begin_add_account(&mut self) {
        if self.demo || self.screen != Screen::Main || self.adding_account || self.login_busy {
            return;
        }
        self.cancel_login_task();
        self.adding_account = true;
        self.net.send(Command::Detach);
        self.leave_account_data();
        self.screen = Screen::Login;
        self.conn = ConnState::Offline;
        self.login_busy = false;
        self.login_error = None;
        self.login_error_field = None;
        self.username_input.clear();
        self.password_input.clear();
        self.totp_input.clear();
        self.show_totp = false;
        self.show_password = false;
        self.login_focus = Some(LoginField::Username);
    }

    pub(crate) fn cancel_add_account(&mut self) {
        if !self.adding_account {
            return;
        }
        self.cancel_login_task();
        self.adding_account = false;
        self.login_busy = false;
        self.reset_login_form();
        let Some(auth) = self.prefs.resolved_auth().cloned() else {
            self.screen = Screen::Login;
            return;
        };
        self.enter_account(&auth);
    }
}

#[cfg(test)]
pub(crate) fn test_session_cache() -> Arc<SessionCache> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let base = std::env::temp_dir().join(format!(
        "resonitex-state-session-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&base);
    Arc::new(SessionCache::new_at(&base))
}

fn contact_selection_cmp(a: &Person, b: &Person) -> std::cmp::Ordering {
    b.meta
        .pinned
        .cmp(&a.meta.pinned)
        .then_with(|| b.online().cmp(&a.online()))
        .then_with(|| {
            crate::ui::rtf::plain_text(&a.display_name)
                .to_lowercase()
                .cmp(&crate::ui::rtf::plain_text(&b.display_name).to_lowercase())
        })
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut output: String = text.chars().take(max.saturating_sub(1)).collect();
    output.push('…');
    output
}

/// A one-line preview centred around the first match of `query` in a message
/// body, used in the conversation list while searching.
fn search_snippet(body: &str, query: &str) -> String {
    let plain = crate::ui::rtf::plain_text(body);
    let collapsed = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    let max = THREAD_PREVIEW_MAX_CHARS;
    if chars.len() <= max {
        return collapsed;
    }
    let lowered = collapsed.to_lowercase();
    let needle = query.to_lowercase();
    let byte_pos = lowered.find(&needle).unwrap_or(0);
    let char_pos = lowered[..byte_pos].chars().count();
    let start = char_pos
        .saturating_sub(max / 3)
        .min(chars.len().saturating_sub(max));
    let end = (start + max).min(chars.len());
    let mut snippet: String = chars[start..end].iter().collect();
    if start > 0 {
        snippet.insert(0, '…');
    }
    if end < chars.len() {
        snippet.push('…');
    }
    snippet
}

fn cap_thread_name(name: &str) -> String {
    if name.chars().count() <= THREAD_NAME_MAX_CHARS {
        name.to_string()
    } else {
        truncate_chars(&crate::ui::rtf::plain_text(name), THREAD_NAME_MAX_CHARS)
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

fn audio_worker_thread(
    rx: std::sync::mpsc::Receiver<AudioCommand>,
    tx: Sender<UiEvent>,
    latest: Arc<AtomicU64>,
    worker_gate: Arc<Mutex<()>>,
) {
    let mut active: Option<(u64, String, AudioPlayback)> = None;
    loop {
        let command = if active.is_some() {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(command) => Some(command),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if active
                        .as_ref()
                        .is_some_and(|(_, _, playback)| playback.player.empty())
                    {
                        let (request, id, _) = active.take().expect("active playback");
                        let _ = tx.send_blocking(UiEvent::AudioEnded { request, id });
                    }
                    continue;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv_timeout(Duration::from_secs(45)) {
                Ok(command) => Some(command),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    // Exit atomically with the empty check: hold the gate while
                    // draining, drop the receiver before releasing it, and let
                    // senders observe a closed channel instead of queuing into
                    // a dying worker.
                    let _gate = worker_gate
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match rx.try_recv() {
                        Ok(command) => {
                            drop(_gate);
                            Some(command)
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            drop(rx);
                            return;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        match command {
            Some(AudioCommand::Play {
                request,
                id,
                url,
                bytes,
            }) => {
                active = None;
                match open_playback(&url, bytes) {
                    Ok((playback, duration)) => {
                        if latest.load(Ordering::Relaxed) != request {
                            continue;
                        }
                        let _ = tx.send_blocking(UiEvent::AudioStarted {
                            request,
                            id: id.clone(),
                            duration,
                        });
                        active = Some((request, id, playback));
                    }
                    Err(error) => {
                        if latest.load(Ordering::Relaxed) != request {
                            continue;
                        }
                        let _ = tx.send_blocking(UiEvent::AudioFailed { request, id, error });
                    }
                }
            }
            Some(AudioCommand::Pause) => {
                if let Some((_, _, playback)) = active.as_ref() {
                    playback.player.pause();
                }
            }
            Some(AudioCommand::Resume) => {
                if let Some((_, _, playback)) = active.as_ref() {
                    playback.player.play();
                }
            }
            Some(AudioCommand::Stop) => active = None,
            Some(AudioCommand::Shutdown) => break,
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

const MAX_OBJECT_SOURCE_BYTES: usize = 64 * 1024 * 1024;

async fn fetch_asset_bytes(url: &str) -> std::result::Result<Vec<u8>, String> {
    let validated =
        crate::media::validated_media_url(url).ok_or_else(|| "Invalid asset URL".to_string())?;
    let response = crate::media::image_client()
        .get(validated)
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Asset download failed ({})", response.status()));
    }
    let bytes = response.bytes().await.map_err(|error| error.to_string())?;
    if bytes.len() > MAX_OBJECT_SOURCE_BYTES {
        return Err("Asset is too large".into());
    }
    Ok(bytes.to_vec())
}

async fn read_object_source(
    source_url: &str,
) -> std::result::Result<
    (
        Vec<u8>,
        std::result::Result<crate::inventory::BrsonMedia, String>,
    ),
    String,
> {
    let bytes = fetch_asset_bytes(source_url).await?;
    let inspect_bytes = bytes.clone();
    let inspection =
        tokio::task::spawn_blocking(move || crate::inventory::inspect_brson(&inspect_bytes))
            .await
            .map_err(|error| error.to_string())?;
    Ok((bytes, inspection))
}

fn normalize_image_extension(ext: &str) -> String {
    match ext.to_ascii_lowercase().as_str() {
        "jpeg" => "jpg".into(),
        other => other.into(),
    }
}

fn image_file_extension(uri: &str, bytes: &[u8], fallback: &str) -> String {
    if let Some(ext) = resonite_api::models::extension_of(uri) {
        return normalize_image_extension(&ext);
    }
    if let Some(format) = crate::media::detect_format(bytes, uri) {
        return normalize_image_extension(format);
    }
    fallback.to_string()
}

fn strip_filename_extension(name: &str) -> &str {
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return name;
    };
    if !stem.is_empty()
        && !extension.is_empty()
        && extension.len() <= 16
        && extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        stem
    } else {
        name
    }
}

fn strip_matching_extension<'a>(name: &'a str, ext: &str) -> &'a str {
    let suffix = format!(".{ext}");
    let bytes = name.as_bytes();
    let suffix_bytes = suffix.as_bytes();
    if bytes.len() > suffix_bytes.len()
        && bytes[bytes.len() - suffix_bytes.len()..].eq_ignore_ascii_case(suffix_bytes)
    {
        &name[..name.len() - suffix_bytes.len()]
    } else {
        name
    }
}

fn sanitize_download_stem(title: &str) -> String {
    let mut stem = String::new();
    for character in title.chars() {
        let valid = !character.is_control()
            && !matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            );
        stem.push(if valid { character } else { '_' });
    }
    let trimmed = stem.trim().trim_matches('.');
    let stem: String = if trimmed.is_empty() {
        "Resonitex item".to_string()
    } else {
        trimmed.chars().take(80).collect()
    };
    stem.trim_end_matches([' ', '.']).to_string()
}

fn unique_download_path(dir: &Path, title: &str, ext: &str) -> PathBuf {
    let title = strip_matching_extension(title, ext);
    let stem = sanitize_download_stem(title);
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for index in 2.. {
        let candidate = dir.join(format!("{stem} {index}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("numbered download path space exhausted")
}

async fn write_unique_download(
    dir: &Path,
    title: &str,
    ext: &str,
    bytes: &[u8],
) -> std::result::Result<PathBuf, String> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|error| error.to_string())?;
    let path = unique_download_path(dir, title, ext);
    tokio::fs::write(&path, bytes)
        .await
        .map_err(|error| error.to_string())?;
    Ok(path)
}

async fn save_object_download(
    source_url: Option<String>,
    download_url: Option<String>,
    title: &str,
    dir: &Path,
) -> std::result::Result<PathBuf, String> {
    let mut source_error = None;
    if let Some(source_url) = source_url {
        match read_object_source(&source_url).await {
            Ok((source_bytes, inspection)) => {
                if let Ok(media) = inspection {
                    for (uri, fallback_ext) in [(media.image_uri, "png"), (media.file_uri, "bin")] {
                        let Some(uri) = uri else {
                            continue;
                        };
                        let Some(url) = resonite_api::models::asset_url(&uri) else {
                            continue;
                        };
                        if let Ok(bytes) = fetch_asset_bytes(&url).await {
                            let ext = image_file_extension(&uri, &bytes, fallback_ext);
                            return write_unique_download(dir, title, &ext, &bytes).await;
                        }
                    }
                }
                let ext = resonite_api::models::extension_of(&source_url)
                    .map(|ext| normalize_image_extension(&ext))
                    .unwrap_or_else(|| "brson".into());
                return write_unique_download(dir, title, &ext, &source_bytes).await;
            }
            Err(error) => source_error = Some(error),
        }
    }
    if let Some(download_url) = download_url {
        let bytes = fetch_asset_bytes(&download_url).await?;
        let ext = resonite_api::models::extension_of(&download_url)
            .or_else(|| crate::media::detect_format(&bytes, &download_url).map(str::to_string))
            .map(|ext| normalize_image_extension(&ext))
            .unwrap_or_else(|| "bin".into());
        return write_unique_download(dir, title, &ext, &bytes).await;
    }
    Err(source_error.unwrap_or_else(|| "Invalid asset URL".into()))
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
    /// Read-only view of the unified task center for UI and views.
    pub(crate) fn tasks(&self) -> &crate::tasks::TaskCenter {
        &self.tasks
    }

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

/// Merges a partial hub `ReceiveSessionUpdate` payload into an existing
/// session. Missing bool/count fields deserialize as defaults (`false`/`0`),
/// so validity, headless status and non-zero counters are preserved while any
/// metadata the update did carry still refreshes.
fn merge_session_update(existing: &Session, incoming: Session) -> Session {
    let mut merged = existing.clone();
    let non_empty = |value: &Option<String>| value.as_deref().is_some_and(|s| !s.is_empty());
    if non_empty(&incoming.name) {
        merged.name = incoming.name;
    }
    if non_empty(&incoming.normalized_session_name) {
        merged.normalized_session_name = incoming.normalized_session_name;
    }
    if non_empty(&incoming.description) {
        merged.description = incoming.description;
    }
    if non_empty(&incoming.host_username) {
        merged.host_username = incoming.host_username;
    }
    if non_empty(&incoming.host_user_id) {
        merged.host_user_id = incoming.host_user_id;
    }
    if non_empty(&incoming.host_machine_id) {
        merged.host_machine_id = incoming.host_machine_id;
    }
    if non_empty(&incoming.universe_id) {
        merged.universe_id = incoming.universe_id;
    }
    if non_empty(&incoming.app_version) {
        merged.app_version = incoming.app_version;
    }
    if non_empty(&incoming.thumbnail_url) {
        merged.thumbnail_url = incoming.thumbnail_url;
    }
    if incoming.access_level.is_some() {
        merged.access_level = incoming.access_level;
    }
    if incoming.is_valid || incoming.active_users > 0 {
        merged.active_users = incoming.active_users;
    }
    if incoming.is_valid || incoming.joined_users > 0 {
        merged.joined_users = incoming.joined_users;
    }
    if incoming.is_valid || incoming.total_joined_users > 0 {
        merged.total_joined_users = incoming.total_joined_users;
    }
    if incoming.is_valid || incoming.total_active_users > 0 {
        merged.total_active_users = incoming.total_active_users;
    }
    if incoming.is_valid || incoming.min_active_users > 0 {
        merged.min_active_users = incoming.min_active_users;
    }
    if incoming.is_valid || incoming.max_users > 0 {
        merged.max_users = incoming.max_users;
    }
    if incoming.headless_host {
        merged.headless_host = true;
    }
    if incoming.mobile_friendly {
        merged.mobile_friendly = true;
    }
    if incoming.has_ended {
        merged.has_ended = true;
    } else if incoming.is_valid {
        merged.has_ended = false;
    }
    if incoming.hide_from_listing {
        merged.hide_from_listing = true;
    }
    if incoming.away_kick_enabled {
        merged.away_kick_enabled = true;
    }
    if incoming.is_valid || !incoming.tags.is_empty() {
        merged.tags = incoming.tags;
    }
    if incoming.is_valid || !incoming.session_users.is_empty() {
        merged.session_users = incoming.session_users;
    }
    if incoming.is_valid || !incoming.session_urls.is_empty() {
        merged.session_urls = incoming.session_urls;
    }
    if incoming.corresponding_world_id.is_some() {
        merged.corresponding_world_id = incoming.corresponding_world_id;
    }
    if incoming.last_update.is_some() {
        merged.last_update = incoming.last_update;
    }
    if incoming.session_begin_time.is_some() {
        merged.session_begin_time = incoming.session_begin_time;
    }
    if incoming.broadcast_key.is_some() {
        merged.broadcast_key = incoming.broadcast_key;
    }
    if incoming.is_valid {
        merged.is_valid = true;
    }
    merged
}

fn build_world_search(category: WorldCategory, query: &str, offset: u32) -> WorldSearch {
    let query = query.trim();
    let mut required_tags = Vec::new();
    let mut optional_tags = Vec::new();
    let mut excluded_tags = Vec::new();
    let mut only_featured = false;
    let mut submitted_to = None;
    let mut sort_by = category.sort().to_string();
    if category == WorldCategory::Featured {
        // The featured list is curated through `onlyFeatured` on the
        // Resonite search endpoint (the undocumented request used by
        // go.resonite.com), not a `featured` tag.
        only_featured = true;
        submitted_to = Some("G-Resonite".to_string());
        sort_by = "FirstPublishTime".to_string();
        for term in query.split_whitespace() {
            let term = term.to_lowercase();
            if let Some(tag) = term.strip_prefix('+') {
                if !tag.is_empty() {
                    required_tags.push(tag.to_string());
                }
            } else if let Some(tag) = term.strip_prefix('-') {
                if !tag.is_empty() {
                    excluded_tags.push(tag.to_string());
                }
            } else {
                optional_tags.push(term);
            }
        }
    } else {
        if let Some(tag) = category.tag() {
            required_tags.push(tag.to_string());
        }
        if !query.is_empty() {
            required_tags.push(query.to_lowercase());
        }
    }
    WorldSearch {
        required_tags,
        optional_tags,
        excluded_tags,
        sort_direction: "Descending".into(),
        sort_by,
        count: WORLD_PAGE_SIZE,
        offset,
        record_type: "world".into(),
        private: false,
        only_featured,
        submitted_to,
        owner_id: None,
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
    #[test]
    fn featured_world_search_uses_only_featured_not_a_tag() {
        let search = build_world_search(WorldCategory::Featured, "", 0);
        let wire = serde_json::to_value(&search).unwrap();
        assert_eq!(wire["onlyFeatured"], true);
        assert_eq!(wire["private"], false);
        assert_eq!(wire["submittedTo"], "G-Resonite");
        assert_eq!(wire["sortBy"], "FirstPublishTime");
        assert_eq!(wire["sortDirection"], "Descending");
        assert_eq!(wire["recordType"], "world");
        assert_eq!(wire["requiredTags"], serde_json::json!([]));
        assert_eq!(wire["optionalTags"], serde_json::json!([]));
        assert_eq!(wire["excludedTags"], serde_json::json!([]));

        let query = build_world_search(WorldCategory::Featured, " cozy -noise +mushroom ", 20);
        let wire = serde_json::to_value(&query).unwrap();
        assert_eq!(wire["onlyFeatured"], true);
        assert_eq!(wire["offset"], 20);
        assert_eq!(wire["optionalTags"], serde_json::json!(["cozy"]));
        assert_eq!(wire["excludedTags"], serde_json::json!(["noise"]));
        assert_eq!(wire["requiredTags"], serde_json::json!(["mushroom"]));
    }

    #[test]
    fn non_featured_world_search_keeps_tag_filters() {
        let search = build_world_search(WorldCategory::Social, "cozy", 60);
        let wire = serde_json::to_value(&search).unwrap();
        assert_eq!(wire["onlyFeatured"], false);
        assert_eq!(wire.get("submittedTo"), None);
        assert_eq!(wire["requiredTags"], serde_json::json!(["social", "cozy"]));
        assert_eq!(wire["sortBy"], "LastUpdateDate");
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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
            session_cache: test_session_cache(),
        };
        (Root::demo(backend), runtime)
    }

    #[test]
    fn demo_community_events_load_without_spawning_a_fetch() {
        let (mut root, _runtime) = demo_root();
        root.load_community_events();
        assert!(!root.community_events_loading);
        assert!(root.community_events_error.is_none());
        let cards = &root.community_events_cache.as_ref().unwrap().cards;
        assert!((3..=4).contains(&cards.len()));
        assert!(cards.iter().all(|card| card.id.starts_with("demo-event-")));
        assert!(
            cards
                .iter()
                .all(|card| card.web_url.is_none() && card.image_url.is_none())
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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
    fn inventory_details_table_fills_available_height() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory, None);
        harness.app.inventory_selected = None;
        harness.app.inventory_view = InventoryView::Details;
        harness.frame();
        let tables = harness.all(Role::Table);
        let table = tables.first().expect("details view has a table");
        assert!(
            table.rect().h > 300.0,
            "details table should fill the pane instead of its 240px default, got {}",
            table.rect().h
        );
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
    fn split_list_divider_drags_and_resizes_with_the_keyboard() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats, None);
        harness.frame();
        let label = harness.app.l10n.text("split-list-resize");
        let divider = harness.get(Role::Splitter, &label);
        assert!(divider.rect().h > 100.0, "divider spans the pane height");
        let start = divider.center();
        let initial = harness.app.split_list_width;
        harness.move_to(start);
        harness.press_at(start);
        harness.move_to((start.0 + 40.0, start.1));
        harness.frame();
        let settled = harness.app.split_list_width;
        // Holding the pointer still must not make the divider oscillate.
        harness.frame();
        assert_eq!(harness.app.split_list_width, settled);
        harness.release_at((start.0 + 40.0, start.1));
        harness.frame();
        let after_drag = harness.app.split_list_width;
        assert!(
            (after_drag - (initial + 40.0)).abs() <= 0.5,
            "drag should follow the pointer without jitter (initial {initial}, after {after_drag})"
        );
        let divider = harness.get(Role::Splitter, &label);
        harness.click_at(divider.center());
        harness.key(cpui::Key::Left);
        let after_key = harness.app.split_list_width;
        assert!(
            after_key < after_drag,
            "keyboard left should narrow the list (before {after_drag}, after {after_key})"
        );
    }

    #[test]
    fn command_palette_renders_and_escape_closes_it() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats, None);
        harness.frame();
        harness.app.palette_open = true;
        harness.app.palette_focus = true;
        harness.frame();
        let title = harness.app.l10n.text("palette-title");
        let input = harness.get(Role::TextInput, &title);
        assert!(
            input.rect().h > 16.0,
            "palette input should be visible, got {:?}",
            input.rect()
        );
        let hint = harness.app.l10n.text("palette-hint");
        let hint_label = harness.get(Role::Label, &hint);
        assert!(hint_label.rect().h > 8.0);
        harness.key(cpui::Key::Escape);
        harness.frame();
        assert!(!harness.app.palette_open);
    }

    #[test]
    fn game_migration_dialog_reopens_after_escape_while_running() {
        let (mut harness, _runtime) = demo_harness(
            Setup::new().size(1160.0, 680.0),
            Page::Settings,
            Some(SettingsTab::Game),
        );
        harness.frame();
        harness.app.dialog = Dialog::GameMigration;
        harness.app.game_migration.running = true;
        harness.app.game_migration.label = "Copying…".into();
        harness.frame();
        assert_eq!(harness.app.dialog_shown, Some("game-migration"));

        // Escape closes the framework dialog; while the copy runs, the app
        // keeps the state and re-opens it (within the same frame's extra pass
        // or on the next frame).
        let after_escape = harness.key(cpui::Key::Escape);
        assert!(matches!(harness.app.dialog, Dialog::GameMigration));
        assert_eq!(
            harness.app.dialog_shown,
            Some("game-migration"),
            "dialog should reopen after Escape while running"
        );
        let _ = after_escape;
        harness.frame();
        assert_eq!(harness.app.dialog_shown, Some("game-migration"));
        let start_label = harness.app.l10n.text("game-migration-start");
        harness.get(Role::Button, &start_label);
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
    fn chat_page_renders_peer_and_own_message_bubbles() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 900.0), Page::Chats, None);
        harness.frame();
        let labels: Vec<String> = harness
            .all(Role::Label)
            .iter()
            .filter_map(|label| label.name().map(str::to_string))
            .collect();
        assert!(
            labels.iter().any(|label| label.contains("actually worked")),
            "own message bubble missing; labels: {labels:?}"
        );
        assert!(
            labels.iter().any(|label| label.contains("two lamps")),
            "peer message bubble missing; labels: {labels:?}"
        );
    }

    #[test]
    fn unfocused_visible_window_keeps_content_and_caches() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 900.0), Page::Chats, None);
        harness.app.asset_cache.insert(
            "https://example.invalid/keep.png",
            crate::media::AssetVariantEntry {
                bitmap: Bitmap::from_rgba(1, 1, vec![0u8; 4]).expect("bitmap"),
                dims: Some((1, 1)),
                variant: AssetVariant::Original,
            },
        );
        harness.frame();
        let before = harness.app.thread_messages.messages.len();
        assert!(before > 0, "demo chat has messages");
        harness.ctx.set_window_focused(false);
        harness.frame();
        harness.advance(Duration::from_secs(30));
        harness.frame();
        assert!(harness.app.lifecycle.is_active());
        assert!(!harness.app.window_hidden);
        assert!(
            harness
                .app
                .has_asset_image("https://example.invalid/keep.png", AssetVariant::Original)
        );
        assert_eq!(harness.app.thread_messages.messages.len(), before);
        let labels: Vec<String> = harness
            .all(Role::Label)
            .iter()
            .filter_map(|label| label.name().map(str::to_string))
            .collect();
        assert!(
            labels
                .iter()
                .any(|label| label.contains("actually worked") || label.contains("two lamps")),
            "visible unfocused window must keep rendering its content; labels: {labels:?}"
        );
    }

    #[test]
    fn activity_feed_switching_to_events_tab_does_not_panic() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 800.0), Page::Activity, None);
        harness.app.activity_tab = ActivityTab::Feed;
        harness.app.refresh_events();
        assert!(
            !harness.app.events.is_empty(),
            "demo activity feed has events"
        );
        harness.frame();
        let events_label = harness.app.l10n.text("activity-tab-events");
        let tab = harness
            .all(Role::RadioButton)
            .into_iter()
            .find(|element| element.name() == Some(events_label.as_str()))
            .expect("events tab control");
        harness.click_at(tab.center());
        assert_eq!(harness.app.activity_tab, ActivityTab::Events);
        // The very frame that handled the click must not index stale events.
        harness.frame();
        assert!(harness.app.events.is_empty());
    }

    #[test]
    fn worlds_loading_overlay_shows_on_list_without_hiding_content() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1440.0, 800.0), Page::Worlds, None);
        harness.app.reload_worlds();
        harness.app.world_preview_open = false;
        harness.frame();
        assert!(!harness.app.worlds.is_empty());
        assert!(harness.app.selected_world.is_some());
        harness.app.worlds_loading = true;
        harness.frame();
        assert!(
            harness.app.worlds_loading,
            "loading flag must survive frame"
        );
        let loading = harness.app.l10n.text("worlds-loading");
        let labels: Vec<String> = harness
            .all(Role::Label)
            .iter()
            .filter_map(|label| label.name().map(str::to_string))
            .collect();
        assert!(
            labels.iter().any(|label| label.contains(loading.as_str())),
            "loading animation text should be visible over the list; labels: {labels:?}"
        );
        assert!(
            !harness.app.worlds.is_empty() && harness.app.selected_world.is_some(),
            "list and preview stay populated while the overlay is shown"
        );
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
        harness.app.asset_cache =
            crate::media::AssetCache::new(crate::media::ASSET_CACHE_BUDGET_BYTES);
        harness.app.asset_image_pending.clear();
        harness.app.asset_image_failed.clear();
        harness.app.asset_image_retries.clear();
        harness.app.asset_image_retry_at.clear();
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(url.clone(), AssetVariant::Contain))
                || harness.app.has_asset_image(&url, AssetVariant::Contain)
                || harness.app.asset_image_retries.contains_key(&url)
                || harness.app.asset_image_failed.contains(&url),
            "compact detail must request its Contain thumbnail"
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

    fn variant_harness(
        setup: Setup,
        page: Page,
        _tab: Option<SettingsTab>,
    ) -> (Harness<Root>, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_current_thread()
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
            session_cache: test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root.start();
        root.page = page;
        (Harness::with(setup, root), runtime)
    }

    #[test]
    fn visible_cards_request_only_their_page_variants() {
        fn clear_assets(root: &mut Root) {
            root.asset_cache =
                crate::media::AssetCache::new(crate::media::ASSET_CACHE_BUDGET_BYTES);
            root.asset_image_pending.clear();
            root.asset_image_failed.clear();
            root.asset_image_retries.clear();
            root.asset_image_retry_at.clear();
        }
        fn object_record(id: &str, url: &str) -> Record {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "ownerId": "U-Demo",
                "name": id,
                "recordType": "object",
                "thumbnailUri": url,
            }))
            .expect("record")
        }
        fn world_record(id: &str, url: &str) -> Record {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "ownerId": "U-Demo",
                "name": id,
                "recordType": "world",
                "thumbnailUri": url,
            }))
            .expect("world")
        }
        fn session_record(id: &str, url: &str) -> Session {
            serde_json::from_value(serde_json::json!({
                "sessionId": id,
                "name": id,
                "hostUserId": "U-host",
                "hostUsername": "Host",
                "hasEnded": false,
                "isValid": true,
                "thumbnailUrl": url,
            }))
            .expect("session")
        }

        // Discover cards and detail request Contain.
        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 900.0), Page::Discover, None);
        let discover_url = "https://example.invalid/discover.png".to_string();
        harness.app.discover_items = Arc::new(vec![DiscoverItem {
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            title: "Item".into(),
            thumbnail: Some(discover_url.clone()),
            ..Default::default()
        }]);
        harness.app.discover_selected = None;
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(discover_url.clone(), AssetVariant::Contain))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(discover_url.clone(), AssetVariant::Original))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(discover_url.clone(), AssetVariant::Cover))
        );

        // Inventory grid requests Contain; the record panel requests Original.
        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 900.0), Page::Inventory, None);
        let inv_url = "https://example.invalid/inventory.png".to_string();
        harness.app.inventory_records = Arc::new(vec![object_record("R-inv", &inv_url)]);
        harness.app.inventory_selected = None;
        harness.app.inventory_list_view = None;
        harness.app.inventory_revision = harness.app.inventory_revision.wrapping_add(1);
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(inv_url.clone(), AssetVariant::Contain))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(inv_url.clone(), AssetVariant::Original))
        );
        harness.app.inventory_selected = Some("R-inv".into());
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(inv_url.clone(), AssetVariant::Original))
        );

        // Worlds and session cards request Cover.
        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 900.0), Page::Worlds, None);
        let world_url = "https://example.invalid/world.png".to_string();
        harness.app.worlds = Arc::new(vec![world_record("R-world", &world_url)]);
        harness.app.world_category = WorldCategory::All;
        harness.app.selected_world = None;
        harness.app.selected_session = None;
        harness.app.world_preview_open = false;
        harness.frame();
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(world_url.clone(), AssetVariant::Cover))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(world_url.clone(), AssetVariant::Contain))
        );

        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 900.0), Page::Worlds, None);
        let session_url = "https://example.invalid/session.png".to_string();
        harness.app.world_category = WorldCategory::ActiveSessions;
        harness.app.sessions_list = vec![Arc::new(session_record("S-1", &session_url))];
        harness.app.selected_world = None;
        harness.app.selected_session = None;
        harness.app.world_preview_open = false;
        harness.app.visible_sessions_cache = None;
        harness.frame();
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(session_url.clone(), AssetVariant::Cover))
        );

        // Activity event cards request Cover.
        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 1600.0), Page::Activity, None);
        let event_url = "https://example.invalid/event.png".to_string();
        let event: CommunityEvent = serde_json::from_value(serde_json::json!({
            "id": "E-1",
            "name": "Party",
            "description": "Hello",
            "community_name": "Resonite",
            "session_image": event_url,
            "start_time": "2030-01-02T15:30:00Z",
            "end_time": "2030-01-02T17:00:00Z"
        }))
        .expect("event");
        harness.app.page = Page::Activity;
        harness.app.activity_tab = ActivityTab::Events;
        let cards = crate::views::activity::build_event_cards(
            &[event],
            harness.app.l10n.language(),
            format::local_offset_seconds(),
        );
        harness.app.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
            language: harness.app.l10n.language(),
            offset_seconds: format::local_offset_seconds(),
            cards: Arc::new(cards),
        });
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(event_url.clone(), AssetVariant::Cover))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(event_url.clone(), AssetVariant::Original))
        );

        // Chat object bubbles request Original.
        let (mut harness, _rt) =
            variant_harness(Setup::new().size(1280.0, 900.0), Page::Chats, None);
        let chat_url = "https://example.invalid/object.png".to_string();
        let body = serde_json::to_string(&object_record("R-chat", &chat_url)).unwrap();
        harness.app.selected_peer = Some("U-DemoMori".into());
        harness.app.detail_open = true;
        harness.app.thread_messages = Arc::new(ThreadMessages::new(vec![StoredMessage {
            id: "MSG-object".into(),
            sender_id: "U-DemoMori".into(),
            kind: "Object".into(),
            body,
            sent_at: Utc::now(),
            read_at: None,
            delivery: Delivery::Sent,
        }]));
        clear_assets(&mut harness.app);
        harness.frame();
        assert!(
            harness
                .app
                .asset_image_pending
                .contains(&(chat_url.clone(), AssetVariant::Original))
        );
        assert!(
            !harness
                .app
                .asset_image_pending
                .contains(&(chat_url.clone(), AssetVariant::Contain))
        );
    }

    #[test]
    fn ctrl_c_copies_selected_message_text() {
        let (mut harness, _rt) = demo_harness(Setup::new().size(1280.0, 1400.0), Page::Chats, None);
        harness.frame();
        // Focus the composer first, as after typing.
        let input = harness.get(Role::TextInput, "Write a message");
        harness.click_at(input.center());
        let label = harness
            .all(Role::Label)
            .into_iter()
            .find(|l| l.name().is_some_and(|n| n.contains("told you")))
            .expect("message label");
        let r = label.rect();
        let from = (r.x + 2.0, r.y + r.h / 2.0);
        let to = (r.x + r.w - 2.0, r.y + r.h / 2.0);
        harness.move_to(from);
        harness.press_at(from);
        harness.move_to(to);
        harness.release_at(to);
        let out = harness.shortcut(cpui::Shortcut::command('c'));
        assert_eq!(
            out.clipboard.as_deref(),
            Some("told you. two lamps and a bit of patience")
        );
    }

    #[test]
    fn hovering_a_message_shows_copy_action_outside_the_bubble() {
        let (mut harness, _rt) = demo_harness(Setup::new().size(1280.0, 1400.0), Page::Chats, None);
        harness.frame();
        let copy_label = harness.app.l10n.text("message-copy");
        assert!(harness.find(Role::Button, &copy_label).is_none());
        let body = "the light rig you showed me actually worked";
        harness.hover(Role::Label, body);
        let button = harness.get(Role::Button, &copy_label);
        let body_rect = harness.get(Role::Label, body).rect();
        let button_rect = button.rect();
        assert!(
            button_rect.x >= body_rect.x + body_rect.w,
            "action should sit outside the bubble"
        );
        // The bubble's 9px bottom padding puts the card bottom 9px below the
        // text label. The action's bottom must match it.
        let bubble_bottom = body_rect.y + body_rect.h + 9.0;
        assert!(
            (button_rect.y + button_rect.h - bubble_bottom).abs() <= 0.5,
            "action bottom {} should align with bubble bottom {bubble_bottom}",
            button_rect.y + button_rect.h
        );
        let out = harness.click_at(button.center());
        assert_eq!(out.clipboard.as_deref(), Some(body));
        harness.leave();
        assert!(harness.find(Role::Button, &copy_label).is_none());
    }

    fn object_message_harness(
        setup: Setup,
        title: &str,
        url: &str,
    ) -> (Harness<Root>, tokio::runtime::Runtime) {
        let (mut harness, runtime) = demo_harness(setup, Page::Chats, None);
        let record: Record = serde_json::from_value(serde_json::json!({
            "id": title,
            "ownerId": "U-Demo",
            "name": title,
            "recordType": "object",
            "thumbnailUri": url,
        }))
        .expect("record");
        let body = serde_json::to_string(&record).unwrap();
        harness.app.selected_peer = Some("U-DemoMori".into());
        harness.app.thread_messages = Arc::new(ThreadMessages::new(vec![StoredMessage {
            id: "MSG-image".into(),
            sender_id: "U-DemoMori".into(),
            kind: "Object".into(),
            body,
            sent_at: Utc::now(),
            read_at: None,
            delivery: Delivery::Sent,
        }]));
        harness.frame();
        (harness, runtime)
    }

    fn insert_test_bitmap(harness: &mut Harness<Root>, url: &str, width: u32, height: u32) {
        let bitmap =
            Bitmap::from_rgba(width, height, vec![255; (width * height * 4) as usize]).unwrap();
        harness.app.asset_cache.insert(
            url,
            crate::media::AssetVariantEntry {
                bitmap,
                dims: Some((width, height)),
                variant: AssetVariant::Original,
            },
        );
    }

    #[test]
    fn image_preview_zooms_pans_and_copies_the_image() {
        let url = "https://example.invalid/chat-image.png";
        let (mut harness, _rt) =
            object_message_harness(Setup::new().size(1280.0, 900.0), "R-image", url);
        insert_test_bitmap(&mut harness, url, 400, 300);
        harness.frame();
        let bubble_image = harness.get(Role::Image, "R-image");
        harness.click_at(bubble_image.center());
        assert!(harness.app.image_preview.is_some());

        let copy_label = harness.app.l10n.text("image-copy");
        let save_label = harness.app.l10n.text("image-save");
        let close_label = harness.app.l10n.text("window-close");
        let copy_button = harness.get(Role::Button, &copy_label);
        let copy_out = harness.click_at(copy_button.center());
        let clipboard_image = copy_out.clipboard_image.expect("clipboard image");
        assert_eq!(clipboard_image.size(), (400, 300));
        assert!(clipboard_image.png().starts_with(b"\x89PNG"));

        harness.scroll_at((640.0, 450.0), 0.0, -300.0);
        let zoom = harness
            .app
            .image_preview
            .as_ref()
            .expect("preview open")
            .zoom;
        assert!(zoom > 1.0);
        harness.press_at((640.0, 450.0));
        harness.move_to((690.0, 470.0));
        harness.release_at((690.0, 470.0));
        let pan = harness
            .app
            .image_preview
            .as_ref()
            .expect("preview open")
            .pan;
        assert!(
            pan.0 > 0.0 && pan.1 > 0.0,
            "dragging should pan, got {pan:?}"
        );

        harness.get(Role::Button, &copy_label);
        harness.get(Role::Button, &save_label);
        // Both the window control and the preview toolbar close button use
        // this label; the preview one sits below the title bar.
        assert!(
            harness
                .all(Role::Button)
                .iter()
                .any(|button| button.name() == Some(close_label.as_str())
                    && button.rect().y > 12.0)
        );
        harness.key(cpui::Key::Escape);
        assert!(harness.app.image_preview.is_none());
        assert!(harness.find(Role::Button, &copy_label).is_none());
    }

    #[test]
    fn image_preview_supports_keyboard_toolbar_and_pinch_zoom() {
        let url = "https://example.invalid/chat-zoom.png";
        let (mut harness, _rt) =
            object_message_harness(Setup::new().size(1280.0, 900.0), "R-zoom", url);
        insert_test_bitmap(&mut harness, url, 400, 300);
        harness.frame();
        let bubble_image = harness.get(Role::Image, "R-zoom");
        harness.click_at(bubble_image.center());
        assert!(harness.app.image_preview.is_some());
        harness.frame();

        let zoom_in = harness.app.l10n.text("image-zoom-in");
        let zoom_out = harness.app.l10n.text("image-zoom-out");
        let button = harness.get(Role::Button, &zoom_in);
        harness.click_at(button.center());
        let zoom = harness.app.image_preview.as_ref().unwrap().zoom;
        assert!(zoom > 1.0, "zoom in button should zoom, got {zoom}");

        harness.type_text("0");
        let preview = harness.app.image_preview.as_ref().unwrap();
        assert_eq!(preview.zoom, 1.0);
        assert_eq!(preview.pan, (0.0, 0.0));

        harness.type_text("=");
        assert!(harness.app.image_preview.as_ref().unwrap().zoom > 1.0);
        harness.type_text("0");
        harness.type_text("-");
        assert!(harness.app.image_preview.as_ref().unwrap().zoom < 1.0);

        harness.type_text("0");
        harness.type_text("+");
        assert!(harness.app.image_preview.as_ref().unwrap().zoom > 1.0);
        harness.type_text("0");
        let zoom_out_button = harness.get(Role::Button, &zoom_out);
        harness.click_at(zoom_out_button.center());
        assert!(harness.app.image_preview.as_ref().unwrap().zoom < 1.0);

        harness.type_text("0");
        harness.frame();
        harness.ctx.input.pinch = Some(cpui::Pinch {
            factor: 1.5,
            center: (640.0, 450.0),
        });
        harness.frame();
        let zoom = harness.app.image_preview.as_ref().unwrap().zoom;
        assert!(zoom > 1.0, "pinch should zoom, got {zoom}");

        harness.key(cpui::Key::Escape);
        assert!(harness.app.image_preview.is_none());
    }

    #[test]
    fn chat_avatars_show_hover_cards_with_username_and_presence() {
        let (mut harness, _rt) = demo_harness(Setup::new().size(1280.0, 900.0), Page::Chats, None);
        harness.frame();
        let avatar = harness
            .all(Role::Image)
            .into_iter()
            .find(|element| element.name() == Some("Mori"))
            .expect("Mori avatar");
        let named = |harness: &Harness<Root>, name: &str| {
            harness
                .all(Role::Label)
                .into_iter()
                .filter(|element| element.name() == Some(name))
                .count()
        };
        let before = named(&harness, "@mori");
        harness.move_to(avatar.center());
        harness.advance(Duration::from_millis(600));
        assert!(
            named(&harness, "@mori") > before,
            "hovering the avatar should show its username card"
        );
    }

    #[test]
    fn dropping_files_on_chats_attaches_supported_media_and_other_pages_ignore_them() {
        let dir = std::env::temp_dir().join(format!(
            "resonitex-drop-test-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let image_path = dir.join("drop.png");
        let text_path = dir.join("note.txt");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .save(&image_path)
            .unwrap();
        std::fs::write(&text_path, "hello").unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (mut harness, _rt) =
                demo_harness(Setup::new().size(1280.0, 900.0), Page::Chats, None);
            harness.frame();
            harness.ctx.input.file_hover = true;
            harness.frame();
            let hint = harness.app.l10n.text("chats-drop-hint");
            harness.get(Role::Label, &hint);
            harness.ctx.input.file_hover = false;
            harness.frame();

            harness.ctx.input.dropped = vec![text_path.clone()];
            harness.frame();
            assert!(harness.app.media_progress.is_none());

            let before = harness.app.thread_messages.messages.len();
            harness.ctx.input.dropped = vec![text_path.clone(), image_path.clone()];
            harness.frame();
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                harness.frame();
                if harness.app.media_progress.is_some()
                    || harness.app.thread_messages.messages.len() > before
                {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "dropped image was not attached"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            harness.app.media_progress = None;

            harness.app.page = Page::Inventory;
            harness.ctx.input.dropped = vec![image_path.clone()];
            harness.frame();
            assert!(harness.app.media_progress.is_none());
        }));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn image_preview_saves_png_to_configured_folder() {
        let url = "https://example.invalid/chat-save.png";
        let dir = std::env::temp_dir().join(format!(
            "resonitex-image-save-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (mut harness, _rt) =
                object_message_harness(Setup::new().size(1280.0, 900.0), "R-save", url);
            insert_test_bitmap(&mut harness, url, 12, 8);
            harness.app.prefs.image_save_dir = Some(dir.display().to_string());
            harness.frame();
            let bubble_image = harness.get(Role::Image, "R-save");
            harness.click_at(bubble_image.center());
            let save_label = harness.app.l10n.text("image-save");
            let save_button = harness.get(Role::Button, &save_label);
            harness.click_at(save_button.center());
            let first = dir.join("R-save.png");
            assert!(first.is_file(), "saved image missing: {}", first.display());
            let bytes = std::fs::read(&first).unwrap();
            assert!(bytes.starts_with(b"\x89PNG"));
            let decoded = image::open(&first).unwrap();
            assert_eq!(decoded.width(), 12);
            assert_eq!(decoded.height(), 8);
            let save_button = harness.get(Role::Button, &save_label);
            harness.click_at(save_button.center());
            assert!(dir.join("R-save 2.png").is_file());
        }));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn object_hover_action_downloads_instead_of_copying_message() {
        let url = "https://example.invalid/chat-item.png";
        let (mut harness, _rt) =
            object_message_harness(Setup::new().size(1280.0, 900.0), "R-item", url);
        insert_test_bitmap(&mut harness, url, 40, 30);
        harness.frame();
        let copy_label = harness.app.l10n.text("message-copy");
        let download_label = harness.app.l10n.text("inventory-download");
        assert!(harness.find(Role::Button, &copy_label).is_none());
        harness.hover(Role::Image, "R-item");
        let _download = harness.get(Role::Button, &download_label);
        assert!(
            harness.find(Role::Button, &copy_label).is_none(),
            "object cards keep their own copy action and offer download on hover"
        );
    }

    #[test]
    fn preview_original_reports_when_an_item_is_not_an_image() {
        let url = "https://example.invalid/chat-not-image.png";
        let (mut harness, _rt) =
            object_message_harness(Setup::new().size(1280.0, 900.0), "R-not-image", url);
        insert_test_bitmap(&mut harness, url, 40, 30);
        harness.frame();
        let bubble_image = harness.get(Role::Image, "R-not-image");
        harness.click_at(bubble_image.center());
        harness.frame();
        let original_label = harness.app.l10n.text("image-original");
        let button = harness.get(Role::Button, &original_label);
        harness.click_at(button.center());
        harness.frame();
        assert_eq!(
            harness.app.image_preview.as_ref().unwrap().original_state,
            OriginalImageState::NotImage
        );
        let not_image_label = harness.app.l10n.text("image-not-image");
        harness.get(Role::Label, &not_image_label);
    }

    #[test]
    fn preview_original_switches_to_the_unpacked_image_url() {
        let url = "https://example.invalid/chat-thumb.png";
        let (mut harness, _rt) =
            object_message_harness(Setup::new().size(1280.0, 900.0), "R-unpack", url);
        insert_test_bitmap(&mut harness, url, 40, 30);
        harness.frame();
        let bubble_image = harness.get(Role::Image, "R-unpack");
        harness.click_at(bubble_image.center());
        harness.frame();
        let original = "https://example.invalid/chat-original.png".to_string();
        {
            let preview = harness.app.image_preview.as_mut().expect("preview open");
            preview.original_state = OriginalImageState::Loading;
            preview.original_request = Some(7);
        }
        harness.app.on_ui_event(UiEvent::OriginalImageReady {
            request: 7,
            result: Ok(Some(original.clone())),
        });
        let preview = harness.app.image_preview.as_ref().expect("preview open");
        assert_eq!(preview.url, original);
        assert_eq!(preview.original_url.as_deref(), Some(original.as_str()));
        assert_eq!(preview.original_state, OriginalImageState::Ready);
    }

    #[test]
    fn data_settings_shows_image_save_folder() {
        let (mut harness, _rt) = demo_harness(
            Setup::new().size(1280.0, 900.0),
            Page::Settings,
            Some(SettingsTab::Data),
        );
        harness.frame();
        let label = harness.app.l10n.text("settings-image-save-path");
        let input = harness.get(Role::TextInput, &label);
        assert!(input.name() == Some(label.as_str()));
        let choose = harness.app.l10n.text("game-path-choose");
        harness.get(Role::Button, &choose);
        let open = harness.app.l10n.text("settings-image-open-folder");
        harness.get(Role::Button, &open);
    }

    #[test]
    fn inventory_details_table_sorts_by_clickable_headers() {
        fn inventory_record(id: &str, name: &str, kind: &str, size: u64, modified: &str) -> Record {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "ownerId": "U-Demo",
                "name": name,
                "recordType": kind,
                "lastModificationTime": modified,
                "tags": [format!("resonitex_file_size:{size}")],
            }))
            .expect("record")
        }

        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory, None);
        harness.app.inventory_selected = None;
        harness.app.inventory_view = InventoryView::Details;
        harness.app.inventory_search.clear();
        harness.app.inventory_sort = None;
        harness.app.inventory_list_view = None;
        harness.app.inventory_revision = harness.app.inventory_revision.wrapping_add(1);
        harness.app.inventory_records = Arc::new(vec![
            inventory_record(
                "R-folder-b",
                "Folder B",
                "directory",
                0,
                "2026-01-02T00:00:00Z",
            ),
            inventory_record(
                "R-folder-a",
                "Folder A",
                "directory",
                0,
                "2026-01-01T00:00:00Z",
            ),
            inventory_record("R-file-b", "Beta", "object", 200, "2026-01-03T00:00:00Z"),
            inventory_record("R-file-a", "Alpha", "object", 100, "2026-01-01T00:00:00Z"),
        ]);
        harness.frame();

        let name_label = harness.app.l10n.text("inventory-name");
        let type_label = harness.app.l10n.text("inventory-type");
        let modified_label = harness.app.l10n.text("inventory-modified");
        let size_label = harness.app.l10n.text("inventory-size");
        let headers = harness.all(Role::ColumnHeader);
        for label in [&name_label, &type_label, &modified_label, &size_label] {
            assert!(
                headers
                    .iter()
                    .any(|header| header.name() == Some(label.as_str())),
                "sortable column {label} must expose an accessible header name"
            );
        }

        let ids = |root: &mut Root| -> Vec<String> {
            let (order, _, _) = root.inventory_list_view();
            order
                .iter()
                .map(|&index| root.inventory_records[index].id.clone())
                .collect()
        };
        assert_eq!(
            ids(&mut harness.app),
            ["R-folder-a", "R-folder-b", "R-file-a", "R-file-b"],
            "default order keeps folders grouped first and names ascending"
        );

        harness.click(Role::ColumnHeader, &size_label);
        assert_eq!(
            harness.app.inventory_sort,
            Some(cpui::Sort::ascending(3)),
            "first header click sorts ascending"
        );
        assert_eq!(
            harness
                .get(Role::ColumnHeader, &size_label)
                .node
                .sort_direction(),
            Some(cpui::accesskit::SortDirection::Ascending)
        );
        assert_eq!(
            ids(&mut harness.app),
            ["R-folder-a", "R-folder-b", "R-file-a", "R-file-b"],
            "folders stay ahead of files while files sort by size ascending"
        );

        harness.click(Role::ColumnHeader, &size_label);
        assert_eq!(harness.app.inventory_sort, Some(cpui::Sort::descending(3)));
        assert_eq!(
            ids(&mut harness.app),
            ["R-folder-a", "R-folder-b", "R-file-b", "R-file-a"],
            "descending size sorts files largest first inside folder grouping"
        );

        harness.click(Role::ColumnHeader, &size_label);
        assert_eq!(harness.app.inventory_sort, None);
        assert_eq!(
            ids(&mut harness.app),
            ["R-folder-a", "R-folder-b", "R-file-a", "R-file-b"],
            "third header click returns to the default order"
        );

        harness.click(Role::ColumnHeader, &modified_label);
        assert_eq!(harness.app.inventory_sort, Some(cpui::Sort::ascending(2)));
        assert_eq!(
            ids(&mut harness.app),
            ["R-folder-a", "R-folder-b", "R-file-a", "R-file-b"],
            "modified ascending orders files oldest first"
        );
    }

    #[test]
    fn mods_uninstall_uses_popconfirm_and_only_acts_when_confirmed() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 760.0), Page::Mods, None);
        let version = semver::Version::new(1, 2, 3);
        let mut versions = std::collections::BTreeMap::new();
        versions.insert(
            version.clone(),
            resonite_mod::ModVersion {
                semver: version.clone(),
                ..Default::default()
            },
        );
        let rmod = resonite_mod::Mod {
            id: "test-mod".into(),
            name: "Test Mod".into(),
            versions,
            installed_version: Some(version),
            ..Default::default()
        };
        let id = rmod.id.clone();
        let mut map = resonite_mod::ModIndex::new();
        map.insert(id.clone(), rmod);
        harness.app.demo = false;
        harness.app.mods_map = map;
        harness.app.mods_loaded = true;
        harness.app.mods_loading = false;
        harness.app.mods_error = None;
        harness.app.mods_selected = None;
        harness.app.mods_view_cache = None;
        harness.app.mods_detail_cache = None;
        harness.app.mods_path_cache = None;
        harness.app.mods_revision = harness.app.mods_revision.wrapping_add(1);
        let missing = std::env::temp_dir().join(format!(
            "resonitex-popconfirm-missing-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        harness.app.prefs.mods_path = Some(missing.display().to_string());
        let uninstall = harness.app.l10n.text("mods-uninstall");
        let cancel = harness.app.l10n.text("common-cancel");
        let title = harness.app.l10n.text("mods-uninstall-confirm-title");
        let missing_error = harness.app.l10n.text("mods-path-missing");
        harness.frame();

        harness.click(Role::Button, &uninstall);
        harness.advance(std::time::Duration::from_millis(300));
        harness.get(Role::AlertDialog, &title);
        assert!(harness.app.mods_operations.is_empty());
        assert!(
            harness.app.banner.is_none(),
            "opening the confirmation must not start the uninstall"
        );

        harness.click(Role::Button, &cancel);
        harness.advance(std::time::Duration::from_millis(400));
        assert!(harness.find(Role::AlertDialog, &title).is_none());
        assert!(harness.app.mods_operations.is_empty());
        assert!(harness.app.banner.is_none());

        harness.click(Role::Button, &uninstall);
        harness.advance(std::time::Duration::from_millis(300));
        let dialog = harness.get(Role::AlertDialog, &title);
        let area = dialog.rect();
        let confirm = harness
            .all(Role::Button)
            .into_iter()
            .filter(|button| button.name() == Some(uninstall.as_str()))
            .find(|button| {
                let rect = button.rect();
                rect.x >= area.x
                    && rect.y >= area.y
                    && rect.x + rect.w <= area.x + area.w + 1.0
                    && rect.y + rect.h <= area.y + area.h + 1.0
            })
            .expect("popconfirm confirm button");
        harness.click_at(confirm.center());
        assert!(harness.find(Role::AlertDialog, &title).is_none());
        assert_eq!(
            harness
                .app
                .banner
                .as_ref()
                .map(|banner| banner.text.as_str()),
            Some(missing_error.as_str()),
            "confirming must reach uninstall_mod"
        );
    }

    #[test]
    fn contact_avatar_hover_card_names_person_and_status() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 800.0), Page::Contacts, None);
        harness.app.page_contact = None;
        harness.frame();
        assert!(harness.find(Role::Label, "@aster").is_none());
        let avatar = harness
            .all(Role::Image)
            .into_iter()
            .find(|image| image.name() == Some("Aster"))
            .expect("contact avatar is exposed as an image with the display name");
        harness.move_to(avatar.center());
        harness.advance(std::time::Duration::from_millis(600));
        harness.get(Role::Label, "@aster");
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        };
        (Root::demo(backend), runtime)
    }

    fn person(id: &str, note: &str) -> Person {
        let mut person = Person::placeholder(id);
        person.meta.note = note.to_string();
        person
    }

    fn seed_contacts(root: &mut Root) {
        root.people
            .insert("U-A".into(), Arc::new(person("U-A", "note A")));
        root.people
            .insert("U-B".into(), Arc::new(person("U-B", "note B")));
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
        root.people
            .insert("U-A".into(), Arc::new(person("U-A", "note A")));
        root.people
            .insert("U-B".into(), Arc::new(person("U-B", "note B")));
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
        root.people
            .insert("U-A".into(), Arc::new(person("U-A", "note A")));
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
            upload_id: None,
            path: "Inventory\\Other".into(),
            stage: UploadStage::Uploading,
            done: 2,
            total: 4,
        });
        assert_eq!(root.inventory_upload.as_ref().unwrap().done, 0);
        root.on_net(net::Event::InventoryFailed {
            upload_id: None,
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
            upload_id: None,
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
            upload_id: None,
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
            upload_id: None,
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
    fn worlds_pagination_replaces_page_and_requests_scroll_to_top() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Worlds;
        root.world_category = WorldCategory::Social;
        root.window_hidden = false;
        root.worlds_loading = false;
        root.worlds_has_more = true;
        root.worlds_offset = 60;
        let old = world("R-old", "U-o");
        root.worlds = Arc::new(vec![old.clone()]);
        root.selected_world = Some(Arc::new(old));
        root.worlds_scroll_to_top = false;
        let seq_before = root.worlds_seq;

        root.next_worlds_page();
        assert_eq!(root.worlds_seq, seq_before + 1);
        assert_eq!(root.worlds_pending_offset, Some(120));
        assert_eq!(
            root.worlds_offset, 60,
            "offset updates only when page arrives"
        );
        assert_eq!(
            root.worlds.len(),
            1,
            "previous page stays visible while loading"
        );
        assert!(
            root.selected_world.is_some(),
            "preview stays visible while loading"
        );
        assert!(root.worlds_loading);
        assert!(root.worlds_scroll_to_top);

        root.worlds_loading = true;
        let seq = root.worlds_seq;
        root.on_net(net::Event::Worlds {
            seq,
            records: vec![world("R-new", "U-o")],
            has_more_results: false,
            append: false,
        });
        assert_eq!(root.worlds_offset, 120);
        assert_eq!(root.worlds.len(), 1);
        assert_eq!(root.worlds[0].id, "R-new");
        assert_eq!(
            root.selected_world.as_ref().map(|world| world.id.as_str()),
            Some("R-new"),
            "new page selects its first preview"
        );
        assert!(!root.worlds_has_more);
        assert!(!root.worlds_loading);
        assert!(
            root.worlds_scroll_to_top,
            "scroll reset waits for loaded page"
        );

        root.previous_worlds_page();
        assert_eq!(root.worlds_pending_offset, Some(60));
        assert_eq!(root.worlds_offset, 120);
        assert_eq!(root.worlds.len(), 1);
        assert!(root.worlds_loading);
    }

    #[test]
    fn partial_hub_session_update_preserves_live_headless_metadata() {
        let (mut root, _runtime) = demo_root();
        let mut live = session("S-1", "U-o", "R-w");
        live.headless_host = true;
        live.active_users = 3;
        live.total_active_users = 3;
        live.max_users = 10;
        live.tags = vec!["amaster".into()];
        root.on_net(net::Event::Session(live));
        let partial: Session = serde_json::from_value(serde_json::json!({
            "sessionId": "S-1",
            "name": "Renamed",
            "hostUsername": "Host",
            "accessLevel": "Anyone"
        }))
        .expect("partial session");
        root.on_net(net::Event::Session(partial));
        assert_eq!(root.sessions_list.len(), 1);
        let merged = &root.sessions_list[0];
        assert!(
            merged.is_live(),
            "partial update must not invalidate live session"
        );
        assert!(
            merged.headless_host,
            "partial update must preserve headless flag"
        );
        assert_eq!(merged.name(), "Renamed");
        assert_eq!(merged.active_users, 3);
        assert_eq!(merged.max_users, 10);
        assert_eq!(merged.tags, vec!["amaster".to_string()]);

        // A full live update still refreshes counts to zero and metadata.
        let mut full = session("S-1", "U-o", "R-w");
        full.headless_host = true;
        full.name = Some("Full refresh".into());
        root.on_net(net::Event::Session(full));
        let refreshed = &root.sessions_list[0];
        assert!(refreshed.is_live());
        assert!(refreshed.headless_host);
        assert_eq!(refreshed.active_users, 0);
        assert_eq!(refreshed.name(), "Full refresh");

        // An explicit ended update is authoritative.
        let mut ended = session("S-1", "U-o", "R-w");
        ended.has_ended = true;
        root.on_net(net::Event::Session(ended));
        assert!(!root.sessions_list[0].is_live());
    }

    #[test]
    fn session_removed_on_session_list_reloads_instead_of_flickering() {
        let (mut root, _runtime) = demo_root();
        let mut live = session("S-1", "U-o", "R-w");
        live.headless_host = true;
        root.on_net(net::Event::Session(live));
        root.page = Page::Worlds;
        root.world_category = WorldCategory::HeadlessSessions;
        root.window_hidden = false;
        let seq_before = root.sessions_seq;
        root.on_net(net::Event::SessionRemoved("S-1".into()));
        assert_eq!(
            root.sessions_list.len(),
            1,
            "row stays visible until the authoritative session list arrives"
        );
        assert!(root.sessions_loading);
        assert_eq!(root.sessions_seq, seq_before + 1);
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
        let cards = crate::views::activity::build_event_cards(
            &[event],
            root.l10n.language(),
            format::local_offset_seconds(),
        );
        root.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
            language: root.l10n.language(),
            offset_seconds: format::local_offset_seconds(),
            cards: Arc::new(cards),
        });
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
        match thread.payload(0) {
            MessagePayload::Invite(Some(invite)) => {
                assert_eq!(invite.name.as_deref(), Some("Driftwood Station"));
                assert_eq!(invite.description.as_deref(), Some("A quiet platform"));
                assert_eq!(invite.meta, "@aster · 4/32 · Anyone");
                assert_eq!(invite.url.as_deref(), Some("lnl-nat://demo/session"));
            }
            other => panic!("expected parsed invite, got {other:?}"),
        }
        assert!(matches!(thread.payload(1), MessagePayload::Invite(None)));
        match thread.payload(2) {
            MessagePayload::Sound(Some(name)) => assert_eq!(name, "Voice memo"),
            other => panic!("expected parsed sound, got {other:?}"),
        }
        assert!(matches!(thread.payload(3), MessagePayload::Sound(None)));
        match thread.payload(4) {
            MessagePayload::Object(Some(payload)) => assert_eq!(payload.name, "Nox plush"),
            other => panic!("expected parsed object, got {other:?}"),
        }
        assert!(matches!(thread.payload(5), MessagePayload::Object(None)));
        assert!(matches!(thread.payload(6), MessagePayload::Other));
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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

    #[test]
    fn url_handler_events_update_state_and_report_result() {
        let (mut root, _runtime) = demo_root();
        root.url_handler.checking = true;
        root.on_ui_event(UiEvent::UrlHandlerStatus(Some(
            "resonite-protocol-handler.desktop".into(),
        )));
        assert!(!root.url_handler.checking);
        assert!(root.url_handler.checked);
        assert_eq!(
            root.url_handler.handler.as_deref(),
            Some("resonite-protocol-handler.desktop")
        );

        root.url_handler.registering = true;
        let before = root.banner_seq;
        root.on_ui_event(UiEvent::UrlHandlerRegistered {
            result: Err("boom".into()),
            status: None,
        });
        assert!(!root.url_handler.registering);
        assert!(root.url_handler.checked);
        assert_eq!(root.url_handler.handler, None);
        assert_eq!(root.banner_seq, before + 1);
        assert!(root.banner.as_ref().unwrap().text.contains("boom"));

        root.url_handler.registering = true;
        let before = root.banner_seq;
        root.on_ui_event(UiEvent::UrlHandlerRegistered {
            result: Ok(PathBuf::from("/tmp/resonite-protocol-handler.desktop")),
            status: Some("resonite-protocol-handler.desktop".into()),
        });
        assert!(!root.url_handler.registering);
        assert_eq!(
            root.url_handler.handler.as_deref(),
            Some("resonite-protocol-handler.desktop")
        );
        assert_eq!(root.banner_seq, before + 1);
        assert_eq!(root.banner.as_ref().unwrap().tone, BannerTone::Info);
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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

    fn asset_entry(variant: AssetVariant) -> crate::media::AssetVariantEntry {
        crate::media::AssetVariantEntry {
            bitmap: bitmap(),
            dims: Some((2, 2)),
            variant,
        }
    }

    fn insert_all_variants(root: &mut Root, url: &str) {
        for variant in [
            AssetVariant::Original,
            AssetVariant::Cover,
            AssetVariant::Contain,
        ] {
            root.asset_cache.insert(url, asset_entry(variant));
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
            insert_all_variants(&mut root, url);
        }
        root.reload_discover();
        for variant in [
            AssetVariant::Original,
            AssetVariant::Cover,
            AssetVariant::Contain,
        ] {
            assert!(!root.has_asset_image(&previous_url, variant));
            assert!(root.has_asset_image(&other_url, variant));
        }
        assert!(root.asset_image_dims(&previous_url).is_none());
        assert_eq!(root.asset_image_dims(&other_url), Some((2, 2)));
        assert!(!root.discover_items.is_empty());
    }

    #[test]
    fn stale_discover_asset_completions_are_dropped_and_cleared() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Discover;
        let current_url = "https://example.invalid/current.png".to_string();
        let stale_url = "https://example.invalid/stale.png".to_string();
        root.discover_items = Arc::new(vec![thumbnail_item("U-1", "R-1", &current_url)]);

        // Old generation results must not touch a newly-pending request.
        let old_generation = root.asset_generation.wrapping_sub(1);
        root.asset_image_pending
            .insert((current_url.clone(), AssetVariant::Original));
        root.asset_image_failed.insert(current_url.clone());
        root.asset_image_retries.insert(current_url.clone(), 1);
        root.on_ui_event(UiEvent::AssetImage {
            generation: old_generation,
            url: current_url.clone(),
            variant: AssetVariant::Original,
            entry: asset_entry(AssetVariant::Original),
        });
        assert!(
            root.asset_image_pending
                .contains(&(current_url.clone(), AssetVariant::Original))
        );
        assert!(root.asset_image_failed.contains(&current_url));
        assert!(!root.has_asset_image(&current_url, AssetVariant::Original));

        root.asset_image_pending
            .insert((stale_url.clone(), AssetVariant::Original));
        root.asset_image_retries.insert(stale_url.clone(), 2);
        root.asset_image_retry_at
            .insert(stale_url.clone(), Instant::now());
        root.asset_image_failed.insert(stale_url.clone());
        root.on_ui_event(UiEvent::AssetImage {
            generation: root.asset_generation,
            url: stale_url.clone(),
            variant: AssetVariant::Original,
            entry: asset_entry(AssetVariant::Original),
        });
        assert!(
            !root
                .asset_image_pending
                .contains(&(stale_url.clone(), AssetVariant::Original))
        );
        assert!(!root.asset_image_retries.contains_key(&stale_url));
        assert!(!root.asset_image_retry_at.contains_key(&stale_url));
        assert!(!root.asset_image_failed.contains(&stale_url));
        assert!(!root.has_asset_image(&stale_url, AssetVariant::Original));

        root.asset_image_pending
            .insert((current_url.clone(), AssetVariant::Original));
        root.asset_image_retries.insert(current_url.clone(), 1);
        root.asset_image_retry_at
            .insert(current_url.clone(), Instant::now());
        root.asset_image_failed.insert(current_url.clone());
        root.on_ui_event(UiEvent::AssetImage {
            generation: root.asset_generation,
            url: current_url.clone(),
            variant: AssetVariant::Original,
            entry: asset_entry(AssetVariant::Original),
        });
        assert!(
            !root
                .asset_image_pending
                .contains(&(current_url.clone(), AssetVariant::Original))
        );
        assert!(!root.asset_image_retries.contains_key(&current_url));
        assert!(!root.asset_image_retry_at.contains_key(&current_url));
        assert!(!root.asset_image_failed.contains(&current_url));
        assert!(root.has_asset_image(&current_url, AssetVariant::Original));
        assert_eq!(root.asset_image_dims(&current_url), Some((2, 2)));

        root.asset_image_pending
            .insert((stale_url.clone(), AssetVariant::Cover));
        root.on_ui_event(UiEvent::AssetImageFailed {
            generation: root.asset_generation,
            url: stale_url.clone(),
            variant: AssetVariant::Cover,
        });
        assert!(
            !root
                .asset_image_pending
                .contains(&(stale_url.clone(), AssetVariant::Cover))
        );
        assert!(!root.asset_image_retries.contains_key(&stale_url));
        assert!(!root.asset_image_retry_at.contains_key(&stale_url));

        root.window_hidden = true;
        root.asset_cache.remove_url(&current_url);
        root.asset_image_pending
            .insert((current_url.clone(), AssetVariant::Contain));
        root.asset_image_failed.insert(current_url.clone());
        root.asset_image_retries.insert(current_url.clone(), 1);
        root.asset_image_retry_at
            .insert(current_url.clone(), Instant::now());
        root.on_ui_event(UiEvent::AssetImage {
            generation: root.asset_generation,
            url: current_url.clone(),
            variant: AssetVariant::Contain,
            entry: asset_entry(AssetVariant::Contain),
        });
        assert!(
            !root
                .asset_image_pending
                .contains(&(current_url.clone(), AssetVariant::Contain))
        );
        assert!(!root.asset_image_failed.contains(&current_url));
        assert!(!root.asset_image_retries.contains_key(&current_url));
        assert!(!root.asset_image_retry_at.contains_key(&current_url));
        assert!(!root.has_asset_image(&current_url, AssetVariant::Original));
        assert!(!root.has_asset_image(&current_url, AssetVariant::Contain));
    }

    #[test]
    fn discover_results_are_dropped_off_page_hidden_and_never_prefetch() {
        let (mut root, _runtime) = demo_root();
        let url = "https://example.invalid/prefetch.png".to_string();
        let items = vec![thumbnail_item("U-1", "R-1", &url)];
        root.discover_seq = 7;
        let generation = root.data_generation;
        root.page = Page::Chats;
        root.discover_loading = true;
        root.on_ui_event(UiEvent::Discover {
            seq: 7,
            generation,
            result: Ok(items.clone()),
        });
        assert!(root.discover_items.is_empty());
        assert!(!root.discover_loading);
        assert!(root.asset_image_pending.is_empty());

        root.page = Page::Discover;
        root.discover_loading = true;
        root.on_ui_event(UiEvent::Discover {
            seq: 7,
            generation,
            result: Ok(items.clone()),
        });
        assert_eq!(root.discover_items.len(), 1);
        assert!(!root.discover_loading);
        assert!(
            root.asset_image_pending.is_empty(),
            "result handlers must not prefetch unseen thumbnails"
        );

        root.discover_items = Arc::new(Vec::new());
        root.discover_seq = 8;
        root.discover_loading = true;
        root.window_hidden = true;
        root.on_ui_event(UiEvent::Discover {
            seq: 8,
            generation,
            result: Ok(items.clone()),
        });
        assert!(root.discover_items.is_empty());
        assert!(!root.discover_loading);

        root.window_hidden = false;
        root.discover_seq = 9;
        root.discover_loading = true;
        root.on_ui_event(UiEvent::Discover {
            seq: 9,
            generation: generation.wrapping_sub(1),
            result: Ok(items.clone()),
        });
        assert!(
            root.discover_loading,
            "stale generation must not reset the newer request's loading flag"
        );
        assert!(root.discover_items.is_empty());
        root.on_ui_event(UiEvent::Discover {
            seq: 9,
            generation,
            result: Ok(items),
        });
        assert_eq!(root.discover_items.len(), 1);
        assert!(!root.discover_loading);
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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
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
    fn clipboard_image_attaches_through_media_pipeline() {
        let (mut root, _runtime) = demo_root();
        let bitmap = Bitmap::from_rgba(2, 2, vec![255; 16]).unwrap();
        let image = cpui::ClipboardImage::from_bitmap(&bitmap).expect("clipboard image");
        root.attach_clipboard_image("U-DemoMori".into(), image);
        assert!(root.media_progress.is_some());
        root.media_progress = None;
        let bitmap = Bitmap::from_rgba(2, 2, vec![255; 16]).unwrap();
        let image = cpui::ClipboardImage::from_bitmap(&bitmap).expect("clipboard image");
        root.attach_clipboard_image(String::new(), image);
        assert!(root.media_progress.is_none());
    }

    #[test]
    fn reset_data_clears_media_progress_and_pending() {
        let (mut root, _runtime) = demo_root();
        root.set_media_progress_for("MSG-1", progress().unwrap());
        root.media_pending.insert(
            "MSG-1".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        root.reset_data();
        assert!(root.media_progress.is_none());
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress_by_id.is_empty());
    }

    #[test]
    fn timeout_for_pending_media_clears_progress_without_store() {
        let (mut root, _runtime) = demo_root();
        root.store = None;
        root.set_media_progress_for("MSG-1", progress().unwrap());
        root.media_pending.insert(
            "MSG-1".into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-1".into()));
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress.is_none());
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
        root.set_media_progress_for(id, progress().unwrap());
        root.media_pending.insert(
            id.into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_ui_event(UiEvent::MediaTimeout(id.into()));
        assert!(root.media_pending.is_empty());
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
        root.set_media_progress_for("MSG-new", progress().unwrap());
        root.media_pending.insert(
            "MSG-new".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-old".into()));
        assert!(root.media_pending.contains_key("MSG-new"));
        assert!(root.media_progress.is_some());
    }

    #[test]
    fn renewed_deadline_suppresses_stale_timeout() {
        let (mut root, _runtime) = demo_root();
        root.set_media_progress_for("MSG-1", progress().unwrap());
        root.media_pending.insert(
            "MSG-1".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-1".into()));
        assert!(root.media_pending.contains_key("MSG-1"));
        assert!(root.media_progress.is_some());
    }

    #[test]
    fn media_progress_renews_the_active_deadline() {
        let (mut root, _runtime) = demo_root();
        root.media_pending.insert(
            "MSG-1".into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_net(net::Event::MediaProgress {
            id: "MSG-1".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        });
        assert!(
            root.media_pending
                .get("MSG-1")
                .is_some_and(|deadline| *deadline > std::time::Instant::now())
        );
        assert!(root.media_progress.is_some());
    }

    #[test]
    fn inventory_link_failure_clears_inventory_loading() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Inventory;
        root.inventory_loading = true;
        root.inventory_error = None;
        root.on_net(net::Event::InventoryFailed {
            upload_id: None,
            path: "R-123".into(),
            error: ApiError::Local("link loop".into()),
        });
        assert!(!root.inventory_loading);
        assert_eq!(root.inventory_error.as_deref(), Some("link loop"));
        assert!(root.inventory_upload.is_none());
    }
}

#[cfg(test)]
mod feature_state_tests {
    use super::*;
    use crate::views::palette::PaletteAction;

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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root.me_id = "U-me".into();
        (root, runtime)
    }

    fn sample_world(id: &str, name: &str) -> Record {
        Record {
            id: id.into(),
            owner_id: Some("U-owner".into()),
            name: name.into(),
            record_type: Some("world".into()),
            ..Default::default()
        }
    }

    #[test]
    fn composer_drafts_persist_and_clear_in_the_store() {
        let (mut root, _runtime) = demo_root();
        root.selected_peer = Some("U-peer".into());
        root.composer = "unfinished".into();
        root.sync_composer_draft();
        root.composer_drafts.clear();
        root.load_composer_drafts();
        assert_eq!(
            root.composer_drafts.get("U-peer").map(String::as_str),
            Some("unfinished")
        );

        root.composer = "hello".into();
        root.send_current();
        assert!(root.composer.is_empty());
        assert!(!root.composer_drafts.contains_key("U-peer"));
        let stored = root.store.as_ref().unwrap().drafts();
        assert!(!stored.contains_key("U-peer"));
    }

    #[test]
    fn reply_quote_body_uses_rich_text_without_sender_name() {
        let body = crate::state::reply_quote_body("a <b> snippet", "hello");
        assert!(body.starts_with("<color=mid.cyan>"));
        assert!(body.contains("<color=neutrals.midlight>"));
        assert!(!body.contains('#'));
        assert_eq!(crate::ui::rtf::plain_text(&body), "▎ a <b> snippet\nhello");
    }

    #[test]
    fn update_found_notifies_even_when_window_is_focused() {
        let (mut root, _runtime) = demo_root();
        root.demo = false;
        root.window_active = true;
        root.prefs.notifications.enabled = true;
        root.prefs.notifications.only_when_unfocused = true;
        root.handle_ui_event(UiEvent::UpdateCheck(Ok(Some(crate::update::UpdateInfo {
            version: "v9.9.9".into(),
            url: "https://example.invalid/release".into(),
        }))));
        assert_eq!(
            root.update
                .available
                .as_ref()
                .map(|update| update.version.as_str()),
            Some("v9.9.9")
        );
        {
            let notifications = root.background.notifications.lock().unwrap();
            assert_eq!(notifications.len(), 1);
            assert!(notifications[0].body.contains("v9.9.9"));
        }

        root.prefs.notifications.enabled = false;
        root.handle_ui_event(UiEvent::UpdateCheck(Ok(Some(crate::update::UpdateInfo {
            version: "v9.9.9".into(),
            url: "https://example.invalid/release".into(),
        }))));
        root.prefs.notifications.enabled = true;
        root.handle_ui_event(UiEvent::UpdateCheck(Ok(None)));
        assert_eq!(root.background.notifications.lock().unwrap().len(), 1);
    }

    #[test]
    fn world_favorites_and_recents_update_the_store_and_lists() {
        let (mut root, _runtime) = demo_root();
        root.demo = false;
        let world = sample_world("R-1", "Cozy Home");
        assert!(!root.is_world_favorite("R-1"));
        root.toggle_world_favorite(&world);
        assert!(root.is_world_favorite("R-1"));
        assert_eq!(root.world_favorites.len(), 1);
        assert!(root.store.as_ref().unwrap().world_favorite("R-1"));

        root.record_world_view(&world);
        assert_eq!(root.world_recents[0].id, "R-1");
        assert_eq!(root.store.as_ref().unwrap().world_recents().len(), 1);

        root.toggle_world_favorite(&world);
        assert!(!root.is_world_favorite("R-1"));
        assert!(root.world_favorites.is_empty());
        assert!(!root.store.as_ref().unwrap().world_favorite("R-1"));

        root.world_category = WorldCategory::Favorites;
        root.world_search = "cozy".into();
        assert!(root.world_favorites.is_empty());
        root.toggle_world_favorite(&world);
        root.refresh_local_worlds();
        assert_eq!(root.worlds.len(), 1);
        root.world_search = "missing".into();
        root.refresh_local_worlds();
        assert!(root.worlds.is_empty());
    }

    #[test]
    fn conversation_search_matches_cached_message_bodies() {
        let (mut root, _runtime) = demo_root();
        let at = Utc::now();
        let store = root.store.as_ref().unwrap();
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "the OLD Lamp is hidden here",
            "MSG-old",
            at - chrono::Duration::minutes(5),
            Delivery::Sent,
        );
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "newest message",
            "MSG-new",
            at,
            Delivery::Sent,
        );
        root.refresh_threads();
        root.chat_search = "lamp".into();
        let rows = root.filtered_threads();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].peer_id, "U-peer");
        assert!(rows[0].preview.to_lowercase().contains("lamp"));
        root.chat_search = "newest".into();
        assert_eq!(root.filtered_threads().len(), 1);
        root.chat_search = "missing".into();
        assert!(root.filtered_threads().is_empty());
    }

    #[test]
    fn chat_search_opens_only_with_an_open_conversation() {
        let (mut root, _runtime) = demo_root();
        root.page = Page::Chats;
        root.selected_peer = None;
        root.open_chat_search();
        assert!(!root.chat_search_open);
        root.selected_peer = Some("U-peer".into());
        root.open_chat_search();
        assert!(root.chat_search_open);
        assert!(root.chat_search_focus);
        root.chat_search_query = "hi".into();
        root.chat_search_matches = vec![2];
        root.chat_search_index = 0;
        root.close_chat_search();
        assert!(!root.chat_search_open);
        assert!(root.chat_search_query.is_empty());
        assert!(root.chat_search_matches.is_empty());
    }

    #[test]
    fn palette_entries_match_pages_settings_and_favorites() {
        let (mut root, _runtime) = demo_root();
        let world = sample_world("R-fav", "Moonlit Garden");
        root.toggle_world_favorite(&world);

        root.palette_query = "moonlit".into();
        let entries = root.palette_entries();
        assert!(entries.iter().any(|entry| entry.title == "Moonlit Garden"));

        root.palette_query = "worlds".into();
        let entries = root.palette_entries();
        let page_entry = entries
            .iter()
            .position(|entry| matches!(entry.action, PaletteAction::Page(Page::Worlds)))
            .expect("worlds page entry");
        root.run_palette_action(&entries[page_entry]);
        assert_eq!(root.page, Page::Worlds);

        root.palette_query = "game".into();
        let entries = root.palette_entries();
        let tab_entry = entries
            .iter()
            .position(|entry| matches!(entry.action, PaletteAction::SettingsTab(SettingsTab::Game)))
            .expect("game settings entry");
        root.run_palette_action(&entries[tab_entry]);
        assert_eq!(root.page, Page::Settings);
        assert_eq!(root.settings_tab, SettingsTab::Game);
    }

    #[test]
    fn add_account_mode_can_be_entered_and_cancelled_without_identity() {
        let (mut root, _runtime) = demo_root();
        root.demo = false;
        root.screen = Screen::Main;
        root.username_input = "someone".into();
        root.begin_add_account();
        assert!(root.adding_account);
        assert_eq!(root.screen, Screen::Login);
        assert!(root.username_input.is_empty());
        // With no saved active account left in prefs, cancelling just stays
        // on the login screen.
        let mut prefs = Prefs::for_demo();
        prefs.auth = None;
        root.prefs = prefs;
        root.cancel_add_account();
        assert!(!root.adding_account);
        assert_eq!(root.screen, Screen::Login);
    }
}

#[cfg(test)]
mod ram_background_tests;

#[cfg(test)]
mod optimization_tests {
    use super::*;
    use std::sync::atomic::Ordering as AtomicOrdering;

    fn runtime_multi() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    fn runtime_quiet() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn root_with(runtime: &tokio::runtime::Runtime) -> Root {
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
            session_cache: test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root
    }

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = runtime_multi();
        let root = root_with(&runtime);
        (root, runtime)
    }

    fn quiet_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = runtime_quiet();
        let root = root_with(&runtime);
        (root, runtime)
    }

    fn user(id: &str, username: &str) -> User {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "username": username,
        }))
        .expect("user")
    }

    fn contact(
        id: &str,
        username: &str,
        display_name: &str,
        status: &str,
        accepted: bool,
        icon: Option<&str>,
    ) -> Contact {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": "U-Demo",
            "contactUsername": username,
            "contactStatus": status,
            "isAccepted": accepted,
            "profile": {
                "displayName": display_name,
                "iconUrl": icon,
            },
        }))
        .expect("contact")
    }

    fn status(user_id: &str, online: &str, salt: &str, hashes: &[&str], current: i32) -> Status {
        serde_json::from_value(serde_json::json!({
            "userId": user_id,
            "onlineStatus": online,
            "sessionType": "GraphicalClient",
            "hashSalt": salt,
            "currentSessionIndex": current,
            "sessions": hashes
                .iter()
                .map(|hash| serde_json::json!({ "sessionHash": hash }))
                .collect::<Vec<_>>(),
        }))
        .expect("status")
    }

    fn status_at(user_id: &str, online: &str, at: &str) -> Status {
        let mut status = status(user_id, online, "", &[], -1);
        status.last_status_change = Some(
            DateTime::parse_from_rfc3339(at)
                .expect("timestamp")
                .with_timezone(&Utc),
        );
        status
    }

    fn session(id: &str, host: &str, name: &str) -> Session {
        serde_json::from_value(serde_json::json!({
            "sessionId": id,
            "name": name,
            "hostUserId": host,
            "hostUsername": host,
            "hasEnded": false,
            "isValid": true,
        }))
        .expect("session")
    }

    fn world(id: &str, owner: &str) -> Record {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": owner,
            "name": id,
            "recordType": "world",
        }))
        .expect("world")
    }

    fn message(
        id: &str,
        sender: &str,
        recipient: &str,
        kind: &str,
        content: serde_json::Value,
        at: DateTime<Utc>,
        read: Option<DateTime<Utc>>,
    ) -> Message {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "senderId": sender,
            "recipientId": recipient,
            "messageType": kind,
            "content": content,
            "sendTime": at.to_rfc3339(),
            "readTime": read.map(|time| time.to_rfc3339()),
        }))
        .expect("message")
    }

    fn bitmap() -> Bitmap {
        Bitmap::from_rgba(2, 2, vec![128; 16]).unwrap()
    }

    fn asset_entry(variant: AssetVariant) -> crate::media::AssetVariantEntry {
        crate::media::AssetVariantEntry {
            bitmap: bitmap(),
            dims: Some((2, 2)),
            variant,
        }
    }

    #[test]
    fn reset_data_clears_account_state_and_bumps_generation() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        let gen_before = root.data_generation;
        root.me = Some(user("U-Demo", "you"));
        root.profile_tagline = "tagline".into();
        root.profile_bio = "bio".into();
        root.profile_saving = true;
        root.profile_requested.insert("U-A".into());
        root.profile_worlds = vec![ProfileWorldLink::from_record(world("R-1", "U-Demo"))];
        root.profile_worlds_for = Some("U-A".into());
        root.profile_worlds_loading = true;
        root.profile_worlds_error = Some("worlds failed".into());
        let worlds_seq = root.profile_worlds_seq;
        root.composer_drafts.insert("U-A".into(), "draft".into());
        root.composer = "hello".into();
        root.add_results = vec![user("U-A", "a")];
        root.add_search = "a".into();
        root.add_busy = true;
        let add_seq = root.add_seq;
        root.page = Page::Contacts;
        root.page_contact = Some("U-A".into());
        root.note_editing = true;
        root.note_edit_peer = Some("U-A".into());
        root.note_input = "note".into();
        root.tag_input = "tag".into();
        root.folder_input = "folder".into();
        root.delete_confirm = "DELETE".into();
        root.dialog = Dialog::NewFolder;
        root.dialog_shown = Some("new-folder");
        root.file_dialog_request = Some(FileDialogRequest::ModsPath);
        root.file_dialog_active = Some(FileDialogRequest::ModsPath);
        root.set_media_progress_for(
            "MSG-1",
            MediaProgressView {
                stage: UploadStage::Reading,
                done: 0,
                total: 1,
            },
        );
        root.media_pending.insert(
            "MSG-1".into(),
            std::time::Instant::now() + Duration::from_secs(30),
        );
        root.voice_pending = Some(3);
        root.voice_peer = Some("U-A".into());
        root.threads_dirty = true;
        root.activity_dirty = true;
        root.activity_view_cache = Some(ActivityViewCache {
            filter: ActivityFilter::All,
            language: Language::En,
            revision: 0,
            offset_seconds: 0,
            indices: Arc::new(Vec::new()),
            localized: Arc::new(Vec::new()),
            feed: Arc::new(Vec::new()),
        });
        root.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
            language: Language::En,
            offset_seconds: 0,
            cards: Arc::new(Vec::new()),
        });
        root.contact_view_key = Some(("q".into(), 0, 0));
        root.contact_view_unread = Arc::new(HashMap::from([("U-A".into(), 2)]));
        root.visible_sessions_cache = Some(VisibleSessionsCache {
            category: WorldCategory::All,
            search: "q".into(),
            filters: SessionFilters::default(),
            sessions_revision: 1,
            contacts_revision: 1,
            sessions: Arc::new(Vec::new()),
        });
        root.world_session_counts = Some((1, HashMap::new()));
        root.world_sessions_cache = Some(WorldSessionsCache {
            owner: "U-Demo".into(),
            world_id: "R-1".into(),
            revision: 1,
            sessions: Arc::new(Vec::new()),
        });
        root.presence_session_cache.insert(
            "U-A".into(),
            PresenceSessionCacheEntry {
                revision: 0,
                hash_salt: "salt".into(),
                expected_hash: "hash".into(),
                session: None,
            },
        );
        root.contacts = vec![Arc::new(contact("U-A", "a", "A", "Accepted", true, None))];
        root.people
            .insert("U-A".into(), Arc::new(Person::placeholder("U-A")));
        root.contacts_revision = 7;
        root.audio.request = 5;
        let audio_seq = root.audio_request_seq;
        root.prefs.appearance = Some("dark".into());
        root.prefs.theme = Some("flexoki".into());
        let applied_theme = (Some("dark".into()), None, Some("flexoki".into()));
        root.applied_theme_key = Some(applied_theme.clone());

        root.reset_data();

        assert_eq!(root.data_generation, gen_before.wrapping_add(1));
        assert_eq!(root.me_id, me);
        assert!(root.me.is_none());
        assert!(root.profile_tagline.is_empty());
        assert!(root.profile_bio.is_empty());
        assert!(!root.profile_saving);
        assert!(root.profile_requested.is_empty());
        assert!(root.profile_worlds.is_empty());
        assert!(root.profile_worlds_for.is_none());
        assert!(!root.profile_worlds_loading);
        assert!(root.profile_worlds_error.is_none());
        assert_eq!(root.profile_worlds_seq, worlds_seq.wrapping_add(1));
        assert!(root.composer_drafts.is_empty());
        assert!(root.composer.is_empty());
        assert!(root.add_results.is_empty());
        assert!(root.add_search.is_empty());
        assert!(!root.add_busy);
        assert_eq!(root.add_seq, add_seq.wrapping_add(1));
        assert!(root.page_contact.is_none());
        assert!(!root.note_editing);
        assert!(root.note_edit_peer.is_none());
        assert!(root.note_input.is_empty());
        assert!(root.tag_input.is_empty());
        assert!(root.folder_input.is_empty());
        assert!(root.delete_confirm.is_empty());
        assert!(matches!(root.dialog, Dialog::None));
        assert!(root.dialog_shown.is_none());
        assert!(root.file_dialog_request.is_none());
        assert!(root.file_dialog_active.is_none());
        assert!(root.media_progress.is_none());
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress_by_id.is_empty());
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());
        assert!(!root.threads_dirty);
        assert!(!root.activity_dirty);
        assert!(root.activity_view_cache.is_none());
        assert!(root.community_events_cache.is_none());
        assert!(root.contact_view_key.is_none());
        assert!(root.contact_view_unread.is_empty());
        assert!(root.visible_sessions_cache.is_none());
        assert!(root.world_session_counts.is_none());
        assert!(root.world_sessions_cache.is_none());
        assert!(root.presence_session_cache.is_empty());
        assert!(root.contacts.is_empty());
        assert!(root.people.is_empty());
        assert_eq!(root.contacts_revision, 8);
        assert_eq!(root.audio.request, 0);
        assert_eq!(root.audio_request_seq, audio_seq.wrapping_add(1));
        assert_eq!(
            root.audio_latest.load(AtomicOrdering::Relaxed),
            root.audio_request_seq
        );
        assert_eq!(root.prefs.appearance.as_deref(), Some("dark"));
        assert_eq!(root.prefs.theme.as_deref(), Some("flexoki"));
        assert_eq!(root.applied_theme_key, Some(applied_theme));
    }

    #[test]
    fn logged_out_clears_account_identity_and_bumps_generation() {
        let (mut root, _runtime) = quiet_root();
        root.prefs.set_auth("U-user", "token", "user");
        assert!(root.prefs.resolved_auth().is_some());
        root.me_id = "U-user".into();
        let generation = root.data_generation;
        root.on_net(net::Event::LoggedOut);
        assert!(root.me_id.is_empty());
        assert!(root.store.is_none());
        assert!(root.prefs.resolved_auth().is_none());
        assert_eq!(root.screen, Screen::Login);
        assert!(matches!(root.conn, ConnState::Offline));
        assert_eq!(root.data_generation, generation.wrapping_add(1));
    }

    #[test]
    fn stale_generation_events_are_dropped() {
        let (mut root, _runtime) = quiet_root();
        let old_gen = root.data_generation;
        let current_gen = old_gen.wrapping_add(1);
        root.data_generation = current_gen;
        let old_asset_gen = root.asset_generation;
        let current_asset_gen = old_asset_gen.wrapping_add(1);
        root.asset_generation = current_asset_gen;
        let old_avatar_gen = root.avatar_generation;
        let current_avatar_gen = old_avatar_gen.wrapping_add(1);
        root.avatar_generation = current_avatar_gen;
        let bitmap = bitmap();
        let entry = asset_entry(AssetVariant::Original);

        let avatar_url = "https://example.invalid/stale.png";
        root.avatar_pending
            .insert("U-stale".into(), avatar_url.into());
        root.on_ui_event(UiEvent::Avatar {
            generation: old_avatar_gen,
            user_id: "U-stale".into(),
            url: avatar_url.into(),
            image: Some(bitmap.clone()),
        });
        assert!(root.avatars.is_empty());
        assert!(root.avatar_pending.contains_key("U-stale"));
        root.on_ui_event(UiEvent::Avatar {
            generation: current_avatar_gen,
            user_id: "U-stale".into(),
            url: avatar_url.into(),
            image: Some(bitmap),
        });
        assert!(root.avatars.matches("U-stale", avatar_url));
        assert!(!root.avatar_pending.contains_key("U-stale"));

        let url = "https://example.invalid/stale-asset.png".to_string();
        let key = (url.clone(), AssetVariant::Original);
        root.asset_image_pending.insert(key.clone());
        root.asset_image_retries.insert(url.clone(), 1);
        root.on_ui_event(UiEvent::AssetImage {
            generation: old_asset_gen,
            url: url.clone(),
            variant: AssetVariant::Original,
            entry: entry.clone(),
        });
        assert!(root.asset_cache.is_empty());
        assert!(root.asset_image_pending.contains(&key));
        assert_eq!(root.asset_image_retries.get(&url), Some(&1));
        root.on_ui_event(UiEvent::AssetImage {
            generation: current_asset_gen,
            url: url.clone(),
            variant: AssetVariant::Original,
            entry,
        });
        assert!(root.has_asset_image(&url, AssetVariant::Original));
        assert!(!root.asset_image_pending.contains(&key));

        let failed_url = "https://example.invalid/stale-failed.png".to_string();
        let failed_key = (failed_url.clone(), AssetVariant::Cover);
        root.asset_image_pending.insert(failed_key.clone());
        root.on_ui_event(UiEvent::AssetImageFailed {
            generation: old_asset_gen,
            url: failed_url.clone(),
            variant: AssetVariant::Cover,
        });
        assert!(root.asset_image_pending.contains(&failed_key));
        assert!(!root.asset_image_retries.contains_key(&failed_url));
        assert!(!root.asset_image_retry_at.contains_key(&failed_url));

        root.selected_peer = Some("U-peer".into());
        root.media_progress = None;
        root.on_ui_event(UiEvent::MediaReady {
            generation: old_gen,
            peer_id: "U-peer".into(),
            filename: "attachment.txt".into(),
            mime: "text/plain".into(),
            data: vec![1, 2, 3],
            duration_ms: None,
            source_path: None,
        });
        assert!(root.media_progress.is_none());
        assert_eq!(root.store.as_ref().unwrap().message_count(), 0);

        root.media_progress = Some(MediaProgressView {
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        root.banner = None;
        root.on_ui_event(UiEvent::MediaPrepared {
            generation: old_gen,
            peer_id: "U-peer".into(),
            id: "MSG-stale".into(),
            at: Utc::now(),
            task_id: None,
            result: Err("stale failure".into()),
        });
        assert!(root.media_progress.is_some());
        assert!(root.banner.is_none());
        assert_eq!(root.store.as_ref().unwrap().message_count(), 0);

        let voice_token = root.voice_seq;
        root.on_ui_event(UiEvent::VoiceClip {
            generation: old_gen,
            token: voice_token,
            peer_id: "U-peer".into(),
            result: Err(crate::voice::VoiceError::TooLong),
        });
        assert!(root.banner.is_none());
        root.on_ui_event(UiEvent::VoiceClip {
            generation: current_gen,
            token: voice_token,
            peer_id: "U-peer".into(),
            result: Err(crate::voice::VoiceError::TooLong),
        });
        assert_eq!(
            root.banner.as_ref().map(|banner| banner.text.as_str()),
            Some(root.l10n.text("media-too-large").as_str())
        );

        root.loaded_once = false;
        root.contacts.clear();
        let user_id = root.me_id.clone();
        let snapshot = |generation| CachedSnapshot {
            generation,
            user_id: user_id.clone(),
            contacts: vec![contact(
                "U-cached", "cached", "Cached", "Accepted", true, None,
            )],
            events: Vec::new(),
            meta: HashMap::new(),
            threads: Vec::new(),
        };
        root.on_ui_event(UiEvent::CachedLoaded(snapshot(old_gen)));
        assert!(root.contacts.is_empty());
        root.on_ui_event(UiEvent::CachedLoaded(snapshot(current_gen)));
        assert_eq!(root.contacts.len(), 1);
        assert_eq!(root.contacts[0].id, "U-cached");
    }

    #[test]
    fn voice_pending_tokens_and_cancel_and_captured_peer() {
        let (mut root, _runtime) = quiet_root();
        root.selected_peer = None;
        root.toggle_voice();
        assert_eq!(root.voice_seq, 0);
        assert!(root.voice_pending.is_none());

        root.selected_peer = Some("U-peer".into());
        root.voice_seq = 4;
        root.voice_pending = Some(4);
        root.toggle_voice();
        assert_eq!(root.voice_pending, Some(4));
        assert_eq!(root.voice_seq, 4);

        root.banner = None;
        root.data_generation = root.data_generation.wrapping_add(1);
        let current_gen = root.data_generation;
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: current_gen,
            token: 3,
            peer_id: "U-peer".into(),
            result: Err("stale token".into()),
        });
        assert_eq!(root.voice_pending, Some(4));
        assert!(root.banner.is_none());
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: current_gen.wrapping_sub(1),
            token: 4,
            peer_id: "U-peer".into(),
            result: Err("stale generation".into()),
        });
        assert_eq!(root.voice_pending, Some(4));
        assert!(root.banner.is_none());
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: current_gen,
            token: 4,
            peer_id: "U-peer".into(),
            result: Err("microphone failed".into()),
        });
        assert!(root.voice_pending.is_none());
        assert!(root.banner.is_some());

        root.banner = None;
        root.voice_pending = Some(7);
        root.voice_peer = Some("U-peer".into());
        root.cancel_voice();
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());

        let (mut root, _runtime) = demo_root();
        root.selected_peer = Some("U-other".into());
        root.media_progress = None;
        root.on_ui_event(UiEvent::VoiceClip {
            generation: root.data_generation.wrapping_sub(1),
            token: root.voice_seq,
            peer_id: "U-captured".into(),
            result: Ok((vec![1, 2, 3, 4], 42)),
        });
        assert!(root.media_progress.is_none());
        root.on_ui_event(UiEvent::VoiceClip {
            generation: root.data_generation,
            token: root.voice_seq,
            peer_id: "U-captured".into(),
            result: Ok((vec![1, 2, 3, 4], 42)),
        });
        assert!(root.media_progress.is_some());
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            if root
                .store
                .as_ref()
                .is_some_and(|store| !store.messages_between("U-captured", 10).is_empty())
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "voice clip was not prepared"
            );
            root.drain_ui_events(None);
            std::thread::sleep(Duration::from_millis(2));
        }
        root.drain_ui_events(None);
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .messages_between("U-other", 10)
                .is_empty()
        );
        let messages = root
            .store
            .as_ref()
            .unwrap()
            .messages_between("U-captured", 10);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].kind, "Sound");
        assert!(
            root.threads
                .iter()
                .any(|thread| thread.peer_id == "U-captured")
        );
    }

    #[test]
    fn patch_open_thread_updates_in_order_and_caps() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        root.selected_peer = Some("U-peer".into());
        let base = Utc::now() - chrono::Duration::seconds(10);
        root.store.as_ref().unwrap().insert_outgoing_kind(
            &me,
            "U-peer",
            "pending body",
            "MSG-opt",
            base,
            Delivery::Pending,
            "Text",
        );
        root.reload_thread();
        assert_eq!(root.thread_messages.messages.len(), 1);
        assert_eq!(root.thread_messages.messages[0].delivery, Delivery::Pending);

        let echo = message(
            "MSG-opt",
            &me,
            "U-peer",
            "Text",
            serde_json::json!("sent body"),
            base,
            Some(base + chrono::Duration::seconds(1)),
        );
        root.on_net(net::Event::Sent(echo));
        let patched = &root.thread_messages.messages[0];
        assert_eq!(patched.id, "MSG-opt");
        assert_eq!(patched.body, "sent body");
        assert_eq!(patched.delivery, Delivery::Sent);
        assert_eq!(patched.read_at, Some(base + chrono::Duration::seconds(1)));
        assert_eq!(root.thread_messages.payloads.len(), 1);

        let invite = serde_json::json!({
            "name": "Driftwood Station",
            "hostUsername": "aster",
            "activeUsers": 2,
            "maxUsers": 8,
        })
        .to_string();
        let incoming = message(
            "MSG-invite",
            "U-peer",
            &me,
            "SessionInvite",
            serde_json::json!(invite),
            base + chrono::Duration::seconds(2),
            None,
        );
        root.on_net(net::Event::Incoming(incoming));
        assert_eq!(root.thread_messages.messages.len(), 2);
        assert_eq!(root.thread_messages.payloads.len(), 2);
        assert_eq!(root.thread_messages.messages[0].id, "MSG-opt");
        assert_eq!(root.thread_messages.messages[1].id, "MSG-invite");
        assert!(matches!(
            root.thread_messages.payload(1),
            MessagePayload::Invite(Some(payload)) if payload.name.as_deref() == Some("Driftwood Station")
        ));

        root.selected_peer = Some("U-other".into());
        let other = message(
            "MSG-other",
            "U-peer",
            &me,
            "Text",
            serde_json::json!("not selected"),
            base + chrono::Duration::seconds(3),
            None,
        );
        root.on_net(net::Event::Incoming(other));
        assert_eq!(root.thread_messages.messages.len(), 2);

        // Exercise ordering, payload alignment, and cap in ThreadMessages.
        let mut thread = ThreadMessages::new(
            (0..600)
                .map(|index| StoredMessage {
                    id: format!("m-{index}"),
                    sender_id: "U-peer".into(),
                    kind: "Text".into(),
                    body: format!("body {index}"),
                    sent_at: base + chrono::Duration::milliseconds(index),
                    read_at: None,
                    delivery: Delivery::Sent,
                })
                .collect(),
        );
        let mut updated = thread
            .messages
            .iter()
            .find(|message| message.id == "m-300")
            .unwrap()
            .clone();
        updated.kind = "Sound".into();
        updated.body = "{".into();
        updated.delivery = Delivery::Sent;
        thread.upsert(updated);
        let index = thread
            .messages
            .iter()
            .position(|message| message.id == "m-300")
            .unwrap();
        assert!(matches!(thread.payload(index), MessagePayload::Sound(None)));
        let newest = StoredMessage {
            id: "m-new".into(),
            sender_id: "U-peer".into(),
            kind: "Text".into(),
            body: "newest".into(),
            sent_at: base + chrono::Duration::seconds(1),
            read_at: None,
            delivery: Delivery::Sent,
        };
        thread.upsert(newest);
        assert_eq!(thread.messages.len(), MESSAGE_LIMIT as usize);
        assert_eq!(thread.payloads.len(), MESSAGE_LIMIT as usize);
        assert_eq!(thread.messages.first().unwrap().id, "m-1");
        assert_eq!(thread.messages.last().unwrap().id, "m-new");
        let middle = StoredMessage {
            id: "m-middle".into(),
            sender_id: "U-peer".into(),
            kind: "Text".into(),
            body: "middle".into(),
            sent_at: base + chrono::Duration::milliseconds(2) + chrono::Duration::microseconds(500),
            read_at: None,
            delivery: Delivery::Sent,
        };
        thread.upsert(middle);
        assert_eq!(thread.messages.len(), MESSAGE_LIMIT as usize);
        assert_eq!(thread.payloads.len(), MESSAGE_LIMIT as usize);
        assert!(
            thread
                .messages
                .windows(2)
                .all(|pair| pair[0].sent_at <= pair[1].sent_at)
        );
        let middle_index = thread
            .messages
            .iter()
            .position(|message| message.id == "m-middle")
            .unwrap();
        assert!(matches!(
            thread.payload(middle_index),
            MessagePayload::Other
        ));
        assert_eq!(thread.messages.first().unwrap().id, "m-2");
    }

    #[test]
    fn coalesced_thread_refresh_and_read_reload() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        let at = Utc::now();
        let first = message(
            "m1",
            &me,
            "U-peer",
            "Text",
            serde_json::json!("one"),
            at,
            None,
        );
        let second = message(
            "m2",
            &me,
            "U-peer",
            "Text",
            serde_json::json!("two"),
            at + chrono::Duration::seconds(1),
            None,
        );
        root.selected_peer = Some("U-peer".into());
        root.reload_thread();
        let threads_before = root.threads_revision;
        let activity_before = root.activity_revision;
        root.ui_tx
            .send_blocking(UiEvent::Net(net::Event::Sent(first)))
            .unwrap();
        root.ui_tx
            .send_blocking(UiEvent::Net(net::Event::Sent(second)))
            .unwrap();
        root.drain_ui_events(None);
        assert_eq!(root.threads_revision, threads_before + 1);
        assert_eq!(root.activity_revision, activity_before);
        assert!(!root.threads_dirty);
        assert_eq!(root.thread_messages.messages.len(), 2);
        assert_eq!(root.thread_messages.messages[0].id, "m1");
        assert_eq!(root.thread_messages.messages[1].id, "m2");
        assert_eq!(root.thread_messages.payloads.len(), 2);
        assert_eq!(root.threads.len(), 1);
        assert_eq!(root.threads[0].peer_id, "U-peer");

        let unread = message(
            "m3",
            "U-peer",
            &me,
            "Text",
            serde_json::json!("unread"),
            at + chrono::Duration::seconds(2),
            None,
        );
        root.store
            .as_ref()
            .unwrap()
            .upsert_messages(&me, std::slice::from_ref(&unread));
        root.reload_thread();
        assert_eq!(root.thread_messages.messages.len(), 3);
        assert!(
            root.thread_messages
                .messages
                .iter()
                .find(|message| message.id == "m3")
                .unwrap()
                .read_at
                .is_none()
        );
        let threads_before_read = root.threads_revision;
        root.on_net(net::Event::Read {
            ids: vec!["m3".into()],
            recipient: "U-other".into(),
        });
        assert!(
            root.thread_messages
                .messages
                .iter()
                .find(|message| message.id == "m3")
                .unwrap()
                .read_at
                .is_some()
        );
        assert_eq!(root.threads_revision, threads_before_read + 1);
        assert_eq!(root.threads[0].unread, 0);
    }

    #[test]
    fn coalesced_activity_logging_bumps_revision_once() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.on_net(net::Event::Contacts(vec![contact(
            "U-friend", "friend", "Friend", "Accepted", true, None,
        )]));
        root.on_net(net::Event::Status(status(
            "U-friend",
            "Online",
            "",
            &[],
            -1,
        )));
        assert!(root.events.is_empty());
        let activity_before = root.activity_revision;
        let people_before = root.people_revision;
        root.ui_tx
            .send_blocking(UiEvent::Net(net::Event::Status(status(
                "U-friend",
                "Offline",
                "",
                &[],
                -1,
            ))))
            .unwrap();
        root.ui_tx
            .send_blocking(UiEvent::Net(net::Event::Status(status(
                "U-friend",
                "Online",
                "",
                &[],
                -1,
            ))))
            .unwrap();
        root.drain_ui_events(None);
        assert_eq!(root.events.len(), 2);
        assert_eq!(root.activity_revision, activity_before + 1);
        assert!(!root.activity_dirty);
        assert!(root.people_revision > people_before);
        assert_eq!(root.events[0].i18n_key.as_deref(), Some("event-online"));
        assert_eq!(root.events[1].i18n_key.as_deref(), Some("event-offline"));
    }

    #[test]
    fn contact_updated_is_incremental_and_snapshot_clears_removed_contacts() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        let store = root.store.as_ref().unwrap();
        store
            .set_meta_fields("U-A", Some("note A"), Some(&["tag a".into()]), Some(true))
            .unwrap();
        store
            .set_meta_fields("U-B", Some("note B"), Some(&["tag b".into()]), Some(false))
            .unwrap();
        let a_old = contact("U-A", "a", "A old", "Requested", true, None);
        let b_old = contact("U-B", "b", "B", "Accepted", true, None);
        root.on_net(net::Event::Contacts(vec![a_old, b_old]));
        let registered = Utc::now() - chrono::Duration::days(5);
        root.on_net(net::Event::Status(status("U-A", "Online", "", &[], -1)));
        root.on_net(net::Event::Status(status("U-B", "Online", "", &[], -1)));
        Arc::make_mut(root.people.get_mut("U-A").unwrap()).registered_at = Some(registered);
        Arc::make_mut(root.people.get_mut("U-B").unwrap()).registered_at = Some(registered);
        root.ensure_person("U-C");
        let b_before = root.people["U-B"].clone();
        let c_before = root.people["U-C"].clone();
        root.avatar_pending.clear();
        assert_eq!(root.people["U-A"].meta.note, "note A");
        assert!(root.people["U-A"].meta.pinned);
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .is_some_and(|p| p.online)
        );

        let rev_before = root.people_revision;
        let contacts_rev_before = root.contacts_revision;
        let a_new = contact(
            "U-A",
            "a",
            "A new",
            "Accepted",
            true,
            Some("resdb:///aaaa.png"),
        );
        root.on_net(net::Event::ContactUpdated(a_new));
        let a = &root.people["U-A"];
        assert_eq!(a.display_name, "A new");
        assert_eq!(a.meta.note, "note A");
        assert_eq!(a.meta.tags, vec!["tag a".to_string()]);
        assert!(a.meta.pinned);
        assert_eq!(a.registered_at, Some(registered));
        assert!(a.presence.as_ref().is_some_and(|p| p.online));
        assert_eq!(
            a.contact.as_ref().unwrap().contact_status,
            ContactStatus::Accepted
        );
        assert!(root.people_revision > rev_before);
        assert_eq!(root.contacts_revision, contacts_rev_before + 1);
        assert!(
            root.avatar_pending.is_empty(),
            "contact updates must not prefetch avatars off-screen"
        );
        assert_eq!(root.events.len(), 1);
        assert_eq!(
            root.events[0].i18n_key.as_deref(),
            Some("event-contact-accepted-incoming")
        );
        let b_after = &root.people["U-B"];
        assert_eq!(b_after.display_name, b_before.display_name);
        assert_eq!(b_after.registered_at, b_before.registered_at);
        assert_eq!(b_after.meta.note, "note B");
        assert_eq!(b_after.meta.tags, b_before.meta.tags);
        assert!(b_after.presence.as_ref().is_some_and(|p| p.online));
        let c_after = &root.people["U-C"];
        assert_eq!(c_after.display_name, c_before.display_name);
        assert!(c_after.contact.is_none());

        root.store
            .as_ref()
            .unwrap()
            .set_meta_fields("U-D", Some("note D"), Some(&["tag d".into()]), Some(false))
            .unwrap();
        let mut d = contact("U-D", "d", "D", "Accepted", true, None);
        d.user_status = Some(status("U-D", "Online", "", &[], -1));
        let events_before = root.events.len();
        root.on_net(net::Event::ContactUpdated(d));
        assert_eq!(root.events.len(), events_before);
        let d_person = &root.people["U-D"];
        assert_eq!(d_person.meta.note, "note D");
        assert_eq!(d_person.meta.tags, vec!["tag d".to_string()]);
        assert!(d_person.presence.as_ref().is_some_and(|p| p.online));

        let keep = contact(
            "U-A",
            "a",
            "A new",
            "Accepted",
            true,
            Some("resdb:///aaaa.png"),
        );
        // Keep U-B active (selected chat peer) so its placeholder name and
        // metadata survive; inactive non-contact placeholders are pruned.
        root.selected_peer = Some("U-B".into());
        root.on_net(net::Event::Contacts(vec![keep]));
        assert_eq!(root.contacts.len(), 1);
        let b_after_snapshot = root.people.get("U-B").expect("active placeholder kept");
        assert!(b_after_snapshot.contact.is_none());
        assert!(!b_after_snapshot.is_friend());
        assert_eq!(b_after_snapshot.display_name, b_before.display_name);
        assert_eq!(b_after_snapshot.meta.note, "note B");
        assert_eq!(b_after_snapshot.registered_at, b_before.registered_at);
        // Statuses and presence cache retain only contacts and the account.
        assert!(b_after_snapshot.presence.is_none());
        assert!(!root.statuses.contains_key("U-B"));
        assert!(!root.presence_session_cache.contains_key("U-B"));
        assert!(!root.people.contains_key("U-D"));
        assert!(!root.people.contains_key("U-C"));
        assert!(!root.statuses.contains_key("U-D"));
        assert!(root.people["U-A"].is_friend());
    }

    #[test]
    fn contact_snapshots_repair_stale_presence_after_reconnect() {
        let (mut root, _runtime) = quiet_root();
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        // Live status seen before the hub connection dropped.
        root.on_net(net::Event::Status(status_at(
            "U-A",
            "Online",
            "2026-12-25T10:00:00Z",
        )));
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .is_some_and(|p| p.online)
        );

        // Reconnect: `InitializeContacts` / `ContactAddedOrUpdated` carries a
        // newer snapshot than anything received while disconnected.
        let mut snapshot = contact("U-A", "a", "A", "Accepted", true, None);
        snapshot.user_status = Some(status_at("U-A", "Offline", "2026-12-25T10:05:00Z"));
        root.on_net(net::Event::ContactUpdated(snapshot));
        assert!(
            !root.people["U-A"]
                .presence
                .as_ref()
                .expect("presence")
                .online,
            "a newer contact snapshot must repair stale presence"
        );

        // A delayed older snapshot must not flip the repaired status back.
        let mut older = contact("U-A", "a", "A", "Accepted", true, None);
        older.user_status = Some(status_at("U-A", "Online", "2026-12-25T10:00:00Z"));
        root.on_net(net::Event::ContactUpdated(older));
        assert!(
            !root.people["U-A"]
                .presence
                .as_ref()
                .expect("presence")
                .online
        );
    }

    #[test]
    fn full_contacts_refresh_replaces_stale_user_status_snapshot() {
        let (mut root, _runtime) = quiet_root();
        let mut cached = contact("U-A", "a", "A", "Accepted", true, None);
        cached.user_status = Some(status("U-A", "Online", "", &[], -1));
        root.on_net(net::Event::Contacts(vec![cached]));
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .is_some_and(|p| p.online)
        );

        let mut fresh = contact("U-A", "a", "A", "Accepted", true, None);
        fresh.user_status = Some(status("U-A", "Offline", "", &[], -1));
        root.on_net(net::Event::Contacts(vec![fresh]));
        assert!(
            !root.people["U-A"]
                .presence
                .as_ref()
                .expect("presence")
                .online,
            "a full contacts refresh must not preserve a stale status"
        );
    }

    #[test]
    fn presence_keeps_known_session_when_the_session_list_is_suspended() {
        let (mut root, _runtime) = quiet_root();
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        let salt = "salt";
        let hash = session_hash("S-1", salt);
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash],
            0,
        )));
        root.on_net(net::Event::Session(session("S-1", "U-A", "World")));

        root.window_hidden = true;
        root.suspend_session();
        assert!(root.sessions.is_empty());

        // A status refresh arriving while the session list is gone keeps the
        // resolved session because the hash still identifies the same session.
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash],
            0,
        )));
        let presence = root.people["U-A"].presence.as_ref().unwrap();
        assert_eq!(
            presence.session.as_ref().expect("carried session").name(),
            "World"
        );

        // Moving to another session does not carry the old session over.
        let other = session_hash("S-2", salt);
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&other],
            0,
        )));
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .is_none()
        );
    }

    #[test]
    fn status_transitions_refresh_in_memory_last_seen() {
        let (mut root, _runtime) = quiet_root();
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        root.on_net(net::Event::Status(status("U-A", "Online", "", &[], -1)));
        let first_seen = root.people["U-A"].meta.last_seen_online;
        assert!(first_seen.is_some());

        std::thread::sleep(std::time::Duration::from_millis(2));
        root.on_net(net::Event::Status(status("U-A", "Offline", "", &[], -1)));
        let offline_seen = root.people["U-A"].meta.last_seen_online;
        assert!(offline_seen > first_seen);
        assert_eq!(
            offline_seen.map(|at| at.timestamp_millis()),
            root.store
                .as_ref()
                .unwrap()
                .contact_meta("U-A")
                .last_seen_online
                .map(|at| at.timestamp_millis())
        );
    }

    #[test]
    fn visible_sessions_cache_tracks_contact_revision() {
        let (mut root, _runtime) = quiet_root();
        root.contacts = vec![Arc::new(contact(
            "U-friend", "friend", "Friend", "Accepted", true, None,
        ))];
        root.rebuild_people();
        root.contacts_revision = root.contacts_revision.wrapping_add(1);
        let mut hosted = session("S-1", "U-friend", "Hosted");
        hosted.host_user_id = Some("U-friend".into());
        root.sessions_list = vec![Arc::new(hosted)];
        root.world_category = WorldCategory::FriendSessions;
        assert_eq!(root.visible_sessions().len(), 1);
        root.on_net(net::Event::ContactUpdated(contact(
            "U-friend", "friend", "Friend", "None", false, None,
        )));
        assert_eq!(root.visible_sessions().len(), 0);
    }

    #[test]
    fn presence_cache_and_status_transitions_are_incremental() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.on_net(net::Event::Contacts(vec![
            contact("U-A", "a", "A", "Accepted", true, None),
            contact("U-B", "b", "B", "Accepted", true, None),
        ]));
        let salt = "salt";
        let hash_a = session_hash("S-1", salt);
        let hash_b = session_hash("S-2", salt);
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash_a],
            0,
        )));
        root.on_net(net::Event::Status(status(
            "U-B",
            "Online",
            salt,
            &[&hash_b],
            0,
        )));
        let old_seen = Utc::now() - chrono::Duration::hours(1);
        root.store
            .as_ref()
            .unwrap()
            .touch_seen_online("U-A", old_seen);

        root.on_net(net::Event::Session(session("S-1", "U-A", "One")));
        root.on_net(net::Event::Session(session("S-2", "U-B", "Two")));
        assert_eq!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .name(),
            "One"
        );
        let resolved = root.resolve_presence("U-A").unwrap();
        assert_eq!(resolved.session.unwrap().name(), "One");
        assert!(root.presence_session_cache.contains_key("U-A"));
        let cached_len = root.presence_session_cache.len();
        let resolved = root.resolve_presence("U-A").unwrap();
        assert_eq!(resolved.session.unwrap().name(), "One");
        assert_eq!(root.presence_session_cache.len(), cached_len);

        Arc::make_mut(root.sessions.get_mut("S-2").unwrap()).name = Some("Two map".into());
        if let Some(name) = root
            .people
            .get_mut("U-B")
            .and_then(|person| Arc::make_mut(person).presence.as_mut())
            .and_then(|presence| presence.session.as_mut())
            .and_then(|session| Arc::make_mut(session).name.as_mut())
        {
            *name = "Two before".into();
        }
        let rev = root.people_revision;
        root.on_net(net::Event::Session(session("S-1", "U-A", "One renamed")));
        assert_eq!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .name(),
            "One renamed"
        );
        assert_eq!(
            root.people["U-B"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .name(),
            "Two before"
        );
        assert!(root.people_revision > rev);

        let rev = root.people_revision;
        root.on_net(net::Event::SessionRemoved("S-missing".into()));
        assert_eq!(root.people_revision, rev);

        root.on_net(net::Event::SessionRemoved("S-1".into()));
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .is_none()
        );
        assert_eq!(root.people_revision, rev.wrapping_add(1));
        assert_eq!(
            root.people["U-B"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .name(),
            "Two before"
        );

        let seen = root
            .store
            .as_ref()
            .unwrap()
            .contact_meta("U-A")
            .last_seen_online;
        assert_eq!(
            seen.map(|time| time.timestamp_millis()),
            Some(old_seen.timestamp_millis())
        );
        let rev = root.people_revision;
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash_a],
            0,
        )));
        assert_eq!(
            root.store
                .as_ref()
                .unwrap()
                .contact_meta("U-A")
                .last_seen_online
                .map(|time| time.timestamp_millis()),
            Some(old_seen.timestamp_millis())
        );
        assert_eq!(root.people_revision, rev);

        let events_before = root.events.len();
        let rev = root.people_revision;
        root.on_net(net::Event::Status(status(
            "U-A",
            "Offline",
            salt,
            &[&hash_a],
            0,
        )));
        let offline_seen = root
            .store
            .as_ref()
            .unwrap()
            .contact_meta("U-A")
            .last_seen_online
            .unwrap();
        assert!(offline_seen > old_seen);
        assert!(root.people_revision > rev);
        assert_eq!(root.events.len(), events_before + 1);
        assert_eq!(root.events[0].i18n_key.as_deref(), Some("event-offline"));

        let rev = root.people_revision;
        root.on_net(net::Event::Status(status(
            "U-A",
            "Offline",
            salt,
            &[&hash_a],
            0,
        )));
        assert_eq!(
            root.store
                .as_ref()
                .unwrap()
                .contact_meta("U-A")
                .last_seen_online,
            Some(offline_seen)
        );
        assert_eq!(root.people_revision, rev);

        root.ensure_person("U-Non");
        root.on_net(net::Event::Status(status("U-Non", "Online", "", &[], -1)));
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .contact_meta("U-Non")
                .last_seen_online
                .is_none()
        );
        root.on_net(net::Event::Status(status(
            "U-B",
            "Online",
            salt,
            &[&hash_b],
            0,
        )));
        assert_eq!(
            root.people["U-B"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .as_ref()
                .unwrap()
                .name(),
            "Two map"
        );

        std::thread::sleep(std::time::Duration::from_millis(2));
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash_a],
            0,
        )));
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .contact_meta("U-A")
                .last_seen_online
                .unwrap()
                > offline_seen
        );
    }

    #[test]
    fn session_open_activity_is_logged_once_across_cache_clears_and_updates() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        let live: Session = serde_json::from_value(serde_json::json!({
            "sessionId": "S-1",
            "name": "World",
            "hostUserId": "U-A",
            "hostUsername": "a",
            "hasEnded": false,
            "isValid": true,
            "sessionUsers": [{ "userId": "U-A", "username": "a" }],
        }))
        .expect("session");
        let count = |root: &Root, key: &str| {
            root.store
                .as_ref()
                .unwrap()
                .events(200)
                .into_iter()
                .filter(|event| event.i18n_key.as_deref() == Some(key))
                .count()
        };

        root.on_net(net::Event::Session(live.clone()));
        assert_eq!(count(&root, "event-session-opened"), 1);

        let mut update = live.clone();
        update.active_users = 2;
        root.on_net(net::Event::Session(update));
        root.on_net(net::Event::Session(live.clone()));
        assert_eq!(count(&root, "event-session-opened"), 1);

        // Leaving Worlds (or suspending the window) clears the page caches,
        // including `sessions_list`; a repeated hub update must not look new.
        root.clear_worlds_caches();
        root.on_net(net::Event::Session(live.clone()));
        assert_eq!(count(&root, "event-session-opened"), 1);

        // A transient RemoveSession followed by another live update must not
        // duplicate either the ending or the opening.
        root.on_net(net::Event::SessionRemoved("S-1".into()));
        assert_eq!(count(&root, "event-session-ended"), 1);
        root.on_net(net::Event::Session(live.clone()));
        root.on_net(net::Event::SessionRemoved("S-1".into()));
        assert_eq!(count(&root, "event-session-opened"), 1);
        assert_eq!(count(&root, "event-session-ended"), 1);

        // A partial first update without session users must not consume the
        // one-time opening before the friend list arrives.
        let mut partial = live.clone();
        partial.session_id = Some("S-2".into());
        partial.session_users.clear();
        root.on_net(net::Event::Session(partial));
        assert_eq!(count(&root, "event-session-opened"), 1);
        let mut full = live.clone();
        full.session_id = Some("S-2".into());
        root.on_net(net::Event::Session(full));
        assert_eq!(count(&root, "event-session-opened"), 2);

        // Clearing in-memory dedupe (as on app restart) must not duplicate an
        // opening that is already recorded in the persisted activity store.
        root.opened_session_ids.clear();
        root.on_net(net::Event::Session(live));
        assert_eq!(count(&root, "event-session-opened"), 2);
    }

    #[test]
    fn session_removed_on_sessions_page_logs_ending_and_clears_presence() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        let salt = "salt";
        let hash = session_hash("S-1", salt);
        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash],
            0,
        )));
        let live: Session = serde_json::from_value(serde_json::json!({
            "sessionId": "S-1",
            "name": "World",
            "hostUserId": "U-A",
            "hostUsername": "a",
            "hasEnded": false,
            "isValid": true,
            "sessionUsers": [{ "userId": "U-A", "username": "a" }],
        }))
        .expect("session");
        root.on_net(net::Event::Session(live));
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .is_some()
        );

        // On Worlds -> Sessions, the list row waits for `/sessions` to confirm
        // removal, but the ending activity and presence still apply at once.
        root.page = Page::Worlds;
        root.world_category = WorldCategory::ActiveSessions;
        root.window_hidden = false;
        root.on_net(net::Event::SessionRemoved("S-1".into()));
        let ended = root
            .store
            .as_ref()
            .unwrap()
            .events(200)
            .into_iter()
            .filter(|event| event.i18n_key.as_deref() == Some("event-session-ended"))
            .count();
        assert_eq!(ended, 1);
        assert!(
            root.people["U-A"]
                .presence
                .as_ref()
                .unwrap()
                .session
                .is_none()
        );
        assert!(!root.sessions.contains_key("S-1"));
        assert!(
            root.sessions_list
                .iter()
                .any(|session| session.session_id.as_deref() == Some("S-1")),
            "the list row is reconciled against /sessions instead of flickering"
        );
    }

    #[test]
    fn repeated_status_updates_do_not_repeat_session_presence_activity() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.on_net(net::Event::Contacts(vec![contact(
            "U-A", "a", "A", "Accepted", true, None,
        )]));
        let salt = "salt";
        let hash = session_hash("S-1", salt);

        root.on_net(net::Event::Status(status(
            "U-A",
            "Online",
            salt,
            &[&hash],
            0,
        )));
        root.on_net(net::Event::Session(session("S-1", "U-A", "World")));

        // Hub status refreshes may temporarily omit session metadata; the
        // following full refresh must not log the same session move again.
        for _ in 0..3 {
            root.on_net(net::Event::Status(status("U-A", "Online", salt, &[], 0)));
            root.on_net(net::Event::Status(status(
                "U-A",
                "Online",
                salt,
                &[&hash],
                0,
            )));
        }
        let session_events = root
            .store
            .as_ref()
            .unwrap()
            .events(200)
            .into_iter()
            .filter(|event| event.i18n_key.as_deref() == Some("event-session"))
            .count();
        assert_eq!(session_events, 0);
    }

    #[test]
    fn cached_snapshot_merges_events_without_duplicates_and_truncates() {
        let (mut root, _runtime) = quiet_root();
        let user_id = root.me_id.clone();
        let generation = root.data_generation;
        let base = Utc::now() - chrono::Duration::seconds(100);
        let row = |id: i64, seconds: i64| EventRow {
            id,
            at: base + chrono::Duration::seconds(seconds),
            kind: "presence".into(),
            user_id: Some("U-A".into()),
            detail: format!("detail {id}"),
            i18n_key: None,
            i18n_args: None,
        };
        root.loaded_once = true;
        root.events = vec![row(2, 2), row(1, 1)];
        let revision = root.activity_revision;
        root.apply_cached_snapshot(CachedSnapshot {
            generation,
            user_id: user_id.clone(),
            contacts: Vec::new(),
            events: vec![row(1, 1), row(3, 3), row(2, 2)],
            meta: HashMap::new(),
            threads: Vec::new(),
        });
        assert_eq!(
            root.events.iter().map(|event| event.id).collect::<Vec<_>>(),
            vec![3, 2, 1]
        );
        assert_eq!(root.activity_revision, revision + 1);
        assert!(!root.activity_dirty);

        root.apply_cached_snapshot(CachedSnapshot {
            generation: generation.wrapping_sub(1),
            user_id: user_id.clone(),
            contacts: Vec::new(),
            events: vec![row(4, 4)],
            meta: HashMap::new(),
            threads: Vec::new(),
        });
        assert_eq!(
            root.events.iter().map(|event| event.id).collect::<Vec<_>>(),
            vec![3, 2, 1]
        );

        let mut many: Vec<EventRow> = (0..205).map(|index| row(1000 + index, index)).collect();
        many.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
        root.events = many;
        root.apply_cached_snapshot(CachedSnapshot {
            generation,
            user_id,
            contacts: Vec::new(),
            events: vec![row(2000, 2000)],
            meta: HashMap::new(),
            threads: Vec::new(),
        });
        assert_eq!(root.events.len(), 200);
        assert_eq!(root.events[0].id, 2000);
    }

    #[test]
    fn in_memory_log_event_inserts_and_caps_without_reloading() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        let base = Utc::now() - chrono::Duration::days(1);
        let mut old: Vec<EventRow> = (0..200)
            .map(|index| EventRow {
                id: 1000 + index,
                at: base + chrono::Duration::milliseconds(index),
                kind: "presence".into(),
                user_id: None,
                detail: "old".into(),
                i18n_key: None,
                i18n_args: None,
            })
            .collect();
        old.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
        root.events = old;
        let name = "A".to_string();
        root.log_event(
            "presence",
            Some("U-A"),
            "event-online",
            &[("name", name.clone())],
        );
        assert_eq!(root.events.len(), 200);
        assert_eq!(root.events[0].i18n_key.as_deref(), Some("event-online"));
        assert_eq!(
            root.events[0].detail,
            root.l10n
                .text_with("event-online", &[("name", name.as_str())])
        );
        assert_eq!(root.store.as_ref().unwrap().events(200).len(), 1);
        assert!(root.activity_dirty);
        let revision = root.activity_revision;
        root.flush_deferred_work();
        assert_eq!(root.activity_revision, revision + 1);
        assert!(!root.activity_dirty);
    }

    #[test]
    fn audio_request_sequencing_ignores_stale_events() {
        let (mut root, _runtime) = quiet_root();
        let body = serde_json::json!({
            "id": "R-audio",
            "name": "Clip",
            "recordType": "audio",
            "assetUri": "resdb:///abc.ogg",
        })
        .to_string();
        let seq_before = root.audio_request_seq;
        root.toggle_audio_message("MSG-a", &body);
        let request_a = root.audio_request_seq;
        assert_eq!(request_a, seq_before.wrapping_add(1));
        assert_eq!(root.audio.request, request_a);
        assert_eq!(root.audio_latest.load(AtomicOrdering::Relaxed), request_a);
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-a"));
        assert!(root.audio.playing.is_none());
        assert!(root.audio.duration.is_none());
        assert!(root.audio.error.is_none());
        assert!(root.audio.error_id.is_none());

        root.toggle_audio_message("MSG-a", &body);
        assert_eq!(root.audio_request_seq, request_a);

        root.toggle_audio_message("MSG-b", &body);
        let request_b = root.audio_request_seq;
        assert_eq!(request_b, request_a.wrapping_add(1));
        assert_eq!(root.audio.request, request_b);
        assert_eq!(root.audio_latest.load(AtomicOrdering::Relaxed), request_b);
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-b"));
        assert!(root.banner.is_none());

        root.on_ui_event(UiEvent::AudioReady {
            request: request_a,
            id: "MSG-a".into(),
            url: "https://example.invalid/a.ogg".into(),
            bytes: vec![1, 2, 3],
        });
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-b"));
        root.on_ui_event(UiEvent::AudioStarted {
            request: request_a,
            id: "MSG-b".into(),
            duration: Some(Duration::from_secs(2)),
        });
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-b"));
        assert!(root.audio.playing.is_none());
        root.on_ui_event(UiEvent::AudioFailed {
            request: request_a,
            id: "MSG-b".into(),
            error: "stale failure".into(),
        });
        assert!(root.audio.error.is_none());
        assert!(root.banner.is_none());

        root.on_ui_event(UiEvent::AudioStarted {
            request: request_b,
            id: "MSG-b".into(),
            duration: Some(Duration::from_secs(2)),
        });
        assert!(root.audio.loading.is_none());
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-b"));
        assert_eq!(root.audio.duration, Some(Duration::from_secs(2)));
        root.on_ui_event(UiEvent::AudioEnded {
            request: request_a,
            id: "MSG-b".into(),
        });
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-b"));
        root.on_ui_event(UiEvent::AudioEnded {
            request: request_b,
            id: "MSG-b".into(),
        });
        assert!(root.audio.playing.is_none());
        assert!(root.audio.duration.is_none());

        root.audio.loading = Some("MSG-b".into());
        let banner_before = root.banner_seq;
        root.on_ui_event(UiEvent::AudioFailed {
            request: request_a,
            id: "MSG-b".into(),
            error: "stale failure".into(),
        });
        assert!(root.audio.error.is_none());
        assert_eq!(root.banner_seq, banner_before);
        root.on_ui_event(UiEvent::AudioFailed {
            request: request_b,
            id: "MSG-b".into(),
            error: "speaker unavailable".into(),
        });
        assert!(root.audio.loading.is_none());
        assert_eq!(root.audio.error.as_deref(), Some("speaker unavailable"));
        assert_eq!(root.audio.error_id.as_deref(), Some("MSG-b"));
        assert!(root.banner.is_some());

        let seq = root.audio_request_seq;
        root.reset_data();
        assert_eq!(root.audio_request_seq, seq.wrapping_add(1));
        assert_eq!(
            root.audio_latest.load(AtomicOrdering::Relaxed),
            root.audio_request_seq
        );
        assert_eq!(root.audio.request, 0);
        assert!(root.audio.loading.is_none());
        assert!(root.audio.error.is_none());
        root.dismiss_banner();
        root.on_ui_event(UiEvent::AudioStarted {
            request: request_b,
            id: "MSG-b".into(),
            duration: None,
        });
        assert!(root.audio.playing.is_none());
        root.on_ui_event(UiEvent::AudioFailed {
            request: request_b,
            id: "MSG-b".into(),
            error: "stale failure".into(),
        });
        assert!(root.audio.error.is_none());
        assert!(root.banner.is_none());
    }

    #[test]
    fn avatar_failed_map_is_per_user_url() {
        let (mut root, _runtime) = quiet_root();
        let generation = root.avatar_generation;
        root.avatar_pending.insert("U-1".into(), "url-1".into());
        root.on_ui_event(UiEvent::Avatar {
            generation,
            user_id: "U-1".into(),
            url: "url-1".into(),
            image: None,
        });
        assert_eq!(
            root.avatar_failed.get("U-1").map(String::as_str),
            Some("url-1")
        );
        assert!(!root.avatar_pending.contains_key("U-1"));
        root.ensure_avatar("U-1", "url-1");
        assert!(!root.avatar_pending.contains_key("U-1"));
        root.ensure_avatar("U-1", "url-2");
        assert_eq!(
            root.avatar_pending.get("U-1").map(String::as_str),
            Some("url-2")
        );

        // A result for an older URL must not replace the newer pending URL.
        root.on_ui_event(UiEvent::Avatar {
            generation,
            user_id: "U-1".into(),
            url: "url-1".into(),
            image: Some(bitmap()),
        });
        assert_eq!(
            root.avatar_pending.get("U-1").map(String::as_str),
            Some("url-2")
        );
        assert!(!root.avatars.matches("U-1", "url-1"));

        root.on_ui_event(UiEvent::Avatar {
            generation,
            user_id: "U-1".into(),
            url: "url-2".into(),
            image: Some(bitmap()),
        });
        assert!(root.avatar_failed.get("U-1").is_none());
        assert!(root.avatars.matches("U-1", "url-2"));
        assert!(!root.avatar_pending.contains_key("U-1"));

        // Changing the profile URL requests the new avatar rather than reusing
        // the cached bitmap for the old URL.
        root.ensure_avatar("U-1", "url-3");
        assert_eq!(
            root.avatar_pending.get("U-1").map(String::as_str),
            Some("url-3")
        );
        // A hidden completion is dropped without inserting into the cache.
        root.window_hidden = true;
        root.avatar_pending.insert("U-2".into(), "url-h".into());
        root.on_ui_event(UiEvent::Avatar {
            generation,
            user_id: "U-2".into(),
            url: "url-h".into(),
            image: Some(bitmap()),
        });
        assert!(!root.avatar_pending.contains_key("U-2"));
        assert!(!root.avatars.matches("U-2", "url-h"));
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use resonite_api::status::{StatusFeed, StatusIncident, StatusPage};

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    fn backend(runtime: &tokio::runtime::Runtime) -> Backend {
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        Backend {
            runtime: handle,
            net: Net::offline(),
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        }
    }

    fn quiet_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = runtime();
        let backend = backend(&runtime);
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        (root, runtime)
    }

    fn root_with_store(runtime: &tokio::runtime::Runtime, store: Store) -> Root {
        let mut backend = backend(runtime);
        backend.demo = true;
        let mut root = Root::with_backend(backend, Some(store), "U-test".into(), Screen::Main);
        root.l10n = Localizer::new(Language::En);
        root
    }

    fn contact(id: &str, username: &str, display_name: &str, accepted: bool) -> Contact {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": "U-Demo",
            "contactUsername": username,
            "contactStatus": if accepted { "Accepted" } else { "None" },
            "isAccepted": accepted,
            "profile": { "displayName": display_name },
        }))
        .expect("contact")
    }

    fn status(user_id: &str, online: &str) -> Status {
        serde_json::from_value(serde_json::json!({
            "userId": user_id,
            "onlineStatus": online,
            "sessionType": "GraphicalClient",
            "hashSalt": "",
            "currentSessionIndex": -1,
            "sessions": [],
        }))
        .expect("status")
    }

    fn record(id: &str, thumbnail: Option<&str>) -> Record {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": "U-Demo",
            "name": id,
            "recordType": "object",
            "thumbnailUri": thumbnail,
        }))
        .expect("record")
    }

    fn world(id: &str, thumbnail: Option<&str>) -> Record {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "ownerId": "U-Demo",
            "name": id,
            "recordType": "world",
            "thumbnailUri": thumbnail,
        }))
        .expect("world")
    }

    fn session(id: &str, thumbnail: Option<&str>) -> Session {
        serde_json::from_value(serde_json::json!({
            "sessionId": id,
            "name": id,
            "hostUserId": "U-host",
            "hostUsername": "Host",
            "hasEnded": false,
            "isValid": true,
            "thumbnailUrl": thumbnail,
        }))
        .expect("session")
    }

    fn message(id: &str, sender: &str, recipient: &str, body: &str, at: DateTime<Utc>) -> Message {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "senderId": sender,
            "recipientId": recipient,
            "messageType": "Text",
            "content": body,
            "sendTime": at.to_rfc3339(),
            "readTime": null,
        }))
        .expect("message")
    }

    fn community_event(id: &str, image: Option<&str>) -> CommunityEvent {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": "Party",
            "description": "Hello",
            "community_name": "Resonite",
            "session_image": image,
            "start_time": "2026-01-02T15:30:00Z",
            "end_time": "2026-01-02T17:00:00Z"
        }))
        .expect("event")
    }

    fn community_card(id: &str, image: Option<&str>) -> crate::views::activity::CommunityEventCard {
        let event = community_event(id, image);
        crate::views::activity::build_event_cards(&[event], Language::En, 0)
            .into_iter()
            .next()
            .expect("card")
    }

    fn server_status_with_incident(id: u64) -> net::ServerStatusData {
        let mut feed = StatusFeed::default();
        feed.page = StatusPage {
            incidents: vec![StatusIncident {
                id: Some(id),
                title: "Outage".into(),
                content: Some("Details".into()),
                active: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        net::ServerStatusData {
            platform: None,
            stats: None,
            feed: Some(feed),
            news: Vec::new(),
            fetched_at: Utc::now(),
        }
    }

    fn bitmap() -> Bitmap {
        Bitmap::from_rgba(2, 2, vec![128; 16]).unwrap()
    }

    fn asset_entry(variant: AssetVariant) -> crate::media::AssetVariantEntry {
        crate::media::AssetVariantEntry {
            bitmap: bitmap(),
            dims: Some((2, 2)),
            variant,
        }
    }

    fn cache_small_input(root: &mut Root) {
        root.events = Vec::with_capacity(64);
        root.threads = Vec::with_capacity(32);
        root.people = HashMap::with_capacity(32);
        root.contacts = Vec::with_capacity(32);
    }

    const RED_PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8,
        0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn page_leave_clears_each_cache_and_reenter_reloads() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        root.store.as_ref().unwrap().insert_outgoing_kind(
            &me,
            "U-peer",
            "hello",
            "MSG-1",
            Utc::now(),
            Delivery::Sent,
            "Text",
        );

        // Chats
        root.page = Page::Chats;
        root.selected_peer = Some("U-peer".into());
        root.chat_search = "keep".into();
        root.composer = "draft".into();
        root.sync_composer_draft();
        root.reload_thread();
        root.fetched_threads.insert("U-peer".into());
        root.set_page(Page::Settings);
        assert!(root.thread_messages.messages.is_empty());
        assert!(root.fetched_threads.is_empty());
        assert!(root.thread_view_rows.is_empty());
        assert!(!root.thread_loading);
        assert_eq!(root.selected_peer.as_deref(), Some("U-peer"));
        assert_eq!(root.chat_search, "keep");
        assert_eq!(
            root.composer_drafts.get("U-peer").map(String::as_str),
            Some("draft")
        );
        root.set_page(Page::Chats);
        assert_eq!(root.thread_messages.messages.len(), 1);
        assert!(!root.thread_loading);

        // Contacts
        root.page = Page::Contacts;
        root.page_contact = Some("U-A".into());
        root.contact_search = "keep-contact".into();
        root.contact_view_key = Some(("q".into(), 1, 1));
        root.contact_view_rows = Arc::new(vec![crate::views::contacts::ContactListRow::Person(
            Arc::new(Person::placeholder("U-A")),
        )]);
        root.contact_view_unread = Arc::new(HashMap::from([("U-A".into(), 2)]));
        root.profile_worlds = vec![ProfileWorldLink::from_record(world("R-w", None))];
        root.profile_worlds_for = Some("U-A".into());
        root.profile_worlds_loading = true;
        root.profile_worlds_error = Some("err".into());
        let profile_seq = root.profile_worlds_seq;
        root.set_page(Page::Settings);
        assert!(root.contact_view_key.is_none());
        assert!(root.contact_view_rows.is_empty());
        assert!(root.contact_view_unread.is_empty());
        assert!(root.profile_worlds.is_empty());
        assert!(root.profile_worlds_for.is_none());
        assert!(!root.profile_worlds_loading);
        assert!(root.profile_worlds_error.is_none());
        assert_eq!(root.profile_worlds_seq, profile_seq + 1);
        assert_eq!(root.page_contact.as_deref(), Some("U-A"));
        assert_eq!(root.contact_search, "keep-contact");

        // Worlds
        root.page = Page::Worlds;
        root.world_category = WorldCategory::Featured;
        root.world_search = "keep-world".into();
        root.session_filters.min_active_users = 2;
        root.worlds = Arc::new(vec![world("R-1", None)]);
        root.sessions_list = vec![Arc::new(session("S-1", None))];
        root.sessions
            .insert("S-1".into(), Arc::new(session("S-1", None)));
        root.selected_world = Some(Arc::new(world("R-1", None)));
        root.selected_session = Some(Arc::new(session("S-1", None)));
        root.world_preview_open = true;
        root.worlds_loading = true;
        root.worlds_error = Some("err".into());
        root.world_session_counts = Some((1, HashMap::new()));
        root.world_sessions_cache = Some(WorldSessionsCache {
            owner: "U-Demo".into(),
            world_id: "R-1".into(),
            revision: 1,
            sessions: Arc::new(Vec::new()),
        });
        let worlds_seq = root.worlds_seq;
        let sessions_seq = root.sessions_seq;
        root.set_page(Page::Settings);
        assert!(root.worlds.is_empty());
        assert!(root.sessions_list.is_empty());
        assert!(root.sessions.is_empty());
        assert!(root.selected_world.is_none());
        assert!(root.selected_session.is_none());
        assert!(!root.world_preview_open);
        assert!(!root.worlds_loading);
        assert!(root.worlds_error.is_none());
        assert!(root.world_session_counts.is_none());
        assert!(root.world_sessions_cache.is_none());
        assert!(root.worlds_seq > worlds_seq);
        assert!(root.sessions_seq > sessions_seq);
        assert_eq!(root.world_category, WorldCategory::Featured);
        assert_eq!(root.world_search, "keep-world");
        assert_eq!(root.session_filters.min_active_users, 2);
        root.set_page(Page::Worlds);
        assert!(!root.worlds.is_empty());

        // Discover
        root.page = Page::Discover;
        root.discover_search = "keep-discover".into();
        root.discover_source = DiscoverSource::ResDex;
        root.discover_category = DiscoverCategory::All;
        root.discover_items = Arc::new(vec![DiscoverItem {
            owner_id: "U-1".into(),
            record_id: Some("R-1".into()),
            title: "Item".into(),
            ..Default::default()
        }]);
        root.discover_selected = Some("U-1/R-1".into());
        root.discover_loading = true;
        root.discover_error = Some("err".into());
        let discover_seq = root.discover_seq;
        root.set_page(Page::Settings);
        assert!(root.discover_items.is_empty());
        assert!(root.discover_selected.is_none());
        assert!(!root.discover_loading);
        assert!(root.discover_error.is_none());
        assert!(root.discover_seq > discover_seq);
        assert_eq!(root.discover_search, "keep-discover");
        assert_eq!(root.discover_source, DiscoverSource::ResDex);
        root.set_page(Page::Discover);
        assert!(!root.discover_items.is_empty());

        // Inventory (also exercises demo spill/restore)
        root.page = Page::Inventory;
        root.inventory_path = "Inventory\\Keep".into();
        root.inventory_search = "keep-inv".into();
        root.inventory_owner = me.clone();
        root.inventory_records = Arc::new(vec![record("R-inv", None)]);
        root.inventory_list_view = Some(InventoryListView {
            search: "q".into(),
            sort: None,
            revision: 1,
            order: Arc::new(vec![0]),
            folders: Arc::new(Vec::new()),
            files: Arc::new(vec![0]),
        });
        root.inventory_storage = Some(StorageQuota {
            used_bytes: 1,
            quota_bytes: 2,
            full_quota_bytes: 3,
        });
        root.inventory_selected = Some("R-inv".into());
        root.inventory_loading = true;
        root.inventory_error = Some("err".into());
        let inventory_seq = root.inventory_seq;
        let inventory_rev = root.inventory_revision;
        root.set_page(Page::Activity);
        assert!(root.inventory_records.is_empty());
        assert!(root.inventory_list_view.is_none());
        assert!(root.inventory_storage.is_none());
        assert!(root.inventory_selected.is_none());
        assert!(!root.inventory_loading);
        assert!(root.inventory_error.is_none());
        assert!(root.inventory_seq > inventory_seq);
        assert!(root.inventory_revision > inventory_rev);
        assert_eq!(root.inventory_path, "Inventory\\Keep");
        assert_eq!(root.inventory_search, "keep-inv");
        assert_eq!(root.inventory_owner, me);
        root.set_page(Page::Inventory);
        assert_eq!(root.inventory_records.len(), 1);
        assert_eq!(root.inventory_records[0].id, "R-inv");

        // Activity
        root.store
            .as_ref()
            .unwrap()
            .log_event_row("presence", None, "stored event", None, None)
            .unwrap();
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.activity_filter = ActivityFilter::Contacts;
        root.events = vec![EventRow {
            id: 1,
            at: Utc::now(),
            kind: "presence".into(),
            user_id: None,
            detail: "old".into(),
            i18n_key: None,
            i18n_args: None,
        }];
        root.activity_dirty = true;
        root.activity_view_cache = Some(ActivityViewCache {
            filter: ActivityFilter::All,
            language: Language::En,
            revision: 0,
            offset_seconds: 0,
            indices: Arc::new(Vec::new()),
            localized: Arc::new(Vec::new()),
            feed: Arc::new(Vec::new()),
        });
        root.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
            language: Language::En,
            offset_seconds: 0,
            cards: Arc::new(Vec::new()),
        });
        root.community_events_loading = true;
        root.community_events_error = Some("err".into());
        let community_seq = root.community_events_seq;
        root.set_page(Page::Settings);
        assert!(root.events.is_empty());
        assert!(root.activity_view_cache.is_none());
        assert!(root.community_events_cache.is_none());
        assert!(!root.community_events_loading);
        assert!(root.community_events_error.is_none());
        assert!(root.community_events_seq > community_seq);
        assert!(!root.activity_dirty);
        assert_eq!(root.activity_tab, ActivityTab::Feed);
        assert_eq!(root.activity_filter, ActivityFilter::Contacts);
        root.set_page(Page::Activity);
        assert_eq!(root.events.len(), 1);
        assert_eq!(root.events[0].detail, "stored event");

        // Mods (demo loader repopulates on re-enter; watcher/caches cleared)
        root.page = Page::Mods;
        root.load_demo_mods();
        root.mods_query = "keep-mod".into();
        root.mods_filter = ModsFilter::Installed;
        root.mods_selected = Some("selected".into());
        root.mods_operations.insert("op".into(), ModAction::Update);
        root.mods_progress = Some(ModProgressView {
            mod_id: "op".into(),
            name: "Op".into(),
            version: "1".into(),
            progress: resonite_mod::InstallProgress {
                artifact_index: 0,
                artifact_count: 0,
                filename: "f".into(),
                downloaded: 0,
                total: None,
            },
        });
        let mods_seq = root.mods_seq;
        let mods_discover_seq = root.mods_discover_seq;
        let mods_sync_seq = root.mods_sync_seq;
        root.set_page(Page::Settings);
        assert!(root.mods_map.is_empty());
        assert!(root.mods_view_cache.is_none());
        assert!(root.mods_detail_cache.is_none());
        assert!(root.mods_path_cache.is_none());
        assert!(!root.mods_loaded);
        assert!(!root.mods_loading);
        assert!(root.mods_error.is_none());
        assert!(root.mods_seq > mods_seq);
        assert!(root.mods_discover_seq > mods_discover_seq);
        assert!(root.mods_sync_seq > mods_sync_seq);
        assert_eq!(root.mods_query, "keep-mod");
        assert_eq!(root.mods_filter, ModsFilter::Installed);
        assert_eq!(root.mods_selected.as_deref(), Some("selected"));
        assert!(root.mods_operations.contains_key("op"));
        assert!(root.mods_progress.is_some());
        root.set_page(Page::Mods);
        assert!(!root.mods_map.is_empty());
        assert!(root.mods_loaded);

        // Status
        root.page = Page::Status;
        root.load_server_status();
        assert!(root.status_data.is_some());
        root.status_incidents_seen = Some(HashSet::from([7]));
        let status_seq = root.status_seq;
        root.set_page(Page::Settings);
        assert!(root.status_data.is_none());
        assert!(!root.status_loading);
        assert!(root.status_error.is_none());
        assert!(root.status_seq > status_seq);
        assert!(root.status_incidents_seen.as_ref().unwrap().contains(&7));
        root.set_page(Page::Status);
        assert!(root.status_data.is_some());
    }

    #[test]
    fn suspend_session_clears_heavy_state_and_resume_reloads_thread_and_events() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        root.me = Some(
            serde_json::from_value(serde_json::json!({
                "id": "U-Demo",
                "username": "you",
            }))
            .unwrap(),
        );
        root.store.as_ref().unwrap().insert_outgoing_kind(
            &me,
            "U-friend",
            "stored thread message",
            "MSG-suspend",
            Utc::now(),
            Delivery::Sent,
            "Text",
        );
        root.store
            .as_ref()
            .unwrap()
            .log_event_row("presence", None, "stored event", None, None)
            .unwrap();
        root.on_net(net::Event::Contacts(vec![
            contact("U-friend", "friend", "Friend", true),
            contact("U-other", "other", "Other", true),
        ]));
        root.on_net(net::Event::Status(status("U-friend", "Online")));
        root.on_net(net::Event::Status(status("U-invite", "Online")));
        root.ensure_person("U-stranger");
        root.on_net(net::Event::Status(status("U-stranger", "Online")));
        Arc::make_mut(root.people.get_mut("U-friend").unwrap()).presence = Some(PresenceView {
            status: OnlineStatus::Online,
            online: true,
            session_type: SessionType::Unknown,
            session: None,
            app_version: None,
        });
        root.selected_peer = Some("U-friend".into());
        root.page = Page::Chats;
        root.reload_thread();
        root.asset_cache.insert(
            "https://example.invalid/a.png",
            asset_entry(AssetVariant::Original),
        );
        root.avatar_pending
            .insert("U-friend".into(), "https://example.invalid/a.png".into());
        root.avatars
            .insert("U-friend", "https://example.invalid/a.png", bitmap());
        root.audio.playing = Some("MSG-audio".into());
        root.audio.request = 9;
        root.voice_seq = 3;
        root.voice_pending = Some(3);
        root.voice_peer = Some("U-friend".into());
        root.threads = vec![Arc::new(ThreadView {
            peer_id: "U-friend".into(),
            name: "Friend".into(),
            preview: "hi".into(),
            at: Utc::now(),
            unread: 1,
            pinned: false,
        })];
        root.store
            .as_ref()
            .unwrap()
            .log_event_row("presence", None, "stored event", None, None)
            .unwrap();
        root.events = vec![EventRow {
            id: 1,
            at: Utc::now(),
            kind: "presence".into(),
            user_id: None,
            detail: "event".into(),
            i18n_key: None,
            i18n_args: None,
        }];
        root.mods_operations.insert("op".into(), ModAction::Install);
        let asset_gen = root.asset_generation;
        let avatar_gen = root.avatar_generation;
        let audio_seq = root.audio_request_seq;
        let prefs_appearance = root.prefs.appearance.clone();

        root.window_hidden = true;
        root.suspend_session();

        assert!(root.asset_cache.is_empty());
        assert!(root.avatar_pending.is_empty());
        assert!(root.avatars.is_empty());
        assert!(root.asset_generation > asset_gen);
        assert!(root.avatar_generation > avatar_gen);
        assert!(root.audio.playing.is_none());
        assert_eq!(root.audio.request, 0);
        assert_eq!(root.audio_request_seq, audio_seq + 1);
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());
        assert!(root.voice_seq > 3);
        assert!(root.threads.is_empty());
        assert!(root.threads_dirty);
        assert_eq!(root.threads.capacity(), 0);
        assert!(root.thread_messages.messages.is_empty());
        assert!(root.events.is_empty());
        assert!(root.events_dirty);
        assert!(!root.activity_dirty);
        assert!(root.community_events_cache.is_none());
        assert!(root.status_data.is_none());
        assert!(root.mods_map.is_empty());
        assert!(root.mods_operations.contains_key("op"));
        assert!(root.profile_worlds.is_empty());
        assert!(root.fetched_threads.is_empty());
        assert!(root.sessions.is_empty());
        assert!(root.sessions_list.is_empty());

        // Contacts, people, prefs and store survive; non-contact placeholders and
        // statuses are pruned (the selected chat peer is retained).
        assert_eq!(root.contacts.len(), 2);
        assert!(root.people.contains_key("U-friend"));
        assert!(!root.people.contains_key("U-stranger"));
        assert!(!root.people.contains_key("U-invite"));
        assert!(root.statuses.contains_key("U-friend"));
        assert!(!root.statuses.contains_key("U-invite"));
        assert!(root.store.is_some());
        assert!(root.me.is_some());
        assert_eq!(root.prefs.appearance, prefs_appearance);

        // Restoring reloads the current thread and thread list.
        root.window_hidden = false;
        root.page = Page::Chats;
        root.resume_session();
        assert!(!root.threads_dirty);
        assert!(!root.thread_messages.messages.is_empty());
        assert!(
            root.threads
                .iter()
                .any(|thread| thread.peer_id == "U-friend")
        );
        assert!(root.store.is_some());

        // Restoring on Activity reloads events from SQLite.
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Feed;
        root.window_hidden = true;
        root.suspend_session();
        assert!(root.events_dirty);
        root.window_hidden = false;
        root.resume_session();
        assert!(
            root.events
                .iter()
                .any(|event| event.detail == "stored event")
        );
        assert!(!root.events_dirty);
    }

    #[test]
    fn flush_deferred_work_stays_pending_while_hidden() {
        let (mut root, _runtime) = quiet_root();
        root.window_hidden = true;
        root.threads_dirty = true;
        root.activity_dirty = true;
        root.flush_deferred_work();
        assert!(root.threads_dirty);
        assert!(root.activity_dirty);
        root.window_hidden = false;
        root.flush_deferred_work();
        assert!(!root.threads_dirty);
        assert!(!root.activity_dirty);
    }

    #[test]
    fn log_event_persists_but_only_populates_visible_activity_feed() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Chats;
        root.log_event("presence", Some("U-A"), "event-online", &[]);
        assert!(root.events.is_empty());
        assert!(root.events_dirty);
        assert!(!root.activity_dirty);
        assert_eq!(root.store.as_ref().unwrap().events(200).len(), 1);

        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Events;
        root.log_event("presence", Some("U-A"), "event-offline", &[]);
        assert!(
            root.events.is_empty(),
            "Events tab must not populate feed rows"
        );
        assert_eq!(root.store.as_ref().unwrap().events(200).len(), 2);

        root.activity_tab = ActivityTab::Feed;
        root.events_dirty = false;
        root.log_event("presence", Some("U-A"), "event-online", &[]);
        assert_eq!(root.events.len(), 1);
        assert!(root.activity_dirty);
        assert_eq!(root.store.as_ref().unwrap().events(200).len(), 3);

        root.window_hidden = true;
        root.events.clear();
        root.log_event("presence", Some("U-A"), "event-offline", &[]);
        assert!(root.events.is_empty());
        assert!(root.events_dirty);
        assert_eq!(root.store.as_ref().unwrap().events(200).len(), 4);
    }

    #[test]
    fn hidden_and_off_page_incoming_persists_without_patching_until_restore() {
        let (mut root, _runtime) = quiet_root();
        let me = root.me_id.clone();
        root.store.as_ref().unwrap().insert_outgoing_kind(
            &me,
            "U-peer",
            "old message",
            "MSG-old",
            Utc::now() - chrono::Duration::seconds(10),
            Delivery::Sent,
            "Text",
        );
        root.page = Page::Chats;
        root.selected_peer = Some("U-peer".into());
        root.window_active = true;
        root.reload_thread();
        let before_len = root.thread_messages.messages.len();

        root.window_hidden = true;
        let incoming = message("MSG-hidden", "U-peer", &me, "while hidden", Utc::now());
        root.on_net(net::Event::Incoming(incoming));
        assert_eq!(
            root.thread_messages.messages.len(),
            before_len,
            "hidden incoming must not patch the open thread"
        );
        assert!(root.threads_dirty);
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .messages_between("U-peer", 10)
                .iter()
                .any(|message| message.id == "MSG-hidden")
        );
        assert!(!root.profile_requested.contains("U-peer"));
        assert!(
            !root
                .store
                .as_ref()
                .unwrap()
                .unread_ids_from("U-peer", &me)
                .is_empty(),
            "hidden incoming must not be marked read"
        );

        root.window_hidden = false;
        root.resume_session();
        assert!(
            root.thread_messages
                .messages
                .iter()
                .any(|message| message.id == "MSG-hidden")
        );
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .unread_ids_from("U-peer", &me)
                .is_empty(),
            "restoring the chat marks the thread read"
        );

        // Off-page incoming also persists without patching or marking read.
        root.set_page(Page::Contacts);
        let off_page = message("MSG-offpage", "U-peer", &me, "while away", Utc::now());
        root.on_net(net::Event::Incoming(off_page));
        assert!(
            root.store
                .as_ref()
                .unwrap()
                .messages_between("U-peer", 10)
                .iter()
                .any(|message| message.id == "MSG-offpage")
        );
        assert!(root.thread_messages.messages.is_empty());
        assert!(root.threads.iter().any(|thread| thread.peer_id == "U-peer"));
    }

    #[test]
    fn stale_async_results_are_dropped_after_leave_hide_reset() {
        let (mut root, _runtime) = quiet_root();
        let generation = root.data_generation;

        // UserWorlds: hidden/page/profile guards and sequence.
        root.page = Page::Contacts;
        root.page_contact = Some("U-A".into());
        root.profile_worlds_for = Some("U-A".into());
        root.profile_worlds_seq = 5;
        root.profile_worlds_loading = true;
        root.window_hidden = true;
        root.on_net(net::Event::UserWorlds {
            seq: 5,
            user_id: "U-A".into(),
            records: vec![world("R-1", None)],
        });
        assert!(root.profile_worlds.is_empty());
        assert!(!root.profile_worlds_loading);
        root.window_hidden = false;
        root.profile_worlds_seq = 6;
        root.profile_worlds_loading = true;
        root.on_net(net::Event::UserWorlds {
            seq: 5,
            user_id: "U-A".into(),
            records: vec![world("R-1", None)],
        });
        assert!(
            root.profile_worlds_loading,
            "stale seq must not reset loading"
        );
        assert!(root.profile_worlds.is_empty());
        root.page = Page::Chats;
        root.on_net(net::Event::UserWorlds {
            seq: 6,
            user_id: "U-A".into(),
            records: vec![world("R-1", None)],
        });
        assert!(root.profile_worlds.is_empty());
        assert!(!root.profile_worlds_loading);

        // Worlds / Sessions / details with sequence, page, hidden guards.
        root.page = Page::Worlds;
        root.worlds_seq = 10;
        root.worlds_loading = true;
        root.window_hidden = true;
        root.on_net(net::Event::Worlds {
            seq: 10,
            records: vec![world("R-1", Some("https://example.invalid/w.png"))],
            has_more_results: false,
            append: false,
        });
        assert!(root.worlds.is_empty());
        assert!(!root.worlds_loading);
        root.window_hidden = false;
        root.worlds_seq = 11;
        root.worlds_loading = true;
        root.on_net(net::Event::Worlds {
            seq: 10,
            records: vec![world("R-1", Some("https://example.invalid/w.png"))],
            has_more_results: false,
            append: false,
        });
        assert!(root.worlds_loading);
        assert!(root.worlds.is_empty());
        root.on_net(net::Event::Worlds {
            seq: 11,
            records: vec![world("R-1", Some("https://example.invalid/w.png"))],
            has_more_results: false,
            append: false,
        });
        assert_eq!(root.worlds.len(), 1);
        assert!(
            root.asset_image_pending.is_empty(),
            "Worlds must not prefetch"
        );
        root.sessions_seq = 20;
        root.sessions_loading = true;
        root.window_hidden = true;
        root.on_net(net::Event::Sessions {
            seq: 20,
            sessions: vec![session("S-1", Some("https://example.invalid/s.png"))],
        });
        assert!(root.sessions_list.is_empty());
        assert!(!root.sessions_loading);
        root.window_hidden = false;
        root.sessions_seq = 21;
        root.sessions_loading = true;
        root.on_net(net::Event::Sessions {
            seq: 21,
            sessions: vec![session("S-1", Some("https://example.invalid/s.png"))],
        });
        assert_eq!(root.sessions_list.len(), 1);
        assert!(
            root.asset_image_pending.is_empty(),
            "Sessions must not prefetch"
        );
        root.world_detail_seq = 30;
        root.world_detail_loading = true;
        root.selected_world = None;
        root.window_hidden = true;
        root.on_net(net::Event::WorldDetail {
            seq: 30,
            record: world("R-2", None),
        });
        assert!(root.selected_world.is_none());
        assert!(!root.world_detail_loading);
        root.window_hidden = false;
        root.session_detail_seq = 31;
        root.session_detail_loading = true;
        root.set_page(Page::Settings);
        root.on_net(net::Event::SessionDetail {
            seq: 31,
            session: session("S-2", None),
        });
        assert!(root.selected_session.is_none());
        assert!(!root.session_detail_loading);

        // Inventory stale seq/payload and no prefetch.
        root.page = Page::Inventory;
        root.inventory_owner = root.me_id.clone();
        root.inventory_path = "Inventory".into();
        root.inventory_seq = 40;
        root.inventory_loading = true;
        root.window_hidden = true;
        let inv_record = record("R-inv", Some("https://example.invalid/i.png"));
        root.on_net(net::Event::Inventory {
            seq: 40,
            owner: root.inventory_owner.clone(),
            path: root.inventory_path.clone(),
            records: vec![inv_record.clone()],
        });
        assert!(root.inventory_records.is_empty());
        assert!(!root.inventory_loading);
        root.window_hidden = false;
        root.inventory_seq = 41;
        root.inventory_loading = true;
        root.on_net(net::Event::Inventory {
            seq: 40,
            owner: root.inventory_owner.clone(),
            path: root.inventory_path.clone(),
            records: vec![inv_record.clone()],
        });
        assert!(root.inventory_loading);
        assert!(root.inventory_records.is_empty());
        root.on_net(net::Event::Inventory {
            seq: 41,
            owner: root.inventory_owner.clone(),
            path: root.inventory_path.clone(),
            records: vec![inv_record],
        });
        assert_eq!(root.inventory_records.len(), 1);
        assert!(
            root.asset_image_pending.is_empty(),
            "Inventory must not prefetch"
        );

        // Events: hidden/off-page drop and stale generation/seq guards.
        root.page = Page::Activity;
        root.activity_tab = ActivityTab::Events;
        root.community_events_seq = 50;
        root.community_events_loading = true;
        root.window_hidden = true;
        let offset = format::local_offset_seconds();
        root.on_ui_event(UiEvent::Events {
            seq: 50,
            generation: generation,
            language: Language::En,
            offset_seconds: offset,
            result: Ok(vec![community_card("E-hidden", None)]),
        });
        assert!(root.community_events_cache.is_none());
        assert!(!root.community_events_loading);
        root.window_hidden = false;
        root.community_events_seq = 51;
        root.community_events_loading = true;
        root.on_ui_event(UiEvent::Events {
            seq: 51,
            generation: generation.wrapping_sub(1),
            language: Language::En,
            offset_seconds: offset,
            result: Ok(vec![community_card("E-stale-generation", None)]),
        });
        assert!(root.community_events_loading);
        assert!(root.community_events_cache.is_none());
        root.on_ui_event(UiEvent::Events {
            seq: 51,
            generation: generation,
            language: Language::En,
            offset_seconds: offset,
            result: Ok(vec![community_card("E-ok", None)]),
        });
        let cards = &root.community_events_cache.as_ref().unwrap().cards;
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, "E-ok");
        root.activity_tab = ActivityTab::Feed;
        root.community_events_seq = 52;
        root.community_events_loading = true;
        root.on_ui_event(UiEvent::Events {
            seq: 52,
            generation: generation,
            language: Language::En,
            offset_seconds: offset,
            result: Ok(vec![community_card("E-feed", None)]),
        });
        assert!(
            root.community_events_cache
                .as_ref()
                .is_none_or(|cache| cache.cards.iter().all(|card| card.id != "E-feed"))
        );
        assert!(!root.community_events_loading);

        // Status hidden still computes incident notifications/dedupe but drops
        // the payload; stale status sequences are dropped.
        root.page = Page::Status;
        root.window_hidden = true;
        root.status_incidents_seen = Some(HashSet::new());
        root.status_seq = 60;
        root.status_loading = true;
        root.on_net(net::Event::ServerStatus {
            seq: 60,
            status: server_status_with_incident(101),
        });
        assert!(root.status_data.is_none());
        assert!(!root.status_loading);
        assert!(root.status_incidents_seen.as_ref().unwrap().contains(&101));
        root.status_seq = 61;
        root.status_loading = true;
        root.on_net(net::Event::ServerStatus {
            seq: 60,
            status: server_status_with_incident(102),
        });
        assert!(
            root.status_loading,
            "stale status seq must not reset loading"
        );
        assert!(!root.status_incidents_seen.as_ref().unwrap().contains(&102));
        root.status_seq = 61;
        root.status_loading = true;
        root.on_net(net::Event::ServerStatus {
            seq: 61,
            status: server_status_with_incident(102),
        });
        assert!(root.status_data.is_none());
        assert_eq!(root.status_incidents_seen.as_ref().unwrap().len(), 2);
        root.window_hidden = false;
        root.status_seq = 62;
        root.status_loading = true;
        root.on_net(net::Event::ServerStatus {
            seq: 62,
            status: server_status_with_incident(103),
        });
        assert!(root.status_data.is_some());
        assert!(root.status_incidents_seen.as_ref().unwrap().contains(&103));
    }

    #[test]
    fn reset_data_releases_capacities_and_preserves_active_mod_operations() {
        let (mut root, _runtime) = quiet_root();
        cache_small_input(&mut root);
        root.threads.reserve(16);
        root.people.reserve(16);
        root.contacts.reserve(16);
        root.events.reserve(16);
        root.inventory_records = Arc::new(Vec::with_capacity(32));
        root.worlds = Arc::new(Vec::with_capacity(16));
        root.thread_messages = Arc::new(ThreadMessages {
            messages: Vec::with_capacity(16),
            payloads: Vec::with_capacity(16),
        });
        root.mods_operations
            .insert("active".into(), ModAction::Install);
        root.mods_progress = Some(ModProgressView {
            mod_id: "active".into(),
            name: "Active".into(),
            version: "1".into(),
            progress: resonite_mod::InstallProgress {
                artifact_index: 0,
                artifact_count: 0,
                filename: "f".into(),
                downloaded: 0,
                total: None,
            },
        });
        root.mods_batch_updating = true;
        root.mods_batch_ids.insert("active".into());
        let worlds_seq = root.worlds_seq;
        let sessions_seq = root.sessions_seq;
        let detail_seq = root.world_detail_seq;
        let session_detail_seq = root.session_detail_seq;
        let status_seq = root.status_seq;
        let discover_seq = root.discover_seq;
        let community_seq = root.community_events_seq;
        let mods_seq = root.mods_seq;
        let mods_discover_seq = root.mods_discover_seq;
        let mods_sync_seq = root.mods_sync_seq;
        let inventory_seq = root.inventory_seq;

        root.reset_data();

        assert!(root.mods_operations.contains_key("active"));
        assert!(root.mods_progress.is_none());
        assert!(!root.mods_batch_updating);
        assert!(root.mods_batch_ids.is_empty());
        assert!(root.worlds_seq > worlds_seq);
        assert!(root.sessions_seq > sessions_seq);
        assert!(root.world_detail_seq > detail_seq);
        assert!(root.session_detail_seq > session_detail_seq);
        assert!(root.status_seq > status_seq);
        assert!(root.discover_seq > discover_seq);
        assert!(root.community_events_seq > community_seq);
        assert!(root.mods_seq > mods_seq);
        assert!(root.mods_discover_seq > mods_discover_seq);
        assert!(root.mods_sync_seq > mods_sync_seq);
        assert!(root.inventory_seq > inventory_seq);

        assert_eq!(root.events.capacity(), 0);
        assert_eq!(root.threads.capacity(), 0);
        assert_eq!(root.people.capacity(), 0);
        assert_eq!(root.contacts.capacity(), 0);
        assert_eq!(root.inventory_records.capacity(), 0);
        assert_eq!(root.thread_messages.messages.capacity(), 0);
        assert_eq!(root.thread_view_rows.capacity(), 0);
        assert_eq!(root.worlds.capacity(), 0);
        assert_eq!(root.discover_items.capacity(), 0);
        assert_eq!(root.profile_worlds.capacity(), 0);
        assert_eq!(root.sessions_list.capacity(), 0);
        assert_eq!(root.fetched_threads.capacity(), 0);
        assert_eq!(root.asset_cache.len_bytes(), 0);
        assert_eq!(root.avatars.len_bytes(), 0);
        assert!(!root.events_dirty);
        assert!(!root.threads_dirty);
        assert!(!root.activity_dirty);
        assert!(root.mods_map.is_empty());
        assert!(!root.mods_loaded);
        assert!(!root.mods_loading);
        assert!(!root.inventory_loading);
        assert!(!root.worlds_loading);
        assert!(!root.sessions_loading);
        assert!(!root.discover_loading);
        assert!(!root.status_loading);
        assert!(root.inventory_upload.is_none());
        assert!(root.media_progress.is_none());
    }

    #[test]
    fn mods_off_page_and_hidden_events_drop_payloads_and_keep_finished_bookkeeping() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Chats;
        root.mods_loading = true;
        root.mods_seq = 7;
        root.mods_discover_seq = 8;
        root.mods_sync_seq = 9;
        root.on_mods_event(ModsEvent::Loaded {
            seq: 7,
            result: Err("ignored".into()),
        });
        assert!(!root.mods_loading);
        assert!(!root.mods_loaded);
        assert!(root.mods_error.is_none());
        assert!(root.mods_map.is_empty());

        root.mods_discovering = true;
        root.mods_loaded = true;
        root.mods_path_cache = Some(ModsPathCache {
            effective: None,
            valid: false,
        });
        root.on_mods_event(ModsEvent::Discovered {
            seq: 8,
            result: Err("ignored".into()),
        });
        assert!(!root.mods_discovering);
        assert!(!root.mods_loaded);
        assert!(root.mods_path_cache.is_none());

        root.mods_syncing = true;
        root.mods_loaded = true;
        root.mods_path_cache = Some(ModsPathCache {
            effective: None,
            valid: true,
        });
        root.on_mods_event(ModsEvent::Synced {
            seq: 9,
            result: Err("ignored".into()),
        });
        assert!(!root.mods_syncing);
        assert!(!root.mods_loaded);
        assert!(root.mods_path_cache.is_none());

        // Finished still removes operations and completes batch flags, but
        // does not reload the mod index off-page.
        root.mods_batch_updating = true;
        root.mods_batch_ids = HashSet::from(["m".into()]);
        root.mods_operations.insert("m".into(), ModAction::Update);
        root.mods_folder_dirty = false;
        let seq_before = root.mods_seq;
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "m".into(),
            name: "M".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Ok(()),
        });
        assert!(!root.mods_operations.contains_key("m"));
        assert!(!root.mods_batch_updating);
        assert!(root.mods_batch_ids.is_empty());
        assert_eq!(root.mods_seq, seq_before);
        assert!(!root.mods_loading);
        assert!(!root.mods_loaded);
        assert!(root.mods_folder_dirty);

        // Same for hidden while on the Mods page.
        root.page = Page::Mods;
        root.window_hidden = true;
        root.mods_loading = true;
        root.mods_seq += 1;
        let seq = root.mods_seq;
        root.on_mods_event(ModsEvent::Loaded {
            seq,
            result: Err("ignored".into()),
        });
        assert!(!root.mods_loading);
        assert!(!root.mods_loaded);
        assert!(root.mods_map.is_empty());
        assert!(root.mods_error.is_none());

        // Stale mods responses must not reset the newer request's loading flag.
        root.window_hidden = false;
        root.mods_seq += 1;
        root.mods_loading = true;
        root.on_mods_event(ModsEvent::Loaded {
            seq,
            result: Err("stale".into()),
        });
        assert!(root.mods_loading);
        assert!(root.mods_error.is_none());
    }

    #[test]
    fn idle_exited_audio_worker_is_replaced() {
        let (mut root, _runtime) = quiet_root();
        let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
        drop(rx); // The worker exited after its idle timeout.
        root.audio.worker = Some(tx);
        root.ensure_audio_worker();
        let worker = root.audio.worker.as_ref().expect("fresh worker");
        assert!(
            worker.send(AudioCommand::Shutdown).is_ok(),
            "a dead idle-exited worker must be replaced, not reused"
        );
    }

    #[test]
    fn stop_audio_and_voice_invalidate_stale_completions_and_send_worker_commands() {
        let (mut root, _runtime) = quiet_root();
        let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
        root.audio.worker = Some(tx);
        root.audio.request = 7;
        root.audio.playing = Some("MSG-a".into());
        root.audio.loading = Some("MSG-b".into());
        root.audio.paused = true;
        root.audio.duration = Some(Duration::from_secs(3));
        root.audio.error = Some("err".into());
        root.audio.error_id = Some("MSG-b".into());
        root.audio_request_seq = 7;
        root.voice_seq = 4;
        root.voice_pending = Some(4);
        root.voice_peer = Some("U-peer".into());

        root.stop_audio_playback();
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Stop));
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Shutdown));
        assert_eq!(root.audio.request, 0);
        assert_eq!(root.audio_request_seq, 8);
        assert_eq!(root.audio_latest.load(Ordering::Relaxed), 8);
        assert!(root.audio.playing.is_none());
        assert!(root.audio.loading.is_none());
        assert!(!root.audio.paused);
        assert!(root.audio.duration.is_none());
        assert!(root.audio.error.is_none());
        assert!(root.audio.error_id.is_none());
        assert!(root.audio.worker.is_none());

        root.stop_voice_recording();
        assert_eq!(root.voice_seq, 5);
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());
        assert!(!root.voice_peer.as_deref().is_some_and(|_| true));

        // Audio events require request match, Chats page and visible window.
        root.page = Page::Chats;
        root.audio.request = 9;
        root.audio.loading = Some("MSG-x".into());
        let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
        root.audio.worker = Some(tx);
        root.window_hidden = true;
        root.on_ui_event(UiEvent::AudioReady {
            request: 9,
            id: "MSG-x".into(),
            url: "https://example.invalid/a.ogg".into(),
            bytes: vec![1, 2, 3],
        });
        assert!(rx.try_recv().is_err(), "hidden AudioReady must drop bytes");
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-x"));
        root.window_hidden = false;
        root.page = Page::Activity;
        root.on_ui_event(UiEvent::AudioStarted {
            request: 9,
            id: "MSG-x".into(),
            duration: Some(Duration::from_secs(1)),
        });
        assert!(root.audio.playing.is_none());
        assert_eq!(root.audio.loading.as_deref(), Some("MSG-x"));
        root.page = Page::Chats;
        root.on_ui_event(UiEvent::AudioStarted {
            request: 9,
            id: "MSG-x".into(),
            duration: Some(Duration::from_secs(1)),
        });
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-x"));
        root.on_ui_event(UiEvent::AudioEnded {
            request: 8,
            id: "MSG-x".into(),
        });
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-x"));
        root.page = Page::Activity;
        root.on_ui_event(UiEvent::AudioEnded {
            request: 9,
            id: "MSG-x".into(),
        });
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-x"));
        root.page = Page::Chats;
        root.window_hidden = true;
        root.on_ui_event(UiEvent::AudioEnded {
            request: 9,
            id: "MSG-x".into(),
        });
        assert_eq!(root.audio.playing.as_deref(), Some("MSG-x"));
        root.window_hidden = false;
        root.on_ui_event(UiEvent::AudioEnded {
            request: 9,
            id: "MSG-x".into(),
        });
        assert!(root.audio.playing.is_none());

        // Voice events are stale when hidden, off-page or token mismatched.
        root.page = Page::Chats;
        root.selected_peer = Some("U-peer".into());
        root.data_generation = root.data_generation.wrapping_add(1);
        let generation = root.data_generation;
        root.voice_seq = 11;
        root.voice_pending = Some(11);
        root.voice_peer = Some("U-peer".into());
        root.window_hidden = true;
        root.banner = None;
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: generation,
            token: 11,
            peer_id: "U-peer".into(),
            result: Err("hidden mic".into()),
        });
        assert_eq!(root.voice_pending, Some(11));
        assert!(root.banner.is_none());
        root.window_hidden = false;
        root.page = Page::Activity;
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: generation,
            token: 11,
            peer_id: "U-peer".into(),
            result: Err("off-page mic".into()),
        });
        assert_eq!(root.voice_pending, Some(11));
        assert!(root.banner.is_none());
        root.page = Page::Chats;
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: generation,
            token: 10,
            peer_id: "U-peer".into(),
            result: Err("stale token".into()),
        });
        assert_eq!(root.voice_pending, Some(11));
        assert!(root.banner.is_none());
        root.on_ui_event(UiEvent::VoiceStarted {
            generation: generation,
            token: 11,
            peer_id: "U-peer".into(),
            result: Err("mic failed".into()),
        });
        assert!(root.voice_pending.is_none());
        assert!(root.banner.is_some());

        root.banner = None;
        root.voice_seq = 12;
        root.media_progress = None;
        root.window_hidden = true;
        root.on_ui_event(UiEvent::VoiceClip {
            generation: generation,
            token: 12,
            peer_id: "U-peer".into(),
            result: Err(crate::voice::VoiceError::TooLong),
        });
        assert!(root.banner.is_none());
        root.window_hidden = false;
        root.page = Page::Activity;
        root.on_ui_event(UiEvent::VoiceClip {
            generation: generation,
            token: 12,
            peer_id: "U-peer".into(),
            result: Err(crate::voice::VoiceError::TooLong),
        });
        assert!(root.banner.is_none());
        root.page = Page::Chats;
        root.on_ui_event(UiEvent::VoiceClip {
            generation: generation,
            token: 11,
            peer_id: "U-peer".into(),
            result: Err(crate::voice::VoiceError::TooLong),
        });
        assert!(root.banner.is_none());
        assert!(root.media_progress.is_none());

        // Leaving a page or suspending stops active playback/recording state.
        root.window_hidden = false;
        root.page = Page::Chats;
        let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
        root.audio.worker = Some(tx);
        root.audio.request = 13;
        root.audio.playing = Some("MSG-p".into());
        root.voice_seq = 20;
        root.voice_pending = Some(20);
        root.voice_peer = Some("U-peer".into());
        root.set_page(Page::Settings);
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Stop));
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Shutdown));
        assert!(root.audio.playing.is_none());
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());
        assert!(root.voice_seq > 20);

        root.page = Page::Chats;
        let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
        root.audio.worker = Some(tx);
        root.audio.request = 14;
        root.audio.playing = Some("MSG-h".into());
        root.voice_seq = 30;
        root.voice_pending = Some(30);
        root.voice_peer = Some("U-peer".into());
        root.window_hidden = true;
        root.suspend_session();
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Stop));
        assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Shutdown));
        assert!(root.audio.playing.is_none());
        assert!(root.voice_pending.is_none());
        assert!(root.voice_peer.is_none());
        assert!(root.voice_seq > 30);
    }

    #[test]
    fn upload_preview_decodes_only_original_and_never_saves_to_store() {
        let runtime = runtime();
        let base = std::env::temp_dir().join(format!(
            "resonitex-upload-preview-test-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let store_path = base.join("store.sqlite3");
        let store = Store::open(&store_path).expect("store");
        let mut root = root_with_store(&runtime, store);
        root.selected_peer = Some("U-peer".into());
        root.prepare_media_async(
            "U-peer".into(),
            "pic.png".into(),
            "image/png".into(),
            RED_PNG.to_vec(),
            None,
            None,
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            root.drain_ui_events(None);
            if root
                .store
                .as_ref()
                .is_some_and(|store| !store.messages_between("U-peer", 10).is_empty())
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "media was not prepared"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let messages = root.store.as_ref().unwrap().messages_between("U-peer", 10);
        let record = parse_record(&messages[0].body).expect("record body");
        let url = record
            .image_url()
            .or_else(|| record.thumbnail_url())
            .expect("preview url");
        assert!(root.has_asset_image(&url, AssetVariant::Original));
        assert!(!root.has_asset_image(&url, AssetVariant::Cover));
        assert!(!root.has_asset_image(&url, AssetVariant::Contain));
        assert!(root.asset_cache.len() == 1);
        assert!(
            root.session_cache
                .read_asset(&url, AssetVariant::Original)
                .is_some()
        );
        assert!(
            root.session_cache
                .read_asset(&url, AssetVariant::Cover)
                .is_none()
        );
        assert!(
            root.store.as_ref().unwrap().cached_image(&url).is_none(),
            "upload preview source must not be saved to the account store"
        );
        drop(root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn panorama_requests_original_variant() {
        let (mut root, _runtime) = quiet_root();
        root.page = Page::Worlds;
        let url = "https://example.invalid/pano.png".to_string();
        root.selected_world = Some(Arc::new(world("R-pano", Some(&url))));
        root.panorama_url = None;
        root.asset_image_pending.clear();
        root.prepare_panorama();
        assert!(
            root.asset_image_pending
                .contains(&(url.clone(), AssetVariant::Original))
        );
        assert!(!root.has_asset_image(&url, AssetVariant::Cover));
        assert!(!root.has_asset_image(&url, AssetVariant::Contain));
    }
}

#[cfg(test)]
mod all_records_state_tests {
    use super::*;
    use resonite_api::models::Record;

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
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root.page = Page::Inventory;
        root.window_hidden = false;
        (root, runtime)
    }

    fn inv_record(id: &str, name: &str, kind: &str, path: Option<&str>, deleted: bool) -> Record {
        Record {
            id: id.into(),
            owner_id: Some("U-Demo".into()),
            owner_name: Some("You".into()),
            name: name.into(),
            record_type: Some(kind.into()),
            path: path.map(str::to_string),
            is_deleted: deleted,
            ..Record::default()
        }
    }

    fn all_record<'a>(root: &'a Root, id: &str) -> &'a Record {
        root.all_records
            .iter()
            .find(|record| record.id == id)
            .expect("record in all records")
    }

    fn category_of(root: &mut Root, id: &str) -> crate::inventory::RecordCategory {
        let (_, categories, _) = root.all_records_view();
        let index = root
            .all_records
            .iter()
            .position(|record| record.id == id)
            .expect("record index");
        categories[index]
    }

    #[test]
    fn all_records_view_classifies_filters_searches_and_lists_folders() {
        let (mut root, _runtime) = demo_root();
        root.inventory_records = Arc::new(vec![
            inv_record("R-folder", "Avatars", "directory", Some("Inventory"), false),
            inv_record("R-in", "Hat", "object", Some("Inventory\\Avatars"), false),
            inv_record(
                "R-broken",
                "Lost",
                "object",
                Some("Inventory\\Missing"),
                false,
            ),
            inv_record("R-special", "Voice", "audio", None, false),
            inv_record("R-deleted", "Old", "object", Some("Inventory"), true),
        ]);
        root.open_all_records();
        assert!(root.inventory_all_records);

        let (order, categories, counts) = root.all_records_view();
        assert_eq!(counts.total, root.all_records.len());
        assert_eq!(counts.visible, 2);
        assert_eq!(counts.broken_path, 4);
        assert_eq!(counts.message_items, 2);
        assert_eq!(counts.special, 2);
        assert_eq!(counts.deleted, 2);
        assert_eq!(order.len(), counts.total);
        let ranks: Vec<u8> = order
            .iter()
            .map(|&index| categories[index].sort_rank())
            .collect();
        assert!(ranks.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(
            category_of(&mut root, "R-folder"),
            crate::inventory::RecordCategory::Visible
        );
        assert_eq!(
            category_of(&mut root, "R-broken"),
            crate::inventory::RecordCategory::BrokenPath
        );
        assert_eq!(
            category_of(&mut root, "R-special"),
            crate::inventory::RecordCategory::Special
        );
        assert_eq!(
            category_of(&mut root, "R-demo-attachment"),
            crate::inventory::RecordCategory::MessageItem
        );
        assert_eq!(
            category_of(&mut root, "R-demo-voice-msg"),
            crate::inventory::RecordCategory::MessageItem
        );
        assert_eq!(
            category_of(&mut root, "R-demo-icon"),
            crate::inventory::RecordCategory::Special
        );
        assert_eq!(
            category_of(&mut root, "R-deleted"),
            crate::inventory::RecordCategory::Deleted
        );
        // Blocks run BrokenPath -> MessageItem -> Special -> Deleted -> Visible.
        let blocks: Vec<crate::inventory::RecordCategory> = order
            .iter()
            .map(|&index| categories[index])
            .fold(Vec::new(), |mut blocks, category| {
                if blocks.last() != Some(&category) {
                    blocks.push(category);
                }
                blocks
            });
        assert_eq!(
            blocks,
            vec![
                crate::inventory::RecordCategory::BrokenPath,
                crate::inventory::RecordCategory::MessageItem,
                crate::inventory::RecordCategory::Special,
                crate::inventory::RecordCategory::Deleted,
                crate::inventory::RecordCategory::Visible,
            ]
        );

        root.all_records_filter = AllRecordsFilter::BrokenPath;
        root.all_records_list_view = None;
        let (order, categories, _) = root.all_records_view();
        assert_eq!(order.len(), counts.broken_path);
        assert!(
            order
                .iter()
                .all(|&index| categories[index] == crate::inventory::RecordCategory::BrokenPath)
        );

        root.all_records_filter = AllRecordsFilter::MessageItem;
        root.all_records_list_view = None;
        let (order, categories, _) = root.all_records_view();
        assert_eq!(order.len(), counts.message_items);
        assert!(
            order
                .iter()
                .all(|&index| categories[index] == crate::inventory::RecordCategory::MessageItem)
        );

        root.all_records_filter = AllRecordsFilter::All;
        root.all_records_search = "orphaned lamp".into();
        root.all_records_list_view = None;
        let (order, _, _) = root.all_records_view();
        let ids: Vec<&str> = order
            .iter()
            .map(|&index| root.all_records[index].id.as_str())
            .collect();
        assert_eq!(ids, vec!["R-demo-orphan"]);

        let folders = root.all_records_folders();
        assert!(folders.iter().any(|path| path == "Inventory"));
        assert!(folders.iter().any(|path| path == "Inventory\\Avatars"));
        assert!(!folders.iter().any(|path| path == "Inventory\\Missing"));

        // Search also matches tags, paths and ids.
        root.all_records_search = "message_id:MSG-demo-17".into();
        root.all_records_list_view = None;
        let (order, _, _) = root.all_records_view();
        assert_eq!(order.len(), 1);
        assert_eq!(root.all_records[order[0]].id, "R-demo-voice-msg");
    }

    #[test]
    fn move_and_repair_update_demo_records_and_reject_unsafe_targets() {
        let (mut root, _runtime) = demo_root();
        root.open_all_records();
        assert_eq!(
            Root::move_block_key(all_record(&root, "R-demo-attachment")),
            Some("all-records-move-message")
        );
        assert_eq!(
            Root::move_block_key(all_record(&root, "R-demo-orphan-dir")),
            Some("all-records-move-directory")
        );
        assert_eq!(
            Root::move_block_key(all_record(&root, "R-demo-orphan")),
            None
        );
        let mut tagged = inv_record("R-tagged", "Tagged", "object", Some("Inventory"), false);
        tagged.tags = vec!["message_item".into(), "message_id:MSG-1".into()];
        assert_eq!(
            Root::move_block_key(&tagged),
            Some("all-records-move-message")
        );
        let mut deleted_tagged = tagged.clone();
        deleted_tagged.is_deleted = true;
        assert_eq!(
            Root::move_block_key(&deleted_tagged),
            Some("all-records-move-deleted")
        );
        Arc::make_mut(&mut root.all_records).push(tagged.clone());
        root.all_records_revision = root.all_records_revision.wrapping_add(1);
        root.all_records_list_view = None;
        root.repair_all_record_path("R-tagged");
        assert!(
            root.all_records
                .iter()
                .all(|record| !(record.is_directory() && record.name == "Missing"))
        );

        // Repairing the deep orphan creates every missing folder in order.
        root.repair_all_record_path("R-demo-orphan");
        let reachable = crate::inventory::reachable_folders(&root.all_records);
        assert!(reachable.contains("Inventory\\Lost Folder"));
        assert!(reachable.contains("Inventory\\Lost Folder\\Lamps"));
        assert_eq!(
            category_of(&mut root, "R-demo-orphan"),
            crate::inventory::RecordCategory::Visible
        );

        // Repairing an orphan folder makes the folder and its child visible.
        root.repair_all_record_path("R-demo-orphan-dir");
        let reachable = crate::inventory::reachable_folders(&root.all_records);
        assert!(reachable.contains("Inventory\\Archive"));
        assert!(reachable.contains("Inventory\\Archive\\Old Projects"));
        assert_eq!(
            category_of(&mut root, "R-demo-orphan-dir"),
            crate::inventory::RecordCategory::Visible
        );
        assert_eq!(
            category_of(&mut root, "R-demo-orphan-child"),
            crate::inventory::RecordCategory::Visible
        );
        assert!(root.all_records.iter().any(|record| {
            record.is_directory()
                && record.name == "Archive"
                && record.path.as_deref() == Some("Inventory")
        }));

        // Move to a visible folder, then reject invalid destinations and special records.
        root.start_move_record("R-demo-orphan".into());
        assert!(matches!(root.dialog, Dialog::MoveRecord { .. }));
        root.move_all_record("R-demo-orphan".into(), "Inventory".into());
        assert!(matches!(root.dialog, Dialog::None));
        assert_eq!(
            all_record(&root, "R-demo-orphan").path.as_deref(),
            Some("Inventory")
        );
        root.move_all_record("R-demo-orphan".into(), "Inventory\\No Such Folder".into());
        assert_eq!(
            all_record(&root, "R-demo-orphan").path.as_deref(),
            Some("Inventory")
        );
        root.move_all_record("R-demo-attachment".into(), "Inventory".into());
        assert_eq!(all_record(&root, "R-demo-attachment").path, None);
        root.move_all_record("R-demo-orphan-dir".into(), "Inventory".into());
        assert_eq!(
            all_record(&root, "R-demo-orphan-dir").path.as_deref(),
            Some("Inventory\\Archive")
        );
    }

    #[test]
    fn delete_requires_three_stages_ack_and_phrase_then_removes_subtree() {
        let (mut root, _runtime) = demo_root();
        root.open_all_records();
        root.all_records_selected = Some("R-demo-orphan-child".into());
        let ids = root.delete_record_ids("R-demo-orphan-dir", true);
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&"R-demo-orphan-dir".to_string()));
        assert!(ids.contains(&"R-demo-orphan-child".to_string()));

        root.start_delete_all("R-demo-orphan-dir".into());
        assert!(matches!(
            root.dialog,
            Dialog::DeleteRecord {
                all_records: true,
                ..
            }
        ));
        assert_eq!(root.delete_stage, 1);
        root.delete_confirm = "DELETE".into();
        root.delete_ack = true;
        root.confirm_delete("R-demo-orphan-dir".into(), true);
        assert!(matches!(root.dialog, Dialog::DeleteRecord { .. }));
        assert!(
            root.all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan-dir")
        );

        root.delete_stage = 2;
        root.confirm_delete("R-demo-orphan-dir".into(), true);
        assert!(matches!(root.dialog, Dialog::DeleteRecord { .. }));

        root.delete_stage = 3;
        root.delete_ack = false;
        root.confirm_delete("R-demo-orphan-dir".into(), true);
        assert!(matches!(root.dialog, Dialog::DeleteRecord { .. }));

        root.delete_ack = true;
        root.delete_confirm = "NOPE".into();
        root.confirm_delete("R-demo-orphan-dir".into(), true);
        assert!(matches!(root.dialog, Dialog::DeleteRecord { .. }));
        assert!(
            root.all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan-dir")
        );

        root.delete_confirm = "DELETE".into();
        root.confirm_delete("R-demo-orphan-dir".into(), true);
        assert!(matches!(root.dialog, Dialog::None));
        assert!(
            !root
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan-dir")
        );
        assert!(
            !root
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan-child")
        );
        assert!(root.all_records_selected.is_none());
        assert_eq!(root.delete_stage, 1);
        assert!(!root.delete_ack);
        assert!(root.delete_confirm.is_empty());

        // The regular inventory deletion uses the same confirmation layers,
        // and refuses to run without its matching dialog.
        root.inventory_records = Arc::new(vec![inv_record(
            "R-folder",
            "Folder",
            "directory",
            Some("Inventory"),
            false,
        )]);
        assert_eq!(root.inventory_records.len(), 1);
        root.start_delete("R-folder".into());
        assert!(matches!(
            root.dialog,
            Dialog::DeleteRecord {
                all_records: false,
                ..
            }
        ));
        root.dialog = Dialog::None;
        root.delete_confirm = "DELETE".into();
        root.delete_ack = true;
        root.delete_stage = 3;
        root.confirm_delete("R-folder".into(), false);
        assert!(
            root.inventory_records
                .iter()
                .any(|record| record.id == "R-folder")
        );
        root.start_delete("R-folder".into());
        root.delete_confirm = "DELETE".into();
        root.delete_ack = true;
        root.delete_stage = 3;
        root.confirm_delete("R-folder".into(), false);
        assert!(
            !root
                .inventory_records
                .iter()
                .any(|record| record.id == "R-folder")
        );
    }

    #[test]
    fn demo_all_records_persists_edits_across_close_and_refresh() {
        let (mut root, _runtime) = demo_root();
        root.open_all_records();
        root.start_move_record("R-demo-orphan".into());
        root.move_all_record("R-demo-orphan".into(), "Inventory".into());
        root.close_all_records();
        assert!(!root.inventory_all_records);
        root.open_all_records();
        assert_eq!(
            all_record(&root, "R-demo-orphan").path.as_deref(),
            Some("Inventory")
        );

        root.start_delete_all("R-demo-attachment".into());
        root.delete_confirm = "DELETE".into();
        root.delete_ack = true;
        root.delete_stage = 3;
        root.confirm_delete("R-demo-attachment".into(), true);
        assert!(
            !root
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-attachment")
        );
        root.load_all_records();
        assert!(
            !root
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-attachment")
        );
        assert!(
            root.all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan")
        );
    }

    #[test]
    fn multi_select_delete_expands_dedupes_and_requires_confirmation() {
        let (mut root, _runtime) = demo_root();
        root.open_all_records();

        // Select all rows of the current filtered list.
        root.all_records_filter = AllRecordsFilter::BrokenPath;
        root.all_records_list_view = None;
        let (order, _, counts) = root.all_records_view();
        let visible_ids: Vec<String> = order
            .iter()
            .map(|&index| root.all_records[index].id.clone())
            .collect();
        root.select_all_visible_all_records();
        assert_eq!(root.all_records_checked.len(), counts.broken_path);
        assert!(
            visible_ids
                .iter()
                .all(|id| root.all_records_checked.contains(id))
        );
        assert!(root.all_records_selected.is_some());
        root.clear_all_records_selection();
        assert!(root.all_records_checked.is_empty());
        assert!(root.all_records_selected.is_none());

        // A folder, one of its children and a message item: the plan dedupes
        // the child and keeps descendants before the folder.
        for id in [
            "R-demo-orphan-dir",
            "R-demo-orphan-child",
            "R-demo-attachment",
        ] {
            root.all_records_checked.insert(id.into());
        }
        root.all_records_selected = Some("R-demo-orphan-child".into());
        root.start_delete_selected_many();
        assert!(matches!(root.dialog, Dialog::DeleteMany));
        assert_eq!(root.delete_many_roots.len(), 3);
        assert_eq!(root.delete_many_plan.len(), 3);
        let pos = |id: &str| {
            root.delete_many_plan
                .iter()
                .position(|candidate| candidate == id)
                .unwrap()
        };
        assert!(pos("R-demo-orphan-child") < pos("R-demo-orphan-dir"));
        assert!(pos("R-demo-attachment") < root.delete_many_plan.len());

        root.delete_stage = 2;
        root.delete_ack = true;
        root.delete_confirm = "DELETE".into();
        root.confirm_delete_many();
        assert!(matches!(root.dialog, Dialog::DeleteMany));

        root.delete_stage = 3;
        root.delete_ack = false;
        root.confirm_delete_many();
        assert!(matches!(root.dialog, Dialog::DeleteMany));

        root.delete_ack = true;
        root.delete_confirm = "NOPE".into();
        root.confirm_delete_many();
        assert!(matches!(root.dialog, Dialog::DeleteMany));

        root.delete_confirm = "DELETE".into();
        root.dialog = Dialog::None;
        root.confirm_delete_many();
        assert_eq!(root.delete_many_plan.len(), 3);
        assert!(
            root.all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan-dir")
        );

        root.dialog = Dialog::DeleteMany;
        root.confirm_delete_many();
        assert!(matches!(root.dialog, Dialog::None));
        assert!(root.delete_many_roots.is_empty());
        assert!(root.delete_many_plan.is_empty());
        for id in [
            "R-demo-orphan-dir",
            "R-demo-orphan-child",
            "R-demo-attachment",
        ] {
            assert!(
                !root.all_records.iter().any(|record| record.id == id),
                "{id} should be deleted"
            );
            assert!(!root.all_records_checked.contains(id));
        }
        assert!(root.all_records_selected.is_none());
    }

    #[test]
    fn all_records_events_honour_seq_and_clear_stale_selection() {
        let (mut root, _runtime) = demo_root();
        root.inventory_all_records = true;
        root.all_records_seq = 7;
        root.all_records_selected = Some("R-gone".into());
        root.all_records_loading = true;
        root.on_net(net::Event::AllRecords {
            seq: 7,
            records: vec![inv_record(
                "R-new",
                "New",
                "object",
                Some("Inventory"),
                false,
            )],
        });
        assert!(!root.all_records_loading);
        assert!(root.all_records_error.is_none());
        assert_eq!(root.all_records.len(), 1);
        assert!(root.all_records_selected.is_none());

        root.all_records_seq = 8;
        root.all_records_loading = true;
        root.on_net(net::Event::AllRecords {
            seq: 7,
            records: vec![inv_record(
                "R-stale",
                "Stale",
                "object",
                Some("Inventory"),
                false,
            )],
        });
        assert!(root.all_records_loading);
        assert_eq!(root.all_records[0].id, "R-new");

        root.on_net(net::Event::AllRecordsFailed {
            seq: 8,
            error: ApiError::Local("boom".into()),
        });
        assert!(!root.all_records_loading);
        assert_eq!(root.all_records_error.as_deref(), Some("boom"));

        // Stale action completions are ignored; a matching one keeps busy
        // until the refreshed list arrives.
        root.demo = false;
        root.all_records_seq = 8;
        root.all_records_action_seq = 5;
        root.all_records_busy = true;
        root.on_net(net::Event::RecordAction {
            seq: 4,
            kind: net::RecordActionKind::Move,
            error: None,
        });
        assert!(root.all_records_busy);
        root.on_net(net::Event::RecordAction {
            seq: 5,
            kind: net::RecordActionKind::Move,
            error: None,
        });
        assert!(root.all_records_busy);
        assert!(root.all_records_loading);
        assert_eq!(root.all_records_seq, 9);
        root.on_net(net::Event::AllRecords {
            seq: 9,
            records: vec![inv_record(
                "R-final",
                "Final",
                "object",
                Some("Inventory"),
                false,
            )],
        });
        assert!(!root.all_records_busy);
        assert!(!root.all_records_loading);
        root.demo = true;

        // Leaving the Inventory page clears the all-records view again.
        root.inventory_records = Arc::new(vec![inv_record(
            "R-new",
            "New",
            "object",
            Some("Inventory"),
            false,
        )]);
        root.clear_inventory_caches();
        assert!(!root.inventory_all_records);
        assert!(root.all_records.is_empty());
        assert_eq!(root.all_records_filter, AllRecordsFilter::All);
    }
}

#[cfg(test)]
mod ram_secondary_tests;
#[cfg(test)]
mod ram_social_tests;
