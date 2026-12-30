use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use red_tetris_server::hub::Hub;
use red_tetris_server::server::router;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

type WsStream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

async fn spawn_server(client_dir: PathBuf) -> String {
    let hub = Hub::new();
    let app = router(client_dir, hub);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr.to_string()
}

async fn connect_ws(addr: &str) -> WsStream {
    let (stream, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .unwrap();
    stream
}

async fn say(ws: &mut WsStream, text: &str) {
    ws.send(Message::Text(text.into())).await.unwrap();
}

async fn await_msg(ws: &mut WsStream, kind: &str, pred: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(msg)) = ws.next().await {
            if let Message::Text(text) = msg {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if val["type"].as_str() == Some(kind) && pred(&val) {
                        return val;
                    }
                }
            }
        }
        panic!("stream closed while waiting for {kind}");
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {kind}"))
}

async fn http_get(addr: &str, path: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).await.unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, head.to_owned(), body.to_owned())
}

#[tokio::test]
async fn greets_and_updates_lobby() {
    let addr = spawn_server(PathBuf::from("nowhere")).await;
    let mut watcher = connect_ws(&addr).await;
    await_msg(&mut watcher, "welcome", |_| true).await;
    await_msg(&mut watcher, "rooms", |m| m["rooms"].as_array().unwrap().is_empty()).await;

    let mut alice = connect_ws(&addr).await;
    say(&mut alice, r#"{"type":"join","room":"arena","player":"Alice"}"#).await;
    let listed = await_msg(&mut watcher, "rooms", |m| {
        !m["rooms"].as_array().unwrap().is_empty()
    })
    .await;
    assert_eq!(listed["rooms"][0]["players"], serde_json::json!(["Alice"]));

    say(&mut alice, r#"{"type":"leave"}"#).await;
    await_msg(&mut alice, "left", |_| true).await;
    await_msg(&mut watcher, "rooms", |m| m["rooms"].as_array().unwrap().is_empty()).await;
}

#[tokio::test]
async fn runs_match_between_two_players() {
    let addr = spawn_server(PathBuf::from("nowhere")).await;
    let mut alice = connect_ws(&addr).await;
    let mut bob = connect_ws(&addr).await;

    say(&mut alice, r#"{"type":"join","room":"duel","player":"Alice"}"#).await;
    await_msg(&mut alice, "state", |_| true).await;

    say(&mut bob, r#"{"type":"join","room":"duel","player":"alice"}"#).await;
    let refused = await_msg(&mut bob, "error", |_| true).await;
    assert_eq!(refused["code"], "DUPLICATE_NAME");

    say(&mut bob, r#"{"type":"join","room":"duel","player":"Bob"}"#).await;
    let joined = await_msg(&mut bob, "joined", |_| true).await;
    assert_eq!(joined["chat"].as_array().unwrap().len(), 1);

    say(&mut bob, r#"{"type":"start"}"#).await;
    let not_host = await_msg(&mut bob, "error", |_| true).await;
    assert_eq!(not_host["code"], "NOT_HOST");

    say(&mut alice, r#"{"type":"start"}"#).await;
    let state = await_msg(&mut bob, "state", |m| m["phase"] == "playing").await;
    let players = state["players"].as_array().unwrap();
    let alice_next = players.iter().find(|p| p["name"] == "Alice").unwrap()["game"]["next"]
        .as_str()
        .unwrap();
    let bob_next = players.iter().find(|p| p["name"] == "Bob").unwrap()["game"]["next"]
        .as_str()
        .unwrap();
    assert_eq!(alice_next.len(), 5);
    assert_eq!(alice_next, bob_next);

    for _ in 0..30 {
        say(&mut bob, r#"{"type":"move","action":"drop"}"#).await;
    }
    let over = await_msg(&mut alice, "state", |m| m["phase"] == "finished").await;
    assert_eq!(over["winner"], "Alice");
}

#[tokio::test]
async fn grants_win_when_opponent_disconnects() {
    let addr = spawn_server(PathBuf::from("nowhere")).await;
    let mut alice = connect_ws(&addr).await;
    {
        let mut bob = connect_ws(&addr).await;
        say(&mut alice, r#"{"type":"join","room":"duel","player":"Alice"}"#).await;
        await_msg(&mut alice, "state", |_| true).await;
        say(&mut bob, r#"{"type":"join","room":"duel","player":"Bob"}"#).await;
        await_msg(&mut bob, "joined", |_| true).await;
        say(&mut alice, r#"{"type":"start"}"#).await;
        await_msg(&mut bob, "state", |m| m["phase"] == "playing").await;
    }
    let over = await_msg(&mut alice, "state", |m| m["phase"] == "finished").await;
    assert_eq!(over["winner"], "Alice");
}

#[tokio::test]
async fn answers_malformed_and_continues() {
    let addr = spawn_server(PathBuf::from("nowhere")).await;
    let mut alice = connect_ws(&addr).await;
    for bad in ["not json", r#"{"type":"addBot","difficulty":{}}"#] {
        say(&mut alice, bad).await;
        let problem = await_msg(&mut alice, "error", |_| true).await;
        assert_eq!(problem["code"], "BAD_MESSAGE");
    }
    say(&mut alice, r#"{"type":"join","room":"arena","player":"Alice"}"#).await;
    await_msg(&mut alice, "joined", |_| true).await;
}

#[tokio::test]
async fn serves_client_and_blocks_traversal() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("red-tetris-v4-test-{stamp}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("index.html"), "<!doctype html>").unwrap();
    fs::write(dir.join("app.wasm"), "wasm").unwrap();

    let addr = spawn_server(dir.clone()).await;

    let (code, _, body) = http_get(&addr, "/").await;
    assert_eq!((code, body.as_str()), (200, "<!doctype html>"));

    let (code, head, body) = http_get(&addr, "/app.wasm").await;
    assert_eq!((code, body.as_str()), (200, "wasm"));
    assert!(head.to_lowercase().contains("application/wasm"));

    let (code, _, body) = http_get(&addr, "/../app.wasm").await;
    assert_eq!((code, body.as_str()), (200, "<!doctype html>"));

    let (code, _, body) = http_get(&addr, "/../../etc/passwd").await;
    assert_eq!((code, body.as_str()), (200, "<!doctype html>"));

    let (code, _, body) = http_get(&addr, "/api/health").await;
    assert_eq!(code, 200);
    let health: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(health["status"], "ok");

    let (code, _, _) = http_get(&addr, "/api/nothing").await;
    assert_eq!(code, 404);

    let _ = fs::remove_dir_all(&dir);
}
