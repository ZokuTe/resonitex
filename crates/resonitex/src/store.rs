//! Local SQLite cache: contacts, messages, private notes and the presence log.
//!
//! The Resonite API has no "notes" or "tags" and does not keep a friend log, so
//! those live here and never leave the machine.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use resonite_api::models::{Contact, Message, MessageType, Record};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use serde::{Deserialize, Serialize};

const SCHEMA_VERSION: i64 = 1;
const EVENTS_RETENTION: i64 = 1000;
const EVENTS_PRUNE_INTERVAL: u64 = 64;
const STORE_IMAGE_MAX_BYTES: i64 = 96 * 1024 * 1024;
const STORE_IMAGE_MAX_ROWS: i64 = 1024;
const STORE_AVATAR_MAX_BYTES: i64 = 16 * 1024 * 1024;
const STORE_AVATAR_MAX_ROWS: i64 = 1024;
const WORLD_RECENTS_LIMIT: i64 = 30;

fn warn_store(operation: &str, error: &rusqlite::Error) {
    tracing::warn!(%error, operation, "store operation failed");
}

/// Escapes `%`, `_` and `\` for a SQL `LIKE ... ESCAPE '\'` pattern.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

pub struct OpenReport {
    pub store: Option<Store>,
    pub quarantined: bool,
}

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
pub struct MessageSearchRow {
    pub peer_id: String,
    pub body: String,
    // Kept with each search hit so callers can order or show message recency.
    #[allow(dead_code)]
    pub sent_at: DateTime<Utc>,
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
    events_written: AtomicU64,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                tracing::warn!(%error, path = %parent.display(), "could not create store directory");
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let conn = Connection::open(&path).inspect_err(|error| warn_store("open", error))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Self::init(conn, Some(path))
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        let conn =
            Connection::open_in_memory().inspect_err(|error| warn_store("open memory", error))?;
        Self::init(conn, None)
    }

    /// Opens the account database, quarantining a damaged file and retrying
    /// with a fresh database so the app stays usable.
    pub fn open_recovering(path: &Path) -> OpenReport {
        match Self::open(path) {
            Ok(store) => OpenReport {
                store: Some(store),
                quarantined: false,
            },
            Err(error) if is_corrupt_error(&error) => {
                warn_store("open_recovering corrupt", &error);
                let stamp = Utc::now().timestamp_millis();
                let backup = with_suffix(path, &format!(".corrupt-{stamp}"));
                for suffix in ["", "-wal", "-shm", "-journal"] {
                    let source = with_suffix(path, suffix);
                    if source.exists() {
                        let target = with_suffix(&backup, suffix);
                        if let Err(rename_error) = std::fs::rename(&source, &target) {
                            tracing::warn!(
                                %rename_error,
                                source = %source.display(),
                                target = %target.display(),
                                "could not quarantine store file"
                            );
                        }
                    }
                }
                tracing::warn!(
                    path = %path.display(),
                    backup = %backup.display(),
                    "quarantined corrupt store database"
                );
                match Self::open(path) {
                    Ok(store) => OpenReport {
                        store: Some(store),
                        quarantined: true,
                    },
                    Err(error) => {
                        warn_store("open_recovering reopen", &error);
                        OpenReport {
                            store: None,
                            quarantined: true,
                        }
                    }
                }
            }
            Err(error) => {
                warn_store("open_recovering open", &error);
                OpenReport {
                    store: None,
                    quarantined: false,
                }
            }
        }
    }

    /// Rebuilds the file compactly and truncates the write-ahead log.
    pub fn compact_database(path: &Path) -> rusqlite::Result<()> {
        let conn = Connection::open(path).inspect_err(|error| warn_store("compact open", error))?;
        conn.busy_timeout(Duration::from_secs(5))
            .inspect_err(|error| warn_store("compact busy_timeout", error))?;
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             PRAGMA cache_size = -1024;
             PRAGMA mmap_size = 0;
             PRAGMA temp_store = FILE;
             VACUUM;
             PRAGMA wal_checkpoint(TRUNCATE);",
        )
        .inspect_err(|error| warn_store("compact", error))?;
        Ok(())
    }

    /// Path of the on-disk database, or `None` for the in-memory demo store.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Opens a second connection to the same database for a background worker.
    /// Worker threads must not share the UI thread's `Connection`.
    pub fn open_background(path: &Path) -> Option<Self> {
        let conn = match Connection::open(path) {
            Ok(conn) => conn,
            Err(error) => {
                warn_store("open_background open", &error);
                return None;
            }
        };
        if let Err(error) = conn.busy_timeout(Duration::from_secs(5)) {
            warn_store("open_background busy_timeout", &error);
        }
        for (pragma, value) in [
            ("journal_mode", "WAL"),
            ("synchronous", "NORMAL"),
            ("cache_size", "-1024"),
            ("mmap_size", "0"),
            ("temp_store", "FILE"),
        ] {
            if let Err(error) = conn.pragma_update(None, pragma, value) {
                let operation = format!("open_background {pragma}");
                warn_store(&operation, &error);
            }
        }
        Some(Self {
            conn,
            path: Some(path.to_path_buf()),
            events_written: AtomicU64::new(0),
        })
    }

    fn init(conn: Connection, path: Option<PathBuf>) -> rusqlite::Result<Self> {
        if let Err(error) = conn.busy_timeout(Duration::from_secs(5)) {
            warn_store("init busy_timeout", &error);
        }
        for (pragma, value) in [
            ("journal_mode", "WAL"),
            ("synchronous", "NORMAL"),
            ("secure_delete", "ON"),
            ("cache_size", "-1024"),
            ("mmap_size", "0"),
            ("temp_store", "FILE"),
        ] {
            if let Err(error) = conn.pragma_update(None, pragma, value) {
                warn_store(pragma, &error);
            }
        }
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
            CREATE TABLE IF NOT EXISTS drafts (
                peer_id TEXT PRIMARY KEY,
                body TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS world_favorites (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS world_recents (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                viewed_at INTEGER NOT NULL
            );
            "#,
        )
        .inspect_err(|error| warn_store("init schema", error))?;

        let has_delivery = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(messages)")
                .inspect_err(|error| warn_store("init delivery check", error))?;
            let mut rows = stmt
                .query([])
                .inspect_err(|error| warn_store("init delivery check", error))?;
            let mut found = false;
            while let Some(row) = rows
                .next()
                .inspect_err(|error| warn_store("init delivery rows", error))?
            {
                match row.get::<_, String>(1) {
                    Ok(name) if name == "delivery" => {
                        found = true;
                        break;
                    }
                    Ok(_) => {}
                    Err(error) => warn_store("init delivery column", &error),
                }
            }
            found
        };
        if !has_delivery {
            conn.execute(
                "ALTER TABLE messages ADD COLUMN delivery TEXT NOT NULL DEFAULT 'sent'",
                [],
            )
            .inspect_err(|error| warn_store("init delivery migration", error))?;
        }

        let event_columns: Vec<String> = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(events)")
                .inspect_err(|error| warn_store("init events check", error))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .inspect_err(|error| warn_store("init events check", error))?;
            let mut columns = Vec::new();
            for row in rows {
                match row {
                    Ok(name) => columns.push(name),
                    Err(error) => warn_store("init events column", &error),
                }
            }
            columns
        };
        for column in ["i18n_key", "i18n_args"] {
            if !event_columns.iter().any(|name| name == column) {
                conn.execute(&format!("ALTER TABLE events ADD COLUMN {column} TEXT"), [])
                    .inspect_err(|error| warn_store("init events migration", error))?;
            }
        }

        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS messages_unread
                ON messages(peer_id, sender_id) WHERE read_at IS NULL;
             CREATE INDEX IF NOT EXISTS messages_outgoing_sent
                ON messages(sender_id, sent_at) WHERE delivery = 'sent';
             CREATE INDEX IF NOT EXISTS messages_pending
                ON messages(sent_at) WHERE delivery = 'pending';",
        )
        .inspect_err(|error| warn_store("init indexes", error))?;

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .inspect_err(|error| warn_store("init schema version", error))?;
        if version < SCHEMA_VERSION {
            let migration = (|| -> rusqlite::Result<()> {
                let tx = conn.unchecked_transaction()?;
                tx.execute_batch(
                    r#"
                    CREATE TABLE IF NOT EXISTS thread_summary (
                        peer_id TEXT PRIMARY KEY,
                        last_body TEXT NOT NULL,
                        last_kind TEXT NOT NULL,
                        last_sender TEXT NOT NULL,
                        last_at INTEGER NOT NULL
                    );
                    DELETE FROM thread_summary;
                    INSERT INTO thread_summary(peer_id, last_body, last_kind, last_sender, last_at)
                    SELECT peer_id, body, kind, sender_id, sent_at FROM (
                        SELECT peer_id, body, kind, sender_id, sent_at,
                            ROW_NUMBER() OVER (
                                PARTITION BY peer_id ORDER BY sent_at DESC, rowid DESC
                            ) AS rn
                        FROM messages
                    ) WHERE rn = 1;
                    "#,
                )?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
                tx.commit()?;
                Ok(())
            })();
            if let Err(error) = migration {
                warn_store("init thread summary migration", &error);
                return Err(error);
            }
        }

        trim_media_table(&conn, "images", STORE_IMAGE_MAX_ROWS, STORE_IMAGE_MAX_BYTES);
        trim_media_table(
            &conn,
            "avatars",
            STORE_AVATAR_MAX_ROWS,
            STORE_AVATAR_MAX_BYTES,
        );
        prune_events(&conn, EVENTS_RETENTION);
        Ok(Self {
            conn,
            path,
            events_written: AtomicU64::new(0),
        })
    }

    pub fn cached_contacts(&self) -> Vec<Contact> {
        let mut stmt = match self.conn.prepare("SELECT json FROM contacts ORDER BY id") {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("cached_contacts prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("cached_contacts query", &error);
                return Vec::new();
            }
        };
        let mut contacts = Vec::new();
        for row in rows {
            match row {
                Ok(json) => match serde_json::from_str(&json) {
                    Ok(contact) => contacts.push(contact),
                    Err(error) => tracing::warn!(%error, "could not parse cached contact"),
                },
                Err(error) => warn_store("cached_contacts row", &error),
            }
        }
        contacts
    }

    pub fn upsert_contacts(&self, contacts: &[Contact]) {
        let now = Utc::now().timestamp_millis();
        let tx = match self.conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                warn_store("upsert_contacts begin", &error);
                return;
            }
        };
        let mut stmt = match tx.prepare(
            "INSERT INTO contacts(id, json, updated_at) VALUES(?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("upsert_contacts prepare", &error);
                return;
            }
        };
        for contact in contacts {
            let json = match serde_json::to_string(contact) {
                Ok(json) => json,
                Err(error) => {
                    tracing::warn!(%error, "could not serialize contact");
                    continue;
                }
            };
            if let Err(error) = stmt.execute(params![contact.id, json, now]) {
                warn_store("upsert_contacts execute", &error);
            }
        }
        drop(stmt);
        if let Err(error) = tx.commit() {
            warn_store("upsert_contacts commit", &error);
        }
    }

    pub fn contact_meta(&self, user_id: &str) -> ContactMeta {
        let row = match self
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
        {
            Ok(row) => row,
            Err(error) => {
                warn_store("contact_meta query", &error);
                None
            }
        };
        let Some((note, tags, pinned, seen)) = row else {
            return ContactMeta::default();
        };
        let tags = match serde_json::from_str(&tags) {
            Ok(tags) => tags,
            Err(error) => {
                tracing::warn!(%error, "could not parse contact tags");
                Vec::new()
            }
        };
        ContactMeta {
            note,
            tags,
            pinned: pinned != 0,
            last_seen_online: seen.and_then(from_millis),
        }
    }

    /// Loads every contact's private metadata in one query, avoiding one
    /// SQLite round-trip per contact while rebuilding the people index.
    pub fn contact_meta_all(&self) -> std::collections::HashMap<String, ContactMeta> {
        let mut output = std::collections::HashMap::new();
        let mut stmt = match self
            .conn
            .prepare("SELECT user_id, note, tags, pinned, last_seen_online FROM contact_meta")
        {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("contact_meta_all prepare", &error);
                return output;
            }
        };
        let rows = match stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<i64>>(4)?,
            ))
        }) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("contact_meta_all query", &error);
                return output;
            }
        };
        for row in rows {
            let (user_id, note, tags, pinned, seen) = match row {
                Ok(row) => row,
                Err(error) => {
                    warn_store("contact_meta_all row", &error);
                    continue;
                }
            };
            let tags = match serde_json::from_str(&tags) {
                Ok(tags) => tags,
                Err(error) => {
                    tracing::warn!(%error, "could not parse contact tags");
                    Vec::new()
                }
            };
            output.insert(
                user_id,
                ContactMeta {
                    note,
                    tags,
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
    ) -> rusqlite::Result<()> {
        let tx = self
            .conn
            .unchecked_transaction()
            .inspect_err(|error| warn_store("set_meta_fields begin", error))?;
        let current: Option<(String, String, i64)> = tx
            .query_row(
                "SELECT note, tags, pinned FROM contact_meta WHERE user_id = ?",
                [user_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .inspect_err(|error| warn_store("set_meta_fields read", error))?;
        let (current_note, current_tags, current_pinned) = match current {
            Some((note, tags, pinned)) => (
                note,
                serde_json::from_str::<Vec<String>>(&tags).unwrap_or_default(),
                pinned != 0,
            ),
            None => (String::new(), Vec::new(), false),
        };
        let note = note.map(str::to_string).unwrap_or(current_note);
        let tags = tags.map(|tags| tags.to_vec()).unwrap_or(current_tags);
        let pinned = pinned.unwrap_or(current_pinned);
        let tags_json = match serde_json::to_string(&tags) {
            Ok(json) => json,
            Err(error) => {
                tracing::warn!(%error, "could not serialize tags");
                "[]".to_string()
            }
        };
        tx.execute(
            "INSERT INTO contact_meta(user_id, note, tags, pinned)
             VALUES(?, ?, ?, ?)
             ON CONFLICT(user_id) DO UPDATE SET
                note = excluded.note, tags = excluded.tags, pinned = excluded.pinned",
            params![user_id, note, tags_json, pinned as i64],
        )
        .inspect_err(|error| warn_store("set_meta_fields execute", error))?;
        tx.commit()
            .inspect_err(|error| warn_store("set_meta_fields commit", error))?;
        Ok(())
    }

    pub fn touch_seen_online(&self, user_id: &str, at: DateTime<Utc>) {
        if let Err(error) = self.conn.execute(
            "INSERT INTO contact_meta(user_id, last_seen_online) VALUES(?, ?)
             ON CONFLICT(user_id) DO UPDATE SET last_seen_online = excluded.last_seen_online",
            params![user_id, at.timestamp_millis()],
        ) {
            warn_store("touch_seen_online", &error);
        }
    }

    pub fn upsert_messages(&self, me: &str, messages: &[Message]) {
        let now = Utc::now().timestamp_millis();
        let tx = match self.conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                warn_store("upsert_messages begin", &error);
                return;
            }
        };
        let mut stmt = match tx.prepare(
            "INSERT INTO messages(id, peer_id, sender_id, recipient_id, kind, body, sent_at, read_at, delivery, inserted_at)
             VALUES(?, ?, ?, ?, ?, ?, ?, ?, 'sent', ?)
             ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                body = excluded.body,
                sent_at = excluded.sent_at,
                read_at = COALESCE(excluded.read_at, messages.read_at),
                delivery = 'sent'",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("upsert_messages prepare", &error);
                return;
            }
        };
        let mut affected = HashSet::new();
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
            match stmt.execute(params![
                message.id,
                peer,
                message.sender_id,
                message.recipient_id,
                kind,
                body,
                sent_at,
                message.read_time.map(|t| t.timestamp_millis()),
                now
            ]) {
                Ok(_) => {
                    affected.insert(peer);
                }
                Err(error) => warn_store("upsert_messages execute", &error),
            }
        }
        drop(stmt);
        for peer in affected {
            if let Err(error) = recompute_thread_summary(&tx, &peer) {
                warn_store("upsert_messages thread summary", &error);
                return;
            }
        }
        if let Err(error) = tx.commit() {
            warn_store("upsert_messages commit", &error);
        }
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
        let tx = match self.conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                warn_store("insert_outgoing_kind begin", &error);
                return;
            }
        };
        if let Err(error) = tx.execute(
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
        ) {
            warn_store("insert_outgoing_kind execute", &error);
            return;
        }
        if let Err(error) = recompute_thread_summary(&tx, peer) {
            warn_store("insert_outgoing_kind thread summary", &error);
            return;
        }
        if let Err(error) = tx.commit() {
            warn_store("insert_outgoing_kind commit", &error);
        }
    }

    pub fn mark_delivery(&self, id: &str, delivery: Delivery) {
        if let Err(error) = self.conn.execute(
            "UPDATE messages SET delivery = ? WHERE id = ?",
            params![delivery.wire(), id],
        ) {
            warn_store("mark_delivery", &error);
        }
    }

    pub fn mark_failed_if_pending(&self, id: &str) -> bool {
        match self.conn.execute(
            "UPDATE messages SET delivery = 'failed' WHERE id = ? AND delivery = 'pending'",
            [id],
        ) {
            Ok(changed) => changed > 0,
            Err(error) => {
                warn_store("mark_failed_if_pending", &error);
                false
            }
        }
    }

    pub fn fail_stale_pending(&self, older_than_ms: i64) -> usize {
        match self.conn.execute(
            "UPDATE messages SET delivery = 'failed' WHERE delivery = 'pending' AND sent_at < ?",
            [older_than_ms],
        ) {
            Ok(changed) => changed,
            Err(error) => {
                warn_store("fail_stale_pending", &error);
                0
            }
        }
    }

    /// Reuse the original id so a retry cannot duplicate a message the server
    /// did receive but whose echo was lost.
    pub fn retry_message(&self, id: &str) -> Option<(String, String, DateTime<Utc>)> {
        let row = match self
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
        {
            Ok(row) => row?,
            Err(error) => {
                warn_store("retry_message query", &error);
                return None;
            }
        };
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
        let mut stmt = match self.conn.prepare(
            "SELECT id FROM messages
             WHERE sender_id = ? AND sent_at >= ? AND delivery = 'sent'",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("fail_unconfirmed_outgoing prepare", &error);
                return 0;
            }
        };
        let rows = match stmt.query_map(params![me, since_ms], |row| row.get::<_, String>(0)) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("fail_unconfirmed_outgoing query", &error);
                return 0;
            }
        };
        let mut unconfirmed = Vec::new();
        for row in rows {
            match row {
                Ok(id) if !confirmed.contains(&id) => unconfirmed.push(id),
                Ok(_) => {}
                Err(error) => warn_store("fail_unconfirmed_outgoing row", &error),
            }
        }
        drop(stmt);
        if unconfirmed.is_empty() {
            return 0;
        }
        let tx = match self.conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                warn_store("fail_unconfirmed_outgoing begin", &error);
                return 0;
            }
        };
        let mut update = match tx
            .prepare("UPDATE messages SET delivery = 'failed' WHERE id = ? AND delivery = 'sent'")
        {
            Ok(update) => update,
            Err(error) => {
                warn_store("fail_unconfirmed_outgoing prepare update", &error);
                return 0;
            }
        };
        let mut changed = 0;
        for id in &unconfirmed {
            match update.execute([id]) {
                Ok(count) => changed += count,
                Err(error) => {
                    warn_store("fail_unconfirmed_outgoing execute", &error);
                    return 0;
                }
            }
        }
        drop(update);
        if let Err(error) = tx.commit() {
            warn_store("fail_unconfirmed_outgoing commit", &error);
            return 0;
        }
        changed
    }

    pub fn messages_between(&self, peer: &str, limit: u32) -> Vec<StoredMessage> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, sender_id, kind, body, sent_at, read_at, delivery FROM (
                SELECT id, sender_id, kind, body, sent_at, read_at, delivery
                FROM messages WHERE peer_id = ? ORDER BY sent_at DESC LIMIT ?
             ) ORDER BY sent_at ASC",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("messages_between prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map(params![peer, limit], |row| {
            Ok(StoredMessage {
                id: row.get(0)?,
                sender_id: row.get(1)?,
                kind: row.get(2)?,
                body: row.get(3)?,
                sent_at: from_millis(row.get(4)?).unwrap_or_else(Utc::now),
                read_at: row.get::<_, Option<i64>>(5)?.and_then(from_millis),
                delivery: Delivery::from_wire(&row.get::<_, String>(6)?),
            })
        }) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("messages_between query", &error);
                return Vec::new();
            }
        };
        let mut messages = Vec::new();
        for row in rows {
            match row {
                Ok(message) => messages.push(message),
                Err(error) => warn_store("messages_between row", &error),
            }
        }
        messages
    }

    /// Saved composer drafts by peer id (non-empty text only).
    pub fn drafts(&self) -> HashMap<String, String> {
        let mut stmt = match self
            .conn
            .prepare("SELECT peer_id, body FROM drafts ORDER BY peer_id")
        {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("drafts prepare", &error);
                return HashMap::new();
            }
        };
        let rows = match stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?))) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("drafts query", &error);
                return HashMap::new();
            }
        };
        let mut drafts = HashMap::new();
        for row in rows {
            match row {
                Ok((peer, body)) => {
                    drafts.insert(peer, body);
                }
                Err(error) => warn_store("drafts row", &error),
            }
        }
        drafts
    }

    pub fn set_draft(&self, peer_id: &str, text: &str) {
        if text.is_empty() {
            if let Err(error) = self
                .conn
                .execute("DELETE FROM drafts WHERE peer_id = ?", [peer_id])
            {
                warn_store("set_draft delete", &error);
            }
            return;
        }
        let now = Utc::now().timestamp_millis();
        if let Err(error) = self.conn.execute(
            "INSERT INTO drafts(peer_id, body, updated_at) VALUES(?, ?, ?)
             ON CONFLICT(peer_id) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at",
            params![peer_id, text, now],
        ) {
            warn_store("set_draft upsert", &error);
        }
    }

    pub fn world_favorite(&self, id: &str) -> bool {
        match self
            .conn
            .query_row("SELECT 1 FROM world_favorites WHERE id = ?", [id], |_| {
                Ok(())
            }) {
            Ok(()) => true,
            Err(rusqlite::Error::QueryReturnedNoRows) => false,
            Err(error) => {
                warn_store("world_favorite query", &error);
                false
            }
        }
    }

    pub fn set_world_favorite(&self, record: &Record, favorite: bool) {
        if !favorite {
            if let Err(error) = self
                .conn
                .execute("DELETE FROM world_favorites WHERE id = ?", [&record.id])
            {
                warn_store("set_world_favorite delete", &error);
            }
            return;
        }
        let json = match serde_json::to_string(record) {
            Ok(json) => json,
            Err(error) => {
                tracing::warn!(%error, "could not serialize favorite world");
                return;
            }
        };
        let now = Utc::now().timestamp_millis();
        if let Err(error) = self.conn.execute(
            "INSERT INTO world_favorites(id, json, added_at) VALUES(?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json, added_at = excluded.added_at",
            params![record.id, json, now],
        ) {
            warn_store("set_world_favorite upsert", &error);
        }
    }

    pub fn world_favorites(&self) -> Vec<Record> {
        self.stored_worlds(
            "SELECT json FROM world_favorites ORDER BY added_at DESC, id",
            "world_favorites",
        )
    }

    /// Records a viewed world and keeps only the newest [`WORLD_RECENTS_LIMIT`]
    /// entries.
    pub fn record_world_recent(&self, record: &Record) {
        let json = match serde_json::to_string(record) {
            Ok(json) => json,
            Err(error) => {
                tracing::warn!(%error, "could not serialize recent world");
                return;
            }
        };
        let now = Utc::now().timestamp_millis();
        let result = self
            .conn
            .execute(
                "INSERT INTO world_recents(id, json, viewed_at) VALUES(?, ?, ?)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, viewed_at = excluded.viewed_at",
                params![record.id, json, now],
            )
            .and_then(|_| {
                self.conn.execute(
                    "DELETE FROM world_recents WHERE id NOT IN (
                         SELECT id FROM world_recents ORDER BY viewed_at DESC LIMIT ?1
                     )",
                    [WORLD_RECENTS_LIMIT],
                )
            });
        if let Err(error) = result {
            warn_store("record_world_recent", &error);
        }
    }

    pub fn world_recents(&self) -> Vec<Record> {
        self.stored_worlds(
            "SELECT json FROM world_recents ORDER BY viewed_at DESC, id",
            "world_recents",
        )
    }

    fn stored_worlds(&self, sql: &str, operation: &str) -> Vec<Record> {
        let mut stmt = match self.conn.prepare(sql) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store(&format!("{operation} prepare"), &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store(&format!("{operation} query"), &error);
                return Vec::new();
            }
        };
        let mut records = Vec::new();
        for row in rows {
            let json = match row {
                Ok(json) => json,
                Err(error) => {
                    warn_store(&format!("{operation} row"), &error);
                    continue;
                }
            };
            match serde_json::from_str::<Record>(&json) {
                Ok(record) => records.push(record),
                Err(error) => {
                    tracing::warn!(%error, operation, "could not parse stored world");
                }
            }
        }
        records
    }

    /// Text messages whose cached body contains `query`, newest first. Used
    /// by the conversation list search so old messages are searchable too.
    pub fn search_messages(&self, query: &str, limit: u32) -> Vec<MessageSearchRow> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let pattern = format!("%{}%", escape_like(query));
        let mut stmt = match self.conn.prepare(
            "SELECT peer_id, body, sent_at FROM messages
             WHERE kind = 'Text' AND lower(body) LIKE lower(?1) ESCAPE '\\'
             ORDER BY sent_at DESC LIMIT ?2",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("search_messages prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map(params![pattern, limit], |row| {
            Ok(MessageSearchRow {
                peer_id: row.get(0)?,
                body: row.get(1)?,
                sent_at: from_millis(row.get(2)?).unwrap_or_else(Utc::now),
            })
        }) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("search_messages query", &error);
                return Vec::new();
            }
        };
        let mut hits = Vec::new();
        for row in rows {
            match row {
                Ok(hit) => hits.push(hit),
                Err(error) => warn_store("search_messages row", &error),
            }
        }
        hits
    }

    pub fn mark_read(&self, ids: &[String]) {
        let tx = match self.conn.unchecked_transaction() {
            Ok(tx) => tx,
            Err(error) => {
                warn_store("mark_read begin", &error);
                return;
            }
        };
        let mut stmt =
            match tx.prepare("UPDATE messages SET read_at = ? WHERE id = ? AND read_at IS NULL") {
                Ok(stmt) => stmt,
                Err(error) => {
                    warn_store("mark_read prepare", &error);
                    return;
                }
            };
        let now = Utc::now().timestamp_millis();
        for id in ids {
            if let Err(error) = stmt.execute(params![now, id]) {
                warn_store("mark_read execute", &error);
            }
        }
        drop(stmt);
        if let Err(error) = tx.commit() {
            warn_store("mark_read commit", &error);
        }
    }

    pub fn unread_ids_from(&self, peer: &str, me: &str) -> Vec<String> {
        let mut stmt = match self.conn.prepare(
            "SELECT id FROM messages WHERE peer_id = ? AND sender_id <> ? AND read_at IS NULL",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("unread_ids_from prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map(params![peer, me], |row| row.get::<_, String>(0)) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("unread_ids_from query", &error);
                return Vec::new();
            }
        };
        let mut ids = Vec::new();
        for row in rows {
            match row {
                Ok(id) => ids.push(id),
                Err(error) => warn_store("unread_ids_from row", &error),
            }
        }
        ids
    }

    pub fn threads(&self, me: &str) -> Vec<ThreadRow> {
        let mut stmt = match self.conn.prepare(
            "SELECT s.peer_id, s.last_body, s.last_kind, s.last_sender, s.last_at,
                (SELECT COUNT(*) FROM messages u
                 WHERE u.peer_id = s.peer_id AND u.read_at IS NULL AND u.sender_id <> ?1) AS unread
             FROM thread_summary s
             ORDER BY s.last_at DESC, s.peer_id",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("threads prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map([me], |row| {
            Ok(ThreadRow {
                peer_id: row.get(0)?,
                last_body: row.get(1)?,
                last_kind: row.get(2)?,
                last_sender: row.get(3)?,
                last_at: from_millis(row.get(4)?).unwrap_or_else(Utc::now),
                unread: row.get::<_, i64>(5).unwrap_or(0) as u32,
            })
        }) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("threads query", &error);
                return Vec::new();
            }
        };
        let mut threads = Vec::new();
        for row in rows {
            match row {
                Ok(thread) => threads.push(thread),
                Err(error) => warn_store("threads row", &error),
            }
        }
        threads
    }

    pub fn message_count(&self) -> u64 {
        match self
            .conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| {
                row.get::<_, i64>(0)
            }) {
            Ok(count) => count as u64,
            Err(error) => {
                warn_store("message_count", &error);
                0
            }
        }
    }

    // Convenience wrapper around `log_event_row` used by the store tests; production flows call the localized/row variants.
    #[allow(dead_code)]
    pub fn log_event(
        &self,
        kind: &str,
        user_id: Option<&str>,
        detail: &str,
        i18n_key: Option<&str>,
        i18n_args: Option<&str>,
    ) {
        let _ = self.log_event_row(kind, user_id, detail, i18n_key, i18n_args);
    }

    /// Inserts one event and returns the stored row so the UI can update its
    /// in-memory feed without querying SQLite again.
    pub fn log_event_row(
        &self,
        kind: &str,
        user_id: Option<&str>,
        detail: &str,
        i18n_key: Option<&str>,
        i18n_args: Option<&str>,
    ) -> Option<EventRow> {
        let at = Utc::now();
        let at_ms = at.timestamp_millis();
        if let Err(error) = self.conn.execute(
            "INSERT INTO events(at, kind, user_id, detail, i18n_key, i18n_args)
             VALUES(?, ?, ?, ?, ?, ?)",
            params![at_ms, kind, user_id, detail, i18n_key, i18n_args],
        ) {
            warn_store("log_event_row", &error);
            return None;
        }
        let id = self.conn.last_insert_rowid();
        self.after_event_write();
        Some(EventRow {
            id,
            at: from_millis(at_ms).unwrap_or(at),
            kind: kind.to_string(),
            user_id: user_id.map(str::to_string),
            detail: detail.to_string(),
            i18n_key: i18n_key.map(str::to_string),
            i18n_args: i18n_args.map(str::to_string),
        })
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
        if let Err(error) = self.conn.execute(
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
        ) {
            warn_store("log_event_at_localized", &error);
            return;
        }
        self.after_event_write();
    }

    fn after_event_write(&self) {
        let count = self.events_written.fetch_add(1, Ordering::Relaxed) + 1;
        if count % EVENTS_PRUNE_INTERVAL == 0 {
            prune_events(&self.conn, EVENTS_RETENTION);
        }
    }

    pub fn events(&self, limit: u32) -> Vec<EventRow> {
        let mut stmt = match self.conn.prepare(
            "SELECT id, at, kind, user_id, detail, i18n_key, i18n_args
             FROM events ORDER BY at DESC, id DESC LIMIT ?",
        ) {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("events prepare", &error);
                return Vec::new();
            }
        };
        let rows = match stmt.query_map([limit], |row| {
            Ok(EventRow {
                id: row.get(0)?,
                at: from_millis(row.get(1)?).unwrap_or_else(Utc::now),
                kind: row.get(2)?,
                user_id: row.get(3)?,
                detail: row.get(4)?,
                i18n_key: row.get(5)?,
                i18n_args: row.get(6)?,
            })
        }) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("events query", &error);
                return Vec::new();
            }
        };
        let mut events = Vec::new();
        for row in rows {
            match row {
                Ok(event) => events.push(event),
                Err(error) => warn_store("events row", &error),
            }
        }
        events
    }

    /// Returns whether a stored event with this localization key already has
    /// the given argument value. Used to keep one-time session activity
    /// entries idempotent across app restarts.
    pub fn has_event_i18n_arg(&self, i18n_key: &str, arg: &str, value: &str) -> bool {
        let mut stmt = match self
            .conn
            .prepare("SELECT i18n_args FROM events WHERE i18n_key = ?")
        {
            Ok(stmt) => stmt,
            Err(error) => {
                warn_store("has_event_i18n_arg prepare", &error);
                return false;
            }
        };
        let rows = match stmt.query_map([i18n_key], |row| row.get::<_, Option<String>>(0)) {
            Ok(rows) => rows,
            Err(error) => {
                warn_store("has_event_i18n_arg query", &error);
                return false;
            }
        };
        for row in rows {
            let Some(args) = row.ok().flatten() else {
                continue;
            };
            let Some(parsed) = serde_json::from_str::<serde_json::Value>(&args).ok() else {
                continue;
            };
            if parsed.get(arg).and_then(|value| value.as_str()) == Some(value) {
                return true;
            }
        }
        false
    }

    pub fn cached_avatar(&self, user_id: &str, url: &str) -> Option<(String, Vec<u8>)> {
        match self
            .conn
            .query_row(
                "SELECT format, bytes FROM avatars WHERE user_id = ? AND url = ?",
                params![user_id, url],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
        {
            Ok(row) => row,
            Err(error) => {
                warn_store("cached_avatar query", &error);
                None
            }
        }
    }

    pub fn cached_image(&self, url: &str) -> Option<(String, Vec<u8>)> {
        match self
            .conn
            .query_row(
                "SELECT format, bytes FROM images WHERE url = ?",
                [url],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
        {
            Ok(row) => row,
            Err(error) => {
                warn_store("cached_image query", &error);
                None
            }
        }
    }

    pub fn save_image(&self, url: &str, format: &str, bytes: &[u8]) {
        if let Err(error) = self.conn.execute(
            "INSERT OR REPLACE INTO images(url, format, bytes) VALUES(?, ?, ?)",
            params![url, format, bytes],
        ) {
            warn_store("save_image", &error);
        }
        trim_media_table(
            &self.conn,
            "images",
            STORE_IMAGE_MAX_ROWS,
            STORE_IMAGE_MAX_BYTES,
        );
    }

    pub fn save_avatar(&self, user_id: &str, url: &str, format: &str, bytes: &[u8]) {
        if let Err(error) = self.conn.execute(
            "INSERT OR REPLACE INTO avatars(user_id, url, format, bytes) VALUES(?, ?, ?, ?)",
            params![user_id, url, format, bytes],
        ) {
            warn_store("save_avatar", &error);
        }
        trim_media_table(
            &self.conn,
            "avatars",
            STORE_AVATAR_MAX_ROWS,
            STORE_AVATAR_MAX_BYTES,
        );
    }

    pub fn clear_history(&self) -> rusqlite::Result<()> {
        let tx = self
            .conn
            .unchecked_transaction()
            .inspect_err(|error| warn_store("clear_history begin", error))?;
        for table in ["messages", "thread_summary", "events"] {
            tx.execute(&format!("DELETE FROM {table}"), [])
                .inspect_err(|error| warn_store("clear_history delete", error))?;
        }
        tx.commit()
            .inspect_err(|error| warn_store("clear_history commit", error))?;
        Ok(())
    }
}

fn is_corrupt_error(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(code.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn recompute_thread_summary(conn: &Connection, peer_id: &str) -> rusqlite::Result<()> {
    let latest: Option<(String, String, String, i64)> = conn
        .query_row(
            "SELECT body, kind, sender_id, sent_at FROM messages
             WHERE peer_id = ? ORDER BY sent_at DESC, rowid DESC LIMIT 1",
            [peer_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?;
    match latest {
        Some((body, kind, sender_id, sent_at)) => {
            conn.execute(
                "INSERT INTO thread_summary(peer_id, last_body, last_kind, last_sender, last_at)
                 VALUES(?, ?, ?, ?, ?)
                 ON CONFLICT(peer_id) DO UPDATE SET
                    last_body = excluded.last_body,
                    last_kind = excluded.last_kind,
                    last_sender = excluded.last_sender,
                    last_at = excluded.last_at",
                params![peer_id, body, kind, sender_id, sent_at],
            )?;
        }
        None => {
            conn.execute("DELETE FROM thread_summary WHERE peer_id = ?", [peer_id])?;
        }
    }
    Ok(())
}

fn trim_media_table(conn: &Connection, table: &'static str, max_rows: i64, max_bytes: i64) {
    match trim_media_table_inner(conn, table, max_rows, max_bytes) {
        Ok(()) => {}
        Err(error) => warn_store("trim_media_table", &error),
    }
}

fn trim_media_table_inner(
    conn: &Connection,
    table: &'static str,
    max_rows: i64,
    max_bytes: i64,
) -> rusqlite::Result<()> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(());
    }
    let cutoff = {
        let mut stmt = conn.prepare(&format!(
            "SELECT rowid, length(bytes) FROM {table} ORDER BY rowid DESC"
        ))?;
        let mut rows =
            stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
        let mut kept_rows = 0i64;
        let mut kept_bytes = 0i64;
        let mut cutoff = None;
        for row in rows.by_ref() {
            let (rowid, bytes) = row?;
            if kept_rows + 1 > max_rows || kept_bytes.saturating_add(bytes) > max_bytes {
                cutoff = Some(rowid);
                break;
            }
            kept_rows += 1;
            kept_bytes += bytes;
        }
        cutoff
    };
    if let Some(cutoff) = cutoff {
        let tx = conn.unchecked_transaction()?;
        tx.execute(&format!("DELETE FROM {table} WHERE rowid <= ?1"), [cutoff])?;
        tx.commit()?;
    }
    Ok(())
}

fn prune_events(conn: &Connection, retention: i64) {
    if let Err(error) = conn.execute(
        "DELETE FROM events WHERE id NOT IN (
            SELECT id FROM events ORDER BY at DESC, id DESC LIMIT ?
         )",
        [retention],
    ) {
        warn_store("prune_events", &error);
    }
}

pub(crate) fn wire_kind(kind: &MessageType) -> &'static str {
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

pub(crate) fn select_data_base(
    xdg: Option<PathBuf>,
    home: Option<PathBuf>,
    platform_fallback: Option<PathBuf>,
) -> PathBuf {
    if let Some(xdg) = xdg.filter(|path| path.is_absolute()) {
        return xdg;
    }
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        return home.join(".local/share");
    }
    if let Some(fallback) = platform_fallback.filter(|path| path.is_absolute()) {
        return fallback;
    }
    PathBuf::from(".")
}

pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("RESONITEX_DATA_DIR").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let xdg = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(windows)]
    let platform_fallback = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|path| path.join(".local/share"))
        });
    #[cfg(not(windows))]
    let platform_fallback = None;
    select_data_base(xdg, home, platform_fallback).join("resonitex")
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
        store
            .set_meta_fields("U-peer", Some("met in a world"), Some(&tags), Some(true))
            .unwrap();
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

#[cfg(test)]
mod store_robustness_tests {
    use super::*;

    fn temp_db(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "resonitex-store-test-{}-{name}-{}.db",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(&path, suffix));
        }
        path
    }

    fn backup_files(path: &Path) -> Vec<PathBuf> {
        let Some(parent) = path.parent() else {
            return Vec::new();
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Vec::new();
        };
        let prefix = format!("{name}.corrupt-");
        let Ok(entries) = std::fs::read_dir(parent) else {
            return Vec::new();
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|file| file.starts_with(&prefix))
            })
            .map(|entry| entry.path())
            .collect()
    }

    fn cleanup_db(path: &Path) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(path, suffix));
        }
        for backup in backup_files(path) {
            let _ = std::fs::remove_file(backup);
        }
    }

    #[test]
    fn corrupt_database_is_quarantined_and_recreated() {
        let path = temp_db("corrupt");
        let original = b"this file is definitely not a sqlite database".to_vec();
        std::fs::write(&path, &original).unwrap();

        let mut report = Store::open_recovering(&path);
        assert!(report.quarantined);
        let store = report.store.take().expect("fresh store");
        store.log_event("presence", None, "fresh", None, None);
        assert_eq!(store.events(10).len(), 1);
        assert!(path.exists());

        let backups = backup_files(&path);
        assert_eq!(backups.len(), 1, "expected one quarantined database file");
        assert_eq!(std::fs::read(&backups[0]).unwrap(), original);
        drop(store);
        assert!(Store::open(&path).is_ok());
        cleanup_db(&path);
    }

    #[test]
    fn non_corrupt_open_failure_is_not_quarantined() {
        let path = temp_db("directory");
        std::fs::create_dir_all(&path).unwrap();
        let report = Store::open_recovering(&path);
        assert!(!report.quarantined);
        assert!(report.store.is_none());
        assert!(path.is_dir());
        assert!(backup_files(&path).is_empty());
        let _ = std::fs::remove_dir_all(&path);
    }

    #[test]
    fn clear_history_removes_messages_events_and_threads() {
        let store = Store::in_memory().expect("in-memory store");
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "hello",
            "MSG-1",
            Utc::now(),
            Delivery::Sent,
        );
        store.log_event("presence", None, "event", None, None);
        assert_eq!(store.message_count(), 1);
        assert_eq!(store.threads("U-me").len(), 1);

        store.clear_history().unwrap();
        assert_eq!(store.message_count(), 0);
        assert!(store.threads("U-me").is_empty());
        assert!(store.events(10).is_empty());
    }

    #[test]
    fn unconfirmed_outgoing_only_fails_unconfirmed_recent_sent_rows() {
        let store = Store::in_memory().expect("in-memory store");
        let now = Utc::now();
        let since = (now - chrono::Duration::hours(1)).timestamp_millis();
        store.insert_outgoing("U-me", "U-peer", "confirmed", "MSG-c", now, Delivery::Sent);
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "unconfirmed",
            "MSG-u",
            now,
            Delivery::Sent,
        );
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "old",
            "MSG-old",
            now - chrono::Duration::hours(2),
            Delivery::Sent,
        );
        store.insert_outgoing("U-me", "U-peer", "failed", "MSG-f", now, Delivery::Failed);

        let confirmed: HashSet<String> = ["MSG-c".to_string()].into_iter().collect();
        let changed = store.fail_unconfirmed_outgoing("U-me", since, &confirmed);
        assert_eq!(changed, 1);

        let messages = store.messages_between("U-peer", 10);
        let delivery = |id: &str| {
            messages
                .iter()
                .find(|message| message.id == id)
                .expect("message")
                .delivery
        };
        assert_eq!(delivery("MSG-c"), Delivery::Sent);
        assert_eq!(delivery("MSG-u"), Delivery::Failed);
        assert_eq!(delivery("MSG-old"), Delivery::Sent);
        assert_eq!(delivery("MSG-f"), Delivery::Failed);
        assert_eq!(
            store.fail_unconfirmed_outgoing("U-me", since, &confirmed),
            0
        );
    }

    #[test]
    fn file_database_compaction_succeeds_after_clear() {
        let path = temp_db("compact");
        let mut report = Store::open_recovering(&path);
        let store = report.store.take().expect("file store");
        store.insert_outgoing(
            "U-me",
            "U-peer",
            "hello",
            "MSG-1",
            Utc::now(),
            Delivery::Sent,
        );
        store.log_event("presence", None, "event", None, None);
        store.clear_history().unwrap();
        assert_eq!(store.message_count(), 0);

        Store::compact_database(&path).unwrap();
        assert!(store.events(10).is_empty());
        drop(store);

        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.message_count(), 0);
        assert!(reopened.events(10).is_empty());
        drop(reopened);
        cleanup_db(&path);
    }

    #[test]
    fn events_are_pruned_to_a_bounded_newest_window() {
        let store = Store::in_memory().expect("in-memory store");
        let start = Utc::now() - chrono::Duration::hours(2);
        for index in 0..1200 {
            store.log_event_at_localized(
                "presence",
                None,
                &format!("event-{index}"),
                "event-online",
                "{}",
                start + chrono::Duration::seconds(index),
            );
        }
        let events = store.events(2000);
        assert!(events.len() <= 1064, "retention bounded: {}", events.len());
        assert!(events.len() >= 1000);
        assert_eq!(events.first().unwrap().detail, "event-1199");
        assert!(events.iter().all(|event| event.detail != "event-0"));
    }
}

#[cfg(test)]
mod thread_summary_tests {
    use super::*;
    use serde_json::json;

    fn temp_db(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "resonitex-thread-test-{}-{name}-{}.db",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(&path, suffix));
        }
        path
    }

    fn cleanup_db(path: &Path) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(path, suffix));
        }
    }

    fn message(
        id: &str,
        sender: &str,
        recipient: &str,
        body: &str,
        at: DateTime<Utc>,
        read: bool,
    ) -> Message {
        serde_json::from_value(json!({
            "id": id,
            "senderId": sender,
            "recipientId": recipient,
            "messageType": "Text",
            "content": body,
            "sendTime": at.to_rfc3339(),
            "lastUpdateTime": at.to_rfc3339(),
            "readTime": read.then(|| at.to_rfc3339()),
        }))
        .expect("test message")
    }

    #[test]
    fn message_search_finds_old_messages_and_escapes_wildcards() {
        let store = Store::in_memory().expect("in-memory store");
        let base = Utc::now() - chrono::Duration::minutes(10);
        store.upsert_messages(
            "U-me",
            &[
                message(
                    "M1",
                    "U-peer",
                    "U-me",
                    "the OLD Lamp is hidden here",
                    base,
                    true,
                ),
                message(
                    "M2",
                    "U-me",
                    "U-peer",
                    "newest message",
                    base + chrono::Duration::minutes(5),
                    true,
                ),
                message("M3", "U-other", "U-me", "100% pure <b>lamp</b>", base, true),
            ],
        );
        let hits = store.search_messages("lamp", 20);
        assert_eq!(hits.len(), 2);
        assert!(
            hits.iter()
                .any(|hit| hit.peer_id == "U-peer" && hit.body.contains("OLD Lamp"))
        );
        assert!(hits.iter().any(|hit| hit.peer_id == "U-other"));
        // Newest match first across conversations.
        assert_eq!(hits[0].peer_id, "U-peer");
        assert!(
            store
                .search_messages("100%", 20)
                .iter()
                .any(|hit| hit.peer_id == "U-other")
        );
        // Wildcards match only literally.
        assert!(store.search_messages("m_lamp", 20).is_empty());
        assert_eq!(store.search_messages("%", 20).len(), 1);
        assert!(store.search_messages("not-there", 20).is_empty());
    }

    #[test]
    fn thread_summary_tracks_newer_older_and_updated_messages() {
        let store = Store::in_memory().expect("in-memory store");
        let base = Utc::now() - chrono::Duration::minutes(10);
        let minute = chrono::Duration::minutes(1);

        store.upsert_messages(
            "U-me",
            &[
                message("M1", "U-peer", "U-me", "first", base, true),
                message("M2", "U-me", "U-peer", "second", base + minute, true),
            ],
        );
        let threads = store.threads("U-me");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].last_body, "second");
        assert_eq!(threads[0].last_sender, "U-me");
        assert_eq!(threads[0].unread, 0);

        // An older message arriving later updates unread but not the preview.
        store.upsert_messages(
            "U-me",
            &[message(
                "M0",
                "U-peer",
                "U-me",
                "older",
                base - minute,
                false,
            )],
        );
        let threads = store.threads("U-me");
        assert_eq!(threads[0].last_body, "second");
        assert_eq!(threads[0].unread, 1);

        // Updating an existing message to a newer timestamp moves the preview.
        store.upsert_messages(
            "U-me",
            &[message(
                "M0",
                "U-peer",
                "U-me",
                "resurfaced",
                base + minute + minute,
                true,
            )],
        );
        let threads = store.threads("U-me");
        assert_eq!(threads[0].last_body, "resurfaced");
        assert_eq!(threads[0].last_sender, "U-peer");
        assert_eq!(
            threads[0].last_at.timestamp_millis(),
            (base + minute + minute).timestamp_millis()
        );
        assert_eq!(threads[0].unread, 0);
    }

    #[test]
    fn insert_outgoing_kind_updates_thread_summary() {
        let store = Store::in_memory().expect("in-memory store");
        let now = Utc::now();
        store.insert_outgoing_kind(
            "U-me",
            "U-peer",
            "hello",
            "MSG-1",
            now,
            Delivery::Pending,
            "Sound",
        );
        let threads = store.threads("U-me");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].last_body, "hello");
        assert_eq!(threads[0].last_kind, "Sound");
        assert_eq!(threads[0].last_sender, "U-me");
        assert_eq!(threads[0].unread, 0);

        store.insert_outgoing_kind(
            "U-me",
            "U-peer",
            "later",
            "MSG-2",
            now + chrono::Duration::seconds(5),
            Delivery::Sent,
            "Text",
        );
        assert_eq!(store.threads("U-me")[0].last_body, "later");
    }

    #[test]
    fn marking_read_updates_thread_unread_live() {
        let store = Store::in_memory().expect("in-memory store");
        let now = Utc::now();
        store.upsert_messages(
            "U-me",
            &[
                message("M1", "U-peer", "U-me", "hey", now, false),
                message(
                    "M2",
                    "U-peer",
                    "U-me",
                    "again",
                    now + chrono::Duration::seconds(1),
                    false,
                ),
            ],
        );
        assert_eq!(store.threads("U-me")[0].unread, 2);
        let ids = store.unread_ids_from("U-peer", "U-me");
        assert_eq!(ids, vec!["M1".to_string(), "M2".to_string()]);
        store.mark_read(&ids);
        assert_eq!(store.threads("U-me")[0].unread, 0);
    }

    #[test]
    fn legacy_schema_migrates_delivery_and_thread_summary() {
        let path = temp_db("legacy");
        {
            let conn = Connection::open(&path).expect("old database");
            conn.execute_batch(
                "CREATE TABLE messages (
                    id TEXT PRIMARY KEY,
                    peer_id TEXT NOT NULL,
                    sender_id TEXT NOT NULL,
                    recipient_id TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    body TEXT NOT NULL,
                    sent_at INTEGER NOT NULL,
                    read_at INTEGER,
                    inserted_at INTEGER NOT NULL
                );
                INSERT INTO messages(id, peer_id, sender_id, recipient_id, kind, body, sent_at, read_at, inserted_at)
                VALUES('M-old', 'U-peer', 'U-peer', 'U-me', 'Text', 'legacy message',
                       1700000000000, NULL, 1700000000000);",
            )
            .expect("old schema");
        }

        let store = Store::open(&path).expect("migrated store");
        let page = store.messages_between("U-peer", 10);
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].delivery, Delivery::Sent);
        let threads = store.threads("U-me");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].last_body, "legacy message");
        assert_eq!(threads[0].last_kind, "Text");
        assert_eq!(threads[0].last_sender, "U-peer");
        assert_eq!(threads[0].unread, 1);
        {
            let conn = Connection::open(&path).expect("version check");
            let version: i64 = conn
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION);
        }
        drop(store);

        let reopened = Store::open(&path).expect("reopened store");
        assert_eq!(reopened.threads("U-me")[0].last_body, "legacy message");
        drop(reopened);
        cleanup_db(&path);
    }

    #[test]
    fn thread_summary_persists_across_reopen() {
        let path = temp_db("persist");
        {
            let store = Store::open(&path).expect("file store");
            store.insert_outgoing_kind(
                "U-me",
                "U-peer",
                "saved",
                "M1",
                Utc::now(),
                Delivery::Pending,
                "Text",
            );
        }
        let store = Store::open(&path).expect("reopened store");
        let threads = store.threads("U-me");
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].last_body, "saved");
        assert_eq!(
            store.messages_between("U-peer", 10)[0].delivery,
            Delivery::Pending
        );
        drop(store);
        cleanup_db(&path);
    }

    #[test]
    fn data_base_prefers_absolute_xdg_then_home_then_fallback() {
        let root = std::env::temp_dir().join("resonitex-store-data-base");
        let xdg = root.join("xdg");
        let home = root.join("home");
        let fallback = root.join("fallback");

        assert_eq!(
            select_data_base(
                Some(xdg.clone()),
                Some(home.clone()),
                Some(fallback.clone())
            ),
            xdg
        );
        assert_eq!(
            select_data_base(None, Some(home.clone()), Some(fallback.clone())),
            home.join(".local/share")
        );
        assert_eq!(
            select_data_base(None, None, Some(fallback.clone())),
            fallback
        );
        assert_eq!(select_data_base(None, None, None), PathBuf::from("."));
        assert_eq!(
            select_data_base(
                Some(PathBuf::from("")),
                Some(PathBuf::from("relative")),
                Some(PathBuf::from("fallback"))
            ),
            PathBuf::from(".")
        );
        assert_eq!(
            select_data_base(Some(PathBuf::from("xdg")), Some(home.clone()), None),
            home.join(".local/share")
        );
        assert_eq!(
            select_data_base(None, Some(PathBuf::from("home")), Some(fallback.clone())),
            fallback
        );
    }
}

#[cfg(test)]
mod media_cache_tests {
    use super::*;

    fn temp_db(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "resonitex-media-test-{}-{name}-{}.db",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(&path, suffix));
        }
        path
    }

    fn cleanup_db(path: &Path) {
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let _ = std::fs::remove_file(with_suffix(path, suffix));
        }
    }

    fn insert_image(conn: &Connection, url: &str, bytes: &[u8]) {
        conn.execute(
            "INSERT INTO images(url, format, bytes) VALUES(?, 'png', ?)",
            params![url, bytes],
        )
        .unwrap();
    }

    fn image_urls(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT url FROM images ORDER BY rowid DESC")
            .unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    #[test]
    fn trim_enforces_row_and_byte_limits() {
        let store = Store::in_memory().expect("in-memory store");
        for index in 0..5 {
            insert_image(&store.conn, &format!("img-{index}"), b"x");
        }
        trim_media_table(&store.conn, "images", 3, 1024);
        assert_eq!(
            image_urls(&store.conn),
            vec![
                "img-4".to_string(),
                "img-3".to_string(),
                "img-2".to_string()
            ]
        );

        store.conn.execute("DELETE FROM images", []).unwrap();
        for index in 0..3 {
            insert_image(&store.conn, &format!("img-{index}"), &[0u8; 10]);
        }
        trim_media_table(&store.conn, "images", 10, 25);
        assert_eq!(
            image_urls(&store.conn),
            vec!["img-2".to_string(), "img-1".to_string()]
        );
    }

    #[test]
    fn replace_refreshes_media_recency() {
        let store = Store::in_memory().expect("in-memory store");
        store.save_image("img-a", "png", b"old-a");
        store.save_image("img-b", "png", b"old-b");
        let rowid = |url: &str| -> i64 {
            store
                .conn
                .query_row("SELECT rowid FROM images WHERE url = ?", [url], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        assert!(rowid("img-b") > rowid("img-a"));

        store.save_image("img-a", "webp", b"new-a");
        assert!(rowid("img-a") > rowid("img-b"));
        assert_eq!(
            store.cached_image("img-a"),
            Some(("webp".to_string(), b"new-a".to_vec()))
        );
        assert_eq!(
            store
                .conn
                .query_row("SELECT COUNT(*) FROM images", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            2
        );
        trim_media_table(&store.conn, "images", 1, 1024);
        assert_eq!(image_urls(&store.conn), vec!["img-a".to_string()]);

        store.save_avatar("U-1", "avatar-a", "png", b"old-1");
        store.save_avatar("U-2", "avatar-b", "png", b"old-2");
        let avatar_rowid = |user_id: &str| -> i64 {
            store
                .conn
                .query_row(
                    "SELECT rowid FROM avatars WHERE user_id = ?",
                    [user_id],
                    |row| row.get(0),
                )
                .unwrap()
        };
        assert!(avatar_rowid("U-2") > avatar_rowid("U-1"));

        store.save_avatar("U-1", "avatar-a2", "webp", b"new-1");
        assert!(avatar_rowid("U-1") > avatar_rowid("U-2"));
        assert_eq!(store.cached_avatar("U-1", "avatar-a"), None);
        assert_eq!(
            store.cached_avatar("U-1", "avatar-a2"),
            Some(("webp".to_string(), b"new-1".to_vec()))
        );
        assert_eq!(
            store
                .conn
                .query_row("SELECT COUNT(*) FROM avatars", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }

    #[test]
    fn legacy_media_is_trimmed_during_init() {
        let path = temp_db("legacy-trim");
        {
            let conn = Connection::open(&path).expect("legacy database");
            conn.execute_batch(
                "CREATE TABLE images (
                    url TEXT PRIMARY KEY,
                    format TEXT NOT NULL,
                    bytes BLOB NOT NULL
                );
                CREATE TABLE avatars (
                    user_id TEXT PRIMARY KEY,
                    url TEXT NOT NULL,
                    format TEXT NOT NULL,
                    bytes BLOB NOT NULL
                );",
            )
            .unwrap();
            let tx = conn.unchecked_transaction().unwrap();
            for index in 0..(STORE_IMAGE_MAX_ROWS + 6) {
                tx.execute(
                    "INSERT INTO images(url, format, bytes) VALUES(?, 'png', ?)",
                    params![format!("img-{index}"), [1u8]],
                )
                .unwrap();
            }
            for index in 0..(STORE_AVATAR_MAX_ROWS + 6) {
                tx.execute(
                    "INSERT INTO avatars(user_id, url, format, bytes) VALUES(?, ?, 'png', ?)",
                    params![format!("U-{index}"), format!("avatar-{index}"), [1u8]],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }

        let store = Store::open(&path).expect("opened store");
        let newest_image = format!("img-{}", STORE_IMAGE_MAX_ROWS + 5);
        assert!(store.cached_image(&newest_image).is_some());
        assert!(store.cached_image("img-0").is_none());
        let image_count: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM images", [], |row| row.get(0))
            .unwrap();
        assert_eq!(image_count, STORE_IMAGE_MAX_ROWS);

        let newest_avatar = format!("U-{}", STORE_AVATAR_MAX_ROWS + 5);
        assert!(
            store
                .cached_avatar(
                    &newest_avatar,
                    &format!("avatar-{}", STORE_AVATAR_MAX_ROWS + 5)
                )
                .is_some()
        );
        assert!(store.cached_avatar("U-0", "avatar-0").is_none());
        let avatar_count: i64 = store
            .conn
            .query_row("SELECT COUNT(*) FROM avatars", [], |row| row.get(0))
            .unwrap();
        assert_eq!(avatar_count, STORE_AVATAR_MAX_ROWS);
        drop(store);
        cleanup_db(&path);
    }

    #[test]
    fn connections_use_bounded_page_cache_and_pragmas() {
        let path = temp_db("pragmas");
        let store = Store::open(&path).expect("file store");
        let check = |conn: &Connection| {
            let pragma_i64 = |name: &str| -> i64 {
                conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
                    .unwrap()
            };
            let pragma_text = |name: &str| -> String {
                conn.query_row(&format!("PRAGMA {name}"), [], |row| row.get(0))
                    .unwrap()
            };
            assert_eq!(pragma_i64("cache_size"), -1024);
            assert_eq!(pragma_i64("mmap_size"), 0);
            assert_eq!(pragma_i64("temp_store"), 1);
            assert_eq!(pragma_i64("synchronous"), 1);
            assert_eq!(pragma_i64("busy_timeout"), 5000);
            assert_eq!(pragma_text("journal_mode").to_ascii_lowercase(), "wal");
        };
        check(&store.conn);

        let background = Store::open_background(&path).expect("background connection");
        check(&background.conn);
        drop(background);
        drop(store);
        cleanup_db(&path);
    }
}

#[cfg(test)]
mod drafts_and_favorites_tests {
    use super::*;

    fn world(id: &str) -> Record {
        Record {
            id: id.to_string(),
            name: format!("World {id}"),
            record_type: Some("world".into()),
            ..Default::default()
        }
    }

    #[test]
    fn drafts_upsert_and_delete() {
        let store = Store::in_memory().expect("in-memory store");
        assert!(store.drafts().is_empty());
        store.set_draft("U-a", "first");
        store.set_draft("U-b", "second");
        assert_eq!(store.drafts().get("U-a").map(String::as_str), Some("first"));
        store.set_draft("U-a", "edited");
        assert_eq!(
            store.drafts().get("U-a").map(String::as_str),
            Some("edited")
        );
        store.set_draft("U-a", "");
        let drafts = store.drafts();
        assert!(!drafts.contains_key("U-a"));
        assert_eq!(drafts.get("U-b").map(String::as_str), Some("second"));
        store.set_draft("U-b", "");
        assert!(store.drafts().is_empty());
    }

    #[test]
    fn favorites_round_trip_and_toggle() {
        let store = Store::in_memory().expect("in-memory store");
        let record = world("R-1");
        assert!(!store.world_favorite("R-1"));
        store.set_world_favorite(&record, true);
        assert!(store.world_favorite("R-1"));
        let favorites = store.world_favorites();
        assert_eq!(favorites.len(), 1);
        assert_eq!(favorites[0].id, "R-1");
        assert_eq!(favorites[0].name, "World R-1");
        store.set_world_favorite(&record, false);
        assert!(!store.world_favorite("R-1"));
        assert!(store.world_favorites().is_empty());
    }

    #[test]
    fn recents_are_ordered_by_last_view_and_capped() {
        let store = Store::in_memory().expect("in-memory store");
        for index in 0..(WORLD_RECENTS_LIMIT + 5) {
            store.record_world_recent(&world(&format!("R-{index}")));
            // Keep timestamps distinct so the recency order is deterministic.
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let recents = store.world_recents();
        assert_eq!(recents.len() as i64, WORLD_RECENTS_LIMIT);
        assert_eq!(recents[0].id, format!("R-{}", WORLD_RECENTS_LIMIT + 4));
        assert!(recents.iter().all(|record| record.id != "R-0"));
        // Viewing an entry that fell out of the window re-adds it at the front.
        std::thread::sleep(std::time::Duration::from_millis(2));
        store.record_world_recent(&world("R-1"));
        assert_eq!(store.world_recents()[0].id, "R-1");
        assert_eq!(store.world_recents().len() as i64, WORLD_RECENTS_LIMIT);
    }
}
