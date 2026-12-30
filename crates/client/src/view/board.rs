//! Drawing boards and piece previews with per-row memoization.

use crate::board::{preview_shape, square_class};
use crate::vdom::{class, el, style, text, VNode};

pub fn grid(square_size: i32, rows: &[String]) -> VNode {
    let children: Vec<VNode> = rows.iter().map(|r| row(square_size, r)).collect();
    el(
        "div",
        vec![
            class("grid"),
            style(format!("--square: {square_size}px")),
        ],
        children,
    )
}

fn row(square_size: i32, squares: &str) -> VNode {
    let cells: Vec<VNode> = squares
        .chars()
        .map(|ch| {
            let cls = square_class(ch);
            if cls.is_empty() {
                el("i", vec![], vec![])
            } else {
                el("i", vec![class(cls)], vec![])
            }
        })
        .collect();
    el("div", vec![class("row")], cells).with_memo(format!("{square_size}:{squares}"))
}

pub fn preview(square_size: i32, piece: Option<char>) -> VNode {
    match piece {
        Some(ch) => {
            let rows: Vec<String> = preview_shape(ch).iter().map(|s| (*s).to_owned()).collect();
            grid(square_size, &rows)
        }
        None => el("div", vec![class("no-piece")], vec![text("—")]),
    }
}
