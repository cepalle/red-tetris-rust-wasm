//! Shared server state: connected clients, active rooms, per-room clock tasks,
//! and lobby publishing.
//!
//! Strict lock order to prevent deadlocks: `rooms` -> `room` -> `clients`.
//! No lock is ever held across an `.await`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::RngCore;
use red_tetris_protocol::{ClientMessage, ServerMessage};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::outbox::Outbox;
use crate::room::{PlayerId, Refusal, Room, Signal, TICK_LENGTH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub room_count: usize,
    pub player_count: usize,
}

pub struct Client {
    pub ident: PlayerId,
    place: Mutex<Option<String>>,
    pub outbox: Outbox,
}

impl Client {
    fn new(ident: PlayerId) -> Self {
        Self {
            ident,
            place: Mutex::new(None),
            outbox: Outbox::new(),
        }
    }

    fn place(&self) -> Option<String> {
        self.place.lock().unwrap().clone()
    }

    fn set_place(&self, place: Option<String>) {
        *self.place.lock().unwrap() = place;
    }

    pub fn send(&self, msg: &ServerMessage) {
        if let Ok(json) = serde_json::to_string(msg) {
            self.outbox.push(json);
        }
    }
}

struct RoomHandle {
    room: Mutex<Room>,
    wake: Notify,
}

pub struct Hub {
    rooms: Mutex<HashMap<String, Arc<RoomHandle>>>,
    clients: Mutex<HashMap<PlayerId, Arc<Client>>>,
    last_client: AtomicU64,
    lobby_stale: Notify,
}

impl Hub {
    pub fn new() -> Arc<Self> {
        let hub = Arc::new(Self {
            rooms: Mutex::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
            last_client: AtomicU64::new(0),
            lobby_stale: Notify::new(),
        });
        let publisher = Arc::clone(&hub);
        tokio::spawn(async move {
            loop {
                publisher.lobby_stale.notified().await;
                publisher.publish_lobby();
            }
        });
        hub
    }

    pub fn stats(&self) -> Stats {
        let handles: Vec<Arc<RoomHandle>> = self.rooms.lock().unwrap().values().cloned().collect();
        let mut player_count = 0;
        for handle in &handles {
            player_count += handle.room.lock().unwrap().humans().len();
        }
        Stats {
            room_count: handles.len(),
            player_count,
        }
    }

    pub fn connect(&self) -> Arc<Client> {
        let number = self.last_client.fetch_add(1, Ordering::Relaxed) + 1;
        let client = Arc::new(Client::new(PlayerId(format!("player-{number}"))));
        self.clients
            .lock()
            .unwrap()
            .insert(client.ident.clone(), Arc::clone(&client));
        client.send(&ServerMessage::Welcome {
            id: client.ident.0.clone(),
        });
        self.relist();
        client
    }

    pub fn disconnect(&self, client: &Arc<Client>) {
        self.clients.lock().unwrap().remove(&client.ident);
        self.exit_room(client);
    }

    pub fn handle(self: &Arc<Self>, client: &Arc<Client>, message: ClientMessage) {
        match message {
            ClientMessage::Join {
                room,
                player,
                spectate,
            } => self.enter_room(client, room, player, spectate),
            ClientMessage::Leave => {
                self.exit_room(client);
                self.return_to_lobby(client, None);
            }
            ClientMessage::Start => {
                let seed = rand::rng().next_u32();
                self.in_room(client, |room, me| room.start(seed, me));
            }
            ClientMessage::Options(patch) => {
                self.in_room(client, |room, me| room.set_options(me, &patch));
            }
            ClientMessage::ToggleSpectate => {
                self.in_room(client, |room, me| room.toggle_spectate(me));
            }
            ClientMessage::AddBot { difficulty } => {
                self.in_room(client, |room, me| room.add_bot(me, difficulty));
            }
            ClientMessage::Kick { id } => {
                let target = PlayerId(id);
                self.in_room(client, |room, me| room.kick(me, &target));
            }
            ClientMessage::Move { action } => {
                self.in_room_ok(client, |room, me| room.move_piece(me, action));
            }
            ClientMessage::Chat { text } => {
                self.in_room_ok(client, |room, me| room.chat(me, &text));
            }
        }
    }

    fn in_room<F>(&self, client: &Arc<Client>, op: F)
    where
        F: FnOnce(&mut Room, &PlayerId) -> Result<Vec<Signal>, Refusal>,
    {
        let Some(room_name) = client.place() else {
            return;
        };
        let handle = self.rooms.lock().unwrap().get(&room_name).cloned();
        let Some(handle) = handle else {
            return;
        };
        let mut room = handle.room.lock().unwrap();
        match op(&mut room, &client.ident) {
            Ok(signals) => {
                let running = room.running();
                self.deliver(&room, &signals);
                drop(room);
                if running {
                    handle.wake.notify_one();
                }
            }
            Err(reason) => {
                let (code, message) = reason.explain();
                client.send(&ServerMessage::Error {
                    code: code.to_owned(),
                    message: message.to_owned(),
                });
            }
        }
    }

    fn in_room_ok<F>(&self, client: &Arc<Client>, op: F)
    where
        F: FnOnce(&mut Room, &PlayerId) -> Vec<Signal>,
    {
        self.in_room(client, |room, me| Ok(op(room, me)));
    }

    fn enter_room(self: &Arc<Self>, client: &Arc<Client>, room_name: String, player: String, spectate: bool) {
        let seed = rand::rng().next_u32();
        let spawn_clock = {
            let mut rooms = self.rooms.lock().unwrap();
            let current_place = client.place();
            if current_place.as_deref() == Some(room_name.as_str()) {
                return;
            }

            let existed = rooms.contains_key(&room_name);
            let target_handle = rooms
                .entry(room_name.clone())
                .or_insert_with(|| {
                    Arc::new(RoomHandle {
                        room: Mutex::new(Room::new(room_name.clone(), seed)),
                        wake: Notify::new(),
                    })
                })
                .clone();

            // Check joinability on target before removing from previous room.
            let target_room = target_handle.room.lock().unwrap();
            if let Err(reason) = target_room.can_join(&player) {
                let (code, message) = reason.explain();
                client.send(&ServerMessage::Error {
                    code: code.to_owned(),
                    message: message.to_owned(),
                });
                drop(target_room);
                if !existed {
                    rooms.remove(&room_name);
                }
                return;
            }

            // Leave previous room if any (safe: we hold `rooms` and release `target_room` only after cloning?).
            // To avoid locking two rooms simultaneously, capture chat_log? No, only enter_room ever locks two rooms
            // and it always holds `rooms` first — drop target? No, keeping target locked ensures no race on can_join!
            // Wait: to guarantee strict ordering even if two clients swap A<->B, never lock old while holding target:
            // instead, release target only if old != none, no — lock `old` and `target` in alphabetical order!
            drop(target_room);

            if let Some(old_name) = current_place {
                let old_handle = rooms.get(&old_name).cloned();
                if let Some(old_handle) = old_handle {
                    // Lock order for two rooms when holding `rooms`: lexicographical by name.
                    let (mut old_guard, mut target_guard) = if old_name < room_name {
                        let o = old_handle.room.lock().unwrap();
                        let t = target_handle.room.lock().unwrap();
                        (o, t)
                    } else {
                        let t = target_handle.room.lock().unwrap();
                        let o = old_handle.room.lock().unwrap();
                        (o, t)
                    };

                    if let Err(reason) = target_guard.can_join(&player) {
                        let (code, message) = reason.explain();
                        client.send(&ServerMessage::Error {
                            code: code.to_owned(),
                            message: message.to_owned(),
                        });
                        drop(old_guard);
                        drop(target_guard);
                        if !existed {
                            rooms.remove(&room_name);
                        }
                        return;
                    }

                    let leave_signals = old_guard.leave(&client.ident);
                    self.deliver(&old_guard, &leave_signals);
                    let old_deserted = old_guard.deserted();
                    drop(old_guard);
                    if old_deserted {
                        rooms.remove(&old_name);
                        old_handle.wake.notify_one();
                    }

                    self.finish_join(client, &room_name, player, spectate, &mut target_guard);
                    drop(target_guard);
                    (!existed).then_some(target_handle)
                } else {
                    let mut target_guard = target_handle.room.lock().unwrap();
                    if let Err(reason) = target_guard.can_join(&player) {
                        let (code, message) = reason.explain();
                        client.send(&ServerMessage::Error {
                            code: code.to_owned(),
                            message: message.to_owned(),
                        });
                        drop(target_guard);
                        if !existed {
                            rooms.remove(&room_name);
                        }
                        return;
                    }
                    self.finish_join(client, &room_name, player, spectate, &mut target_guard);
                    drop(target_guard);
                    (!existed).then_some(target_handle)
                }
            } else {
                let mut target_guard = target_handle.room.lock().unwrap();
                if let Err(reason) = target_guard.can_join(&player) {
                    let (code, message) = reason.explain();
                    client.send(&ServerMessage::Error {
                        code: code.to_owned(),
                        message: message.to_owned(),
                    });
                    drop(target_guard);
                    if !existed {
                        rooms.remove(&room_name);
                    }
                    return;
                }
                self.finish_join(client, &room_name, player, spectate, &mut target_guard);
                drop(target_guard);
                (!existed).then_some(target_handle)
            }
        };

        if let Some(handle) = spawn_clock {
            Self::start_clock(Arc::clone(self), handle);
        }
    }

    fn finish_join(
        &self,
        client: &Arc<Client>,
        room_name: &str,
        player: String,
        spectate: bool,
        room: &mut Room,
    ) {
        client.set_place(Some(room_name.to_owned()));
        client.outbox.clear_lobby();
        let history = room.chat_log.iter().cloned().collect();
        client.send(&ServerMessage::Joined {
            room: room_name.to_owned(),
            chat: history,
        });
        if let Ok(signals) = room.join(client.ident.clone(), player, spectate) {
            self.deliver(room, &signals);
        }
    }

    fn exit_room(&self, client: &Arc<Client>) {
        let place = client.place();
        client.set_place(None);
        client.outbox.clear_frame();
        let Some(room_name) = place else {
            return;
        };
        let mut rooms = self.rooms.lock().unwrap();
        let Some(handle) = rooms.get(&room_name).cloned() else {
            return;
        };
        let mut room = handle.room.lock().unwrap();
        let signals = room.leave(&client.ident);
        self.deliver(&room, &signals);
        let deserted = room.deserted();
        drop(room);
        if deserted {
            rooms.remove(&room_name);
            handle.wake.notify_one();
        }
    }

    fn return_to_lobby(&self, client: &Arc<Client>, reason: Option<String>) {
        client.set_place(None);
        client.outbox.clear_frame();
        client.send(&ServerMessage::Left { reason });
        self.relist();
    }

    /// Deliver room signals. Caller must hold `room`'s mutex (and never lock `rooms` after this).
    fn deliver(&self, room: &Room, signals: &[Signal]) {
        let audience_ids = room.humans();
        let clients = self.clients.lock().unwrap();
        let audience: Vec<Arc<Client>> = audience_ids
            .iter()
            .filter_map(|id| clients.get(id).cloned())
            .collect();

        let mut changed = false;
        let mut relist = false;
        let mut evicted = Vec::new();

        for signal in signals {
            match signal {
                Signal::Said(line) => {
                    let msg = ServerMessage::Chat { line: line.clone() };
                    for client in &audience {
                        client.send(&msg);
                    }
                }
                Signal::Evicted(id, reason) => {
                    if let Some(target) = clients.get(id) {
                        evicted.push((Arc::clone(target), reason.clone()));
                    }
                }
                Signal::Relisted => relist = true,
                Signal::Changed => changed = true,
            }
        }
        drop(clients);

        for (target, reason) in evicted {
            self.return_to_lobby(&target, Some(reason));
        }

        if relist {
            self.relist();
        }

        if changed {
            if let Ok(json) = serde_json::to_string(&ServerMessage::State(room.to_state())) {
                let frame = Arc::new(json);
                for client in &audience {
                    client.outbox.put_frame(Arc::clone(&frame));
                }
            }
        }
    }

    fn start_clock(hub: Arc<Self>, handle: Arc<RoomHandle>) {
        let tick_dur = Duration::from_millis(TICK_LENGTH as u64);
        tokio::spawn(async move {
            loop {
                // Idle until running or deserted.
                let state = {
                    let room = handle.room.lock().unwrap();
                    if room.deserted() {
                        0u8
                    } else if room.running() {
                        1u8
                    } else {
                        2u8
                    }
                };
                match state {
                    0 => break,
                    2 => {
                        handle.wake.notified().await;
                        continue;
                    }
                    _ => {}
                }

                // Active match loop with drift-free scheduling.
                let mut due = Instant::now() + tick_dur;
                loop {
                    tokio::time::sleep_until(due).await;
                    let going = {
                        let mut room = handle.room.lock().unwrap();
                        let going = room.running() && !room.deserted();
                        if going {
                            let signals = room.tick();
                            hub.deliver(&room, &signals);
                        }
                        going && room.running() && !room.deserted()
                    };
                    if !going {
                        break;
                    }
                    let now = Instant::now();
                    due = now.max(due + tick_dur);
                }
            }
        });
    }

    fn relist(&self) {
        self.lobby_stale.notify_one();
    }

    fn publish_lobby(&self) {
        let handles: Vec<Arc<RoomHandle>> = self.rooms.lock().unwrap().values().cloned().collect();
        let summaries = handles
            .into_iter()
            .map(|h| h.room.lock().unwrap().summary())
            .collect();
        let Ok(json) = serde_json::to_string(&ServerMessage::Rooms { rooms: summaries }) else {
            return;
        };
        let payload = Arc::new(json);
        let clients: Vec<Arc<Client>> = self.clients.lock().unwrap().values().cloned().collect();
        for client in clients {
            if client.place().is_none() {
                client.outbox.put_lobby(Arc::clone(&payload));
            }
        }
    }
}
