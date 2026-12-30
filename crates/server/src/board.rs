//! The playing field. Row 0 is the top; the first `HIDDEN_ROWS` rows are above
//! the visible area.

use crate::piece::{cells_of, Piece, Placement};

pub const WIDTH: usize = 10;
pub const HIDDEN_ROWS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Filled(Piece),
    /// A garbage block that clears like any other.
    Garbage,
    /// A garbage block that never clears.
    Steel,
}

impl Cell {
    pub const fn letter(self) -> char {
        match self {
            Cell::Empty => '.',
            Cell::Filled(piece) => piece.letter(),
            Cell::Garbage => 'G',
            Cell::Steel => 'X',
        }
    }

    pub const fn from_letter(ch: char) -> Option<Cell> {
        match ch {
            '.' => Some(Cell::Empty),
            'G' => Some(Cell::Garbage),
            'X' => Some(Cell::Steel),
            other => match Piece::from_letter(other) {
                Some(piece) => Some(Cell::Filled(piece)),
                None => None,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    grid: Vec<[Cell; WIDTH]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GarbageRow {
    /// Clearable, with a gap in this column.
    WithHole(usize),
    SolidSteel,
}

impl Board {
    /// An empty board with this many visible rows.
    pub fn empty(visible_rows: usize) -> Self {
        Self {
            grid: vec![[Cell::Empty; WIDTH]; HIDDEN_ROWS + visible_rows],
        }
    }

    pub fn from_rows(rows: Vec<[Cell; WIDTH]>) -> Self {
        Self { grid: rows }
    }

    /// Every row, hidden ones included.
    pub fn rows(&self) -> &[[Cell; WIDTH]] {
        &self.grid
    }

    pub fn visible(&self) -> &[[Cell; WIDTH]] {
        if self.grid.len() <= HIDDEN_ROWS {
            &[]
        } else {
            &self.grid[HIDDEN_ROWS..]
        }
    }

    pub fn height(&self) -> usize {
        self.grid.len()
    }

    pub fn visible_rows(&self) -> usize {
        self.grid.len().saturating_sub(HIDDEN_ROWS)
    }

    pub fn get(&self, x: usize, y: usize) -> Cell {
        self.grid[y][x]
    }

    /// Whether a square blocks movement. Walls and floor do; the open sky doesn't.
    pub fn solid_at(&self, (x, y): (i32, i32)) -> bool {
        if x < 0 || x >= WIDTH as i32 || y >= self.height() as i32 {
            true
        } else if y < 0 {
            false
        } else {
            self.grid[y as usize][x as usize] != Cell::Empty
        }
    }

    pub fn fits(&self, at: Placement) -> bool {
        cells_of(at).into_iter().all(|sq| !self.solid_at(sq))
    }

    /// Where a placement ends up when dropped straight down.
    pub fn landing(&self, mut at: Placement) -> Placement {
        loop {
            let lower = at.shift(0, 1);
            if self.fits(lower) {
                at = lower;
            } else {
                return at;
            }
        }
    }

    /// Whether a placement lies entirely above the visible area.
    pub fn only_hidden(at: Placement) -> bool {
        cells_of(at).into_iter().all(|(_, y)| y < HIDDEN_ROWS as i32)
    }

    /// Write a placement into the board, returning a new board.
    pub fn stamp(&self, at: Placement) -> Self {
        let mut grid = self.grid.clone();
        let h = grid.len() as i32;
        for (x, y) in cells_of(at) {
            if y >= 0 && y < h && x >= 0 && x < WIDTH as i32 {
                grid[y as usize][x as usize] = Cell::Filled(at.piece);
            }
        }
        Self { grid }
    }

    /// Remove complete rows, returning the new board and their indices from top to bottom.
    pub fn clear_full_rows(&self) -> (Self, Vec<usize>) {
        let mut full = Vec::new();
        let mut kept = Vec::with_capacity(self.grid.len());
        for (y, row) in self.grid.iter().enumerate() {
            if row.iter().all(|&c| c != Cell::Empty && c != Cell::Steel) {
                full.push(y);
            } else {
                kept.push(*row);
            }
        }
        if full.is_empty() {
            return (self.clone(), full);
        }
        let mut grid = Vec::with_capacity(self.grid.len());
        grid.resize(full.len(), [Cell::Empty; WIDTH]);
        grid.extend(kept);
        (Self { grid }, full)
    }

    /// Push garbage in from below. The flag tells whether blocks were pushed off
    /// the top of the board.
    pub fn push_up(&self, count: usize, kind: GarbageRow) -> (Self, bool) {
        let split = count.min(self.grid.len());
        let lost = self.grid[..split]
            .iter()
            .any(|row| row.iter().any(|&c| c != Cell::Empty));
        let mut grid = Vec::with_capacity(self.grid.len());
        grid.extend_from_slice(&self.grid[split..]);
        let garbage = match kind {
            GarbageRow::SolidSteel => [Cell::Steel; WIDTH],
            GarbageRow::WithHole(hole) => {
                let mut row = [Cell::Garbage; WIDTH];
                if hole < WIDTH {
                    row[hole] = Cell::Empty;
                }
                row
            }
        };
        grid.resize(grid.len() + count, garbage);
        if grid.len() > self.grid.len() {
            grid.truncate(self.grid.len());
        }
        (Self { grid }, lost)
    }

    pub fn is_clean(&self) -> bool {
        self.grid
            .iter()
            .all(|row| row.iter().all(|&c| c == Cell::Empty))
    }

    /// Height of the stack in each column, hidden rows included.
    pub fn column_heights(&self) -> [usize; WIDTH] {
        column_heights_of(&self.grid)
    }

    /// The skyline opponents see: column heights within the visible area.
    pub fn spectrum(&self) -> [usize; WIDTH] {
        column_heights_of(self.visible())
    }
}

fn column_heights_of(grid: &[[Cell; WIDTH]]) -> [usize; WIDTH] {
    let h = grid.len();
    let mut heights = [0; WIDTH];
    for (x, slot) in heights.iter_mut().enumerate() {
        *slot = grid
            .iter()
            .position(|row| row[x] != Cell::Empty)
            .map_or(0, |y| h - y);
    }
    heights
}
