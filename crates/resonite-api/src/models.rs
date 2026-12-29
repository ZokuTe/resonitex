//! Wire models for the public Resonite (SkyFrost) API.
//!
//! The API is explicitly unstable; every model here is permissive about
//! unknown fields and missing optional data.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, TimeZone, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// One entry of a user's profile. Most fields are optional because the API
/// only includes what the user has actually filled in.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub tagline: Option<String>,
    #[serde(default)]
    pub pronouns: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub links: Vec<ProfileLink>,
    #[serde(default, deserialize_with = "null_default")]
    pub display_badges: Vec<Value>,
    /// Unknown profile fields are sent back unchanged by `PUT /profile`.
    #[serde(flatten, default)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileLink {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

impl Profile {
    /// The resources server serves an asset by hash, without the `resdb:///`
    /// prefix and without the file extension.
    pub fn icon_asset_url(&self) -> Option<String> {
        let raw = self.icon_url.as_deref()?;
        if raw.starts_with("http://") || raw.starts_with("https://") {
            return Some(raw.to_string());
        }
        let hash = raw
            .trim_start_matches("resdb:///")
            .split('/')
            .next()
            .unwrap_or_default();
        let hash = hash.split('.').next().unwrap_or(hash);
        (!hash.is_empty()).then(|| format!("https://assets.resonite.com/{hash}"))
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub normalized_username: Option<String>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub registration_date: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "null_default")]
    pub is_verified: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_active_supporter: bool,
    #[serde(default, rename = "2fa_login")]
    pub two_factor_login: Option<bool>,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, deserialize_with = "null_default")]
    pub tags: Vec<String>,
}

impl User {
    pub fn display_name(&self) -> &str {
        self.profile
            .as_ref()
            .and_then(|p| p.display_name.as_deref())
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.username)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum ContactStatus {
    None,
    SearchResult,
    Requested,
    Ignored,
    Blocked,
    Accepted,
    #[default]
    #[serde(other)]
    Unknown,
}

impl ContactStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::None | Self::Unknown => "Not a contact",
            Self::SearchResult => "Search result",
            Self::Requested => "Request",
            Self::Ignored => "Ignored",
            Self::Blocked => "Blocked",
            Self::Accepted => "Contact",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    /// The other user's id.
    pub id: String,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub contact_username: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub contact_status: ContactStatus,
    #[serde(default, deserialize_with = "null_default")]
    pub is_accepted: bool,
    #[serde(default)]
    pub profile: Option<Profile>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub latest_message_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_status")]
    pub user_status: Option<Status>,
}

impl Contact {
    pub fn username(&self) -> &str {
        self.contact_username.as_deref().unwrap_or(&self.id)
    }

    pub fn display_name(&self) -> &str {
        self.profile
            .as_ref()
            .and_then(|p| p.display_name.as_deref())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.username())
    }

    /// True when the other party has us added (so a friendship exists).
    pub fn is_friend(&self) -> bool {
        self.is_accepted && matches!(self.contact_status, ContactStatus::Accepted)
    }

    /// True when they added us but we have not accepted yet.
    pub fn is_incoming_request(&self) -> bool {
        self.is_accepted && matches!(self.contact_status, ContactStatus::Requested)
    }

    /// True when we added them but they have not accepted yet.
    pub fn is_outgoing_request(&self) -> bool {
        matches!(self.contact_status, ContactStatus::Accepted) && !self.is_accepted
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum OnlineStatus {
    Invisible,
    Away,
    Busy,
    Online,
    Sociable,
    #[default]
    #[serde(other)]
    Offline,
}

impl OnlineStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Offline => "Offline",
            Self::Invisible => "Invisible",
            Self::Away => "Away",
            Self::Busy => "Busy",
            Self::Online => "Online",
            Self::Sociable => "Looking to socialize",
        }
    }

    pub fn is_online(self) -> bool {
        !matches!(self, Self::Offline | Self::Invisible)
    }

    /// Stable settings key; unlike `label` it is never localized.
    pub fn code(self) -> &'static str {
        match self {
            Self::Invisible => "invisible",
            Self::Away => "away",
            Self::Busy => "busy",
            Self::Online => "online",
            Self::Sociable => "sociable",
            Self::Offline => "offline",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "invisible" => Self::Invisible,
            "away" => Self::Away,
            "busy" => Self::Busy,
            "sociable" => Self::Sociable,
            "offline" => Self::Offline,
            _ => Self::Online,
        }
    }

    /// The spelling used by `BroadcastStatus` and `RequestStatus`.
    pub fn wire_name(self) -> &'static str {
        match self {
            Self::Invisible => "Invisible",
            Self::Away => "Away",
            Self::Busy => "Busy",
            Self::Online => "Online",
            Self::Sociable => "Sociable",
            Self::Offline => "Offline",
        }
    }

    pub fn rank(self) -> u8 {
        match self {
            Self::Sociable => 0,
            Self::Online => 1,
            Self::Away => 2,
            Self::Busy => 3,
            Self::Invisible => 4,
            Self::Offline => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum SessionType {
    GraphicalClient,
    ChatClient,
    Headless,
    Bot,
    #[default]
    #[serde(other)]
    Unknown,
}

impl SessionType {
    pub fn label(self) -> &'static str {
        match self {
            Self::GraphicalClient => "In game",
            Self::ChatClient => "Chat client",
            Self::Headless => "Headless",
            Self::Bot => "Bot",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    #[serde(default, deserialize_with = "null_default")]
    pub session_hash: String,
    #[serde(default)]
    pub access_level: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub session_hidden: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_host: bool,
    #[serde(default)]
    pub broadcast_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub user_id: String,
    #[serde(default)]
    pub user_session_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub session_type: SessionType,
    #[serde(default, deserialize_with = "null_default")]
    pub is_mobile: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_present: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub online_status: OnlineStatus,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub last_status_change: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub last_presence_timestamp: Option<DateTime<Utc>>,
    #[serde(default)]
    pub compatibility_hash: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub hash_salt: String,
    #[serde(default)]
    pub app_version: Option<String>,
    #[serde(default)]
    pub output_device: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub sessions: Vec<SessionMeta>,
    #[serde(default, deserialize_with = "null_default")]
    pub current_session_index: i32,
}

/// A public or unlisted Resonite session (a world instance).
///
/// The API uses both `sessionId` and the older `id` spelling depending on the
/// endpoint; all nested collections are null-tolerant for the same reason.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(default, alias = "id", alias = "sessionID")]
    pub session_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub normalized_session_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub host_username: Option<String>,
    #[serde(default)]
    pub host_user_id: Option<String>,
    #[serde(default)]
    pub host_machine_id: Option<String>,
    #[serde(default)]
    pub universe_id: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub active_users: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub joined_users: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub total_joined_users: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub total_active_users: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub min_active_users: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_users: u32,
    #[serde(default)]
    pub access_level: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub has_ended: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_valid: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub headless_host: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub mobile_friendly: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub hide_from_listing: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub away_kick_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub session_users: Vec<SessionUser>,
    #[serde(default, deserialize_with = "null_default")]
    pub session_urls: Vec<String>,
    #[serde(default)]
    pub corresponding_world_id: Option<WorldRef>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub last_update: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub session_begin_time: Option<DateTime<Utc>>,
    #[serde(default)]
    pub broadcast_key: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUser {
    #[serde(default, alias = "userID", alias = "userId")]
    pub user_id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub is_present: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub output_device: u32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldRef {
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub record_id: Option<String>,
}

impl Session {
    pub fn id(&self) -> &str {
        self.session_id.as_deref().unwrap_or_default()
    }

    pub fn name(&self) -> &str {
        self.name
            .as_deref()
            .filter(|n| !n.is_empty())
            .unwrap_or("Session")
    }

    pub fn host(&self) -> &str {
        self.host_username
            .as_deref()
            .or(self.host_user_id.as_deref())
            .unwrap_or("Unknown host")
    }

    pub fn is_live(&self) -> bool {
        self.is_valid && !self.has_ended
    }

    pub fn is_public(&self) -> bool {
        self.access_level
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("anyone"))
    }

    pub fn access_label(&self) -> &str {
        match self.access_level.as_deref() {
            Some("Anyone") | Some("anyone") => "Public",
            Some("RegisteredUsers") | Some("registeredUsers") => "Registered users",
            Some("ContactsPlus") | Some("contactsPlus") => "Contacts+",
            Some("Contacts") | Some("contacts") => "Contacts only",
            Some("LAN") | Some("lan") => "LAN",
            Some("Private") | Some("private") => "Private",
            Some(other) if !other.is_empty() => other,
            _ => "Unknown",
        }
    }

    pub fn thumbnail(&self) -> Option<String> {
        self.thumbnail_url.as_deref().and_then(asset_url)
    }

    pub fn world_ref(&self) -> Option<(&str, &str)> {
        let world = self.corresponding_world_id.as_ref()?;
        Some((world.owner_id.as_deref()?, world.record_id.as_deref()?))
    }

    pub fn user_count(&self) -> u32 {
        let users = self.session_users.len() as u32;
        users.max(self.total_active_users).max(self.active_users)
    }

    pub fn session_url(&self) -> Option<String> {
        self.session_id
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(|id| format!("ressession:///{id}"))
    }
}

/// Request body for `POST /records/pagedSearch`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldSearch {
    #[serde(default)]
    pub required_tags: Vec<String>,
    #[serde(default)]
    pub optional_tags: Vec<String>,
    #[serde(default)]
    pub excluded_tags: Vec<String>,
    pub sort_direction: String,
    pub sort_by: String,
    pub count: u32,
    pub offset: u32,
    pub record_type: String,
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub only_featured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_to: Option<String>,
    #[serde(default, rename = "byOwner", skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
}

impl Default for WorldSearch {
    fn default() -> Self {
        Self {
            required_tags: Vec::new(),
            optional_tags: Vec::new(),
            excluded_tags: Vec::new(),
            sort_direction: "Descending".into(),
            sort_by: "LastUpdateDate".into(),
            count: 20,
            offset: 0,
            record_type: "world".into(),
            private: false,
            only_featured: false,
            submitted_to: None,
            owner_id: None,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldSearchResponse {
    #[serde(default, deserialize_with = "null_default")]
    pub records: Vec<Record>,
    #[serde(default, deserialize_with = "null_default")]
    pub has_more_results: bool,
}

/// A group the signed-in user belongs to. `id` is the group id (`G-…`).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub group_name: Option<String>,
    #[serde(default)]
    pub is_migrated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum MessageType {
    Text,
    Object,
    Sound,
    SessionInvite,
    InviteRequest,
    CreditTransfer,
    SugarCubes,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: String,
    pub sender_id: String,
    pub recipient_id: String,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub sender_user_session_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub message_type: MessageType,
    #[serde(deserialize_with = "de_content", default)]
    pub content: Value,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub send_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub last_update_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub read_time: Option<DateTime<Utc>>,
    #[serde(default)]
    pub is_migrated: bool,
}

/// `content` is a plain string for text messages and a JSON-encoded string for
/// structured messages (invites, objects, sounds). Keep it unparsed here so a
/// text message that happens to look like JSON is never mangled.
fn de_content<'de, D>(deserializer: D) -> Result<Value, D::Error>
where
    D: Deserializer<'de>,
{
    Value::deserialize(deserializer)
}

/// The live API sends explicit `null` for absent values; models should fall
/// back to their default instead of rejecting the whole object.
fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// C# `DateTime.MinValue` is sent as `"0001-01-01T00:00:00"` (no offset) by
/// several contact endpoints. Accepting only RFC 3339 rejects the entire
/// contact list, so parse permissively and treat the sentinel as "never".
fn de_optional_time<'de, D>(deserializer: D) -> Result<Option<DateTime<Utc>>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(raw.as_deref().and_then(parse_api_time))
}

/// `userStatus` is optional and can arrive as `null`, `{}` (the server's
/// placeholder for "no status attached"), or a full status object. A malformed
/// placeholder must not fail deserialization of the entire contact, which
/// would drop live contact updates and reconnect snapshots.
fn de_optional_status<'de, D>(deserializer: D) -> Result<Option<Status>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<Value>::deserialize(deserializer)?;
    Ok(raw.and_then(|value| serde_json::from_value::<Status>(value).ok()))
}

fn parse_api_time(raw: &str) -> Option<DateTime<Utc>> {
    let raw = raw.trim();
    if raw.is_empty() || raw.starts_with("0001-01-01") {
        return None;
    }
    if let Ok(time) = DateTime::parse_from_rfc3339(raw) {
        return Some(time.with_timezone(&Utc));
    }
    for format in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            if naive.date().year() <= 1 {
                return None;
            }
            return Some(Utc.from_utc_datetime(&naive));
        }
    }
    None
}

impl Message {
    pub fn is_outgoing(&self, me: &str) -> bool {
        self.sender_id == me
    }

    pub fn is_incoming(&self, me: &str) -> bool {
        self.sender_id != me
    }

    pub fn counter_party(&self, me: &str) -> &str {
        if self.sender_id == me {
            &self.recipient_id
        } else {
            &self.sender_id
        }
    }

    pub fn sent_at(&self) -> Option<DateTime<Utc>> {
        self.send_time.or(self.last_update_time)
    }

    pub fn text(&self) -> Option<&str> {
        match (&self.message_type, &self.content) {
            (MessageType::Text, Value::String(s)) => Some(s),
            _ => None,
        }
    }

    pub fn invite(&self) -> Option<SessionInvite> {
        if self.message_type != MessageType::SessionInvite {
            return None;
        }
        match &self.content {
            Value::String(s) => serde_json::from_str(s).ok(),
            Value::Object(_) => serde_json::from_value(self.content.clone()).ok(),
            _ => None,
        }
    }

    /// A short single-line description for conversation lists.
    pub fn preview(&self) -> String {
        match self.message_type {
            MessageType::Text => self
                .text()
                .unwrap_or_default()
                .split('\n')
                .next()
                .unwrap_or_default()
                .to_string(),
            MessageType::SessionInvite => self
                .invite()
                .and_then(|i| i.name)
                .map(|n| format!("Session invite · {n}"))
                .unwrap_or_else(|| "Session invite".into()),
            MessageType::Sound => "Voice message".into(),
            MessageType::Object => "Sent an item".into(),
            MessageType::InviteRequest => "Asked to join".into(),
            MessageType::CreditTransfer => "Credit transfer".into(),
            _ => "Message".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInvite {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub host_username: Option<String>,
    #[serde(default)]
    pub host_user_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub session_urls: Vec<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub access_level: Option<String>,
    #[serde(default)]
    pub active_users: Option<u32>,
    #[serde(default)]
    pub max_users: Option<u32>,
}

/// The session payload returned by `POST /userSessions`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    pub user_id: String,
    pub token: String,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub expire: Option<DateTime<Utc>>,
    #[serde(default)]
    pub secret_machine_id: Option<String>,
    #[serde(default)]
    pub remember_me: Option<bool>,
}

impl LoginResponse {
    pub fn authorization(&self) -> String {
        format!("res {}:{}", self.user_id, self.token)
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    #[serde(default)]
    pub steam_app_id: Option<String>,
    #[serde(default)]
    pub wiki: Option<String>,
    #[serde(default)]
    pub support_url: Option<String>,
    #[serde(default)]
    pub studio_name_short: Option<String>,
    #[serde(default)]
    pub studio_name_long: Option<String>,
}

/// Query for public sessions.
#[derive(Debug, Clone, Default)]
pub struct SessionQuery {
    pub name: Option<String>,
    pub host_name: Option<String>,
    pub host_id: Option<String>,
    pub min_active_users: Option<u32>,
    pub include_ended: bool,
    pub include_empty_headless: bool,
}

impl SessionQuery {
    pub fn to_query(&self) -> Vec<(String, String)> {
        let mut q = Vec::new();
        if let Some(name) = self.name.as_ref().filter(|s| !s.trim().is_empty()) {
            q.push(("name".into(), name.trim().to_string()));
        }
        if let Some(host) = self.host_name.as_ref().filter(|s| !s.trim().is_empty()) {
            q.push(("hostName".into(), host.trim().to_string()));
        }
        if let Some(host) = self.host_id.as_ref().filter(|s| !s.trim().is_empty()) {
            q.push(("hostId".into(), host.trim().to_string()));
        }
        if let Some(min) = self.min_active_users {
            q.push(("minActiveUsers".into(), min.to_string()));
        }
        q.push(("includeEnded".into(), self.include_ended.to_string()));
        q.push((
            "includeEmptyHeadless".into(),
            self.include_empty_headless.to_string(),
        ));
        q
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_registration_date_parses() {
        let user: User = serde_json::from_str(
            r#"{"id":"U-a","username":"alice","registrationDate":"2024-03-02T18:20:00Z"}"#,
        )
        .unwrap();
        assert_eq!(
            user.registration_date.unwrap().to_rfc3339(),
            "2024-03-02T18:20:00+00:00"
        );
        let user: User = serde_json::from_str(r#"{"id":"U-b","username":"bob"}"#).unwrap();
        assert!(user.registration_date.is_none());
    }

    #[test]
    fn contact_shapes() {
        let c: Contact = serde_json::from_str(
            r#"{
                "id": "U-abc",
                "ownerId": "U-me",
                "contactUsername": "alice",
                "contactStatus": "Requested",
                "isAccepted": true,
                "latestMessageTime": "2026-12-09T12:00:00.1234567Z",
                "profile": {"iconUrl":"resdb:///abc.webp", "displayName": "Alice"}
            }"#,
        )
        .unwrap();
        assert!(c.is_incoming_request());
        assert_eq!(c.display_name(), "Alice");
        assert_eq!(
            c.profile.unwrap().icon_asset_url().as_deref(),
            Some("https://assets.resonite.com/abc")
        );
    }

    #[test]
    fn empty_contact_user_status_is_ignored_without_failing_the_contact() {
        let contact: Contact = serde_json::from_str(
            r#"{"id":"U-abc","contactUsername":"alice","contactStatus":"Accepted",
                "isAccepted":true,"userStatus":{}}"#,
        )
        .expect("contact with placeholder status");
        assert_eq!(contact.id, "U-abc");
        assert!(contact.user_status.is_none());

        let contact: Contact = serde_json::from_str(
            r#"{"id":"U-abc","contactUsername":"alice","contactStatus":"Accepted",
                "isAccepted":true,"userStatus":{"userId":"U-abc","onlineStatus":"Away"}}"#,
        )
        .expect("contact with status");
        assert_eq!(
            contact.user_status.map(|status| status.online_status),
            Some(OnlineStatus::Away)
        );
    }

    #[test]
    fn online_status_codes_are_stable() {
        for status in [
            OnlineStatus::Invisible,
            OnlineStatus::Away,
            OnlineStatus::Busy,
            OnlineStatus::Online,
            OnlineStatus::Sociable,
        ] {
            assert_eq!(OnlineStatus::from_code(status.code()), status);
            assert!(!status.wire_name().is_empty());
        }
        assert_eq!(OnlineStatus::Busy.wire_name(), "Busy");
        assert_eq!(
            OnlineStatus::from_code("invisible"),
            OnlineStatus::Invisible
        );
    }

    #[test]
    fn message_content_is_parsed() {
        let m: Message = serde_json::from_str(
            r#"{
                "id":"MSG-1","senderId":"U-a","recipientId":"U-b",
                "messageType":"SessionInvite","sendTime":"2026-12-09T12:00:00Z",
                "content":"{\"name\":\"Test World\",\"sessionId\":\"S-1\",\"sessionUrls\":[\"lnl-nat://x\"]}"
            }"#,
        )
        .unwrap();
        assert_eq!(m.invite().unwrap().name.as_deref(), Some("Test World"));
        assert!(m.is_outgoing("U-a"));
    }

    #[test]
    fn text_message() {
        let m: Message = serde_json::from_str(
            r#"{"id":"MSG-2","senderId":"U-a","recipientId":"U-b","messageType":"Text",
                "sendTime":"2026-12-09T12:00:00.1234567Z","content":"hello\nthere"}"#,
        )
        .unwrap();
        assert_eq!(m.text(), Some("hello\nthere"));
        assert_eq!(m.preview(), "hello");
        assert!(m.sent_at().is_some());
    }

    #[test]
    fn nulls_fall_back_to_defaults() {
        let status: Status = serde_json::from_str(
            r#"{"userId":"U-a","hashSalt":null,"onlineStatus":null,"sessionType":null,
                "sessions":null,"currentSessionIndex":null,"isPresent":null}"#,
        )
        .unwrap();
        assert!(status.sessions.is_empty());
        assert_eq!(status.online_status, OnlineStatus::Offline);
        assert_eq!(status.hash_salt, "");

        let message: Message = serde_json::from_str(
            r#"{"id":"x","senderId":"a","recipientId":"b","messageType":null,"content":null}"#,
        )
        .unwrap();
        assert_eq!(message.message_type, MessageType::Unknown);
    }

    #[test]
    fn min_value_timestamps_are_treated_as_never() {
        let contact: Contact = serde_json::from_str(
            r#"{"id":"U-a","contactUsername":"a","contactStatus":"Accepted",
                "isAccepted":true,"latestMessageTime":"0001-01-01T00:00:00"}"#,
        )
        .unwrap();
        assert!(contact.latest_message_time.is_none());

        let contact: Contact = serde_json::from_str(
            r#"{"id":"U-a","contactUsername":"a","contactStatus":"Accepted",
                "isAccepted":true,"latestMessageTime":"2026-05-10T23:45:23.9129074Z"}"#,
        )
        .unwrap();
        assert!(contact.latest_message_time.is_some());
    }

    #[test]
    fn unknown_enum_values_survive() {
        let m: Message = serde_json::from_str(
            r#"{"id":"x","senderId":"a","recipientId":"b","messageType":"SomeFutureType","content":"?"}"#,
        )
        .unwrap();
        assert_eq!(m.message_type, MessageType::Unknown);
    }

    #[test]
    fn record_size_falls_back_to_the_upload_tag() {
        let record: Record = serde_json::from_str(
            r#"{"id":"R-1","name":"notes.txt","recordType":"object",
                "tags":["resonitex_file_size:22"],"assetManifest":null}"#,
        )
        .unwrap();
        assert_eq!(record.size_bytes(), 22);
    }

    #[test]
    fn record_accepts_null_manifest_and_rich_names() {
        let record: Record = serde_json::from_str(
            r#"{
                "id":"R-1","ownerId":"U-me","assetUri":"resdb:///a.brson",
                "name":"Inventory link to <b>AI</b>","recordType":"object",
                "assetManifest":null,"tags":["message_item"],
                "thumbnailUri":"resdb:///b.webp"
            }"#,
        )
        .unwrap();
        assert!(record.asset_manifest.is_empty());
        assert_eq!(record.kind(), RecordKind::Object);
        assert_eq!(
            record.thumbnail_url().as_deref(),
            Some("https://assets.resonite.com/b")
        );
    }
}

/// A Resonite cloud record: inventory directory, object, world, link, audio
/// clip or texture. Fields are permissive because the API omits most of them
/// for directories and links.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub owner_name: Option<String>,
    #[serde(default)]
    pub asset_uri: Option<String>,
    #[serde(default)]
    pub thumbnail_uri: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub record_type: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub version: Option<RecordVersion>,
    #[serde(default, deserialize_with = "null_default")]
    pub asset_manifest: Vec<DBAsset>,
    #[serde(default, deserialize_with = "null_default")]
    pub is_public: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_for_patrons: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_listed: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_read_only: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_deleted: bool,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub creation_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub last_modification_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "de_optional_time")]
    pub first_publish_time: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "null_default")]
    pub visits: u64,
    #[serde(default, deserialize_with = "null_default")]
    pub rating: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub random_order: u32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordVersion {
    #[serde(default)]
    pub global_version: u64,
    #[serde(default)]
    pub local_version: u64,
    #[serde(default)]
    pub last_modifying_user_id: Option<String>,
    #[serde(default)]
    pub last_modifying_machine_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DBAsset {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub bytes: u64,
}

impl Record {
    pub fn kind(&self) -> RecordKind {
        RecordKind::from_wire(self.record_type.as_deref().unwrap_or_default())
    }

    pub fn is_directory(&self) -> bool {
        self.kind() == RecordKind::Directory
    }

    pub fn is_link(&self) -> bool {
        self.kind() == RecordKind::Link
    }

    pub fn is_audio(&self) -> bool {
        self.kind() == RecordKind::Audio
    }

    pub fn asset_url(&self) -> Option<String> {
        asset_url(self.asset_uri.as_deref()?)
    }

    pub fn thumbnail_url(&self) -> Option<String> {
        asset_url(self.thumbnail_uri.as_deref()?)
    }

    /// Sum of the manifest is the closest thing to a file size the API gives
    /// for object records; single-asset records can fall back to the manifest.
    pub fn size_bytes(&self) -> u64 {
        let manifest: u64 = self.asset_manifest.iter().map(|asset| asset.bytes).sum();
        if manifest > 0 {
            return manifest;
        }
        // The records list omits `assetManifest`, so uploaded files carry
        // their source size in a tag as a stable fallback.
        self.tags
            .iter()
            .find_map(|tag| tag.strip_prefix("resonitex_file_size:"))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    }

    /// The actual user file inside an object wrapper, when Resonite tagged it.
    /// Generic file attachments carry `raw_file_asset:resdb:///...` in tags.
    pub fn raw_file_uri(&self) -> Option<String> {
        self.tags.iter().find_map(|tag| {
            tag.strip_prefix("raw_file_asset:")
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
    }

    pub fn image_uri(&self) -> Option<String> {
        if self.kind() == RecordKind::Texture {
            return self.asset_uri.clone();
        }
        if self.tags.iter().any(|tag| tag == "image") {
            if let Some(uri) = self.tags.iter().find_map(|tag| {
                tag.strip_prefix("texture_asset:")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            }) {
                return Some(uri);
            }
            return self.thumbnail_uri.clone();
        }
        None
    }

    /// Resolved asset-host URL for the original image, when the record is an
    /// image object. Unlike `image_uri`, this is ready for the image loader.
    pub fn image_url(&self) -> Option<String> {
        self.image_uri().and_then(|uri| asset_url(&uri))
    }

    /// The best URL to hand to a download dialog.
    pub fn download_uri(&self) -> Option<String> {
        self.raw_file_uri()
            .or_else(|| self.image_uri())
            .or_else(|| self.asset_uri.clone())
    }

    pub fn download_name(&self) -> String {
        let mut name = self.name.trim().to_string();
        if name.is_empty() {
            name = self.id.clone();
        }
        let uri = self.download_uri().unwrap_or_default();
        let ext = extension_of(&uri);
        let has_ext = std::path::Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| !e.is_empty());
        if !has_ext && let Some(ext) = ext {
            name.push('.');
            name.push_str(&ext);
        }
        name
    }

    pub fn resrec_url(&self) -> Option<String> {
        let owner = self.owner_id.as_deref()?;
        Some(format!("resrec:///{owner}/{}", self.id))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    Directory,
    Object,
    World,
    Link,
    Audio,
    Texture,
    Unknown,
}

impl RecordKind {
    pub fn from_wire(value: &str) -> Self {
        match value {
            "directory" => Self::Directory,
            "object" => Self::Object,
            "world" => Self::World,
            "link" => Self::Link,
            "audio" => Self::Audio,
            "texture" => Self::Texture,
            _ => Self::Unknown,
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            Self::Directory => "directory",
            Self::Object => "object",
            Self::World => "world",
            Self::Link => "link",
            Self::Audio => "audio",
            Self::Texture => "texture",
            Self::Unknown => "unknown",
        }
    }
}

/// `resdb:///hash.ext` is served by the assets host with the extension stripped:
/// `https://assets.resonite.com/hash`. Plain https URLs pass through.
pub fn asset_url(uri: &str) -> Option<String> {
    let raw = uri.trim();
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Some(raw.to_string());
    }
    if let Some(rest) = raw.strip_prefix("resdb://") {
        let hash = rest
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or_default()
            .split('.')
            .next()
            .unwrap_or_default();
        if !hash.is_empty() && hash.len() <= 256 {
            return Some(format!("https://assets.resonite.com/{hash}"));
        }
    }
    None
}

pub fn extension_of(uri: &str) -> Option<String> {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    let name = path.rsplit('/').next().unwrap_or(path);
    let (_, ext) = name.rsplit_once('.')?;
    let clean: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(16)
        .collect::<String>()
        .to_ascii_lowercase();
    (!clean.is_empty()).then_some(clean)
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageQuota {
    #[serde(default)]
    pub used_bytes: u64,
    #[serde(default)]
    pub quota_bytes: u64,
    #[serde(default)]
    pub full_quota_bytes: u64,
}

impl StorageQuota {
    pub fn ceiling(&self) -> u64 {
        self.full_quota_bytes.max(self.quota_bytes)
    }

    pub fn fraction(&self) -> f32 {
        let ceiling = self.ceiling();
        if ceiling == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / ceiling as f64).clamp(0.0, 1.0) as f32
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadPlan {
    pub hash: String,
    pub id: String,
    pub owner_id: String,
    pub total_bytes: u64,
    pub chunk_size: u64,
    pub total_chunks: u64,
    pub upload_state: String,
    pub upload_endpoint: String,
    pub upload_key: String,
    pub is_direct_upload: bool,
    pub max_upload_concurrency: u64,
    /// Timestamp that the upload signature was issued for.
    pub created_on: String,
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub chunks: Option<Vec<UploadedChunk>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadedChunk {
    pub index: u64,
    pub key: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreprocessDiff {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub is_uploaded: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetInfo {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub is_free: bool,
    #[serde(default)]
    pub variants: Vec<String>,
}

#[cfg(test)]
mod worlds_and_sessions {
    use super::*;
    use serde_json::json;

    #[test]
    fn session_accepts_real_session_shape() {
        let session: Session = serde_json::from_value(json!({
            "sessionId": "S-1",
            "name": "Test world",
            "description": "A place",
            "hostUserId": "U-host",
            "hostUsername": "Host",
            "thumbnailUrl": "https://thumbnails.resonite.com/abc.webp",
            "activeUsers": 2,
            "joinedUsers": 2,
            "totalJoinedUsers": 5,
            "totalActiveUsers": 2,
            "maxUsers": 16,
            "accessLevel": "Anyone",
            "hasEnded": false,
            "isValid": true,
            "headlessHost": true,
            "mobileFriendly": false,
            "tags": ["social", "res"],
            "sessionUsers": [
                { "userID": "U-host", "username": "Host", "isPresent": true, "outputDevice": 0 }
            ],
            "sessionURLs": ["lnl-nat://x"],
            "correspondingWorldId": { "ownerId": "U-owner", "recordId": "R-world" },
            "lastUpdate": "2026-12-10T01:17:55.1658803Z",
            "sessionBeginTime": "2026-11-05T02:05:43.5856615Z"
        }))
        .unwrap();

        assert_eq!(session.id(), "S-1");
        assert!(session.is_live());
        assert_eq!(session.access_label(), "Public");
        assert_eq!(session.user_count(), 2);
        assert_eq!(session.world_ref(), Some(("U-owner", "R-world")));
        assert!(session.thumbnail().is_some());
        assert_eq!(session.session_users[0].user_id.as_deref(), Some("U-host"));
    }

    #[test]
    fn world_search_uses_the_paged_search_wire_shape() {
        let search = WorldSearch {
            count: 60,
            offset: 120,
            owner_id: Some("U-me".into()),
            ..WorldSearch::default()
        };
        let wire = serde_json::to_value(&search).unwrap();
        assert_eq!(wire["recordType"], "world");
        assert_eq!(wire["count"], 60);
        assert_eq!(wire["offset"], 120);
        assert_eq!(wire["byOwner"], "U-me");
        assert!(wire.get("ownerId").is_none());
        assert_eq!(wire["onlyFeatured"], false);
        assert_eq!(wire["private"], false);
        assert!(wire.get("submittedTo").is_none());
    }

    #[test]
    fn featured_world_search_uses_the_public_only_featured_shape() {
        let search = WorldSearch {
            only_featured: true,
            submitted_to: Some("G-Resonite".into()),
            sort_by: "FirstPublishTime".into(),
            optional_tags: vec!["cozy".into()],
            ..WorldSearch::default()
        };
        let wire = serde_json::to_value(&search).unwrap();
        assert_eq!(wire["onlyFeatured"], true);
        assert_eq!(wire["private"], false);
        assert_eq!(wire["submittedTo"], "G-Resonite");
        assert_eq!(wire["sortBy"], "FirstPublishTime");
        assert_eq!(wire["optionalTags"], serde_json::json!(["cozy"]));
        assert_eq!(wire["requiredTags"], serde_json::json!([]));
        assert_eq!(wire["excludedTags"], serde_json::json!([]));
    }
}
