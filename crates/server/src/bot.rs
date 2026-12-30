//! Computer players: one-ply search over every reachable hard drop.

use red_tetris_protocol::{Action, Difficulty};

use crate::board::{Board, Cell, HIDDEN_ROWS, WIDTH};
use crate::engine::{turned, Game};
use crate::piece::{spawn_at, turn_facing, Facing, Piece, Placement, Turn};
use crate::rng::Rng;
use crate::rules::Millis;

/// Time between two actions.
pub const fn action_interval(difficulty: Difficulty) -> Millis {
    match difficulty {
        Difficulty::Easy => 260,
        Difficulty::Medium => 145,
        Difficulty::Hard => 85,
        Difficulty::Master => 50,
    }
}

/// How far off the judgement of a position may be.
const fn noise(difficulty: Difficulty) -> f64 {
    match difficulty {
        Difficulty::Easy => 3.5,
        Difficulty::Medium => 0.9,
        Difficulty::Hard => 0.2,
        Difficulty::Master => 0.0,
    }
}

/// Whether the bot keeps the right-hand column open to score Tetrises.
const fn builds_well(difficulty: Difficulty) -> bool {
    matches!(difficulty, Difficulty::Hard | Difficulty::Master)
}

/// The actions that place the current piece, ending in a hard drop.
pub fn plan(difficulty: Difficulty, game: &Game, rng: &mut Rng) -> Vec<Action> {
    let mut candidates = Vec::new();
    if let Some(active) = game.active {
        drops(&game.board, &[], active, &mut candidates);
        if difficulty != Difficulty::Easy && game.can_hold {
            let swapped = game.held.unwrap_or_else(|| game.upcoming.peek(1)[0]);
            let entry = spawn_at(HIDDEN_ROWS, swapped);
            if swapped != active.piece && game.board.fits(entry) {
                drops(&game.board, &[Action::Hold], entry, &mut candidates);
            }
        }
    }

    if candidates.is_empty() {
        return vec![Action::HardDrop];
    }

    let n = noise(difficulty);
    let mut best_score = f64::NEG_INFINITY;
    let mut best_actions = Vec::new();

    for (board, actions) in candidates {
        let (after, cleared) = board.clear_full_rows();
        let offset = if n > 0.0 {
            (rng.unit() * 2.0 - 1.0) * n
        } else {
            0.0
        };
        let score = evaluate(difficulty, cleared.len(), &after) + offset;
        // Strict greater ensures the earliest of equal scores wins.
        if score > best_score {
            best_score = score;
            best_actions = actions;
        }
    }

    best_actions
}

/// Every board reachable by turning, sliding and dropping a piece from where
/// it is, with the actions that lead there.
fn drops(board: &Board, prefix: &[Action], start: Placement, out: &mut Vec<(Board, Vec<Action>)>) {
    let targets: &[Facing] = if start.piece == Piece::O {
        &[Facing::Spawn]
    } else {
        &Facing::ALL
    };

    for &target in targets {
        let turn_options: Vec<(Option<Action>, Placement)> = if target == start.facing {
            vec![(None, start)]
        } else {
            Turn::ALL
                .into_iter()
                .filter(|&turn| turn_facing(turn, start.facing) == target)
                .filter_map(|turn| turned(board, turn, start).map(|(_, at)| (Some(turn_action(turn)), at)))
                .collect()
        };

        for (turn_act, at) in turn_options {
            let mut left_reaches = Vec::new();
            let mut n = 1i32;
            loop {
                let moved = at.shift(-n, 0);
                if board.fits(moved) {
                    left_reaches.push((Action::MoveLeft, n as usize, moved));
                    n += 1;
                } else {
                    break;
                }
            }
            left_reaches.reverse();

            let mut right_reaches = Vec::new();
            let mut n = 1i32;
            loop {
                let moved = at.shift(n, 0);
                if board.fits(moved) {
                    right_reaches.push((Action::MoveRight, n as usize, moved));
                    n += 1;
                } else {
                    break;
                }
            }

            let sideways = left_reaches
                .into_iter()
                .chain(std::iter::once((Action::MoveLeft, 0, at)))
                .chain(right_reaches);

            for (slide_action, count, moved) in sideways {
                let landed = board.landing(moved);
                if Board::only_hidden(landed) {
                    continue;
                }
                let mut actions = Vec::with_capacity(prefix.len() + 1 + count + 1);
                actions.extend_from_slice(prefix);
                if let Some(a) = turn_act {
                    actions.push(a);
                }
                actions.extend(std::iter::repeat_n(slide_action, count));
                actions.push(Action::HardDrop);
                out.push((board.stamp(landed), actions));
            }
        }
    }
}

const fn turn_action(turn: Turn) -> Action {
    match turn {
        Turn::Clockwise => Action::RotateClockwise,
        Turn::CounterClockwise => Action::RotateCounterClockwise,
        Turn::HalfTurn => Action::RotateHalf,
    }
}

/// How good a board looks; higher is better.
fn evaluate(difficulty: Difficulty, cleared: usize, board: &Board) -> f64 {
    let heights = board.column_heights();
    let tallest = *heights.iter().max().unwrap_or(&0);
    let (holes, covered_cells) = buried_cells(board);

    let keeps_well = builds_well(difficulty) && tallest <= 11;
    let surface = if keeps_well {
        &heights[..WIDTH - 1]
    } else {
        &heights[..]
    };
    let bumpiness: usize = surface
        .windows(2)
        .map(|w| w[0].abs_diff(w[1]))
        .sum();

    let clear_reward = if !builds_well(difficulty) {
        cleared as f64 * 3.5
    } else if tallest > 12 {
        cleared as f64 * 7.5
    } else {
        match cleared {
            0 => 0.0,
            1 => 1.4,
            2 => 3.8,
            3 => 7.2,
            _ => 16.5,
        }
    };

    let well_bonus = if keeps_well {
        let well = heights[WIDTH - 1] as i32;
        let edge = heights[WIDTH - 2] as i32;
        (edge - well).clamp(0, 4) as f64 * 0.55
    } else {
        0.0
    };

    let danger_penalty = if tallest > 12 {
        (tallest - 12) as f64 * 2.4
    } else {
        0.0
    };

    let total_height: usize = heights.iter().sum();

    clear_reward
        + well_bonus
        - total_height as f64 * 0.52
        - holes as f64 * 6.8
        - covered_cells as f64 * 0.25
        - bumpiness as f64 * 0.36
        - danger_penalty
}

/// The number of empty cells with something above them, and the total number
/// of blocks sitting above such cells.
fn buried_cells(board: &Board) -> (usize, usize) {
    let mut holes = 0usize;
    let mut covered = 0usize;
    for x in 0..WIDTH {
        let mut above = 0usize;
        for row in board.rows() {
            if row[x] != Cell::Empty {
                above += 1;
            } else if above > 0 {
                holes += 1;
                covered += above;
            }
        }
    }
    (holes, covered)
}
