use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rusqlite::{params, Connection};
use tally_core::ChatEvent;
use thiserror::Error;
use tracing::warn;

#[derive(Debug, Error)]
pub enum HistoryError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("failed to create history directory: {0}")]
    Io(#[from] std::io::Error),
    #[error("history lock poisoned")]
    Lock,
}

/// Persistent SQLite WAL store for chat events, donations, channel events, and moderation logs.
#[derive(Clone)]
pub struct HistoryStore {
    conn: Arc<Mutex<Connection>>,
}

impl HistoryStore {
    pub fn default_path_for_config(config_path: &Path) -> PathBuf {
        config_path.with_file_name("history.db")
    }

    pub fn open(db_path: &Path) -> Result<Self, HistoryError> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS chat_events (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT,
                 event_id TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 author_login TEXT,
                 hidden INTEGER NOT NULL DEFAULT 0,
                 created_at TEXT NOT NULL,
                 payload_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_chat_events_event_id ON chat_events(event_id);
             CREATE INDEX IF NOT EXISTS idx_chat_events_author ON chat_events(author_login);",
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn load_recent_sync(&self, limit: usize) -> Vec<ChatEvent> {
        let Ok(guard) = self.conn.lock() else {
            return Vec::new();
        };
        let mut stmt = match guard.prepare(
            "SELECT payload_json, hidden FROM (
                 SELECT seq, payload_json, hidden FROM chat_events
                 ORDER BY seq DESC LIMIT ?1
             ) ORDER BY seq ASC",
        ) {
            Ok(s) => s,
            Err(err) => {
                warn!("failed to prepare history query: {err}");
                return Vec::new();
            }
        };

        let rows = match stmt.query_map(params![limit as i64], |row| {
            let json: String = row.get(0)?;
            let hidden: i64 = row.get(1)?;
            Ok((json, hidden != 0))
        }) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };

        let mut events = Vec::new();
        for row in rows.flatten() {
            if let Ok(mut ev) = serde_json::from_str::<ChatEvent>(&row.0) {
                if row.1
                    && let ChatEvent::Message(ref mut msg) = ev
                {
                    msg.hidden = true;
                }
                events.push(ev);
            }
        }
        events
    }

    pub async fn insert(&self, event: ChatEvent) {
        let store = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let (event_id, kind, author_login, hidden, created_at) = match &event {
                ChatEvent::Message(m) => (
                    m.id.clone(),
                    "message",
                    Some(m.author.login.to_lowercase()),
                    i64::from(m.hidden),
                    m.timestamp.to_rfc3339(),
                ),
                ChatEvent::Donation(d) => (
                    d.id.clone(),
                    "donation",
                    Some(d.sender.to_lowercase()),
                    0,
                    d.timestamp.to_rfc3339(),
                ),
                ChatEvent::ChannelEvent(c) => (
                    c.id.clone(),
                    "channel_event",
                    Some(c.actor.to_lowercase()),
                    0,
                    c.timestamp.to_rfc3339(),
                ),
                ChatEvent::Moderation(m) => (
                    m.id.clone(),
                    "moderation",
                    m.target_user.as_ref().map(|u| u.to_lowercase()),
                    0,
                    m.timestamp.to_rfc3339(),
                ),
                ChatEvent::SystemNotice(s) => (
                    s.id.clone(),
                    "system_notice",
                    None,
                    0,
                    s.timestamp.to_rfc3339(),
                ),
                _ => return,
            };

            let Ok(payload) = serde_json::to_string(&event) else {
                return;
            };
            let Ok(guard) = store.conn.lock() else {
                return;
            };
            if let Err(err) = guard.execute(
                "INSERT INTO chat_events (event_id, kind, author_login, hidden, created_at, payload_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![event_id, kind, author_login, hidden, created_at, payload],
            ) {
                warn!("failed to persist chat event: {err}");
            }
        })
        .await;
    }

    pub async fn mark_deleted(&self, message_id: String) {
        let store = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(guard) = store.conn.lock() {
                let _ = guard.execute(
                    "UPDATE chat_events SET hidden = 1 WHERE event_id = ?1",
                    params![message_id],
                );
            }
        })
        .await;
    }

    pub async fn hide_by_user(&self, username: String) {
        let store = self.clone();
        let lower = username.to_lowercase();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(guard) = store.conn.lock() {
                let _ = guard.execute(
                    "UPDATE chat_events SET hidden = 1 WHERE kind = 'message' AND author_login = ?1",
                    params![lower],
                );
            }
        })
        .await;
    }

    pub async fn clear(&self) {
        let store = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(guard) = store.conn.lock() {
                let _ = guard.execute("DELETE FROM chat_events", []);
            }
        })
        .await;
    }

    pub async fn count(&self) -> usize {
        let store = self.clone();
        tokio::task::spawn_blocking(move || {
            let Ok(guard) = store.conn.lock() else {
                return 0usize;
            };
            guard
                .query_row("SELECT COUNT(*) FROM chat_events", [], |row| row.get::<_, i64>(0))
                .map(|v| v.max(0) as usize)
                .unwrap_or(0)
        })
        .await
        .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use tally_core::{Author, AuthorRoles, ChatMessage, MessageSegment, Platform};

    fn sample_event(id: &str, user: &str, text: &str) -> ChatEvent {
        ChatEvent::Message(Box::new(ChatMessage {
            id: id.into(),
            platform: Platform::Twitch,
            channel: "demo".into(),
            author: Author {
                display_name: user.into(),
                login: user.to_lowercase(),
                color: None,
                badges: Vec::new(),
                roles: AuthorRoles::default(),
            },
            segments: vec![MessageSegment::Text {
                value: text.into(),
            }],
            raw_text: text.into(),
            timestamp: Utc::now(),
            reply_to: None,
            highlight: None,
            hidden: false,
            is_test: false,
        }))
    }

    #[tokio::test]
    async fn history_persists_across_reopen_and_marks_deleted() {
        let dir = std::env::temp_dir().join(format!("tally-db-{}", uuid::Uuid::new_v4()));
        let db = dir.join("history.db");

        let store = HistoryStore::open(&db).expect("open");
        store.insert(sample_event("m-1", "alice", "saved line")).await;
        store.insert(sample_event("m-2", "bob", "deleted line")).await;
        store.mark_deleted("m-2".into()).await;
        assert_eq!(store.count().await, 2);
        drop(store);

        let reopened = HistoryStore::open(&db).expect("reopen");
        let rows = reopened.load_recent_sync(10);
        assert_eq!(rows.len(), 2);
        assert!(matches!(&rows[0], ChatEvent::Message(m) if !m.hidden && m.raw_text == "saved line"));
        assert!(matches!(&rows[1], ChatEvent::Message(m) if m.hidden && m.raw_text == "deleted line"));

        reopened.clear().await;
        assert_eq!(reopened.count().await, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
