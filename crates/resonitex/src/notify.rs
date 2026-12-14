//! Desktop notifications through the freedesktop notification daemon.
//!
//! `notify-rust` talks to D-Bus synchronously. Sending from a dedicated worker
//! keeps a slow or missing daemon from blocking rendering, and serialising
//! notifications avoids racing two `.show()` calls in the same client.
//!
//! Message notifications are grouped per contact, carry the contact avatar
//! when it can be fetched, and send [`UiEvent::NotificationClicked`] back to
//! the UI when the body is activated.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;

use notify_rust::{Notification, NotificationResponse, Timeout, Urgency};

use crate::state::UiEvent;

#[derive(Debug)]
struct Request {
    summary: String,
    body: String,
    urgency: Urgency,
    peer_id: Option<String>,
    avatar_url: Option<String>,
}

pub struct Notifier {
    tx: Option<Sender<Request>>,
}

impl Notifier {
    pub fn new(events: async_channel::Sender<UiEvent>) -> Self {
        let (tx, rx) = mpsc::channel::<Request>();
        let spawned = thread::Builder::new()
            .name("resonitex-notifications".into())
            .spawn(move || {
                while let Ok(request) = rx.recv() {
                    show(request, events.clone());
                }
            });
        match spawned {
            Ok(_) => Self { tx: Some(tx) },
            Err(error) => {
                tracing::warn!(%error, "could not start the notification worker");
                Self { tx: None }
            }
        }
    }

    /// Queue a notification. This never blocks the caller and silently drops
    /// the request if the worker is unavailable.
    pub fn send(&self, summary: impl Into<String>, body: impl Into<String>, urgency: Urgency) {
        self.send_request(summary, body, urgency, None, None);
    }

    pub fn send_message(
        &self,
        summary: impl Into<String>,
        body: impl Into<String>,
        peer_id: impl Into<String>,
        avatar_url: Option<String>,
        urgency: Urgency,
    ) {
        self.send_request(summary, body, urgency, Some(peer_id.into()), avatar_url);
    }

    fn send_request(
        &self,
        summary: impl Into<String>,
        body: impl Into<String>,
        urgency: Urgency,
        peer_id: Option<String>,
        avatar_url: Option<String>,
    ) {
        let Some(tx) = &self.tx else {
            return;
        };
        let summary = summary.into();
        let body = body.into();
        if summary.trim().is_empty() {
            return;
        }
        let _ = tx.send(Request {
            summary,
            body,
            urgency,
            peer_id,
            avatar_url,
        });
    }

    pub fn send_normal(&self, summary: impl Into<String>, body: impl Into<String>) {
        self.send(summary, body, Urgency::Normal);
    }
}

fn show(request: Request, events: async_channel::Sender<UiEvent>) {
    // A notification that waits for a click blocks until it is closed; keep
    // that wait off the serial worker so later notifications are not delayed.
    let _ = thread::Builder::new()
        .name("resonitex-notification-show".into())
        .spawn(move || show_one(request, events));
}

fn show_one(request: Request, events: async_channel::Sender<UiEvent>) {
    let mut notification = Notification::new();
    notification
        .appname("Resonitex")
        .summary(&request.summary)
        .body(&request.body)
        .urgency(request.urgency)
        .timeout(Timeout::Milliseconds(if request.urgency == Urgency::Low {
            4500
        } else {
            6500
        }));
    if let Some(peer_id) = &request.peer_id {
        notification
            .id(stable_id(peer_id))
            .action("default", "Open");
    }
    if let Some(path) = request.avatar_url.as_deref().and_then(avatar_file) {
        notification.image_path(&path.to_string_lossy());
    }
    let handle = match notification.show() {
        Ok(handle) => handle,
        Err(error) => {
            tracing::warn!(%error, "desktop notification could not be shown");
            return;
        }
    };
    let Some(peer_id) = request.peer_id else {
        return;
    };
    let _ = handle.wait_for_response(move |response: &NotificationResponse| {
        let clicked = matches!(
            response,
            NotificationResponse::Default | NotificationResponse::Action(_)
        );
        if clicked {
            let _ = events.send_blocking(UiEvent::NotificationClicked {
                peer_id: peer_id.clone(),
            });
        }
    });
}

fn stable_id(peer_id: &str) -> u32 {
    let mut hasher = DefaultHasher::new();
    peer_id.hash(&mut hasher);
    hasher.finish() as u32
}

fn avatar_file(raw: &str) -> Option<PathBuf> {
    let url = resonite_api::models::asset_url(raw)?;
    let parsed = reqwest::Url::parse(&url).ok()?;
    if parsed.scheme() != "https"
        || !matches!(
            parsed.host_str(),
            Some("assets.resonite.com") | Some("thumbnails.resonite.com")
        )
    {
        return None;
    }
    let dir = std::env::temp_dir().join("resonitex-notifications");
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!("{:016x}.png", stable_id(&url));
    let path = dir.join(name);
    if path.exists() {
        return Some(path);
    }
    let response = reqwest::blocking::Client::builder()
        .user_agent(concat!("Resonitex/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .ok()?
        .get(parsed)
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().ok()?;
    let image = image::load_from_memory(&bytes).ok()?;
    image.save(&path).ok()?;
    Some(path)
}
