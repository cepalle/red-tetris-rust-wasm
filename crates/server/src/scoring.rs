//! Points and attack power awarded for locking a piece.

use crate::board::Board;
use crate::piece::{Facing, Piece, Placement};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spin {
    NoSpin,
    Mini,
    Full,
}

/// Three-corner T-spin detection.
///
/// `last_kick` is the index of the wall kick that got the piece there, if its
/// last move was a rotation.
pub fn detect_spin(board: &Board, last_kick: Option<usize>, at: Placement) -> Spin {
    let Some(kick) = last_kick else {
        return Spin::NoSpin;
    };
    if at.piece != Piece::T {
        return Spin::NoSpin;
    }
    let corner = |dx: i32, dy: i32| board.solid_at((at.x + 1 + dx, at.y + 1 + dy));
    let top_left = corner(-1, -1);
    let top_right = corner(1, -1);
    let bottom_left = corner(-1, 1);
    let bottom_right = corner(1, 1);

    let filled = usize::from(top_left)
        + usize::from(top_right)
        + usize::from(bottom_left)
        + usize::from(bottom_right);
    if filled < 3 {
        return Spin::NoSpin;
    }

    let front_filled = match at.facing {
        Facing::Spawn => top_left && top_right,
        Facing::East => top_right && bottom_right,
        Facing::South => bottom_left && bottom_right,
        Facing::West => top_left && bottom_left,
    };

    if front_filled || kick == 4 {
        Spin::Full
    } else {
        Spin::Mini
    }
}

/// What happened when a piece locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lock {
    pub cleared: usize,
    pub spin: Spin,
    pub level: i32,
    /// Line-clearing locks in a row before this one; 0 for the first.
    pub combo: i32,
    pub back_to_back: bool,
    pub perfect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Award {
    pub points: i64,
    pub attack: i32,
    pub back_to_back: bool,
    pub label: &'static str,
}

pub fn award(lock: Lock) -> Award {
    let (name, base_points, base_attack) = base(lock.spin, lock.cleared);
    if lock.cleared == 0 {
        return Award {
            points: base_points * lock.level as i64,
            attack: 0,
            back_to_back: lock.back_to_back,
            label: name,
        };
    }

    let difficult = lock.spin != Spin::NoSpin || lock.cleared >= 4;
    let streak = lock.back_to_back && difficult;
    // Base points are multiples of 200 for difficult clears, so x1.5 is exact.
    let streak_points = if streak {
        base_points * lock.level as i64 * 3 / 2
    } else {
        base_points * lock.level as i64
    };
    let perfect_points = if lock.perfect {
        3000 * lock.level as i64
    } else {
        0
    };
    let perfect_attack = if lock.perfect { 6 } else { 0 };

    Award {
        points: streak_points + 50 * lock.combo as i64 * lock.level as i64 + perfect_points,
        attack: base_attack + i32::from(streak) + combo_attack(lock.combo) + perfect_attack,
        back_to_back: difficult,
        label: if lock.perfect { "PERFECT CLEAR" } else { name },
    }
}

const fn combo_attack(combo: i32) -> i32 {
    if combo >= 7 {
        4
    } else if combo >= 5 {
        3
    } else if combo >= 3 {
        2
    } else if combo >= 1 {
        1
    } else {
        0
    }
}

const fn base(spin: Spin, cleared: usize) -> (&'static str, i64, i32) {
    match spin {
        Spin::Full => match cleared {
            0 => ("T-SPIN", 400, 0),
            1 => ("T-SPIN SINGLE", 800, 2),
            2 => ("T-SPIN DOUBLE", 1200, 4),
            _ => ("T-SPIN TRIPLE", 1600, 6),
        },
        Spin::Mini => match cleared {
            0 => ("T-SPIN MINI", 100, 0),
            1 => ("T-SPIN MINI SINGLE", 200, 0),
            _ => ("T-SPIN MINI DOUBLE", 400, 1),
        },
        Spin::NoSpin => match cleared {
            0 => ("", 0, 0),
            1 => ("SINGLE", 100, 0),
            2 => ("DOUBLE", 300, 1),
            3 => ("TRIPLE", 500, 2),
            _ => ("TETRIS", 800, 4),
        },
    }
}
