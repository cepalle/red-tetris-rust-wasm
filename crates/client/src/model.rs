//! Elm-style application state, messages, commands, and pure update logic.

use red_tetris_protocol::{
    parse_name, Action, ChatLine, ClientMessage, Difficulty, GarbageStyle, Mode, OptionsPatch,
    PhaseView, PlayerState, PlayerStatus, RoomState, RoomSummary, ServerMessage,
};

use crate::effects::Effects;
use crate::input::{Handling, Held};
use crate::settings::Settings;
use crate::sound::{self, Tone};

#[derive(Debug, Clone, PartialEq)]
pub struct Flags {
    pub settings_json: Option<String>,
    pub hash: String,
    pub origin: String,
    pub width: i32,
    pub height: i32,
    pub seed: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub place: Place,
    pub rooms: Vec<RoomSummary>,
    pub form: Form,
    pub invited: bool,
    pub problem: Option<String>,
    pub settings: Settings,
    pub panel: Panel,
    pub held: Held,
    pub effects: Effects,
    pub draft: String,
    pub copied: bool,
    pub origin: String,
    pub window: WindowSize,
    pub tempo: Option<Tempo>,
    pub captured: Vec<String>,
    rng_state: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Offline,
    InLobby { me: String },
    InRoom(Visit),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    pub me: String,
    pub name: String,
    pub chat: Vec<ChatLine>,
    pub state: Option<RoomState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSize {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub room: String,
    pub player: String,
    pub spectate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Closed,
    Open,
    Rebinding(Action),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyPress {
    pub code: String,
    pub repeat: bool,
    pub meant_elsewhere: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tempo {
    pub beats_per_minute: f64,
    pub volume: f64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Received(ServerMessage),
    DecodeError,
    SocketClosed,
    Ask(ClientMessage),
    AskAll(Vec<ClientMessage>),
    FormChanged(Form),
    FormSubmitted,
    RoomPicked { name: String, spectate: bool },
    QuickPlay(Mode),
    DraftChanged(String),
    DraftSubmitted,
    InviteCopied,
    InviteForgotten,
    ProblemDismissed,
    PanelChanged(Panel),
    SettingsChanged(Settings),
    KeyPressed(KeyPress),
    KeyReleased(String),
    Blurred,
    Perform(Action),
    Frame(f64),
    Resized(WindowSize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Send(Vec<ClientMessage>),
    UnlockAudio,
    PlayTones(Vec<Tone>),
    SetMusic(Option<Tempo>),
    CaptureKeys(Vec<String>),
    SaveSettings(String),
    SetHash(String),
    CopyText(String),
    ScheduleInviteForget,
    ScrollChatBottom,
    BlurChatInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub room: String,
    pub player: Option<String>,
}

/// Parse an invitation hash like `#room` or `#room[player]`.
pub fn parse_invitation(hash: &str) -> Option<Invitation> {
    let stripped = hash.strip_prefix('#').unwrap_or(hash);
    if stripped.is_empty() {
        return None;
    }
    let parts: Vec<&str> = stripped.split('[').collect();
    match parts.as_slice() {
        [room] => parse_name(room).map(|name| Invitation {
            room: name,
            player: None,
        }),
        [room, rest] => {
            let player_raw = rest.strip_suffix(']')?;
            let room_name = parse_name(room)?;
            let player_name = parse_name(player_raw)?;
            Some(Invitation {
                room: room_name,
                player: Some(player_name),
            })
        }
        _ => None,
    }
}

impl Model {
    pub fn init(flags: Flags) -> Self {
        let invitation = parse_invitation(&flags.hash);
        let room = invitation
            .as_ref()
            .map(|inv| inv.room.clone())
            .unwrap_or_else(|| "arena".into());
        let player = invitation
            .as_ref()
            .and_then(|inv| inv.player.clone())
            .unwrap_or_default();
        let invited = invitation.as_ref().and_then(|inv| inv.player.as_ref()).is_some();
        let settings = flags
            .settings_json
            .as_deref()
            .map(Settings::from_json_str)
            .unwrap_or_default();

        Self {
            place: Place::Offline,
            rooms: Vec::new(),
            form: Form {
                room,
                player,
                spectate: false,
            },
            invited,
            problem: None,
            settings,
            panel: Panel::Closed,
            held: Held::nothing(),
            effects: Effects::init(flags.seed),
            draft: String::new(),
            copied: false,
            origin: flags.origin,
            window: WindowSize {
                width: flags.width,
                height: flags.height,
            },
            tempo: None,
            captured: Vec::new(),
            rng_state: flags.seed.wrapping_add(0x9e37_79b9),
        }
    }

    pub fn handling(&self) -> Handling {
        Handling {
            delayed_shift: self.settings.delayed_shift,
            repeat_rate: self.settings.repeat_rate,
            soft_drop_rate: self.settings.soft_drop_rate,
        }
    }

    pub fn is_playing(&self) -> bool {
        match &self.place {
            Place::InRoom(visit) => match &visit.state {
                Some(room) => {
                    matches!(room.phase_enum(), PhaseView::Playing)
                        && self_player(&visit.me, room).map(|p| p.status)
                            == Some(PlayerStatus::InPlay)
                }
                None => false,
            },
            _ => false,
        }
    }

    pub fn needs_animation(&self) -> bool {
        self.effects.is_active() || (self.held.is_holding() && self.is_playing())
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        self.step(msg, &mut cmds);
        self.synchronise(&mut cmds);
        cmds
    }

    fn step(&mut self, msg: Msg, cmds: &mut Vec<Cmd>) {
        match msg {
            Msg::Received(message) => self.receive(message, cmds),
            Msg::DecodeError => {
                self.problem = Some(
                    "The server sent something this page doesn't understand. Try reloading.".into(),
                );
            }
            Msg::SocketClosed => {
                self.place = Place::Offline;
                self.rooms.clear();
            }
            Msg::Ask(request) => {
                cmds.push(Cmd::Send(vec![request]));
            }
            Msg::AskAll(requests) => {
                self.problem = None;
                cmds.push(Cmd::UnlockAudio);
                if !requests.is_empty() {
                    cmds.push(Cmd::Send(requests));
                }
            }
            Msg::FormChanged(form) => {
                self.form = form;
            }
            Msg::FormSubmitted => self.submit(cmds),
            Msg::RoomPicked { name, spectate } => {
                let player = self.player_name_or("Pilot");
                self.step(
                    Msg::AskAll(vec![ClientMessage::Join {
                        room: name,
                        player,
                        spectate,
                    }]),
                    cmds,
                );
            }
            Msg::QuickPlay(mode) => {
                let suffix = self.room_suffix();
                let player = self.player_name_or("Player");
                let requests = quick_play(mode, &suffix, &player);
                self.step(Msg::AskAll(requests), cmds);
            }
            Msg::DraftChanged(draft) => {
                self.draft = draft;
            }
            Msg::DraftSubmitted => {
                if !self.draft.trim().is_empty() {
                    let text = std::mem::take(&mut self.draft);
                    cmds.push(Cmd::Send(vec![ClientMessage::Chat { text }]));
                }
            }
            Msg::InviteCopied => {
                if let Place::InRoom(visit) = &self.place {
                    self.copied = true;
                    cmds.push(Cmd::CopyText(format!("{}/#{}", self.origin, visit.name)));
                    cmds.push(Cmd::ScheduleInviteForget);
                }
            }
            Msg::InviteForgotten => {
                self.copied = false;
            }
            Msg::ProblemDismissed => {
                self.problem = None;
            }
            Msg::PanelChanged(panel) => {
                self.panel = panel;
                self.held = Held::nothing();
            }
            Msg::SettingsChanged(settings) => {
                self.change_settings(settings, cmds);
            }
            Msg::KeyPressed(key) => self.press_key(key, cmds),
            Msg::KeyReleased(code) => {
                if let Some(action) = self.settings.action_for(&code) {
                    self.held = self.held.release(self.handling(), action);
                }
            }
            Msg::Blurred => {
                self.held = Held::nothing();
            }
            Msg::Perform(action) => {
                self.perform(&[action], cmds);
            }
            Msg::Frame(elapsed) => {
                let delta = elapsed.clamp(0.0, 50.0);
                let actions = if self.is_playing() {
                    let (held, acts) = self.held.advance(self.handling(), delta);
                    self.held = held;
                    acts
                } else {
                    Vec::new()
                };
                self.effects.advance(delta);
                if !actions.is_empty() {
                    self.perform(&actions, cmds);
                }
            }
            Msg::Resized(window) => {
                self.window = window;
            }
        }
    }

    fn receive(&mut self, message: ServerMessage, cmds: &mut Vec<Cmd>) {
        match message {
            ServerMessage::Welcome { id } => {
                self.place = Place::InLobby { me: id };
                let was_invited = self.invited;
                self.invited = false;
                if was_invited {
                    self.submit(cmds);
                }
            }
            ServerMessage::Rooms { rooms } => {
                self.rooms = rooms;
            }
            ServerMessage::Joined { room, chat } => {
                let me = self.my_id().to_owned();
                self.place = Place::InRoom(Visit {
                    me,
                    name: room,
                    chat,
                    state: None,
                });
                self.problem = None;
                cmds.push(Cmd::ScrollChatBottom);
            }
            ServerMessage::State(room) => {
                if let Place::InRoom(_) = &self.place {
                    self.enter_state(room, cmds);
                }
            }
            ServerMessage::Chat { line } => {
                if let Place::InRoom(visit) = &mut self.place {
                    if visit.chat.len() >= 50 {
                        let drop_count = visit.chat.len() - 49;
                        visit.chat.drain(..drop_count);
                    }
                    visit.chat.push(line);
                    cmds.push(Cmd::ScrollChatBottom);
                }
            }
            ServerMessage::Left { reason } => {
                let me = self.my_id().to_owned();
                self.place = Place::InLobby { me };
                self.problem = reason;
                cmds.push(Cmd::SetHash(String::new()));
            }
            ServerMessage::Error { message, .. } => {
                self.problem = Some(message);
            }
        }
    }

    fn enter_state(&mut self, room: RoomState, cmds: &mut Vec<Cmd>) {
        let Place::InRoom(visit) = &mut self.place else {
            return;
        };

        let first_state = visit.state.is_none();
        let before_phase = visit.state.as_ref().map(|s| s.phase.clone());
        let before_countdown = visit.state.as_ref().map(|s| s.countdown).unwrap_or(0);
        let seen_serial = visit
            .state
            .as_ref()
            .and_then(|s| self_player(&visit.me, s))
            .map(|p| p.fx.serial)
            .unwrap_or(0);

        let player = self_player(&visit.me, &room);
        let news = match player {
            Some(p) if p.fx.serial != seen_serial => p.fx.events.clone(),
            _ => Vec::new(),
        };

        let beep = match (before_phase.as_deref(), room.phase_enum()) {
            (Some("countdown"), PhaseView::Playing) => sound::go(),
            (prev, PhaseView::Countdown(c))
                if prev != Some("countdown") || before_countdown != c =>
            {
                sound::countdown()
            }
            _ => Vec::new(),
        };

        let match_begins = matches!(room.phase_enum(), PhaseView::Countdown(_))
            && before_phase.as_deref() != Some("countdown");

        let hash_update = if first_state {
            let suffix = player
                .map(|p| format!("[{}]", p.name))
                .unwrap_or_default();
            Some(format!("{}{suffix}", visit.name))
        } else {
            None
        };

        if !news.is_empty() {
            self.effects
                .trigger(room.rows, self.settings.shake, &news);
        }

        let mut tones = beep;
        for fx in &news {
            tones.extend(sound::for_fx(fx));
        }
        visit.state = Some(room);

        self.play_tones(tones, cmds);
        if let Some(hash) = hash_update {
            cmds.push(Cmd::SetHash(hash));
        }
        if match_begins {
            cmds.push(Cmd::BlurChatInput);
        }
    }

    fn submit(&mut self, cmds: &mut Vec<Cmd>) {
        match (parse_name(&self.form.room), parse_name(&self.form.player)) {
            (Some(room), Some(player)) => {
                let spectate = self.form.spectate;
                self.step(
                    Msg::AskAll(vec![ClientMessage::Join {
                        room,
                        player,
                        spectate,
                    }]),
                    cmds,
                );
            }
            _ => {
                self.problem = Some(
                    "Use 2-16 letters, numbers, _ or - for both Room and Player name.".into(),
                );
            }
        }
    }

    fn change_settings(&mut self, settings: Settings, cmds: &mut Vec<Cmd>) {
        let json = settings.to_json_string();
        self.settings = settings;
        cmds.push(Cmd::SaveSettings(json));
    }

    fn press_key(&mut self, key: KeyPress, cmds: &mut Vec<Cmd>) {
        match self.panel {
            Panel::Rebinding(action) => {
                if key.code == "Escape" {
                    self.panel = Panel::Open;
                } else {
                    let updated = self.settings.bind(action, key.code);
                    self.panel = Panel::Open;
                    self.change_settings(updated, cmds);
                }
            }
            Panel::Open => {
                if key.code == "Escape" {
                    self.panel = Panel::Closed;
                }
            }
            Panel::Closed => {
                if let Some(action) = self.settings.action_for(&key.code) {
                    if !key.repeat && !key.meant_elsewhere && self.is_playing() {
                        self.held = self.held.press(self.handling(), action);
                        self.perform(&[action], cmds);
                    }
                }
            }
        }
    }

    fn perform(&self, actions: &[Action], cmds: &mut Vec<Cmd>) {
        let mut distinct = Vec::new();
        for &action in actions {
            if !distinct.contains(&action) {
                distinct.push(action);
            }
        }
        let msgs: Vec<ClientMessage> = actions
            .iter()
            .map(|&action| ClientMessage::Move { action })
            .collect();
        if !msgs.is_empty() {
            cmds.push(Cmd::Send(msgs));
        }
        let mut tones = Vec::new();
        for action in distinct {
            tones.extend(sound::for_action(action));
        }
        self.play_tones(tones, cmds);
    }

    fn play_tones(&self, tones: Vec<Tone>, cmds: &mut Vec<Cmd>) {
        if self.settings.sound && self.settings.sound_volume > 0.0 && !tones.is_empty() {
            cmds.push(Cmd::PlayTones(sound::scaled(
                self.settings.sound_volume,
                tones,
            )));
        }
    }

    fn synchronise(&mut self, cmds: &mut Vec<Cmd>) {
        let tempo = self.tempo_for();
        let captured = match self.panel {
            Panel::Rebinding(_) => vec!["*".to_owned()],
            Panel::Open => Vec::new(),
            Panel::Closed => {
                if self.is_playing() {
                    self.settings.codes()
                } else {
                    Vec::new()
                }
            }
        };

        if tempo != self.tempo {
            self.tempo = tempo;
            cmds.push(Cmd::SetMusic(tempo));
        }
        if captured != self.captured {
            self.captured = captured.clone();
            cmds.push(Cmd::CaptureKeys(captured));
        }
    }

    fn tempo_for(&self) -> Option<Tempo> {
        let Place::InRoom(visit) = &self.place else {
            return None;
        };
        let room = visit.state.as_ref()?;
        if !self.settings.music || self.settings.music_volume <= 0.0 {
            return None;
        }
        if !matches!(
            room.phase_enum(),
            PhaseView::Countdown(_) | PhaseView::Playing
        ) {
            return None;
        }
        let height = stack_height(self_player(&visit.me, room));
        let danger_line = 12.max(room.rows.saturating_sub(6));
        let bpm = if height >= danger_line { 164.0 } else { 144.0 };
        Some(Tempo {
            beats_per_minute: bpm,
            volume: self.settings.music_volume,
        })
    }

    fn my_id(&self) -> &str {
        match &self.place {
            Place::InLobby { me } => me,
            Place::InRoom(visit) => &visit.me,
            Place::Offline => "",
        }
    }

    fn next_u32(&mut self) -> u32 {
        let state = self.rng_state.wrapping_add(0x6d2b_79f5);
        self.rng_state = state;
        let t1 = (state ^ (state >> 15)).wrapping_mul(1 | state);
        let t2 = t1.wrapping_add((t1 ^ (t1 >> 7)).wrapping_mul(61 | t1)) ^ t1;
        t2 ^ (t2 >> 14)
    }

    fn room_suffix(&mut self) -> String {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        (0..4)
            .map(|_| {
                let idx = (self.next_u32() as usize) % ALPHABET.len();
                ALPHABET[idx] as char
            })
            .collect()
    }

    fn player_name_or(&mut self, prefix: &str) -> String {
        if let Some(valid) = parse_name(&self.form.player) {
            valid
        } else {
            let num = 10 + (self.next_u32() % 90);
            format!("{prefix}{num}")
        }
    }
}

pub fn quick_play(mode: Mode, suffix: &str, player: &str) -> Vec<ClientMessage> {
    let mut out = Vec::new();
    let prefix = match mode {
        Mode::Battle => "VS",
        Mode::Sprint => "40L",
        Mode::Marathon => "MAR",
    };
    out.push(ClientMessage::Join {
        room: format!("{prefix}-{suffix}"),
        player: player.to_owned(),
        spectate: false,
    });
    match mode {
        Mode::Battle => out.push(ClientMessage::AddBot {
            difficulty: Difficulty::Medium,
        }),
        Mode::Sprint => out.push(ClientMessage::Options(OptionsPatch {
            mode: Some(Mode::Sprint),
            garbage: Some(GarbageStyle::Off),
            ..Default::default()
        })),
        Mode::Marathon => out.push(ClientMessage::Options(OptionsPatch {
            mode: Some(Mode::Marathon),
            garbage: Some(GarbageStyle::Off),
            ..Default::default()
        })),
    }
    out.push(ClientMessage::Start);
    out
}

pub fn self_player<'a>(me: &str, room: &'a RoomState) -> Option<&'a PlayerState> {
    room.players.iter().find(|p| p.id == me)
}

pub fn stack_height(player: Option<&PlayerState>) -> usize {
    player
        .and_then(|p| p.game.as_ref())
        .and_then(|g| g.spectrum.iter().max().copied())
        .unwrap_or(0)
}
