//! Backend actor: HTTP calls, the SignalR connection, and command handling.
//!
//! The UI never touches the network directly. It sends [`Command`]s and
//! receives [`Event`]s, which keeps all blocking or async work off the render
//! thread and gives one place to reason about reconnects.

use std::collections::{HashSet, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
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
        seq: u64,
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
        seq: u64,
        owner: String,
        path: String,
        records: Vec<Record>,
    },
    InventoryLoadFailed {
        seq: u64,
        path: String,
        error: ApiError,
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

type ApplyFn = Box<dyn FnOnce(&mut Actor) + Send + 'static>;

enum Internal {
    Event {
        generation: Option<u64>,
        event: Event,
    },
    Apply {
        generation: Option<u64>,
        apply: ApplyFn,
    },
    MediaReady {
        generation: u64,
        outcome: MediaOutcome,
    },
}

struct Bg {
    generation: u64,
    counter: Arc<AtomicU64>,
    tx: UnboundedSender<Internal>,
}

impl Bg {
    fn cancelled(&self) -> bool {
        self.counter.load(Ordering::Acquire) != self.generation
    }

    fn progress(&self, event: Event) {
        if self.cancelled() {
            return;
        }
        let _ = self.tx.send(Internal::Event {
            generation: Some(self.generation),
            event,
        });
    }

    fn finish(&self, apply: impl FnOnce(&mut Actor) + Send + 'static) {
        if self.cancelled() {
            return;
        }
        let _ = self.tx.send(Internal::Apply {
            generation: Some(self.generation),
            apply: Box::new(apply),
        });
    }

    fn finish_media(&self, outcome: MediaOutcome) {
        if self.cancelled() {
            return;
        }
        let _ = self.tx.send(Internal::MediaReady {
            generation: self.generation,
            outcome,
        });
    }
}

fn bump_generation(counter: &AtomicU64) -> u64 {
    counter.fetch_add(1, Ordering::AcqRel) + 1
}

struct MediaJob {
    peer_id: String,
    id: String,
    at: DateTime<Utc>,
    upload: crate::inventory::InventoryUpload,
    kind: crate::inventory::MessageMediaKind,
}

struct InventoryJob {
    path: String,
    local: PathBuf,
}

enum UploadJob {
    Media(MediaJob),
    Inventory(InventoryJob),
}

enum MediaOutcome {
    Ready {
        id: String,
        payload: Value,
        thumbnail: Option<String>,
    },
    Failed {
        id: String,
        error: ApiError,
    },
}

/// Ordered hub invocations that must be confirmed over the connection before
/// the next one is attempted. Keeping them in one FIFO queue preserves the
/// cross-command send order that the actor previously got by awaiting each
/// `send_confirmed` inline.
#[derive(Debug)]
enum OutboundConfirm {
    Text {
        id: String,
        payload: Value,
    },
    MarkRead {
        payload: Value,
    },
    Media {
        id: String,
        payload: Value,
        thumbnail: Option<String>,
    },
}

#[derive(Debug, PartialEq)]
enum OutboundResult {
    Nothing,
    SendFailed {
        id: String,
    },
    PendingRead(Value),
    MediaSent {
        id: String,
        thumbnail: Option<String>,
    },
    MediaFailed {
        id: String,
        error: String,
    },
}

fn outbound_target(job: &OutboundConfirm) -> &'static str {
    match job {
        OutboundConfirm::Text { .. } | OutboundConfirm::Media { .. } => "SendMessage",
        OutboundConfirm::MarkRead { .. } => "MarkMessagesRead",
    }
}

fn outbound_payload(job: &OutboundConfirm) -> &Value {
    match job {
        OutboundConfirm::Text { payload, .. }
        | OutboundConfirm::MarkRead { payload }
        | OutboundConfirm::Media { payload, .. } => payload,
    }
}

fn resolve_outbound(job: OutboundConfirm, sent: bool) -> OutboundResult {
    match job {
        OutboundConfirm::Text { id, .. } => {
            if sent {
                OutboundResult::Nothing
            } else {
                OutboundResult::SendFailed { id }
            }
        }
        OutboundConfirm::MarkRead { payload } => {
            if sent {
                OutboundResult::Nothing
            } else {
                OutboundResult::PendingRead(payload)
            }
        }
        OutboundConfirm::Media { id, thumbnail, .. } => {
            if sent {
                OutboundResult::MediaSent { id, thumbnail }
            } else {
                OutboundResult::MediaFailed {
                    id,
                    error: "The hub rejected the message".into(),
                }
            }
        }
    }
}

fn reset_outbound_state(outbound: &mut VecDeque<OutboundConfirm>, active: &mut bool) {
    outbound.clear();
    *active = false;
}

#[derive(Clone)]
pub struct Net {
    tx: Option<UnboundedSender<Command>>,
    generation: Arc<AtomicU64>,
}

impl Net {
    /// A disabled backend for demo sessions: commands are dropped without
    /// starting the actor, HTTP client or heartbeat tasks.
    pub fn offline() -> Self {
        Self {
            tx: None,
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn spawn(
        runtime: &tokio::runtime::Handle,
        uid: String,
        events: UnboundedSender<Event>,
    ) -> Result<Self, ApiError> {
        let generation = Arc::new(AtomicU64::new(0));
        let (internal_tx, internal_rx) = tokio::sync::mpsc::unbounded_channel();
        let actor = Actor::new(uid, events, generation.clone(), internal_tx)?;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        runtime.spawn(async move {
            actor.run(rx, internal_rx).await;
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
        Ok(Self {
            tx: Some(tx),
            generation,
        })
    }

    pub fn send(&self, command: Command) {
        if matches!(
            &command,
            Command::Login { .. } | Command::Resume { .. } | Command::Logout
        ) {
            bump_generation(&self.generation);
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(command);
        }
    }
}

struct Actor {
    uid: String,
    client: Client,
    events: UnboundedSender<Event>,
    generation_counter: Arc<AtomicU64>,
    generation: u64,
    internal_tx: UnboundedSender<Internal>,
    upload_active: bool,
    upload_queue: VecDeque<UploadJob>,
    outbound: VecDeque<OutboundConfirm>,
    outbound_active: bool,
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
    fn new(
        uid: String,
        events: UnboundedSender<Event>,
        generation_counter: Arc<AtomicU64>,
        internal_tx: UnboundedSender<Internal>,
    ) -> Result<Self, ApiError> {
        Ok(Self {
            client: Client::new(uid.clone())?,
            uid,
            events,
            generation_counter,
            generation: 0,
            internal_tx,
            upload_active: false,
            upload_queue: VecDeque::new(),
            outbound: VecDeque::new(),
            outbound_active: false,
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

    fn bg(&self) -> Bg {
        Bg {
            generation: self.generation,
            counter: self.generation_counter.clone(),
            tx: self.internal_tx.clone(),
        }
    }

    fn advance_generation(&mut self) {
        self.generation = bump_generation(&self.generation_counter);
    }

    fn reset_offload(&mut self) {
        self.upload_queue.clear();
        self.upload_active = false;
        reset_outbound_state(&mut self.outbound, &mut self.outbound_active);
    }

    fn is_current(&self, generation: Option<u64>) -> bool {
        match generation {
            None => true,
            Some(generation) => {
                generation == self.generation
                    && generation == self.generation_counter.load(Ordering::Acquire)
            }
        }
    }

    fn spawn_bg<F, Fut>(&self, task: F)
    where
        F: FnOnce(Client, Bg) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let bg = self.bg();
        if bg.cancelled() {
            return;
        }
        let client = self.client.clone();
        tokio::spawn(async move {
            task(client, bg).await;
        });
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

    async fn run(
        mut self,
        mut commands: UnboundedReceiver<Command>,
        mut internal_rx: UnboundedReceiver<Internal>,
    ) {
        enum Input {
            Command(Option<Command>),
            Internal(Option<Internal>),
            Hub(Option<HubEvent>),
        }
        loop {
            let input = if self.hub_events.is_some() {
                let mut events = self.hub_events.take();
                let input = {
                    let receiver = events.as_mut().expect("hub receiver");
                    tokio::select! {
                        command = commands.recv() => Input::Command(command),
                        internal = internal_rx.recv() => Input::Internal(internal),
                        event = receiver.recv() => Input::Hub(event),
                    }
                };
                self.hub_events = events;
                input
            } else {
                tokio::select! {
                    command = commands.recv() => Input::Command(command),
                    internal = internal_rx.recv() => Input::Internal(internal),
                }
            };
            match input {
                Input::Command(Some(command)) => self.handle(command).await,
                Input::Command(None) => break,
                Input::Internal(Some(internal)) => self.on_internal(internal),
                Input::Internal(None) => {}
                Input::Hub(Some(event)) => {
                    self.on_hub(event);
                    if self.pending_catch_up && self.hub_connected {
                        self.pending_catch_up = false;
                        self.catch_up().await;
                    }
                }
                Input::Hub(None) => {
                    self.hub = None;
                    self.hub_events = None;
                    self.hub_connected = false;
                }
            }
        }
    }

    fn on_internal(&mut self, internal: Internal) {
        match internal {
            Internal::Event { generation, event } => {
                if self.is_current(generation) {
                    self.emit(event);
                }
            }
            Internal::Apply { generation, apply } => {
                if self.is_current(generation) {
                    apply(self);
                }
            }
            Internal::MediaReady {
                generation,
                outcome,
            } => {
                if self.is_current(Some(generation)) {
                    self.finish_media_ready(outcome);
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
                self.advance_generation();
                self.reset_offload();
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
                self.advance_generation();
                self.reset_offload();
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
                    self.spawn_bg(|client, bg| async move {
                        match client.refresh_session().await {
                            Ok(()) => {}
                            Err(error) if is_auth_error(&error) => {
                                bg.finish(|actor| actor.clear_session())
                            }
                            Err(error) => {
                                tracing::warn!(%error, "session keep-alive failed");
                            }
                        }
                    });
                }
            }
            Command::Logout => {
                // Revocation is best-effort: clear local state and tell the UI
                // immediately instead of blocking logout on the network.
                self.advance_generation();
                self.reset_offload();
                let logout_client = self.client.auth().is_some().then(|| self.client.clone());
                self.client.set_auth(None);
                if let Some(client) = logout_client {
                    tokio::spawn(async move {
                        if let Err(error) = client.logout().await {
                            tracing::warn!(%error, "could not revoke session on logout");
                        }
                    });
                }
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
                self.spawn_bg(|client, bg| async move {
                    match client.contacts().await {
                        Ok(contacts) => bg.finish(move |actor| {
                            actor.emit(Event::Contacts(contacts));
                            actor.emit(Event::ContactsDone);
                        }),
                        Err(error) => bg.finish(move |actor| {
                            if is_auth_error(&error) {
                                actor.clear_session();
                            } else {
                                actor.emit(Event::Error(error));
                            }
                        }),
                    }
                });
            }
            Command::LoadThread { peer_id } => {
                if self.me.is_none() {
                    return;
                }
                self.spawn_bg(move |client, bg| async move {
                    match client.messages_with(&peer_id, Some(100)).await {
                        Ok(mut messages) => {
                            messages.reverse();
                            bg.finish(move |actor| actor.emit(Event::Thread { peer_id, messages }));
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::ThreadFailed { peer_id, error })
                        }),
                    }
                });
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
                self.enqueue_outbound(OutboundConfirm::Text { id, payload });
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
                self.enqueue_upload(UploadJob::Media(MediaJob {
                    peer_id,
                    id,
                    at,
                    upload,
                    kind,
                }));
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
                if self.hub.is_none() {
                    self.pending_reads.push(payload);
                } else {
                    self.enqueue_outbound(OutboundConfirm::MarkRead { payload });
                }
            }
            Command::ContactAction {
                peer_id,
                username,
                action,
            } => {
                let Some(me) = self.me.clone() else {
                    return;
                };
                let hub = self.hub.clone();
                self.spawn_bg(move |client, bg| async move {
                    if let Some(outcome) =
                        run_contact_action(&client, &bg, me, hub, peer_id, username, action).await
                    {
                        bg.finish(move |actor| actor.apply_contact_outcome(outcome));
                    }
                });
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
                self.spawn_bg(move |client, bg| async move {
                    let users = if query.starts_with("U-") {
                        client
                            .user_by_id(&query)
                            .await
                            .map(|user| vec![user])
                            .unwrap_or_default()
                    } else {
                        client.search_users(&query).await.unwrap_or_default()
                    };
                    bg.finish(move |actor| actor.emit(Event::SearchResults { query, users }));
                });
            }
            Command::RefreshStats => {
                self.spawn_bg(|client, bg| async move {
                    if let Ok(stats) = client.online_stats().await {
                        bg.finish(move |actor| {
                            actor.emit(Event::Telemetry {
                                users: stats.users,
                                sessions: stats.sessions,
                            })
                        });
                    }
                });
            }
            Command::UpdateProfile {
                tagline,
                description,
            } => {
                let Some(me) = self.me.clone() else {
                    self.emit(Event::ProfileFailed("Not signed in".into()));
                    return;
                };
                self.spawn_bg(move |client, bg| async move {
                    let result = update_profile_request(&client, &me, &tagline, &description).await;
                    match result {
                        Ok(()) => bg.finish(move |actor| {
                            actor.emit(Event::ProfileUpdated {
                                tagline,
                                description,
                            })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::ProfileFailed(error.to_string()))
                        }),
                    }
                });
            }
            Command::LoadUserWorlds { seq, user_id } => {
                self.spawn_bg(move |client, bg| async move {
                    let search = WorldSearch {
                        count: 8,
                        owner_id: Some(user_id.clone()),
                        ..WorldSearch::default()
                    };
                    match client.search_worlds(&search).await {
                        Ok(response) => bg.finish(move |actor| {
                            actor.emit(Event::UserWorlds {
                                seq,
                                user_id,
                                records: response.records,
                            })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::UserWorldsFailed {
                                seq,
                                user_id,
                                error,
                            })
                        }),
                    }
                });
            }
            Command::LoadInventory { seq, owner, path } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.records_for(&owner, Some(&path)).await {
                        Ok(records) => bg.finish(move |actor| {
                            actor.emit(Event::Inventory {
                                seq,
                                owner,
                                path,
                                records,
                            })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryLoadFailed { seq, path, error })
                        }),
                    }
                });
            }
            Command::OpenInventoryLink { owner, target } => {
                self.spawn_bg(move |client, bg| open_inventory_link(client, bg, owner, target));
            }
            Command::RefreshStorage => {
                self.spawn_bg(|client, bg| async move {
                    if let Ok(storage) = client.storage().await {
                        bg.finish(move |actor| actor.emit(Event::InventoryStorage(storage)));
                    }
                });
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
                self.spawn_bg(move |client, bg| async move {
                    match client.save_record(&record).await {
                        Ok(record) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryUploaded { path, record })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryFailed { path, error })
                        }),
                    }
                });
            }
            Command::DeleteRecord { path, id } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.delete_record(&id).await {
                        Ok(()) => {
                            bg.finish(move |actor| actor.emit(Event::InventoryDeleted { path }))
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryFailed { path, error })
                        }),
                    }
                });
            }
            Command::UploadInventory { path, local } => {
                self.enqueue_upload(UploadJob::Inventory(InventoryJob { path, local }));
            }
            Command::PasteInventoryLink { path, uri } => {
                let Some(me) = self.me.clone() else {
                    return;
                };
                self.spawn_bg(move |client, bg| async move {
                    let Some(outcome) =
                        run_paste_inventory_link(&client, &bg, &me, &path, &uri).await
                    else {
                        return;
                    };
                    match outcome {
                        PasteLinkOutcome::Uploaded(record) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryUploaded { path, record })
                        }),
                        PasteLinkOutcome::Failed(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        PasteLinkOutcome::Failed(error) => bg.finish(move |actor| {
                            actor.emit(Event::InventoryFailed { path, error })
                        }),
                    }
                });
            }
            Command::LoadWorlds {
                seq,
                search,
                append,
            } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.search_worlds(&search).await {
                        Ok(response) => bg.finish(move |actor| {
                            actor.emit(Event::Worlds {
                                seq,
                                records: response.records,
                                has_more_results: response.has_more_results,
                                append,
                            })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                        }
                    }
                });
            }
            Command::LoadMyWorlds { seq } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.records(None).await {
                        Ok(records) => {
                            let records = records
                                .into_iter()
                                .filter(|record| {
                                    record.kind() == RecordKind::World && !record.is_deleted
                                })
                                .collect();
                            bg.finish(move |actor| actor.emit(Event::MyWorlds { seq, records }));
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                        }
                    }
                });
            }
            Command::LoadGroupWorlds { seq } => {
                self.spawn_bg(move |client, bg| async move {
                    match fetch_group_worlds(client).await {
                        Ok(records) => bg.finish(move |actor| {
                            actor.emit(Event::Worlds {
                                seq,
                                records,
                                has_more_results: false,
                                append: false,
                            })
                        }),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                        }
                    }
                });
            }
            Command::LoadWorldDetail { seq, owner, id } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.record_for(&owner, &id).await {
                        Ok(record) => {
                            bg.finish(move |actor| actor.emit(Event::WorldDetail { seq, record }))
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::WorldDetailFailed { seq, error })
                        }),
                    }
                });
            }
            Command::LoadSessions { seq, query } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.sessions(&query).await {
                        Ok(sessions) => {
                            bg.finish(move |actor| actor.emit(Event::Sessions { seq, sessions }))
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::SessionsFailed { seq, error }))
                        }
                    }
                });
            }
            Command::LoadSession { seq, id } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.session(&id).await {
                        Ok(session) => bg
                            .finish(move |actor| actor.emit(Event::SessionDetail { seq, session })),
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session())
                        }
                        Err(error) => bg.finish(move |actor| {
                            actor.emit(Event::SessionDetailFailed { seq, error })
                        }),
                    }
                });
            }
            Command::LoadServerStatus { seq } => {
                let client = self.client.clone();
                let tx = self.internal_tx.clone();
                tokio::spawn(async move {
                    let result = fetch_server_status(client).await;
                    let _ = tx.send(Internal::Apply {
                        generation: None,
                        apply: Box::new(move |actor| match result {
                            Ok(status) => actor.emit(Event::ServerStatus { seq, status }),
                            Err(error) => actor.emit(Event::ServerStatusFailed { seq, error }),
                        }),
                    });
                });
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
        self.advance_generation();
        self.reset_offload();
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

    fn enqueue_upload(&mut self, job: UploadJob) {
        self.upload_queue.push_back(job);
        self.start_next_upload();
    }

    fn start_next_upload(&mut self) {
        if self.upload_active {
            return;
        }
        while let Some(job) = self.upload_queue.pop_front() {
            match job {
                UploadJob::Media(job) => {
                    if !self.hub_connected {
                        self.emit(Event::MediaFailed {
                            id: job.id,
                            error: "Not connected".into(),
                        });
                        continue;
                    }
                    let Some(me) = self.me.clone() else {
                        self.emit(Event::MediaFailed {
                            id: job.id,
                            error: "Not signed in".into(),
                        });
                        continue;
                    };
                    let bg = self.bg();
                    if bg.cancelled() {
                        continue;
                    }
                    self.upload_active = true;
                    let client = self.client.clone();
                    tokio::spawn(async move {
                        run_media_upload(&client, &bg, job, me).await;
                    });
                    return;
                }
                UploadJob::Inventory(job) => {
                    let Some(me) = self.me.clone() else {
                        continue;
                    };
                    let bg = self.bg();
                    if bg.cancelled() {
                        continue;
                    }
                    self.upload_active = true;
                    let client = self.client.clone();
                    let uid = self.uid.clone();
                    let InventoryJob { path, local } = job;
                    tokio::spawn(async move {
                        let result =
                            run_inventory_upload(&client, &bg, &path, local, me, uid).await;
                        if let Some(result) = result {
                            bg.finish(move |actor| actor.finish_inventory_upload(path, result));
                        }
                    });
                    return;
                }
            }
        }
    }

    fn enqueue_outbound(&mut self, job: OutboundConfirm) {
        self.outbound.push_back(job);
        self.start_next_outbound();
    }

    fn start_next_outbound(&mut self) {
        if self.outbound_active {
            return;
        }
        loop {
            let Some(job) = self.outbound.pop_front() else {
                return;
            };
            let hub = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned();
            let Some(hub) = hub else {
                let result = resolve_outbound(job, false);
                self.apply_outbound_result(result);
                continue;
            };
            let bg = self.bg();
            if bg.cancelled() {
                // A session transition is pending. Drop this job and the rest
                // of the queue instead of sending under a stale generation.
                self.outbound.clear();
                return;
            }
            let target = outbound_target(&job);
            let payload = outbound_payload(&job).clone();
            self.outbound_active = true;
            tokio::spawn(async move {
                let sent = hub.send_confirmed(target, vec![payload]).await;
                bg.finish(move |actor| actor.finish_outbound(job, sent));
            });
            return;
        }
    }

    fn finish_outbound(&mut self, job: OutboundConfirm, sent: bool) {
        self.outbound_active = false;
        let result = resolve_outbound(job, sent);
        self.apply_outbound_result(result);
        self.start_next_outbound();
    }

    fn apply_outbound_result(&mut self, result: OutboundResult) {
        match result {
            OutboundResult::Nothing => {}
            OutboundResult::SendFailed { id } => self.emit(Event::SendFailed { id }),
            OutboundResult::PendingRead(payload) => self.pending_reads.push(payload),
            OutboundResult::MediaSent { id, thumbnail } => {
                self.emit(Event::MediaSent { id, thumbnail })
            }
            OutboundResult::MediaFailed { id, error } => {
                self.emit(Event::MediaFailed { id, error })
            }
        }
    }

    fn finish_media_ready(&mut self, outcome: MediaOutcome) {
        match outcome {
            MediaOutcome::Ready {
                id,
                payload,
                thumbnail,
            } => {
                self.enqueue_outbound(OutboundConfirm::Media {
                    id,
                    payload,
                    thumbnail,
                });
            }
            MediaOutcome::Failed { id, error } => self.fail_media(&id, error),
        }
        self.upload_active = false;
        self.start_next_upload();
    }

    fn finish_inventory_upload(&mut self, path: String, result: Result<Record, ApiError>) {
        match result {
            Ok(record) => self.emit(Event::InventoryUploaded { path, record }),
            Err(error) if is_auth_error(&error) => {
                self.clear_session();
                return;
            }
            Err(error) => self.emit(Event::InventoryFailed { path, error }),
        }
        self.upload_active = false;
        self.start_next_upload();
    }

    fn apply_contact_outcome(&mut self, outcome: ContactActionOutcome) {
        match outcome {
            ContactActionOutcome::Rejected(error) => self.emit(Event::Error(error)),
            ContactActionOutcome::Updated { contact, contacts } => match contacts {
                Ok(contacts) => {
                    self.emit(Event::Contacts(contacts));
                    self.emit(Event::ContactsDone);
                    self.emit(Event::ContactUpdated(contact));
                }
                Err(error) if is_auth_error(&error) => self.clear_session(),
                Err(error) => {
                    self.emit(Event::Error(error));
                    self.emit(Event::ContactUpdated(contact));
                }
            },
        }
    }
}

async fn update_profile_request(
    client: &Client,
    me: &str,
    tagline: &Option<String>,
    description: &Option<String>,
) -> Result<(), ApiError> {
    let user = client.user_raw(me).await?;
    let mut profile = user
        .get("profile")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (key, value) in [("tagline", tagline), ("description", description)] {
        if let Some(value) = value {
            let value = value.trim();
            if value.is_empty() {
                profile.remove(key);
            } else {
                profile.insert(key.to_string(), Value::String(value.to_string()));
            }
        }
    }
    client.update_profile_raw(&Value::Object(profile)).await
}

enum PasteLinkOutcome {
    Uploaded(Record),
    Failed(ApiError),
}

async fn run_paste_inventory_link(
    client: &Client,
    bg: &Bg,
    me: &str,
    path: &str,
    uri: &str,
) -> Option<PasteLinkOutcome> {
    if bg.cancelled() {
        return None;
    }
    let Some((owner, target)) = parse_resrec(uri) else {
        return Some(PasteLinkOutcome::Failed(ApiError::Local(
            "Clipboard does not contain a resrec link.".into(),
        )));
    };
    let name = if target.starts_with("R-") {
        if bg.cancelled() {
            return None;
        }
        match client.record_for(&owner, &target).await {
            Ok(record) if record.is_directory() || record.is_link() => record.name,
            Ok(_) => {
                return Some(PasteLinkOutcome::Failed(ApiError::Local(
                    "That link is not a folder.".into(),
                )));
            }
            Err(error) => return Some(PasteLinkOutcome::Failed(error)),
        }
    } else {
        target
            .rsplit('\\')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("Inventory link")
            .to_string()
    };
    if bg.cancelled() {
        return None;
    }
    let record = match crate::inventory::new_link(me, path, &name, uri) {
        Ok(record) => record,
        Err(detail) => return Some(PasteLinkOutcome::Failed(ApiError::Local(detail))),
    };
    if bg.cancelled() {
        return None;
    }
    match client.save_record(&record).await {
        Ok(record) => Some(PasteLinkOutcome::Uploaded(record)),
        Err(error) => Some(PasteLinkOutcome::Failed(error)),
    }
}

enum ContactActionOutcome {
    Rejected(ApiError),
    Updated {
        contact: Contact,
        contacts: Result<Vec<Contact>, ApiError>,
    },
}

async fn run_contact_action(
    client: &Client,
    bg: &Bg,
    me: String,
    hub: Option<Hub>,
    peer_id: String,
    username: String,
    action: ContactAction,
) -> Option<ContactActionOutcome> {
    if bg.cancelled() {
        return None;
    }
    let contacts = client.contacts().await.unwrap_or_default();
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
    if bg.cancelled() {
        return None;
    }
    let Some(hub) = hub else {
        return Some(ContactActionOutcome::Rejected(ApiError::Hub(
            "not connected to the Resonite hub".into(),
        )));
    };
    match hub.invoke("UpdateContact", vec![payload]).await {
        Ok(Value::Bool(true)) => {
            if bg.cancelled() {
                return None;
            }
            let contacts = client.contacts().await;
            Some(ContactActionOutcome::Updated {
                contact: Contact {
                    id: peer_id,
                    owner_id: Some(me),
                    contact_username: Some(username),
                    contact_status: status,
                    is_accepted,
                    profile: existing.as_ref().and_then(|c| c.profile.clone()),
                    latest_message_time: existing.as_ref().and_then(|c| c.latest_message_time),
                    user_status: existing.as_ref().and_then(|c| c.user_status.clone()),
                },
                contacts,
            })
        }
        Ok(value) => Some(ContactActionOutcome::Rejected(ApiError::Hub(format!(
            "contact update rejected: {value}"
        )))),
        Err(error) => Some(ContactActionOutcome::Rejected(error)),
    }
}

async fn open_inventory_link(client: Client, bg: Bg, owner: String, target: String) {
    let mut guard = LinkGuard::new();
    let mut owner = owner;
    let mut target = target;
    loop {
        if bg.cancelled() {
            return;
        }
        if target.starts_with("R-") {
            if let Err(message) = guard.begin(&owner, &target) {
                bg.finish(move |actor| {
                    actor.emit(Event::InventoryFailed {
                        path: target,
                        error: ApiError::Local(message),
                    })
                });
                return;
            }
            match client.record_for(&owner, &target).await {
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
                    bg.finish(move |actor| {
                        actor.emit(Event::InventoryLink {
                            owner,
                            owner_name: record.owner_name.unwrap_or_default(),
                            path,
                            label: record.name,
                        })
                    });
                    return;
                }
                Err(error) if is_auth_error(&error) => {
                    bg.finish(|actor| actor.clear_session());
                    return;
                }
                Err(error) => {
                    bg.finish(move |actor| {
                        actor.emit(Event::InventoryFailed {
                            path: target,
                            error,
                        })
                    });
                    return;
                }
            }
        } else {
            let path = target.replace('/', "\\");
            let label = path.rsplit('\\').next().unwrap_or(&path).to_string();
            bg.finish(move |actor| {
                actor.emit(Event::InventoryLink {
                    owner,
                    owner_name: String::new(),
                    path,
                    label,
                })
            });
            return;
        }
    }
}

async fn run_media_upload(client: &Client, bg: &Bg, job: MediaJob, me: String) {
    if bg.cancelled() {
        return;
    }
    let MediaJob {
        peer_id,
        id,
        at,
        upload,
        kind,
    } = job;
    bg.progress(Event::MediaProgress {
        stage: UploadStage::Preprocessing,
        done: 0,
        total: upload.assets.len() as u64,
    });
    if bg.cancelled() {
        return;
    }
    let diffs = match client.preprocess_record(&upload.record).await {
        Ok(diffs) => diffs,
        Err(error) => {
            bg.finish_media(MediaOutcome::Failed { id, error });
            return;
        }
    };
    if bg.cancelled() {
        return;
    }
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
        if bg.cancelled() {
            return;
        }
        bg.progress(Event::MediaProgress {
            stage: UploadStage::Uploading,
            done: index as u64,
            total,
        });
        if let Err(error) = client.upload_asset(&asset.hash, &asset.data).await {
            bg.finish_media(MediaOutcome::Failed { id, error });
            return;
        }
    }
    if bg.cancelled() {
        return;
    }
    bg.progress(Event::MediaProgress {
        stage: UploadStage::Saving,
        done: total,
        total,
    });
    if let Err(error) = client.save_record(&upload.record).await {
        bg.finish_media(MediaOutcome::Failed { id, error });
        return;
    }
    if bg.cancelled() {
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
            bg.finish_media(MediaOutcome::Failed {
                id,
                error: ApiError::Local(error.to_string()),
            });
            return;
        }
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
    bg.finish_media(MediaOutcome::Ready {
        id,
        payload,
        thumbnail,
    });
}

async fn run_inventory_upload(
    client: &Client,
    bg: &Bg,
    path: &str,
    local: PathBuf,
    me: String,
    uid: String,
) -> Option<Result<Record, ApiError>> {
    let filename = local
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("upload")
        .to_string();
    bg.progress(Event::InventoryProgress {
        path: path.to_string(),
        stage: UploadStage::Reading,
        done: 0,
        total: 1,
    });
    if bg.cancelled() {
        return None;
    }
    if let Ok(metadata) = tokio::fs::metadata(&local).await {
        if metadata.len() > crate::inventory::MAX_UPLOAD_BYTES as u64 {
            return Some(Err(ApiError::Local(UPLOAD_TOO_LARGE.into())));
        }
    }
    if bg.cancelled() {
        return None;
    }
    let data = match read_bounded(&local).await {
        Ok(data) if data.len() > crate::inventory::MAX_UPLOAD_BYTES => {
            return Some(Err(ApiError::Local(UPLOAD_TOO_LARGE.into())));
        }
        Ok(data) => data,
        Err(error) => {
            return Some(Err(ApiError::Local(format!(
                "Could not read {filename}: {error}"
            ))));
        }
    };
    if bg.cancelled() {
        return None;
    }
    let mime = crate::inventory::mime_for(&filename);
    let prepare_path = path.to_string();
    let prepare_filename = filename.clone();
    let upload = match tokio::task::spawn_blocking(move || {
        crate::inventory::prepare_upload(&me, &uid, &prepare_path, &prepare_filename, mime, data)
    })
    .await
    {
        Ok(Ok(upload)) => upload,
        Ok(Err(detail)) => return Some(Err(ApiError::Local(detail))),
        Err(error) => {
            return Some(Err(ApiError::Local(format!(
                "Could not prepare {filename}: {error}"
            ))));
        }
    };
    if bg.cancelled() {
        return None;
    }
    bg.progress(Event::InventoryProgress {
        path: path.to_string(),
        stage: UploadStage::Preprocessing,
        done: 0,
        total: upload.assets.len() as u64,
    });
    let diffs = match client.preprocess_record(&upload.record).await {
        Ok(diffs) => diffs,
        Err(error) => return Some(Err(error)),
    };
    if bg.cancelled() {
        return None;
    }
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
        if bg.cancelled() {
            return None;
        }
        bg.progress(Event::InventoryProgress {
            path: path.to_string(),
            stage: UploadStage::Uploading,
            done,
            total,
        });
        if let Err(error) = client.upload_asset(&asset.hash, &asset.data).await {
            return Some(Err(error));
        }
        done += 1;
    }
    if bg.cancelled() {
        return None;
    }
    bg.progress(Event::InventoryProgress {
        path: path.to_string(),
        stage: UploadStage::Saving,
        done,
        total,
    });
    match client.save_record(&upload.record).await {
        Ok(record) => Some(Ok(record)),
        Err(error) => Some(Err(error)),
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
    fn generation_bumps_and_cancels_background_tasks() {
        let counter = AtomicU64::new(0);
        assert_eq!(bump_generation(&counter), 1);
        assert_eq!(bump_generation(&counter), 2);
        let shared = Arc::new(AtomicU64::new(2));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let current = Bg {
            generation: 2,
            counter: shared.clone(),
            tx: tx.clone(),
        };
        assert!(!current.cancelled());
        let stale = Bg {
            generation: 1,
            counter: shared,
            tx,
        };
        assert!(stale.cancelled());
    }

    #[tokio::test]
    async fn bg_progress_and_finish_are_gated_by_generation() {
        let counter = Arc::new(AtomicU64::new(1));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let bg = Bg {
            generation: 1,
            counter: counter.clone(),
            tx: tx.clone(),
        };
        bg.progress(Event::ContactsDone);
        match rx.recv().await.expect("progress") {
            Internal::Event {
                generation: Some(1),
                event: Event::ContactsDone,
            } => {}
            _ => panic!("unexpected internal message"),
        }
        bg.finish(|_actor| {});
        match rx.recv().await.expect("finish") {
            Internal::Apply {
                generation: Some(1),
                ..
            } => {}
            _ => panic!("unexpected internal message"),
        }
        counter.store(2, Ordering::Release);
        bg.progress(Event::ContactsDone);
        bg.finish(|_actor| {});
        drop(bg);
        drop(tx);
        assert!(rx.recv().await.is_none());
    }

    fn test_actor() -> (Actor, UnboundedReceiver<Event>, UnboundedReceiver<Internal>) {
        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
        let (internal_tx, internal_rx) = tokio::sync::mpsc::unbounded_channel();
        let actor = Actor::new(
            "U-1".into(),
            event_tx,
            Arc::new(AtomicU64::new(0)),
            internal_tx,
        )
        .expect("actor");
        (actor, event_rx, internal_rx)
    }

    #[test]
    fn outbound_targets_and_resolutions_match_hub_semantics() {
        let text = OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({"id": "m1"}),
        };
        let read = OutboundConfirm::MarkRead {
            payload: json!({"ids": ["m1"]}),
        };
        let media = OutboundConfirm::Media {
            id: "m2".into(),
            payload: json!({"id": "m2"}),
            thumbnail: Some("thumb".into()),
        };
        assert_eq!(outbound_target(&text), "SendMessage");
        assert_eq!(outbound_target(&read), "MarkMessagesRead");
        assert_eq!(outbound_target(&media), "SendMessage");
        assert_eq!(outbound_payload(&read), &json!({"ids": ["m1"]}));

        assert_eq!(resolve_outbound(text, true), OutboundResult::Nothing);
        let text = OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({}),
        };
        assert_eq!(
            resolve_outbound(text, false),
            OutboundResult::SendFailed { id: "m1".into() }
        );
        assert_eq!(resolve_outbound(read, true), OutboundResult::Nothing);
        let read = OutboundConfirm::MarkRead {
            payload: json!({"ids": ["m1"]}),
        };
        assert_eq!(
            resolve_outbound(read, false),
            OutboundResult::PendingRead(json!({"ids": ["m1"]}))
        );
        assert_eq!(
            resolve_outbound(media, true),
            OutboundResult::MediaSent {
                id: "m2".into(),
                thumbnail: Some("thumb".into()),
            }
        );
        let media = OutboundConfirm::Media {
            id: "m2".into(),
            payload: json!({}),
            thumbnail: None,
        };
        assert_eq!(
            resolve_outbound(media, false),
            OutboundResult::MediaFailed {
                id: "m2".into(),
                error: "The hub rejected the message".into(),
            }
        );
    }

    #[test]
    fn reset_outbound_state_clears_queue_and_active() {
        let mut outbound = VecDeque::new();
        outbound.push_back(OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({}),
        });
        let mut active = true;
        reset_outbound_state(&mut outbound, &mut active);
        assert!(outbound.is_empty());
        assert!(!active);
    }

    #[tokio::test]
    async fn outbound_queue_resolves_without_hub_in_fifo_order() {
        let (mut actor, mut events, _internal) = test_actor();
        let read_payload = json!({"senderId": "U-2", "ids": ["m1"]});
        actor.enqueue_outbound(OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({"id": "m1"}),
        });
        actor.enqueue_outbound(OutboundConfirm::MarkRead {
            payload: read_payload.clone(),
        });
        actor.enqueue_outbound(OutboundConfirm::Media {
            id: "m2".into(),
            payload: json!({"id": "m2"}),
            thumbnail: Some("thumb".into()),
        });
        actor.enqueue_outbound(OutboundConfirm::Text {
            id: "m3".into(),
            payload: json!({"id": "m3"}),
        });

        assert!(actor.outbound.is_empty());
        assert!(!actor.outbound_active);
        assert_eq!(actor.pending_reads, vec![read_payload]);

        let mut received = Vec::new();
        while let Ok(event) = events.try_recv() {
            received.push(format!("{event:?}"));
        }
        assert_eq!(
            received,
            vec![
                format!("{:?}", Event::SendFailed { id: "m1".into() }),
                format!(
                    "{:?}",
                    Event::MediaFailed {
                        id: "m2".into(),
                        error: "The hub rejected the message".into(),
                    }
                ),
                format!("{:?}", Event::SendFailed { id: "m3".into() }),
            ]
        );
    }

    #[tokio::test]
    async fn outbound_completion_advances_queue_and_emits_media_sent() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.outbound_active = true;
        actor.outbound.push_back(OutboundConfirm::MarkRead {
            payload: json!({"ids": ["m2"]}),
        });
        actor.finish_outbound(
            OutboundConfirm::Media {
                id: "m1".into(),
                payload: json!({"id": "m1"}),
                thumbnail: Some("thumb".into()),
            },
            true,
        );

        assert!(!actor.outbound_active);
        assert!(actor.outbound.is_empty());
        assert_eq!(actor.pending_reads, vec![json!({"ids": ["m2"]})]);
        match events.try_recv().expect("media sent event") {
            Event::MediaSent { id, thumbnail } => {
                assert_eq!(id, "m1");
                assert_eq!(thumbnail.as_deref(), Some("thumb"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn media_ready_queues_outbound_and_advances_upload_pipeline() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.upload_active = true;
        actor
            .upload_queue
            .push_back(UploadJob::Inventory(InventoryJob {
                path: "Inventory".into(),
                local: PathBuf::from("missing.bin"),
            }));
        actor.finish_media_ready(MediaOutcome::Ready {
            id: "m1".into(),
            payload: json!({"id": "m1"}),
            thumbnail: Some("thumb".into()),
        });

        assert!(!actor.upload_active);
        assert!(actor.upload_queue.is_empty());
        assert!(actor.outbound.is_empty());
        assert!(!actor.outbound_active);
        match events.try_recv().expect("media outcome event") {
            Event::MediaFailed { id, error } => {
                assert_eq!(id, "m1");
                assert_eq!(error, "The hub rejected the message");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn reset_offload_clears_upload_and_outbound_state() {
        let (mut actor, _events, _internal) = test_actor();
        actor.upload_active = true;
        actor
            .upload_queue
            .push_back(UploadJob::Inventory(InventoryJob {
                path: "Inventory".into(),
                local: PathBuf::from("x.bin"),
            }));
        actor.outbound_active = true;
        actor.outbound.push_back(OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({}),
        });
        actor.reset_offload();
        assert!(!actor.upload_active);
        assert!(actor.upload_queue.is_empty());
        assert!(!actor.outbound_active);
        assert!(actor.outbound.is_empty());
    }

    #[tokio::test]
    async fn stale_internal_apply_is_dropped_after_generation_change() {
        let (mut actor, _events, _internal) = test_actor();
        actor.advance_generation();
        assert_eq!(actor.generation, 1);
        let applied = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = applied.clone();
        actor.on_internal(Internal::Apply {
            generation: Some(1),
            apply: Box::new(move |_actor| {
                flag.store(true, Ordering::Release);
            }),
        });
        assert!(applied.load(Ordering::Acquire));

        actor.advance_generation();
        let applied = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = applied.clone();
        actor.on_internal(Internal::Apply {
            generation: Some(1),
            apply: Box::new(move |_actor| {
                flag.store(true, Ordering::Release);
            }),
        });
        assert!(!applied.load(Ordering::Acquire));

        // A counter bump before the actor handles the transition also makes
        // completions stale even if the actor's local generation has not moved.
        let bumped = actor.generation_counter.load(Ordering::Acquire);
        actor.generation = bumped;
        bump_generation(&actor.generation_counter);
        let applied = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = applied.clone();
        actor.on_internal(Internal::Apply {
            generation: Some(bumped),
            apply: Box::new(move |_actor| {
                flag.store(true, Ordering::Release);
            }),
        });
        assert!(!applied.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn logout_emits_logged_out_and_clears_local_state() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.me = Some("U-1".into());
        actor.upload_active = true;
        actor.outbound_active = true;
        actor.outbound.push_back(OutboundConfirm::Text {
            id: "m1".into(),
            payload: json!({}),
        });
        actor.pending_reads.push(json!({"ids": ["m1"]}));
        actor.known_keys.insert("key".into());

        actor.handle(Command::Logout).await;

        match events.try_recv().expect("logged out") {
            Event::LoggedOut => {}
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(events.try_recv().is_err());
        assert!(actor.auth.is_none());
        assert!(actor.me.is_none());
        assert!(actor.hub.is_none());
        assert!(!actor.upload_active);
        assert!(!actor.outbound_active);
        assert!(actor.outbound.is_empty());
        assert!(actor.pending_reads.is_empty());
        assert!(actor.known_keys.is_empty());
        assert_eq!(actor.generation, 1);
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
