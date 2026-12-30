//! Pure room state machine.

use std::collections::VecDeque;

use red_tetris_protocol::{
    Action, ChatLine, ClearStyle, Difficulty, FxEnvelope, FxEvent, GameView, IncomingAttack, Mode,
    Options, OptionsPatch, PlayerState, PlayerStatus, RoomState, RoomSummary, Targeting,
};

use crate::board::{self, HIDDEN_ROWS};
use crate::bot::{self, action_interval};
use crate::engine::{self, Attack, Clear, Fx, Game, Outcome, Step};
use crate::piece::{cells_of, Placement};
use crate::rng::{PieceStream, Rng};
use crate::rules::{visible_rows_for, GarbageStyle, Millis, GARBAGE_DELAY, PREVIEW_LENGTH};
use crate::scoring::Spin;

pub const TICK_LENGTH: Millis = 50;
pub const COUNTDOWN_STEP: Millis = 800;
pub const COUNTDOWN_LENGTH: Millis = 3 * COUNTDOWN_STEP;

pub const MAX_SEATS: usize = 12;
pub const MAX_BOTS: usize = 7;
pub const MAX_CHAT_LINES: usize = 50;
pub const MAX_CHAT_LENGTH: usize = 140;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerId(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Lobby,
    Countdown(Millis),
    Playing,
    Finished(Option<String>),
}

impl Phase {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Phase::Lobby => "lobby",
            Phase::Countdown(_) => "countdown",
            Phase::Playing => "playing",
            Phase::Finished(_) => "finished",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Mind {
    pub todo: Vec<Action>,
    pub planned_for: usize,
    pub charge: Millis,
}

#[derive(Debug, Clone)]
pub enum Control {
    Human,
    Bot(Difficulty, Mind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchResult {
    Won,
    Lost,
}

#[derive(Debug, Clone)]
pub enum Stage {
    Watching,
    Ready,
    InPlay(Game),
    Done(MatchResult, Millis, Game),
}

#[derive(Debug, Clone)]
pub struct Seat {
    pub ident: PlayerId,
    pub name: String,
    pub control: Control,
    pub stage: Stage,
    pub wins: u32,
    pub fx_serial: u64,
    pub fx: Vec<Fx>,
}

impl Seat {
    fn new(ident: PlayerId, name: String, control: Control) -> Self {
        Self {
            ident,
            name,
            control,
            stage: Stage::Ready,
            wins: 0,
            fx_serial: 0,
            fx: Vec::new(),
        }
    }

    pub const fn is_watching(&self) -> bool {
        matches!(self.stage, Stage::Watching)
    }

    pub const fn is_bot(&self) -> bool {
        matches!(self.control, Control::Bot(_, _))
    }

    fn record_fx(&mut self, events: Vec<Fx>) {
        if !events.is_empty() {
            self.fx = events;
            self.fx_serial += 1;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    RoomFull,
    DuplicateName,
    NotHost,
    MatchInProgress,
    NoPlayers,
    TooManyBots,
}

impl Refusal {
    pub const fn explain(self) -> (&'static str, &'static str) {
        match self {
            Refusal::RoomFull => ("ROOM_FULL", "Room is full"),
            Refusal::DuplicateName => (
                "DUPLICATE_NAME",
                "A player with this name is already in the room",
            ),
            Refusal::NotHost => ("NOT_HOST", "Only the room host can do that"),
            Refusal::MatchInProgress => ("MATCH_IN_PROGRESS", "Wait for the current game to finish"),
            Refusal::NoPlayers => ("NO_PLAYERS", "At least one active player is required"),
            Refusal::TooManyBots => ("TOO_MANY_BOTS", "Bot limit reached"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    Changed,
    Relisted,
    Said(ChatLine),
    Evicted(PlayerId, String),
}

#[derive(Debug, Clone)]
pub struct Room {
    pub name: String,
    pub options: Options,
    pub phase: Phase,
    pub elapsed: Millis,
    pub seats: Vec<Seat>,
    pub host: PlayerId,
    pub contenders: usize,
    pub chat_log: VecDeque<ChatLine>,
    rng: Rng,
    last_serial: u64,
}

impl Room {
    pub fn new(name: String, seed: u32) -> Self {
        Self {
            name,
            options: Options::default(),
            phase: Phase::Lobby,
            elapsed: 0,
            seats: Vec::new(),
            host: PlayerId(String::new()),
            contenders: 0,
            chat_log: VecDeque::new(),
            rng: Rng::from_seed(seed),
            last_serial: 0,
        }
    }

    pub fn humans(&self) -> Vec<PlayerId> {
        self.seats
            .iter()
            .filter(|s| !s.is_bot())
            .map(|s| s.ident.clone())
            .collect()
    }

    pub fn deserted(&self) -> bool {
        self.seats.iter().all(Seat::is_bot)
    }

    pub const fn running(&self) -> bool {
        matches!(self.phase, Phase::Countdown(_) | Phase::Playing)
    }

    pub fn shown_rows(&self) -> usize {
        let players = if self.running() {
            self.contenders
        } else {
            self.seats.iter().filter(|s| !s.is_watching()).count()
        };
        visible_rows_for(&self.options, players)
    }

    pub fn can_join(&self, name: &str) -> Result<(), Refusal> {
        if self.seats.len() >= MAX_SEATS {
            return Err(Refusal::RoomFull);
        }
        if self.name_taken(name) {
            return Err(Refusal::DuplicateName);
        }
        Ok(())
    }

    pub fn join(
        &mut self,
        ident: PlayerId,
        name: String,
        spectate: bool,
    ) -> Result<Vec<Signal>, Refusal> {
        self.can_join(&name)?;
        let mut signals = Vec::new();
        if self.deserted() {
            self.host = ident.clone();
        }
        let stage = if spectate || self.running() {
            Stage::Watching
        } else {
            Stage::Ready
        };
        let mut seat = Seat::new(ident, name.clone(), Control::Human);
        seat.stage = stage;
        self.add_seat(seat, &mut signals);
        self.announce(format!("{name} joined the room"), &mut signals);
        Ok(signals)
    }

    pub fn leave(&mut self, ident: &PlayerId) -> Vec<Signal> {
        let mut signals = Vec::new();
        if let Some(name) = self.seats.iter().find(|s| &s.ident == ident).map(|s| s.name.clone()) {
            self.remove_seat(ident, &mut signals);
            self.announce(format!("{name} left the room"), &mut signals);
        }
        signals
    }

    pub fn kick(&mut self, actor: &PlayerId, target: &PlayerId) -> Result<Vec<Signal>, Refusal> {
        self.host_only(actor)?;
        let mut signals = Vec::new();
        if actor != target {
            if let Some(seat) = self.seats.iter().find(|s| &s.ident == target) {
                let name = seat.name.clone();
                let is_bot = seat.is_bot();
                self.remove_seat(target, &mut signals);
                if is_bot {
                    self.announce(format!("{name} left the room"), &mut signals);
                } else {
                    self.announce(format!("{name} was kicked"), &mut signals);
                    signals.push(Signal::Evicted(
                        target.clone(),
                        "Removed from room by host".into(),
                    ));
                }
            }
        }
        Ok(signals)
    }

    pub fn set_options(
        &mut self,
        actor: &PlayerId,
        patch: &OptionsPatch,
    ) -> Result<Vec<Signal>, Refusal> {
        self.host_only(actor)?;
        self.between_matches()?;
        if let Some(mode) = patch.mode {
            self.options.mode = mode;
        }
        if let Some(level) = patch.start_level {
            self.options.start_level = level.clamp(1, 20);
        }
        if let Some(garbage) = patch.garbage {
            self.options.garbage = garbage;
        }
        if let Some(targeting) = patch.targeting {
            self.options.targeting = targeting;
        }
        if let Some(ground_resizer) = patch.ground_resizer {
            self.options.ground_resizer = ground_resizer;
        }
        Ok(vec![Signal::Changed, Signal::Relisted])
    }

    pub fn toggle_spectate(&mut self, actor: &PlayerId) -> Result<Vec<Signal>, Refusal> {
        let Some(pos) = self.seats.iter().position(|s| &s.ident == actor) else {
            return Ok(Vec::new());
        };
        self.between_matches()?;
        self.seats[pos].stage = if self.seats[pos].is_watching() {
            Stage::Ready
        } else {
            Stage::Watching
        };
        Ok(vec![Signal::Changed])
    }

    pub fn add_bot(
        &mut self,
        actor: &PlayerId,
        difficulty: Difficulty,
    ) -> Result<Vec<Signal>, Refusal> {
        self.host_only(actor)?;
        self.between_matches()?;
        if self.seats.len() >= MAX_SEATS {
            return Err(Refusal::RoomFull);
        }
        if self.seats.iter().filter(|s| s.is_bot()).count() >= MAX_BOTS {
            return Err(Refusal::TooManyBots);
        }
        let mut signals = Vec::new();
        let serial = self.next_serial();
        let label = difficulty.as_str();
        let prefix = label.chars().take(3).collect::<String>().to_uppercase();
        let mut number = 1usize;
        let name = loop {
            let candidate = format!("BOT-{prefix}-{number}");
            if !self.name_taken(&candidate) {
                break candidate;
            }
            number += 1;
        };
        let bot = Seat::new(
            PlayerId(format!("bot-{serial}")),
            name.clone(),
            Control::Bot(
                difficulty,
                Mind {
                    todo: Vec::new(),
                    planned_for: 0,
                    charge: 0,
                },
            ),
        );
        self.add_seat(bot, &mut signals);
        self.announce(format!("{name} ({label}) added"), &mut signals);
        Ok(signals)
    }

    pub fn start(&mut self, seed: u32, actor: &PlayerId) -> Result<Vec<Signal>, Refusal> {
        self.host_only(actor)?;
        if self.running() {
            return Ok(Vec::new());
        }
        let players = self.seats.iter().filter(|s| !s.is_watching()).count();
        if players == 0 {
            return Err(Refusal::NoPlayers);
        }
        let shown = visible_rows_for(&self.options, players);
        let template = engine::new_game(&self.options, shown, PieceStream::from_seed(seed));
        for seat in &mut self.seats {
            if !seat.is_watching() {
                seat.stage = Stage::InPlay(template.clone());
                seat.control = match seat.control {
                    Control::Bot(difficulty, _) => Control::Bot(
                        difficulty,
                        Mind {
                            todo: Vec::new(),
                            planned_for: 0,
                            charge: 0,
                        },
                    ),
                    Control::Human => Control::Human,
                };
                seat.fx.clear();
            }
        }
        self.phase = Phase::Countdown(COUNTDOWN_LENGTH);
        self.elapsed = 0;
        self.contenders = players;
        Ok(vec![Signal::Changed, Signal::Relisted])
    }

    pub fn chat(&mut self, actor: &PlayerId, message: &str) -> Vec<Signal> {
        let mut signals = Vec::new();
        let Some(sender) = self.seats.iter().find(|s| &s.ident == actor).map(|s| s.name.clone())
        else {
            return signals;
        };
        let text: String = message.trim().chars().take(MAX_CHAT_LENGTH).collect();
        if !text.is_empty() {
            self.say(Some(sender), text, &mut signals);
        }
        signals
    }

    pub fn move_piece(&mut self, actor: &PlayerId, action: Action) -> Vec<Signal> {
        let mut signals = Vec::new();
        if self.phase != Phase::Playing {
            return signals;
        }
        let Some(pos) = self.seats.iter().position(|s| &s.ident == actor) else {
            return signals;
        };
        let Stage::InPlay(ref game) = self.seats[pos].stage else {
            return signals;
        };
        if let Some(step) = engine::act(&self.options, action, game) {
            self.record(actor, step, &mut signals);
            self.check_match_end(&mut signals);
        }
        signals
    }

    pub fn tick(&mut self) -> Vec<Signal> {
        let mut signals = Vec::new();
        match self.phase {
            Phase::Countdown(left) => {
                if left <= TICK_LENGTH {
                    self.phase = Phase::Playing;
                    signals.push(Signal::Changed);
                    signals.push(Signal::Relisted);
                } else {
                    let next_left = left - TICK_LENGTH;
                    self.phase = Phase::Countdown(next_left);
                    if countdown_value(left) != countdown_value(next_left) {
                        signals.push(Signal::Changed);
                    }
                }
            }
            Phase::Playing => {
                self.elapsed += TICK_LENGTH;
                let everyone: Vec<PlayerId> = self.seats.iter().map(|s| s.ident.clone()).collect();
                for ident in everyone {
                    if let Some(game) = self.active_game(&ident) {
                        let step = engine::tick(&self.options, TICK_LENGTH, &game);
                        self.record(&ident, step, &mut signals);
                    }
                    self.think(&ident, &mut signals);
                }
                self.check_match_end(&mut signals);
                signals.push(Signal::Changed);
            }
            _ => {}
        }
        signals
    }

    pub fn summary(&self) -> RoomSummary {
        RoomSummary {
            name: self.name.clone(),
            phase: self.phase.as_str().to_owned(),
            mode: self.options.mode,
            humans: self.seats.iter().filter(|s| !s.is_bot()).count(),
            players: self.seats.iter().map(|s| s.name.clone()).collect(),
        }
    }

    pub fn to_state(&self) -> RoomState {
        let (countdown, winner) = match &self.phase {
            Phase::Countdown(left) => (countdown_value(*left) as i32, None),
            Phase::Finished(winner) => (0, winner.clone()),
            _ => (0, None),
        };
        let players = self
            .seats
            .iter()
            .map(|seat| self.seat_state(seat))
            .collect();
        RoomState {
            name: self.name.clone(),
            phase: self.phase.as_str().to_owned(),
            countdown,
            winner,
            elapsed: self.elapsed,
            rows: self.shown_rows(),
            options: self.options.clone(),
            players,
        }
    }

    fn seat_state(&self, seat: &Seat) -> PlayerState {
        let (status, game) = match &seat.stage {
            Stage::Watching => (PlayerStatus::Spectating, None),
            Stage::Ready => (PlayerStatus::Ready, None),
            Stage::InPlay(g) => (PlayerStatus::InPlay, Some(game_view(self.elapsed, None, g))),
            Stage::Done(MatchResult::Won, at, g) => {
                (PlayerStatus::Won, Some(game_view(*at, Some(*at), g)))
            }
            Stage::Done(MatchResult::Lost, at, g) => {
                (PlayerStatus::Lost, Some(game_view(*at, Some(*at), g)))
            }
        };
        PlayerState {
            id: seat.ident.0.clone(),
            name: seat.name.clone(),
            host: self.host == seat.ident,
            bot: match seat.control {
                Control::Bot(difficulty, _) => Some(difficulty),
                Control::Human => None,
            },
            status,
            wins: seat.wins,
            fx: FxEnvelope {
                serial: seat.fx_serial,
                events: seat.fx.iter().map(fx_event).collect(),
            },
            game,
        }
    }

    fn think(&mut self, ident: &PlayerId, signals: &mut Vec<Signal>) {
        let Some(pos) = self.seats.iter().position(|s| &s.ident == ident) else {
            return;
        };
        let (difficulty, mut mind, game) = match (&self.seats[pos].control, &self.seats[pos].stage)
        {
            (Control::Bot(diff, mind), Stage::InPlay(game)) => (*diff, mind.clone(), game.clone()),
            _ => return,
        };

        let stale = mind.todo.is_empty() || mind.planned_for != game.drawn;
        mind.charge += TICK_LENGTH;
        if stale {
            mind.todo = bot::plan(difficulty, &game, &mut self.rng);
        }

        let interval = action_interval(difficulty);
        if let Some((&action, rest)) = mind.todo.split_first() {
            if mind.charge >= interval {
                mind.todo = rest.to_vec();
                mind.planned_for = game.drawn;
                mind.charge -= interval;
                self.seats[pos].control = Control::Bot(difficulty, mind);
                if let Some(step) = engine::act(&self.options, action, &game) {
                    self.record(ident, step, signals);
                }
                return;
            }
        }
        mind.planned_for = game.drawn;
        self.seats[pos].control = Control::Bot(difficulty, mind);
    }

    fn record(&mut self, ident: &PlayerId, step: Step, signals: &mut Vec<Signal>) {
        let now = self.elapsed;
        if let Some(seat) = self.seats.iter_mut().find(|s| &s.ident == ident) {
            seat.record_fx(step.fx);
            match step.outcome {
                Outcome::StillPlaying => {
                    seat.stage = Stage::InPlay(step.game);
                }
                Outcome::ToppedOut => {
                    seat.stage = Stage::Done(MatchResult::Lost, now, step.game);
                }
                Outcome::SprintCompleted => {
                    seat.stage = Stage::Done(MatchResult::Won, now, step.game);
                    seat.wins += 1;
                }
            }
        }
        if step.attack > 0 {
            self.route(ident, step.attack);
        }
        signals.push(Signal::Changed);
    }

    fn route(&mut self, attacker: &PlayerId, power: i32) {
        if self.options.garbage == GarbageStyle::Off {
            return;
        }
        let rivals: Vec<(PlayerId, i64)> = self
            .seats
            .iter()
            .filter_map(|seat| {
                if &seat.ident == attacker {
                    return None;
                }
                match &seat.stage {
                    Stage::InPlay(game) => Some((seat.ident.clone(), game.score)),
                    _ => None,
                }
            })
            .collect();
        if rivals.is_empty() {
            return;
        }

        let targets: Vec<PlayerId> = match self.options.targeting {
            Targeting::Everyone => rivals.into_iter().map(|(id, _)| id).collect(),
            Targeting::Random => {
                let idx = self.rng.below(rivals.len());
                vec![rivals[idx].0.clone()]
            }
            Targeting::Leader => {
                let mut sorted = rivals;
                sorted.sort_by_key(|a| std::cmp::Reverse(a.1));
                vec![sorted[0].0.clone()]
            }
        };

        for target in targets {
            let hole = self.rng.below(board::WIDTH);
            if let Some(seat) = self.seats.iter_mut().find(|s| s.ident == target) {
                if let Stage::InPlay(ref game) = seat.stage {
                    seat.stage = Stage::InPlay(engine::receive(
                        Attack {
                            lines: power,
                            hole,
                            delay: GARBAGE_DELAY,
                        },
                        game,
                    ));
                }
            }
        }
    }

    fn check_match_end(&mut self, signals: &mut Vec<Signal>) {
        if !self.running() {
            return;
        }
        let survivors: Vec<PlayerId> = self
            .seats
            .iter()
            .filter(|seat| matches!(seat.stage, Stage::InPlay(_)))
            .map(|seat| seat.ident.clone())
            .collect();

        match self.options.mode {
            Mode::Sprint => {
                if let Some(name) = self
                    .seats
                    .iter()
                    .find(|seat| matches!(seat.stage, Stage::Done(MatchResult::Won, _, _)))
                    .map(|seat| seat.name.clone())
                {
                    self.finish(Some(name.clone()), signals);
                    self.announce(format!("{name} cleared 40 lines!"), signals);
                } else if survivors.is_empty() {
                    self.finish(None, signals);
                }
            }
            Mode::Marathon => {
                if survivors.is_empty() {
                    if self.contenders > 1 {
                        let mut finished: Vec<(PlayerId, i64)> = self
                            .seats
                            .iter()
                            .filter_map(|seat| match &seat.stage {
                                Stage::Done(_, _, game) => Some((seat.ident.clone(), game.score)),
                                _ => None,
                            })
                            .collect();
                        finished.sort_by_key(|a| std::cmp::Reverse(a.1));
                        if let Some((best, _)) = finished.first() {
                            self.crown("HIGH SCORE!", best, signals);
                            return;
                        }
                    }
                    self.finish(None, signals);
                }
            }
            Mode::Battle => {
                if self.contenders > 1 && survivors.len() == 1 {
                    let survivor = survivors[0].clone();
                    self.crown("VICTORY!", &survivor, signals);
                    if let Some(name) = self
                        .seats
                        .iter()
                        .find(|s| s.ident == survivor)
                        .map(|s| s.name.clone())
                    {
                        self.announce(format!("{name} wins the match!"), signals);
                    }
                } else if survivors.is_empty() {
                    self.finish(None, signals);
                }
            }
        }
    }

    fn finish(&mut self, winner: Option<String>, signals: &mut Vec<Signal>) {
        self.phase = Phase::Finished(winner);
        signals.push(Signal::Changed);
        signals.push(Signal::Relisted);
    }

    fn crown(&mut self, title: &str, ident: &PlayerId, signals: &mut Vec<Signal>) {
        let now = self.elapsed;
        let winner_name = if let Some(seat) = self.seats.iter_mut().find(|s| &s.ident == ident) {
            let next_stage = match seat.stage.clone() {
                Stage::InPlay(game) => Stage::Done(MatchResult::Won, now, game),
                Stage::Done(_, at, game) => Stage::Done(MatchResult::Won, at, game),
                other => other,
            };
            seat.stage = next_stage;
            seat.wins += 1;
            seat.record_fx(vec![Fx::Victory(title.to_owned())]);
            Some(seat.name.clone())
        } else {
            None
        };
        if let Some(name) = winner_name {
            self.finish(Some(name), signals);
        }
    }

    fn host_only(&self, actor: &PlayerId) -> Result<(), Refusal> {
        if &self.host == actor {
            Ok(())
        } else {
            Err(Refusal::NotHost)
        }
    }

    fn between_matches(&self) -> Result<(), Refusal> {
        if self.running() {
            Err(Refusal::MatchInProgress)
        } else {
            Ok(())
        }
    }

    fn name_taken(&self, wanted: &str) -> bool {
        self.seats
            .iter()
            .any(|seat| seat.name.eq_ignore_ascii_case(wanted))
    }

    fn add_seat(&mut self, seat: Seat, signals: &mut Vec<Signal>) {
        self.seats.push(seat);
        signals.push(Signal::Changed);
        signals.push(Signal::Relisted);
    }

    fn remove_seat(&mut self, ident: &PlayerId, signals: &mut Vec<Signal>) {
        let was_host = &self.host == ident;
        self.seats.retain(|s| &s.ident != ident);
        if was_host {
            if let Some(heir) = self.seats.iter().find(|s| !s.is_bot()) {
                let heir_id = heir.ident.clone();
                let heir_name = heir.name.clone();
                self.host = heir_id;
                self.announce(format!("{heir_name} is now room host"), signals);
            }
        }
        self.check_match_end(signals);
        signals.push(Signal::Changed);
        signals.push(Signal::Relisted);
    }

    fn active_game(&self, ident: &PlayerId) -> Option<Game> {
        self.seats.iter().find(|s| &s.ident == ident).and_then(|s| match &s.stage {
            Stage::InPlay(game) => Some(game.clone()),
            _ => None,
        })
    }

    fn announce(&mut self, text: String, signals: &mut Vec<Signal>) {
        self.say(None, text, signals);
    }

    fn say(&mut self, sender: Option<String>, text: String, signals: &mut Vec<Signal>) {
        let id = self.next_serial();
        let line = ChatLine { id, sender, text };
        while self.chat_log.len() >= MAX_CHAT_LINES {
            self.chat_log.pop_front();
        }
        self.chat_log.push_back(line.clone());
        signals.push(Signal::Said(line));
    }

    fn next_serial(&mut self) -> u64 {
        self.last_serial += 1;
        self.last_serial
    }
}

const fn countdown_value(left: Millis) -> Millis {
    (left + COUNTDOWN_STEP - 1) / COUNTDOWN_STEP
}

fn game_view(played: Millis, finished_at: Option<Millis>, game: &Game) -> GameView {
    let active = if finished_at.is_none() {
        game.active
    } else {
        None
    };
    let seconds = (played as f64 / 1000.0).max(0.5);

    GameView {
        board: game
            .board
            .visible()
            .iter()
            .map(|row| row.iter().map(|c| c.letter()).collect())
            .collect(),
        piece: active.map(|at| at.piece.letter()),
        cells: active.map(on_screen).unwrap_or_default(),
        ghost: active
            .map(|at| on_screen(game.board.landing(at)))
            .unwrap_or_default(),
        hold: game.held.map(|p| p.letter()),
        can_hold: game.can_hold,
        next: game
            .upcoming
            .peek(PREVIEW_LENGTH)
            .into_iter()
            .map(|p| p.letter())
            .collect(),
        incoming: game
            .incoming
            .iter()
            .map(|a| IncomingAttack {
                lines: a.lines,
                delay: a.delay,
            })
            .collect(),
        score: game.score,
        level: game.level,
        lines: game.lines,
        combo: game.combo.max(0),
        back_to_back: game.back_to_back,
        pieces_per_second: rounded(2, game.placed as f64 / seconds),
        attack_per_minute: rounded(1, game.sent as f64 * 60.0 / seconds),
        spectrum: game.board.spectrum().to_vec(),
        finished_at,
    }
}

fn on_screen(at: Placement) -> Vec<(i32, i32)> {
    cells_of(at)
        .into_iter()
        .filter(|&(_, y)| y >= HIDDEN_ROWS as i32)
        .map(|(x, y)| (x, y - HIDDEN_ROWS as i32))
        .collect()
}

fn rounded(digits: u32, value: f64) -> f64 {
    let scale = 10_f64.powi(digits as i32);
    (value * scale).round_ties_even() / scale
}

fn fx_event(fx: &Fx) -> FxEvent {
    match fx {
        Fx::Cleared(clear) => FxEvent::Clear {
            label: clear.label.clone(),
            style: clear_style(clear),
            rows: clear
                .rows
                .iter()
                .filter(|&&y| y >= HIDDEN_ROWS)
                .map(|&y| y - HIDDEN_ROWS)
                .collect(),
            lines: clear.rows.len(),
            combo: clear.combo,
            back_to_back: clear.back_to_back,
            attack: clear.attack,
        },
        Fx::HardDropped => FxEvent::HardDrop,
        Fx::GarbageLanded(lines) => FxEvent::Garbage { lines: *lines },
        Fx::LevelUp(level) => FxEvent::LevelUp { level: *level },
        Fx::KnockedOut(label) => FxEvent::Knockout {
            label: label.clone(),
        },
        Fx::Victory(label) => FxEvent::Victory {
            label: label.clone(),
        },
    }
}

fn clear_style(clear: &Clear) -> ClearStyle {
    if clear.perfect {
        ClearStyle::Perfect
    } else if clear.spin != Spin::NoSpin {
        ClearStyle::Spin
    } else if clear.rows.len() >= 4 {
        ClearStyle::Tetris
    } else {
        ClearStyle::Plain
    }
}
