use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use tally_core::{
    Author, AuthorRoles, Badge, BadgeKind, ChannelEvent, ChannelEventKind, ChatConnector,
    ChatEvent, ChatMessage, ConnectorConfig, ConnectorError, ConnectorState, ConnectorStatus,
    DonationEvent, EmoteMap, EventAudience, MessageParser, ModerationActionKind, ModerationEvent,
    Platform,
};
use tokio::sync::{mpsc, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

struct SampleLine {
    platform: Platform,
    author: &'static str,
    color: &'static str,
    broadcaster: bool,
    moderator: bool,
    vip: bool,
    subscriber: bool,
    text: &'static str,
}

const SAMPLE_LINES: &[SampleLine] = &[
    SampleLine {
        platform: Platform::Twitch,
        author: "nordic_pixel",
        color: "#E0912B",
        broadcaster: false,
        moderator: false,
        vip: false,
        subscriber: true,
        text: "Звук сегодня ровный, микрофон не клипует.",
    },
    SampleLine {
        platform: Platform::YouTube,
        author: "katya_dev",
        color: "#2FA866",
        broadcaster: false,
        moderator: true,
        vip: false,
        subscriber: false,
        text: "Закрепил ссылку на таймкоды https://example.com/stream/notes/very-long-segment-for-wrapping-check",
    },
    SampleLine {
        platform: Platform::Kick,
        author: "frame_rate",
        color: "#6FA8DC",
        broadcaster: false,
        moderator: false,
        vip: true,
        subscriber: true,
        text: "@streamer какой битрейт сейчас в OBS стоит?",
    },
    SampleLine {
        platform: Platform::Twitch,
        author: "night_bot_test",
        color: "#A4A8B1",
        broadcaster: false,
        moderator: false,
        vip: false,
        subscriber: false,
        text: "!uptime",
    },
    SampleLine {
        platform: Platform::VkVideo,
        author: "alex_ru",
        color: "#D97757",
        broadcaster: true,
        moderator: false,
        vip: false,
        subscriber: false,
        text: "Смотрю со второго монитора, шрифт читается отлично.",
    },
];

/// Local offline broadcast simulator emitting clearly marked test traffic (`is_test: true`).
pub struct SimulatorConnector {
    config: ConnectorConfig,
    emotes: Arc<RwLock<EmoteMap>>,
}

impl SimulatorConnector {
    pub fn new(config: ConnectorConfig, emotes: Arc<RwLock<EmoteMap>>) -> Self {
        Self { config, emotes }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::Simulator,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }
}

#[async_trait]
impl ChatConnector for SimulatorConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::Simulator
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let interval_ms = self.config.simulator_interval_ms.unwrap_or(2400).max(500);
        self.emit_status(&tx, ConnectorState::Connected).await;
        let _ = tx
            .send(ChatEvent::ViewerCountUpdated {
                connector_id: self.config.id.clone(),
                platform: Platform::Simulator,
                channel: self.config.channel.clone(),
                count: 42,
                is_live: true,
                is_test: true,
            })
            .await;

        let mut index = 0usize;
        loop {
            let _ = tx
                .send(ChatEvent::ViewerCountUpdated {
                    connector_id: self.config.id.clone(),
                    platform: Platform::Simulator,
                    channel: self.config.channel.clone(),
                    count: 42 + (index % 17) as u64,
                    is_live: true,
                    is_test: true,
                })
                .await;

            let sample = &SAMPLE_LINES[index % SAMPLE_LINES.len()];
            let roles = AuthorRoles {
                broadcaster: sample.broadcaster,
                moderator: sample.moderator,
                vip: sample.vip,
                subscriber: sample.subscriber,
            };
            let mut badges = Vec::new();
            if sample.broadcaster {
                badges.push(Badge {
                    id: "broadcaster".into(),
                    label: "Host".into(),
                    icon_url: None,
                    kind: BadgeKind::Broadcaster,
                });
            }
            if sample.moderator {
                badges.push(Badge {
                    id: "moderator".into(),
                    label: "Mod".into(),
                    icon_url: None,
                    kind: BadgeKind::Moderator,
                });
            }
            if sample.vip {
                badges.push(Badge {
                    id: "vip".into(),
                    label: "VIP".into(),
                    icon_url: None,
                    kind: BadgeKind::Vip,
                });
            }
            if sample.subscriber {
                badges.push(Badge {
                    id: "subscriber".into(),
                    label: "Sub".into(),
                    icon_url: None,
                    kind: BadgeKind::Subscriber,
                });
            }

            let emotes = self.emotes.read().await;
            let (segments, parsed_highlight) =
                MessageParser::parse(sample.text, &emotes, &[], &roles);
            drop(emotes);

            let event = ChatEvent::Message(Box::new(ChatMessage {
                id: format!("sim-{}", Uuid::new_v4()),
                platform: sample.platform,
                channel: self.config.channel.clone(),
                author: Author {
                    display_name: sample.author.into(),
                    login: sample.author.to_lowercase(),
                    color: Some(sample.color.into()),
                    badges,
                    roles,
                },
                segments,
                raw_text: sample.text.into(),
                timestamp: Utc::now(),
                reply_to: None,
                highlight: parsed_highlight,
                hidden: false,
                is_test: true,
            }));

            if tx.send(event).await.is_err() {
                return Err(ConnectorError::ChannelClosed("engine dropped".into()));
            }

            if index == 2 || (index > 2 && index.is_multiple_of(8)) {
                let raid = ChatEvent::ChannelEvent(ChannelEvent {
                    id: format!("sim-raid-{}", Uuid::new_v4()),
                    platform: Platform::Twitch,
                    kind: ChannelEventKind::Raid,
                    actor: "pixel_cast".into(),
                    target: Some(self.config.channel.clone()),
                    count: Some(34),
                    message: "Рейд от pixel_cast: 34 зрителей".into(),
                    audience: EventAudience::Public,
                    timestamp: Utc::now(),
                    is_test: true,
                });
                if tx.send(raid).await.is_err() {
                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                }
            }

            if index == 3 || (index > 3 && index.is_multiple_of(9)) {
                let mod_ev = ChatEvent::Moderation(ModerationEvent {
                    id: format!("sim-mod-{}", Uuid::new_v4()),
                    platform: Platform::Twitch,
                    channel: self.config.channel.clone(),
                    kind: ModerationActionKind::UserTimedOut,
                    target_user: Some("spam_test_user".into()),
                    moderator: Some("katya_dev".into()),
                    duration_secs: Some(60),
                    reason: "Таймаут spam_test_user на 60 сек (только в консоли)".into(),
                    audience: EventAudience::StreamerOnly,
                    timestamp: Utc::now(),
                    is_test: true,
                });
                if tx.send(mod_ev).await.is_err() {
                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                }
            }

            if index == 4 || (index > 4 && index.is_multiple_of(7)) {
                let donation = ChatEvent::Donation(DonationEvent {
                    id: format!("sim-don-{}", Uuid::new_v4()),
                    platform: Platform::DonationAlerts,
                    sender: "test_supporter".into(),
                    amount: 250.0,
                    currency: "RUB".into(),
                    message: "Тестовая строка доната в чате.".into(),
                    timestamp: Utc::now(),
                    is_test: true,
                });
                if tx.send(donation).await.is_err() {
                    return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                }
            }

            index = index.wrapping_add(1);
            tokio::select! {
                _ = cancel.cancelled() => {
                    self.emit_status(&tx, ConnectorState::Disconnected).await;
                    return Ok(());
                }
                _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn simulator_emits_test_message_and_stops_on_cancel() {
        let cfg = ConnectorConfig {
            id: "sim-1".into(),
            platform: Platform::Simulator,
            label: "Local Simulator".into(),
            channel: "local".into(),
            token: None,
            client_id: None,
            enabled: true,
            simulator_interval_ms: Some(500),
        };
        let connector = SimulatorConnector::new(cfg, Arc::new(RwLock::new(EmoteMap::new())));
        let (tx, mut rx) = mpsc::channel(16);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();

        let handle = tokio::spawn(async move { connector.run(tx, cancel_clone).await });

        let mut saw_message = false;
        while let Some(ev) = rx.recv().await {
            if let ChatEvent::Message(msg) = ev {
                assert!(msg.is_test);
                saw_message = true;
                cancel.cancel();
                break;
            }
        }

        assert!(saw_message);
        let _ = handle.await;
    }
}
