use std::collections::HashSet;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use tally_core::{
    ChatConnector, ChatEvent, ConnectorConfig, ConnectorError, ConnectorState, ConnectorStatus,
    DonationEvent, Platform,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const DA_ALERTS_URL: &str = "https://www.donationalerts.com/api/v1/alerts/donations";

#[derive(Debug, Deserialize)]
struct DaResponse {
    #[serde(default)]
    data: Vec<DaDonationItem>,
}

#[derive(Debug, Deserialize)]
struct DaDonationItem {
    id: i64,
    #[serde(default)]
    username: String,
    #[serde(default)]
    amount: f64,
    #[serde(default)]
    currency: String,
    #[serde(default)]
    message: String,
}

/// Polls DonationAlerts donations API using a user-supplied OAuth Bearer token.
pub struct DonationAlertsConnector {
    config: ConnectorConfig,
}

impl DonationAlertsConnector {
    pub fn new(config: ConnectorConfig) -> Self {
        Self { config }
    }

    async fn emit_status(&self, tx: &mpsc::Sender<ChatEvent>, state: ConnectorState) {
        let _ = tx
            .send(ChatEvent::ConnectionChanged(ConnectorStatus {
                connector_id: self.config.id.clone(),
                platform: Platform::DonationAlerts,
                channel: self.config.channel.clone(),
                state,
                updated_at: Utc::now(),
            }))
            .await;
    }
}

#[async_trait]
impl ChatConnector for DonationAlertsConnector {
    fn id(&self) -> &str {
        &self.config.id
    }

    fn platform(&self) -> Platform {
        Platform::DonationAlerts
    }

    async fn run(
        &self,
        tx: mpsc::Sender<ChatEvent>,
        cancel: CancellationToken,
    ) -> Result<(), ConnectorError> {
        let token = self.config.token.as_deref().map(str::trim).unwrap_or("");
        if token.is_empty() {
            let msg = "DonationAlerts requires OAuth access token".to_owned();
            self.emit_status(&tx, ConnectorState::Error { message: msg.clone() })
                .await;
            return Err(ConnectorError::InvalidConfig(msg));
        }

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        self.emit_status(&tx, ConnectorState::Connecting).await;
        let mut seen: HashSet<i64> = HashSet::new();
        let mut primed = false;

        loop {
            let res = match client
                .get(DA_ALERTS_URL)
                .bearer_auth(token)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    self.emit_status(
                        &tx,
                        ConnectorState::Error {
                            message: err.to_string(),
                        },
                    )
                    .await;
                    return Err(ConnectorError::Connection(err.to_string()));
                }
            };

            if !res.status().is_success() {
                let msg = format!("DonationAlerts API returned HTTP {}", res.status());
                self.emit_status(&tx, ConnectorState::Error { message: msg.clone() })
                    .await;
                return Err(ConnectorError::AuthFailed {
                    platform: "DonationAlerts".into(),
                    reason: msg,
                });
            }

            let payload: DaResponse = res
                .json()
                .await
                .map_err(|e| ConnectorError::Connection(e.to_string()))?;

            if !primed {
                // Skip historical donations on initial connect so OBS does not replay old alerts.
                for item in payload.data {
                    seen.insert(item.id);
                }
                primed = true;
                self.emit_status(&tx, ConnectorState::Connected).await;
            } else {
                for item in payload.data.into_iter().rev() {
                    if !seen.insert(item.id) {
                        continue;
                    }
                    let ev = ChatEvent::Donation(DonationEvent {
                        id: format!("da-{}", item.id),
                        platform: Platform::DonationAlerts,
                        sender: if item.username.is_empty() {
                            "Anonymous".into()
                        } else {
                            item.username
                        },
                        amount: item.amount,
                        currency: if item.currency.is_empty() {
                            "RUB".into()
                        } else {
                            item.currency
                        },
                        message: item.message,
                        timestamp: Utc::now(),
                        is_test: false,
                    });
                    if tx.send(ev).await.is_err() {
                        return Err(ConnectorError::ChannelClosed("engine dropped".into()));
                    }
                }
            }

            tokio::select! {
                _ = cancel.cancelled() => {
                    self.emit_status(&tx, ConnectorState::Disconnected).await;
                    return Ok(());
                }
                _ = tokio::time::sleep(Duration::from_secs(6)) => {}
            }
        }
    }
}
