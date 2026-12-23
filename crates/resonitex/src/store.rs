//! Local SQLite cache: contacts, messages, private notes and the presence log.
//!
//! The Resonite API has no "notes" or "tags" and does not keep a friend log, so
//! those live here and never leave the machine.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use resonite_api::models::{Contact, Message, MessageType};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default)]
pub struct ContactMeta {
    pub note: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub last_seen_online: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Pending,
    Sent,
    Failed,
}

impl Delivery {
    fn from_wire(value: &str) -> Self {
        match value {
            "pending" => Self::Pending,
            "failed" => Self::Failed,
            _ => Self::Sent,
        }
    }

    fn wire(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sent => "sent",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StoredMessage {
    pub id: String,
    pub sender_id: String,
    pub kind: String,
    pub body: String,
    pub sent_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
    pub delivery: Delivery,
}

impl StoredMessage {
    pub fn is_outgoing(&self, me: &str) -> bool {
        self.sender_id == me
    }

    pub fn kind(&self) -> MessageKind {
        MessageKind::from_wire(&self.kind)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    Text,
    Invite,
    Sound,
    Object,
    InviteRequest,
    Credit,
    Other,
}

impl MessageKind {
    pub fn from_wire(kind: &str) -> Self {
        match kind {
            "Text" => Self::Text,
            "SessionInvite" => Self::Invite,
            "Sound" => Self::Sound,
            "Object" => Self::Object,
            "InviteRequest" => Self::InviteRequest,
            "CreditTransfer" => Self::Credit,
            _ => Self::Other,
        }
    }
}

pub(crate) fn invite_name(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    value.get("name")?.as_str().map(str::to_string)
}

#[derive(Debug, Clone)]
pub struct ThreadRow {
    pub peer_id: String,
    pub last_body: String,
    pub last_kind: String,
    pub last_sender: String,
    pub last_at: DateTime<Utc>,
    pub unread: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub kind: String,
    pub user_id: Option<String>,
    pub detail: String,
    pub i18n_key: Option<String>,
    pub i18n_args: Option<String>,
}

pub struct Store {
    conn: Connection,
    path: Option<PathBuf>,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(&path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Self::init(conn, Some(path))
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, None)
    }

    /// Path of the on-disk database, or `None` for the in-memory demo store.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Opens a second connection to the same database for a background worker.
    /// Worker threads must not share the UI thread's `Connection`.
    pub fn open_background(path: &Path) -> Option<Self> {
        let conn = Connection::open(path).ok()?;
        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
        conn.pragma_update(None, "synchronous", "NORMAL").ok();
        Some(Self {
            conn,
            path: Some(path.to_path_buf()),
        })
    }

    fn init(conn: Connection, path: Option<PathBuf>) -> rusqlite::Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "synchronous", "NORMAL").ok();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS contacts (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS contact_meta (
                user_id TEXT PRIMARY KEY,
                note TEXT NOT NULL DEFAULT '',
                tags TEXT NOT NULL DEFAULT '[]',
                pinned INTEGER NOT NULL DEFAULT 0,
                last_seen_online INTEGER
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                peer_id TEXT NOT NULL,
                sender_id TEXT NOT NULL,
                recipient_id TEXT NOT NULL,
                kind TEXT NOT NULL,
                body TEXT NOT NULL,
                sent_at INTEGER NOT NULL,
                read_at INTEGER,
                delivery TEXT NOT NULL DEFAULT 'sent',
                inserted_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS messages_peer ON messages(peer_id, sent_at);
            CREATE TABLE IF NOT EXISTS events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                at INTEGER NOT NULL,
                kind TEXT NOT NULL,
                user_id TEXT,
                detail TEXT NOT NULL,
                i18n_key TEXT,
                i18n_args TEXT
            );
            CREATE TABLE IF NOT EXISTS avatars (
                user_id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                format TEXT NOT NULL,
                bytes BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS images (
                url TEXT PRIMARY KEY,
                format TEXT NOT NULL,
                bytes BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS events_at ON events(at DESC);
            "#,
        )?;
        let has_delivery = conn
            .prepare("PRAGMA table_info(messages)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .any(|name| name == "delivery");
        if !has_delivery {
            conn.execute(
                "ALTER TABLE messages ADD COLUMN delivery TEXT NOT NULL DEFAULT 'sent'",
                [],
            )?;
        }
        let event_columns: Vec<String> = conn
            .prepare("PRAGMA table_info(events)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .collect();
        for column in ["i18n_key", "i18n_args"] {
            if !event_columns.iter().any(|name| name == column) {
                conn.execute(&format!("ALTER TABLE events ADD COLUMN {column} TEXT"), [])?;
            }
        }
        Ok(Self { conn, path })
    }

    pub fn cached_contacts(&self) -> Vec<Contact> {
        let Ok(mut stmt) = self.conn.prepare("SELECT json FROM contacts ORDER BY id") else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |row| row.get::<_, String>(0));
        let Ok(rows) = rows else { return Vec::new() };
        rows.filter_map(Result::ok)
            .filter_map(|json| serde_json::from_str(&json).ok())
            .collect()
    }

    pub fn upsert_contacts(&self, contacts: &[Contact]) {
        let now = Utc::now().timestamp_millis();
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        let Ok(mut stmt) = tx.prepare(
            "INSERT INTO contacts(id, json, updated_at) VALUES(?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
        ) else {
            return;
        };
        for contact in contacts {
            let Ok(json) = serde_json::to_string(contact) else {
                continue;
            };
            let _ = stmt.execute(params![contact.id, json, now]);
        }
        drop(stmt);
        let _ = tx.commit();
    }

    pub fn contact_meta(&self, user_id: &str) -> ContactMeta {
        let row = self
            .conn
            .query_row(
                "SELECT note, tags, pinned, last_seen_online
                 FROM contact_meta WHERE user_id = ?",
                [user_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten();
        let Some((note, tags, pinned, seen)) = row else {
            return ContactMeta::default();
        };
        ContactMeta {
            note,
            tags: serde_json::from_str(&tags).unwrap_or_default(),
            pinned: pinned != 0,
            last_seen_online: seen.and_then(from_millis),
        }
    }

    /// Loads every contact's private metadata in one query, avoiding one
    /// SQLite round-trip per contact while rebuilding the people index.
    pub fn contact_meta_all(&self) -> std::collections::HashMap<String, ContactMeta> {
        let mut output = std::collections::HashMap::new();
        let Ok(mut stmt) = self
            .conn
            .prepare("SELECT user_id, note, tags, pinned, last_seen_online FROM contact_meta")
        else {
            return output;
        };
        let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        }) else {
            return output;
        };
        for row in rows.filter_map(Result::ok) {
            let (user_id, note, tags, pinned, seen) = row;
            output.insert(
                user_id,
                ContactMeta {
                    note,
                    tags: serde_json::from_str(&tags).unwrap_or_default(),
                    pinned: pinned != 0,
                    last_seen_online: seen.and_then(from_millis),
                },
            );
        }
        output
    }

    pub fn set_meta_fields(
        &self,
        user_id: &str,
        note: Option<&str>,
        tags: Option<&[String]>,
        pinned: Option<bool>,
    ) {
        let current = self.contact_meta(user_id);
        let note = note.unwrap_or(&current.note);
        let tags = tags.map(|t| t.to_vec()).unwrap_or(current.tags);
        let pinned = pinned.unwrap_or(current.pinned);
        let tags_json = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into());
        let _ = self.conn.execute(
            "INSERT INTO contact_meta(user_id, note, tags, pinned)
             VALUES(?, ?, ?, ?)
             ON CONFLICT(user_id) DO UPDATE SET
                note = excluded.note, tags = excluded.tags, pinned = excluded.pinned",
            params![user_id, note, tags_json, pinned as i64],
        );
    }

    pub fn touch_seen_online(&self, user_id: &str, at: DateTime<Utc>) {
        let _ = self.conn.execute(
            "INSERT INTO contact_meta(user_id, last_seen_online) VALUES(?, ?)
             ON CONFLICT(user_id) DO UPDATE SET last_seen_online = excluded.last_seen_online",
            params![user_id, at.timestamp_millis()],
        );
    }

    pub fn upsert_messages(&self, me: &str, messages: &[Message]) {
        let now = Utc::now().timestamp_millis();
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        let Ok(mut stmt) = tx.prepare(
            "INSERT INTO messages(id, peer_id, sender_id, recipient_id, kind, body, sent_at, read_at, delivery, inserted_at)
             VALUES(?, ?, ?, ?, ?, ?, ?, ?, 'sent', ?)
             ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                body = excluded.body,
                sent_at = excluded.sent_at,
                read_at = COALESCE(excluded.read_at, messages.read_at),
                delivery = 'sent'",
        ) else {
            return;
        };
        for message in messages {
            let peer = message.counter_party(me).to_string();
            let sent_at = message
                .sent_at()
                .unwrap_or_else(Utc::now)
                .timestamp_millis();
            let body = match &message.content {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let kind = wire_kind(&message.message_type);
            let _ = stmt.execute(params![
                message.id,
                peer,
                message.sender_id,
                message.recipient_id,
                kind,
                body,
                sent_at,
                message.read_time.map(|t| t.timestamp_millis()),
                now
            ]);
        }
        drop(stmt);
        let _ = tx.commit();
    }

    pub fn insert_outgoing(
        &self,
        me: &str,
        peer: &str,
        body: &str,
        id: &str,
        at: DateTime<Utc>,
        delivery: Delivery,
    ) {
        self.insert_outgoing_kind(me, peer, body, id, at, delivery, "Text");
    }

    pub fn insert_outgoing_kind(
        &self,
        me: &str,
        peer: &str,
        body: &str,
        id: &str,
        at: DateTime<Utc>,
        delivery: Delivery,
        kind: &str,
    ) {
        let _ = self.conn.execute(
            "INSERT INTO messages(id, peer_id, sender_id, recipient_id, kind, body, sent_at, read_at, delivery, inserted_at)
             VALUES(?, ?, ?, ?, ?, ?, ?, NULL, ?, ?)
             ON CONFLICT(id) DO UPDATE SET delivery = excluded.delivery",
            params![
                id,
                peer,
                me,
                peer,
                kind,
                body,
                at.timestamp_millis(),
                delivery.wire(),
                at.timestamp_millis()
            ],
        );
    }

    pub fn mark_delivery(&self, id: &str, delivery: Delivery) {
        let _ = self.conn.execute(
            "UPDATE messages SET delivery = ? WHERE id = ?",
            params![delivery.wire(), id],
        );
    }

    pub fn mark_failed_if_pending(&self, id: &str) -> bool {
        self.conn
            .execute(
                "UPDATE messages SET delivery = 'failed' WHERE id = ? AND delivery = 'pending'",
                [id],
            )
            .unwrap_or(0)
            > 0
    }

    pub fn fail_stale_pending(&self, older_than_ms: i64) -> usize {
        self.conn
            .execute(
                "UPDATE messages SET delivery = 'failed' WHERE delivery = 'pending' AND sent_at < ?",
                [older_than_ms],
            )
            .unwrap_or(0)
    }

    /// Reuse the original id so a retry cannot duplicate a message the server
    /// did receive but whose echo was lost.
    pub fn retry_message(&self, id: &str) -> Option<(String, String, DateTime<Utc>)> {
        let row = self
            .conn
            .query_row(
                "SELECT peer_id, body, sent_at FROM messages WHERE id = ? AND delivery = 'failed'",
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()?;
        self.mark_delivery(id, Delivery::Pending);
        Some((row.0, row.1, from_millis(row.2).unwrap_or_else(Utc::now)))
    }

    /// The server's recent page is a cheap confirmation set. Recent local
    /// outgoing messages that are absent from it were never accepted (for
    /// example the pre-User-Agent builds); mark them failed so Retry is offered.
    pub fn fail_unconfirmed_outgoing(
        &self,
        me: &str,
        since_ms: i64,
        confirmed: &HashSet<String>,
    ) -> usize {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, delivery FROM messages
             WHERE sender_id = ? AND sent_at >= ? AND delivery = 'sent'",
        ) else {
            return 0;
        };
        let rows = stmt.query_map(params![me, since_ms], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        });
        let Ok(rows) = rows else { return 0 };
        let mut changed = 0;
        for row in rows.filter_map(Result::ok) {
            let (id, delivery) = row;
            if delivery == "sent" && !confirmed.contains(&id) {
                if self
                    .conn
                    .execute(
                        "UPDATE messages SET delivery = 'failed' WHERE id = ?",
                        [&id],
                    )
                    .unwrap_or(0)
                    > 0
                {
                    changed += 1;
                }
            }
        }
        changed
    }

    pub fn messages_between(&self, peer: &str, limit: u32) -> Vec<StoredMessage> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, sender_id, kind, body, sent_at, read_at, delivery FROM (
                SELECT id, sender_id, kind, body, sent_at, read_at, delivery
                FROM messages WHERE peer_id = ? ORDER BY sent_at DESC LIMIT ?
             ) ORDER BY sent_at ASC",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![peer, limit], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                sender_id: row.get(1)?,
                kind: row.get(2)?,
                body: row.get(3)?,
                sent_at: from_millis(row.get(4)?).unwrap_or_else(Utc::now),
                read_at: row.get::<_, Option<i64>>(5)?.and_then(from_millis),
                delivery: Delivery::from_wire(&row.get::<_, String>(6)?),
            })
        });
        rows.map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn mark_read(&self, ids: &[String]) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        let Ok(mut stmt) =
            tx.prepare("UPDATE messages SET read_at = ? WHERE id = ? AND read_at IS NULL")
        else {
            return;
        };
        let now = Utc::now().timestamp_millis();
        for id in ids {
            let _ = stmt.execute(params![now, id]);
        }
        drop(stmt);
        let _ = tx.commit();
    }

    pub fn unread_ids_from(&self, peer: &str, me: &str) -> Vec<String> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id FROM messages WHERE peer_id = ? AND sender_id <> ? AND read_at IS NULL",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![peer, me], |row| row.get::<_, String>(0));
        rows.map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn threads(&self, me: &str) -> Vec<ThreadRow> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT peer_id, body, kind, sender_id, sent_at, unread FROM (
                SELECT peer_id, body, kind, sender_id, sent_at,
                    ROW_NUMBER() OVER (PARTITION BY peer_id ORDER BY sent_at DESC, rowid DESC) AS rn,
                    SUM(CASE WHEN read_at IS NULL AND sender_id <> ?1 THEN 1 ELSE 0 END)
                        OVER (PARTITION BY peer_id) AS unread
                FROM messages
             ) WHERE rn = 1 ORDER BY sent_at DESC",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map([me], |row| {
            Ok(ThreadRow {
                peer_id: row.get(0)?,
                last_body: row.get(1)?,
                last_kind: row.get(2)?,
                last_sender: row.get(3)?,
                last_at: from_millis(row.get(4)?).unwrap_or_else(Utc::now),
                unread: row.get::<_, i64>(5).unwrap_or(0) as u32,
            })
        });
        rows.map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn message_count(&self) -> u64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap_or(0) as u64
    }

    pub fn log_event(
        &self,
        kind: &str,
        user_id: Option<&str>,
        detail: &str,
        i18n_key: Option<&str>,
        i18n_args: Option<&str>,
    ) {
        let _ = self.conn.execute(
            "INSERT INTO events(at, kind, user_id, detail, i18n_key, i18n_args)
             VALUES(?, ?, ?, ?, ?, ?)",
            params![
                Utc::now().timestamp_millis(),
                kind,
                user_id,
                detail,
                i18n_key,
                i18n_args
            ],
        );
    }

    pub fn log_event_at_localized(
        &self,
        kind: &str,
        user_id: Option<&str>,
        detail: &str,
        i18n_key: &str,
        i18n_args: &str,
        at: DateTime<Utc>,
    ) {
        let _ = self.conn.execute(
            "INSERT INTO events(at, kind, user_id, detail, i18n_key, i18n_args)
             VALUES(?, ?, ?, ?, ?, ?)",
            params![
                at.timestamp_millis(),
                kind,
                user_id,
                detail,
                i18n_key,
                i18n_args
            ],
        );
    }

    pub fn events(&self, limit: u32) -> Vec<EventRow> {
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, at, kind, user_id, detail, i18n_key, i18n_args
             FROM events ORDER BY at DESC, id DESC LIMIT ?",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map([limit], |row| {
            Ok(EventRow {
                id: row.get(0)?,
                at: from_millis(row.get(1)?).unwrap_or_else(Utc::now),
                kind: row.get(2)?,
                user_id: row.get(3)?,
                detail: row.get(4)?,
                i18n_key: row.get(5)?,
                i18n_args: row.get(6)?,
            })
        });
        rows.map(|r| r.filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    pub fn cached_avatar(&self, user_id: &str, url: &str) -> Option<(String, Vec<u8>)> {
        self.conn
            .query_row(
                "SELECT format, bytes FROM avatars WHERE user_id = ? AND url = ?",
                params![user_id, url],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn cached_image(&self, url: &str) -> Option<(String, Vec<u8>)> {
        self.conn
            .query_row(
                "SELECT format, bytes FROM images WHERE url = ?",
                [url],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn save_image(&self, url: &str, format: &str, bytes: &[u8]) {
        let _ = self.conn.execute(
            "INSERT INTO images(url, format, bytes) VALUES(?, ?, ?)
             ON CONFLICT(url) DO UPDATE SET format = excluded.format, bytes = excluded.bytes",
            params![url, format, bytes],
        );
    }

    pub fn save_avatar(&self, user_id: &str, url: &str, format: &str, bytes: &[u8]) {
        let _ = self.conn.execute(
            "INSERT INTO avatars(user_id, url, format, bytes) VALUES(?, ?, ?, ?)
             ON CONFLICT(user_id) DO UPDATE SET url = excluded.url, format = excluded.format, bytes = excluded.bytes",
            params![user_id, url, format, bytes],
        );
    }

    pub fn clear_history(&self) {
        let _ = self.conn.execute("DELETE FROM messages", []);
        let _ = self.conn.execute("DELETE FROM events", []);
    }
}

fn wire_kind(kind: &MessageType) -> &'static str {
    match kind {
        MessageType::Text => "Text",
        MessageType::SessionInvite => "SessionInvite",
        MessageType::Sound => "Sound",
        MessageType::Object => "Object",
        MessageType::InviteRequest => "InviteRequest",
        MessageType::CreditTransfer => "CreditTransfer",
        _ => "Unknown",
    }
}

fn from_millis(ms: i64) -> Option<DateTime<Utc>> {
    Utc.timestamp_millis_opt(ms).single()
}

pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RESONITEX_DATA_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".local/share")
        })
        .join("resonitex")
}

/// One database per account, so notes and history never mix between users.
pub fn user_db_path(user_id: &str) -> PathBuf {
    let safe: String = user_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    data_dir().join(format!("{safe}.db"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn message(
        id: &str,
        sender: &str,
        recipient: &str,
        body: &str,
        at: &str,
        read: bool,
    ) -> Message {
        serde_json::from_value(json!({
            "id": id,
            "senderId": sender,
            "recipientId": recipient,
            "messageType": "Text",
            "content": body,
            "sendTime": at,
            "lastUpdateTime": at,
            "readTime": read.then_some(at),
        }))
        .expect("test message")
    }

    #[test]
    fn threads_track_the_last_message_and_unread_count() {
        let store = Store::in_memory().expect("in-memory store");
        let messages = vec![
            message(
                "MSG-1",
                "U-peer",
                "U-me",
                "first",
                "2026-12-09T10:00:00Z",
                true,
            ),
            message(
                "MSG-2",
                "U-me",
                "U-peer",
                "reply",
                "2026-12-09T10:01:00Z",
                true,
            ),
            message(
                "MSG-3",
                "U-peer",
                "U-me",
                "second",
                "2026-12-09T10:02:00Z",
                false,
            ),
        ];
        store.upsert_messages("U-me", &messages);

        let threads = store.threads("U-me");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].peer_id, "U-peer");
        assert_eq!(threads[0].last_body, "second");
        assert_eq!(threads[0].unread, 1);

        let ids = store.unread_ids_from("U-peer", "U-me");
        assert_eq!(ids, vec!["MSG-3".to_string()]);
        store.mark_read(&ids);
        assert_eq!(store.threads("U-me")[0].unread, 0);
    }

    #[test]
    fn message_pages_are_chronological() {
        let store = Store::in_memory().expect("in-memory store");
        let messages = vec![
            message(
                "MSG-1",
                "U-peer",
                "U-me",
                "one",
                "2026-12-09T10:00:00Z",
                true,
            ),
            message(
                "MSG-2",
                "U-me",
                "U-peer",
                "two",
                "2026-12-09T10:01:00Z",
                true,
            ),
            message(
                "MSG-3",
                "U-peer",
                "U-me",
                "three",
                "2026-12-09T10:02:00Z",
                true,
            ),
        ];
        store.upsert_messages("U-me", &messages);
        let page = store.messages_between("U-peer", 2);
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].body, "two");
        assert_eq!(page[1].body, "three");
    }

    #[test]
    fn old_event_tables_gain_localization_columns() {
        let path = std::env::temp_dir().join(format!(
            "resonitex-events-{}-{}.db",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).expect("old database");
            conn.execute_batch(
                "CREATE TABLE events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    at INTEGER NOT NULL,
                    kind TEXT NOT NULL,
                    user_id TEXT,
                    detail TEXT NOT NULL
                );
                INSERT INTO events(at, kind, user_id, detail)
                VALUES(0, 'presence', 'U-peer', 'Mika came online');",
            )
            .expect("old schema");
        }
        let store = Store::open(&path).expect("migrated store");
        let old = &store.events(1)[0];
        assert_eq!(old.detail, "Mika came online");
        assert!(old.i18n_key.is_none());
        store.log_event_at_localized(
            "presence",
            Some("U-peer"),
            "Mika came online",
            "event-online",
            r#"{"name":"Mika"}"#,
            Utc::now(),
        );
        assert_eq!(store.events(1)[0].i18n_key.as_deref(), Some("event-online"));
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn localized_events_keep_their_key_and_arguments() {
        let store = Store::in_memory().expect("in-memory store");
        store.log_event_at_localized(
            "presence",
            Some("U-peer"),
            "Mika came online",
            "event-online",
            r#"{"name":"Mika"}"#,
            Utc::now(),
        );
        let event = &store.events(1)[0];
        assert_eq!(event.i18n_key.as_deref(), Some("event-online"));
        assert_eq!(event.i18n_args.as_deref(), Some(r#"{"name":"Mika"}"#));
    }

    #[test]
    fn tags_and_notes_survive_a_reload() {
        let store = Store::in_memory().expect("in-memory store");
        let tags = vec!["builder".to_string(), "night owl".to_string()];
        store.set_meta_fields("U-peer", Some("met in a world"), Some(&tags), Some(true));
        let meta = store.contact_meta("U-peer");
        assert_eq!(meta.note, "met in a world");
        assert_eq!(meta.tags, tags);
        assert!(meta.pinned);
    }
}

#[cfg(test)]
mod delivery_tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn outgoing_delivery_moves_from_pending_to_sent_or_failed() {
        let store = Store::in_memory().expect("in-memory store");
        let at = Utc::now();
        store.insert_outgoing("U-me", "U-peer", "hello", "MSG-a", at, Delivery::Pending);
        assert_eq!(
            store.messages_between("U-peer", 10)[0].delivery,
            Delivery::Pending
        );

        // The server echo is the acknowledgement.
        store.mark_delivery("MSG-a", Delivery::Sent);
        assert_eq!(
            store.messages_between("U-peer", 10)[0].delivery,
            Delivery::Sent
        );

        // A failed send is retryable without creating a duplicate id.
        store.insert_outgoing("U-me", "U-peer", "second", "MSG-b", at, Delivery::Pending);
        assert!(store.mark_failed_if_pending("MSG-b"));
        let retry = store.retry_message("MSG-b").expect("retry data");
        assert_eq!(retry.0, "U-peer");
        assert_eq!(retry.1, "second");
        assert_eq!(
            store.messages_between("U-peer", 10)[0].delivery,
            Delivery::Pending
        );
    }

    #[test]
    fn stale_pending_messages_are_failed_on_startup() {
        let store = Store::in_memory().expect("in-memory store");
        let old = Utc::now() - Duration::seconds(120);
        store.insert_outgoing("U-me", "U-peer", "old", "MSG-old", old, Delivery::Pending);
        let changed = store.fail_stale_pending(Utc::now().timestamp_millis() - 30_000);
        assert_eq!(changed, 1);
        assert_eq!(
            store.messages_between("U-peer", 10)[0].delivery,
            Delivery::Failed
        );
    }
}
