//! SignalR-compatible WebSocket notifications hub at /hubs/notifications.
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use smtp4dev_core::runtime::AppState;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

const RS: char = '\u{1e}';

pub async fn negotiate(State(_state): State<Arc<AppState>>, Query(_q): Query<HashMap<String, String>>) -> Response {
    let id = Uuid::new_v4().simple().to_string();
    let body = json!({
        "negotiateVersion": 1,
        "connectionId": id,
        "connectionToken": id,
        "availableTransports": [
            {"transport": "WebSockets", "transferFormats": ["Text", "Binary"]}
        ]
    });
    let mut resp = Response::new(axum::body::Body::from(serde_json::to_vec(&body).unwrap_or_default()));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
    resp
}

pub async fn websocket(State(state): State<Arc<AppState>>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| hub_socket(socket, state))
}

async fn hub_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let mut events = state.subscribe();
    // SignalR JSON protocol handshake: client sends {"protocol":"json","version":1}\x1e; server responds {}.
    let handshake = tokio::time::timeout(std::time::Duration::from_secs(15), receiver.next()).await;
    match handshake {
        Ok(Some(Ok(Message::Text(text)))) => {
            let first = text.split(RS).next().unwrap_or("");
            let v: Value = serde_json::from_str(first).unwrap_or(Value::Null);
            let protocol = v.get("protocol").and_then(Value::as_str).unwrap_or("json");
            if !protocol.eq_ignore_ascii_case("json") {
                let err = format!("{{\"error\":\"The protocol '{protocol}' is not supported.\"}}{RS}");
                let _ = sender.send(Message::Text(err.into())).await;
                let _ = sender.close().await;
                return;
            }
            if sender.send(Message::Text(format!("{{}}{RS}").into())).await.is_err() { return; }
            // Process any additional frames bundled in the handshake text.
            if let Some(rest) = text.split_once(RS).map(|(_, r)| r) {
                for frame in rest.split(RS) {
                    if let Some(reply) = handle_client_frame(frame) {
                        if sender.send(Message::Text(reply.into())).await.is_err() { return; }
                    }
                }
            }
        }
        _ => return,
    }
    loop {
        tokio::select! {
            incoming = receiver.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        for frame in text.split(RS) {
                            if let Some(reply) = handle_client_frame(frame) {
                                if sender.send(Message::Text(reply.into())).await.is_err() { return; }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if sender.send(Message::Pong(data)).await.is_err() { return; }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
            ev = events.recv() => {
                match ev {
                    Ok(ev) => {
                        let msg = json!({"type": 1, "target": ev.event, "arguments": ev.args});
                        let frame = format!("{}{}", serde_json::to_string(&msg).unwrap_or_default(), RS);
                        if sender.send(Message::Text(frame.into())).await.is_err() { break; }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

fn handle_client_frame(frame: &str) -> Option<String> {
    let frame = frame.trim();
    if frame.is_empty() { return None; }
    let v: Value = serde_json::from_str(frame).ok()?;
    let typ = v.get("type").and_then(Value::as_i64)?;
    match typ {
        6 => None, // SignalR keepalive ping; the server does not echo it.
        7 => None, // close
        _ => None,
    }
}

pub fn unauthorized() -> Response {
    let mut resp = (StatusCode::UNAUTHORIZED, "Login required").into_response();
    resp.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"smtp4dev\""));
    resp
}
