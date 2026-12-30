//! HTTP and WebSocket front end built on Axum.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use red_tetris_protocol::{ClientMessage, ServerMessage};
use serde_json::json;

use crate::hub::Hub;

#[derive(Clone)]
pub struct AppState {
    pub hub: Arc<Hub>,
    pub client_dir: PathBuf,
}

pub struct Config {
    pub port: u16,
    pub client_dir: PathBuf,
}

pub fn router(client_dir: PathBuf, hub: Arc<Hub>) -> Router {
    let state = AppState { hub, client_dir };
    Router::new()
        .route("/ws", get(ws_handler))
        .route("/api/health", get(health_handler))
        .route("/api/{*rest}", get(not_found_handler))
        .fallback(static_handler)
        .with_state(state)
}

pub async fn serve(config: Config) -> std::io::Result<()> {
    let hub = Hub::new();
    let app = router(config.client_dir, hub);
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("Red Tetris (Rust & WASM) listening on http://localhost:{}", config.port);
    axum::serve(listener, app).await
}

async fn ws_handler(State(state): State<AppState>, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(4096)
        .max_frame_size(4096)
        .on_upgrade(move |socket| session(state.hub, socket))
}

async fn session(hub: Arc<Hub>, socket: WebSocket) {
    let client = hub.connect();
    let (mut sink, mut stream) = socket.split();

    let writer_client = Arc::clone(&client);
    let mut writer = tokio::spawn(async move {
        loop {
            let msg = writer_client.outbox.next().await;
            if sink.send(Message::Text((*msg).clone().into())).await.is_err() {
                break;
            }
        }
    });

    let reader_hub = Arc::clone(&hub);
    let reader_client = Arc::clone(&client);
    let mut reader = tokio::spawn(async move {
        while let Some(Ok(message)) = stream.next().await {
            match message {
                Message::Text(text) => match serde_json::from_str::<ClientMessage>(&text) {
                    Ok(cmd) => reader_hub.handle(&reader_client, cmd),
                    Err(err) => reader_client.send(&ServerMessage::Error {
                        code: "BAD_MESSAGE".into(),
                        message: err.to_string(),
                    }),
                },
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    tokio::select! {
        _ = &mut writer => reader.abort(),
        _ = &mut reader => writer.abort(),
    }

    hub.disconnect(&client);
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    let stats = state.hub.stats();
    Json(json!({
        "status": "ok",
        "rooms": stats.room_count,
        "players": stats.player_count,
    }))
}

async fn not_found_handler() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

async fn static_handler(State(state): State<AppState>, uri: Uri) -> Response {
    let files = match std::fs::read_dir(&state.client_dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect::<Vec<_>>(),
        Err(_) => return not_found_handler().await,
    };

    let raw_path = uri.path().trim_start_matches('/');
    let wanted = if !raw_path.is_empty()
        && !raw_path.contains('/')
        && !raw_path.contains('\\')
        && files.iter().any(|f| f == raw_path)
    {
        raw_path
    } else if files.iter().any(|f| f == "index.html") {
        "index.html"
    } else {
        return not_found_handler().await;
    };

    let file_path = state.client_dir.join(wanted);
    let Ok(bytes) = std::fs::read(&file_path) else {
        return not_found_handler().await;
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_type(&file_path))
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from(bytes))
        .unwrap()
}

fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}
