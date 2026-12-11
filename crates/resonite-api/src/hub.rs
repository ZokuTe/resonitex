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
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

const HUB_URL: &str = "wss://api.resonite.com/hub";
const RECORD_SEPARATOR: char = '\u{1e}';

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
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn message(&self, name: &str) -> Option<Message> {
        self.invocation(name)
            .and_then(|a| a.first())
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn status(&self) -> Option<Status> {
        self.invocation("ReceiveStatusUpdate")
            .and_then(|a| a.first())
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    pub fn session(&self) -> Option<Session> {
        self.invocation("ReceiveSessionUpdate")
            .and_then(|a| a.first())
            .and_then(|v| serde_json::from_value(v.clone()).ok())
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
}

impl Hub {
    /// Connect in the background. The returned receiver yields every hub event;
    /// the connection reconnects on its own until dropped or refused.
    pub fn connect(auth: Auth, uid: String) -> (Self, mpsc::UnboundedReceiver<HubEvent>) {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            run(auth, uid, cmd_rx, event_tx).await;
        });
        (Self { tx: cmd_tx }, event_rx)
    }

    /// Queue a fire-and-forget invocation. Returns false when the hub task is
    /// gone, which lets callers surface a delivery failure instead of losing it.
    pub fn send(&self, target: &str, arguments: Vec<Value>) -> bool {
        self.tx
            .send(Command::Invoke {
                target: target.to_string(),
                arguments,
                reply: None,
            })
            .is_ok()
    }

    pub async fn invoke(&self, target: &str, arguments: Vec<Value>) -> Result<Value> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(Command::Invoke {
                target: target.to_string(),
                arguments,
                reply: Some(tx),
            })
            .map_err(|_| Error::Hub("hub is closed".into()))?;
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(error))) => Err(Error::Hub(error)),
            Ok(Err(_)) => Err(Error::Hub("hub dropped the request".into())),
            Err(_) => Err(Error::Hub(format!("{target} timed out"))),
        }
    }

    pub fn stream(&self, label: &str, target: &str, arguments: Vec<Value>) {
        let _ = self.tx.send(Command::Stream {
            label: label.to_string(),
            target: target.to_string(),
            arguments,
        });
    }
}

type Reply = oneshot::Sender<std::result::Result<Value, String>>;

async fn run(
    auth: Auth,
    uid: String,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<HubEvent>,
) {
    let mut attempt: u32 = 0;
    loop {
        match connect_once(&auth, &uid, &mut cmd_rx, &events).await {
            Ok(Some(reason)) => {
                let _ = events.send(HubEvent::Disconnected(reason));
                return;
            }
            Ok(None) => return,
            Err(error) => {
                let message = error.to_string();
                let _ = events.send(HubEvent::Disconnected(message.clone()));
                if message.contains("401")
                    || message.contains("403")
                    || message.contains("Unauthorized")
                {
                    return;
                }
            }
        }

        fail_pending(&mut cmd_rx);
        attempt = attempt.saturating_add(1);
        let secs = (1u64 << attempt.min(4)).min(20);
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
                    Some(Command::Invoke { reply: Some(reply), .. }) => {
                        let _ = reply.send(Err("hub is reconnecting".into()));
                    }
                    Some(_) => {}
                    None => return,
                }
            }
        }
    }
}

fn fail_pending(cmd_rx: &mut mpsc::UnboundedReceiver<Command>) {
    while let Ok(cmd) = cmd_rx.try_recv() {
        if let Command::Invoke {
            reply: Some(reply), ..
        } = cmd
        {
            let _ = reply.send(Err("hub disconnected".into()));
        }
    }
}

/// Returns `Ok(Some(reason))` when the hub refused the connection (fatal),
/// `Ok(None)` when the command channel closed, and `Err` for retryable drops.
async fn connect_once(
    auth: &Auth,
    uid: &str,
    cmd_rx: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<HubEvent>,
) -> Result<Option<String>> {
    let mut request = HUB_URL.into_client_request()?;
    request.headers_mut().insert(
        AUTHORIZATION,
        HeaderValue::from_str(&auth.header_value()).map_err(|e| Error::Hub(e.to_string()))?,
    );
    request.headers_mut().insert(
        HeaderName::from_static("uid"),
        HeaderValue::from_str(uid).map_err(|e| Error::Hub(e.to_string()))?,
    );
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
    let (socket, _) = tokio_tungstenite::connect_async(request).await?;
    let (mut sink, mut source) = socket.split();

    sink.send(WsMessage::text(handshake_message())).await?;

    // The handshake reply is `{}`; any record after it is regular protocol
    // traffic. Treating the reply as "not done yet" would hang on servers that
    // stay quiet afterwards.
    let mut trailing = Vec::new();
    let mut handshaken = false;
    while !handshaken {
        let frame = tokio::time::timeout(Duration::from_secs(10), source.next())
            .await
            .map_err(|_| Error::Hub("hub handshake timed out".into()))?;
        let Some(frame) = frame else {
            return Ok(Some("connection closed during handshake".into()));
        };
        let frame = frame?;
        for body in split_frame(&frame) {
            if let Some(error) = body.get("error").and_then(Value::as_str) {
                return Ok(Some(format!("hub refused the connection: {error}")));
            }
            if body.get("type").is_none() {
                handshaken = true;
            } else {
                trailing.push(body);
            }
        }
    }

    let _ = events.send(HubEvent::Connected);

    let mut streams: HashMap<String, String> = HashMap::new();
    let mut pending: HashMap<String, Reply> = HashMap::new();
    let mut heartbeat = tokio::time::interval(Duration::from_secs(20));
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    for body in trailing {
        route(body, &mut streams, &mut pending, events);
    }

    loop {
        tokio::select! {
            frame = source.next() => {
                let Some(frame) = frame else {
                    return Ok(Some("connection closed".into()));
                };
                let frame = frame?;
                if frame.is_close() {
                    return Ok(Some("server closed the connection".into()));
                }
                for body in split_frame(&frame) {
                    route(body, &mut streams, &mut pending, events);
                }
            }
            command = cmd_rx.recv() => {
                let Some(command) = command else {
                    let _ = sink.close().await;
                    return Ok(None);
                };
                match command {
                    Command::Invoke { target, arguments, reply } => {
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
                            return Err(error);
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
                        send_json(&mut sink, &payload).await?;
                    }
                }
            }
            _ = heartbeat.tick() => {
                send_json(&mut sink, &json!({"type": 6})).await?;
            }
        }
    }
}

fn route(
    body: Value,
    streams: &mut HashMap<String, String>,
    pending: &mut HashMap<String, Reply>,
    events: &mpsc::UnboundedSender<HubEvent>,
) {
    match body.get("type").and_then(Value::as_u64) {
        Some(1) => {
            let target = body
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let arguments = body
                .get("arguments")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let _ = events.send(HubEvent::Invocation { target, arguments });
        }
        Some(2) => {
            let id = body
                .get("invocationId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some(label) = streams.get(id).cloned() {
                let item = body.get("item").cloned().unwrap_or(Value::Null);
                let _ = events.send(HubEvent::StreamItem { label, item });
            }
        }
        Some(3) => {
            let id = body
                .get("invocationId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if let Some(reply) = pending.remove(&id) {
                let result = match body.get("error").and_then(Value::as_str) {
                    Some(error) => Err(error.to_string()),
                    None => Ok(body.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = reply.send(result);
            } else if let Some(label) = streams.remove(&id) {
                let error = body
                    .get("error")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let _ = events.send(HubEvent::StreamDone { label, error });
            } else if let Some(error) = body.get("error").and_then(Value::as_str) {
                tracing::warn!(%error, "hub completion error");
            } else {
                tracing::debug!(completion = %body, "unmatched hub completion");
            }
        }
        Some(6) => {}
        Some(7) => {
            let error = body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("hub closed");
            let _ = events.send(HubEvent::Disconnected(error.to_string()));
        }
        _ => {}
    }
}

async fn send_json<S>(sink: &mut S, value: &Value) -> Result<()>
where
    S: futures_util::Sink<WsMessage> + Unpin,
    <S as futures_util::Sink<WsMessage>>::Error: std::fmt::Display,
{
    let mut text = value.to_string();
    text.push(RECORD_SEPARATOR);
    sink.send(WsMessage::text(text))
        .await
        .map_err(|e| Error::Hub(e.to_string()))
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
        route(
            json!({"type": 2, "invocationId": "abc", "item": {"id": "U-1"}}),
            &mut streams,
            &mut pending,
            &tx,
        );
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
        route(
            json!({"type": 3, "invocationId": "1", "result": true}),
            &mut streams,
            &mut pending,
            &tx,
        );
        assert_eq!(reply_rx.try_recv().unwrap(), Ok(Value::Bool(true)));
        assert!(rx.try_recv().is_err());
    }
}
