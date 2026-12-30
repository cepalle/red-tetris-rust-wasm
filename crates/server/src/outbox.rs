//! Per-client outbound message box.
//!
//! Reliable messages (welcome, joined, chat, left, error) are queued in FIFO
//! order. State snapshots and lobby room lists overwrite their respective slots
//! so slow clients skip stale frames instead of falling behind.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

const QUEUE_CAPACITY: usize = 256;

#[derive(Default)]
struct Inner {
    queue: VecDeque<Arc<String>>,
    frame: Option<Arc<String>>,
    lobby: Option<Arc<String>>,
}

pub struct Outbox {
    inner: Mutex<Inner>,
    notify: Notify,
}

impl Default for Outbox {
    fn default() -> Self {
        Self::new()
    }
}

impl Outbox {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            notify: Notify::new(),
        }
    }

    pub fn push(&self, message: String) {
        let mut inner = self.inner.lock().unwrap();
        if inner.queue.len() < QUEUE_CAPACITY {
            inner.queue.push_back(Arc::new(message));
            drop(inner);
            self.notify.notify_one();
        }
    }

    pub fn put_frame(&self, bytes: Arc<String>) {
        self.inner.lock().unwrap().frame = Some(bytes);
        self.notify.notify_one();
    }

    pub fn put_lobby(&self, bytes: Arc<String>) {
        self.inner.lock().unwrap().lobby = Some(bytes);
        self.notify.notify_one();
    }

    pub fn clear_frame(&self) {
        self.inner.lock().unwrap().frame = None;
    }

    pub fn clear_lobby(&self) {
        self.inner.lock().unwrap().lobby = None;
    }

    pub async fn next(&self) -> Arc<String> {
        loop {
            {
                let mut inner = self.inner.lock().unwrap();
                if let Some(msg) = inner.queue.pop_front() {
                    return msg;
                }
                if let Some(frame) = inner.frame.take() {
                    return frame;
                }
                if let Some(lobby) = inner.lobby.take() {
                    return lobby;
                }
            }
            self.notify.notified().await;
        }
    }
}
