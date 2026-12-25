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
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const HUB_URL: &str = "wss://api.resonite.com/hub";
const RECORD_SEPARATOR: char = '\u{1e}';
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const STABLE_CONNECTION: Duration = Duration::from_secs(30);
const MAX_BACKOFF_SECS: u64 = 20;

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
    tx: mpsc::UnboundedSender<Command>,
    connected: Arc<AtomicBool>,
}

impl Hub {
    /// Connect in the background. The returned receiver yields every hub event;
    /// the connection reconnects on its own until dropped or refused.
    pub fn connect(auth: Auth, uid: String) -> (Self, mpsc::UnboundedReceiver<HubEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let connected = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&connected);
        tokio::spawn(async move {
            run(auth, uid, cmd_rx, event_tx, flag).await;
        });
        (
            Self {
                tx: cmd_tx,
                connected,
            },
            event_rx,
        )
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Queue a fire-and-forget invocation. Returns false when the hub task is
    /// gone or the connection is down, which lets callers surface a delivery
    /// failure instead of losing it.
    pub fn send(&self, target: &str, arguments: Vec<Value>) -> bool {
        self.is_connected()
            && self
                .tx
                .send(Command::Invoke {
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
        if self
            .tx
            .send(Command::Invoke {
                target: target.to_string(),
                arguments,
                reply: None,
                receipt: Some(tx),
            })
            .is_err()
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
        self.tx
            .send(Command::Invoke {
                target: target.to_string(),
                arguments,
                reply: Some(tx),
                receipt: None,
            })
            .map_err(|_| Error::Hub("hub is closed".into()))?;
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
                .send(Command::Stream {
                    label: label.to_string(),
                    target: target.to_string(),
                    arguments,
                })
                .is_ok()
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
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<HubEvent>,
    connected: Arc<AtomicBool>,
) {
    let mut attempt: u32 = 0;
    let mut disconnected_announced = false;
    loop {
        match connect_once(&auth, &uid, &mut cmd_rx, &events, &connected).await {
            ConnectOutcome::Fatal(reason) => {
                connected.store(false, Ordering::Release);
                let _ = events.send(HubEvent::Disconnected(reason));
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
                    let _ = events.send(HubEvent::Disconnected(message));
                    return;
                }
                if let Some(duration) = connected_for {
                    disconnected_announced = false;
                    if duration >= STABLE_CONNECTION {
                        attempt = 0;
                    }
                }
                if !disconnected_announced {
                    let _ = events.send(HubEvent::Disconnected(message));
                    disconnected_announced = true;
                }
            }
        }

        fail_pending(&mut cmd_rx);
        attempt = attempt.saturating_add(1);
        let secs = backoff_secs(attempt);
        let _ = events.send(HubEvent::Reconnecting {
            attempt,
            in_secs: secs,
        });
        let sleep = tokio::time::sleep(Duration::from_secs(secs));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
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
                        connected.store(false, Ordering::Release);
                        return;
                    }
                }
            }
        }
    }
}

fn fail_pending(cmd_rx: &mut mpsc::UnboundedReceiver<Command>) {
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
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<HubEvent>,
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
    let (socket, _) = match tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio_tungstenite::connect_async(request),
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
        for body in split_frame(&frame) {
            if let Some(error) = body.get("error").and_then(Value::as_str) {
                return ConnectOutcome::Fatal(format!("hub refused the connection: {error}"));
            }
            if body.get("type").is_none() {
                handshaken = true;
            } else {
                trailing.push(body);
            }
        }
    }

    connected.store(true, Ordering::Release);
    let connected_at = Instant::now();
    let _ = events.send(HubEvent::Connected);

    let mut streams: HashMap<String, String> = HashMap::new();
    let mut pending: HashMap<String, Reply> = HashMap::new();
    let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    for body in trailing {
        if let Some(reason) = route(body, &mut streams, &mut pending, events) {
            connected.store(false, Ordering::Release);
            let elapsed = connected_at.elapsed();
            close_sink(&mut sink).await;
            return ConnectOutcome::Retryable {
                error: Error::Hub(reason),
                connected_for: Some(elapsed),
            };
        }
    }

    let end: std::result::Result<ConnectedEnd, Error> = loop {
        tokio::select! {
            frame = source.next() => {
                let Some(frame) = frame else {
                    break Err(Error::Hub("connection closed".into()));
                };
                let frame = match frame {
                    Ok(frame) => frame,
                    Err(error) => break Err(error.into()),
                };
                if frame.is_close() {
                    break Ok(ConnectedEnd::Closed("server closed the connection".into()));
                }
                let mut closed = None;
                for body in split_frame(&frame) {
                    if let Some(reason) = route(body, &mut streams, &mut pending, events) {
                        closed = Some(reason);
                        break;
                    }
                }
                if let Some(reason) = closed {
                    break Ok(ConnectedEnd::Closed(reason));
                }
            }
            command = cmd_rx.recv() => {
                let Some(command) = command else {
                    break Ok(ConnectedEnd::Shutdown);
                };
                match command {
                    Command::Invoke {
                        target,
                        arguments,
                        reply,
                        receipt,
                    } => {
                        let id = uuid::Uuid::new_v4().to_string();
                        if let Some(reply) = reply {
                            pending.insert(id.clone(), reply);
                        }
                        let payload = json!({
                            "type": 1,
                            "invocationId": id,
                            "target": target,
                            "arguments": arguments,
                        });
                        tracing::debug!(%target, "hub invoke queued");
                        if let Err(error) = send_json(&mut sink, &payload).await {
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
                        streams.insert(id.clone(), label);
                        let payload = json!({
                            "type": 4,
                            "invocationId": id,
                            "target": target,
                            "arguments": arguments,
                        });
                        if let Err(error) = send_json(&mut sink, &payload).await {
                            break Err(error);
                        }
                    }
                }
            }
            _ = heartbeat.tick() => {
                if let Err(error) = send_json(&mut sink, &json!({"type": 6})).await {
                    break Err(error);
                }
            }
        }
    };

    // Clear the flag before waiting on a close handshake so callers stop
    // queueing work as soon as the session is known to be over.
    connected.store(false, Ordering::Release);
    let elapsed = connected_at.elapsed();
    close_sink(&mut sink).await;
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

fn route(
    body: Value,
    streams: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Reply>,
    events: &mpsc::UnboundedSender<HubEvent>,
) -> Option<String> {
    let Value::Object(mut map) = body else {
        return None;
    };
    match map.remove("type").and_then(|value| value.as_u64()) {
        Some(1) => {
            let target = take_string(&mut map, "target").unwrap_or_default();
            let arguments = match map.remove("arguments") {
                Some(Value::Array(values)) => values,
                _ => Vec::new(),
            };
            let _ = events.send(HubEvent::Invocation { target, arguments });
            None
        }
        Some(2) => {
            let id = take_string(&mut map, "invocationId").unwrap_or_default();
            if let Some(label) = streams.get(&id).cloned() {
                let item = map.remove("item").unwrap_or(Value::Null);
                let _ = events.send(HubEvent::StreamItem { label, item });
            }
            None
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
            } else if let Some(label) = streams.remove(&id) {
                let _ = events.send(HubEvent::StreamDone { label, error });
            } else if let Some(error) = error {
                tracing::warn!(%error, "hub completion error");
            } else {
                tracing::debug!(completion = ?map, "unmatched hub completion");
            }
            None
        }
        Some(6) => None,
        Some(7) => Some(take_string(&mut map, "error").unwrap_or_else(|| "hub closed".into())),
        _ => None,
    }
}

async fn send_json<S>(sink: &mut S, value: &Value) -> Result<()>
where
    S: futures_util::Sink<WsMessage> + Unpin,
    <S as futures_util::Sink<WsMessage>>::Error: std::fmt::Display,
{
    let mut text = value.to_string();
    text.push(RECORD_SEPARATOR);
    match tokio::time::timeout(WRITE_TIMEOUT, sink.send(WsMessage::text(text))).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(Error::Hub(error.to_string())),
        Err(_) => Err(Error::Hub("hub write timed out".into())),
    }
}

fn handshake_message() -> String {
    let mut text = json!({"protocol": "json", "version": 1}).to_string();
    text.push(RECORD_SEPARATOR);
    text
}

fn split_frame(frame: &WsMessage) -> Vec<Value> {
    let text = match frame {
        WsMessage::Text(text) => text.as_str(),
        WsMessage::Binary(bytes) => match std::str::from_utf8(bytes.as_ref()) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    text.split(RECORD_SEPARATOR)
        .filter(|part| !part.trim().is_empty())
        .filter_map(|part| serde_json::from_str(part).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_multiple_messages() {
        let frame = WsMessage::text(
            "{\"type\":6}\u{1e}{\"type\":1,\"target\":\"ReceiveMessage\",\"arguments\":[{}]}\u{1e}",
        );
        let bodies = split_frame(&frame);
        assert_eq!(bodies.len(), 2);
    }

    #[test]
    fn routes_stream_items() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut streams = HashMap::new();
        streams.insert("abc".to_string(), "contacts".to_string());
        let mut pending = HashMap::new();
        let close = route(
            json!({"type": 2, "invocationId": "abc", "item": {"id": "U-1"}}),
            &mut streams,
            &mut pending,
            &tx,
        );
        assert_eq!(close, None);
        match rx.try_recv().unwrap() {
            HubEvent::StreamItem { label, item } => {
                assert_eq!(label, "contacts");
                assert_eq!(item["id"], "U-1");
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn completes_invocations() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut streams = HashMap::new();
        let mut pending = HashMap::new();
        let (reply_tx, mut reply_rx) = oneshot::channel();
        pending.insert("1".to_string(), reply_tx);
        let close = route(
            json!({"type": 3, "invocationId": "1", "result": true}),
            &mut streams,
            &mut pending,
            &tx,
        );
        assert_eq!(close, None);
        assert_eq!(reply_rx.try_recv().unwrap(), Ok(Value::Bool(true)));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn close_record_returns_reason_without_event() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut streams = HashMap::new();
        let mut pending = HashMap::new();
        assert_eq!(
            route(
                json!({"type": 7, "error": "server shutting down"}),
                &mut streams,
                &mut pending,
                &tx,
            ),
            Some("server shutting down".to_string())
        );
        assert_eq!(
            route(json!({"type": 7}), &mut streams, &mut pending, &tx),
            Some("hub closed".to_string())
        );
        assert!(rx.try_recv().is_err());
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
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (reply_tx, mut reply_rx) = oneshot::channel();
        let (receipt_tx, mut receipt_rx) = oneshot::channel();
        tx.send(Command::Invoke {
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
        let (tx, _rx) = mpsc::unbounded_channel();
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
