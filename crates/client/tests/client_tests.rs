use red_tetris_client::board;
use red_tetris_client::effects::Effects;
use red_tetris_client::input::{Handling, Held};
use red_tetris_client::model::{parse_invitation, Flags, Invitation, Model, Msg, Panel, Place};
use red_tetris_client::settings::{OpponentView, Settings};
use red_tetris_client::sound;
use red_tetris_client::vdom::{VAttr, VNode};
use red_tetris_client::view;
use red_tetris_protocol::{Action, ClearStyle, FxEvent, GameView, ServerMessage};

fn sample_game() -> GameView {
    GameView {
        board: vec!["....".into(), "....".into(), "Z..G".into()],
        piece: Some('O'),
        cells: vec![(1, 0), (2, 0)],
        ghost: vec![(1, 2), (2, 2)],
        hold: None,
        can_hold: true,
        next: String::new(),
        incoming: Vec::new(),
        score: 0,
        level: 1,
        lines: 0,
        combo: 0,
        back_to_back: false,
        pieces_per_second: 0.0,
        attack_per_minute: 0.0,
        spectrum: vec![1, 0, 0, 3],
        finished_at: None,
    }
}

#[test]
fn board_overlay_and_silhouette() {
    let game = sample_game();
    assert_eq!(board::colored(true, &game), vec![".OO.", "....", "ZooG"]);
    assert_eq!(board::colored(false, &game), vec![".OO.", "....", "Z..G"]);

    let mut covered = game.clone();
    covered.ghost = vec![(1, 0), (2, 0)];
    assert_eq!(board::colored(true, &covered), vec![".OO.", "....", "Z..G"]);

    assert_eq!(board::silhouette(&game), vec!["...R", "...R", "R..R"]);

    let grid = view::board::grid(10, &["Zo. ".to_owned()]);
    let VNode::Element(root) = grid else {
        panic!("expected grid element");
    };
    let VNode::Element(row) = &root.children[0] else {
        panic!("expected row element");
    };
    assert_eq!(row.children.len(), 4);
    let classes: Vec<Option<&str>> = row
        .children
        .iter()
        .map(|node| match node {
            VNode::Element(e) => e.attrs.iter().find_map(|a| match a {
                VAttr::Class(c) => Some(c.as_str()),
                _ => None,
            }),
            _ => None,
        })
        .collect();
    assert_eq!(
        classes,
        vec![Some("block block-Z"), Some("ghost ghost-o"), Some("square"), None]
    );
}

#[test]
fn input_das_arr_and_direction_priority() {
    let handling = Handling {
        delayed_shift: 150,
        repeat_rate: 30,
        soft_drop_rate: 50,
    };
    let after = |h: Handling, steps: &[f64], mut held: Held| {
        let mut moves = Vec::new();
        for &step in steps {
            let (next, acts) = held.advance(h, step);
            held = next;
            moves.extend(acts);
        }
        moves
    };

    let left = Held::nothing().press(handling, Action::MoveLeft);
    assert!(after(handling, &[149.0], left.clone()).is_empty());
    assert_eq!(after(handling, &[150.0], left.clone()), vec![Action::MoveLeft]);
    assert_eq!(
        after(handling, &[150.0, 30.0, 30.0], left),
        vec![Action::MoveLeft, Action::MoveLeft, Action::MoveLeft]
    );

    let both = Held::nothing()
        .press(handling, Action::MoveLeft)
        .press(handling, Action::MoveRight);
    assert_eq!(after(handling, &[150.0], both.clone()), vec![Action::MoveRight]);
    let released = both.release(handling, Action::MoveRight);
    assert!(after(handling, &[149.0], released.clone()).is_empty());
    assert_eq!(after(handling, &[150.0], released), vec![Action::MoveLeft]);

    let instant = Handling {
        repeat_rate: 0,
        ..handling
    };
    let inst_left = Held::nothing().press(instant, Action::MoveLeft);
    assert_eq!(
        after(instant, &[150.0], inst_left),
        vec![Action::MoveLeft; 9]
    );

    let non_repeat = Held::nothing()
        .press(handling, Action::RotateClockwise)
        .press(handling, Action::HardDrop)
        .press(handling, Action::Hold);
    assert!(!non_repeat.is_holding());
}

#[test]
fn settings_roundtrip_fallback_and_swap() {
    let custom = Settings {
        delayed_shift: 90,
        repeat_rate: 0,
        opponents: OpponentView::Boards,
        scanlines: true,
        music: false,
        sound_volume: 0.1,
        ..Settings::default()
    }
    .bind(Action::Hold, "KeyV");
    assert_eq!(Settings::from_json_str(&custom.to_json_string()), custom);

    let partial = Settings::from_json_str(r#"{ "delayedShift": "soon", "music": false }"#);
    assert_eq!(partial.delayed_shift, Settings::default().delayed_shift);
    assert!(!partial.music);

    let swapped = Settings::default().bind(Action::MoveLeft, "Space");
    assert_eq!(swapped.code_for(Action::MoveLeft), "Space");
    assert_eq!(swapped.code_for(Action::HardDrop), "ArrowLeft");
    assert_eq!(swapped.action_for("Space"), Some(Action::MoveLeft));

    assert_eq!(Settings::default().action_for("ShiftLeft"), Some(Action::Hold));
    let rebound = Settings::default().bind(Action::MoveLeft, "KeyS");
    assert_eq!(rebound.action_for("KeyS"), Some(Action::MoveLeft));
}

#[test]
fn effects_and_sound_basics() {
    let mut fx = Effects::init(42);
    fx.trigger(
        20,
        true,
        &[FxEvent::Clear {
            label: "TETRIS".into(),
            style: ClearStyle::Tetris,
            rows: vec![16, 17, 18, 19],
            lines: 4,
            combo: 2,
            back_to_back: true,
            attack: 5,
        }],
    );
    assert_eq!(fx.particles.len(), 72);
    assert_eq!(fx.callouts.len(), 1);
    assert_eq!(fx.shakes, 1);
    assert!(fx.is_active());

    fx.advance(2000.0);
    assert!(!fx.is_active());

    assert_eq!(sound::KOROBEINIKI.len(), 2);
    assert!(!sound::for_action(Action::HardDrop).is_empty());
}

#[test]
fn model_invitation_and_lifecycle() {
    assert_eq!(
        parse_invitation("#arena[Player1]"),
        Some(Invitation {
            room: "arena".into(),
            player: Some("Player1".into()),
        })
    );
    assert_eq!(
        parse_invitation("#solo"),
        Some(Invitation {
            room: "solo".into(),
            player: None,
        })
    );
    assert_eq!(parse_invitation("#a"), None);

    let mut model = Model::init(Flags {
        settings_json: None,
        hash: "#duel[Alice]".into(),
        origin: "http://localhost:4433".into(),
        width: 1280,
        height: 800,
        seed: 7,
    });
    assert!(model.invited);
    assert_eq!(model.place, Place::Offline);

    let cmds = model.update(Msg::Received(ServerMessage::Welcome {
        id: "player-1".into(),
    }));
    assert!(!model.invited);
    assert!(matches!(model.place, Place::InLobby { .. }));
    assert!(cmds.iter().any(|c| matches!(c, red_tetris_client::model::Cmd::Send(_))));

    model.update(Msg::PanelChanged(Panel::Open));
    assert_eq!(model.panel, Panel::Open);
    let _ = view::view(&model);
}
