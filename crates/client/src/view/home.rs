//! Home / lobby screen.

use std::rc::Rc;

use red_tetris_protocol::{parse_name, Mode, RoomSummary};

use crate::model::{Form, Model, Msg, Panel};
use crate::vdom::{attr, class, classes, el, el_ev, empty, text, VAttr, VEvent, VNode};
use crate::view::board;
use crate::view::ui::{self, Look};

pub fn view(model: &Model) -> VNode {
    el(
        "div",
        vec![class("home")],
        vec![
            marquee(),
            ui::problem(model.problem.as_deref()),
            el(
                "div",
                vec![class("home-columns")],
                vec![
                    el(
                        "div",
                        vec![class("panel stack")],
                        vec![
                            el(
                                "h2",
                                vec![class("arcade cyan-text")],
                                vec![text("ENTER ARENA")],
                            ),
                            entrance(&model.form),
                            quick_play(),
                        ],
                    ),
                    el("div", vec![class("panel stack")], room_browser(&model.rooms)),
                ],
            ),
        ],
    )
}

fn marquee() -> VNode {
    el(
        "div",
        vec![class("panel marquee")],
        vec![
            el(
                "div",
                vec![class("marquee-line")],
                vec![
                    board::preview(13, Some('T')),
                    el("h1", vec![class("arcade")], vec![text("RED TETRIS V4")]),
                    board::preview(13, Some('I')),
                ],
            ),
            el(
                "div",
                vec![class("marquee-line")],
                vec![
                    ui::badge("red", "PURE RUST + WASM"),
                    ui::badge("blue", "SRS + T-SPIN + 7-BAG"),
                    ui::badge("gold", "MULTIPLAYER & AI BOTS"),
                    ui::small_button(Look::Neutral, Msg::PanelChanged(Panel::Open), "⚙ SETTINGS"),
                ],
            ),
        ],
    )
}

fn entrance(fields: &Form) -> VNode {
    let valid = parse_name(&fields.room).is_some() && parse_name(&fields.player).is_some();
    let f_room = fields.clone();
    let f_player = fields.clone();
    let f_spec = fields.clone();

    el_ev(
        "form",
        vec![class("stack tight")],
        vec![VEvent::Submit(Msg::FormSubmitted)],
        vec![
            el(
                "div",
                vec![],
                vec![
                    el(
                        "label",
                        vec![class("caption"), attr("for", "room")],
                        vec![text("# ROOM NAME")],
                    ),
                    el_ev(
                        "input",
                        vec![
                            attr("id", "room"),
                            class("field"),
                            attr("maxlength", "16"),
                            attr("placeholder", "arena"),
                            VAttr::PropValue(fields.room.clone()),
                        ],
                        vec![VEvent::Input(Rc::new(move |room| {
                            let mut next = f_room.clone();
                            next.room = room;
                            Msg::FormChanged(next)
                        }))],
                        vec![],
                    ),
                ],
            ),
            el(
                "div",
                vec![],
                vec![
                    el(
                        "label",
                        vec![class("caption"), attr("for", "player")],
                        vec![text("[ PLAYER NAME ]")],
                    ),
                    el_ev(
                        "input",
                        vec![
                            attr("id", "player"),
                            class("field"),
                            attr("maxlength", "16"),
                            attr("placeholder", "Your handle (2-16 chars)"),
                            attr("autocomplete", "nickname"),
                            VAttr::Autofocus(true),
                            VAttr::PropValue(fields.player.clone()),
                        ],
                        vec![VEvent::Input(Rc::new(move |player| {
                            let mut next = f_player.clone();
                            next.player = player;
                            Msg::FormChanged(next)
                        }))],
                        vec![],
                    ),
                ],
            ),
            ui::checkbox(
                fields.spectate,
                true,
                move |spectate| {
                    let mut next = f_spec.clone();
                    next.spectate = spectate;
                    Msg::FormChanged(next)
                },
                "Join as Spectator (watch only)",
            ),
            if valid {
                empty()
            } else {
                el(
                    "p",
                    vec![class("hint warning")],
                    vec![
                        text("Names require 2–16 chars: letters, digits, "),
                        el("code", vec![], vec![text("_")]),
                        text(" or "),
                        el("code", vec![], vec![text("-")]),
                        text("."),
                    ],
                )
            },
            el(
                "button",
                vec![
                    attr("type", "submit"),
                    class("button red wide"),
                    VAttr::Disabled(!valid),
                ],
                vec![text(if fields.spectate {
                    "WATCH ROOM"
                } else {
                    "JOIN / CREATE ROOM"
                })],
            ),
        ],
    )
}

fn quick_play() -> VNode {
    el(
        "div",
        vec![class("subpanel stack tight")],
        vec![
            el(
                "div",
                vec![class("arcade heading gold-text")],
                vec![text("QUICK PLAY (INSTANT START)")],
            ),
            el(
                "div",
                vec![class("thirds")],
                vec![
                    ui::small_button(Look::Cyan, Msg::QuickPlay(Mode::Battle), "SOLO VS BOT"),
                    ui::small_button(Look::Green, Msg::QuickPlay(Mode::Sprint), "SPRINT 40L"),
                    ui::small_button(Look::Neutral, Msg::QuickPlay(Mode::Marathon), "MARATHON"),
                ],
            ),
        ],
    )
}

fn room_browser(rooms: &[RoomSummary]) -> Vec<VNode> {
    let body = if rooms.is_empty() {
        el(
            "div",
            vec![class("subpanel no-rooms")],
            vec![
                el("p", vec![], vec![text("No active rooms right now.")]),
                el(
                    "p",
                    vec![],
                    vec![
                        text("Create one on the left or hit "),
                        el("strong", vec![], vec![text("SOLO VS BOT")]),
                        text("!"),
                    ],
                ),
            ],
        )
    } else {
        el(
            "div",
            vec![class("stack tight room-list")],
            rooms.iter().map(listed_room).collect(),
        )
    };

    vec![
        el(
            "div",
            vec![class("spread")],
            vec![
                el(
                    "h2",
                    vec![class("arcade red-text")],
                    vec![text(format!("ACTIVE ROOMS ({})", rooms.len()))],
                ),
                el("span", vec![class("hint")], vec![text("LIVE")]),
            ],
        ),
        body,
        el(
            "p",
            vec![class("hint bottom")],
            vec![
                text("Tip: Share direct URLs like "),
                el("code", vec![], vec![text("/#arena[Player1]")]),
                text(" to jump straight into a room."),
            ],
        ),
    ]
}

fn listed_room(room: &RoomSummary) -> VNode {
    let busy = matches!(room.phase.as_str(), "playing" | "countdown");
    let bots = room.players.len().saturating_sub(room.humans);
    let counts = if bots > 0 {
        format!("{}H + {bots}BOT", room.humans)
    } else {
        format!("{}H", room.humans)
    };

    el(
        "div",
        vec![class("subpanel stack tight")],
        vec![
            el(
                "div",
                vec![class("spread")],
                vec![
                    el(
                        "div",
                        vec![class("inline")],
                        vec![
                            el(
                                "span",
                                vec![class("arcade heading")],
                                vec![text(format!("#{}", room.name))],
                            ),
                            ui::badge("blue", room.mode.as_str()),
                            el(
                                "span",
                                vec![classes(&[("badge", true), ("red", busy), ("green", !busy)])],
                                vec![text(room.phase.as_str())],
                            ),
                        ],
                    ),
                    el("span", vec![class("hint")], vec![text(counts)]),
                ],
            ),
            el(
                "div",
                vec![class("inline")],
                room.players
                    .iter()
                    .map(|name| el("span", vec![class("chip")], vec![text(name.as_str())]))
                    .collect(),
            ),
            el(
                "div",
                vec![class("inline end")],
                vec![
                    ui::small_button(
                        Look::Neutral,
                        Msg::RoomPicked {
                            name: room.name.clone(),
                            spectate: true,
                        },
                        "SPECTATE",
                    ),
                    ui::small_button(
                        Look::Cyan,
                        Msg::RoomPicked {
                            name: room.name.clone(),
                            spectate: false,
                        },
                        "JOIN",
                    ),
                ],
            ),
        ],
    )
    .with_key(room.name.clone())
}
