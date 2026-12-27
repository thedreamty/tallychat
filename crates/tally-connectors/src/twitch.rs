use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use tally_core::{
    Author, AuthorRoles, Badge, BadgeKind, ChannelEvent, ChannelEventKind, ChatConnector,
    ChatEvent, ChatMessage, ConnectorConfig, ConnectorError, ConnectorState, ConnectorStatus,
    EmoteMap, EmoteProvider, EventAudience, MessageParser, ModerationActionKind, ModerationEvent,
    NativeEmoteSpan, Platform, SystemNotice,
};
use tokio::sync::{mpsc, Mutex, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

use crate::emotes::{load_twitch_channel_emotes, ChannelEmoteCache};
use crate::twitch_api::TwitchHelixClient;

const TWITCH_WS_URL: &str = "wss://irc-ws.chat.twitch.tv:443";
const MAX_BACKOFF_SECS: u64 = 30;
const VIEWER_POLL_SECS: u64 = 30;

/// Twitch IRCv3 WebSocket connector supporting anonymous read-only and OAuth sessions.
pub struct TwitchConnector {
    config: ConnectorConfig,
    emotes: Arc<RwLock<EmoteMap>>,
    channel_cache: ChannelEmoteCache,
    outbound_rx: Option<Mutex<mpsc::Receiver<String>>>,
}

impl TwitchConnector {
    pub fn new(config: ConnectorConfig, emotes: Arc<RwLock<EmoteMap>>) -> Self {
        Self {
            config,
            emotes,
            channel_cache: ChannelEmoteCache::new(),
            outbound_rx: None,
        }
    }

    pub fn new_with_outbound(
        config: ConnectorConfig,
        emotes: Arc<RwLock<EmoteMap>>,
        outbound_rx: mpsc::Receiver<String>,
    ) -> Self {
        Self {
            config,
            emotes,
            channel_cache: ChannelEmoteCache::new(),
            outbound_rx: Some(Mutex::new(outbound_rx)),
        }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::Twitch,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }

    async fn maybe_load_room_emotes(&self, room_id: &str) {
        if !room_id.is_empty() && self.channel_cache.mark_loading(room_id).await {
            let emotes = Arc::clone(&self.emotes);
            let rid = room_id.to_owned();
            tokio::spawn(async move {
                let _ = load_twitch_channel_emotes(&rid, emotes).await;
            });
        }
    }

    async fn connect_and_stream(
        &self,
        channel: &str,
        tx: &mpsc::Sender<ChatEvent>,
        cancel: &CancellationToken,
    ) -> Result<(), ConnectorError> {
        let (ws_stream, _) = connect_async(TWITCH_WS_URL)
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let (mut write, mut read) = ws_stream.split();

        let (pass, nick) = match self.config.token.as_deref().map(str::trim) {
            Some(tok) if !tok.is_empty() => {
                let normalized = tok.strip_prefix("oauth:").unwrap_or(tok);
                (Some(format!("oauth:{normalized}")), channel.to_owned())
            }
            _ => {
                let num: u32 = rand::rng().random_range(10000..99999);
                (None, format!("justinfan{num}"))
            }
        };

        write
            .send(Message::Text(
                "CAP REQ :twitch.tv/tags twitch.tv/commands".into(),
            ))
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        if let Some(p) = pass {
            write
                .send(Message::Text(format!("PASS {p}").into()))
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        }

        write
            .send(Message::Text(format!("NICK {nick}").into()))
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        write
            .send(Message::Text(format!("JOIN #{channel}").into()))
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        self.emit_status(tx, ConnectorState::Connected).await;
        info!("connected to Twitch IRC channel #{channel}");

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = write.close().await;
                    return Ok(());
                }
                outbound = recv_outbound(self.outbound_rx.as_ref()) => {
                    if let Some(raw_text) = outbound {
                        let clean = raw_text.replace(['\r', '\n'], " ");
                        let trimmed = clean.trim();
                        if !trimmed.is_empty()
                            && let Err(err) = write
                                .send(Message::Text(format!("PRIVMSG #{channel} :{trimmed}").into()))
                                .await
                        {
                            return Err(ConnectorError::Connection(err.to_string()));
                        }
                    }
                }
                next = read.next() => {
                    let Some(frame) = next else {
                        return Err(ConnectorError::Connection("Twitch IRC stream closed".into()));
                    };
                    let msg = frame.map_err(|e| ConnectorError::Connection(e.to_string()))?;
                    match msg {
                        Message::Text(text) => {
                            for line in text.lines() {
                                if let Some(pong_target) = parse_ping(line) {
                                    let _ = write
                                        .send(Message::Text(format!("PONG :{pong_target}").into()))
                                        .await;
                                    continue;
                                }
                                let (events, maybe_room_id) = {
                                    let emote_guard = self.emotes.read().await;
                                    parse_irc_events(line, channel, &emote_guard)
                                };
                                if let Some(rid) = maybe_room_id {
                                    self.maybe_load_room_emotes(&rid).await;
                                }
                                for ev in events {
                                    if tx.send(ev).await.is_err() {
                                        return Err(ConnectorError::ChannelClosed(
                                            "engine receiver dropped".into(),
                                        ));
                                    }
                                }
                            }
                        }
                        Message::Ping(payload) => {
                            let _ = write.send(Message::Pong(payload)).await;
                        }
                        Message::Close(_) => {
                            return Err(ConnectorError::Connection("Twitch closed WebSocket".into()));
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[async_trait]
impl ChatConnector for TwitchConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::Twitch
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let channel = self
            .config
            .channel
            .trim()
            .trim_start_matches('#')
            .to_lowercase();
        if channel.is_empty() {
            let msg = "Twitch channel login is empty".to_owned();
            self.emit_status(&tx, ConnectorState::Error { message: msg.clone() })
                .await;
            return Err(ConnectorError::InvalidConfig(msg));
        }

        let poll_cfg = self.config.clone();
        let poll_channel = channel.clone();
        let poll_tx = tx.clone();
        let poll_cancel = cancel.clone();
        tokio::spawn(async move {
            let Ok(client) = TwitchHelixClient::new() else {
                return;
            };
            loop {
                if let Some((count, is_live)) = client
                    .fetch_stream_viewers(
                        &poll_channel,
                        poll_cfg.token.as_deref(),
                        poll_cfg.client_id.as_deref(),
                    )
                    .await
                {
                    let _ = poll_tx
                        .send(ChatEvent::ViewerCountUpdated {
                            connector_id: poll_cfg.id.clone(),
                            platform: Platform::Twitch,
                            channel: poll_channel.clone(),
                            count,
                            is_live,
                            is_test: false,
                        })
                        .await;
                }
                tokio::select! {
                    _ = poll_cancel.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_secs(VIEWER_POLL_SECS)) => {}
                }
            }
        });

        let mut attempt = 0u32;
        loop {
            if cancel.is_cancelled() {
                self.emit_status(&tx, ConnectorState::Disconnected).await;
                return Ok(());
            }

            if attempt == 0 {
                self.emit_status(&tx, ConnectorState::Connecting).await;
            }

            match self.connect_and_stream(&channel, &tx, &cancel).await {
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
                    warn!("Twitch connector error for #{channel} (attempt {attempt}): {err}");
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

fn parse_ping(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("PING ")?;
    Some(rest.strip_prefix(':').unwrap_or(rest))
}

async fn recv_outbound(rx: Option<&Mutex<mpsc::Receiver<String>>>) -> Option<String> {
    match rx {
        Some(m) => m.lock().await.recv().await,
        None => std::future::pending().await,
    }
}

fn unescape_irc_tag(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some(':') => out.push(';'),
                Some('s') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some('r') => out.push('\r'),
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_tags(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split(';') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_owned(), unescape_irc_tag(v));
        }
    }
    map
}

fn parse_badges(raw: &str) -> (Vec<Badge>, AuthorRoles) {
    let mut badges = Vec::new();
    let mut roles = AuthorRoles::default();
    if raw.is_empty() {
        return (badges, roles);
    }
    for item in raw.split(',') {
        let name = item.split('/').next().unwrap_or(item);
        match name {
            "broadcaster" => {
                roles.broadcaster = true;
                badges.push(Badge {
                    id: name.into(),
                    label: "Host".into(),
                    icon_url: None,
                    kind: BadgeKind::Broadcaster,
                });
            }
            "moderator" => {
                roles.moderator = true;
                badges.push(Badge {
                    id: name.into(),
                    label: "Mod".into(),
                    icon_url: None,
                    kind: BadgeKind::Moderator,
                });
            }
            "vip" => {
                roles.vip = true;
                badges.push(Badge {
                    id: name.into(),
                    label: "VIP".into(),
                    icon_url: None,
                    kind: BadgeKind::Vip,
                });
            }
            "founder" => {
                roles.subscriber = true;
                badges.push(Badge {
                    id: name.into(),
                    label: "Founder".into(),
                    icon_url: None,
                    kind: BadgeKind::Founder,
                });
            }
            "subscriber" => {
                roles.subscriber = true;
                badges.push(Badge {
                    id: name.into(),
                    label: "Sub".into(),
                    icon_url: None,
                    kind: BadgeKind::Subscriber,
                });
            }
            "partner" => {
                badges.push(Badge {
                    id: name.into(),
                    label: "Partner".into(),
                    icon_url: None,
                    kind: BadgeKind::Partner,
                });
            }
            _ => {}
        }
    }
    (badges, roles)
}

fn parse_twitch_emotes(tag: &str, body: &str) -> Vec<NativeEmoteSpan> {
    if tag.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = body.chars().collect();
    let mut spans = Vec::new();
    for entry in tag.split('/') {
        let Some((emote_id, ranges)) = entry.split_once(':') else {
            continue;
        };
        let url = format!("https://static-cdn.jtvnw.net/emoticons/v2/{emote_id}/default/dark/1.0");
        for range in ranges.split(',') {
            let Some((start_s, end_s)) = range.split_once('-') else {
                continue;
            };
            let (Ok(start), Ok(end)) = (start_s.parse::<usize>(), end_s.parse::<usize>()) else {
                continue;
            };
            if start <= end && end < chars.len() {
                let code: String = chars[start..=end].iter().collect();
                spans.push(NativeEmoteSpan {
                    start_char: start,
                    end_char: end,
                    code,
                    url: url.clone(),
                    provider: EmoteProvider::Twitch,
                    animated: false,
                });
            }
        }
    }
    spans
}

/// Parses a single Twitch IRCv3 line into zero or more normalized `ChatEvent`s and optional `room-id`.
pub fn parse_irc_events(
    line: &str,
    channel: &str,
    emotes: &EmoteMap,
) -> (Vec<ChatEvent>, Option<String>) {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    let (tags, rest) = if let Some(after_at) = trimmed.strip_prefix('@') {
        let Some((tag_str, remainder)) = after_at.split_once(' ') else {
            return (Vec::new(), None);
        };
        (parse_tags(tag_str), remainder)
    } else {
        (HashMap::new(), trimmed)
    };

    let room_id = tags.get("room-id").filter(|s| !s.is_empty()).cloned();

    let (prefix, remainder) = if let Some(after_colon) = rest.strip_prefix(':') {
        let Some((pfx, rem)) = after_colon.split_once(' ') else {
            return (Vec::new(), room_id);
        };
        (Some(pfx), rem)
    } else {
        (None, rest)
    };

    let (command, args) = remainder.split_once(' ').unwrap_or((remainder, ""));
    let mut out = Vec::new();

    match command {
        "PRIVMSG" => {
            if let Some((_, body)) = args.split_once(" :") {
                let login = prefix
                    .and_then(|p| p.split('!').next())
                    .unwrap_or("viewer")
                    .to_owned();
                let display_name = tags
                    .get("display-name")
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| login.clone());
                let color = tags.get("color").filter(|s| !s.is_empty()).cloned();
                let (badges, roles) = tags
                    .get("badges")
                    .map(|b| parse_badges(b))
                    .unwrap_or_default();
                let msg_id = tags
                    .get("id")
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| Uuid::new_v4().to_string());
                let native = tags
                    .get("emotes")
                    .map(|t| parse_twitch_emotes(t, body))
                    .unwrap_or_default();
                let (segments, highlight) =
                    MessageParser::parse_with_native_emotes(body, &native, emotes, &[], &roles);
                out.push(ChatEvent::Message(Box::new(ChatMessage {
                    id: msg_id,
                    platform: Platform::Twitch,
                    channel: channel.to_owned(),
                    author: Author {
                        display_name,
                        login,
                        color,
                        badges,
                        roles,
                    },
                    segments,
                    raw_text: body.to_owned(),
                    timestamp: Utc::now(),
                    reply_to: None,
                    highlight,
                    hidden: false,
                    is_test: false,
                })));
            }
        }
        "CLEARMSG" => {
            if let Some(target_id) = tags.get("target-msg-id").filter(|s| !s.is_empty()) {
                let target_user = tags.get("login").cloned();
                out.push(ChatEvent::MessageDeleted {
                    platform: Platform::Twitch,
                    message_id: target_id.clone(),
                });
                out.push(ChatEvent::Moderation(ModerationEvent {
                    id: format!("mod-{}", Uuid::new_v4()),
                    platform: Platform::Twitch,
                    channel: channel.to_owned(),
                    kind: ModerationActionKind::MessageDeleted,
                    target_user: target_user.clone(),
                    moderator: None,
                    duration_secs: None,
                    reason: format!(
                        "Удалено сообщение пользователя {}",
                        target_user.unwrap_or_else(|| "viewer".into())
                    ),
                    audience: EventAudience::StreamerOnly,
                    timestamp: Utc::now(),
                    is_test: false,
                }));
            }
        }
        "CLEARCHAT" => {
            if let Some((_, username)) = args.split_once(" :")
                && !username.is_empty()
            {
                let duration_secs = tags
                    .get("ban-duration")
                    .and_then(|v| v.parse::<u64>().ok());
                let (kind, reason) = match duration_secs {
                    Some(secs) => (
                        ModerationActionKind::UserTimedOut,
                        format!("Таймаут {username} на {secs} сек"),
                    ),
                    None => (
                        ModerationActionKind::UserBanned,
                        format!("Бан пользователя {username}"),
                    ),
                };
                out.push(ChatEvent::UserTimedOut {
                    platform: Platform::Twitch,
                    username: username.to_owned(),
                });
                out.push(ChatEvent::Moderation(ModerationEvent {
                    id: format!("mod-{}", Uuid::new_v4()),
                    platform: Platform::Twitch,
                    channel: channel.to_owned(),
                    kind,
                    target_user: Some(username.to_owned()),
                    moderator: None,
                    duration_secs,
                    reason,
                    audience: EventAudience::StreamerOnly,
                    timestamp: Utc::now(),
                    is_test: false,
                }));
            }
        }
        "USERNOTICE" => {
            let msg_type = tags.get("msg-id").map(String::as_str).unwrap_or("");
            let actor = tags
                .get("display-name")
                .filter(|s| !s.is_empty())
                .cloned()
                .or_else(|| tags.get("login").cloned())
                .unwrap_or_else(|| "viewer".into());
            let body = args.split_once(" :").map(|(_, b)| b.to_owned()).unwrap_or_default();

            let maybe_event = match msg_type {
                "raid" => {
                    let count = tags
                        .get("msg-param-viewerCount")
                        .and_then(|s| s.parse::<u64>().ok());
                    Some((
                        ChannelEventKind::Raid,
                        None,
                        count,
                        format!(
                            "Рейд от {actor}: {} зрителей",
                            count.unwrap_or(0)
                        ),
                    ))
                }
                "sub" | "resub" => {
                    let months = tags
                        .get("msg-param-cumulative-months")
                        .and_then(|s| s.parse::<u64>().ok());
                    let text = if body.is_empty() {
                        format!("{actor} подписался ({} мес.)", months.unwrap_or(1))
                    } else {
                        format!("{actor} подписался ({} мес.): {body}", months.unwrap_or(1))
                    };
                    Some((ChannelEventKind::Subscribe, None, months, text))
                }
                "subgift" => {
                    let target = tags.get("msg-param-recipient-display-name").cloned();
                    let label = target.clone().unwrap_or_else(|| "зрителю".into());
                    Some((
                        ChannelEventKind::GiftSub,
                        target,
                        Some(1),
                        format!("{actor} подарил подписку {label}"),
                    ))
                }
                "announcement" => Some((
                    ChannelEventKind::Announcement,
                    None,
                    None,
                    format!("{actor}: {body}"),
                )),
                _ => None,
            };

            if let Some((kind, target, count, message)) = maybe_event {
                out.push(ChatEvent::ChannelEvent(ChannelEvent {
                    id: tags
                        .get("id")
                        .filter(|s| !s.is_empty())
                        .cloned()
                        .unwrap_or_else(|| Uuid::new_v4().to_string()),
                    platform: Platform::Twitch,
                    kind,
                    actor,
                    target,
                    count,
                    message,
                    audience: EventAudience::Public,
                    timestamp: Utc::now(),
                    is_test: false,
                }));
            }
        }
        "ROOMSTATE" => {
            let mut flags = Vec::new();
            if let Some(slow) = tags.get("slow").and_then(|v| v.parse::<u64>().ok())
                && slow > 0
            {
                flags.push(format!("slow {slow}s"));
            }
            if tags.get("subs-only").map(String::as_str) == Some("1") {
                flags.push("subs-only".into());
            }
            if tags.get("emote-only").map(String::as_str) == Some("1") {
                flags.push("emote-only".into());
            }
            if !flags.is_empty() {
                out.push(ChatEvent::Moderation(ModerationEvent {
                    id: format!("room-{}", Uuid::new_v4()),
                    platform: Platform::Twitch,
                    channel: channel.to_owned(),
                    kind: ModerationActionKind::RoomStateChanged,
                    target_user: None,
                    moderator: None,
                    duration_secs: None,
                    reason: format!("Режим комнаты #{channel}: {}", flags.join(", ")),
                    audience: EventAudience::StreamerOnly,
                    timestamp: Utc::now(),
                    is_test: false,
                }));
            }
        }
        "NOTICE" => {
            if let Some((_, body)) = args.split_once(" :")
                && !body.trim().is_empty()
            {
                let msg_id = tags.get("msg-id").map(String::as_str).unwrap_or("");
                let lower = body.to_lowercase();
                let is_error = msg_id.contains("error")
                    || msg_id.contains("suspended")
                    || msg_id.contains("banned")
                    || msg_id.contains("unrecognized")
                    || msg_id.contains("not_allowed")
                    || msg_id.contains("invalid")
                    || lower.contains("authentication failed")
                    || lower.contains("improperly formatted");
                out.push(ChatEvent::SystemNotice(SystemNotice {
                    id: format!("tw-notice-{}", Uuid::new_v4()),
                    platform: Some(Platform::Twitch),
                    text: body.trim().to_owned(),
                    is_error,
                    timestamp: Utc::now(),
                }));
            }
        }
        _ => {}
    }

    (out, room_id)
}

/// Convenience helper returning the first parsed event from a Twitch IRCv3 line.
pub fn parse_irc_line(line: &str, channel: &str, emotes: &EmoteMap) -> Option<ChatEvent> {
    parse_irc_events(line, channel, emotes).0.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tally_core::MessageSegment;

    #[test]
    fn parses_privmsg_with_native_emotes_and_graphical_badges() {
        let line = "@badges=moderator/1,subscriber/12;color=#1E90FF;display-name=AlexMod;emotes=25:0-4;id=abc-123;room-id=999 :alexmod!alexmod@alexmod.tmi.twitch.tv PRIVMSG #streamer :Kappa привет";
        let (events, room_id) = parse_irc_events(line, "streamer", &EmoteMap::new());
        assert_eq!(room_id.as_deref(), Some("999"));
        match &events[0] {
            ChatEvent::Message(msg) => {
                assert_eq!(msg.id, "abc-123");
                assert_eq!(msg.author.badges[0].kind, BadgeKind::Moderator);
                assert!(msg
                    .segments
                    .iter()
                    .any(|s| matches!(s, MessageSegment::Emote { code, provider: EmoteProvider::Twitch, .. } if code == "Kappa")));
            }
            _ => panic!("expected ChatEvent::Message"),
        }
    }

    #[test]
    fn parses_clearmsg_into_deletion_and_streamer_only_mod_event() {
        let line = "@login=spammer;target-msg-id=msg-77 :tmi.twitch.tv CLEARMSG #streamer :deleted";
        let (events, _) = parse_irc_events(line, "streamer", &EmoteMap::new());
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[0], ChatEvent::MessageDeleted { message_id, .. } if message_id == "msg-77"));
        assert!(matches!(
            &events[1],
            ChatEvent::Moderation(m)
                if m.audience == EventAudience::StreamerOnly && m.kind == ModerationActionKind::MessageDeleted
        ));
    }

    #[test]
    fn parses_clearchat_timeout_vs_ban() {
        let timeout = "@ban-duration=60 :tmi.twitch.tv CLEARCHAT #streamer :noisy";
        let (events, _) = parse_irc_events(timeout, "streamer", &EmoteMap::new());
        assert!(matches!(
            &events[1],
            ChatEvent::Moderation(m) if m.kind == ModerationActionKind::UserTimedOut && m.duration_secs == Some(60)
        ));

        let ban = ":tmi.twitch.tv CLEARCHAT #streamer :badguy";
        let (events_ban, _) = parse_irc_events(ban, "streamer", &EmoteMap::new());
        assert!(matches!(
            &events_ban[1],
            ChatEvent::Moderation(m) if m.kind == ModerationActionKind::UserBanned && m.duration_secs.is_none()
        ));
    }

    #[test]
    fn parses_usernotice_raid_as_public_channel_event() {
        let line = "@display-name=CoolHost;msg-id=raid;msg-param-viewerCount=42;id=r-1 :tmi.twitch.tv USERNOTICE #streamer";
        let (events, _) = parse_irc_events(line, "streamer", &EmoteMap::new());
        assert!(matches!(
            &events[0],
            ChatEvent::ChannelEvent(e)
                if e.kind == ChannelEventKind::Raid && e.count == Some(42) && e.audience == EventAudience::Public
        ));
    }

    #[test]
    fn parses_roomstate_as_streamer_only() {
        let line = "@emote-only=1;subs-only=1 :tmi.twitch.tv ROOMSTATE #streamer";
        let (events, _) = parse_irc_events(line, "streamer", &EmoteMap::new());
        assert!(matches!(
            &events[0],
            ChatEvent::Moderation(m)
                if m.kind == ModerationActionKind::RoomStateChanged && m.audience == EventAudience::StreamerOnly
        ));
    }

    #[test]
    fn parses_ping_token() {
        assert_eq!(parse_ping("PING :tmi.twitch.tv"), Some("tmi.twitch.tv"));
    }

    #[test]
    fn parses_notice_as_system_notice() {
        let line = "@msg-id=msg_channel_suspended :tmi.twitch.tv NOTICE #streamer :This channel does not exist.";
        let (events, _) = parse_irc_events(line, "streamer", &EmoteMap::new());
        assert!(matches!(
            &events[0],
            ChatEvent::SystemNotice(n) if n.is_error && n.text.contains("does not exist")
        ));
    }
}
