//! Desktop notifications through the freedesktop notification daemon.
//!
//! `notify-rust` talks to D-Bus synchronously. Sending from a dedicated worker
//! keeps a slow or missing daemon from blocking rendering, and serialising
//! notifications avoids racing two `.show()` calls in the same client.

use std::sync::mpsc::{self, Sender};
use std::thread;

use notify_rust::{Notification, Timeout, Urgency};

#[derive(Debug)]
struct Request {
    summary: String,
    body: String,
    urgency: Urgency,
}

pub struct Notifier {
    tx: Option<Sender<Request>>,
}

impl Notifier {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Request>();
        let spawned = thread::Builder::new()
            .name("resonitex-notifications".into())
            .spawn(move || {
                while let Ok(request) = rx.recv() {
                    show(request);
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
        });
    }

    pub fn send_normal(&self, summary: impl Into<String>, body: impl Into<String>) {
        self.send(summary, body, Urgency::Normal);
    }
}

fn show(request: Request) {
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
    if let Err(error) = notification.show() {
        // A missing notification daemon (common in bare compositors) is not a
        // fatal app error; keep the log to one line per failed request.
        tracing::warn!(%error, "desktop notification could not be shown");
    }
}
