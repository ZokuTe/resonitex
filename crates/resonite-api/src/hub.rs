//! A small SignalR JSON-protocol client, enough for Resonite's hub.
//!
//! The hub speaks the ASP.NET Core SignalR JSON protocol over a plain
//! WebSocket at `wss://api.resonite.com/hub`. Negotiation is not required:
//! the server accepts the socket with the same `Authorization` header as the
//! REST API, followed by the usual SignalR handshake.

use crate::error::{Error, Result};
use crate::http::Auth;
use crate::models::{Contact, Message, Session, Status};
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{AUTHORIZATION, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

const HUB_URL: &str = "wss://api.resonite.com/hub";
const RECORD_SEPARATOR: char = '\u{1e}';
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const STABLE_CONNECTION: Duration = Duration::from_secs(30);
/// The server sends SignalR heartbeat records every ~15 seconds. A socket that
/// has produced no inbound frame for this long is treated as dead instead of
/// sitting half-open after a network flap or a long OS suspend, which would
/// leave cached presence frozen at its pre-disconnect value.
const INBOUND_IDLE_TIMEOUT: Duration = Duration::from_secs(75);
const MAX_BACKOFF_SECS: u64 = 20;
const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;
const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;

pub const HUB_COMMAND_CAPACITY: usize = 256;
pub const HUB_EVENT_CAPACITY: usize = 256;
pub const HUB_SEND_TIMEOUT: Duration = Duration::from_secs(2);
pub const MAX_PENDING_INVOKES: usize = 128;
pub const MAX_OUTGOING_FRAME_BYTES: usize = 4 * 1024 * 1024;
const EVENTS_CLOSED_REASON: &str = "hub event receiver closed";

#[derive(Debug, Clone)]
pub enum HubEvent {
    Connected,
    Disconnected(String),
    Reconnecting {
        attempt: u32,
        in_secs: u64,
    },
    /// A server-to-client invocation such as `ReceiveMessage`.
    Invocation {
        target: String,
        arguments: Vec<Value>,
    },
    StreamItem {
        label: String,
        item: Value,
    },
    StreamDone {
        label: String,
        error: Option<String>,
    },
}

impl HubEvent {
    fn invocation<'a>(&'a self, name: &str) -> Option<&'a [Value]> {
        match self {
            HubEvent::Invocation {
                target, arguments, ..
            } if target == name => Some(arguments),
            _ => None,
        }
    }

    pub fn contact(&self) -> Option<Contact> {
        self.invocation("ContactAddedOrUpdated")
            .and_then(|a| a.first())
            .and_then(|v| Contact::deserialize(v).ok())
    }

    pub fn message(&self, name: &str) -> Option<Message> {
        self.invocation(name)
            .and_then(|a| a.first())
            .and_then(|v| Message::deserialize(v).ok())
    }

    pub fn status(&self) -> Option<Status> {
        self.invocation("ReceiveStatusUpdate")
            .and_then(|a| a.first())
            .and_then(|v| Status::deserialize(v).ok())
    }

    pub fn session(&self) -> Option<Session> {
        self.invocation("ReceiveSessionUpdate")
            .and_then(|a| a.first())
            .and_then(|v| Session::deserialize(v).ok())
    }

    /// `RemoveSession` carries a session id as its first argument.
    pub fn removed_session(&self) -> Option<String> {
        let value = self.invocation("RemoveSession")?.first()?;
        value
            .as_str()
            .map(str::to_string)
            .or_else(|| value.get("sessionId")?.as_str().map(str::to_string))
    }

    /// `MessagesRead` carries `{ "ids": [...], "recipientId": "..." }`.
    pub fn messages_read(&self) -> Option<(Vec<String>, String)> {
        let payload = self.invocation("MessagesRead")?.first()?;
        let recipient = payload.get("recipientId")?.as_str()?.to_string();
        let ids = payload
            .get("ids")?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        Some((ids, recipient))
    }
}

enum Command {
    Invoke {
        target: String,
        arguments: Vec<Value>,
        reply: Option<oneshot::Sender<std::result::Result<Value, String>>>,
        receipt: Option<oneshot::Sender<bool>>,
    },
    Stream {
        label: String,
        target: String,
        arguments: Vec<Value>,
    },
}

#[derive(Clone)]
pub struct Hub {
    tx: mpsc::Sender<Command>,
    connected: Arc<AtomicBool>,
}

impl Hub {
    /// Connect in the background. The returned receiver yields every hub event;
    /// the connection reconnects on its own until dropped or refused.
    pub fn connect(auth: Auth, uid: String) -> (Self, mpsc::UnboundedReceiver<HubEvent>) {
        let (event_tx, mut bounded_rx) = mpsc::channel(HUB_EVENT_CAPACITY);
        let (compat_tx, compat_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(event) = bounded_rx.recv().await {
                if compat_tx.send(event).is_err() {
                    break;
                }
            }
        });
        (spawn_hub(auth, uid, event_tx), compat_rx)
    }

    /// Bounded-event variant of [`Self::connect`]. A slow consumer fills the
    /// event channel and backpressures the connection loop; dropping the
    /// receiver closes the connection.
    pub fn connect_bounded(auth: Auth, uid: String) -> (Self, mpsc::Receiver<HubEvent>) {
        let (event_tx, event_rx) = mpsc::channel(HUB_EVENT_CAPACITY);
        (spawn_hub(auth, uid, event_tx), event_rx)
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Queue a fire-and-forget invocation. Returns false when the hub task is
    /// gone, the connection is down, or the command queue is full, which lets
    /// callers surface a delivery failure instead of losing it.
    pub fn send(&self, target: &str, arguments: Vec<Value>) -> bool {
        self.is_connected()
            && self
                .tx
                .try_send(Command::Invoke {
                    target: target.to_string(),
                    arguments,
                    reply: None,
                    receipt: None,
                })
                .is_ok()
    }

    /// Queue an invocation and wait until it has been written to the socket.
    /// Returns true only when the write completed before the connection was
    /// lost or the deadline elapsed.
    pub async fn send_confirmed(&self, target: &str, arguments: Vec<Value>) -> bool {
        if !self.is_connected() {
            return false;
        }
        let (tx, rx) = oneshot::channel();
        let command = Command::Invoke {
            target: target.to_string(),
            arguments,
            reply: None,
            receipt: Some(tx),
        };
        if tokio::time::timeout(HUB_SEND_TIMEOUT, self.tx.send(command))
            .await
            .ok()
            .and_then(std::result::Result::ok)
            .is_none()
        {
            return false;
        }
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(true)) => true,
            _ => false,
        }
    }

    pub async fn invoke(&self, target: &str, arguments: Vec<Value>) -> Result<Value> {
        if !self.is_connected() {
            return Err(Error::Hub("hub is not connected".into()));
        }
        let (tx, rx) = oneshot::channel();
        let command = Command::Invoke {
            target: target.to_string(),
            arguments,
            reply: Some(tx),
            receipt: None,
        };
        match tokio::time::timeout(HUB_SEND_TIMEOUT, self.tx.send(command)).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err(Error::Hub("hub is closed".into())),
            Err(_) => return Err(Error::Hub("hub command queue is full".into())),
        }
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(error))) => Err(Error::Hub(error)),
            Ok(Err(_)) => Err(Error::Hub("hub dropped the request".into())),
            Err(_) => Err(Error::Hub(format!("{target} timed out"))),
        }
    }

    pub fn stream(&self, label: &str, target: &str, arguments: Vec<Value>) -> bool {
        self.is_connected()
            && self
                .tx
                .try_send(Command::Stream {
                    label: label.to_string(),
                    target: target.to_string(),
                    arguments,
                })
                .is_ok()
    }

    async fn send_command(&self, command: Command) -> bool {
        if !self.is_connected() {
            return false;
        }
        matches!(
            tokio::time::timeout(HUB_SEND_TIMEOUT, self.tx.send(command)).await,
            Ok(Ok(()))
        )
    }

    /// Queue a fire-and-forget invocation, waiting briefly for capacity in the
    /// bounded command queue instead of dropping it. Used for post-reconnect
    /// resync calls that must not be lost to a momentarily full queue.
    pub async fn send_async(&self, target: &str, arguments: Vec<Value>) -> bool {
        self.send_command(Command::Invoke {
            target: target.to_string(),
            arguments,
            reply: None,
            receipt: None,
        })
        .await
    }

    /// Queue a server-to-client stream, waiting briefly for command queue
    /// capacity like [`Self::send_async`].
    pub async fn stream_async(&self, label: &str, target: &str, arguments: Vec<Value>) -> bool {
        self.send_command(Command::Stream {
            label: label.to_string(),
            target: target.to_string(),
            arguments,
        })
        .await
    }
}

fn spawn_hub(auth: Auth, uid: String, event_tx: mpsc::Sender<HubEvent>) -> Hub {
    let (cmd_tx, cmd_rx) = mpsc::channel(HUB_COMMAND_CAPACITY);
    let connected = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&connected);
    tokio::spawn(async move {
        run(auth, uid, cmd_rx, event_tx, flag).await;
    });
    Hub {
        tx: cmd_tx,
        connected,
    }
}

type Reply = oneshot::Sender<std::result::Result<Value, String>>;

enum ConnectOutcome {
    Fatal(String),
    Shutdown,
    Retryable {
        error: Error,
        connected_for: Option<Duration>,
    },
}

enum ConnectedEnd {
    Shutdown,
    Closed(String),
}

/// Whether a connection or hub failure message indicates the session's
/// credentials were refused rather than a transient transport failure.
pub fn is_auth_refusal(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("401") || lower.contains("403") || lower.contains("unauthorized")
}

fn retryable(error: impl Into<Error>) -> ConnectOutcome {
    ConnectOutcome::Retryable {
        error: error.into(),
        connected_for: None,
    }
}

fn backoff_secs(attempt: u32) -> u64 {
    (1u64 << attempt.min(5)).min(MAX_BACKOFF_SECS)
}

async fn run(
    auth: Auth,
    uid: String,
    mut cmd_rx: mpsc::Receiver<Command>,
    events: mpsc::Sender<HubEvent>,
    connected: Arc<AtomicBool>,
) {
    let mut attempt: u32 = 0;
    let mut disconnected_announced = false;
    loop {
        match connect_once(&auth, &uid, &mut cmd_rx, &events, &connected).await {
            ConnectOutcome::Fatal(reason) => {
                connected.store(false, Ordering::Release);
                let _ = events.send(HubEvent::Disconnected(reason)).await;
                return;
            }
            ConnectOutcome::Shutdown => {
                connected.store(false, Ordering::Release);
                return;
            }
            ConnectOutcome::Retryable {
                error,
                connected_for,
            } => {
                connected.store(false, Ordering::Release);
                let message = error.to_string();
                if is_auth_refusal(&message) {
                    let _ = events.send(HubEvent::Disconnected(message)).await;
                    return;
                }
                if let Some(duration) = connected_for {
                    disconnected_announced = false;
                    if duration >= STABLE_CONNECTION {
                        attempt = 0;
                    }
                }
                if !disconnected_announced {
                    if events.send(HubEvent::Disconnected(message)).await.is_err() {
                        return;
                    }
                    disconnected_announced = true;
                }
            }
        }

        fail_pending(&mut cmd_rx);
        attempt = attempt.saturating_add(1);
        let secs = backoff_secs(attempt);
        if events
            .send(HubEvent::Reconnecting {
                attempt,
                in_secs: secs,
            })
            .await
            .is_err()
        {
            return;
        }
        let sleep = tokio::time::sleep(Duration::from_secs(secs));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                _ = events.closed() => return,
                cmd = cmd_rx.recv() => match cmd {
                    Some(Command::Invoke { reply, receipt, .. }) => {
                        if let Some(reply) = reply {
                            let _ = reply.send(Err("hub is reconnecting".into()));
                        }
                        if let Some(receipt) = receipt {
                            let _ = receipt.send(false);
                        }
                    }
                    Some(_) => {}
                    None => {
                        return;
                    }
                }
            }
        }
    }
}

fn fail_pending(cmd_rx: &mut mpsc::Receiver<Command>) {
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let Command::Invoke { reply, receipt, .. } = cmd {
            if let Some(reply) = reply {
                let _ = reply.send(Err("hub disconnected".into()));
            }
            if let Some(receipt) = receipt {
                let _ = receipt.send(false);
            }
        }
    }
}

/// Runs one connection attempt. A connection that fails before the handshake
/// is retried; a handshake error record is fatal, as is an auth rejection.
async fn connect_once(
    auth: &Auth,
    uid: &str,
    cmd_rx: &mut mpsc::Receiver<Command>,
    events: &mpsc::Sender<HubEvent>,
    connected: &AtomicBool,
) -> ConnectOutcome {
    let mut request = match HUB_URL.into_client_request() {
        Ok(request) => request,
        Err(error) => return retryable(error),
    };
    match HeaderValue::from_str(&auth.header_value()) {
        Ok(value) => {
            request.headers_mut().insert(AUTHORIZATION, value);
        }
        Err(error) => return retryable(Error::Hub(error.to_string())),
    }
    match HeaderValue::from_str(uid) {
        Ok(value) => {
            request
                .headers_mut()
                .insert(HeaderName::from_static("uid"), value);
        }
        Err(error) => return retryable(Error::Hub(error.to_string())),
    }
    // The hub accepts the upgrade without a User-Agent but silently drops
    // SendMessage invocations from such sessions. Send one like every other
    // client does.
    request.headers_mut().insert(
        reqwest::header::USER_AGENT,
        HeaderValue::from_static(concat!("Resonitex/", env!("CARGO_PKG_VERSION"))),
    );

    tracing::debug!(
        user = %auth.user_id,
        %uid,
        "hub connecting"
    );
    let config = WebSocketConfig::default()
        .max_frame_size(Some(MAX_FRAME_BYTES))
        .max_message_size(Some(MAX_MESSAGE_BYTES));
    let (socket, _) = match tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio_tungstenite::connect_async_with_config(request, Some(config), false),
    )
    .await
    {
        Ok(Ok(connected)) => connected,
        Ok(Err(error)) => return retryable(error),
        Err(_) => return retryable(Error::Hub("hub connection timed out".into())),
    };
    let (mut sink, mut source) = socket.split();

    match tokio::time::timeout(
        WRITE_TIMEOUT,
        sink.send(WsMessage::text(handshake_message())),
    )
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return retryable(error),
        Err(_) => return retryable(Error::Hub("hub handshake write timed out".into())),
    }

    // The handshake reply is `{}`; any record after it is regular protocol
    // traffic. Treating the reply as "not done yet" would hang on servers that
    // stay quiet afterwards.
    let mut trailing = Vec::new();
    let mut handshaken = false;
    while !handshaken {
        let frame = match tokio::time::timeout(HANDSHAKE_TIMEOUT, source.next()).await {
            Ok(Some(Ok(frame))) => frame,
            Ok(Some(Err(error))) => return retryable(error),
            Ok(None) => return retryable(Error::Hub("connection closed during handshake".into())),
            Err(_) => return retryable(Error::Hub("hub handshake timed out".into())),
        };
        let mut handshake_fatal = None;
        if let Some(text) = frame_text(&frame) {
            let _ = for_each_record(text, events, |part| {
                let Ok(body) = serde_json::from_str::<Value>(part) else {
                    return RecordAction::Continue;
                };
                if let Some(error) = body.get("error").and_then(Value::as_str) {
                    handshake_fatal = Some(format!("hub refused the connection: {error}"));
                    return RecordAction::Break;
                }
                if body.get("type").is_none() {
                    handshaken = true;
                } else {
                    trailing.push(body);
                }
                RecordAction::Continue
            })
            .await;
        }
        if let Some(error) = handshake_fatal {
            return ConnectOutcome::Fatal(error);
        }
    }

    connected.store(true, Ordering::Release);
    let connected_at = Instant::now();
    if events.send(HubEvent::Connected).await.is_err() {
        connected.store(false, Ordering::Release);
        close_sink(&mut sink).await;
        return ConnectOutcome::Shutdown;
    }

    let mut streams: HashMap<String, String> = HashMap::new();
    let mut pending: HashMap<String, Reply> = HashMap::new();
    let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    for body in trailing {
        match route(body, &mut streams, &mut pending) {
            RecordAction::Continue | RecordAction::Break => {}
            RecordAction::Event(event) => {
                if events.send(event).await.is_err() {
                    connected.store(false, Ordering::Release);
                    close_sink(&mut sink).await;
                    return ConnectOutcome::Shutdown;
                }
            }
            RecordAction::Close(reason) => {
                connected.store(false, Ordering::Release);
                let elapsed = connected_at.elapsed();
                close_sink(&mut sink).await;
                return ConnectOutcome::Retryable {
                    error: Error::Hub(reason),
                    connected_for: Some(elapsed),
                };
            }
        }
    }

    let mut last_inbound = tokio::time::Instant::now();
    let end: std::result::Result<ConnectedEnd, Error> = loop {
        let idle_deadline = tokio::time::sleep_until(last_inbound + INBOUND_IDLE_TIMEOUT);
        tokio::pin!(idle_deadline);
        tokio::select! {
            _ = events.closed() => {
                break Ok(ConnectedEnd::Shutdown);
            }
            _ = &mut idle_deadline => {
                break Err(Error::Hub("hub connection timed out".into()));
            }
            frame = source.next() => {
                let Some(frame) = frame else {
                    break Err(Error::Hub("connection closed".into()));
                };
                let frame = match frame {
                    Ok(frame) => frame,
                    Err(error) => break Err(error.into()),
                };
                last_inbound = tokio::time::Instant::now();
                if frame.is_close() {
                    break Ok(ConnectedEnd::Closed("server closed the connection".into()));
                }
                let mut closed = None;
                if let Some(text) = frame_text(&frame) {
                    closed = for_each_record(text, events, |part| {
                        let Ok(body) = serde_json::from_str::<Value>(part) else {
                            return RecordAction::Continue;
                        };
                        route(body, &mut streams, &mut pending)
                    })
                    .await;
                }
                if let Some(reason) = closed {
                    break Ok(ConnectedEnd::Closed(reason));
                }
            }
            command = cmd_rx.recv() => {
                let Some(command) = command else {
                    break Ok(ConnectedEnd::Shutdown);
                };
                purge_closed_pending(&mut pending);
                match command {
                    Command::Invoke {
                        target,
                        arguments,
                        reply,
                        receipt,
                    } => {
                        if reply.is_some() && pending.len() >= MAX_PENDING_INVOKES {
                            if let Some(reply) = reply {
                                let _ = reply.send(Err("hub has too many pending invocations".into()));
                            }
                            if let Some(receipt) = receipt {
                                let _ = receipt.send(false);
                            }
                            tracing::warn!(%target, "hub invoke rejected: pending limit");
                            continue;
                        }
                        let id = uuid::Uuid::new_v4().to_string();
                        let text = match encode_frame(&InvokeFrame::new(&id, &target, &arguments)) {
                            Ok(text) => text,
                            Err(error) => {
                                tracing::warn!(%target, error = %error, "hub invoke frame rejected");
                                if let Some(reply) = reply {
                                    let _ = reply.send(Err(error.to_string()));
                                }
                                if let Some(receipt) = receipt {
                                    let _ = receipt.send(false);
                                }
                                continue;
                            }
                        };
                        if let Some(reply) = reply {
                            pending.insert(id.clone(), reply);
                        }
                        tracing::debug!(%target, "hub invoke queued");
                        if let Err(error) = send_text(&mut sink, text).await {
                            if let Some(reply) = pending.remove(&id) {
                                let _ = reply.send(Err(error.to_string()));
                            }
                            if let Some(receipt) = receipt {
                                let _ = receipt.send(false);
                            }
                            break Err(error);
                        }
                        if let Some(receipt) = receipt {
                            let _ = receipt.send(true);
                        }
                    }
                    Command::Stream { label, target, arguments } => {
                        let id = uuid::Uuid::new_v4().to_string();
                        let text = match encode_frame(&StreamFrame::new(&id, &target, &arguments)) {
                            Ok(text) => text,
                            Err(error) => {
                                tracing::warn!(%target, error = %error, "hub stream frame rejected");
                                continue;
                            }
                        };
                        streams.insert(id, label);
                        if let Err(error) = send_text(&mut sink, text).await {
                            break Err(error);
                        }
                    }
                }
            }
            _ = heartbeat.tick() => {
                purge_closed_pending(&mut pending);
                let frame = HeartbeatFrame { kind: 6 };
                match encode_frame(&frame) {
                    Ok(text) => {
                        if let Err(error) = send_text(&mut sink, text).await {
                            break Err(error);
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "hub heartbeat frame rejected");
                    }
                }
            }
        }
    };

    // Clear the flag before waiting on a close handshake so callers stop
    // queueing work as soon as the session is known to be over.
    connected.store(false, Ordering::Release);
    let elapsed = connected_at.elapsed();
    close_sink(&mut sink).await;
    if events.is_closed() {
        return ConnectOutcome::Shutdown;
    }
    match end {
        Ok(ConnectedEnd::Shutdown) => ConnectOutcome::Shutdown,
        Ok(ConnectedEnd::Closed(reason)) => ConnectOutcome::Retryable {
            error: Error::Hub(reason),
            connected_for: Some(elapsed),
        },
        Err(error) => ConnectOutcome::Retryable {
            error,
            connected_for: Some(elapsed),
        },
    }
}

async fn close_sink<S>(sink: &mut S)
where
    S: futures_util::Sink<WsMessage> + Unpin,
{
    let _ = tokio::time::timeout(CLOSE_TIMEOUT, sink.close()).await;
}

fn take_string(map: &mut serde_json::Map<String, Value>, key: &str) -> Option<String> {
    match map.remove(key) {
        Some(Value::String(value)) => Some(value),
        _ => None,
    }
}

fn purge_closed_pending(pending: &mut HashMap<String, Reply>) {
    pending.retain(|_, reply| !reply.is_closed());
}

enum RecordAction {
    Continue,
    Break,
    Event(HubEvent),
    Close(String),
}

fn route(
    body: Value,
    streams: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Reply>,
) -> RecordAction {
    let Value::Object(mut map) = body else {
        return RecordAction::Continue;
    };
    match map.remove("type").and_then(|value| value.as_u64()) {
        Some(1) => {
            let target = take_string(&mut map, "target").unwrap_or_default();
            let arguments = match map.remove("arguments") {
                Some(Value::Array(values)) => values,
                _ => Vec::new(),
            };
            RecordAction::Event(HubEvent::Invocation { target, arguments })
        }
        Some(2) => {
            let id = take_string(&mut map, "invocationId").unwrap_or_default();
            if let Some(label) = streams.get(&id).cloned() {
                let item = map.remove("item").unwrap_or(Value::Null);
                RecordAction::Event(HubEvent::StreamItem { label, item })
            } else {
                RecordAction::Continue
            }
        }
        Some(3) => {
            let id = take_string(&mut map, "invocationId").unwrap_or_default();
            let error = take_string(&mut map, "error");
            if let Some(reply) = pending.remove(&id) {
                let result = match error {
                    Some(error) => Err(error),
                    None => Ok(map.remove("result").unwrap_or(Value::Null)),
                };
                let _ = reply.send(result);
                RecordAction::Continue
            } else if let Some(label) = streams.remove(&id) {
                RecordAction::Event(HubEvent::StreamDone { label, error })
            } else {
                if let Some(error) = error {
                    tracing::warn!(%error, "hub completion error");
                } else {
                    tracing::debug!(completion = ?map, "unmatched hub completion");
                }
                RecordAction::Continue
            }
        }
        Some(6) => RecordAction::Continue,
        Some(7) => RecordAction::Close(
            take_string(&mut map, "error").unwrap_or_else(|| "hub closed".into()),
        ),
        _ => RecordAction::Continue,
    }
}

#[derive(Serialize)]
struct InvokeFrame<'a> {
    #[serde(rename = "type")]
    kind: u8,
    #[serde(rename = "invocationId")]
    invocation_id: &'a str,
    target: &'a str,
    arguments: &'a [Value],
}

impl<'a> InvokeFrame<'a> {
    fn new(invocation_id: &'a str, target: &'a str, arguments: &'a [Value]) -> Self {
        Self {
            kind: 1,
            invocation_id,
            target,
            arguments,
        }
    }
}

#[derive(Serialize)]
struct StreamFrame<'a> {
    #[serde(rename = "type")]
    kind: u8,
    #[serde(rename = "invocationId")]
    invocation_id: &'a str,
    target: &'a str,
    arguments: &'a [Value],
}

impl<'a> StreamFrame<'a> {
    fn new(invocation_id: &'a str, target: &'a str, arguments: &'a [Value]) -> Self {
        Self {
            kind: 4,
            invocation_id,
            target,
            arguments,
        }
    }
}

#[derive(Serialize)]
struct HeartbeatFrame {
    #[serde(rename = "type")]
    kind: u8,
}

#[derive(Serialize)]
struct HandshakeFrame {
    protocol: &'static str,
    version: u8,
}

fn encode_frame_with_limit<T: Serialize>(frame: &T, limit: usize) -> Result<String> {
    let mut bytes = Vec::new();
    serde_json::to_writer(&mut bytes, frame).map_err(|error| Error::Hub(error.to_string()))?;
    if bytes.len().saturating_add(RECORD_SEPARATOR.len_utf8()) > limit {
        return Err(Error::Hub(format!("hub frame exceeds {limit} byte limit")));
    }
    bytes.push(RECORD_SEPARATOR as u8);
    String::from_utf8(bytes).map_err(|error| Error::Hub(error.to_string()))
}

fn encode_frame<T: Serialize>(frame: &T) -> Result<String> {
    encode_frame_with_limit(frame, MAX_OUTGOING_FRAME_BYTES)
}

async fn send_text<S>(sink: &mut S, text: String) -> Result<()>
where
    S: futures_util::Sink<WsMessage> + Unpin,
    <S as futures_util::Sink<WsMessage>>::Error: std::fmt::Display,
{
    match tokio::time::timeout(WRITE_TIMEOUT, sink.send(WsMessage::text(text))).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(Error::Hub(error.to_string())),
        Err(_) => Err(Error::Hub("hub write timed out".into())),
    }
}

fn handshake_message() -> String {
    encode_frame(&HandshakeFrame {
        protocol: "json",
        version: 1,
    })
    .expect("handshake frame is small and valid")
}

fn frame_text(frame: &WsMessage) -> Option<&str> {
    match frame {
        WsMessage::Text(text) => Some(text.as_str()),
        WsMessage::Binary(bytes) => std::str::from_utf8(bytes.as_ref()).ok(),
        _ => None,
    }
}

/// Splits a SignalR frame into its record-separated JSON objects without
/// allocating a list of parsed [`Value`]s. The callback is invoked for one
/// record at a time, and any emitted event is sent before the next record is
/// parsed, so only one record is ever live at once.
async fn for_each_record<F>(
    text: &str,
    events: &mpsc::Sender<HubEvent>,
    mut visit: F,
) -> Option<String>
where
    F: FnMut(&str) -> RecordAction,
{
    for part in text.split(RECORD_SEPARATOR) {
        if part.trim().is_empty() {
            continue;
        }
        match visit(part) {
            RecordAction::Continue => {}
            RecordAction::Break => return None,
            RecordAction::Close(reason) => return Some(reason),
            RecordAction::Event(event) => {
                if events.send(event).await.is_err() {
                    return Some(EVENTS_CLOSED_REASON.into());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn streams_multiple_records_in_one_frame_one_at_a_time() {
        let (tx, mut rx) = mpsc::channel(8);
        let mut streams = HashMap::new();
        streams.insert("abc".to_string(), "contacts".to_string());
        let mut pending = HashMap::new();
        let mut seen = 0;
        let frame = "{\"type\":6}\u{1e}{\"type\":1,\"target\":\"ReceiveMessage\",\"arguments\":[{}]}\u{1e}{\"type\":2,\"invocationId\":\"abc\",\"item\":{\"id\":\"U-1\"}}\u{1e}";
        let close = for_each_record(frame, &tx, |part| {
            let body: Value = serde_json::from_str(part).unwrap();
            seen += 1;
            route(body, &mut streams, &mut pending)
        })
        .await;
        assert_eq!(close, None);
        assert_eq!(seen, 3);
        match rx.try_recv().unwrap() {
            HubEvent::Invocation { target, arguments } => {
                assert_eq!(target, "ReceiveMessage");
                assert_eq!(arguments, vec![json!({})]);
            }
            other => panic!("unexpected {other:?}"),
        }
        match rx.try_recv().unwrap() {
            HubEvent::StreamItem { label, item } => {
                assert_eq!(label, "contacts");
                assert_eq!(item["id"], "U-1");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn routes_stream_items() {
        let mut streams = HashMap::new();
        streams.insert("abc".to_string(), "contacts".to_string());
        let mut pending = HashMap::new();
        match route(
            json!({"type": 2, "invocationId": "abc", "item": {"id": "U-1"}}),
            &mut streams,
            &mut pending,
        ) {
            RecordAction::Event(HubEvent::StreamItem { label, item }) => {
                assert_eq!(label, "contacts");
                assert_eq!(item["id"], "U-1");
            }
            _ => panic!("expected stream item event"),
        }
    }

    #[test]
    fn completes_invocations() {
        let mut streams = HashMap::new();
        let mut pending = HashMap::new();
        let (reply_tx, mut reply_rx) = oneshot::channel();
        pending.insert("1".to_string(), reply_tx);
        let action = route(
            json!({"type": 3, "invocationId": "1", "result": true}),
            &mut streams,
            &mut pending,
        );
        assert!(matches!(action, RecordAction::Continue));
        assert_eq!(reply_rx.try_recv().unwrap(), Ok(Value::Bool(true)));
    }

    #[test]
    fn close_record_returns_reason_without_event() {
        let mut streams = HashMap::new();
        let mut pending = HashMap::new();
        assert!(matches!(
            route(
                json!({"type": 7, "error": "server shutting down"}),
                &mut streams,
                &mut pending,
            ),
            RecordAction::Close(reason) if reason == "server shutting down"
        ));
        assert!(matches!(
            route(json!({"type": 7}), &mut streams, &mut pending),
            RecordAction::Close(reason) if reason == "hub closed"
        ));
    }

    #[test]
    fn serializes_typed_frames_exactly_and_enforces_size_cap() {
        let args = [json!("hello")];
        let invoke = encode_frame(&InvokeFrame::new("abc", "SendMessage", &args)).unwrap();
        assert_eq!(
            invoke,
            "{\"type\":1,\"invocationId\":\"abc\",\"target\":\"SendMessage\",\"arguments\":[\"hello\"]}\u{1e}"
        );
        let stream = encode_frame(&StreamFrame::new("def", "InitializeContacts", &[])).unwrap();
        assert_eq!(
            stream,
            "{\"type\":4,\"invocationId\":\"def\",\"target\":\"InitializeContacts\",\"arguments\":[]}\u{1e}"
        );
        assert_eq!(
            handshake_message(),
            "{\"protocol\":\"json\",\"version\":1}\u{1e}"
        );
        assert_eq!(
            encode_frame(&HeartbeatFrame { kind: 6 }).unwrap(),
            "{\"type\":6}\u{1e}"
        );

        let exact_limit = invoke.len();
        assert!(
            encode_frame_with_limit(&InvokeFrame::new("abc", "SendMessage", &args), exact_limit)
                .is_ok()
        );
        let error = encode_frame_with_limit(
            &InvokeFrame::new("abc", "SendMessage", &args),
            exact_limit - 1,
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("limit"), "{error}");

        let huge = [Value::String("x".repeat(MAX_OUTGOING_FRAME_BYTES))];
        assert!(encode_frame(&InvokeFrame::new("big", "SendMessage", &huge)).is_err());
    }

    #[tokio::test]
    async fn send_and_stream_return_false_when_command_queue_is_full() {
        assert_eq!(HUB_COMMAND_CAPACITY, 256);
        assert_eq!(HUB_EVENT_CAPACITY, 256);
        let (tx, _rx) = mpsc::channel(1);
        let hub = Hub {
            tx,
            connected: Arc::new(AtomicBool::new(true)),
        };
        assert!(hub.send("First", vec![]));
        assert!(!hub.send("Second", vec![]));
        assert!(!hub.stream("contacts", "InitializeContacts", vec![]));
    }

    #[tokio::test]
    async fn async_send_waits_for_capacity_instead_of_dropping() {
        let (tx, mut rx) = mpsc::channel(1);
        let hub = Hub {
            tx,
            connected: Arc::new(AtomicBool::new(true)),
        };
        assert!(hub.send("First", vec![]));
        // Fire-and-forget drops when the bounded queue is full...
        assert!(!hub.send("Second", vec![]));
        // ...but the awaiting form waits for the hub task to drain a slot.
        let sender = {
            let hub = hub.clone();
            tokio::spawn(async move { hub.send_async("Second", vec![]).await })
        };
        let first = rx.recv().await.expect("first command");
        let second = rx.recv().await.expect("second command");
        assert!(matches!(first, Command::Invoke { target, .. } if target == "First"));
        assert!(matches!(second, Command::Invoke { target, .. } if target == "Second"));
        assert!(sender.await.expect("join"));
    }

    #[test]
    fn inbound_idle_timeout_covers_several_missed_server_heartbeats() {
        assert!(INBOUND_IDLE_TIMEOUT >= Duration::from_secs(45));
        assert!(INBOUND_IDLE_TIMEOUT <= Duration::from_secs(120));
    }

    #[test]
    fn purge_closed_pending_keeps_active_replies() {
        let mut pending = HashMap::new();
        let (closed_tx, closed_rx) = oneshot::channel();
        drop(closed_rx);
        let (active_tx, _active_rx) = oneshot::channel();
        pending.insert("closed".to_string(), closed_tx);
        pending.insert("active".to_string(), active_tx);
        purge_closed_pending(&mut pending);
        assert!(!pending.contains_key("closed"));
        assert!(pending.contains_key("active"));
    }

    #[tokio::test]
    async fn route_backpressures_full_event_channel_and_closes_when_dropped() {
        let (tx, rx) = mpsc::channel(1);
        tx.send(HubEvent::Connected).await.unwrap();
        let handle = tokio::spawn(async move {
            let mut streams = HashMap::new();
            streams.insert("abc".to_string(), "contacts".to_string());
            let mut pending = HashMap::new();
            for_each_record(
                "{\"type\":2,\"invocationId\":\"abc\",\"item\":{\"id\":\"U-1\"}}",
                &tx,
                |part| {
                    let body = serde_json::from_str(part).unwrap();
                    route(body, &mut streams, &mut pending)
                },
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!handle.is_finished());
        drop(rx);
        let close = tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(close.as_deref(), Some(EVENTS_CLOSED_REASON));
    }

    #[test]
    fn backoff_reaches_twenty_second_cap() {
        let secs: Vec<u64> = (1..=6).map(backoff_secs).collect();
        assert_eq!(secs, vec![2, 4, 8, 16, 20, 20]);
    }

    #[test]
    fn recognizes_auth_refusals() {
        assert!(is_auth_refusal("API returned 401: nope"));
        assert!(is_auth_refusal("403 Forbidden"));
        assert!(is_auth_refusal("connection refused: Unauthorized"));
        assert!(!is_auth_refusal("connection timed out"));
        assert!(!is_auth_refusal("gateway returned 502"));
    }

    #[test]
    fn fail_pending_fails_replies_and_receipts() {
        let (tx, mut rx) = mpsc::channel(4);
        let (reply_tx, mut reply_rx) = oneshot::channel();
        let (receipt_tx, mut receipt_rx) = oneshot::channel();
        tx.try_send(Command::Invoke {
            target: "SendMessage".into(),
            arguments: vec![],
            reply: Some(reply_tx),
            receipt: Some(receipt_tx),
        })
        .unwrap();
        drop(tx);
        fail_pending(&mut rx);
        assert_eq!(
            reply_rx.try_recv().unwrap(),
            Err("hub disconnected".to_string())
        );
        assert!(!receipt_rx.try_recv().unwrap());
    }

    #[tokio::test]
    async fn send_confirmed_is_false_when_disconnected() {
        let (tx, _rx) = mpsc::channel(4);
        let hub = Hub {
            tx,
            connected: Arc::new(AtomicBool::new(false)),
        };
        assert!(!hub.send_confirmed("SendMessage", vec![]).await);
        assert!(!hub.send("SendMessage", vec![]));
    }

    #[test]
    fn accessors_deserialize_borrowed_invocations() {
        let message = HubEvent::Invocation {
            target: "ReceiveMessage".into(),
            arguments: vec![json!({
                "id": "MSG-1",
                "senderId": "U-1",
                "recipientId": "U-2",
                "messageType": "Text",
                "content": "hi",
                "sendTime": "2026-12-10T02:30:02Z",
                "lastUpdateTime": "2026-12-10T02:30:02Z"
            })],
        };
        let message = message.message("ReceiveMessage").expect("message");
        assert_eq!(message.id, "MSG-1");
        assert_eq!(message.sender_id, "U-1");

        let contact = HubEvent::Invocation {
            target: "ContactAddedOrUpdated".into(),
            arguments: vec![json!({"id": "U-1"})],
        };
        assert_eq!(contact.contact().expect("contact").id, "U-1");

        let status = HubEvent::Invocation {
            target: "ReceiveStatusUpdate".into(),
            arguments: vec![json!({"userId": "U-1", "onlineStatus": "Online"})],
        };
        assert_eq!(status.status().expect("status").user_id, "U-1");

        let session = HubEvent::Invocation {
            target: "ReceiveSessionUpdate".into(),
            arguments: vec![json!({"sessionId": "S-1", "name": "Demo"})],
        };
        assert_eq!(session.session().expect("session").id(), "S-1");
    }
}
