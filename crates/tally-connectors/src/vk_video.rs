use async_trait::async_trait;
use chrono::Utc;
use tally_core::{
    ChatConnector, ChatEvent, ConnectorConfig, ConnectorError, ConnectorState, ConnectorStatus,
    Platform,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// VK Video Live adapter stub reporting honest requirement errors until API token is configured.
pub struct VkVideoConnector {
    config: ConnectorConfig,
}

impl VkVideoConnector {
    pub fn new(config: ConnectorConfig) -> Self {
        Self { config }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::VkVideo,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }
}

#[async_trait]
impl ChatConnector for VkVideoConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::VkVideo
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        _cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let channel = self.config.channel.trim();
        let token = self.config.token.as_deref().map(str::trim).unwrap_or("");
        let msg = if channel.is_empty() || token.is_empty() {
            "VK Video Live requires channel slug and Centrifugo/API access token".to_owned()
        } else {
            "VK Video Live live WebSocket endpoint requires an authenticated dev app token; connection was not faked.".to_owned()
        };
        self.emit_status(&tx, ConnectorState::Error { message: msg.clone() })
            .await;
        Err(ConnectorError::InvalidConfig(msg))
    }
}
