use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Supported streaming and chat-line sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Twitch,
    YouTube,
    Kick,
    VkVideo,
    DonationAlerts,
    Simulator,
}

impl Platform {
    /// Short broadcast badge code used in plain-text exports.
    pub fn short_code(self) -> &'static str {
        match self {
            Self::Twitch => "TW",
            Self::YouTube => "YT",
            Self::Kick => "KK",
            Self::VkVideo => "VK",
            Self::DonationAlerts => "DA",
            Self::Simulator => "SIM",
        }
    }

    /// Human-readable platform name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Twitch => "Twitch",
            Self::YouTube => "YouTube",
            Self::Kick => "Kick",
            Self::VkVideo => "VK Video Live",
            Self::DonationAlerts => "DonationAlerts",
            Self::Simulator => "Simulator",
        }
    }
}

/// Controls whether an event is visible to viewers in OBS or strictly to the streamer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventAudience {
    #[default]
    Public,
    StreamerOnly,
}

/// Semantic kind for graphical badge rendering with local SVG fallbacks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeKind {
    Broadcaster,
    Moderator,
    Vip,
    Subscriber,
    Founder,
    Partner,
    #[default]
    Custom,
}

/// Author privilege flags used for visual emphasis and filtering.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorRoles {
    pub broadcaster: bool,
    pub moderator: bool,
    pub vip: bool,
    pub subscriber: bool,
}

/// Platform badge attached to a chat message author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub id: String,
    pub label: String,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub kind: BadgeKind,
}

/// Provider for an inline emote asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmoteProvider {
    SevenTv,
    Twitch,
    Kick,
    Bttv,
    Ffz,
    YouTube,
}

/// Normalized chat author metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub display_name: String,
    pub login: String,
    pub color: Option<String>,
    pub badges: Vec<Badge>,
    pub roles: AuthorRoles,
}

/// Parsed fragment of a chat message body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MessageSegment {
    Text {
        value: String,
    },
    Emote {
        code: String,
        url: String,
        provider: EmoteProvider,
        animated: bool,
    },
    Mention {
        value: String,
    },
    Link {
        url: String,
        display: String,
    },
}

/// Reason a message should stand out in the feed and OBS overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HighlightKind {
    Keyword,
    Moderator,
    Broadcaster,
    Reply,
    Test,
}

/// Reply reference metadata when a platform provides thread context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyRef {
    pub parent_id: String,
    pub parent_author: String,
    pub preview: String,
}

/// Normalized chat message flowing through the engine and overlays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub platform: Platform,
    pub channel: String,
    pub author: Author,
    pub segments: Vec<MessageSegment>,
    pub raw_text: String,
    pub timestamp: DateTime<Utc>,
    pub reply_to: Option<ReplyRef>,
    pub highlight: Option<HighlightKind>,
    pub hidden: bool,
    pub is_test: bool,
}

/// Normalized donation chat line (no standalone alert box).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DonationEvent {
    pub id: String,
    pub platform: Platform,
    pub sender: String,
    pub amount: f64,
    pub currency: String,
    pub message: String,
    pub timestamp: DateTime<Utc>,
    pub is_test: bool,
}

/// Public or streamer-only channel lifecycle event (subs, raids, follows, cheers).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelEventKind {
    Follow,
    Subscribe,
    GiftSub,
    Raid,
    Cheer,
    Announcement,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelEvent {
    pub id: String,
    pub platform: Platform,
    pub kind: ChannelEventKind,
    pub actor: String,
    pub target: Option<String>,
    pub count: Option<u64>,
    pub message: String,
    #[serde(default)]
    pub audience: EventAudience,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub is_test: bool,
}

/// Streamer-only moderation or room-state action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationActionKind {
    MessageDeleted,
    UserTimedOut,
    UserBanned,
    RoomStateChanged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationEvent {
    pub id: String,
    pub platform: Platform,
    pub channel: String,
    pub kind: ModerationActionKind,
    pub target_user: Option<String>,
    pub moderator: Option<String>,
    pub duration_secs: Option<u64>,
    pub reason: String,
    #[serde(default)]
    pub audience: EventAudience,
    pub timestamp: DateTime<Utc>,
    #[serde(default)]
    pub is_test: bool,
}

/// Live viewer count snapshot for a connected channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelViewers {
    pub connector_id: String,
    pub platform: Platform,
    pub channel: String,
    pub label: String,
    pub count: u64,
    pub is_live: bool,
    #[serde(default)]
    pub is_test: bool,
    pub updated_at: DateTime<Utc>,
}

/// Outbound moderation command initiated by the streamer from TallyChat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModerationCommandKind {
    DeleteMessage,
    Timeout,
    Ban,
}

/// Operational notice shown inside the stream log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemNotice {
    pub id: String,
    pub platform: Option<Platform>,
    pub text: String,
    pub is_error: bool,
    pub timestamp: DateTime<Utc>,
}

/// Connection lifecycle state of a single connector instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConnectorState {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting { attempt: u32, next_retry_ms: u64 },
    Error { message: String },
}

/// Status record keyed by connector ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorStatus {
    pub connector_id: String,
    pub platform: Platform,
    pub channel: String,
    pub state: ConnectorState,
    pub updated_at: DateTime<Utc>,
}

/// Event emitted by connectors into the engine supervisor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatEvent {
    Message(Box<ChatMessage>),
    Donation(DonationEvent),
    ChannelEvent(ChannelEvent),
    Moderation(ModerationEvent),
    SystemNotice(SystemNotice),
    ConnectionChanged(ConnectorStatus),
    MessageDeleted { platform: Platform, message_id: String },
    UserTimedOut { platform: Platform, username: String },
    ViewerCountUpdated {
        connector_id: String,
        platform: Platform,
        channel: String,
        count: u64,
        is_live: bool,
        #[serde(default)]
        is_test: bool,
    },
}

/// Supported chat export formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Txt,
    Json,
}
