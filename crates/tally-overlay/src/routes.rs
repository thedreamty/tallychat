use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use tally_core::{
    ConnectorConfig, ConnectorState, ExportFormat, FilterConfig, ModerationCommandKind,
    OverlayConfig, Platform, UiScale, UiTheme,
};
use tally_engine::{AppEngine, EngineError};

const OVERLAY_CHAT_HTML: &str = include_str!("../assets/overlay_chat.html");
const OVERLAY_VIEWERS_HTML: &str = include_str!("../assets/overlay_viewers.html");

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    pub error: String,
}

pub fn map_engine_error(err: EngineError) -> Response {
    let status = match err {
        EngineError::ChannelNotFound(_) | EngineError::MessageNotFound(_) => StatusCode::NOT_FOUND,
        EngineError::InvalidInput(_) | EngineError::ActionFailed(_) => StatusCode::BAD_REQUEST,
        EngineError::Storage(_) | EngineError::History(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(ApiErrorBody { error: err.to_string() })).into_response()
}

pub async fn overlay_chat() -> Html<&'static str> {
    Html(OVERLAY_CHAT_HTML)
}

pub async fn overlay_viewers() -> Html<&'static str> {
    Html(OVERLAY_VIEWERS_HTML)
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub uptime_secs: u64,
    pub overlay_clients: usize,
    pub connected_channels: usize,
}

pub async fn health(State(engine): State<AppEngine>) -> Json<HealthResponse> {
    let snap = engine.snapshot().await;
    let connected_channels = snap
        .statuses
        .iter()
        .filter(|s| matches!(s.state, ConnectorState::Connected))
        .count();
    Json(HealthResponse {
        status: "ok",
        uptime_secs: snap.uptime_secs,
        overlay_clients: snap.overlay_clients,
        connected_channels,
    })
}

pub async fn get_snapshot(State(engine): State<AppEngine>) -> impl IntoResponse {
    Json(engine.snapshot().await)
}

pub async fn add_channel(
    State(engine): State<AppEngine>,
    Json(channel): Json<ConnectorConfig>,
) -> Response {
    match engine.add_channel(channel).await {
        Ok(created) => (StatusCode::CREATED, Json(created)).into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn update_channel(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
    Json(mut channel): Json<ConnectorConfig>,
) -> Response {
    channel.id = id;
    match engine.update_channel(channel).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn remove_channel(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
) -> Response {
    match engine.remove_channel(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn connect_channel(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
) -> Response {
    match engine.connect_channel(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn disconnect_channel(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
) -> Response {
    engine.disconnect_channel(&id).await;
    StatusCode::NO_CONTENT.into_response()
}

pub async fn update_filters(
    State(engine): State<AppEngine>,
    Json(filters): Json<FilterConfig>,
) -> Response {
    match engine.update_filters(filters).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn update_overlay(
    State(engine): State<AppEngine>,
    Json(overlay): Json<OverlayConfig>,
) -> Response {
    match engine.update_overlay(overlay).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct PreferencesPayload {
    pub ui_theme: UiTheme,
    pub always_on_top: bool,
    #[serde(default)]
    pub compact_mode: bool,
    #[serde(default)]
    pub ui_scale: UiScale,
}

pub async fn update_preferences(
    State(engine): State<AppEngine>,
    Json(payload): Json<PreferencesPayload>,
) -> Response {
    match engine
        .set_preferences(
            payload.ui_theme,
            payload.always_on_top,
            payload.compact_mode,
            payload.ui_scale,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn pin_message(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
) -> Response {
    match engine.pin_message(&id).await {
        Ok(msg) => (StatusCode::OK, Json(msg)).into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn unpin_message(State(engine): State<AppEngine>) -> StatusCode {
    engine.unpin_message().await;
    StatusCode::NO_CONTENT
}

pub async fn hide_message(
    State(engine): State<AppEngine>,
    Path(id): Path<String>,
) -> StatusCode {
    engine.hide_message(&id).await;
    StatusCode::NO_CONTENT
}

#[derive(Debug, Deserialize)]
pub struct MuteUserPayload {
    pub username: String,
}

pub async fn mute_user(
    State(engine): State<AppEngine>,
    Json(payload): Json<MuteUserPayload>,
) -> Response {
    match engine.mute_author(&payload.username).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

pub async fn clear_history(State(engine): State<AppEngine>) -> StatusCode {
    engine.clear_history().await;
    StatusCode::NO_CONTENT
}

#[derive(Debug, Deserialize)]
pub struct SendChatPayload {
    pub channel_id: String,
    pub text: String,
}

pub async fn send_chat_message(
    State(engine): State<AppEngine>,
    Json(payload): Json<SendChatPayload>,
) -> Response {
    match engine
        .send_chat_message(&payload.channel_id, payload.text)
        .await
    {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(err) => map_engine_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct ModerationActionPayload {
    pub platform: Platform,
    #[serde(default)]
    pub channel: String,
    pub action: ModerationCommandKind,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub duration_secs: Option<u64>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub is_test: bool,
}

pub async fn moderate_chat(
    State(engine): State<AppEngine>,
    Json(payload): Json<ModerationActionPayload>,
) -> Response {
    match engine
        .moderate_chat(
            payload.platform,
            &payload.channel,
            payload.action,
            payload.message_id,
            payload.username,
            payload.duration_secs,
            payload.reason,
            payload.is_test,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => map_engine_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct TestMessagePayload {
    pub platform: Platform,
    #[serde(default)]
    pub author: String,
    pub text: String,
}

pub async fn send_test_message(
    State(engine): State<AppEngine>,
    Json(payload): Json<TestMessagePayload>,
) -> Response {
    match engine
        .send_test_message(payload.platform, payload.author, payload.text)
        .await
    {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(err) => map_engine_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    #[serde(default = "default_export_format")]
    pub format: String,
}

fn default_export_format() -> String {
    "txt".into()
}

pub async fn export_chat(
    State(engine): State<AppEngine>,
    Query(query): Query<ExportQuery>,
) -> Response {
    let (format, content_type, filename) = if query.format.eq_ignore_ascii_case("json") {
        (ExportFormat::Json, "application/json; charset=utf-8", "tallychat-export.json")
    } else {
        (ExportFormat::Txt, "text/plain; charset=utf-8", "tallychat-export.txt")
    };
    let body = engine.export_chat(format).await;
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CONTENT_DISPOSITION,
                match filename {
                    "tallychat-export.json" => "attachment; filename=\"tallychat-export.json\"",
                    _ => "attachment; filename=\"tallychat-export.txt\"",
                },
            ),
        ],
        body,
    )
        .into_response()
}
