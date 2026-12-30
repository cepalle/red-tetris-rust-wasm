//! Tetrominoes and the Super Rotation System (SRS + 180° kicks).

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Piece {
    I = 0,
    J = 1,
    L = 2,
    O = 3,
    S = 4,
    T = 5,
    Z = 6,
}

impl Piece {
    pub const ALL: [Piece; 7] = [
        Piece::I,
        Piece::J,
        Piece::L,
        Piece::O,
        Piece::S,
        Piece::T,
        Piece::Z,
    ];

    pub const fn letter(self) -> char {
        match self {
            Piece::I => 'I',
            Piece::J => 'J',
            Piece::L => 'L',
            Piece::O => 'O',
            Piece::S => 'S',
            Piece::T => 'T',
            Piece::Z => 'Z',
        }
    }

    pub const fn from_letter(ch: char) -> Option<Piece> {
        match ch {
            'I' => Some(Piece::I),
            'J' => Some(Piece::J),
            'L' => Some(Piece::L),
            'O' => Some(Piece::O),
            'S' => Some(Piece::S),
            'T' => Some(Piece::T),
            'Z' => Some(Piece::Z),
            _ => None,
        }
    }

    pub const fn box_size(self) -> i32 {
        match self {
            Piece::I | Piece::O => 4,
            _ => 3,
        }
    }

    const fn spawn_shape(self) -> [(i32, i32); 4] {
        match self {
            Piece::I => [(0, 1), (1, 1), (2, 1), (3, 1)],
            Piece::J => [(0, 0), (0, 1), (1, 1), (2, 1)],
            Piece::L => [(2, 0), (0, 1), (1, 1), (2, 1)],
            Piece::O => [(1, 0), (2, 0), (1, 1), (2, 1)],
            Piece::S => [(1, 0), (2, 0), (0, 1), (1, 1)],
            Piece::T => [(1, 0), (0, 1), (1, 1), (2, 1)],
            Piece::Z => [(0, 0), (1, 0), (1, 1), (2, 1)],
        }
    }
}

/// Orientation in clockwise order from spawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Facing {
    Spawn = 0,
    East = 1,
    South = 2,
    West = 3,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::Spawn, Facing::East, Facing::South, Facing::West];

    pub const fn from_index(index: usize) -> Option<Facing> {
        match index {
            0 => Some(Facing::Spawn),
            1 => Some(Facing::East),
            2 => Some(Facing::South),
            3 => Some(Facing::West),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Turn {
    Clockwise,
    CounterClockwise,
    HalfTurn,
}

impl Turn {
    pub const ALL: [Turn; 3] = [Turn::Clockwise, Turn::CounterClockwise, Turn::HalfTurn];
}

/// A piece on the board. `(x, y)` is the top-left corner of its bounding box,
/// with `y` growing downwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub piece: Piece,
    pub facing: Facing,
    pub x: i32,
    pub y: i32,
}

impl Placement {
    pub const fn shift(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

type ShapeTable = [[[(i32, i32); 4]; 4]; 7];

fn shapes() -> &'static ShapeTable {
    static SHAPES: OnceLock<ShapeTable> = OnceLock::new();
    SHAPES.get_or_init(|| {
        let mut table = [[[(0, 0); 4]; 4]; 7];
        for piece in Piece::ALL {
            let mut current = piece.spawn_shape();
            let size = piece.box_size();
            for entry in &mut table[piece as usize] {
                *entry = current;
                if piece != Piece::O {
                    for cell in &mut current {
                        let (cx, cy) = *cell;
                        *cell = (size - 1 - cy, cx);
                    }
                }
            }
        }
        table
    })
}

/// The four board squares a placement occupies.
pub fn cells_of(at: Placement) -> [(i32, i32); 4] {
    let shape = shapes()[at.piece as usize][at.facing as usize];
    shape.map(|(cx, cy)| (at.x + cx, at.y + cy))
}

/// Where a piece enters: centred, straddling the edge of the visible field.
pub const fn spawn_at(hidden_rows: usize, piece: Piece) -> Placement {
    Placement {
        piece,
        facing: Facing::Spawn,
        x: 3,
        y: hidden_rows as i32 - 2,
    }
}

pub const fn turn_facing(turn: Turn, from: Facing) -> Facing {
    let quarters = match turn {
        Turn::Clockwise => 1,
        Turn::HalfTurn => 2,
        Turn::CounterClockwise => 3,
    };
    match (from as usize + quarters) % 4 {
        0 => Facing::Spawn,
        1 => Facing::East,
        2 => Facing::South,
        _ => Facing::West,
    }
}

/// Displacements to try, in order, when turning a piece.
/// Board coordinates: a negative `dy` moves the piece up.
pub fn kicks(piece: Piece, from: Facing, turn: Turn) -> Vec<(i32, i32)> {
    if piece == Piece::O {
        return vec![(0, 0)];
    }
    if turn == Turn::HalfTurn {
        return half_turn_kicks(from)
            .into_iter()
            .map(|(dx, dy)| (dx, -dy))
            .collect();
    }
    let offsets = if piece == Piece::I {
        offsets_i
    } else {
        offsets_jlstz
    };
    let a = offsets(from);
    let b = offsets(turn_facing(turn, from));
    let mut displacements = [(0, 0); 5];
    for i in 0..5 {
        displacements[i] = (a[i].0 - b[i].0, a[i].1 - b[i].1);
    }
    let unkicked = displacements[0];
    displacements
        .into_iter()
        .map(|(dx, dy)| (dx - unkicked.0, -(dy - unkicked.1)))
        .collect()
}

// SRS offset data, with y pointing up as it is usually published.

const fn offsets_jlstz(facing: Facing) -> [(i32, i32); 5] {
    match facing {
        Facing::East => [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
        Facing::West => [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
        Facing::Spawn | Facing::South => [(0, 0); 5],
    }
}

const fn offsets_i(facing: Facing) -> [(i32, i32); 5] {
    match facing {
        Facing::Spawn => [(0, 0), (-1, 0), (2, 0), (-1, 0), (2, 0)],
        Facing::East => [(-1, 0), (0, 0), (0, 0), (0, 1), (0, -2)],
        Facing::South => [(-1, 1), (1, 1), (-2, 1), (1, 0), (-2, 0)],
        Facing::West => [(0, 1), (0, 1), (0, 1), (0, -1), (0, 2)],
    }
}

const fn half_turn_kicks(facing: Facing) -> [(i32, i32); 6] {
    match facing {
        Facing::Spawn => [(0, 0), (0, 1), (1, 1), (-1, 1), (1, 0), (-1, 0)],
        Facing::South => [(0, 0), (0, -1), (-1, -1), (1, -1), (-1, 0), (1, 0)],
        Facing::East => [(0, 0), (1, 0), (1, 2), (1, 1), (0, 2), (0, 1)],
        Facing::West => [(0, 0), (-1, 0), (-1, 2), (-1, 1), (0, 2), (0, 1)],
    }
}
