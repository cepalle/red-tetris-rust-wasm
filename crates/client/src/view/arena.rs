//! In-room game arena view.

use std::rc::Rc;

use red_tetris_protocol::{
    Action, ChatLine, ClientMessage, Difficulty, GameView, GarbageStyle, Mode, OptionsPatch,
    PhaseView, PlayerState, PlayerStatus, RoomState, Targeting,
};

use crate::board as board_data;
use crate::effects::Effects;
use crate::model::{self, Model, Msg, Panel, Visit};
use crate::settings::{OpponentView, Settings};
use crate::vdom::{attr, class, classes, el, el_ev, empty, style, svg_el, text, VAttr, VEvent, VNode};
use crate::view::board;
use crate::view::ui::{self, Look};

pub const CHAT_INPUT_ID: &str = "chat-input";
pub const CHAT_LOG_ID: &str = "chat-log";

pub fn view(model: &Model, visit: &Visit) -> VNode {
    let Some(room) = visit.state.as_ref() else {
        return el(
            "div",
            vec![class("offline panel arcade")],
            vec![text("LOADING ROOM...")],
        );
    };
    let Some(me) = model::self_player(&visit.me, room) else {
        return el(
            "div",
            vec![class("offline panel arcade")],
            vec![text("LOADING ROOM...")],
        );
    };

    let others: Vec<&PlayerState> = room.players.iter().filter(|p| p.id != me.id).collect();

    el(
        "div",
        vec![class("arena")],
        vec![
            top_bar(model, room),
            ui::problem(model.problem.as_deref()),
            el(
                "div",
                vec![class("arena-columns")],
                vec![
                    el(
                        "aside",
                        vec![class("side stack")],
                        vec![
                            hold_box(&model.settings, me),
                            telemetry(room, me),
                            comms(&visit.chat, &model.draft),
                        ],
                    ),
                    stage(model, room, me),
                    el(
                        "aside",
                        vec![class("side stack")],
                        vec![
                            opponents(&model.settings, room.rows, &others),
                            controls(room, me),
                        ],
                    ),
                ],
            ),
        ],
    )
}

fn top_bar(model: &Model, room: &RoomState) -> VNode {
    let settings = &model.settings;
    let on_off = |on: bool| if on { "ON" } else { "OFF" };

    let mut music_off = settings.clone();
    music_off.music = !settings.music;
    let mut sound_off = settings.clone();
    sound_off.sound = !settings.sound;
    let mut crt_off = settings.clone();
    crt_off.scanlines = !settings.scanlines;

    el(
        "header",
        vec![class("panel spread top-bar")],
        vec![
            el(
                "div",
                vec![class("inline")],
                vec![
                    ui::small_button(Look::Neutral, Msg::Ask(ClientMessage::Leave), "← LOBBY"),
                    el(
                        "span",
                        vec![class("arcade red-text")],
                        vec![text(format!("#{}", room.name))],
                    ),
                    ui::small_button(
                        Look::Neutral,
                        Msg::InviteCopied,
                        if model.copied { "COPIED!" } else { "INVITE LINK" },
                    ),
                    ui::badge("blue", room.options.mode.as_str()),
                    el(
                        "span",
                        vec![class("hint clock")],
                        vec![text(ui::duration(room.elapsed))],
                    ),
                ],
            ),
            el(
                "div",
                vec![class("inline")],
                vec![
                    ui::small_button(
                        if settings.music {
                            Look::Cyan
                        } else {
                            Look::Neutral
                        },
                        Msg::SettingsChanged(music_off),
                        &format!("MUSIC: {}", on_off(settings.music)),
                    ),
                    ui::small_button(
                        if settings.sound {
                            Look::Cyan
                        } else {
                            Look::Neutral
                        },
                        Msg::SettingsChanged(sound_off),
                        &format!("SFX: {}", on_off(settings.sound)),
                    ),
                    ui::small_button(
                        if settings.scanlines {
                            Look::Red
                        } else {
                            Look::Neutral
                        },
                        Msg::SettingsChanged(crt_off),
                        "CRT",
                    ),
                    ui::small_button(Look::Neutral, Msg::PanelChanged(Panel::Open), "⚙ SETTINGS"),
                ],
            ),
        ],
    )
}

fn hold_box(settings: &Settings, me: &PlayerState) -> VNode {
    let dimmed = me.game.as_ref().is_some_and(|g| !g.can_hold);
    let held = me.game.as_ref().and_then(|g| g.hold);
    el(
        "div",
        vec![class("panel stack tight")],
        vec![
            el(
                "div",
                vec![class("spread")],
                vec![
                    el("span", vec![class("arcade heading cyan-text")], vec![text("HOLD")]),
                    el(
                        "span",
                        vec![class("hint")],
                        vec![text(settings.code_for(Action::Hold))],
                    ),
                ],
            ),
            el(
                "div",
                vec![classes(&[("subpanel piece-box", true), ("dimmed", dimmed)])],
                vec![board::preview(16, held)],
            ),
        ],
    )
}

fn telemetry(room: &RoomState, me: &PlayerState) -> VNode {
    let score = me.game.as_ref().map(|g| g.score).unwrap_or(0);
    let level = me
        .game
        .as_ref()
        .map(|g| g.level)
        .unwrap_or(room.options.start_level);
    let lines = me.game.as_ref().map(|g| g.lines).unwrap_or(0);
    let pps = me.game.as_ref().map(|g| g.pieces_per_second).unwrap_or(0.0);
    let apm = me.game.as_ref().map(|g| g.attack_per_minute).unwrap_or(0.0);
    let combo = me.game.as_ref().map(|g| g.combo).unwrap_or(0);
    let b2b = me.game.as_ref().is_some_and(|g| g.back_to_back);

    let mut rows = Vec::new();
    let mut push_row = |caption: &str, value: String| {
        rows.push(el("span", vec![class("caption")], vec![text(caption)]));
        rows.push(el("strong", vec![], vec![text(value)]));
    };

    push_row("SCORE", ui::grouped(score));
    push_row("LEVEL", level.to_string());
    if room.options.mode == Mode::Sprint {
        push_row("LEFT", (40 - lines).max(0).to_string());
    } else {
        push_row("LINES", lines.to_string());
    }
    push_row("PPS / APM", format!("{pps:.1} / {apm:.0}"));
    push_row("WINS", me.wins.to_string());

    let mut children = vec![
        el(
            "span",
            vec![class("arcade heading gold-text")],
            vec![text("TELEMETRY")],
        ),
        el("div", vec![class("telemetry")], rows),
    ];

    if combo > 0 || b2b {
        let mut badges = Vec::new();
        if combo > 0 {
            badges.push(ui::badge("gold", &format!("COMBO x{combo}")));
        }
        if b2b {
            badges.push(ui::badge("blue", "BACK-TO-BACK"));
        }
        children.push(el("div", vec![class("inline")], badges));
    }

    el("div", vec![class("panel stack tight")], children)
}

fn comms(chat: &[ChatLine], draft: &str) -> VNode {
    let lines: Vec<VNode> = chat.iter().map(chat_line).collect();
    let reactions: Vec<VNode> = ["GG!", "NICE!", "OOPS!", "REMATCH!"]
        .into_iter()
        .map(|pill| {
            ui::small_button(
                Look::Neutral,
                Msg::Ask(ClientMessage::Chat {
                    text: pill.to_owned(),
                }),
                pill,
            )
        })
        .collect();

    el(
        "div",
        vec![class("panel stack tight")],
        vec![
            el("span", vec![class("arcade heading")], vec![text("COMMS")]),
            el("div", vec![class("subpanel chat-log"), attr("id", CHAT_LOG_ID)], lines),
            el("div", vec![class("inline reactions")], reactions),
            el_ev(
                "form",
                vec![class("inline nowrap")],
                vec![VEvent::Submit(Msg::DraftSubmitted)],
                vec![
                    el_ev(
                        "input",
                        vec![
                            attr("id", CHAT_INPUT_ID),
                            class("field"),
                            attr("maxlength", "140"),
                            attr("placeholder", "Message..."),
                            VAttr::PropValue(draft.to_owned()),
                        ],
                        vec![VEvent::Input(Rc::new(Msg::DraftChanged))],
                        vec![],
                    ),
                    el(
                        "button",
                        vec![attr("type", "submit"), class("button small")],
                        vec![text("SEND")],
                    ),
                ],
            ),
        ],
    )
}

fn chat_line(line: &ChatLine) -> VNode {
    match &line.sender {
        Some(sender) => el(
            "div",
            vec![],
            vec![
                el("strong", vec![], vec![text(format!("{sender}: "))]),
                text(line.text.as_str()),
            ],
        ),
        None => el(
            "div",
            vec![class("announcement")],
            vec![el("em", vec![], vec![text(format!("* {}", line.text))])],
        ),
    }
    .with_key(line.id.to_string())
}

fn stage(model: &Model, room: &RoomState, me: &PlayerState) -> VNode {
    let by_height = ((model.window.height - 195) / room.rows as i32).clamp(16, 27);
    let by_width = ((model.window.width - 180) / 10).max(12);
    let square_size = by_height.min(by_width);

    let rows = match &me.game {
        Some(game) => board_data::colored(model.settings.ghost, game),
        None => board_data::empty(room.rows),
    };

    let height = model::stack_height(Some(me));
    let in_danger = me.status == PlayerStatus::InPlay && height >= room.rows.saturating_sub(5);
    let shakes = model.effects.shakes;
    let next = me.game.as_ref().map(|g| g.next.as_str()).unwrap_or("");

    el(
        "section",
        vec![class("centre")],
        vec![
            garbage_meter(square_size * room.rows as i32, square_size, me.game.as_ref()),
            el(
                "div",
                vec![class("stack tight centred")],
                vec![
                    el(
                        "div",
                        vec![classes(&[
                            ("frame", true),
                            ("won", me.status == PlayerStatus::Won),
                            ("lost", me.status == PlayerStatus::Lost),
                            ("danger", in_danger),
                            ("shake", shakes > 0 && shakes.is_multiple_of(2)),
                            ("shake-again", !shakes.is_multiple_of(2)),
                        ])],
                        vec![
                            board::grid(square_size, &rows),
                            fireworks(room.rows, &model.effects),
                            overlay(room, me),
                        ],
                    ),
                    nameplate(me),
                    touch_controls(),
                ],
            ),
            queue(next),
        ],
    )
}

fn garbage_meter(height: i32, square_size: i32, game: Option<&GameView>) -> VNode {
    let mut pips = Vec::new();
    let mut total = 0usize;
    if let Some(g) = game {
        for attack in &g.incoming {
            let imminent = attack.delay <= 120;
            for _ in 0..attack.lines.max(0) {
                total += 1;
                pips.push(el(
                    "div",
                    vec![
                        classes(&[("pip", true), ("imminent", imminent)]),
                        style(format!("height: {}px", (square_size - 2).max(1))),
                    ],
                    vec![],
                ));
            }
        }
    }

    el(
        "div",
        vec![
            class("garbage-meter"),
            style(format!("height: {}px", height + 8)),
            attr("title", format!("Incoming garbage: {total} lines")),
        ],
        pips,
    )
}

fn fireworks(rows: usize, effects: &Effects) -> VNode {
    let particles: Vec<VNode> = effects
        .particles
        .iter()
        .map(|p| {
            let opacity = (1.0 - p.age / p.lifetime).clamp(0.0, 1.0);
            svg_el(
                "rect",
                vec![
                    attr("x", format!("{:.3}", p.x)),
                    attr("y", format!("{:.3}", p.y)),
                    attr("width", format!("{:.3}", p.size)),
                    attr("height", format!("{:.3}", p.size)),
                    attr("fill", p.color),
                    attr("opacity", format!("{opacity:.3}")),
                ],
                vec![],
            )
        })
        .collect();

    let callouts: Vec<VNode> = effects
        .callouts
        .iter()
        .map(|c| {
            let mut body = vec![el(
                "div",
                vec![style(format!("color: {}", c.color))],
                vec![text(c.title.as_str())],
            )];
            if !c.details.is_empty() {
                body.push(el(
                    "div",
                    vec![class("details")],
                    vec![text(c.details.join(" · "))],
                ));
            }
            el("div", vec![class("callout arcade")], body).with_key(c.id.to_string())
        })
        .collect();

    el(
        "div",
        vec![class("effects")],
        vec![
            svg_el("svg", vec![attr("viewBox", format!("0 0 10 {rows}"))], particles),
            el("div", vec![class("callouts")], callouts),
        ],
    )
}

fn overlay(room: &RoomState, me: &PlayerState) -> VNode {
    let start_btn = |caption: &str| {
        if me.host && has_players(room) {
            ui::button(None, Look::Red, Msg::AskAll(vec![ClientMessage::Start]), caption)
        } else {
            empty()
        }
    };

    match (room.phase_enum(), me.status) {
        (PhaseView::Countdown(value), _) => el(
            "div",
            vec![class("overlay")],
            vec![
                el(
                    "div",
                    vec![class("arcade countdown")],
                    vec![text(value.to_string())],
                ),
                el("div", vec![class("arcade heading")], vec![text("GET READY!")]),
            ],
        ),
        (PhaseView::Lobby, status) => el(
            "div",
            vec![class("overlay")],
            vec![
                el(
                    "div",
                    vec![class("arcade cyan-text")],
                    vec![text(if status == PlayerStatus::Spectating {
                        "SPECTATOR MODE"
                    } else {
                        "READY IN LOBBY"
                    })],
                ),
                el(
                    "div",
                    vec![],
                    vec![text(if me.host {
                        "Configure options or add bots on the right, then press PLAY!"
                    } else {
                        "Waiting for the room host to start the match..."
                    })],
                ),
                start_btn("PLAY!"),
            ],
        ),
        (PhaseView::Finished(winner), status) => {
            let heading_class = if status == PlayerStatus::Won {
                "arcade big green-text"
            } else {
                "arcade big gold-text"
            };
            let title = match (winner, status) {
                (Some(name), _) => format!("{name} WINS!"),
                (None, PlayerStatus::Lost) => "GAME OVER".to_owned(),
                _ => "MATCH COMPLETE".to_owned(),
            };
            let stats = match &me.game {
                Some(game) => el(
                    "div",
                    vec![],
                    vec![
                        text("Score: "),
                        el("strong", vec![], vec![text(ui::grouped(game.score))]),
                        text(" · Lines: "),
                        el("strong", vec![], vec![text(game.lines.to_string())]),
                        text(" · Time: "),
                        el(
                            "strong",
                            vec![],
                            vec![text(ui::duration(game.finished_at.unwrap_or(room.elapsed)))],
                        ),
                    ],
                ),
                None => empty(),
            };
            el(
                "div",
                vec![class("overlay")],
                vec![
                    el("div", vec![class(heading_class)], vec![text(title)]),
                    stats,
                    start_btn("PLAY AGAIN!"),
                ],
            )
        }
        (PhaseView::Playing, PlayerStatus::InPlay) => empty(),
        (PhaseView::Playing, PlayerStatus::Lost) => el(
            "div",
            vec![class("overlay")],
            vec![
                el(
                    "div",
                    vec![class("arcade big red-text")],
                    vec![text("KNOCKED OUT")],
                ),
                el(
                    "div",
                    vec![],
                    vec![text("Watching remaining players...")],
                ),
            ],
        ),
        (PhaseView::Playing, _) => el(
            "div",
            vec![class("overlay")],
            vec![el(
                "div",
                vec![class("arcade purple-text")],
                vec![text("SPECTATING MATCH")],
            )],
        ),
    }
}

fn has_players(room: &RoomState) -> bool {
    room.players
        .iter()
        .any(|p| p.status != PlayerStatus::Spectating)
}

fn nameplate(me: &PlayerState) -> VNode {
    el(
        "div",
        vec![class("inline")],
        vec![
            el("span", vec![class("arcade heading")], vec![text(me.name.as_str())]),
            host_badge(me),
            status_badge("VIEWER", me.status),
        ],
    )
}

fn host_badge(player: &PlayerState) -> VNode {
    if player.host {
        ui::badge("gold", "HOST")
    } else {
        empty()
    }
}

fn status_badge(spectator: &str, status: PlayerStatus) -> VNode {
    match status {
        PlayerStatus::Won => ui::badge("green", "WIN"),
        PlayerStatus::Lost => ui::badge("red", "KO"),
        PlayerStatus::Spectating => ui::badge("purple", spectator),
        _ => empty(),
    }
}

fn bot_badge(player: &PlayerState) -> VNode {
    match player.bot {
        Some(difficulty) => ui::badge("blue", difficulty.as_str()),
        None => empty(),
    }
}

fn touch_controls() -> VNode {
    let key = |look, action, caption| ui::small_button(look, Msg::Perform(action), caption);
    el(
        "div",
        vec![class("touch-controls")],
        vec![
            key(Look::Neutral, Action::MoveLeft, "◀"),
            key(Look::Neutral, Action::SoftDrop, "▼"),
            key(Look::Neutral, Action::MoveRight, "▶"),
            key(Look::Cyan, Action::RotateClockwise, "↻"),
            key(Look::Neutral, Action::RotateCounterClockwise, "↺"),
            key(Look::Neutral, Action::Hold, "HOLD"),
            key(Look::Red, Action::HardDrop, "HARD DROP"),
        ],
    )
}

fn queue(next: &str) -> VNode {
    let slots: Vec<Option<char>> = if next.is_empty() {
        vec![None; 5]
    } else {
        next.chars().map(Some).collect()
    };

    let mut children = vec![el(
        "span",
        vec![class("arcade heading cyan-text")],
        vec![text("NEXT")],
    )];
    for (idx, piece) in slots.into_iter().enumerate() {
        children.push(el(
            "div",
            vec![class("subpanel piece-box")],
            vec![board::preview(if idx == 0 { 15 } else { 12 }, piece)],
        ));
    }

    el("div", vec![class("panel stack tight queue")], children)
}

fn opponents(settings: &Settings, rows: usize, players: &[&PlayerState]) -> VNode {
    if players.is_empty() {
        return empty();
    }
    let square_size = if players.len() > 4 { 7 } else { 9 };

    let mut spec_settings = settings.clone();
    spec_settings.opponents = OpponentView::Spectrum;
    let mut board_settings = settings.clone();
    board_settings.opponents = OpponentView::Boards;

    el(
        "div",
        vec![class("panel stack tight")],
        vec![
            el(
                "div",
                vec![class("spread")],
                vec![
                    el(
                        "span",
                        vec![class("arcade heading red-text")],
                        vec![text(format!("OPPONENTS ({})", players.len()))],
                    ),
                    el(
                        "div",
                        vec![class("inline")],
                        vec![
                            ui::small_button(
                                if settings.opponents == OpponentView::Spectrum {
                                    Look::Red
                                } else {
                                    Look::Neutral
                                },
                                Msg::SettingsChanged(spec_settings),
                                "RED SPECTRUM",
                            ),
                            ui::small_button(
                                if settings.opponents == OpponentView::Boards {
                                    Look::Cyan
                                } else {
                                    Look::Neutral
                                },
                                Msg::SettingsChanged(board_settings),
                                "COLOR BOARDS",
                            ),
                        ],
                    ),
                ],
            ),
            el(
                "div",
                vec![class("opponents")],
                players
                    .iter()
                    .map(|p| opponent(square_size, settings.opponents, rows, p))
                    .collect(),
            ),
        ],
    )
}

fn opponent(square_size: i32, view_mode: OpponentView, rows: usize, player: &PlayerState) -> VNode {
    let grid_rows = match (&player.game, view_mode) {
        (Some(game), OpponentView::Spectrum) => board_data::silhouette(game),
        (Some(game), OpponentView::Boards) => board_data::colored(false, game),
        (None, _) => board_data::empty(rows),
    };
    let score = player.game.as_ref().map(|g| g.score).unwrap_or(0);
    let lines = player.game.as_ref().map(|g| g.lines).unwrap_or(0);
    let incoming: i32 = player
        .game
        .as_ref()
        .map(|g| g.incoming.iter().map(|a| a.lines).sum())
        .unwrap_or(0);

    let mut children = vec![
        el(
            "div",
            vec![class("inline")],
            vec![
                el("strong", vec![], vec![text(player.name.as_str())]),
                bot_badge(player),
                host_badge(player),
                status_badge("VIEW", player.status),
            ],
        ),
        el(
            "div",
            vec![classes(&[
                ("frame", true),
                ("won", player.status == PlayerStatus::Won),
                ("lost", player.status == PlayerStatus::Lost),
            ])],
            vec![board::grid(square_size, &grid_rows)],
        ),
        el(
            "div",
            vec![class("spread wide hint")],
            vec![
                el("span", vec![], vec![text(format!("SCR {score}"))]),
                el("span", vec![], vec![text(format!("L {lines}"))]),
            ],
        ),
    ];

    if incoming > 0 {
        children.push(el(
            "strong",
            vec![class("red-text hint")],
            vec![text(format!("⚠ +{incoming} INCOMING"))],
        ));
    }

    el(
        "div",
        vec![classes(&[
            ("subpanel stack tight centred", true),
            ("faded", player.status == PlayerStatus::Lost),
        ])],
        children,
    )
    .with_key(player.id.clone())
}

fn controls(room: &RoomState, me: &PlayerState) -> VNode {
    let idle = matches!(
        room.phase_enum(),
        PhaseView::Lobby | PhaseView::Finished(_)
    );
    let may_change = me.host && idle;

    let mut children = vec![
        el(
            "div",
            vec![class("spread")],
            vec![
                el(
                    "span",
                    vec![class("arcade heading gold-text")],
                    vec![text(format!("ROOM CONTROLS ({})", room.players.len()))],
                ),
                if idle {
                    ui::small_button(
                        Look::Neutral,
                        Msg::Ask(ClientMessage::ToggleSpectate),
                        if me.status == PlayerStatus::Spectating {
                            "SWITCH TO PLAYER"
                        } else {
                            "GO SPECTATOR"
                        },
                    )
                } else {
                    empty()
                },
            ],
        ),
        el(
            "div",
            vec![class("subpanel stack tight")],
            vec![
                el(
                    "div",
                    vec![class("halves")],
                    vec![
                        el(
                            "label",
                            vec![class("stack caption")],
                            vec![
                                text("MODE"),
                                ui::choice(
                                    room.options.mode,
                                    &[
                                        (Mode::Battle, "Battle Royale"),
                                        (Mode::Sprint, "Sprint 40L"),
                                        (Mode::Marathon, "Marathon"),
                                    ],
                                    may_change,
                                    |mode| {
                                        Msg::Ask(ClientMessage::Options(OptionsPatch {
                                            mode: Some(mode),
                                            ..Default::default()
                                        }))
                                    },
                                ),
                            ],
                        ),
                        el(
                            "label",
                            vec![class("stack caption")],
                            vec![
                                text(format!("START LVL ({})", room.options.start_level)),
                                ui::slider(
                                    room.options.start_level as f64,
                                    1.0,
                                    15.0,
                                    1.0,
                                    may_change,
                                    |v| {
                                        Msg::Ask(ClientMessage::Options(OptionsPatch {
                                            start_level: Some(v.round() as i32),
                                            ..Default::default()
                                        }))
                                    },
                                ),
                            ],
                        ),
                        el(
                            "label",
                            vec![class("stack caption")],
                            vec![
                                text("GARBAGE"),
                                ui::choice(
                                    room.options.garbage,
                                    &[
                                        (GarbageStyle::Holes, "Clearable Holes"),
                                        (GarbageStyle::Indestructible, "Steel (Classic V1)"),
                                        (GarbageStyle::Off, "Off"),
                                    ],
                                    may_change,
                                    |garbage| {
                                        Msg::Ask(ClientMessage::Options(OptionsPatch {
                                            garbage: Some(garbage),
                                            ..Default::default()
                                        }))
                                    },
                                ),
                            ],
                        ),
                        el(
                            "label",
                            vec![class("stack caption")],
                            vec![
                                text("TARGET"),
                                ui::choice(
                                    room.options.targeting,
                                    &[
                                        (Targeting::Everyone, "All Opponents"),
                                        (Targeting::Random, "Random"),
                                        (Targeting::Leader, "Leader"),
                                    ],
                                    may_change,
                                    |targeting| {
                                        Msg::Ask(ClientMessage::Options(OptionsPatch {
                                            targeting: Some(targeting),
                                            ..Default::default()
                                        }))
                                    },
                                ),
                            ],
                        ),
                    ],
                ),
                ui::checkbox(
                    room.options.ground_resizer,
                    may_change,
                    |ground_resizer| {
                        Msg::Ask(ClientMessage::Options(OptionsPatch {
                            ground_resizer: Some(ground_resizer),
                            ..Default::default()
                        }))
                    },
                    "Ground Resizer (+2 rows/opponent)",
                ),
            ],
        ),
    ];

    if may_change {
        let bots = Difficulty::ALL
            .into_iter()
            .map(|diff| {
                ui::small_button(
                    Look::Neutral,
                    Msg::Ask(ClientMessage::AddBot { difficulty: diff }),
                    &format!("+{}", diff.as_str()),
                )
            })
            .collect();
        children.push(el(
            "div",
            vec![class("subpanel stack tight")],
            vec![
                el("span", vec![class("caption")], vec![text("ADD AI BOT")]),
                el("div", vec![class("quarters")], bots),
            ],
        ));
    }

    children.push(el(
        "div",
        vec![class("roster")],
        room.players
            .iter()
            .map(|p| roster_entry(may_change, me, p))
            .collect(),
    ));

    if may_change && has_players(room) {
        children.push(ui::button(
            Some("wide"),
            Look::Red,
            Msg::AskAll(vec![ClientMessage::Start]),
            if matches!(room.phase_enum(), PhaseView::Lobby) {
                "START MATCH!"
            } else {
                "PLAY AGAIN!"
            },
        ));
    }

    el("div", vec![class("panel stack tight")], children)
}

fn roster_entry(may_remove: bool, me: &PlayerState, player: &PlayerState) -> VNode {
    let label = if player.id == me.id {
        el("strong", vec![], vec![text(player.name.as_str())])
    } else {
        text(player.name.as_str())
    };
    let mut left = vec![label, host_badge(player), bot_badge(player)];
    if player.status == PlayerStatus::Spectating {
        left.push(ui::badge("purple", "SPEC"));
    }

    let mut children = vec![el("div", vec![class("inline")], left)];
    if may_remove && player.id != me.id {
        children.push(ui::small_button(
            Look::Neutral,
            Msg::Ask(ClientMessage::Kick {
                id: player.id.clone(),
            }),
            if player.bot.is_none() { "KICK" } else { "DEL" },
        ));
    }

    el("div", vec![class("roster-entry")], children).with_key(player.id.clone())
}
