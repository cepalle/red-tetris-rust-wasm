pub mod arena;
pub mod board;
pub mod home;
pub mod settings;
pub mod starfield;
pub mod ui;

use crate::model::{Model, Place};
use crate::vdom::{class, el, empty, text, VNode};

pub fn view(model: &Model) -> VNode {
    let screen = match &model.place {
        Place::Offline => el(
            "div",
            vec![class("offline panel")],
            vec![
                el(
                    "h1",
                    vec![class("arcade")],
                    vec![text("CONNECTING TO SERVER...")],
                ),
                el(
                    "p",
                    vec![],
                    vec![text("Waiting for WebSocket link to Red Tetris (Rust & WASM) server.")],
                ),
            ],
        ),
        Place::InLobby { .. } => home::view(model),
        Place::InRoom(visit) => arena::view(model, visit),
    };

    el(
        "div",
        vec![],
        vec![
            starfield::view(),
            if model.settings.scanlines {
                el("div", vec![class("scanlines")], vec![])
            } else {
                empty()
            },
            el("div", vec![class("app")], vec![screen]),
            settings::view(model.panel, &model.settings),
        ],
    )
}
