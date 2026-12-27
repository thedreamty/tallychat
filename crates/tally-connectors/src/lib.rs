#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod donationalerts;
pub mod emotes;
pub mod kick;
pub mod simulator;
pub mod twitch;
pub mod twitch_api;
pub mod twitch_eventsub;
pub mod vk_video;
pub mod youtube;

use std::sync::Arc;

use tally_core::{ChatConnector, ConnectorConfig, EmoteMap, Platform};
use tokio::sync::RwLock;

/// Builds the concrete connector adapter for a configured platform.
pub fn build_connector(
    config: ConnectorConfig,
    emotes: Arc<RwLock<EmoteMap>>,
) -> Box<dyn ChatConnector> {
    match config.platform {
        Platform::Twitch => Box::new(twitch::TwitchConnector::new(config, emotes)),
        Platform::Kick => Box::new(kick::KickConnector::new(config, emotes)),
        Platform::YouTube => Box::new(youtube::YouTubeConnector::new(config, emotes)),
        Platform::VkVideo => Box::new(vk_video::VkVideoConnector::new(config)),
        Platform::DonationAlerts => Box::new(donationalerts::DonationAlertsConnector::new(config)),
        Platform::Simulator => Box::new(simulator::SimulatorConnector::new(config, emotes)),
    }
}
