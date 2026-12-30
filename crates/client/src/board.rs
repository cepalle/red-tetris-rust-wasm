//! Pure board display helpers: overlaying active piece/ghost, silhouettes, preview shapes.

use red_tetris_protocol::GameView;

pub fn empty(rows: usize) -> Vec<String> {
    vec!["..........".to_owned(); rows]
}

/// The board in colour, with the falling piece and optionally its ghost.
pub fn colored(ghost: bool, game: &GameView) -> Vec<String> {
    let Some(piece) = game.piece else {
        return game.board.clone();
    };
    let mut rows = game.board.clone();
    if ghost {
        overlay(&mut rows, piece.to_ascii_lowercase(), &game.ghost);
    }
    overlay(&mut rows, piece, &game.cells);
    rows
}

fn overlay(rows: &mut [String], mark: char, squares: &[(i32, i32)]) {
    for &(x, y) in squares {
        if x < 0 || y < 0 {
            continue;
        }
        let (ux, uy) = (x as usize, y as usize);
        if let Some(row) = rows.get_mut(uy) {
            if ux < row.len() && row.is_ascii() {
                // SAFETY: row is ASCII single-byte characters, verified above.
                let bytes = unsafe { row.as_bytes_mut() };
                bytes[ux] = mark as u8;
            }
        }
    }
}

/// What opponents see: column heights only.
pub fn silhouette(game: &GameView) -> Vec<String> {
    let rows = game.board.len();
    (1..=rows)
        .map(|y| {
            game.spectrum
                .iter()
                .map(|&height| if height > rows - y { 'R' } else { '.' })
                .collect()
        })
        .collect()
}

pub const fn preview_shape(piece: char) -> &'static [&'static str] {
    match piece {
        'I' => &["IIII"],
        'J' => &["J  ", "JJJ"],
        'L' => &["  L", "LLL"],
        'O' => &["OO", "OO"],
        'S' => &[" SS", "SS "],
        'T' => &[" T ", "TTT"],
        _ => &["ZZ ", " ZZ"],
    }
}

pub fn square_class(kind: char) -> String {
    if kind == ' ' {
        String::new()
    } else if kind == '.' {
        "square".to_owned()
    } else if kind.is_ascii_lowercase() {
        format!("ghost ghost-{kind}")
    } else {
        format!("block block-{kind}")
    }
}
