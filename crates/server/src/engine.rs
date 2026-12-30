//! Pure single-player game engine.

use red_tetris_protocol::Action;

use crate::board::{Board, GarbageRow};
use crate::piece::{kicks, spawn_at, turn_facing, Piece, Placement, Turn};
use crate::rng::PieceStream;
use crate::rules::{
    gravity_interval, level_for, GarbageStyle, Millis, Mode, Options, LOCK_DELAY,
    MAX_GARBAGE_PER_DROP, MAX_LOCK_RESETS, SPRINT_GOAL,
};
use crate::scoring::{award, detect_spin, Lock, Spin};

/// Garbage on its way to a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attack {
    pub lines: i32,
    pub hole: usize,
    /// Time left before it may land.
    pub delay: Millis,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub board: Board,
    pub active: Option<Placement>,
    pub upcoming: PieceStream,
    /// Pieces taken from the sequence so far.
    pub drawn: usize,
    pub held: Option<Piece>,
    pub can_hold: bool,
    pub incoming: Vec<Attack>,
    pub score: i64,
    pub level: i32,
    pub lines: i32,
    /// Line-clearing locks in a row, minus one; -1 when there is no streak.
    pub combo: i32,
    pub back_to_back: bool,
    pub placed: i32,
    pub sent: i32,
    pub gravity_clock: Millis,
    /// Time spent on the ground; always 0 while the piece can still fall.
    pub lock_clock: Millis,
    pub lock_resets: usize,
    /// Index of the wall kick used, if the last move was a rotation.
    pub last_kick: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clear {
    pub label: String,
    pub spin: Spin,
    /// Cleared rows, as indices into the whole board.
    pub rows: Vec<usize>,
    pub combo: i32,
    pub back_to_back: bool,
    pub perfect: bool,
    pub attack: i32,
}

/// Noteworthy moments, for the client to dramatise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fx {
    Cleared(Clear),
    HardDropped,
    GarbageLanded(i32),
    LevelUp(i32),
    KnockedOut(String),
    Victory(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    StillPlaying,
    ToppedOut,
    SprintCompleted,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub game: Game,
    /// Garbage lines sent to opponents, after cancelling incoming ones.
    pub attack: i32,
    pub fx: Vec<Fx>,
    pub outcome: Outcome,
}

impl Step {
    fn quietly(game: Game) -> Self {
        Self {
            game,
            attack: 0,
            fx: Vec::new(),
            outcome: Outcome::StillPlaying,
        }
    }
}

/// A fresh game with its first piece in play.
pub fn new_game(options: &Options, shown_rows: usize, mut upcoming: PieceStream) -> Game {
    let board = Board::empty(shown_rows);
    let first = upcoming.next_piece();
    let active = enter(&board, first);
    Game {
        board,
        active,
        upcoming,
        drawn: 1,
        held: None,
        can_hold: true,
        incoming: Vec::new(),
        score: 0,
        level: options.start_level,
        lines: 0,
        combo: -1,
        back_to_back: false,
        placed: 0,
        sent: 0,
        gravity_clock: 0,
        lock_clock: 0,
        lock_resets: 0,
        last_kick: None,
    }
}

/// Where a new piece appears, one row higher than usual if need be.
pub fn enter(board: &Board, piece: Piece) -> Option<Placement> {
    let spawn = spawn_at(crate::board::HIDDEN_ROWS, piece);
    [spawn, spawn.shift(0, -1)]
        .into_iter()
        .find(|&at| board.fits(at))
}

/// Queue incoming garbage.
pub fn receive(attack: Attack, game: &Game) -> Game {
    let mut next = game.clone();
    next.incoming.push(attack);
    next
}

/// Apply a player's action. `None` means it had no effect.
pub fn act(options: &Options, action: Action, game: &Game) -> Option<Step> {
    let at = game.active?;
    match action {
        Action::MoveLeft => slide(-1, at, game).map(Step::quietly),
        Action::MoveRight => slide(1, at, game).map(Step::quietly),
        Action::SoftDrop => soft_drop(at, game).map(Step::quietly),
        Action::HardDrop => Some(hard_drop(options, at, game)),
        Action::RotateClockwise => rotate(Turn::Clockwise, at, game).map(Step::quietly),
        Action::RotateCounterClockwise => {
            rotate(Turn::CounterClockwise, at, game).map(Step::quietly)
        }
        Action::RotateHalf => rotate(Turn::HalfTurn, at, game).map(Step::quietly),
        Action::Hold => hold(at.piece, game),
    }
}

fn slide(dx: i32, at: Placement, game: &Game) -> Option<Game> {
    let moved = at.shift(dx, 0);
    if game.board.fits(moved) {
        let mut next = game.clone();
        next.last_kick = None;
        Some(settle(at, moved, next))
    } else {
        None
    }
}

fn soft_drop(at: Placement, game: &Game) -> Option<Game> {
    if resting(&game.board, at) {
        return None;
    }
    let mut next = game.clone();
    next.active = Some(at.shift(0, 1));
    next.score += 1;
    next.gravity_clock = 0;
    next.last_kick = None;
    Some(next)
}

fn hard_drop(options: &Options, at: Placement, game: &Game) -> Step {
    let target = game.board.landing(at);
    let mut next = game.clone();
    next.score += 2 * (target.y - at.y) as i64;
    // Keep last_kick intact so T-spins survive hard drop.
    lock(options, Landing::Dropped, target, next)
}

/// The placement reached by turning a piece, with the index of the wall kick
/// that made it fit.
pub fn turned(board: &Board, turn: Turn, at: Placement) -> Option<(usize, Placement)> {
    let next_facing = turn_facing(turn, at.facing);
    kicks(at.piece, at.facing, turn)
        .into_iter()
        .enumerate()
        .map(|(idx, (dx, dy))| {
            let mut candidate = at.shift(dx, dy);
            candidate.facing = next_facing;
            (idx, candidate)
        })
        .find(|(_, candidate)| board.fits(*candidate))
}

fn rotate(turn: Turn, at: Placement, game: &Game) -> Option<Game> {
    let (kick, moved) = turned(&game.board, turn, at)?;
    let mut next = game.clone();
    next.last_kick = Some(kick);
    Some(settle(at, moved, next))
}

fn hold(piece: Piece, game: &Game) -> Option<Step> {
    if !game.can_hold {
        return None;
    }
    let prev_held = game.held;
    let mut stowed = game.clone();
    stowed.held = Some(piece);
    stowed.can_hold = false;
    Some(match prev_held {
        Some(swapped) => deploy(swapped, stowed),
        None => deploy_next(stowed),
    })
}

fn resting(board: &Board, at: Placement) -> bool {
    !board.fits(at.shift(0, 1))
}

/// Commit a sideways or rotating move. Moving a piece that is already on the
/// ground restarts its lock delay, a limited number of times.
fn settle(from: Placement, to: Placement, mut game: Game) -> Game {
    game.active = Some(to);
    if !resting(&game.board, to) {
        game.lock_clock = 0;
    } else if resting(&game.board, from) && game.lock_resets < MAX_LOCK_RESETS {
        game.lock_clock = 0;
        game.lock_resets += 1;
    }
    game
}

/// Let time pass: attacks get closer, and the piece falls or locks.
pub fn tick(options: &Options, elapsed: Millis, game: &Game) -> Step {
    let Some(at) = game.active else {
        return Step::quietly(game.clone());
    };
    let mut waited = game.clone();
    for attack in &mut waited.incoming {
        attack.delay = (attack.delay - elapsed).max(0);
    }
    if !resting(&waited.board, at) {
        Step::quietly(fall(elapsed, at, waited))
    } else if waited.lock_clock + elapsed >= LOCK_DELAY {
        lock(options, Landing::Settled, at, waited)
    } else {
        waited.lock_clock += elapsed;
        Step::quietly(waited)
    }
}

fn fall(elapsed: Millis, start: Placement, mut game: Game) -> Game {
    let interval = gravity_interval(game.level);
    let mut at = start;
    let mut clock = game.gravity_clock + elapsed;
    loop {
        if resting(&game.board, at) {
            clock = 0;
            break;
        }
        if clock >= interval {
            at = at.shift(0, 1);
            clock -= interval;
        } else {
            break;
        }
    }
    game.active = Some(at);
    game.gravity_clock = clock;
    if at != start {
        game.last_kick = None;
    }
    game
}

fn deploy(piece: Piece, mut game: Game) -> Step {
    game.gravity_clock = 0;
    game.lock_clock = 0;
    game.lock_resets = 0;
    game.last_kick = None;
    match enter(&game.board, piece) {
        Some(at) => {
            game.active = Some(at);
            Step::quietly(game)
        }
        None => {
            game.active = None;
            Step {
                game,
                attack: 0,
                fx: vec![Fx::KnockedOut("BLOCK OUT".into())],
                outcome: Outcome::ToppedOut,
            }
        }
    }
}

fn deploy_next(mut game: Game) -> Step {
    let piece = game.upcoming.next_piece();
    game.drawn += 1;
    deploy(piece, game)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    Dropped,
    Settled,
}

fn lock(options: &Options, how: Landing, at: Placement, game: Game) -> Step {
    let stamped = game.board.stamp(at);
    if Board::only_hidden(at) {
        let mut lost = game;
        lost.board = stamped;
        lost.active = None;
        return Step {
            game: lost,
            attack: 0,
            fx: vec![Fx::KnockedOut("TOP OUT".into())],
            outcome: Outcome::ToppedOut,
        };
    }

    let (cleared, full_rows) = stamped.clear_full_rows();
    let count = full_rows.len();
    // Detect T-spin against the board before stamping.
    let spin = detect_spin(&game.board, game.last_kick, at);
    let combo = if count > 0 { game.combo + 1 } else { -1 };
    let perfect = count > 0 && cleared.is_clean();
    let prize = award(Lock {
        cleared: count,
        spin,
        level: game.level,
        combo: combo.max(0),
        back_to_back: game.back_to_back,
        perfect,
    });

    let (pending, outgoing) = cancel(prize.attack, &game.incoming);
    // Clearing a line holds garbage back for another piece.
    let (board, buried, incoming, landed) = if count > 0 {
        (cleared, false, pending, 0)
    } else {
        land(options.garbage, &pending, &cleared)
    };

    let prev_level = game.level;
    let level = if options.mode == Mode::Sprint {
        prev_level
    } else {
        level_for(options, game.lines + count as i32)
    };

    let settled = Game {
        board,
        active: None,
        upcoming: game.upcoming,
        drawn: game.drawn,
        held: game.held,
        can_hold: game.can_hold,
        incoming,
        score: game.score + prize.points,
        level,
        lines: game.lines + count as i32,
        combo,
        back_to_back: prize.back_to_back,
        placed: game.placed + 1,
        sent: game.sent + outgoing,
        gravity_clock: game.gravity_clock,
        lock_clock: game.lock_clock,
        lock_resets: game.lock_resets,
        last_kick: game.last_kick,
    };

    let mut fx = Vec::new();
    if level > prev_level {
        fx.push(Fx::LevelUp(level));
    }
    if how == Landing::Dropped && count == 0 && spin == Spin::NoSpin {
        fx.push(Fx::HardDropped);
    }
    if count > 0 || spin != Spin::NoSpin {
        fx.push(Fx::Cleared(Clear {
            label: prize.label.to_owned(),
            spin,
            rows: full_rows,
            combo: combo.max(0),
            back_to_back: count > 0 && game.back_to_back && prize.back_to_back,
            perfect,
            attack: prize.attack,
        }));
    }
    if landed > 0 {
        fx.push(Fx::GarbageLanded(landed));
    }

    if options.mode == Mode::Sprint && settled.lines >= SPRINT_GOAL {
        fx.push(Fx::Victory("40L COMPLETE!".into()));
        Step {
            game: settled,
            attack: outgoing,
            fx,
            outcome: Outcome::SprintCompleted,
        }
    } else if buried {
        fx.push(Fx::KnockedOut("TOP OUT".into()));
        Step {
            game: settled,
            attack: outgoing,
            fx,
            outcome: Outcome::ToppedOut,
        }
    } else {
        let mut ready = settled;
        ready.can_hold = true;
        let mut next = deploy_next(ready);
        next.attack = outgoing;
        fx.extend(next.fx);
        next.fx = fx;
        next
    }
}

/// Spend an attack on cancelling incoming garbage, oldest first.
fn cancel(mut power: i32, incoming: &[Attack]) -> (Vec<Attack>, i32) {
    let mut iter = incoming.iter().copied();
    let mut pending = Vec::new();
    for attack in iter.by_ref() {
        if power >= attack.lines {
            power -= attack.lines;
        } else if power > 0 {
            pending.push(weaken(power, attack));
            power = 0;
            pending.extend(iter);
            break;
        } else {
            pending.push(attack);
            pending.extend(iter);
            break;
        }
    }
    (pending, power)
}

const fn weaken(amount: i32, attack: Attack) -> Attack {
    Attack {
        lines: attack.lines - amount,
        hole: attack.hole,
        delay: attack.delay,
    }
}

/// Let garbage whose delay has run out land, up to the per-drop limit.
fn land(style: GarbageStyle, pending: &[Attack], board0: &Board) -> (Board, bool, Vec<Attack>, i32) {
    if style == GarbageStyle::Off {
        return (board0.clone(), false, pending.to_vec(), 0);
    }
    let mut board = board0.clone();
    let mut buried = false;
    let mut waiting = Vec::new();
    let mut landed = 0;

    for &attack in pending {
        let n = attack.lines.min(MAX_GARBAGE_PER_DROP - landed);
        if attack.delay > 0 || n == 0 {
            waiting.push(attack);
        } else {
            let kind = match style {
                GarbageStyle::Holes => GarbageRow::WithHole(attack.hole),
                GarbageStyle::Indestructible => GarbageRow::SolidSteel,
                GarbageStyle::Off => unreachable!(),
            };
            let (raised, overflowed) = board.push_up(n as usize, kind);
            board = raised;
            buried |= overflowed;
            if n < attack.lines {
                waiting.push(weaken(n, attack));
            }
            landed += n;
        }
    }

    (board, buried, waiting, landed)
}
