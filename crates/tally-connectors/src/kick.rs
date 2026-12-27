use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tally_core::{
    Author, AuthorRoles, ChatConnector, ChatEvent, ChatMessage, ConnectorConfig, ConnectorError,
    ConnectorState, ConnectorStatus, EmoteMap, MessageParser, Platform,
};
use tokio::sync::{mpsc, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

const KICK_PUSHER_WS: &str =
    "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0&flash=false";
const MAX_BACKOFF_SECS: u64 = 30;

#[derive(Debug, Deserialize)]
struct KickChannelResponse {
    chatroom: Option<KickChatroomRef>,
    livestream: Option<KickLivestreamRef>,
}

#[derive(Debug, Deserialize)]
struct KickLivestreamRef {
    viewer_count: Option<u64>,
    is_live: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct KickChatroomRef {
    id: u64,
}

#[derive(Debug, Deserialize)]
struct PusherEnvelope {
    event: String,
    #[serde(default)]
    data: String,
}

#[derive(Debug, Deserialize)]
struct KickChatPayload {
    id: Option<String>,
    #[serde(default)]
    content: String,
    sender: Option<KickSender>,
}

#[derive(Debug, Deserialize)]
struct KickSender {
    #[serde(default)]
    username: String,
    identity: Option<KickIdentity>,
}

#[derive(Debug, Deserialize)]
struct KickIdentity {
    color: Option<String>,
}

/// Kick chatroom connector using Kick's public Pusher WebSocket transport.
pub struct KickConnector {
    config: ConnectorConfig,
    emotes: Arc<RwLock<EmoteMap>>,
}

impl KickConnector {
    pub fn new(config: ConnectorConfig, emotes: Arc<RwLock<EmoteMap>>) -> Self {
        Self { config, emotes }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::Kick,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }

    async fn resolve_chatroom_info(
        &self,
        raw: &str,
    ) -> Result<(String, Option<(u64, bool)>), ConnectorError> {
        let trimmed = raw.trim().trim_start_matches("chatroom:");
        if trimmed.is_empty() {
            return Err(ConnectorError::InvalidConfig(
                "Kick channel slug or numeric chatroom ID is empty".into(),
            ));
        }
        if trimmed.chars().all(|c| c.is_ascii_digit()) {
            return Ok((trimmed.to_owned(), None));
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent("TallyChat/0.1")
            .build()
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let url = format!("https://kick.com/api/v2/channels/{trimmed}");
        let res = client
            .get(&url)
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        if !res.status().is_success() {
            return Err(ConnectorError::Connection(format!(
                "Kick returned HTTP {} while resolving '{trimmed}'. Provide numeric chatroom ID directly if blocked.",
                res.status()
            )));
        }

        let parsed: KickChannelResponse = res
            .json()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        let id = parsed
            .chatroom
            .ok_or_else(|| ConnectorError::Connection("Kick response missing chatroom.id".into()))?
            .id;
        let viewers = match parsed.livestream {
            Some(ls) => Some((ls.viewer_count.unwrap_or(0), ls.is_live.unwrap_or(true))),
            None => Some((0, false)),
        };
        Ok((id.to_string(), viewers))
    }

    async fn stream_chatroom(
        &self,
        chatroom_id: &str,
        tx: &mpsc::Sender<ChatEvent>,
        cancel: &CancellationToken,
    ) -> Result<(), ConnectorError> {
        let (ws_stream, _) = connect_async(KICK_PUSHER_WS)
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        let (mut write, mut read) = ws_stream.split();

        let subscribe = serde_json::json!({
            "event": "pusher:subscribe",
            "data": {
                "auth": "",
                "channel": format!("chatrooms.{chatroom_id}.v2")
            }
        });
        write
            .send(Message::Text(subscribe.to_string().into()))
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        self.emit_status(tx, ConnectorState::Connected).await;
        info!("connected to Kick chatroom {chatroom_id}");

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = write.close().await;
                    return Ok(());
                }
                next = read.next() => {
                    let Some(frame) = next else {
                        return Err(ConnectorError::Connection("Kick WebSocket closed".into()));
                    };
                    let msg = frame.map_err(|e| ConnectorError::Connection(e.to_string()))?;
                    match msg {
                        Message::Text(text) => {
                            if text.contains("pusher:ping") {
                                let _ = write
                                    .send(Message::Text(r#"{"event":"pusher:pong","data":{}}"#.into()))
                                    .await;
                                continue;
                            }
                            let emotes = self.emotes.read().await;
                            if let Some(ev) = parse_kick_event(&text, &self.config.channel, &emotes) {
                                drop(emotes);
                                if tx.send(ev).await.is_err() {
                                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                                }
                            }
                        }
                        Message::Ping(p) => {
                            let _ = write.send(Message::Pong(p)).await;
                        }
                        Message::Close(_) => {
                            return Err(ConnectorError::Connection("Kick server closed stream".into()));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[async_trait]
impl ChatConnector for KickConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::Kick
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        self.emit_status(&tx, ConnectorState::Connecting).await;
        let (chatroom_id, initial_viewers) =
            match self.resolve_chatroom_info(&self.config.channel).await {
                Ok(info) => info,
                Err(err) => {
                    self.emit_status(
                        &tx,
                        ConnectorState::Error {
                            message: err.to_string(),
                        },
                    )
                    .await;
                    return Err(err);
                }
            };

        if let Some((count, is_live)) = initial_viewers {
            let _ = tx
                .send(ChatEvent::ViewerCountUpdated {
                    connector_id: self.config.id.clone(),
                    platform: Platform::Kick,
                    channel: self.config.channel.clone(),
                    count,
                    is_live,
                    is_test: false,
                })
                .await;
        }

        let raw_slug = self.config.channel.trim().trim_start_matches("chatroom:");
        if !raw_slug.is_empty() && !raw_slug.chars().all(|c| c.is_ascii_digit()) {
            let slug = raw_slug.to_owned();
            let poll_id = self.config.id.clone();
            let poll_channel = self.config.channel.clone();
            let poll_tx = tx.clone();
            let poll_cancel = cancel.clone();
            tokio::spawn(async move {
                let Ok(client) = reqwest::Client::builder()
                    .timeout(Duration::from_secs(6))
                    .user_agent("TallyChat/0.1")
                    .build()
                else {
                    return;
                };
                let url = format!("https://kick.com/api/v2/channels/{slug}");
                loop {
                    tokio::select! {
                        _ = poll_cancel.cancelled() => return,
                        _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                    }
                    if let Ok(res) = client.get(&url).send().await
                        && res.status().is_success()
                        && let Ok(parsed) = res.json::<KickChannelResponse>().await
                    {
                        let (count, is_live) = match parsed.livestream {
                            Some(ls) => (ls.viewer_count.unwrap_or(0), ls.is_live.unwrap_or(true)),
                            None => (0, false),
                        };
                        let _ = poll_tx
                            .send(ChatEvent::ViewerCountUpdated {
                                connector_id: poll_id.clone(),
                                platform: Platform::Kick,
                                channel: poll_channel.clone(),
                                count,
                                is_live,
                                is_test: false,
                            })
                            .await;
                    }
                }
            });
        }

        let mut attempt = 0u32;
        loop {
            match self.stream_chatroom(&chatroom_id, &tx, &cancel).await {
                Ok(()) => {
                    self.emit_status(&tx, ConnectorState::Disconnected).await;
                    return Ok(());
                }
                Err(ConnectorError::ChannelClosed(reason)) => {
                    return Err(ConnectorError::ChannelClosed(reason));
                }
                Err(err) => {
                    attempt = attempt.saturating_add(1);
                    let delay_secs = (1u64 << attempt.min(5)).min(MAX_BACKOFF_SECS);
                    warn!("Kick error on chatroom {chatroom_id}: {err}");
                    self.emit_status(
                        &tx,
                        ConnectorState::Reconnecting {
                            attempt,
                            next_retry_ms: delay_secs * 1000,
                        },
                    )
                    .await;
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            self.emit_status(&tx, ConnectorState::Disconnected).await;
                            return Ok(());
                        }
                        _ = tokio::time::sleep(Duration::from_secs(delay_secs)) => {}
                    }
                }
            }
        }
    }
}

/// Parses a Kick Pusher JSON envelope into a normalized `ChatEvent`.
pub fn parse_kick_event(raw: &str, channel: &str, emotes: &EmoteMap) -> Option<ChatEvent> {
    let envelope: PusherEnvelope = serde_json::from_str(raw).ok()?;
    if envelope.event != r"App\Events\ChatMessageEvent" {
        return None;
    }
    let payload: KickChatPayload = serde_json::from_str(&envelope.data).ok()?;
    let sender = payload.sender?;
    let roles = AuthorRoles::default();
    let (segments, highlight) = MessageParser::parse(&payload.content, emotes, &[], &roles);
    Some(ChatEvent::Message(Box::new(ChatMessage {
        id: payload.id.unwrap_or_else(|| Uuid::new_v4().to_string()),
        platform: Platform::Kick,
        channel: channel.to_owned(),
        author: Author {
            display_name: sender.username.clone(),
            login: sender.username.to_lowercase(),
            color: sender.identity.and_then(|i| i.color),
            badges: Vec::new(),
            roles,
        },
        segments,
        raw_text: payload.content,
        timestamp: Utc::now(),
        reply_to: None,
        highlight,
        hidden: false,
        is_test: false,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kick_chat_message_envelope() {
        let data = serde_json::json!({
            "id": "k-1",
            "content": "Kick chat works",
            "sender": {
                "username": "KickUser",
                "identity": { "color": "#53FC18" }
            }
        })
        .to_string();
        let envelope = serde_json::json!({
            "event": r"App\Events\ChatMessageEvent",
            "data": data
        })
        .to_string();

        let event = parse_kick_event(&envelope, "demo", &EmoteMap::new()).expect("kick event");
        match event {
            ChatEvent::Message(msg) => {
                assert_eq!(msg.platform, Platform::Kick);
                assert_eq!(msg.author.display_name, "KickUser");
                assert_eq!(msg.raw_text, "Kick chat works");
            }
            _ => panic!("expected message"),
        }
    }
}
