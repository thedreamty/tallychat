#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod routes;
pub mod ws;

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::routing::{delete, get, post, put};
use axum::Router;
use tally_engine::AppEngine;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing::info;

/// Builds the Axum router exposing the chat-only OBS overlay, WebSocket stream, and local API.
pub fn build_router(engine: AppEngine, static_dir: Option<PathBuf>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let router = Router::new()
        .route("/overlay/chat", get(routes::overlay_chat))
        .route("/overlay/viewers", get(routes::overlay_viewers))
        .route("/ws", get(ws::ws_handler))
        .route("/api/health", get(routes::health))
        .route("/api/snapshot", get(routes::get_snapshot))
        .route("/api/channels", post(routes::add_channel))
        .route("/api/channels/{id}", put(routes::update_channel))
        .route("/api/channels/{id}", delete(routes::remove_channel))
        .route("/api/channels/{id}/connect", post(routes::connect_channel))
        .route(
            "/api/channels/{id}/disconnect",
            post(routes::disconnect_channel),
        )
        .route("/api/filters", put(routes::update_filters))
        .route("/api/overlay", put(routes::update_overlay))
        .route("/api/preferences", put(routes::update_preferences))
        .route("/api/messages/{id}/pin", post(routes::pin_message))
        .route("/api/messages/unpin", post(routes::unpin_message))
        .route("/api/messages/{id}/hide", post(routes::hide_message))
        .route("/api/users/mute", post(routes::mute_user))
        .route("/api/history/clear", post(routes::clear_history))
        .route("/api/chat/send", post(routes::send_chat_message))
        .route("/api/moderation/action", post(routes::moderate_chat))
        .route("/api/test/message", post(routes::send_test_message))
        .route("/api/export", get(routes::export_chat))
        .with_state(engine)
        .layer(cors);

    if let Some(dir) = static_dir {
        let index = dir.join("index.html");
        router.fallback_service(ServeDir::new(dir).not_found_service(ServeFile::new(index)))
    } else {
        router
    }
}

/// Runs the local OBS overlay and control HTTP server strictly bound to `127.0.0.1`.
pub async fn serve(
    engine: AppEngine,
    port: u16,
    static_dir: Option<PathBuf>,
    cancel: CancellationToken,
) -> Result<(), std::io::Error> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = TcpListener::bind(addr).await?;
    info!("TallyChat overlay server listening on http://{addr}");
    let router = build_router(engine, static_dir);

    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            cancel.cancelled().await;
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};

    async fn read_body_bytes(res: axum::response::Response) -> Vec<u8> {
        axum::body::to_bytes(res.into_body(), 1024 * 1024)
            .await
            .expect("body")
            .to_vec()
    }

    async fn call_app(router: &Router, req: Request<Body>) -> axum::response::Response {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let app = router.clone();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
        let path = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/");
        let raw_req = format!("{} {} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n", req.method(), path);
        tokio::io::AsyncWriteExt::write_all(&mut stream, raw_req.as_bytes())
            .await
            .expect("write");
        let mut buf = Vec::new();
        tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut buf)
            .await
            .expect("read");
        server.abort();

        let text = String::from_utf8_lossy(&buf);
        let status_code = text
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(500);
        let body = text
            .split_once("\r\n\r\n")
            .map(|(_, b)| b)
            .unwrap_or("")
            .to_owned();
        axum::response::Response::builder()
            .status(StatusCode::from_u16(status_code).expect("status"))
            .body(Body::from(body))
            .expect("res")
    }

    #[tokio::test]
    async fn health_and_chat_overlay_ok_and_alerts_removed() {
        let dir = std::env::temp_dir().join(format!("tally-ov-{}", std::process::id()));
        let engine = AppEngine::new(dir.join("config.json")).expect("engine");
        let router = build_router(engine.clone(), None);

        let health = call_app(
            &router,
            Request::builder().uri("/api/health").body(Body::empty()).expect("req"),
        )
        .await;
        assert_eq!(health.status(), StatusCode::OK);
        let health_json = String::from_utf8(read_body_bytes(health).await).expect("utf8");
        assert!(health_json.contains("\"status\":\"ok\""));

        let chat = call_app(
            &router,
            Request::builder().uri("/overlay/chat").body(Body::empty()).expect("req"),
        )
        .await;
        assert_eq!(chat.status(), StatusCode::OK);
        let html = String::from_utf8(read_body_bytes(chat).await).expect("utf8");
        assert!(html.contains("tally-feed"));

        let viewers = call_app(
            &router,
            Request::builder().uri("/overlay/viewers").body(Body::empty()).expect("req"),
        )
        .await;
        assert_eq!(viewers.status(), StatusCode::OK);
        let viewers_html = String::from_utf8(read_body_bytes(viewers).await).expect("utf8");
        assert!(viewers_html.contains("tally-viewers"));

        let alerts = call_app(
            &router,
            Request::builder().uri("/overlay/alerts").body(Body::empty()).expect("req"),
        )
        .await;
        assert_eq!(alerts.status(), StatusCode::NOT_FOUND);

        engine.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
