//! Settings & controls modal dialog.

use red_tetris_protocol::Action;

use crate::model::{Msg, Panel};
use crate::settings::{OpponentView, Settings};
use crate::vdom::{class, el, el_ev, empty, text, VEvent, VNode};
use crate::view::ui::{self, Look};

const ACTIONS: [(Action, &str); 8] = [
    (Action::MoveLeft, "Move Left"),
    (Action::MoveRight, "Move Right"),
    (Action::SoftDrop, "Soft Drop"),
    (Action::HardDrop, "Hard Drop"),
    (Action::RotateClockwise, "Rotate CW"),
    (Action::RotateCounterClockwise, "Rotate CCW"),
    (Action::RotateHalf, "Rotate 180°"),
    (Action::Hold, "Hold Piece"),
];

pub fn view(panel: Panel, settings: &Settings) -> VNode {
    match panel {
        Panel::Closed => empty(),
        Panel::Open => dialog(None, settings),
        Panel::Rebinding(action) => dialog(Some(action), settings),
    }
}

fn dialog(rebinding: Option<Action>, settings: &Settings) -> VNode {
    let s_music = settings.clone();
    let s_sound = settings.clone();
    let s_ghost = settings.clone();
    let s_shake = settings.clone();
    let s_scan = settings.clone();
    let s_opp = settings.clone();
    let s_mvol = settings.clone();
    let s_svol = settings.clone();

    let arr_label = if settings.repeat_rate == 0 {
        "ARR (Auto-Repeat Rate): INSTANT".to_owned()
    } else {
        format!("ARR (Auto-Repeat Rate): {} ms", settings.repeat_rate)
    };

    let s_das = settings.clone();
    let s_arr = settings.clone();
    let s_sdf = settings.clone();

    el_ev(
        "div",
        vec![class("backdrop")],
        vec![VEvent::ClickBackdrop(Msg::PanelChanged(Panel::Closed))],
        vec![el(
            "div",
            vec![class("panel stack dialog")],
            vec![
                el(
                    "div",
                    vec![class("spread")],
                    vec![
                        el(
                            "h2",
                            vec![class("arcade cyan-text")],
                            vec![text("SETTINGS & CONTROLS")],
                        ),
                        ui::small_button(Look::Neutral, Msg::PanelChanged(Panel::Closed), "CLOSE"),
                    ],
                ),
                section(
                    "HANDLING (DAS / ARR / SDF)",
                    vec![
                        rate(
                            &format!("DAS (Auto-Shift Delay): {} ms", settings.delayed_shift),
                            settings.delayed_shift as f64,
                            60.0,
                            300.0,
                            5.0,
                            move |v| {
                                let mut next = s_das.clone();
                                next.delayed_shift = v.round() as i32;
                                Msg::SettingsChanged(next)
                            },
                        ),
                        rate(
                            &arr_label,
                            settings.repeat_rate as f64,
                            0.0,
                            80.0,
                            2.0,
                            move |v| {
                                let mut next = s_arr.clone();
                                next.repeat_rate = v.round() as i32;
                                Msg::SettingsChanged(next)
                            },
                        ),
                        rate(
                            &format!("SDF (Soft Drop Interval): {} ms", settings.soft_drop_rate),
                            settings.soft_drop_rate as f64,
                            15.0,
                            90.0,
                            5.0,
                            move |v| {
                                let mut next = s_sdf.clone();
                                next.soft_drop_rate = v.round() as i32;
                                Msg::SettingsChanged(next)
                            },
                        ),
                    ],
                ),
                section(
                    "AUDIO & VISUALS",
                    vec![
                        el(
                            "div",
                            vec![class("halves")],
                            vec![
                                ui::checkbox(
                                    settings.music,
                                    true,
                                    move |on| {
                                        let mut next = s_music.clone();
                                        next.music = on;
                                        Msg::SettingsChanged(next)
                                    },
                                    "Chiptune Music",
                                ),
                                ui::checkbox(
                                    settings.sound,
                                    true,
                                    move |on| {
                                        let mut next = s_sound.clone();
                                        next.sound = on;
                                        Msg::SettingsChanged(next)
                                    },
                                    "Sound FX",
                                ),
                                ui::checkbox(
                                    settings.ghost,
                                    true,
                                    move |on| {
                                        let mut next = s_ghost.clone();
                                        next.ghost = on;
                                        Msg::SettingsChanged(next)
                                    },
                                    "Ghost Piece",
                                ),
                                ui::checkbox(
                                    settings.shake,
                                    true,
                                    move |on| {
                                        let mut next = s_shake.clone();
                                        next.shake = on;
                                        Msg::SettingsChanged(next)
                                    },
                                    "Screen Shake",
                                ),
                                ui::checkbox(
                                    settings.scanlines,
                                    true,
                                    move |on| {
                                        let mut next = s_scan.clone();
                                        next.scanlines = on;
                                        Msg::SettingsChanged(next)
                                    },
                                    "CRT Scanlines",
                                ),
                                el(
                                    "label",
                                    vec![class("inline nowrap")],
                                    vec![
                                        text("Opponents:"),
                                        ui::choice(
                                            settings.opponents,
                                            &[
                                                (OpponentView::Spectrum, "Red Spectrum"),
                                                (OpponentView::Boards, "Color Boards"),
                                            ],
                                            true,
                                            move |opponents| {
                                                let mut next = s_opp.clone();
                                                next.opponents = opponents;
                                                Msg::SettingsChanged(next)
                                            },
                                        ),
                                    ],
                                ),
                            ],
                        ),
                        volume("Music Volume", settings.music_volume, move |v| {
                            let mut next = s_mvol.clone();
                            next.music_volume = v;
                            Msg::SettingsChanged(next)
                        }),
                        volume("SFX Volume", settings.sound_volume, move |v| {
                            let mut next = s_svol.clone();
                            next.sound_volume = v;
                            Msg::SettingsChanged(next)
                        }),
                    ],
                ),
                el(
                    "div",
                    vec![class("subpanel stack tight")],
                    vec![
                        el(
                            "div",
                            vec![class("spread")],
                            vec![
                                el(
                                    "span",
                                    vec![class("arcade heading gold-text")],
                                    vec![text("KEY BINDINGS")],
                                ),
                                el(
                                    "span",
                                    vec![class("hint")],
                                    vec![text("Also active: X=CW, S/Shift=Hold")],
                                ),
                            ],
                        ),
                        el(
                            "div",
                            vec![class("halves")],
                            ACTIONS
                                .into_iter()
                                .map(|(action, caption)| key_binding(rebinding, settings, action, caption))
                                .collect(),
                        ),
                    ],
                ),
                el(
                    "div",
                    vec![class("spread")],
                    vec![
                        ui::small_button(
                            Look::Neutral,
                            Msg::SettingsChanged(Settings::default()),
                            "RESET DEFAULTS",
                        ),
                        ui::button(None, Look::Cyan, Msg::PanelChanged(Panel::Closed), "DONE"),
                    ],
                ),
            ],
        )],
    )
}

fn section(title: &str, mut content: Vec<VNode>) -> VNode {
    let mut children = Vec::with_capacity(content.len() + 1);
    children.push(el(
        "div",
        vec![class("arcade heading gold-text")],
        vec![text(title)],
    ));
    children.append(&mut content);
    el("div", vec![class("subpanel stack tight")], children)
}

fn rate(
    caption: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    change: impl Fn(f64) -> Msg + 'static,
) -> VNode {
    el(
        "label",
        vec![class("spread")],
        vec![
            el("span", vec![], vec![text(caption)]),
            ui::slider(value, min, max, step, true, change),
        ],
    )
}

fn volume(caption: &str, value: f64, change: impl Fn(f64) -> Msg + 'static) -> VNode {
    let pct = (value * 100.0).round() as i32;
    el(
        "label",
        vec![class("spread")],
        vec![
            el("span", vec![], vec![text(format!("{caption}: {pct}%"))]),
            ui::slider(value, 0.0, 1.0, 0.05, true, change),
        ],
    )
}

fn key_binding(rebinding: Option<Action>, settings: &Settings, action: Action, caption: &str) -> VNode {
    let button = if rebinding == Some(action) {
        ui::small_button(Look::Red, Msg::PanelChanged(Panel::Open), "PRESS KEY...")
    } else {
        ui::small_button(
            Look::Neutral,
            Msg::PanelChanged(Panel::Rebinding(action)),
            settings.code_for(action),
        )
    };
    el(
        "div",
        vec![class("key-binding")],
        vec![el("span", vec![], vec![text(caption)]), button],
    )
}
