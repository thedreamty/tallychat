use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use tally_core::{
    Author, AuthorRoles, Badge, BadgeKind, ChatConnector, ChatEvent, ChatMessage, ConnectorConfig,
    ConnectorError, ConnectorState, ConnectorStatus, DonationEvent, EmoteMap, MessageParser,
    Platform,
};
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct YouTubeListResponse {
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
    #[serde(rename = "pollingIntervalMillis")]
    polling_interval_millis: Option<u64>,
    #[serde(default)]
    items: Vec<YouTubeItem>,
}

#[derive(Debug, Deserialize)]
struct YouTubeItem {
    id: String,
    snippet: YouTubeSnippet,
    #[serde(rename = "authorDetails")]
    author_details: YouTubeAuthor,
}

#[derive(Debug, Deserialize)]
struct YouTubeSnippet {
    #[serde(rename = "displayMessage", default)]
    display_message: String,
}

#[derive(Debug, Deserialize)]
struct YouTubeAuthor {
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(rename = "isChatOwner", default)]
    is_chat_owner: bool,
    #[serde(rename = "isChatModerator", default)]
    is_chat_moderator: bool,
    #[serde(rename = "isChatSponsor", default)]
    is_chat_sponsor: bool,
}

#[derive(Debug, Deserialize)]
struct VideosApiResponse {
    #[serde(default)]
    items: Vec<VideoApiItem>,
}

#[derive(Debug, Deserialize)]
struct VideoApiItem {
    #[serde(rename = "liveStreamingDetails")]
    live_streaming_details: Option<LiveStreamingDetails>,
}

#[derive(Debug, Deserialize)]
struct LiveStreamingDetails {
    #[serde(rename = "activeLiveChatId")]
    active_live_chat_id: Option<String>,
    #[serde(rename = "concurrentViewers")]
    concurrent_viewers: Option<String>,
}

/// YouTube Live connector supporting zero-key Innertube chat polling and Data API v3 fallback.
pub struct YouTubeConnector {
    config: ConnectorConfig,
    emotes: Arc<RwLock<EmoteMap>>,
}

impl YouTubeConnector {
    pub fn new(config: ConnectorConfig, emotes: Arc<RwLock<EmoteMap>>) -> Self {
        Self { config, emotes }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::YouTube,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }

    async fn run_innertube(
        &self,
        client: &reqwest::Client,
        target: &str,
        tx: &mpsc::Sender<ChatEvent>,
        cancel: &CancellationToken,
    ) -> Result<(), ConnectorError> {
        let watch_url = resolve_watch_url(target);
        let html = client
            .get(&watch_url)
            .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8")
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?
            .text()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let api_key = extract_quoted_field(&html, "\"INNERTUBE_API_KEY\":\"")
            .ok_or_else(|| ConnectorError::Connection("YouTube Innertube API key not found on page".into()))?;
        let client_version = extract_quoted_field(&html, "\"INNERTUBE_CLIENT_VERSION\":\"")
            .unwrap_or_else(|| "2.20250101.00.00".into());
        let mut continuation = extract_live_chat_continuation(&html)
            .ok_or_else(|| ConnectorError::Connection("Активный чат трансляции не найден на странице YouTube".into()))?;

        self.emit_status(tx, ConnectorState::Connected).await;
        info!("connected to YouTube Live Innertube chat ({watch_url})");

        let video_id = extract_video_id(target)
            .or_else(|| extract_quoted_field(&html, "\"videoId\":\""));
        if let Some(count) = parse_youtube_html_viewers(&html) {
            let _ = tx
                .send(ChatEvent::ViewerCountUpdated {
                    connector_id: self.config.id.clone(),
                    platform: Platform::YouTube,
                    channel: self.config.channel.clone(),
                    count,
                    is_live: true,
                    is_test: false,
                })
                .await;
        }
        let mut last_viewer_poll = Instant::now();
        let meta_endpoint =
            format!("https://www.youtube.com/youtubei/v1/updated_metadata?key={api_key}");

        let mut seen: HashSet<String> = HashSet::new();
        let endpoint = format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}");

        loop {
            if let Some(ref vid) = video_id
                && last_viewer_poll.elapsed() >= Duration::from_secs(30)
            {
                last_viewer_poll = Instant::now();
                let meta_body = serde_json::json!({
                    "context": {
                        "client": {
                            "clientName": "WEB",
                            "clientVersion": client_version
                        }
                    },
                    "videoId": vid
                });
                if let Ok(mres) = client.post(&meta_endpoint).json(&meta_body).send().await
                    && mres.status().is_success()
                    && let Ok(mjson) = mres.json::<serde_json::Value>().await
                    && let Some(count) = parse_youtube_updated_metadata_viewers(&mjson)
                {
                    let _ = tx
                        .send(ChatEvent::ViewerCountUpdated {
                            connector_id: self.config.id.clone(),
                            platform: Platform::YouTube,
                            channel: self.config.channel.clone(),
                            count,
                            is_live: true,
                            is_test: false,
                        })
                        .await;
                }
            }

            let body = serde_json::json!({
                "context": {
                    "client": {
                        "clientName": "WEB",
                        "clientVersion": client_version
                    }
                },
                "continuation": continuation
            });

            let res = client
                .post(&endpoint)
                .json(&body)
                .send()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;

            if !res.status().is_success() {
                warn!("YouTube Innertube returned HTTP {}", res.status());
                return Err(ConnectorError::Connection(format!(
                    "YouTube Innertube HTTP {}",
                    res.status()
                )));
            }

            let json: serde_json::Value = res
                .json()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;

            let emotes = self.emotes.read().await;
            let (events, next_token, timeout_ms) =
                parse_innertube_chat_response(&json, target, &emotes);
            drop(emotes);

            for ev in events {
                let id = match &ev {
                    ChatEvent::Message(m) => Some(m.id.clone()),
                    ChatEvent::Donation(d) => Some(d.id.clone()),
                    _ => None,
                };
                if let Some(eid) = id
                    && !seen.insert(eid)
                {
                    continue;
                }
                if tx.send(ev).await.is_err() {
                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                }
            }

            if let Some(tok) = next_token {
                continuation = tok;
            }

            tokio::select! {
                _ = cancel.cancelled() => {
                    self.emit_status(tx, ConnectorState::Disconnected).await;
                    return Ok(());
                }
                _ = tokio::time::sleep(Duration::from_millis(timeout_ms.clamp(1500, 10_000))) => {}
            }
        }
    }

    async fn run_data_api(
        &self,
        client: &reqwest::Client,
        target: &str,
        api_key: &str,
        tx: &mpsc::Sender<ChatEvent>,
        cancel: &CancellationToken,
    ) -> Result<(), ConnectorError> {
        let video_id = extract_video_id(target);
        let chat_id = if let Some(ref vid) = video_id {
            let meta_url = format!(
                "https://www.googleapis.com/youtube/v3/videos?part=liveStreamingDetails&id={vid}&key={api_key}"
            );
            let res = client
                .get(&meta_url)
                .send()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;
            let meta: VideosApiResponse = res
                .json()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;
            let details = meta
                .items
                .into_iter()
                .find_map(|i| i.live_streaming_details)
                .ok_or_else(|| ConnectorError::Connection("У этого видео нет активного live chat".into()))?;
            if let Some(count) = details
                .concurrent_viewers
                .as_deref()
                .and_then(|s| s.parse::<u64>().ok())
            {
                let _ = tx
                    .send(ChatEvent::ViewerCountUpdated {
                        connector_id: self.config.id.clone(),
                        platform: Platform::YouTube,
                        channel: self.config.channel.clone(),
                        count,
                        is_live: true,
                        is_test: false,
                    })
                    .await;
            }
            details
                .active_live_chat_id
                .ok_or_else(|| ConnectorError::Connection("У этого видео нет активного live chat".into()))?
        } else {
            target.to_owned()
        };

        let mut last_viewer_poll = Instant::now();
        let mut page_token: Option<String> = None;
        let mut seen: HashSet<String> = HashSet::new();
        let mut connected = false;

        loop {
            if let Some(ref vid) = video_id
                && last_viewer_poll.elapsed() >= Duration::from_secs(30)
            {
                last_viewer_poll = Instant::now();
                let meta_url = format!(
                    "https://www.googleapis.com/youtube/v3/videos?part=liveStreamingDetails&id={vid}&key={api_key}"
                );
                if let Ok(mres) = client.get(&meta_url).send().await
                    && mres.status().is_success()
                    && let Ok(meta) = mres.json::<VideosApiResponse>().await
                    && let Some(count) = meta
                        .items
                        .into_iter()
                        .find_map(|i| i.live_streaming_details.and_then(|d| d.concurrent_viewers))
                        .and_then(|s| s.parse::<u64>().ok())
                {
                    let _ = tx
                        .send(ChatEvent::ViewerCountUpdated {
                            connector_id: self.config.id.clone(),
                            platform: Platform::YouTube,
                            channel: self.config.channel.clone(),
                            count,
                            is_live: true,
                            is_test: false,
                        })
                        .await;
                }
            }

            let mut url = format!(
                "https://www.googleapis.com/youtube/v3/liveChat/messages?liveChatId={chat_id}&part=snippet,authorDetails&key={api_key}"
            );
            if let Some(ref pt) = page_token {
                url.push_str(&format!("&pageToken={pt}"));
            }

            let res = client
                .get(&url)
                .send()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;

            if !res.status().is_success() {
                return Err(ConnectorError::AuthFailed {
                    platform: "YouTube".into(),
                    reason: format!("YouTube API returned HTTP {}", res.status()),
                });
            }

            if !connected {
                self.emit_status(tx, ConnectorState::Connected).await;
                connected = true;
            }

            let body: YouTubeListResponse = res
                .json()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;
            page_token = body.next_page_token;

            for item in body.items {
                if !seen.insert(item.id.clone()) {
                    continue;
                }
                let roles = AuthorRoles {
                    broadcaster: item.author_details.is_chat_owner,
                    moderator: item.author_details.is_chat_moderator,
                    vip: false,
                    subscriber: item.author_details.is_chat_sponsor,
                };
                let mut badges = Vec::new();
                if roles.broadcaster {
                    badges.push(Badge {
                        id: "owner".into(),
                        label: "Host".into(),
                        icon_url: None,
                        kind: BadgeKind::Broadcaster,
                    });
                }
                if roles.moderator {
                    badges.push(Badge {
                        id: "mod".into(),
                        label: "Mod".into(),
                        icon_url: None,
                        kind: BadgeKind::Moderator,
                    });
                }
                if roles.subscriber {
                    badges.push(Badge {
                        id: "member".into(),
                        label: "Sub".into(),
                        icon_url: None,
                        kind: BadgeKind::Subscriber,
                    });
                }
                let emotes = self.emotes.read().await;
                let (segments, highlight) =
                    MessageParser::parse(&item.snippet.display_message, &emotes, &[], &roles);
                drop(emotes);

                let ev = ChatEvent::Message(Box::new(ChatMessage {
                    id: item.id,
                    platform: Platform::YouTube,
                    channel: chat_id.clone(),
                    author: Author {
                        display_name: item.author_details.display_name.clone(),
                        login: item.author_details.display_name.to_lowercase(),
                        color: None,
                        badges,
                        roles,
                    },
                    segments,
                    raw_text: item.snippet.display_message,
                    timestamp: Utc::now(),
                    reply_to: None,
                    highlight,
                    hidden: false,
                    is_test: false,
                }));
                if tx.send(ev).await.is_err() {
                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                }
            }

            let wait_ms = body.polling_interval_millis.unwrap_or(5000).max(2000);
            tokio::select! {
                _ = cancel.cancelled() => {
                    self.emit_status(tx, ConnectorState::Disconnected).await;
                    return Ok(());
                }
                _ = tokio::time::sleep(Duration::from_millis(wait_ms)) => {}
            }
        }
    }
}

#[async_trait]
impl ChatConnector for YouTubeConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::YouTube
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let target = self.config.channel.trim();
        if target.is_empty() {
            let msg = "Укажите URL трансляции, @канал/live или Video ID YouTube".to_owned();
            self.emit_status(&tx, ConnectorState::Error { message: msg.clone() })
                .await;
            return Err(ConnectorError::InvalidConfig(msg));
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) TallyChat/0.1")
            .build()
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        self.emit_status(&tx, ConnectorState::Connecting).await;

        let api_key = self.config.token.as_deref().map(str::trim).unwrap_or("");
        let result = if !api_key.is_empty() {
            self.run_data_api(&client, target, api_key, &tx, &cancel)
                .await
        } else {
            self.run_innertube(&client, target, &tx, &cancel).await
        };

        if let Err(ref err) = result {
            self.emit_status(
                &tx,
                ConnectorState::Error {
                    message: err.to_string(),
                },
            )
            .await;
        }
        result
    }
}

/// Extracts an 11-character YouTube Video ID from URLs or bare IDs.
pub fn extract_video_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.len() == 11
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Some(trimmed.to_owned());
    }
    if let Some((_, rest)) = trimmed.split_once("v=") {
        let id: String = rest.chars().take(11).collect();
        if id.len() == 11 {
            return Some(id);
        }
    }
    for marker in ["youtu.be/", "/live/", "/embed/"] {
        if let Some((_, rest)) = trimmed.split_once(marker) {
            let id: String = rest.chars().take(11).collect();
            if id.len() == 11 {
                return Some(id);
            }
        }
    }
    None
}

fn resolve_watch_url(target: &str) -> String {
    if let Some(vid) = extract_video_id(target) {
        return format!("https://www.youtube.com/watch?v={vid}");
    }
    let trimmed = target.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_owned();
    }
    let handle = trimmed.trim_start_matches('@');
    format!("https://www.youtube.com/@{handle}/live")
}

fn extract_quoted_field(haystack: &str, prefix: &str) -> Option<String> {
    let start = haystack.find(prefix)? + prefix.len();
    let rest = &haystack[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn extract_live_chat_continuation(html: &str) -> Option<String> {
    let anchor = html.find("liveChatRenderer")?;
    extract_quoted_field(&html[anchor..], "\"continuation\":\"")
}

/// Extracts concurrent viewer count from a YouTube watch page HTML payload.
pub fn parse_youtube_html_viewers(html: &str) -> Option<u64> {
    let raw = extract_quoted_field(html, "\"concurrentViewers\":\"")?;
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

/// Extracts concurrent viewer count from a YouTube Innertube `updated_metadata` JSON payload.
pub fn parse_youtube_updated_metadata_viewers(json: &serde_json::Value) -> Option<u64> {
    let actions = json.get("actions")?.as_array()?;
    for action in actions {
        let Some(vc) = action
            .get("updateViewershipAction")
            .and_then(|a| a.get("viewCount"))
            .and_then(|v| v.get("videoViewCountRenderer"))
        else {
            continue;
        };
        if let Some(runs) = vc
            .get("viewCount")
            .and_then(|v| v.get("runs"))
            .and_then(|v| v.as_array())
        {
            let text = collect_runs_text(Some(runs));
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                return Some(n);
            }
        }
        if let Some(simple) = vc
            .get("viewCount")
            .and_then(|v| v.get("simpleText"))
            .and_then(|v| v.as_str())
        {
            let digits: String = simple.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                return Some(n);
            }
        }
    }
    None
}

fn collect_runs_text(runs: Option<&Vec<serde_json::Value>>) -> String {
    let Some(items) = runs else {
        return String::new();
    };
    let mut out = String::new();
    for item in items {
        if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
            out.push_str(text);
        } else if let Some(shortcut) = item
            .get("emoji")
            .and_then(|e| e.get("shortcuts"))
            .and_then(|s| s.get(0))
            .and_then(|v| v.as_str())
        {
            out.push_str(shortcut);
        }
    }
    out
}

fn parse_yt_badges(renderer: &serde_json::Value) -> (Vec<Badge>, AuthorRoles) {
    let mut badges = Vec::new();
    let mut roles = AuthorRoles::default();
    let Some(list) = renderer.get("authorBadges").and_then(|v| v.as_array()) else {
        return (badges, roles);
    };
    for entry in list {
        let Some(b) = entry.get("liveChatAuthorBadgeRenderer") else {
            continue;
        };
        let tooltip = b.get("tooltip").and_then(|v| v.as_str()).unwrap_or("");
        let icon_url = b
            .get("customThumbnail")
            .and_then(|c| c.get("thumbnails"))
            .and_then(|t| t.get(0))
            .and_then(|u| u.get("url"))
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        let lower = tooltip.to_lowercase();
        let kind = if lower.contains("owner") || lower.contains("владелец") {
            roles.broadcaster = true;
            BadgeKind::Broadcaster
        } else if lower.contains("moderator") || lower.contains("модератор") {
            roles.moderator = true;
            BadgeKind::Moderator
        } else if lower.contains("member") || lower.contains("спонсор") {
            roles.subscriber = true;
            BadgeKind::Subscriber
        } else {
            BadgeKind::Custom
        };
        badges.push(Badge {
            id: kind_to_id(kind).into(),
            label: tooltip.to_owned(),
            icon_url,
            kind,
        });
    }
    (badges, roles)
}

fn kind_to_id(kind: BadgeKind) -> &'static str {
    match kind {
        BadgeKind::Broadcaster => "owner",
        BadgeKind::Moderator => "moderator",
        BadgeKind::Vip => "vip",
        BadgeKind::Subscriber => "member",
        BadgeKind::Founder => "founder",
        BadgeKind::Partner => "partner",
        BadgeKind::Custom => "custom",
    }
}

/// Parses a YouTube Innertube `get_live_chat` JSON payload into normalized chat events.
pub fn parse_innertube_chat_response(
    json: &serde_json::Value,
    channel: &str,
    emotes: &EmoteMap,
) -> (Vec<ChatEvent>, Option<String>, u64) {
    let mut events = Vec::new();
    let cont_root = json
        .get("continuationContents")
        .and_then(|v| v.get("liveChatContinuation"));

    if let Some(actions) = cont_root
        .and_then(|v| v.get("actions"))
        .and_then(|v| v.as_array())
    {
        for action in actions {
            let Some(item) = action
                .get("addChatItemAction")
                .and_then(|v| v.get("item"))
            else {
                continue;
            };

            if let Some(r) = item.get("liveChatTextMessageRenderer") {
                let id = r
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| Uuid::new_v4().to_string());
                let author_name = r
                    .get("authorName")
                    .and_then(|v| v.get("simpleText"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("YouTube user")
                    .to_owned();
                let raw_text = collect_runs_text(
                    r.get("message")
                        .and_then(|m| m.get("runs"))
                        .and_then(|v| v.as_array()),
                );
                let (badges, roles) = parse_yt_badges(r);
                let (segments, highlight) =
                    MessageParser::parse(&raw_text, emotes, &[], &roles);
                events.push(ChatEvent::Message(Box::new(ChatMessage {
                    id,
                    platform: Platform::YouTube,
                    channel: channel.to_owned(),
                    author: Author {
                        display_name: author_name.clone(),
                        login: author_name.to_lowercase(),
                        color: None,
                        badges,
                        roles,
                    },
                    segments,
                    raw_text,
                    timestamp: Utc::now(),
                    reply_to: None,
                    highlight,
                    hidden: false,
                    is_test: false,
                })));
            } else if let Some(p) = item.get("liveChatPaidMessageRenderer") {
                let id = p
                    .get("id")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| Uuid::new_v4().to_string());
                let sender = p
                    .get("authorName")
                    .and_then(|v| v.get("simpleText"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("SuperChat")
                    .to_owned();
                let amount_str = p
                    .get("purchaseAmountText")
                    .and_then(|v| v.get("simpleText"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("0");
                let digits: String = amount_str
                    .chars()
                    .filter(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let amount = digits.parse::<f64>().unwrap_or(0.0);
                let message = collect_runs_text(
                    p.get("message")
                        .and_then(|m| m.get("runs"))
                        .and_then(|v| v.as_array()),
                );
                events.push(ChatEvent::Donation(DonationEvent {
                    id,
                    platform: Platform::YouTube,
                    sender,
                    amount,
                    currency: "SC".into(),
                    message,
                    timestamp: Utc::now(),
                    is_test: false,
                }));
            }
        }
    }

    let first_cont = cont_root
        .and_then(|v| v.get("continuations"))
        .and_then(|v| v.get(0));
    let next_token = first_cont
        .and_then(|c| {
            c.get("invalidationContinuationData")
                .or_else(|| c.get("timedContinuationData"))
        })
        .and_then(|d| d.get("continuation"))
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let timeout_ms = first_cont
        .and_then(|c| {
            c.get("invalidationContinuationData")
                .or_else(|| c.get("timedContinuationData"))
        })
        .and_then(|d| d.get("timeoutMs"))
        .and_then(|v| v.as_u64())
        .unwrap_or(3000);

    (events, next_token, timeout_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_video_id_from_all_url_shapes() {
        assert_eq!(extract_video_id("dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(
            extract_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=5s").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_video_id("https://youtu.be/dQw4w9WgXcQ").as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert_eq!(
            extract_video_id("https://www.youtube.com/live/dQw4w9WgXcQ?feature=share").as_deref(),
            Some("dQw4w9WgXcQ")
        );
    }

    #[test]
    fn parses_innertube_text_and_superchat() {
        let payload = serde_json::json!({
            "continuationContents": {
                "liveChatContinuation": {
                    "actions": [
                        {
                            "addChatItemAction": {
                                "item": {
                                    "liveChatTextMessageRenderer": {
                                        "id": "yt-1",
                                        "authorName": { "simpleText": "ModUser" },
                                        "message": { "runs": [{ "text": "Привет из YouTube" }] },
                                        "authorBadges": [{
                                            "liveChatAuthorBadgeRenderer": {
                                                "tooltip": "Moderator"
                                            }
                                        }]
                                    }
                                }
                            }
                        },
                        {
                            "addChatItemAction": {
                                "item": {
                                    "liveChatPaidMessageRenderer": {
                                        "id": "yt-sc-1",
                                        "authorName": { "simpleText": "Supporter" },
                                        "purchaseAmountText": { "simpleText": "$5.00" },
                                        "message": { "runs": [{ "text": "Спасибо за стрим" }] }
                                    }
                                }
                            }
                        }
                    ],
                    "continuations": [{
                        "timedContinuationData": {
                            "continuation": "next-tok",
                            "timeoutMs": 2500
                        }
                    }]
                }
            }
        });

        let (events, next, timeout) =
            parse_innertube_chat_response(&payload, "live", &EmoteMap::new());
        assert_eq!(events.len(), 2);
        assert_eq!(next.as_deref(), Some("next-tok"));
        assert_eq!(timeout, 2500);
        assert!(matches!(&events[0], ChatEvent::Message(m) if m.author.roles.moderator));
        assert!(matches!(&events[1], ChatEvent::Donation(d) if (d.amount - 5.0).abs() < 0.01));
    }

    #[test]
    fn parses_youtube_viewer_counts_from_html_and_metadata() {
        let html = r#"{"liveStreamingDetails":{"concurrentViewers":"1284"}}"#;
        assert_eq!(parse_youtube_html_viewers(html), Some(1284));

        let meta = serde_json::json!({
            "actions": [{
                "updateViewershipAction": {
                    "viewCount": {
                        "videoViewCountRenderer": {
                            "viewCount": {
                                "runs": [{ "text": "2 450" }, { "text": " зрителей" }]
                            }
                        }
                    }
                }
            }]
        });
        assert_eq!(parse_youtube_updated_metadata_viewers(&meta), Some(2450));
    }
}
