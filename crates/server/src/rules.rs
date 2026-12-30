//! Match options and tunable constants of Red Tetris V4.

pub use red_tetris_protocol::{GarbageStyle, Mode, Options, Targeting};

pub type Millis = i64;

/// How long a grounded piece may still be moved.
pub const LOCK_DELAY: Millis = 500;

/// How many moves may restart the lock delay of one piece.
pub const MAX_LOCK_RESETS: usize = 15;

/// How long an attack is announced before it can land.
pub const GARBAGE_DELAY: Millis = 500;

pub const MAX_GARBAGE_PER_DROP: i32 = 8;

pub const SPRINT_GOAL: i32 = 40;

pub const PREVIEW_LENGTH: usize = 5;

const GRAVITY_TABLE: [Millis; 19] = [
    750, 640, 540, 450, 370, 300, 240, 190, 150, 120, 95, 75, 60, 50, 45, 38, 32, 27, 23,
];

/// Boards grow by two rows per extra player when the ground resizer is on.
pub fn visible_rows_for(options: &Options, players: usize) -> usize {
    if options.ground_resizer {
        20 + (2 * players.saturating_sub(1)).min(8)
    } else {
        20
    }
}

pub fn level_for(options: &Options, cleared_lines: i32) -> i32 {
    options.start_level.max(1) + cleared_lines.div_euclid(10)
}

/// Time a piece takes to fall one row.
pub fn gravity_interval(level: i32) -> Millis {
    if level <= 1 {
        GRAVITY_TABLE[0]
    } else {
        GRAVITY_TABLE
            .get((level - 1) as usize)
            .copied()
            .unwrap_or(20)
    }
}
