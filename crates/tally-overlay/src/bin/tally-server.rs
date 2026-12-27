use std::path::PathBuf;

use tally_engine::{default_config_path, AppEngine};
use tally_overlay::serve;
use tokio_util::sync::CancellationToken;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Ring provider avoids requiring CMake/NASM for aws-lc-rs on Windows builds.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tally_core=debug,tally_connectors=debug".into()),
        )
        .init();

    let config_path = std::env::var_os("TALLY_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(default_config_path);
    let static_dir = std::env::var_os("TALLY_STATIC_DIR").map(PathBuf::from);

    let engine = AppEngine::new(config_path)?;
    engine.spawn_emote_preload();
    engine.start_enabled_connectors().await;

    let port = std::env::var("TALLY_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(engine.snapshot().await.config.overlay.port);

    let cancel = CancellationToken::new();
    let cancel_sig = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            info!("shutdown signal received");
            cancel_sig.cancel();
        }
    });

    serve(engine.clone(), port, static_dir, cancel).await?;
    engine.shutdown().await;
    Ok(())
}
