use thiserror::Error;

/// Error returned by a platform connector during setup or message streaming.
#[derive(Debug, Error)]
pub enum ConnectorError {
    #[error("invalid connector configuration: {0}")]
    InvalidConfig(String),
    #[error("authentication failed for {platform}: {reason}")]
    AuthFailed { platform: String, reason: String },
    #[error("connection failed: {0}")]
    Connection(String),
    #[error("rate limited by platform; retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },
    #[error("channel dispatch failed: {0}")]
    ChannelClosed(String),
}
