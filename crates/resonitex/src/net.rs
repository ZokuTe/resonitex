//! Backend actor: HTTP calls, the SignalR connection, and command handling.
//!
//! The UI never touches the network directly. It sends [`Command`]s and
//! receives [`Event`]s, which keeps all blocking or async work off the render
//! thread and gives one place to reason about reconnects.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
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
use tokio::sync::mpsc::{Receiver, Sender, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use crate::prefs::StoredAuth;
use crate::spool::{self, SpooledUpload};

pub(crate) const MAX_UPLOAD_QUEUE: usize = 8;
pub(crate) const MAX_OUTBOUND_QUEUE: usize = 64;
pub(crate) const NET_INTERNAL_CAPACITY: usize = 256;
pub(crate) const MAX_PENDING_READ_IDS_PER_PEER: usize = 2000;
pub(crate) const MAX_PENDING_READ_PEERS: usize = 256;
const MAX_KNOWN_KEYS: usize = 1024;

/// Coarse request identity used to cancel superseded background loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RequestKey {
    Status,
    Worlds,
    MyWorlds,
    GroupWorlds,
    Inventory,
    AllRecords,
    Thread,
    Sessions,
    SessionDetail,
    SearchUsers,
    UserWorlds,
    // Reserved so a bootstrap reload gets its own cancellable key; no request issues it yet.
    #[allow(dead_code)]
    Bootstrap,
    CatchUp,
}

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
    /// Drops the current session locally without revoking the token or
    /// emitting `LoggedOut`; used while switching or adding accounts.
    Detach,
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
    // Reserved for an explicit status-page refresh; the view does not dispatch it yet.
    #[allow(dead_code)]
    RefreshStats,
    UpdateProfile {
        tagline: Option<String>,
        description: Option<String>,
    },
    LoadUserWorlds {
        seq: u64,
        user_id: String,
    },
    /// Ask the hub for a fresh presence snapshot for all contacts.
    RefreshPresence,
    SetOnlineStatus(OnlineStatus),
    HeartbeatStatus,
    LoadInventory {
        seq: u64,
        owner: String,
        path: String,
    },
    LoadAllRecords {
        seq: u64,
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
    DeleteRecords {
        seq: u64,
        ids: Vec<String>,
    },
    DeleteFolder {
        path: String,
        id: String,
    },
    MoveRecord {
        seq: u64,
        id: String,
        path: String,
    },
    EnsureFolders {
        seq: u64,
        folders: Vec<(String, String)>,
    },
    UploadInventory {
        upload_id: u64,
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
    /// Initial profile fetch for a login/resume session failed (non-auth).
    MeFailed(ApiError),
    Contacts(Vec<Contact>),
    ContactUpdated(Contact),
    ContactsDone,
    /// Initial contact fetch for a login/resume session failed (non-auth).
    ContactsFailed(ApiError),
    /// Initial recent-message fetch for a login/resume session failed.
    ThreadsFailed(ApiError),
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
        id: String,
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
    AllRecords {
        seq: u64,
        records: Vec<Record>,
    },
    AllRecordsFailed {
        seq: u64,
        error: ApiError,
    },
    RecordAction {
        seq: u64,
        kind: RecordActionKind,
        error: Option<ApiError>,
    },
    InventoryLink {
        owner: String,
        owner_name: String,
        path: String,
        label: String,
    },
    InventoryFailed {
        upload_id: Option<u64>,
        path: String,
        error: ApiError,
    },
    InventoryStorage(StorageQuota),
    /// Account storage refresh failed (non-auth).
    StorageFailed(ApiError),
    InventoryProgress {
        upload_id: Option<u64>,
        path: String,
        stage: UploadStage,
        done: u64,
        total: u64,
    },
    InventoryUploaded {
        upload_id: Option<u64>,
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
pub enum RecordActionKind {
    Move,
    Repair,
    Delete,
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

#[derive(Clone)]
struct Bg {
    generation: u64,
    counter: Arc<AtomicU64>,
    tx: Sender<Internal>,
}

impl Bg {
    fn cancelled(&self) -> bool {
        self.counter.load(Ordering::Acquire) != self.generation
    }

    async fn progress(&self, event: Event) {
        if self.cancelled() {
            return;
        }
        let _ = self
            .tx
            .send(Internal::Event {
                generation: Some(self.generation),
                event,
            })
            .await;
    }

    async fn finish(&self, apply: impl FnOnce(&mut Actor) + Send + 'static) {
        if self.cancelled() {
            return;
        }
        let _ = self
            .tx
            .send(Internal::Apply {
                generation: Some(self.generation),
                apply: Box::new(apply),
            })
            .await;
    }

    async fn finish_media(&self, outcome: MediaOutcome) {
        if self.cancelled() {
            return;
        }
        let _ = self
            .tx
            .send(Internal::MediaReady {
                generation: self.generation,
                outcome,
            })
            .await;
    }
}

fn bump_generation(counter: &AtomicU64) -> u64 {
    counter.fetch_add(1, Ordering::AcqRel) + 1
}

struct MediaJob {
    peer_id: String,
    id: String,
    at: DateTime<Utc>,
    upload: SpooledUpload,
    kind: crate::inventory::MessageMediaKind,
}

struct InventoryJob {
    upload_id: u64,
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
        payload: Option<Value>,
    },
    MarkRead {
        pending: PendingRead,
    },
    Media {
        id: String,
        payload: Option<Value>,
        thumbnail: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingRead {
    peer_id: String,
    ids: BTreeSet<String>,
    read_at: String,
}

impl PendingRead {
    fn payload(&self) -> Value {
        json!({
            "senderId": &self.peer_id,
            "ids": &self.ids,
            "readTime": &self.read_at,
        })
    }
}

#[derive(Debug, Clone)]
struct PendingReads {
    ids: BTreeSet<String>,
    read_at: String,
    updated: u64,
}

#[derive(Debug, PartialEq)]
enum OutboundResult {
    Nothing,
    SendFailed {
        id: String,
    },
    PendingRead(PendingRead),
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

/// Move the wire payload out of the job instead of cloning it; the remaining
/// job only keeps the metadata needed to resolve the result.
fn take_outbound_payload(job: &mut OutboundConfirm) -> Value {
    match job {
        OutboundConfirm::Text { payload, .. } | OutboundConfirm::Media { payload, .. } => {
            payload.take().unwrap_or(Value::Null)
        }
        OutboundConfirm::MarkRead { pending } => pending.payload(),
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
        OutboundConfirm::MarkRead { pending } => {
            if sent {
                OutboundResult::Nothing
            } else {
                OutboundResult::PendingRead(pending)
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
        let (internal_tx, internal_rx) = tokio::sync::mpsc::channel(NET_INTERNAL_CAPACITY);
        let actor = Actor::new(uid, events, generation.clone(), internal_tx)?;
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        runtime.spawn(async move {
            actor.run(rx, internal_rx).await;
        });
        let heartbeat_tx = tx.clone();
        runtime.spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(30));
            // After OS sleep or a long suspend, do not replay every missed
            // heartbeat in a burst; one fresh heartbeat is enough.
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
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
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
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
            Command::Login { .. } | Command::Resume { .. } | Command::Detach | Command::Logout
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
    internal_tx: Sender<Internal>,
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
    known_keys_order: VecDeque<String>,
    pending_reads: HashMap<String, PendingReads>,
    pending_read_flushing: HashSet<String>,
    pending_read_clock: u64,
    keyed: HashMap<RequestKey, JoinHandle<()>>,
    online_status: OnlineStatus,
    status_session_id: String,
    status_hash_salt: String,
}

impl Actor {
    fn new(
        uid: String,
        events: UnboundedSender<Event>,
        generation_counter: Arc<AtomicU64>,
        internal_tx: Sender<Internal>,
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
            known_keys_order: VecDeque::new(),
            pending_reads: HashMap::new(),
            pending_read_flushing: HashSet::new(),
            pending_read_clock: 0,
            keyed: HashMap::new(),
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
        self.abort_all_keyed();
        self.generation = bump_generation(&self.generation_counter);
    }

    fn abort_keyed(&mut self, key: RequestKey) {
        if let Some(handle) = self.keyed.remove(&key) {
            handle.abort();
        }
    }

    fn abort_all_keyed(&mut self) {
        for (_, handle) in self.keyed.drain() {
            handle.abort();
        }
    }

    fn reset_offload(&mut self) {
        self.abort_all_keyed();
        self.upload_queue.clear();
        self.upload_active = false;
        reset_outbound_state(&mut self.outbound, &mut self.outbound_active);
        self.pending_reads.clear();
        self.pending_read_flushing.clear();
        self.known_keys.clear();
        self.known_keys_order.clear();
        spool::clear_spool();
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

    /// Start a background request that supersedes any earlier request with the
    /// same coarse key. Aborting a task is asynchronous-safe and the old task's
    /// generation-gated completions are dropped even if it finishes first.
    fn spawn_keyed<F, Fut>(&mut self, key: RequestKey, task: F)
    where
        F: FnOnce(Client, Bg) -> Fut + Send + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.abort_keyed(key);
        let bg = self.bg();
        if bg.cancelled() {
            return;
        }
        let client = self.client.clone();
        let handle = tokio::spawn(async move {
            task(client, bg).await;
        });
        self.keyed.insert(key, handle);
    }

    fn online_is_invisible(&self) -> bool {
        matches!(self.online_status, OnlineStatus::Invisible)
    }

    /// Tell the hub where this client is present. `Invisible` is broadcast as
    /// an offline/absent status, matching Resonite's own chat clients.
    async fn broadcast_status(&self) {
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
        let _ = hub
            .send_async("BroadcastStatus", vec![status, routing])
            .await;
    }

    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
    }

    async fn run(
        mut self,
        mut commands: UnboundedReceiver<Command>,
        mut internal_rx: Receiver<Internal>,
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
                    self.on_hub(event).await;
                    if self.pending_catch_up && self.hub_connected {
                        self.pending_catch_up = false;
                        self.catch_up();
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
                self.hub = None;
                self.hub_events = None;
                self.hub_connected = false;
                self.had_hub = false;
                self.pending_catch_up = false;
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
                                bg.finish(|actor| actor.clear_session()).await
                            }
                            Err(error) => {
                                tracing::warn!(%error, "session keep-alive failed");
                            }
                        }
                    });
                }
            }
            Command::Detach => {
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
                self.known_keys_order.clear();
                self.pending_reads.clear();
                self.pending_read_flushing.clear();
                self.emit(Event::LoggedOut);
            }
            Command::RefreshContacts => {
                self.spawn_bg(|client, bg| async move {
                    match client.contacts().await {
                        Ok(contacts) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::Contacts(contacts));
                                actor.emit(Event::ContactsDone);
                            })
                            .await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                if is_auth_error(&error) {
                                    actor.clear_session();
                                } else {
                                    actor.emit(Event::Error(error));
                                }
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadThread { peer_id } => {
                if self.me.is_none() {
                    return;
                }
                self.spawn_keyed(RequestKey::Thread, move |client, bg| async move {
                    match client.messages_with(&peer_id, Some(100)).await {
                        Ok(mut messages) => {
                            messages.reverse();
                            bg.finish(move |actor| actor.emit(Event::Thread { peer_id, messages }))
                                .await;
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::ThreadFailed { peer_id, error })
                            })
                            .await
                        }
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
                self.enqueue_outbound(OutboundConfirm::Text {
                    id,
                    payload: Some(payload),
                });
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
                // Spool the prepared payload immediately when the actor receives
                // it, then drop the in-memory bytes before the job queues up.
                match spool::spool_upload(upload) {
                    Ok(upload) => self.enqueue_upload(UploadJob::Media(MediaJob {
                        peer_id,
                        id,
                        at,
                        upload,
                        kind,
                    })),
                    Err(error) => self.emit(Event::MediaFailed {
                        id,
                        error: format!("Could not stage the upload: {error}"),
                    }),
                }
            }
            Command::MarkRead { peer_id, ids } => {
                if ids.is_empty() {
                    return;
                }
                let pending = PendingRead {
                    peer_id,
                    ids: ids.into_iter().collect(),
                    read_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                };
                if self.hub.is_none() {
                    self.record_pending_read(pending);
                } else {
                    self.enqueue_outbound(OutboundConfirm::MarkRead { pending });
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
                        bg.finish(move |actor| actor.apply_contact_outcome(outcome))
                            .await;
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
                self.spawn_keyed(RequestKey::SearchUsers, move |client, bg| async move {
                    let users = if query.starts_with("U-") {
                        client
                            .user_by_id(&query)
                            .await
                            .map(|user| vec![user])
                            .unwrap_or_default()
                    } else {
                        client.search_users(&query).await.unwrap_or_default()
                    };
                    bg.finish(move |actor| actor.emit(Event::SearchResults { query, users }))
                        .await;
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
                        })
                        .await;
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
                        Ok(()) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::ProfileUpdated {
                                    tagline,
                                    description,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::ProfileFailed(error.to_string()))
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadUserWorlds { seq, user_id } => {
                self.spawn_keyed(RequestKey::UserWorlds, move |client, bg| async move {
                    let search = WorldSearch {
                        count: 8,
                        owner_id: Some(user_id.clone()),
                        ..WorldSearch::default()
                    };
                    match client.search_worlds(&search).await {
                        Ok(response) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::UserWorlds {
                                    seq,
                                    user_id,
                                    records: response.records,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::UserWorldsFailed {
                                    seq,
                                    user_id,
                                    error,
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadInventory { seq, owner, path } => {
                self.spawn_keyed(RequestKey::Inventory, move |client, bg| async move {
                    match client.records_for(&owner, Some(&path)).await {
                        Ok(records) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::Inventory {
                                    seq,
                                    owner,
                                    path,
                                    records,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryLoadFailed { seq, path, error })
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadAllRecords { seq } => {
                self.spawn_keyed(RequestKey::AllRecords, move |client, bg| async move {
                    match client.records(None).await {
                        Ok(records) => {
                            bg.finish(move |actor| actor.emit(Event::AllRecords { seq, records }))
                                .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::AllRecordsFailed { seq, error })
                            })
                            .await
                        }
                    }
                });
            }
            Command::OpenInventoryLink { owner, target } => {
                self.spawn_bg(move |client, bg| open_inventory_link(client, bg, owner, target));
            }
            Command::RefreshStorage => {
                self.spawn_bg(|client, bg| async move {
                    match client.storage().await {
                        Ok(storage) => {
                            bg.finish(move |actor| actor.emit(Event::InventoryStorage(storage)))
                                .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::StorageFailed(error)))
                                .await
                        }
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
                        Ok(record) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryUploaded {
                                    upload_id: None,
                                    path,
                                    record,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryFailed {
                                    upload_id: None,
                                    path,
                                    error,
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::DeleteRecord { path, id } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.delete_record(&id).await {
                        Ok(()) => {
                            bg.finish(move |actor| actor.emit(Event::InventoryDeleted { path }))
                                .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryFailed {
                                    upload_id: None,
                                    path,
                                    error,
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::DeleteRecords { seq, ids } => {
                self.spawn_bg(move |client, bg| async move {
                    let mut first_error = None;
                    for id in ids {
                        if bg.cancelled() {
                            return;
                        }
                        if let Err(failure) = client.delete_record(&id).await {
                            if is_auth_error(&failure) {
                                bg.finish(|actor| actor.clear_session()).await;
                                return;
                            }
                            if first_error.is_none() {
                                first_error = Some(failure);
                            }
                        }
                    }
                    match first_error {
                        None => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Delete,
                                    error: None,
                                })
                            })
                            .await
                        }
                        Some(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Delete,
                                    error: Some(error),
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::DeleteFolder { path, id } => {
                self.spawn_bg(move |client, bg| async move {
                    let records = match client.records(None).await {
                        Ok(records) => records,
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await;
                            return;
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryFailed {
                                    upload_id: None,
                                    path,
                                    error,
                                })
                            })
                            .await;
                            return;
                        }
                    };
                    let ids = crate::inventory::delete_order(&records, &id);
                    let mut first_error = None;
                    for id in ids {
                        if bg.cancelled() {
                            return;
                        }
                        if let Err(failure) = client.delete_record(&id).await {
                            if is_auth_error(&failure) {
                                bg.finish(|actor| actor.clear_session()).await;
                                return;
                            }
                            if first_error.is_none() {
                                first_error = Some(failure);
                            }
                        }
                    }
                    match first_error {
                        None => {
                            bg.finish(move |actor| actor.emit(Event::InventoryDeleted { path }))
                                .await
                        }
                        Some(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryFailed {
                                    upload_id: None,
                                    path,
                                    error,
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::MoveRecord { seq, id, path } => {
                let Some(me) = self.me.clone() else {
                    self.emit(Event::RecordAction {
                        seq,
                        kind: RecordActionKind::Move,
                        error: Some(ApiError::Local("Not signed in.".into())),
                    });
                    return;
                };
                let machine = self.uid.clone();
                self.spawn_bg(move |client, bg| async move {
                    let result = async {
                        let mut record = client.record_for(&me, &id).await?;
                        if record.is_deleted
                            || record.is_directory()
                            || record
                                .path
                                .as_deref()
                                .filter(|path| !path.trim().is_empty())
                                .is_none()
                        {
                            return Err(ApiError::Local("Record cannot be moved.".into()));
                        }
                        record.path = Some(path);
                        record.last_modification_time = Some(Utc::now());
                        let version = record.version.get_or_insert_with(Default::default);
                        version.local_version = version.local_version.saturating_add(1);
                        version.last_modifying_user_id = Some(me.clone());
                        version.last_modifying_machine_id = Some(machine.clone());
                        client.save_record(&record).await?;
                        Ok::<(), ApiError>(())
                    }
                    .await;
                    match result {
                        Ok(()) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Move,
                                    error: None,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Move,
                                    error: Some(error),
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::EnsureFolders { seq, folders } => {
                let Some(me) = self.me.clone() else {
                    self.emit(Event::RecordAction {
                        seq,
                        kind: RecordActionKind::Repair,
                        error: Some(ApiError::Local("Not signed in.".into())),
                    });
                    return;
                };
                self.spawn_bg(move |client, bg| async move {
                    let mut error = None;
                    for (path, name) in folders {
                        if bg.cancelled() {
                            return;
                        }
                        let record = match crate::inventory::new_directory(&me, &path, &name) {
                            Ok(record) => record,
                            Err(detail) => {
                                error = Some(ApiError::Local(detail));
                                break;
                            }
                        };
                        if let Err(failure) = client.save_record(&record).await {
                            if is_auth_error(&failure) {
                                bg.finish(|actor| actor.clear_session()).await;
                                return;
                            }
                            error = Some(failure);
                            break;
                        }
                    }
                    match error {
                        None => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Repair,
                                    error: None,
                                })
                            })
                            .await
                        }
                        Some(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::RecordAction {
                                    seq,
                                    kind: RecordActionKind::Repair,
                                    error: Some(error),
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::UploadInventory {
                upload_id,
                path,
                local,
            } => {
                self.enqueue_upload(UploadJob::Inventory(InventoryJob {
                    upload_id,
                    path,
                    local,
                }));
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
                        PasteLinkOutcome::Uploaded(record) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryUploaded {
                                    upload_id: None,
                                    path,
                                    record,
                                })
                            })
                            .await
                        }
                        PasteLinkOutcome::Failed(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        PasteLinkOutcome::Failed(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::InventoryFailed {
                                    upload_id: None,
                                    path,
                                    error,
                                })
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadWorlds {
                seq,
                search,
                append,
            } => {
                self.spawn_keyed(RequestKey::Worlds, move |client, bg| async move {
                    match client.search_worlds(&search).await {
                        Ok(response) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::Worlds {
                                    seq,
                                    records: response.records,
                                    has_more_results: response.has_more_results,
                                    append,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                                .await
                        }
                    }
                });
            }
            Command::LoadMyWorlds { seq } => {
                self.spawn_keyed(RequestKey::MyWorlds, move |client, bg| async move {
                    match client.records(None).await {
                        Ok(records) => {
                            let records = records
                                .into_iter()
                                .filter(|record| {
                                    record.kind() == RecordKind::World && !record.is_deleted
                                })
                                .collect();
                            bg.finish(move |actor| actor.emit(Event::MyWorlds { seq, records }))
                                .await;
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                                .await
                        }
                    }
                });
            }
            Command::LoadGroupWorlds { seq } => {
                self.spawn_keyed(RequestKey::GroupWorlds, move |client, bg| async move {
                    match fetch_group_worlds(client).await {
                        Ok(records) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::Worlds {
                                    seq,
                                    records,
                                    has_more_results: false,
                                    append: false,
                                })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::WorldsFailed { seq, error }))
                                .await
                        }
                    }
                });
            }
            Command::LoadWorldDetail { seq, owner, id } => {
                self.spawn_bg(move |client, bg| async move {
                    match client.record_for(&owner, &id).await {
                        Ok(record) => {
                            bg.finish(move |actor| actor.emit(Event::WorldDetail { seq, record }))
                                .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::WorldDetailFailed { seq, error })
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadSessions { seq, query } => {
                self.spawn_keyed(RequestKey::Sessions, move |client, bg| async move {
                    match client.sessions(&query).await {
                        Ok(sessions) => {
                            bg.finish(move |actor| actor.emit(Event::Sessions { seq, sessions }))
                                .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| actor.emit(Event::SessionsFailed { seq, error }))
                                .await
                        }
                    }
                });
            }
            Command::LoadSession { seq, id } => {
                self.spawn_keyed(RequestKey::SessionDetail, move |client, bg| async move {
                    match client.session(&id).await {
                        Ok(session) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::SessionDetail { seq, session })
                            })
                            .await
                        }
                        Err(error) if is_auth_error(&error) => {
                            bg.finish(|actor| actor.clear_session()).await
                        }
                        Err(error) => {
                            bg.finish(move |actor| {
                                actor.emit(Event::SessionDetailFailed { seq, error })
                            })
                            .await
                        }
                    }
                });
            }
            Command::LoadServerStatus { seq } => {
                self.spawn_keyed(RequestKey::Status, move |client, bg| async move {
                    let result = fetch_server_status(client).await;
                    if bg.cancelled() {
                        return;
                    }
                    bg.finish(move |actor| match result {
                        Ok(status) => actor.emit(Event::ServerStatus { seq, status }),
                        Err(error) => actor.emit(Event::ServerStatusFailed { seq, error }),
                    })
                    .await;
                });
            }
            Command::RefreshPresence => {
                if let Some(hub) = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned() {
                    let _ = hub
                        .send_async(
                            "RequestStatus",
                            vec![Value::Null, json!(self.online_is_invisible())],
                        )
                        .await;
                }
            }
            Command::SetOnlineStatus(status) => {
                self.online_status = status;
                self.broadcast_status().await;
            }
            Command::HeartbeatStatus => {
                if !self.online_is_invisible() {
                    self.broadcast_status().await;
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
            Err(error) => self.emit(Event::MeFailed(error)),
        }

        let contacts_ok = self.fetch_contacts().await;
        if self.auth.is_none() {
            return;
        }
        if contacts_ok {
            match self.client.recent_messages(100).await {
                Ok(messages) => self.emit(Event::Thread {
                    peer_id: String::new(),
                    messages,
                }),
                Err(error) if is_auth_error(&error) => {
                    self.clear_session();
                    return;
                }
                Err(error) => self.emit(Event::ThreadsFailed(error)),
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
        self.pending_read_flushing.clear();
        self.known_keys.clear();
        self.known_keys_order.clear();
        self.emit(Event::LoggedOut);
    }

    /// The hub only delivers live events; after a reconnect, pull the tail of
    /// the message history so anything missed while offline shows up. Runs off
    /// the actor so a slow/flaky HTTP catch-up never delays queued hub status
    /// and contact events from being applied.
    fn catch_up(&mut self) {
        self.spawn_keyed(RequestKey::CatchUp, |client, bg| async move {
            match client.recent_messages(100).await {
                Ok(messages) => {
                    bg.finish(move |actor| {
                        actor.emit(Event::Thread {
                            peer_id: String::new(),
                            messages,
                        })
                    })
                    .await;
                }
                Err(error) if is_auth_error(&error) => {
                    bg.finish(|actor| actor.clear_session()).await;
                }
                Err(error) => {
                    tracing::warn!(%error, "recent message catch-up failed");
                }
            }
        });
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
                self.emit(Event::ContactsFailed(error));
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

    async fn on_hub(&mut self, event: HubEvent) {
        match event {
            HubEvent::Connected => {
                let first = !self.had_hub;
                self.had_hub = true;
                self.pending_catch_up = !first;
                self.hub_connected = true;
                self.known_keys.clear();
                self.known_keys_order.clear();
                self.pending_read_flushing.clear();
                self.emit(Event::HubConnected);
                let hub = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned();
                if let Some(hub) = hub {
                    // Presence and contact snapshots are re-requested on every
                    // (re)connect. Await queueing so a momentarily full command
                    // queue cannot silently lose the resync and leave stale
                    // statuses behind.
                    let _ = hub
                        .stream_async("contacts", "InitializeContacts", Vec::new())
                        .await;
                    let _ = hub
                        .send_async(
                            "RequestStatus",
                            vec![Value::Null, json!(self.online_is_invisible())],
                        )
                        .await;
                    self.broadcast_status().await;
                    self.flush_pending_reads();
                }
            }
            HubEvent::Disconnected(reason) => {
                self.hub_connected = false;
                self.pending_read_flushing.clear();
                if is_auth_reason(&reason) {
                    self.clear_session();
                } else {
                    self.emit(Event::HubDisconnected(reason));
                }
            }
            HubEvent::Reconnecting { in_secs, .. } => {
                self.hub_connected = false;
                self.pending_read_flushing.clear();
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
                    if let Some(hub) = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned() {
                        let _ = hub
                            .send_async(
                                "RequestStatus",
                                vec![json!(sender), json!(self.online_is_invisible())],
                            )
                            .await;
                    }
                }
                if let Some(message) = event.message("MessageSent") {
                    self.emit(Event::Sent(message));
                }
                if let Some((ids, recipient)) = event.messages_read() {
                    self.emit(Event::Read { ids, recipient });
                }
                if let Some(status) = event.status() {
                    let mut keys_to_listen = Vec::new();
                    for session in &status.sessions {
                        if let Some(key) = session.broadcast_key.as_ref()
                            && self.remember_known_key(key)
                        {
                            keys_to_listen.push(key.clone());
                        }
                    }
                    if let Some(hub) = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned() {
                        for key in keys_to_listen {
                            let _ = hub.send_async("ListenOnKey", vec![json!(key)]).await;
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

    fn remember_known_key(&mut self, key: &str) -> bool {
        if !self.known_keys.insert(key.to_string()) {
            return false;
        }
        self.known_keys_order.push_back(key.to_string());
        while self.known_keys.len() > MAX_KNOWN_KEYS {
            let Some(oldest) = self.known_keys_order.pop_front() else {
                break;
            };
            self.known_keys.remove(&oldest);
        }
        true
    }

    fn record_pending_read(&mut self, pending: PendingRead) {
        if pending.ids.is_empty() {
            return;
        }
        if !self.pending_reads.contains_key(&pending.peer_id)
            && self.pending_reads.len() >= MAX_PENDING_READ_PEERS
            && let Some(oldest) = self
                .pending_reads
                .iter()
                .min_by(|(a_key, a), (b_key, b)| {
                    a.updated.cmp(&b.updated).then_with(|| a_key.cmp(b_key))
                })
                .map(|(key, _)| key.clone())
        {
            self.pending_reads.remove(&oldest);
        }
        self.pending_read_clock = self.pending_read_clock.wrapping_add(1);
        let updated = self.pending_read_clock;
        let entry = self
            .pending_reads
            .entry(pending.peer_id)
            .or_insert_with(|| PendingReads {
                ids: BTreeSet::new(),
                read_at: pending.read_at.clone(),
                updated,
            });
        entry.read_at = pending.read_at;
        entry.updated = updated;
        for id in pending.ids {
            if entry.ids.len() >= MAX_PENDING_READ_IDS_PER_PEER && !entry.ids.contains(&id) {
                entry.ids.pop_first();
            }
            entry.ids.insert(id);
        }
        while entry.ids.len() > MAX_PENDING_READ_IDS_PER_PEER {
            entry.ids.pop_first();
        }
    }

    fn flush_pending_reads(&mut self) {
        let Some(hub) = self.hub.as_ref().filter(|hub| hub.is_connected()).cloned() else {
            return;
        };
        let bg = self.bg();
        if bg.cancelled() {
            return;
        }
        let peers: Vec<String> = self
            .pending_reads
            .keys()
            .filter(|peer| !self.pending_read_flushing.contains(*peer))
            .cloned()
            .collect();
        for peer in peers {
            let Some(entry) = self.pending_reads.get(&peer) else {
                continue;
            };
            let ids: BTreeSet<String> = entry
                .ids
                .iter()
                .take(MAX_PENDING_READ_IDS_PER_PEER)
                .cloned()
                .collect();
            if ids.is_empty() {
                continue;
            }
            let pending = PendingRead {
                peer_id: peer.clone(),
                ids: ids.clone(),
                read_at: entry.read_at.clone(),
            };
            let payload = pending.payload();
            self.pending_read_flushing.insert(peer.clone());
            let hub = hub.clone();
            let bg = bg.clone();
            tokio::spawn(async move {
                let sent = hub.send_confirmed("MarkMessagesRead", vec![payload]).await;
                bg.finish(move |actor| actor.finish_pending_read_flush(&peer, &ids, sent))
                    .await;
            });
        }
    }

    fn finish_pending_read_flush(&mut self, peer: &str, sent_ids: &BTreeSet<String>, sent: bool) {
        self.pending_read_flushing.remove(peer);
        if !sent {
            // Keep every id so the next connection or retry can resend it.
            return;
        }
        let (empty, remaining) = if let Some(entry) = self.pending_reads.get_mut(peer) {
            for id in sent_ids {
                entry.ids.remove(id);
            }
            (entry.ids.is_empty(), !entry.ids.is_empty())
        } else {
            (false, false)
        };
        if empty {
            self.pending_reads.remove(peer);
        }
        if remaining {
            // New ids may have been merged while the confirmed send was in
            // flight; send them on the next connection or now if still online.
            self.flush_pending_reads();
        }
    }

    fn fail_upload_job(&mut self, job: UploadJob, message: &str) {
        match job {
            UploadJob::Media(job) => self.emit(Event::MediaFailed {
                id: job.id,
                error: message.to_string(),
            }),
            UploadJob::Inventory(job) => self.emit(Event::InventoryFailed {
                upload_id: Some(job.upload_id),
                path: job.path,
                error: ApiError::Local(message.to_string()),
            }),
        }
    }

    fn enqueue_upload(&mut self, job: UploadJob) {
        if self.upload_queue.len() >= MAX_UPLOAD_QUEUE {
            self.fail_upload_job(job, "Upload queue is full");
            return;
        }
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
                    let InventoryJob {
                        upload_id,
                        path,
                        local,
                    } = job;
                    tokio::spawn(async move {
                        let result =
                            run_inventory_upload(&client, &bg, upload_id, &path, local, me, uid)
                                .await;
                        if let Some(result) = result {
                            bg.finish(move |actor| {
                                actor.finish_inventory_upload(upload_id, path, result)
                            })
                            .await;
                        }
                    });
                    return;
                }
            }
        }
    }

    fn enqueue_outbound(&mut self, job: OutboundConfirm) {
        if self.outbound.len() >= MAX_OUTBOUND_QUEUE {
            let result = resolve_outbound(job, false);
            self.apply_outbound_result(result);
            return;
        }
        self.outbound.push_back(job);
        self.start_next_outbound();
    }

    fn start_next_outbound(&mut self) {
        if self.outbound_active {
            return;
        }
        loop {
            let Some(mut job) = self.outbound.pop_front() else {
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
            let payload = take_outbound_payload(&mut job);
            self.outbound_active = true;
            tokio::spawn(async move {
                let sent = hub.send_confirmed(target, vec![payload]).await;
                bg.finish(move |actor| actor.finish_outbound(job, sent))
                    .await;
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
            OutboundResult::PendingRead(pending) => self.record_pending_read(pending),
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
                    payload: Some(payload),
                    thumbnail,
                });
            }
            MediaOutcome::Failed { id, error } => self.fail_media(&id, error),
        }
        self.upload_active = false;
        self.start_next_upload();
    }

    fn finish_inventory_upload(
        &mut self,
        upload_id: u64,
        path: String,
        result: Result<Record, ApiError>,
    ) {
        match result {
            Ok(record) => self.emit(Event::InventoryUploaded {
                upload_id: Some(upload_id),
                path,
                record,
            }),
            Err(error) if is_auth_error(&error) => {
                self.clear_session();
                return;
            }
            Err(error) => self.emit(Event::InventoryFailed {
                upload_id: Some(upload_id),
                path,
                error,
            }),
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
                        upload_id: None,
                        path: target,
                        error: ApiError::Local(message),
                    })
                })
                .await;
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
                    })
                    .await;
                    return;
                }
                Err(error) if is_auth_error(&error) => {
                    bg.finish(|actor| actor.clear_session()).await;
                    return;
                }
                Err(error) => {
                    bg.finish(move |actor| {
                        actor.emit(Event::InventoryFailed {
                            upload_id: None,
                            path: target,
                            error,
                        })
                    })
                    .await;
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
            })
            .await;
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
    let stale_error =
        |error: std::io::Error| ApiError::Local(format!("Could not read staged upload: {error}"));
    let meta = match upload.asset_meta() {
        Ok(meta) => meta,
        Err(error) => {
            bg.finish_media(MediaOutcome::Failed {
                id,
                error: stale_error(error),
            })
            .await;
            return;
        }
    };
    let record = match upload.record() {
        Ok(record) => record,
        Err(error) => {
            bg.finish_media(MediaOutcome::Failed {
                id,
                error: stale_error(error),
            })
            .await;
            return;
        }
    };
    bg.progress(Event::MediaProgress {
        id: id.clone(),
        stage: UploadStage::Preprocessing,
        done: 0,
        total: meta.len() as u64,
    })
    .await;
    if bg.cancelled() {
        return;
    }
    let diffs = match client.preprocess_record(&record).await {
        Ok(diffs) => diffs,
        Err(error) => {
            bg.finish_media(MediaOutcome::Failed { id, error }).await;
            return;
        }
    };
    if bg.cancelled() {
        return;
    }
    let missing: Vec<(usize, &spool::AssetMeta)> = meta
        .iter()
        .enumerate()
        .filter(|(_, asset)| {
            diffs
                .iter()
                .any(|diff| diff.hash == asset.hash && !diff.is_uploaded)
        })
        .collect();
    let total = missing.len() as u64;
    for (uploaded, (index, asset)) in missing.into_iter().enumerate() {
        if bg.cancelled() {
            return;
        }
        bg.progress(Event::MediaProgress {
            id: id.clone(),
            stage: UploadStage::Uploading,
            done: uploaded as u64,
            total,
        })
        .await;
        let bytes = match upload.asset_bytes(index) {
            Ok(bytes) => bytes,
            Err(error) => {
                bg.finish_media(MediaOutcome::Failed {
                    id,
                    error: stale_error(error),
                })
                .await;
                return;
            }
        };
        let result = client.upload_asset(&asset.hash, &bytes).await;
        // Release each asset blob before reading the next one.
        drop(bytes);
        if let Err(error) = result {
            bg.finish_media(MediaOutcome::Failed { id, error }).await;
            return;
        }
    }
    if bg.cancelled() {
        return;
    }
    bg.progress(Event::MediaProgress {
        id: id.clone(),
        stage: UploadStage::Saving,
        done: total,
        total,
    })
    .await;
    if let Err(error) = client.save_record(&record).await {
        bg.finish_media(MediaOutcome::Failed { id, error }).await;
        return;
    }
    if bg.cancelled() {
        return;
    }
    let thumbnail = record.image_url().or_else(|| record.thumbnail_url());
    let message_type = if kind == crate::inventory::MessageMediaKind::Voice {
        "Sound"
    } else {
        "Object"
    };
    let content = match serde_json::to_string(&record) {
        Ok(content) => content,
        Err(error) => {
            bg.finish_media(MediaOutcome::Failed {
                id,
                error: ApiError::Local(error.to_string()),
            })
            .await;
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
    })
    .await;
}

async fn run_inventory_upload(
    client: &Client,
    bg: &Bg,
    upload_id: u64,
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
        upload_id: Some(upload_id),
        path: path.to_string(),
        stage: UploadStage::Reading,
        done: 0,
        total: 1,
    })
    .await;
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
    // Prepare and immediately spill the asset bytes to disk so only the spool
    // handle travels back to the actor task. The in-memory preparation peak
    // (file bytes + prepared assets) remains unavoidable here.
    let upload = match tokio::task::spawn_blocking(move || -> Result<SpooledUpload, String> {
        let upload = crate::inventory::prepare_upload(
            &me,
            &uid,
            &prepare_path,
            &prepare_filename,
            mime,
            data,
        )?;
        spool::spool_upload(upload).map_err(|error| format!("Could not stage upload: {error}"))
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
    let stale_error =
        |error: std::io::Error| ApiError::Local(format!("Could not read staged upload: {error}"));
    let record = match upload.record() {
        Ok(record) => record,
        Err(error) => return Some(Err(stale_error(error))),
    };
    let meta = match upload.asset_meta() {
        Ok(meta) => meta,
        Err(error) => return Some(Err(stale_error(error))),
    };
    bg.progress(Event::InventoryProgress {
        upload_id: Some(upload_id),
        path: path.to_string(),
        stage: UploadStage::Preprocessing,
        done: 0,
        total: meta.len() as u64,
    })
    .await;
    let diffs = match client.preprocess_record(&record).await {
        Ok(diffs) => diffs,
        Err(error) => return Some(Err(error)),
    };
    if bg.cancelled() {
        return None;
    }
    let missing: Vec<(usize, &spool::AssetMeta)> = meta
        .iter()
        .enumerate()
        .filter(|(_, asset)| {
            diffs
                .iter()
                .any(|diff| diff.hash == asset.hash && !diff.is_uploaded)
        })
        .collect();
    let total = missing.len() as u64;
    let mut done = 0;
    for (index, asset) in missing {
        if bg.cancelled() {
            return None;
        }
        bg.progress(Event::InventoryProgress {
            upload_id: Some(upload_id),
            path: path.to_string(),
            stage: UploadStage::Uploading,
            done,
            total,
        })
        .await;
        let bytes = match upload.asset_bytes(index) {
            Ok(bytes) => bytes,
            Err(error) => return Some(Err(stale_error(error))),
        };
        let result = client.upload_asset(&asset.hash, &bytes).await;
        drop(bytes);
        if let Err(error) = result {
            return Some(Err(error));
        }
        done += 1;
    }
    if bg.cancelled() {
        return None;
    }
    bg.progress(Event::InventoryProgress {
        upload_id: Some(upload_id),
        path: path.to_string(),
        stage: UploadStage::Saving,
        done,
        total,
    })
    .await;
    match client.save_record(&record).await {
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
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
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
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let bg = Bg {
            generation: 1,
            counter: counter.clone(),
            tx: tx.clone(),
        };
        bg.progress(Event::ContactsDone).await;
        match rx.recv().await.expect("progress") {
            Internal::Event {
                generation: Some(1),
                event: Event::ContactsDone,
            } => {}
            _ => panic!("unexpected internal message"),
        }
        bg.finish(|_actor| {}).await;
        match rx.recv().await.expect("finish") {
            Internal::Apply {
                generation: Some(1),
                ..
            } => {}
            _ => panic!("unexpected internal message"),
        }
        counter.store(2, Ordering::Release);
        bg.progress(Event::ContactsDone).await;
        bg.finish(|_actor| {}).await;
        drop(bg);
        drop(tx);
        assert!(rx.recv().await.is_none());
    }

    #[tokio::test]
    async fn internal_queue_is_bounded() {
        let counter = Arc::new(AtomicU64::new(1));
        let (tx, mut rx) = tokio::sync::mpsc::channel(NET_INTERNAL_CAPACITY);
        let bg = Bg {
            generation: 1,
            counter,
            tx,
        };
        for _ in 0..NET_INTERNAL_CAPACITY {
            bg.progress(Event::ContactsDone).await;
        }
        let sender = bg.clone();
        let (done_tx, mut done_rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            sender.progress(Event::ContactsDone).await;
            let _ = done_tx.send(());
        });
        assert!(
            tokio::time::timeout(Duration::from_millis(30), &mut done_rx)
                .await
                .is_err(),
            "the extra progress send must wait for capacity"
        );
        assert!(rx.recv().await.is_some());
        assert!(
            tokio::time::timeout(Duration::from_millis(250), &mut done_rx)
                .await
                .is_ok(),
            "the waiting send completes once a slot frees"
        );
    }

    fn test_actor() -> (Actor, UnboundedReceiver<Event>, Receiver<Internal>) {
        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
        let (internal_tx, internal_rx) = tokio::sync::mpsc::channel(NET_INTERNAL_CAPACITY);
        let actor = Actor::new(
            "U-1".into(),
            event_tx,
            Arc::new(AtomicU64::new(0)),
            internal_tx,
        )
        .expect("actor");
        (actor, event_rx, internal_rx)
    }

    struct TestSpoolRoot {
        path: PathBuf,
    }

    impl TestSpoolRoot {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "resonitex-net-spool-test-{}-{}",
                std::process::id(),
                uuid::Uuid::new_v4().simple()
            ));
            Self { path }
        }

        fn spool(&self, name: &str) -> SpooledUpload {
            let upload = crate::inventory::prepare_upload(
                "U-1",
                "M-1",
                "Inventory",
                name,
                "text/plain",
                b"hello".to_vec(),
            )
            .expect("upload");
            spool::spool_upload_in(&self.path, upload).expect("spool")
        }
    }

    impl Drop for TestSpoolRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    struct DropMarker(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for DropMarker {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    fn pending_read(peer: &str, ids: &[&str]) -> PendingRead {
        PendingRead {
            peer_id: peer.into(),
            ids: ids.iter().map(|id| id.to_string()).collect(),
            read_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn request_keys_are_distinct() {
        let keys = [
            RequestKey::Status,
            RequestKey::Worlds,
            RequestKey::MyWorlds,
            RequestKey::GroupWorlds,
            RequestKey::Inventory,
            RequestKey::Thread,
            RequestKey::Sessions,
            RequestKey::SessionDetail,
            RequestKey::SearchUsers,
            RequestKey::UserWorlds,
            RequestKey::Bootstrap,
            RequestKey::CatchUp,
        ];
        let unique: HashSet<_> = keys.iter().copied().collect();
        assert_eq!(unique.len(), keys.len());
    }

    #[test]
    fn outbound_targets_and_resolutions_match_hub_semantics() {
        let mut text = OutboundConfirm::Text {
            id: "m1".into(),
            payload: Some(json!({"id": "m1"})),
        };
        let pending = pending_read("U-2", &["m1"]);
        let mut read = OutboundConfirm::MarkRead {
            pending: pending.clone(),
        };
        let media = OutboundConfirm::Media {
            id: "m2".into(),
            payload: Some(json!({"id": "m2"})),
            thumbnail: Some("thumb".into()),
        };
        assert_eq!(outbound_target(&text), "SendMessage");
        assert_eq!(outbound_target(&read), "MarkMessagesRead");
        assert_eq!(outbound_target(&media), "SendMessage");

        let payload = take_outbound_payload(&mut text);
        assert_eq!(payload, json!({"id": "m1"}));
        match &text {
            OutboundConfirm::Text { payload, .. } => assert!(payload.is_none()),
            other => panic!("unexpected job: {other:?}"),
        }
        let payload = take_outbound_payload(&mut read);
        assert_eq!(payload["senderId"], json!("U-2"));
        assert_eq!(payload["ids"], json!(["m1"]));
        assert_eq!(payload["readTime"], json!("2026-01-01T00:00:00Z"));

        assert_eq!(resolve_outbound(text, true), OutboundResult::Nothing);
        let text = OutboundConfirm::Text {
            id: "m1".into(),
            payload: None,
        };
        assert_eq!(
            resolve_outbound(text, false),
            OutboundResult::SendFailed { id: "m1".into() }
        );
        assert_eq!(resolve_outbound(read, true), OutboundResult::Nothing);
        let read = OutboundConfirm::MarkRead {
            pending: pending.clone(),
        };
        assert_eq!(
            resolve_outbound(read, false),
            OutboundResult::PendingRead(pending)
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
            payload: None,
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
            payload: None,
        });
        let mut active = true;
        reset_outbound_state(&mut outbound, &mut active);
        assert!(outbound.is_empty());
        assert!(!active);
    }

    #[tokio::test]
    async fn outbound_queue_resolves_without_hub_in_fifo_order() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.enqueue_outbound(OutboundConfirm::Text {
            id: "m1".into(),
            payload: Some(json!({"id": "m1"})),
        });
        actor.enqueue_outbound(OutboundConfirm::MarkRead {
            pending: pending_read("U-2", &["m1"]),
        });
        actor.enqueue_outbound(OutboundConfirm::Media {
            id: "m2".into(),
            payload: Some(json!({"id": "m2"})),
            thumbnail: Some("thumb".into()),
        });
        actor.enqueue_outbound(OutboundConfirm::Text {
            id: "m3".into(),
            payload: Some(json!({"id": "m3"})),
        });

        assert!(actor.outbound.is_empty());
        assert!(!actor.outbound_active);
        let pending = actor.pending_reads.get("U-2").expect("pending read");
        assert_eq!(pending.ids, BTreeSet::from(["m1".to_string()]));
        assert_eq!(pending.read_at, "2026-01-01T00:00:00Z");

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
    async fn outbound_queue_cap_fails_overflowing_jobs() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.outbound_active = true;
        for index in 0..MAX_OUTBOUND_QUEUE {
            actor.enqueue_outbound(OutboundConfirm::Text {
                id: format!("m{index}"),
                payload: Some(json!({})),
            });
        }
        assert_eq!(actor.outbound.len(), MAX_OUTBOUND_QUEUE);
        assert!(events.try_recv().is_err());

        actor.enqueue_outbound(OutboundConfirm::Text {
            id: "text-overflow".into(),
            payload: Some(json!({})),
        });
        match events.try_recv().expect("send failed") {
            Event::SendFailed { id } => assert_eq!(id, "text-overflow"),
            other => panic!("unexpected event: {other:?}"),
        }
        actor.enqueue_outbound(OutboundConfirm::Media {
            id: "media-overflow".into(),
            payload: Some(json!({})),
            thumbnail: None,
        });
        match events.try_recv().expect("media failed") {
            Event::MediaFailed { id, error } => {
                assert_eq!(id, "media-overflow");
                assert_eq!(error, "The hub rejected the message");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        actor.enqueue_outbound(OutboundConfirm::MarkRead {
            pending: pending_read("U-9", &["m9"]),
        });
        assert_eq!(
            actor.pending_reads.get("U-9").expect("pending").ids,
            BTreeSet::from(["m9".to_string()])
        );
        assert_eq!(actor.outbound.len(), MAX_OUTBOUND_QUEUE);
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn outbound_completion_advances_queue_and_emits_media_sent() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.outbound_active = true;
        actor.outbound.push_back(OutboundConfirm::MarkRead {
            pending: pending_read("U-2", &["m2"]),
        });
        actor.finish_outbound(
            OutboundConfirm::Media {
                id: "m1".into(),
                payload: None,
                thumbnail: Some("thumb".into()),
            },
            true,
        );

        assert!(!actor.outbound_active);
        assert!(actor.outbound.is_empty());
        assert_eq!(
            actor.pending_reads.get("U-2").expect("pending").ids,
            BTreeSet::from(["m2".to_string()])
        );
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
    async fn upload_queue_cap_fails_overflow_and_cleans_spool() {
        let root = TestSpoolRoot::new();
        let (mut actor, mut events, _internal) = test_actor();
        actor.me = Some("U-1".into());
        actor.upload_active = true;
        for index in 0..MAX_UPLOAD_QUEUE {
            actor.enqueue_upload(UploadJob::Inventory(InventoryJob {
                upload_id: index as u64 + 1,
                path: format!("Inventory/{index}"),
                local: PathBuf::from("unused.bin"),
            }));
        }
        assert_eq!(actor.upload_queue.len(), MAX_UPLOAD_QUEUE);
        assert!(events.try_recv().is_err());

        actor.enqueue_upload(UploadJob::Inventory(InventoryJob {
            upload_id: 99,
            path: "Inventory/overflow".into(),
            local: PathBuf::from("unused.bin"),
        }));
        match events.try_recv().expect("inventory failure") {
            Event::InventoryFailed {
                upload_id,
                path,
                error,
            } => {
                assert_eq!(upload_id, Some(99));
                assert_eq!(path, "Inventory/overflow");
                assert!(error.to_string().contains("queue is full"));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let spool = root.spool("overflow.txt");
        let dir = spool.dir().to_path_buf();
        actor.enqueue_upload(UploadJob::Media(MediaJob {
            peer_id: "U-2".into(),
            id: "media-overflow".into(),
            at: Utc::now(),
            upload: spool,
            kind: crate::inventory::MessageMediaKind::File,
        }));
        match events.try_recv().expect("media failure") {
            Event::MediaFailed { id, error } => {
                assert_eq!(id, "media-overflow");
                assert!(error.contains("queue is full"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
        assert!(!dir.exists());
        assert_eq!(actor.upload_queue.len(), MAX_UPLOAD_QUEUE);
        assert!(events.try_recv().is_err());
    }

    #[tokio::test]
    async fn media_ready_queues_outbound_and_advances_upload_pipeline() {
        let (mut actor, mut events, _internal) = test_actor();
        actor.upload_active = true;
        actor
            .upload_queue
            .push_back(UploadJob::Inventory(InventoryJob {
                upload_id: 1,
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

    #[tokio::test]
    async fn cancelled_media_upload_drops_spooled_job() {
        let root = TestSpoolRoot::new();
        let spool = root.spool("cancelled.txt");
        let dir = spool.dir().to_path_buf();
        assert!(dir.exists());
        let counter = Arc::new(AtomicU64::new(1));
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let bg = Bg {
            generation: 0,
            counter,
            tx,
        };
        assert!(bg.cancelled());
        let client = Client::new("U-1".into()).expect("client");
        run_media_upload(
            &client,
            &bg,
            MediaJob {
                peer_id: "U-2".into(),
                id: "m1".into(),
                at: Utc::now(),
                upload: spool,
                kind: crate::inventory::MessageMediaKind::File,
            },
            "U-1".into(),
        )
        .await;
        assert!(!dir.exists());
    }

    #[test]
    fn pending_reads_coalesce_per_peer() {
        let (mut actor, _events, _internal) = test_actor();
        actor.record_pending_read(PendingRead {
            peer_id: "U-2".into(),
            ids: ["m1", "m2"].iter().map(|id| id.to_string()).collect(),
            read_at: "t1".into(),
        });
        actor.record_pending_read(PendingRead {
            peer_id: "U-2".into(),
            ids: ["m2", "m3"].iter().map(|id| id.to_string()).collect(),
            read_at: "t2".into(),
        });
        actor.record_pending_read(pending_read("U-3", &["x1"]));

        let entry = actor.pending_reads.get("U-2").expect("peer");
        assert_eq!(
            entry.ids,
            BTreeSet::from(["m1".to_string(), "m2".to_string(), "m3".to_string()])
        );
        assert_eq!(entry.read_at, "t2");
        assert_eq!(entry.updated, 2);
        assert_eq!(actor.pending_reads.len(), 2);
    }

    #[tokio::test]
    async fn mark_read_command_merges_ids_per_peer_and_respects_id_cap() {
        let (mut actor, _events, _internal) = test_actor();
        actor
            .handle(Command::MarkRead {
                peer_id: "U-2".into(),
                ids: vec!["m1".into(), "m2".into()],
            })
            .await;
        actor
            .handle(Command::MarkRead {
                peer_id: "U-2".into(),
                ids: vec!["m2".into(), "m3".into()],
            })
            .await;
        let entry = actor.pending_reads.get("U-2").expect("peer");
        assert_eq!(
            entry.ids,
            BTreeSet::from(["m1".to_string(), "m2".to_string(), "m3".to_string()])
        );

        let ids: Vec<String> = (0..MAX_PENDING_READ_IDS_PER_PEER + 100)
            .map(|index| format!("id-{index:05}"))
            .collect();
        actor
            .handle(Command::MarkRead {
                peer_id: "U-4".into(),
                ids,
            })
            .await;
        assert_eq!(
            actor.pending_reads.get("U-4").expect("capped").ids.len(),
            MAX_PENDING_READ_IDS_PER_PEER
        );
    }

    #[test]
    fn pending_reads_peer_cap_evicts_oldest_peer() {
        let (mut actor, _events, _internal) = test_actor();
        for index in 0..(MAX_PENDING_READ_PEERS + 4) {
            actor.record_pending_read(pending_read(
                &format!("U-{index:04}"),
                &[&format!("m-{index}")],
            ));
        }
        assert_eq!(actor.pending_reads.len(), MAX_PENDING_READ_PEERS);
        assert!(!actor.pending_reads.contains_key("U-0000"));
        assert!(!actor.pending_reads.contains_key("U-0003"));
        assert!(actor.pending_reads.contains_key("U-0004"));
        assert!(
            actor
                .pending_reads
                .contains_key(&format!("U-{:04}", MAX_PENDING_READ_PEERS + 3))
        );
    }

    #[test]
    fn pending_read_retry_clears_only_confirmed_ids() {
        let (mut actor, _events, _internal) = test_actor();
        actor.record_pending_read(pending_read("U-2", &["a", "b"]));
        let sent: BTreeSet<String> = ["a", "b"].iter().map(|id| id.to_string()).collect();
        actor.pending_read_flushing.insert("U-2".into());

        actor.finish_pending_read_flush("U-2", &sent, false);
        assert!(!actor.pending_read_flushing.contains("U-2"));
        assert_eq!(
            actor.pending_reads.get("U-2").expect("retained").ids,
            BTreeSet::from(["a".to_string(), "b".to_string()])
        );
        actor.pending_read_flushing.insert("U-2".into());
        actor.finish_pending_read_flush("U-2", &BTreeSet::from(["a".to_string()]), true);
        assert_eq!(
            actor.pending_reads.get("U-2").expect("remaining").ids,
            BTreeSet::from(["b".to_string()])
        );
        actor.pending_read_flushing.insert("U-2".into());
        actor.finish_pending_read_flush("U-2", &BTreeSet::from(["b".to_string()]), true);
        assert!(!actor.pending_reads.contains_key("U-2"));

        actor.apply_outbound_result(OutboundResult::PendingRead(pending_read("U-5", &["z"])));
        assert_eq!(
            actor.pending_reads.get("U-5").expect("failed outbound").ids,
            BTreeSet::from(["z".to_string()])
        );
    }

    #[tokio::test]
    async fn keyed_requests_abort_previous_and_generation_aborts_all() {
        let (mut actor, _events, _internal) = test_actor();
        let first = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let second = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let marker = DropMarker(first.clone());
        actor.spawn_keyed(RequestKey::Status, move |_client, _bg| async move {
            let _marker = marker;
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let marker = DropMarker(second.clone());
        actor.spawn_keyed(RequestKey::Status, move |_client, _bg| async move {
            let _marker = marker;
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        assert_eq!(actor.keyed.len(), 1);
        assert!(
            tokio::time::timeout(Duration::from_millis(200), async {
                while !first.load(Ordering::Acquire) {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .is_ok(),
            "the first keyed request is aborted when a second one starts"
        );
        assert!(!second.load(Ordering::Acquire));

        let third = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let marker = DropMarker(third.clone());
        actor.spawn_keyed(RequestKey::Inventory, move |_client, _bg| async move {
            let _marker = marker;
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        assert_eq!(actor.keyed.len(), 2);
        actor.advance_generation();
        assert_eq!(actor.generation, 1);
        assert!(actor.keyed.is_empty());
        assert!(
            tokio::time::timeout(Duration::from_millis(200), async {
                while !(second.load(Ordering::Acquire) && third.load(Ordering::Acquire)) {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .is_ok(),
            "advancing the generation aborts all keyed requests"
        );
    }

    #[test]
    fn known_keys_are_capped_and_evict_oldest() {
        let (mut actor, _events, _internal) = test_actor();
        assert!(actor.remember_known_key("first"));
        assert!(!actor.remember_known_key("first"));
        for index in 0..(MAX_KNOWN_KEYS + 10) {
            actor.remember_known_key(&format!("key-{index}"));
        }
        assert_eq!(actor.known_keys.len(), MAX_KNOWN_KEYS);
        assert_eq!(actor.known_keys_order.len(), MAX_KNOWN_KEYS);
        assert!(!actor.known_keys.contains("key-0"));
        assert!(!actor.known_keys.contains("key-9"));
        assert!(actor.known_keys.contains("key-10"));
        assert!(
            actor
                .known_keys
                .contains(&format!("key-{}", MAX_KNOWN_KEYS + 9))
        );
    }

    #[test]
    fn reset_offload_clears_upload_and_outbound_state() {
        let root = TestSpoolRoot::new();
        let (mut actor, _events, _internal) = test_actor();
        let spool = root.spool("queued.txt");
        let dir = spool.dir().to_path_buf();
        actor.upload_active = true;
        actor.upload_queue.push_back(UploadJob::Media(MediaJob {
            peer_id: "U-2".into(),
            id: "m1".into(),
            at: Utc::now(),
            upload: spool,
            kind: crate::inventory::MessageMediaKind::File,
        }));
        actor.outbound_active = true;
        actor.outbound.push_back(OutboundConfirm::Text {
            id: "m1".into(),
            payload: None,
        });
        actor.record_pending_read(pending_read("U-2", &["m1"]));
        actor.remember_known_key("key");
        actor.reset_offload();
        assert!(!actor.upload_active);
        assert!(actor.upload_queue.is_empty());
        assert!(!dir.exists());
        assert!(!actor.outbound_active);
        assert!(actor.outbound.is_empty());
        assert!(actor.pending_reads.is_empty());
        assert!(actor.known_keys.is_empty());
        assert!(actor.known_keys_order.is_empty());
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
            payload: None,
        });
        actor.record_pending_read(pending_read("U-2", &["m1"]));
        actor.remember_known_key("key");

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
        assert!(actor.known_keys_order.is_empty());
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
