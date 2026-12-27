use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::IntoResponse;
use futures_util::{SinkExt, StreamExt};
use tally_engine::AppEngine;
use tokio::sync::broadcast::error::RecvError;

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(engine): State<AppEngine>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, engine))
}

async fn handle_socket(socket: WebSocket, engine: AppEngine) {
    engine.register_overlay_client();
    let (mut sender, mut receiver) = socket.split();
    let mut rx = engine.subscribe();

    // Send full state snapshot on connect so overlays render current pinned messages and styles immediately.
    let snapshot = engine.snapshot().await;
    if let Ok(payload) = serde_json::to_string(&serde_json::json!({
        "kind": "snapshot",
        "data": snapshot,
    }))
        && sender.send(Message::Text(payload.into())).await.is_err()
    {
        engine.unregister_overlay_client();
        return;
    }

    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Ping(p))) => {
                        if sender.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    _ => {}
                }
            }
            event = rx.recv() => {
                match event {
                    Ok(ev) => {
                        if let Ok(json) = serde_json::to_string(&ev)
                            && sender.send(Message::Text(json.into())).await.is_err()
                        {
                            break;
                        }
                    }
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
        }
    }

    engine.unregister_overlay_client();
}
