use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::error::ConnectorError;
use crate::model::{ChatEvent, Platform};

/// Hexagonal port implemented by every streaming platform connector.
#[async_trait]
pub trait ChatConnector: Send + Sync {
    /// Stable identifier matching `ConnectorConfig::id`.
    fn id(&self) -> &str;

    /// Platform represented by this connector.
    fn platform(&self) -> Platform;

    /// Runs the connector loop until cancelled or a fatal config error occurs.
    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError>;
}
