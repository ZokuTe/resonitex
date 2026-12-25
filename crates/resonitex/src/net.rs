//! Backend actor: HTTP calls, the SignalR connection, and command handling.
//!
//! The UI never touches the network directly. It sends [`Command`]s and
//! receives [`Event`]s, which keeps all blocking or async work off the render
//! thread and gives one place to reason about reconnects.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Utc};
use resonite_api::http::OnlineStats;
use resonite_api::models::PlatformInfo;
use resonite_api::models::{
    Contact, ContactStatus, Message, OnlineStatus, Record, RecordKind, Session, SessionQuery,
    Status, StorageQuota, User, WorldSearch,
};
use resonite_api::status::{StatusFeed, SteamNewsItem};
use resonite_api::{Auth, Client, Error as ApiError, Hub, HubEvent};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::prefs::StoredAuth;

#[derive(Debug)]
pub enum Command {
    Login {
        username: String,
        password: String,
        totp: Option<String>,
        machine_id: String,
    },
    Resume {
        auth: StoredAuth,
    },
    KeepAlive,
    Logout,
    RefreshContacts,
    LoadThread {
        peer_id: String,
    },
    SendText {
        peer_id: String,
        body: String,
        id: String,
        at: DateTime<Utc>,
    },
    SendMedia {
        peer_id: String,
        id: String,
        at: DateTime<Utc>,
        upload: crate::inventory::InventoryUpload,
        kind: crate::inventory::MessageMediaKind,
    },
    MarkRead {
        peer_id: String,
        ids: Vec<String>,
    },
    ContactAction {
        peer_id: String,
        username: String,
        action: ContactAction,
    },
    SearchUsers {
        query: String,
    },
    RefreshStats,
    UpdateProfile {
        tagline: Option<String>,
        description: Option<String>,
    },
    LoadUserWorlds {
        seq: u64,
        user_id: String,
    },
    Ping,
    SetOnlineStatus(OnlineStatus),
    HeartbeatStatus,
    LoadInventory {
        owner: String,
        path: String,
    },
    OpenInventoryLink {
        owner: String,
        target: String,
    },
    RefreshStorage,
    CreateFolder {
        path: String,
        name: String,
    },
    DeleteRecord {
        path: String,
        id: String,
    },
    UploadInventory {
        path: String,
        local: PathBuf,
    },
    PasteInventoryLink {
        path: String,
        uri: String,
    },
    LoadWorlds {
        seq: u64,
        search: WorldSearch,
        append: bool,
    },
    LoadMyWorlds {
        seq: u64,
    },
    LoadGroupWorlds {
        seq: u64,
    },
    LoadWorldDetail {
        seq: u64,
        owner: String,
        id: String,
    },
    LoadSessions {
        seq: u64,
        query: SessionQuery,
    },
    LoadSession {
        seq: u64,
        id: String,
    },
    LoadServerStatus {
        seq: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactAction {
    Add,
    Accept,
    Ignore,
    Remove,
    Block,
}

#[derive(Debug)]
pub enum Event {
    LoginOk {
        user_id: String,
        token: String,
        username: String,
    },
    LoginFailed(ApiError),
    LoggedOut,
    Me(User),
    Contacts(Vec<Contact>),
    ContactUpdated(Contact),
    ContactsDone,
    Telemetry {
        users: u64,
        sessions: u64,
    },
    Incoming(Message),
    Sent(Message),
    Read {
        ids: Vec<String>,
        recipient: String,
    },
    Status(Status),
    Session(Session),
    SessionRemoved(String),
    Thread {
        peer_id: String,
        messages: Vec<Message>,
    },
    ThreadFailed {
        peer_id: String,
        error: ApiError,
    },
    SearchResults {
        query: String,
        users: Vec<User>,
    },
    HubConnected,
    HubDisconnected(String),
    Reconnecting(u64),
    SendFailed {
        id: String,
    },
    MediaProgress {
        stage: UploadStage,
        done: u64,
        total: u64,
    },
    MediaFailed {
        id: String,
        error: String,
    },
    MediaSent {
        id: String,
        thumbnail: Option<String>,
    },
    ProfileUpdated {
        tagline: Option<String>,
        description: Option<String>,
    },
    ProfileFailed(String),
    UserWorlds {
        seq: u64,
        user_id: String,
        records: Vec<Record>,
    },
    UserWorldsFailed {
        seq: u64,
        user_id: String,
        error: ApiError,
    },
    Inventory {
        owner: String,
        path: String,
        records: Vec<Record>,
    },
    InventoryLink {
        owner: String,
        owner_name: String,
        path: String,
        label: String,
    },
    InventoryFailed {
        path: String,
        error: ApiError,
    },
    InventoryStorage(StorageQuota),
    InventoryProgress {
        path: String,
        stage: UploadStage,
        done: u64,
        total: u64,
    },
    InventoryUploaded {
        path: String,
        record: Record,
    },
    InventoryDeleted {
        path: String,
    },
    Worlds {
        seq: u64,
        records: Vec<Record>,
        has_more_results: bool,
        append: bool,
    },
    MyWorlds {
        seq: u64,
        records: Vec<Record>,
    },
    WorldsFailed {
        seq: u64,
        error: ApiError,
    },
    WorldDetail {
        seq: u64,
        record: Record,
    },
    WorldDetailFailed {
        seq: u64,
        error: ApiError,
    },
    Sessions {
        seq: u64,
        sessions: Vec<Session>,
    },
    SessionsFailed {
        seq: u64,
        error: ApiError,
    },
    SessionDetail {
        seq: u64,
        session: Session,
    },
    SessionDetailFailed {
        seq: u64,
        error: ApiError,
    },
    ServerStatus {
        seq: u64,
        status: ServerStatusData,
    },
    ServerStatusFailed {
        seq: u64,
        error: ApiError,
    },
    Error(ApiError),
}

/// Everything the status page needs, fetched as one refresh. Individual
/// upstreams are allowed to fail without taking the whole page down.
#[derive(Debug, Clone)]
pub struct ServerStatusData {
    pub platform: Option<PlatformInfo>,
    pub stats: Option<OnlineStats>,
    pub feed: Option<StatusFeed>,
    pub news: Vec<SteamNewsItem>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadStage {
    Reading,
    Preprocessing,
    Uploading,
    Saving,
}

#[derive(Clone)]
pub struct Net {
    tx: UnboundedSender<Command>,
}

impl Net {
    pub fn spawn(
        runtime: &tokio::runtime::Handle,
        uid: String,
        events: UnboundedSender<Event>,
    ) -> Result<Self, ApiError> {
        let actor = Actor::new(uid, events)?;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        runtime.spawn(async move {
            actor.run(rx).await;
        });
        let heartbeat_tx = tx.clone();
        runtime.spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(30));
            loop {
                ticker.tick().await;
                if heartbeat_tx.send(Command::HeartbeatStatus).is_err() {
                    break;
                }
            }
        });
        let keepalive_tx = tx.clone();
        runtime.spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(30 * 60));
            // Skip the interval's immediate first tick.
            ticker.tick().await;
            loop {
                ticker.tick().await;
                if keepalive_tx.send(Command::KeepAlive).is_err() {
                    break;
                }
            }
        });
        Ok(Self { tx })
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

struct Actor {
    uid: String,
    client: Client,
    events: UnboundedSender<Event>,
    auth: Option<Auth>,
    me: Option<String>,
    hub: Option<Hub>,
    hub_events: Option<UnboundedReceiver<HubEvent>>,
    hub_connected: bool,
    had_hub: bool,
    pending_catch_up: bool,
    known_keys: HashSet<String>,
    pending_reads: Vec<Value>,
    online_status: OnlineStatus,
    status_session_id: String,
    status_hash_salt: String,
}

impl Actor {
    fn new(uid: String, events: UnboundedSender<Event>) -> Result<Self, ApiError> {
        Ok(Self {
            client: Client::new(uid.clone())?,
            uid,
            events,
            auth: None,
            me: None,
            hub: None,
            hub_events: None,
            hub_connected: false,
            had_hub: false,
            pending_catch_up: false,
            known_keys: HashSet::new(),
            pending_reads: Vec::new(),
            online_status: OnlineStatus::Online,
            status_session_id: uuid::Uuid::new_v4().to_string(),
            status_hash_salt: uuid::Uuid::new_v4().to_string(),
        })
    }

    fn online_is_invisible(&self) -> bool {
        matches!(self.online_status, OnlineStatus::Invisible)
    }

    /// Tell the hub where this client is present. `Invisible` is broadcast as
    /// an offline/absent status, matching Resonite's own chat clients.
    fn broadcast_status(&self) {
        if !self.hub_connected {
            return;
        }
        let (Some(me), Some(hub)) = (self.me.as_deref(), self.hub.as_ref()) else {
            return;
        };
        let hidden = self.online_is_invisible();
        let wire_status = if hidden {
            OnlineStatus::Offline.wire_name()
        } else {
            self.online_status.wire_name()
        };
        let now = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let status = json!({
            "userId": me,
            "onlineStatus": wire_status,
            "lastStatusChange": now,
            "lastPresenceTimestamp": now,
            "userSessionId": self.status_session_id,
            "isPresent": !hidden,
            "currentSessionIndex": -1,
            "sessions": [],
            "appVersion": concat!("Resonitex ", env!("CARGO_PKG_VERSION")),
            "outputDevice": null,
            "isMobile": false,
            "compatibilityHash": "YPDxN4N9fu7ZgV+Nr/AHQw==",
            "sessionType": "ChatClient",
            "hashSalt": self.status_hash_salt,
        });
        let routing = json!({"group": 1, "targetIds": null});
        let _ = hub.send("BroadcastStatus", vec![status, routing]);
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }

    async fn run(mut self, mut commands: UnboundedReceiver<Command>) {
        loop {
            if self.hub_events.is_some() {
                let mut events = self.hub_events.take();
                let event = {
                    let receiver = events.as_mut().expect("hub receiver");
                    tokio::select! {
                        command = commands.recv() => {
                            self.hub_events = events;
                            match command {
                                Some(command) => self.handle(command).await,
                                None => break,
                            }
                            continue;
                        }
                        event = receiver.recv() => event,
                    }
                };
                self.hub_events = events;
                match event {
                    Some(event) => {
                        self.on_hub(event);
                        if self.pending_catch_up && self.hub_connected {
                            self.pending_catch_up = false;
                            self.catch_up().await;
                        }
                    }
                    None => {
                        self.hub = None;
                        self.hub_events = None;
                        self.hub_connected = false;
                    }
                }
            } else {
                match commands.recv().await {
                    Some(command) => self.handle(command).await,
                    None => break,
                }
            }
        }
    }

    async fn handle(&mut self, command: Command) {
        match command {
            Command::Login {
                username,
                password,
                totp,
                machine_id,
            } => {
                self.hub = None;
                self.hub_events = None;
                self.hub_connected = false;
                self.had_hub = false;
                self.pending_catch_up = false;
                let result = self
                    .client
                    .login(&username, &password, totp.as_deref(), &machine_id)
                    .await;
                match result {
                    Ok(login) => {
                        let auth = Auth {
                            user_id: login.user_id.clone(),
                            token: login.token.clone(),
                        };
                        self.client.set_auth(Some(auth.clone()));
                        self.auth = Some(auth);
                        self.me = Some(login.user_id.clone());
                        self.emit(Event::LoginOk {
                            user_id: login.user_id,
                            token: login.token,
                            username,
                        });
                        self.bootstrap().await;
                    }
                    Err(error) => self.emit(Event::LoginFailed(error)),
                }
            }
            Command::Resume { auth } => {
                let session = Auth {
                    user_id: auth.user_id.clone(),
                    token: auth.token.clone(),
                };
                self.client.set_auth(Some(session.clone()));
                self.auth = Some(session);
                self.me = Some(auth.user_id);
                match self.client.refresh_session().await {
                    Ok(()) => self.bootstrap().await,
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => {
                        tracing::warn!(%error, "could not refresh the restored session");
                        self.bootstrap().await;
                    }
                }
            }
            Command::KeepAlive => {
                if self.auth.is_some() {
                    match self.client.refresh_session().await {
                        Ok(()) => {}
                        Err(error) if is_auth_error(&error) => self.clear_session(),
                        Err(error) => {
                            tracing::warn!(%error, "session keep-alive failed");
                        }
                    }
                }
            }
            Command::Logout => {
                if self.client.auth().is_some() {
                    let _ = self.client.logout().await;
                }
                self.client.set_auth(None);
                self.auth = None;
                self.me = None;
                self.hub = None;
                self.hub_events = None;
                self.hub_connected = false;
                self.had_hub = false;
                self.pending_catch_up = false;
                self.known_keys.clear();
                self.pending_reads.clear();
                self.emit(Event::LoggedOut);
            }
            Command::RefreshContacts => {
                self.fetch_contacts().await;
            }
            Command::LoadThread { peer_id } => {
                if self.me.is_none() {
                    return;
                }
                match self.client.messages_with(&peer_id, Some(100)).await {
                    Ok(mut messages) => {
                        messages.reverse();
                        self.emit(Event::Thread { peer_id, messages });
                    }
                    Err(error) => self.emit(Event::ThreadFailed { peer_id, error }),
                }
            }
            Command::SendText {
                peer_id,
                body,
                id,
                at,
            } => {
                let Some(me) = self.me.clone() else {
                    self.emit(Event::SendFailed { id });
                    return;
                };
                let Some(hub) = self.hub.clone() else {
                    self.emit(Event::SendFailed { id });
                    return;
                };
                let payload = json!({
                    "id": id,
                    "ownerId": me,
                    "senderId": me,
                    "recipientId": peer_id,
                    "messageType": "Text",
                    "content": body,
                    "sendTime": at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    "lastUpdateTime": at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                });
                if !hub.send_confirmed("SendMessage", vec![payload]).await {
                    self.emit(Event::SendFailed { id });
                }
            }
            Command::SendMedia {
                peer_id,
                id,
                at,
                upload,
                kind,
            } => {
                if !self.hub_connected {
                    self.emit(Event::MediaFailed {
                        id,
                        error: "Not connected".into(),
                    });
                    return;
                }
                let _ = self.events.send(Event::MediaProgress {
                    stage: UploadStage::Preprocessing,
                    done: 0,
                    total: upload.assets.len() as u64,
                });
                let diffs = match self.client.preprocess_record(&upload.record).await {
                    Ok(diffs) => diffs,
                    Err(error) => {
                        self.fail_media(&id, error);
                        return;
                    }
                };
                let missing: Vec<_> = upload
                    .assets
                    .iter()
                    .filter(|asset| {
                        diffs
                            .iter()
                            .any(|diff| diff.hash == asset.hash && !diff.is_uploaded)
                    })
                    .collect();
                let total = missing.len() as u64;
                for (index, asset) in missing.into_iter().enumerate() {
                    let _ = self.events.send(Event::MediaProgress {
                        stage: UploadStage::Uploading,
                        done: index as u64,
                        total,
                    });
                    if let Err(error) = self.client.upload_asset(&asset.hash, &asset.data).await {
                        self.fail_media(&id, error);
                        return;
                    }
                }
                let _ = self.events.send(Event::MediaProgress {
                    stage: UploadStage::Saving,
                    done: total,
                    total,
                });
                if let Err(error) = self.client.save_record(&upload.record).await {
                    self.fail_media(&id, error);
                    return;
                }
                let thumbnail = upload
                    .record
                    .image_url()
                    .or_else(|| upload.record.thumbnail_url());
                let message_type = if kind == crate::inventory::MessageMediaKind::Voice {
                    "Sound"
                } else {
                    "Object"
                };
                let content = match serde_json::to_string(&upload.record) {
                    Ok(content) => content,
                    Err(error) => {
                        self.emit(Event::MediaFailed {
                            id,
                            error: error.to_string(),
                        });
                        return;
                    }
                };
                let Some(me) = self.me.clone() else {
                    self.emit(Event::MediaFailed {
                        id,
                        error: "Not signed in".into(),
                    });
                    return;
                };
                let payload = json!({
                    "id": id,
                    "ownerId": me,
                    "senderId": me,
                    "recipientId": peer_id,
                    "messageType": message_type,
                    "content": content,
                    "sendTime": at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                    "lastUpdateTime": at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                });
                let sent = match self.hub.clone() {
                    Some(hub) => hub.send_confirmed("SendMessage", vec![payload]).await,
                    None => false,
                };
                if sent {
                    self.emit(Event::MediaSent { id, thumbnail });
                } else {
                    self.emit(Event::MediaFailed {
                        id,
                        error: "The hub rejected the message".into(),
                    });
                }
            }
            Command::MarkRead { peer_id, ids } => {
                if ids.is_empty() {
                    return;
                }
                let payload = json!({
                    "senderId": peer_id,
                    "ids": ids,
                    "readTime": Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                });
                let sent = match self.hub.clone() {
                    Some(hub) => {
                        hub.send_confirmed("MarkMessagesRead", vec![payload.clone()])
                            .await
                    }
                    None => false,
                };
                if !sent {
                    self.pending_reads.push(payload);
                }
            }
            Command::ContactAction {
                peer_id,
                username,
                action,
            } => {
                self.contact_action(peer_id, username, action).await;
            }
            Command::SearchUsers { query } => {
                let query = query.trim().to_string();
                if query.is_empty() {
                    self.emit(Event::SearchResults {
                        query,
                        users: Vec::new(),
                    });
                    return;
                }
                let users = if query.starts_with("U-") {
                    self.client
                        .user_by_id(&query)
                        .await
                        .map(|u| vec![u])
                        .unwrap_or_default()
                } else {
                    self.client.search_users(&query).await.unwrap_or_default()
                };
                self.emit(Event::SearchResults { query, users });
            }
            Command::RefreshStats => self.refresh_stats().await,
            Command::UpdateProfile {
                tagline,
                description,
            } => {
                let Some(me) = self.me.clone() else {
                    self.emit(Event::ProfileFailed("Not signed in".into()));
                    return;
                };
                let result = async {
                    let user = self.client.user_raw(&me).await?;
                    let mut profile = user
                        .get("profile")
                        .and_then(Value::as_object)
                        .cloned()
                        .unwrap_or_default();
                    for (key, value) in [
                        ("tagline", tagline.clone()),
                        ("description", description.clone()),
                    ] {
                        if let Some(value) = value {
                            let value = value.trim();
                            if value.is_empty() {
                                profile.remove(key);
                            } else {
                                profile.insert(key.to_string(), Value::String(value.to_string()));
                            }
                        }
                    }
                    self.client
                        .update_profile_raw(&Value::Object(profile))
                        .await
                }
                .await;
                match result {
                    Ok(()) => self.emit(Event::ProfileUpdated {
                        tagline,
                        description,
                    }),
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => self.emit(Event::ProfileFailed(error.to_string())),
                }
            }
            Command::LoadUserWorlds { seq, user_id } => {
                let search = WorldSearch {
                    count: 8,
                    owner_id: Some(user_id.clone()),
                    ..WorldSearch::default()
                };
                match self.client.search_worlds(&search).await {
                    Ok(response) => self.emit(Event::UserWorlds {
                        seq,
                        user_id,
                        records: response.records,
                    }),
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => self.emit(Event::UserWorldsFailed {
                        seq,
                        user_id,
                        error,
                    }),
                }
            }
            Command::LoadInventory { owner, path } => {
                match self.client.records_for(&owner, Some(&path)).await {
                    Ok(records) => self.emit(Event::Inventory {
                        owner,
                        path,
                        records,
                    }),
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => self.emit(Event::InventoryFailed { path, error }),
                }
            }
            Command::OpenInventoryLink { owner, target } => {
                self.open_inventory_link(owner, target).await;
            }
            Command::RefreshStorage => {
                if let Ok(storage) = self.client.storage().await {
                    self.emit(Event::InventoryStorage(storage));
                }
            }
            Command::CreateFolder { path, name } => {
                let Some(me) = self.me.clone() else {
                    return;
                };
                let record = match crate::inventory::new_directory(&me, &path, &name) {
                    Ok(record) => record,
                    Err(detail) => {
                        self.emit(Event::Error(ApiError::Local(detail)));
                        return;
                    }
                };
                match self.client.save_record(&record).await {
                    Ok(record) => self.emit(Event::InventoryUploaded { path, record }),
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => self.emit(Event::InventoryFailed { path, error }),
                }
            }
            Command::DeleteRecord { path, id } => match self.client.delete_record(&id).await {
                Ok(()) => self.emit(Event::InventoryDeleted { path }),
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::InventoryFailed { path, error }),
            },
            Command::UploadInventory { path, local } => {
                self.upload_inventory(path, local).await;
            }
            Command::PasteInventoryLink { path, uri } => {
                self.paste_inventory_link(path, uri).await;
            }
            Command::LoadWorlds {
                seq,
                search,
                append,
            } => match self.client.search_worlds(&search).await {
                Ok(response) => self.emit(Event::Worlds {
                    seq,
                    records: response.records,
                    has_more_results: response.has_more_results,
                    append,
                }),
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::WorldsFailed { seq, error }),
            },
            Command::LoadMyWorlds { seq } => match self.client.records(None).await {
                Ok(records) => {
                    let records = records
                        .into_iter()
                        .filter(|record| record.kind() == RecordKind::World && !record.is_deleted)
                        .collect();
                    self.emit(Event::MyWorlds { seq, records });
                }
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::WorldsFailed { seq, error }),
            },
            Command::LoadGroupWorlds { seq } => match fetch_group_worlds(self.client.clone()).await
            {
                Ok(records) => self.emit(Event::Worlds {
                    seq,
                    records,
                    has_more_results: false,
                    append: false,
                }),
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::WorldsFailed { seq, error }),
            },
            Command::LoadWorldDetail { seq, owner, id } => {
                match self.client.record_for(&owner, &id).await {
                    Ok(record) => self.emit(Event::WorldDetail { seq, record }),
                    Err(error) if is_auth_error(&error) => self.clear_session(),
                    Err(error) => self.emit(Event::WorldDetailFailed { seq, error }),
                }
            }
            Command::LoadSessions { seq, query } => match self.client.sessions(&query).await {
                Ok(sessions) => self.emit(Event::Sessions { seq, sessions }),
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::SessionsFailed { seq, error }),
            },
            Command::LoadSession { seq, id } => match self.client.session(&id).await {
                Ok(session) => self.emit(Event::SessionDetail { seq, session }),
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => self.emit(Event::SessionDetailFailed { seq, error }),
            },
            Command::LoadServerStatus { seq } => {
                match fetch_server_status(self.client.clone()).await {
                    Ok(status) => self.emit(Event::ServerStatus { seq, status }),
                    Err(error) => self.emit(Event::ServerStatusFailed { seq, error }),
                }
            }
            Command::Ping => {
                if let Some(hub) = &self.hub {
                    let _ = hub.send(
                        "RequestStatus",
                        vec![Value::Null, json!(self.online_is_invisible())],
                    );
                }
            }
            Command::SetOnlineStatus(status) => {
                self.online_status = status;
                self.broadcast_status();
            }
            Command::HeartbeatStatus => {
                if !self.online_is_invisible() {
                    self.broadcast_status();
                }
            }
        }
    }

    async fn bootstrap(&mut self) {
        // `/users/{id}` is public, so it cannot prove the token is valid.
        // `/users/{id}/contacts` is the first authenticated call and therefore
        // the real session check.
        match self.client.me().await {
            Ok(user) => {
                self.me = Some(user.id.clone());
                self.emit(Event::Me(user));
            }
            Err(error) if is_auth_error(&error) => {
                self.clear_session();
                return;
            }
            Err(error) => self.emit(Event::Error(error)),
        }

        let contacts_ok = self.fetch_contacts().await;
        if self.auth.is_none() {
            return;
        }
        if contacts_ok {
            if let Ok(messages) = self.client.recent_messages(100).await {
                self.emit(Event::Thread {
                    peer_id: String::new(),
                    messages,
                });
            }
        }
        self.connect_hub();
        self.refresh_stats().await;
    }

    /// Mark the media message failed before clearing an expired session so the
    /// store can close out the pending row while it still exists.
    fn fail_media(&mut self, id: &str, error: ApiError) {
        let auth = is_auth_error(&error);
        self.emit(Event::MediaFailed {
            id: id.to_string(),
            error: error.to_string(),
        });
        if auth {
            self.clear_session();
        }
    }

    fn clear_session(&mut self) {
        self.client.set_auth(None);
        self.auth = None;
        self.me = None;
        self.hub = None;
        self.hub_events = None;
        self.hub_connected = false;
        self.had_hub = false;
        self.pending_catch_up = false;
        self.pending_reads.clear();
        self.emit(Event::LoggedOut);
    }

    /// The hub only delivers live events; after a reconnect, pull the tail of
    /// the message history so anything missed while offline shows up.
    async fn catch_up(&mut self) {
        if let Ok(messages) = self.client.recent_messages(100).await {
            self.emit(Event::Thread {
                peer_id: String::new(),
                messages,
            });
        }
    }

    async fn refresh_stats(&self) {
        if let Ok(stats) = self.client.online_stats().await {
            self.emit(Event::Telemetry {
                users: stats.users,
                sessions: stats.sessions,
            });
        }
    }

    async fn fetch_contacts(&mut self) -> bool {
        match self.client.contacts().await {
            Ok(contacts) => {
                self.emit(Event::Contacts(contacts));
                self.emit(Event::ContactsDone);
                true
            }
            Err(error) if is_auth_error(&error) => {
                self.clear_session();
                false
            }
            Err(error) => {
                self.emit(Event::Error(error));
                false
            }
        }
    }

    fn connect_hub(&mut self) {
        let (Some(auth), Some(me)) = (self.auth.clone(), self.me.clone()) else {
            return;
        };
        let _ = me;
        let (hub, events) = Hub::connect(auth, self.uid.clone());
        self.hub = Some(hub);
        self.hub_events = Some(events);
        self.hub_connected = false;
    }

    fn on_hub(&mut self, event: HubEvent) {
        match event {
            HubEvent::Connected => {
                let first = !self.had_hub;
                self.had_hub = true;
                self.pending_catch_up = !first;
                self.hub_connected = true;
                self.known_keys.clear();
                self.emit(Event::HubConnected);
                let pending_reads = std::mem::take(&mut self.pending_reads);
                let mut still_pending = Vec::new();
                if let Some(hub) = &self.hub {
                    hub.stream("contacts", "InitializeContacts", Vec::new());
                    let _ = hub.send(
                        "RequestStatus",
                        vec![Value::Null, json!(self.online_is_invisible())],
                    );
                    self.broadcast_status();
                    for payload in pending_reads {
                        if !hub.send("MarkMessagesRead", vec![payload.clone()]) {
                            still_pending.push(payload);
                        }
                    }
                }
                self.pending_reads = still_pending;
            }
            HubEvent::Disconnected(reason) => {
                self.hub_connected = false;
                if is_auth_reason(&reason) {
                    self.clear_session();
                } else {
                    self.emit(Event::HubDisconnected(reason));
                }
            }
            HubEvent::Reconnecting { in_secs, .. } => {
                self.hub_connected = false;
                self.emit(Event::Reconnecting(in_secs));
            }
            HubEvent::StreamItem { label, item } if label == "contacts" => {
                if let Ok(contact) = serde_json::from_value::<Contact>(item) {
                    self.emit(Event::ContactUpdated(contact));
                }
            }
            HubEvent::StreamDone { label, .. } if label == "contacts" => {
                self.emit(Event::ContactsDone);
            }
            HubEvent::StreamItem { .. } | HubEvent::StreamDone { .. } => {}
            HubEvent::Invocation { ref target, .. } => {
                if let Some(contact) = event.contact() {
                    self.emit(Event::ContactUpdated(contact));
                }
                if let Some(message) = event.message("ReceiveMessage") {
                    let sender = message.sender_id.clone();
                    self.emit(Event::Incoming(message));
                    if let Some(hub) = &self.hub {
                        let _ = hub.send(
                            "RequestStatus",
                            vec![json!(sender), json!(self.online_is_invisible())],
                        );
                    }
                }
                if let Some(message) = event.message("MessageSent") {
                    self.emit(Event::Sent(message));
                }
                if let Some((ids, recipient)) = event.messages_read() {
                    self.emit(Event::Read { ids, recipient });
                }
                if let Some(status) = event.status() {
                    if let Some(hub) = &self.hub {
                        for session in &status.sessions {
                            if let Some(key) = session.broadcast_key.as_ref() {
                                if self.known_keys.insert(key.clone()) {
                                    let _ = hub.send("ListenOnKey", vec![json!(key)]);
                                }
                            }
                        }
                    }
                    self.emit(Event::Status(status));
                }
                if let Some(session) = event.session() {
                    self.emit(Event::Session(session));
                }
                if let Some(session_id) = event.removed_session() {
                    self.emit(Event::SessionRemoved(session_id));
                }
                tracing::debug!(event = %target, "hub invocation");
            }
        }
    }

    async fn open_inventory_link(&mut self, owner: String, target: String) {
        let mut guard = LinkGuard::new();
        let mut owner = owner;
        let mut target = target;
        loop {
            if target.starts_with("R-") {
                if let Err(message) = guard.begin(&owner, &target) {
                    self.emit(Event::InventoryFailed {
                        path: target,
                        error: ApiError::Local(message),
                    });
                    return;
                }
                match self.client.record_for(&owner, &target).await {
                    Ok(record) => {
                        if record.is_link() {
                            if let Some(uri) = record.asset_uri.as_deref() {
                                if let Some((next_owner, next_target)) = parse_resrec(uri) {
                                    owner = next_owner;
                                    target = next_target;
                                    continue;
                                }
                            }
                        }
                        let parent = record.path.unwrap_or_default();
                        let path = if parent.is_empty() {
                            record.name.clone()
                        } else {
                            format!("{parent}\\{}", record.name)
                        };
                        self.emit(Event::InventoryLink {
                            owner,
                            owner_name: record.owner_name.unwrap_or_default(),
                            path,
                            label: record.name,
                        });
                        return;
                    }
                    Err(error) if is_auth_error(&error) => {
                        self.clear_session();
                        return;
                    }
                    Err(error) => {
                        self.emit(Event::InventoryFailed {
                            path: target,
                            error,
                        });
                        return;
                    }
                }
            } else {
                let path = target.replace('/', "\\");
                let label = path.rsplit('\\').next().unwrap_or(&path).to_string();
                self.emit(Event::InventoryLink {
                    owner,
                    owner_name: String::new(),
                    path,
                    label,
                });
                return;
            }
        }
    }

    async fn paste_inventory_link(&mut self, path: String, uri: String) {
        let Some(me) = self.me.clone() else {
            return;
        };
        let Some((owner, target)) = parse_resrec(&uri) else {
            self.emit(Event::InventoryFailed {
                path,
                error: ApiError::Local("Clipboard does not contain a resrec link.".into()),
            });
            return;
        };
        let name = if target.starts_with("R-") {
            match self.client.record_for(&owner, &target).await {
                Ok(record) if record.is_directory() || record.is_link() => record.name,
                Ok(_) => {
                    self.emit(Event::InventoryFailed {
                        path,
                        error: ApiError::Local("That link is not a folder.".into()),
                    });
                    return;
                }
                Err(error) if is_auth_error(&error) => {
                    self.clear_session();
                    return;
                }
                Err(error) => {
                    self.emit(Event::InventoryFailed { path, error });
                    return;
                }
            }
        } else {
            target
                .rsplit('\\')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or("Inventory link")
                .to_string()
        };
        let record = match crate::inventory::new_link(&me, &path, &name, &uri) {
            Ok(record) => record,
            Err(detail) => {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(detail),
                });
                return;
            }
        };
        match self.client.save_record(&record).await {
            Ok(record) => self.emit(Event::InventoryUploaded { path, record }),
            Err(error) if is_auth_error(&error) => self.clear_session(),
            Err(error) => self.emit(Event::InventoryFailed { path, error }),
        }
    }

    async fn upload_inventory(&mut self, path: String, local: PathBuf) {
        let Some(me) = self.me.clone() else {
            return;
        };
        let filename = local
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("upload")
            .to_string();
        let _ = self.events.send(Event::InventoryProgress {
            path: path.clone(),
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        if let Ok(metadata) = tokio::fs::metadata(&local).await {
            if metadata.len() > crate::inventory::MAX_UPLOAD_BYTES as u64 {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(UPLOAD_TOO_LARGE.into()),
                });
                return;
            }
        }
        let data = match read_bounded(&local).await {
            Ok(data) if data.len() > crate::inventory::MAX_UPLOAD_BYTES => {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(UPLOAD_TOO_LARGE.into()),
                });
                return;
            }
            Ok(data) => data,
            Err(error) => {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(format!("Could not read {filename}: {error}")),
                });
                return;
            }
        };
        let mime = crate::inventory::mime_for(&filename);
        let prepare_me = me;
        let prepare_uid = self.uid.clone();
        let prepare_path = path.clone();
        let prepare_filename = filename.clone();
        let upload = tokio::task::spawn_blocking(move || {
            crate::inventory::prepare_upload(
                &prepare_me,
                &prepare_uid,
                &prepare_path,
                &prepare_filename,
                mime,
                data,
            )
        })
        .await;
        let upload = match upload {
            Ok(Ok(upload)) => upload,
            Ok(Err(detail)) => {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(detail),
                });
                return;
            }
            Err(error) => {
                self.emit(Event::InventoryFailed {
                    path,
                    error: ApiError::Local(format!("Could not prepare {filename}: {error}")),
                });
                return;
            }
        };

        let _ = self.events.send(Event::InventoryProgress {
            path: path.clone(),
            stage: UploadStage::Preprocessing,
            done: 0,
            total: upload.assets.len() as u64,
        });
        let diffs = match self.client.preprocess_record(&upload.record).await {
            Ok(diffs) => diffs,
            Err(error) if is_auth_error(&error) => {
                self.clear_session();
                return;
            }
            Err(error) => {
                self.emit(Event::InventoryFailed { path, error });
                return;
            }
        };
        let missing: Vec<_> = upload
            .assets
            .iter()
            .filter(|asset| {
                diffs
                    .iter()
                    .any(|diff| diff.hash == asset.hash && !diff.is_uploaded)
            })
            .collect();
        let total = missing.len() as u64;
        let mut done = 0;
        for asset in missing {
            let _ = self.events.send(Event::InventoryProgress {
                path: path.clone(),
                stage: UploadStage::Uploading,
                done,
                total,
            });
            if let Err(error) = self.client.upload_asset(&asset.hash, &asset.data).await {
                if is_auth_error(&error) {
                    self.clear_session();
                } else {
                    self.emit(Event::InventoryFailed { path, error });
                }
                return;
            }
            done += 1;
        }

        let _ = self.events.send(Event::InventoryProgress {
            path: path.clone(),
            stage: UploadStage::Saving,
            done,
            total,
        });
        match self.client.save_record(&upload.record).await {
            Ok(record) => self.emit(Event::InventoryUploaded { path, record }),
            Err(error) if is_auth_error(&error) => self.clear_session(),
            Err(error) => self.emit(Event::InventoryFailed { path, error }),
        }
    }

    async fn contact_action(&mut self, peer_id: String, username: String, action: ContactAction) {
        let Some(me) = self.me.clone() else {
            return;
        };
        let contacts = self.client.contacts().await.unwrap_or_default();
        let existing = contacts.iter().find(|c| c.id == peer_id).cloned();
        let status = match action {
            ContactAction::Add | ContactAction::Accept => ContactStatus::Accepted,
            ContactAction::Ignore | ContactAction::Remove => ContactStatus::Ignored,
            ContactAction::Block => ContactStatus::Blocked,
        };
        let is_accepted = existing.as_ref().map(|c| c.is_accepted).unwrap_or(false);
        let username = existing
            .as_ref()
            .and_then(|c| c.contact_username.clone())
            .unwrap_or(username);
        let latest = existing
            .as_ref()
            .and_then(|c| c.latest_message_time)
            .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
            .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string());
        let payload = json!({
            "id": peer_id,
            "contactUsername": username,
            "ownerId": me,
            "contactStatus": status,
            "isAccepted": is_accepted,
            "userStatus": {},
            "profile": existing.as_ref().and_then(|c| c.profile.clone()).map(|p| serde_json::to_value(p).unwrap_or(Value::Null)).unwrap_or(Value::Null),
            "latestMessageTime": latest,
        });
        let Some(hub) = &self.hub else {
            self.emit(Event::Error(ApiError::Hub(
                "not connected to the Resonite hub".into(),
            )));
            return;
        };
        match hub.invoke("UpdateContact", vec![payload]).await {
            Ok(Value::Bool(true)) => {
                let _ = self.fetch_contacts().await;
                if self.auth.is_none() {
                    return;
                }
                self.emit(Event::ContactUpdated(Contact {
                    id: peer_id,
                    owner_id: Some(me),
                    contact_username: Some(username),
                    contact_status: status,
                    is_accepted,
                    profile: existing.as_ref().and_then(|c| c.profile.clone()),
                    latest_message_time: existing.as_ref().and_then(|c| c.latest_message_time),
                    user_status: existing.as_ref().and_then(|c| c.user_status.clone()),
                }));
            }
            Ok(value) => self.emit(Event::Error(ApiError::Hub(format!(
                "contact update rejected: {value}"
            )))),
            Err(error) => self.emit(Event::Error(error)),
        }
    }
}

pub(crate) fn parse_resrec(uri: &str) -> Option<(String, String)> {
    let rest = uri.trim().strip_prefix("resrec:///")?;
    let (owner, target) = rest.split_once('/')?;
    if owner.is_empty() || target.is_empty() {
        return None;
    }
    let target = percent_decode(target.trim_start_matches('/')).replace('/', "\\");
    Some((owner.to_string(), target))
}

const MAX_INVENTORY_LINK_DEPTH: usize = 16;
const UPLOAD_TOO_LARGE: &str = "Files larger than 25 MiB are not supported.";
const GROUP_WORLDS_LIMIT: usize = 24;
const GROUP_WORLDS_CONCURRENCY: usize = 6;

async fn fetch_server_status(client: Client) -> Result<ServerStatusData, ApiError> {
    let (platform, stats, feed, news) = tokio::join!(
        client.platform(),
        client.online_stats(),
        client.status_feed(),
        client.steam_news(),
    );
    build_server_status(
        platform.ok(),
        stats.ok(),
        feed.ok(),
        news.unwrap_or_default(),
    )
}

fn build_server_status(
    platform: Option<PlatformInfo>,
    stats: Option<OnlineStats>,
    feed: Option<StatusFeed>,
    news: Vec<SteamNewsItem>,
) -> Result<ServerStatusData, ApiError> {
    if platform.is_none() && stats.is_none() && feed.is_none() && news.is_empty() {
        return Err(ApiError::Local(
            "Resonite platform, stats and status page are unreachable".into(),
        ));
    }
    Ok(ServerStatusData {
        platform,
        stats,
        feed,
        news,
        fetched_at: Utc::now(),
    })
}

async fn fetch_group_worlds(client: Client) -> Result<Vec<Record>, ApiError> {
    let memberships = client.memberships().await?;
    let groups: Vec<String> = memberships
        .into_iter()
        .take(GROUP_WORLDS_LIMIT)
        .map(|group| group.id)
        .collect();
    let mut results: Vec<Option<Vec<Record>>> = (0..groups.len()).map(|_| None).collect();
    let mut tasks = tokio::task::JoinSet::new();
    let mut next = 0;
    while next < groups.len() || !tasks.is_empty() {
        while next < groups.len() && tasks.len() < GROUP_WORLDS_CONCURRENCY {
            let index = next;
            let owner = groups[next].clone();
            let client = client.clone();
            tasks.spawn(async move {
                let search = WorldSearch {
                    count: 40,
                    owner_id: Some(owner),
                    ..WorldSearch::default()
                };
                (index, client.search_worlds(&search).await)
            });
            next += 1;
        }
        match tasks.join_next().await {
            Some(Ok((index, Ok(response)))) => {
                results[index] = Some(response.records);
            }
            Some(Ok((index, Err(error)))) => {
                if is_auth_error(&error) {
                    tasks.abort_all();
                    return Err(error);
                }
                tracing::warn!(%error, group = index, "could not load group worlds");
            }
            Some(Err(error)) => {
                tracing::warn!(%error, "group worlds task failed");
            }
            None => break,
        }
    }
    Ok(merge_group_worlds(
        results.into_iter().flatten().flatten().collect(),
    ))
}

fn merge_group_worlds(records: Vec<Record>) -> Vec<Record> {
    let mut seen = HashSet::new();
    let mut merged: Vec<Record> = records
        .into_iter()
        .filter(|record| seen.insert(record.id.clone()))
        .collect();
    merged.sort_by(|a, b| {
        b.last_modification_time
            .cmp(&a.last_modification_time)
            .then_with(|| a.name.cmp(&b.name))
    });
    merged
}

async fn read_bounded(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let file = tokio::fs::File::open(path).await?;
    let mut reader = file.take(crate::inventory::MAX_UPLOAD_BYTES as u64 + 1);
    let mut data = Vec::new();
    reader.read_to_end(&mut data).await?;
    Ok(data)
}

struct LinkGuard {
    visited: HashSet<(String, String)>,
    depth: usize,
}

impl LinkGuard {
    fn new() -> Self {
        Self {
            visited: HashSet::new(),
            depth: 0,
        }
    }

    fn begin(&mut self, owner: &str, target: &str) -> Result<(), String> {
        if self.depth >= MAX_INVENTORY_LINK_DEPTH {
            return Err("Inventory link chain is too deep.".into());
        }
        let key = (owner.to_string(), target.to_string());
        if !self.visited.insert(key) {
            return Err("Inventory link chain loops back on itself.".into());
        }
        self.depth += 1;
        Ok(())
    }
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_nibble(bytes[index + 1]), hex_nibble(bytes[index + 2]))
        {
            out.push((high << 4) | low);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn is_auth_reason(reason: &str) -> bool {
    resonite_api::hub::is_auth_refusal(reason)
}

pub(crate) fn is_auth_error(error: &ApiError) -> bool {
    match error {
        ApiError::Api { status, .. } => *status == 401 || *status == 403,
        ApiError::Hub(message) => is_auth_reason(message),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_decode_keeps_invalid_escapes_literal() {
        assert_eq!(percent_decode("%aé"), "%aé");
        assert_eq!(percent_decode("%€"), "%€");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("%G0"), "%G0");
        assert_eq!(percent_decode("%a"), "%a");
        assert_eq!(percent_decode("%2"), "%2");
    }

    #[test]
    fn percent_decode_decodes_valid_byte_escapes() {
        assert_eq!(percent_decode("%2F"), "/");
        assert_eq!(percent_decode("%C3%A9"), "é");
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("%2f%41"), "/A");
    }

    #[test]
    fn parse_resrec_decodes_target_path() {
        assert_eq!(
            parse_resrec("resrec:///U-1/R-2"),
            Some(("U-1".to_string(), "R-2".to_string()))
        );
        assert_eq!(
            parse_resrec("resrec:///U-1/Inventory%2FShared%20Folder"),
            Some(("U-1".to_string(), "Inventory\\Shared Folder".to_string()))
        );
        assert_eq!(parse_resrec("https://example.com/not-a-rec"), None);
        assert_eq!(parse_resrec("resrec:///U-1"), None);
        assert_eq!(parse_resrec("resrec:////R-2"), None);
    }

    #[test]
    fn link_guard_rejects_self_and_longer_cycles() {
        let mut guard = LinkGuard::new();
        assert!(guard.begin("U-1", "R-1").is_ok());
        assert!(guard.begin("U-1", "R-1").is_err());

        let mut guard = LinkGuard::new();
        assert!(guard.begin("U-1", "R-1").is_ok());
        assert!(guard.begin("U-2", "R-2").is_ok());
        assert!(guard.begin("U-1", "R-1").is_err());
    }

    #[test]
    fn link_guard_rejects_seventeenth_link() {
        let mut guard = LinkGuard::new();
        for index in 0..MAX_INVENTORY_LINK_DEPTH {
            assert!(guard.begin("U-1", &format!("R-{index}")).is_ok());
        }
        assert!(guard.begin("U-1", "R-16").is_err());
    }

    fn world_record(id: &str, name: &str, modified: &str) -> Record {
        serde_json::from_value(json!({
            "id": id,
            "name": name,
            "recordType": "world",
            "lastModificationTime": modified,
        }))
        .expect("world record")
    }

    #[test]
    fn merge_group_worlds_dedupes_and_sorts_by_time_then_name() {
        let merged = merge_group_worlds(vec![
            world_record("R-1", "Zeta", "2026-01-02T00:00:00Z"),
            world_record("R-2", "Beta", "2026-01-03T00:00:00Z"),
            world_record("R-3", "Alpha", "2026-01-03T00:00:00Z"),
            world_record("R-1", "Duplicate", "2026-01-04T00:00:00Z"),
            world_record("R-4", "Beta", "2026-01-03T00:00:00Z"),
        ]);
        let ids_and_names: Vec<(&str, &str)> = merged
            .iter()
            .map(|record| (record.id.as_str(), record.name.as_str()))
            .collect();
        assert_eq!(
            ids_and_names,
            vec![
                ("R-3", "Alpha"),
                ("R-2", "Beta"),
                ("R-4", "Beta"),
                ("R-1", "Zeta"),
            ]
        );
    }

    #[test]
    fn build_server_status_rejects_all_missing() {
        let error =
            build_server_status(None, None, None, Vec::new()).expect_err("no upstream responded");
        assert!(error.to_string().contains("unreachable"));
    }

    #[test]
    fn build_server_status_accepts_partial_data() {
        let stats = OnlineStats {
            users: 3,
            sessions: 2,
            ..OnlineStats::default()
        };
        let status =
            build_server_status(None, Some(stats), None, Vec::new()).expect("stats are enough");
        assert_eq!(status.stats.as_ref().map(|stats| stats.users), Some(3));
        assert!(status.platform.is_none());
        assert!(status.feed.is_none());
        assert!(status.news.is_empty());

        let news = vec![SteamNewsItem {
            gid: "1".into(),
            title: "Update".into(),
            ..SteamNewsItem::default()
        }];
        let status = build_server_status(None, None, None, news).expect("news is enough");
        assert_eq!(status.news.len(), 1);
        assert_eq!(status.news[0].title, "Update");
    }

    #[test]
    fn hub_errors_classify_auth_refusals() {
        assert!(is_auth_error(&ApiError::Hub(
            "hub refused the connection: 401 Unauthorized".into()
        )));
        assert!(is_auth_error(&ApiError::Hub("403 forbidden".into())));
        assert!(!is_auth_error(&ApiError::Hub(
            "connection timed out".into()
        )));
        assert!(is_auth_reason("Unauthorized"));
        assert!(!is_auth_reason("server closed the connection"));
    }
}
