#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use tally_core::{
    ConnectorConfig, ExportFormat, FilterConfig, ModerationCommandKind, OverlayConfig, Platform,
    UiScale, UiTheme,
};
use tally_engine::{default_config_path, AppEngine, EngineSnapshot};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

const GITHUB_REPO_URL: &str = "https://github.com/thedreamty/tallychat";

struct AppState {
    engine: AppEngine,
    cancel: Arc<Mutex<CancellationToken>>,
}

#[tauri::command]
fn open_github_repo() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", GITHUB_REPO_URL])
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(GITHUB_REPO_URL)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(GITHUB_REPO_URL)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
async fn get_snapshot(state: State<'_, AppState>) -> Result<EngineSnapshot, String> {
    Ok(state.engine.snapshot().await)
}

#[tauri::command]
async fn add_channel(
    state: State<'_, AppState>,
    channel: ConnectorConfig,
) -> Result<ConnectorConfig, String> {
    state
        .engine
        .add_channel(channel)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_channel(
    state: State<'_, AppState>,
    channel: ConnectorConfig,
) -> Result<(), String> {
    state
        .engine
        .update_channel(channel)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn remove_channel(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .remove_channel(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn connect_channel(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .connect_channel(&id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn disconnect_channel(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.engine.disconnect_channel(&id).await;
    Ok(())
}

#[tauri::command]
async fn update_filters(
    state: State<'_, AppState>,
    filters: FilterConfig,
) -> Result<(), String> {
    state
        .engine
        .update_filters(filters)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_overlay(
    state: State<'_, AppState>,
    overlay: OverlayConfig,
) -> Result<(), String> {
    state
        .engine
        .update_overlay(overlay)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    ui_theme: UiTheme,
    always_on_top: bool,
    compact_mode: bool,
    ui_scale: UiScale,
) -> Result<(), String> {
    state
        .engine
        .set_preferences(ui_theme, always_on_top, compact_mode, ui_scale)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(always_on_top);
    }
    Ok(())
}

#[tauri::command]
async fn pin_message(
    state: State<'_, AppState>,
    message_id: String,
) -> Result<tally_core::ChatMessage, String> {
    state
        .engine
        .pin_message(&message_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn unpin_message(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.unpin_message().await;
    Ok(())
}

#[tauri::command]
async fn hide_message(state: State<'_, AppState>, message_id: String) -> Result<(), String> {
    state.engine.hide_message(&message_id).await;
    Ok(())
}

#[tauri::command]
async fn mute_author(state: State<'_, AppState>, username: String) -> Result<(), String> {
    state
        .engine
        .mute_author(&username)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.clear_history().await;
    Ok(())
}

#[tauri::command]
async fn send_chat_message(
    state: State<'_, AppState>,
    channel_id: String,
    text: String,
) -> Result<(), String> {
    state
        .engine
        .send_chat_message(&channel_id, text)
        .await
        .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn moderate_chat(
    state: State<'_, AppState>,
    platform: Platform,
    channel: String,
    action: ModerationCommandKind,
    message_id: Option<String>,
    username: Option<String>,
    duration_secs: Option<u64>,
    reason: Option<String>,
    is_test: bool,
) -> Result<(), String> {
    state
        .engine
        .moderate_chat(
            platform,
            &channel,
            action,
            message_id,
            username,
            duration_secs,
            reason,
            is_test,
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_test_message(
    state: State<'_, AppState>,
    platform: Platform,
    author: String,
    text: String,
) -> Result<(), String> {
    state
        .engine
        .send_test_message(platform, author, text)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_chat(state: State<'_, AppState>, format: ExportFormat) -> Result<String, String> {
    Ok(state.engine.export_chat(format).await)
}

fn main() {
    // Ring provider avoids requiring CMake/NASM for aws-lc-rs on Windows builds.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            tracing::error!("failed to start Tokio runtime: {err}");
            return;
        }
    };

    let _guard = runtime.enter();
    let config_path = default_config_path();
    let engine = match AppEngine::new(config_path) {
        Ok(e) => e,
        Err(err) => {
            tracing::error!("failed to initialize TallyChat engine: {err}");
            return;
        }
    };

    engine.spawn_emote_preload();
    let cancel = CancellationToken::new();
    let cancel_srv = cancel.clone();
    let engine_srv = engine.clone();
    let engine_start = engine.clone();

    runtime.spawn(async move {
        engine_start.start_enabled_connectors().await;
        let port = engine_srv.snapshot().await.config.overlay.port;
        if let Err(err) = tally_overlay::serve(engine_srv, port, None, cancel_srv).await {
            tracing::error!("OBS overlay server failed: {err}");
        }
    });

    let state = AppState {
        engine: engine.clone(),
        cancel: Arc::new(Mutex::new(cancel)),
    };

    let result = tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();
            let mut rx = engine.subscribe();
            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(ev) => {
                            let _ = handle.emit("tally://event", &ev);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            add_channel,
            update_channel,
            remove_channel,
            connect_channel,
            disconnect_channel,
            update_filters,
            update_overlay,
            update_preferences,
            pin_message,
            unpin_message,
            hide_message,
            mute_author,
            clear_history,
            send_chat_message,
            moderate_chat,
            send_test_message,
            export_chat,
            open_github_repo,
        ])
        .build(tauri::generate_context!());

    match result {
        Ok(app) => {
            app.run(|app_handle, event| {
                if let tauri::RunEvent::Exit = event {
                    let state = app_handle.state::<AppState>();
                    let cancel_arc = Arc::clone(&state.cancel);
                    let engine_exit = state.engine.clone();
                    let _ = std::thread::spawn(move || {
                        if let Ok(tok) = cancel_arc.try_lock() {
                            tok.cancel();
                        }
                        let _ = engine_exit;
                    })
                    .join();
                }
            });
        }
        Err(err) => {
            tracing::error!("failed to build Tauri application: {err}");
        }
    }
}
