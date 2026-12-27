use std::time::Duration;

use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tally_core::{
    ChannelEvent, ChannelEventKind, ChatEvent, ConnectorConfig, ConnectorError, EventAudience,
    ModerationActionKind, ModerationEvent, Platform, SystemNotice,
};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

const EVENTSUB_WS_URL: &str = "wss://eventsub.wss.twitch.tv/ws";

#[derive(Debug, Deserialize)]
struct EventSubEnvelope {
    metadata: EventSubMetadata,
    payload: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct EventSubMetadata {
    message_type: String,
    #[serde(default)]
    subscription_type: String,
}

#[derive(Debug, Deserialize)]
struct HelixUsersResponse {
    #[serde(default)]
    data: Vec<HelixUser>,
}

#[derive(Debug, Deserialize)]
struct HelixUser {
    id: String,
}

/// Real Twitch EventSub WebSocket companion delivering raids, follows, subs, cheers, and bans.
pub struct TwitchEventSubConnector {
    config: ConnectorConfig,
}

impl TwitchEventSubConnector {
    pub fn new(config: ConnectorConfig) -> Self {
        Self { config }
    }

    async fn resolve_user_id(
        &self,
        client: &reqwest::Client,
        login: &str,
        token: &str,
        client_id: &str,
    ) -> Result<String, ConnectorError> {
        let res = client
            .get(format!("https://api.twitch.tv/helix/users?login={login}"))
            .bearer_auth(token)
            .header("Client-Id", client_id)
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        if !res.status().is_success() {
            return Err(ConnectorError::AuthFailed {
                platform: "Twitch EventSub".into(),
                reason: format!("Helix users returned HTTP {}", res.status()),
            });
        }

        let body: HelixUsersResponse = res
            .json()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        body.data
            .into_iter()
            .next()
            .map(|u| u.id)
            .ok_or_else(|| ConnectorError::InvalidConfig(format!("Twitch user '{login}' not found")))
    }

    async fn subscribe_topics(
        &self,
        client: &reqwest::Client,
        session_id: &str,
        broadcaster_id: &str,
        token: &str,
        client_id: &str,
    ) {
        let subs = vec![
            (
                "channel.subscribe",
                "1",
                serde_json::json!({ "broadcaster_user_id": broadcaster_id }),
            ),
            (
                "channel.raid",
                "1",
                serde_json::json!({ "to_broadcaster_user_id": broadcaster_id }),
            ),
            (
                "channel.cheer",
                "1",
                serde_json::json!({ "broadcaster_user_id": broadcaster_id }),
            ),
            (
                "channel.follow",
                "2",
                serde_json::json!({
                    "broadcaster_user_id": broadcaster_id,
                    "moderator_user_id": broadcaster_id
                }),
            ),
            (
                "channel.ban",
                "1",
                serde_json::json!({ "broadcaster_user_id": broadcaster_id }),
            ),
        ];

        for (sub_type, version, condition) in subs {
            let payload = serde_json::json!({
                "type": sub_type,
                "version": version,
                "condition": condition,
                "transport": {
                    "method": "websocket",
                    "session_id": session_id
                }
            });
            match client
                .post("https://api.twitch.tv/helix/eventsub/subscriptions")
                .bearer_auth(token)
                .header("Client-Id", client_id)
                .json(&payload)
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => {
                    info!("EventSub subscribed: {sub_type}");
                }
                Ok(r) => {
                    warn!("EventSub {sub_type} returned HTTP {}", r.status());
                }
                Err(err) => {
                    warn!("EventSub {sub_type} failed: {err}");
                }
            }
        }
    }

    /// Runs the EventSub WebSocket loop until cancelled or fatal auth error.
    pub async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let raw_token = self.config.token.as_deref().map(str::trim).unwrap_or("");
        let token = raw_token.strip_prefix("oauth:").unwrap_or(raw_token);
        let client_id = self.config.client_id.as_deref().map(str::trim).unwrap_or("");
        let channel = self.config.channel.trim().trim_start_matches('#').to_lowercase();

        if token.is_empty() || client_id.is_empty() || channel.is_empty() {
            return Ok(());
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let broadcaster_id = self
            .resolve_user_id(&client, &channel, token, client_id)
            .await?;

        let mut ws_url = EVENTSUB_WS_URL.to_owned();
        loop {
            let (ws_stream, _) = match connect_async(&ws_url).await {
                Ok(s) => s,
                Err(err) => {
                    let _ = tx
                        .send(ChatEvent::SystemNotice(SystemNotice {
                            id: format!("es-{}", Uuid::new_v4()),
                            platform: Some(Platform::Twitch),
                            text: format!("Twitch EventSub недоступен: {err}"),
                            is_error: true,
                            timestamp: Utc::now(),
                        }))
                        .await;
                    return Err(ConnectorError::Connection(err.to_string()));
                }
            };

            let (mut write, mut read) = ws_stream.split();
            let mut next_reconnect_url: Option<String> = None;

            loop {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        let _ = write.close().await;
                        return Ok(());
                    }
                    frame = read.next() => {
                        let Some(Ok(msg)) = frame else {
                            break;
                        };
                        if let Message::Text(text) = msg {
                            match parse_eventsub_message(&text, &channel) {
                                EventSubAction::Welcome { session_id } => {
                                    self.subscribe_topics(&client, &session_id, &broadcaster_id, token, client_id).await;
                                }
                                EventSubAction::Reconnect { url } => {
                                    next_reconnect_url = Some(url);
                                    break;
                                }
                                EventSubAction::Event(ev) => {
                                    if tx.send(ev).await.is_err() {
                                        return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                                    }
                                }
                                EventSubAction::Ignore => {}
                            }
                        } else if let Message::Ping(p) = msg {
                            let _ = write.send(Message::Pong(p)).await;
                        }
                    }
                }
            }

            if let Some(url) = next_reconnect_url {
                ws_url = url;
                continue;
            }
            return Ok(());
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum EventSubAction {
    Welcome { session_id: String },
    Reconnect { url: String },
    Event(ChatEvent),
    Ignore,
}

/// Pure parser turning a Twitch EventSub WebSocket JSON frame into an actionable result.
pub fn parse_eventsub_message(raw: &str, channel: &str) -> EventSubAction {
    let Ok(env) = serde_json::from_str::<EventSubEnvelope>(raw) else {
        return EventSubAction::Ignore;
    };

    match env.metadata.message_type.as_str() {
        "session_welcome" => {
            if let Some(id) = env
                .payload
                .get("session")
                .and_then(|s| s.get("id"))
                .and_then(|v| v.as_str())
            {
                return EventSubAction::Welcome {
                    session_id: id.to_owned(),
                };
            }
            EventSubAction::Ignore
        }
        "session_reconnect" => {
            if let Some(url) = env
                .payload
                .get("session")
                .and_then(|s| s.get("reconnect_url"))
                .and_then(|v| v.as_str())
            {
                return EventSubAction::Reconnect {
                    url: url.to_owned(),
                };
            }
            EventSubAction::Ignore
        }
        "notification" => {
            let Some(ev) = env.payload.get("event") else {
                return EventSubAction::Ignore;
            };
            match env.metadata.subscription_type.as_str() {
                "channel.raid" => {
                    let from = ev
                        .get("from_broadcaster_user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("streamer");
                    let viewers = ev.get("viewers").and_then(|v| v.as_u64()).unwrap_or(0);
                    EventSubAction::Event(ChatEvent::ChannelEvent(ChannelEvent {
                        id: format!("es-{}", Uuid::new_v4()),
                        platform: Platform::Twitch,
                        kind: ChannelEventKind::Raid,
                        actor: from.to_owned(),
                        target: Some(channel.to_owned()),
                        count: Some(viewers),
                        message: format!("Рейд от {from}: {viewers} зрителей"),
                        audience: EventAudience::Public,
                        timestamp: Utc::now(),
                        is_test: false,
                    }))
                }
                "channel.subscribe" => {
                    let user = ev
                        .get("user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("viewer");
                    let tier = ev.get("tier").and_then(|v| v.as_str()).unwrap_or("1000");
                    EventSubAction::Event(ChatEvent::ChannelEvent(ChannelEvent {
                        id: format!("es-{}", Uuid::new_v4()),
                        platform: Platform::Twitch,
                        kind: ChannelEventKind::Subscribe,
                        actor: user.to_owned(),
                        target: None,
                        count: Some(1),
                        message: format!("{user} оформил подписку (tier {tier})"),
                        audience: EventAudience::Public,
                        timestamp: Utc::now(),
                        is_test: false,
                    }))
                }
                "channel.follow" => {
                    let user = ev
                        .get("user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("viewer");
                    EventSubAction::Event(ChatEvent::ChannelEvent(ChannelEvent {
                        id: format!("es-{}", Uuid::new_v4()),
                        platform: Platform::Twitch,
                        kind: ChannelEventKind::Follow,
                        actor: user.to_owned(),
                        target: None,
                        count: Some(1),
                        message: format!("{user} подписался на канал"),
                        audience: EventAudience::Public,
                        timestamp: Utc::now(),
                        is_test: false,
                    }))
                }
                "channel.cheer" => {
                    let user = ev
                        .get("user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Anonymous");
                    let bits = ev.get("bits").and_then(|v| v.as_u64()).unwrap_or(0);
                    let text = ev.get("message").and_then(|v| v.as_str()).unwrap_or("");
                    EventSubAction::Event(ChatEvent::ChannelEvent(ChannelEvent {
                        id: format!("es-{}", Uuid::new_v4()),
                        platform: Platform::Twitch,
                        kind: ChannelEventKind::Cheer,
                        actor: user.to_owned(),
                        target: None,
                        count: Some(bits),
                        message: format!("{user} отправил {bits} bits: {text}"),
                        audience: EventAudience::Public,
                        timestamp: Utc::now(),
                        is_test: false,
                    }))
                }
                "channel.ban" => {
                    let target = ev
                        .get("user_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("viewer");
                    let mod_name = ev
                        .get("moderator_user_name")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned);
                    let is_perm = ev
                        .get("is_permanent")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let reason_raw = ev.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                    let (kind, desc) = if is_perm {
                        (
                            ModerationActionKind::UserBanned,
                            format!("Бан {target}{}", if reason_raw.is_empty() { String::new() } else { format!(" ({reason_raw})") }),
                        )
                    } else {
                        (
                            ModerationActionKind::UserTimedOut,
                            format!("Таймаут {target}{}", if reason_raw.is_empty() { String::new() } else { format!(" ({reason_raw})") }),
                        )
                    };
                    EventSubAction::Event(ChatEvent::Moderation(ModerationEvent {
                        id: format!("es-mod-{}", Uuid::new_v4()),
                        platform: Platform::Twitch,
                        channel: channel.to_owned(),
                        kind,
                        target_user: Some(target.to_owned()),
                        moderator: mod_name,
                        duration_secs: None,
                        reason: desc,
                        audience: EventAudience::StreamerOnly,
                        timestamp: Utc::now(),
                        is_test: false,
                    }))
                }
                _ => EventSubAction::Ignore,
            }
        }
        _ => EventSubAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_eventsub_welcome() {
        let frame = serde_json::json!({
            "metadata": { "message_type": "session_welcome" },
            "payload": { "session": { "id": "sess-xyz" } }
        })
        .to_string();
        assert_eq!(
            parse_eventsub_message(&frame, "demo"),
            EventSubAction::Welcome {
                session_id: "sess-xyz".into()
            }
        );
    }

    #[test]
    fn parses_eventsub_ban_as_streamer_only_moderation() {
        let frame = serde_json::json!({
            "metadata": {
                "message_type": "notification",
                "subscription_type": "channel.ban"
            },
            "payload": {
                "event": {
                    "user_name": "troll42",
                    "moderator_user_name": "mod_alex",
                    "is_permanent": true,
                    "reason": "spam"
                }
            }
        })
        .to_string();
        match parse_eventsub_message(&frame, "demo") {
            EventSubAction::Event(ChatEvent::Moderation(m)) => {
                assert_eq!(m.audience, EventAudience::StreamerOnly);
                assert_eq!(m.kind, ModerationActionKind::UserBanned);
                assert_eq!(m.moderator.as_deref(), Some("mod_alex"));
            }
            other => panic!("expected moderation event, got {other:?}"),
        }
    }

    #[test]
    fn parses_eventsub_raid_as_public_event() {
        let frame = serde_json::json!({
            "metadata": {
                "message_type": "notification",
                "subscription_type": "channel.raid"
            },
            "payload": {
                "event": {
                    "from_broadcaster_user_name": "friend_live",
                    "viewers": 120
                }
            }
        })
        .to_string();
        match parse_eventsub_message(&frame, "demo") {
            EventSubAction::Event(ChatEvent::ChannelEvent(e)) => {
                assert_eq!(e.audience, EventAudience::Public);
                assert_eq!(e.kind, ChannelEventKind::Raid);
                assert_eq!(e.count, Some(120));
            }
            other => panic!("expected channel raid event, got {other:?}"),
        }
    }
}
