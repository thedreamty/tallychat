#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod buffer;
pub mod config;
pub mod error;
pub mod filter;
pub mod model;
pub mod parser;
pub mod ports;

pub use buffer::EventRingBuffer;
pub use config::{
    AppConfig, ChatAnimation, ChatLayoutMode, ConnectorConfig, FilterConfig, OverlayConfig,
    OverlayTheme, UiScale, UiTheme,
};
pub use error::ConnectorError;
pub use filter::MessageFilterEngine;
pub use model::{
    Author, AuthorRoles, Badge, BadgeKind, ChannelEvent, ChannelEventKind, ChannelViewers,
    ChatEvent, ChatMessage, ConnectorState, ConnectorStatus, DonationEvent, EmoteProvider,
    EventAudience, ExportFormat, HighlightKind, MessageSegment, ModerationActionKind,
    ModerationCommandKind, ModerationEvent, Platform, ReplyRef, SystemNotice,
};
pub use parser::{EmoteEntry, EmoteMap, MessageParser, NativeEmoteSpan};
pub use ports::ChatConnector;
