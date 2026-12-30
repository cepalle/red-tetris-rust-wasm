//! Exact parity tests against the recorded Red Tetris V2 / V3 golden fixtures.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use red_tetris_protocol::{Action, Difficulty, GarbageStyle, Mode, Options};
use red_tetris_server::board::{Board, Cell, WIDTH};
use red_tetris_server::bot;
use red_tetris_server::engine::{act, receive, tick, Attack, Fx, Game, Outcome, Step};
use red_tetris_server::piece::{cells_of, kicks, Facing, Piece, Placement, Turn};
use red_tetris_server::rng::{PieceStream, Rng};
use red_tetris_server::scoring::Spin;
use serde_json::{json, Map, Value};

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(format!("{name}.json"));
    let data = fs::read_to_string(&path).expect("fixture readable");
    serde_json::from_str(&data).expect("valid fixture json")
}

fn parse_action(name: &str) -> Action {
    match name {
        "left" => Action::MoveLeft,
        "right" => Action::MoveRight,
        "down" => Action::SoftDrop,
        "drop" => Action::HardDrop,
        "cw" => Action::RotateClockwise,
        "ccw" => Action::RotateCounterClockwise,
        "180" => Action::RotateHalf,
        "hold" => Action::Hold,
        other => panic!("unknown action: {other}"),
    }
}

fn parse_turn(name: &str) -> Turn {
    match name {
        "cw" => Turn::Clockwise,
        "ccw" => Turn::CounterClockwise,
        "180" => Turn::HalfTurn,
        other => panic!("unknown turn: {other}"),
    }
}

fn parse_piece(letter: &str) -> Piece {
    let ch = letter.chars().next().expect("non-empty piece");
    Piece::from_letter(ch).expect("valid piece letter")
}

fn parse_options(val: &Value) -> Options {
    let obj = val.as_object().expect("options object");
    let mode = match obj["mode"].as_str().unwrap() {
        "battle" => Mode::Battle,
        "marathon" => Mode::Marathon,
        "sprint" => Mode::Sprint,
        other => panic!("unknown mode: {other}"),
    };
    let garbage = match obj["garbage"].as_str().unwrap() {
        "holes" => GarbageStyle::Holes,
        "indestructible" => GarbageStyle::Indestructible,
        "off" => GarbageStyle::Off,
        other => panic!("unknown garbage: {other}"),
    };
    Options {
        mode,
        start_level: obj["startLevel"].as_i64().unwrap() as i32,
        garbage,
        ..Options::default()
    }
}

fn board_from(text: &str) -> Board {
    let rows = text
        .split('/')
        .map(|row| {
            let mut arr = [Cell::Empty; WIDTH];
            for (i, ch) in row.chars().enumerate() {
                arr[i] = Cell::from_letter(ch).expect("valid board cell");
            }
            arr
        })
        .collect();
    Board::from_rows(rows)
}

fn board_to_string(board: &Board) -> String {
    board
        .rows()
        .iter()
        .map(|row| row.iter().map(|c| c.letter()).collect::<String>())
        .collect::<Vec<_>>()
        .join("/")
}

fn parse_game(obj: &Map<String, Value>, dealt: &str) -> Game {
    let board = board_from(obj["board"].as_str().unwrap());
    let active = match &obj["active"] {
        Value::Null => None,
        Value::Array(arr) => Some(Placement {
            piece: parse_piece(arr[0].as_str().unwrap()),
            facing: Facing::from_index(arr[1].as_u64().unwrap() as usize).unwrap(),
            x: arr[2].as_i64().unwrap() as i32,
            y: arr[3].as_i64().unwrap() as i32,
        }),
        other => panic!("unexpected active: {other}"),
    };
    let drawn = obj["drawn"].as_u64().unwrap() as usize;
    let held = obj["hold"].as_str().map(parse_piece);
    let can_hold = obj["canHold"].as_bool().unwrap();
    let incoming = obj["incoming"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let a = entry.as_array().unwrap();
            Attack {
                lines: a[0].as_i64().unwrap() as i32,
                hole: a[1].as_u64().unwrap() as usize,
                delay: a[2].as_i64().unwrap(),
            }
        })
        .collect();
    let clocks = obj["clocks"].as_array().unwrap();
    let preset: Vec<Piece> = dealt
        .chars()
        .skip(drawn)
        .map(|ch| Piece::from_letter(ch).unwrap())
        .collect();
    Game {
        board,
        active,
        upcoming: PieceStream::from_preset(preset, 0),
        drawn,
        held,
        can_hold,
        incoming,
        score: obj["score"].as_i64().unwrap(),
        level: obj["level"].as_i64().unwrap() as i32,
        lines: obj["lines"].as_i64().unwrap() as i32,
        combo: obj["combo"].as_i64().unwrap() as i32,
        back_to_back: obj["b2b"].as_bool().unwrap(),
        placed: obj["placed"].as_i64().unwrap() as i32,
        sent: obj["sent"].as_i64().unwrap() as i32,
        gravity_clock: clocks[0].as_i64().unwrap(),
        lock_clock: clocks[1].as_i64().unwrap(),
        lock_resets: clocks[2].as_u64().unwrap() as usize,
        last_kick: obj["kick"].as_u64().map(|v| v as usize),
    }
}

fn view_game(game: &Game) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("board".into(), Value::String(board_to_string(&game.board)));
    map.insert(
        "active".into(),
        match game.active {
            None => Value::Null,
            Some(at) => json!([at.piece.letter().to_string(), at.facing as usize, at.x, at.y]),
        },
    );
    map.insert("drawn".into(), json!(game.drawn));
    map.insert(
        "hold".into(),
        match game.held {
            None => Value::Null,
            Some(p) => Value::String(p.letter().to_string()),
        },
    );
    map.insert("canHold".into(), json!(game.can_hold));
    map.insert(
        "incoming".into(),
        json!(game
            .incoming
            .iter()
            .map(|a| json!([a.lines, a.hole, a.delay]))
            .collect::<Vec<_>>()),
    );
    map.insert("score".into(), json!(game.score));
    map.insert("level".into(), json!(game.level));
    map.insert("lines".into(), json!(game.lines));
    map.insert("combo".into(), json!(game.combo));
    map.insert("b2b".into(), json!(game.back_to_back));
    map.insert("placed".into(), json!(game.placed));
    map.insert("sent".into(), json!(game.sent));
    map.insert(
        "clocks".into(),
        json!([game.gravity_clock, game.lock_clock, game.lock_resets]),
    );
    map.insert("kick".into(), json!(game.last_kick));
    map
}

fn view_step(step: Option<&Step>) -> Value {
    let attack = step.map_or(0, |s| s.attack);
    let outcome = match step.map_or(Outcome::StillPlaying, |s| s.outcome) {
        Outcome::StillPlaying => "playing",
        Outcome::ToppedOut => "toppedOut",
        Outcome::SprintCompleted => "sprint",
    };
    let fx: Vec<Value> = step
        .map(|s| s.fx.iter().map(view_fx).collect())
        .unwrap_or_default();
    json!({
        "attack": attack,
        "outcome": outcome,
        "fx": fx,
    })
}

fn view_fx(fx: &Fx) -> Value {
    match fx {
        Fx::HardDropped => json!(["hard_drop"]),
        Fx::GarbageLanded(count) => json!(["garbage_in", count]),
        Fx::LevelUp(level) => json!(["level_up", level]),
        Fx::KnockedOut(label) => json!(["ko", label]),
        Fx::Victory(label) => json!(["win", label]),
        Fx::Cleared(c) => {
            let kind = if c.perfect {
                "perfect_clear"
            } else if c.spin != Spin::NoSpin {
                "tspin"
            } else if c.rows.len() >= 4 {
                "tetris"
            } else {
                "clear"
            };
            json!([
                kind,
                c.label,
                c.rows,
                c.combo,
                c.back_to_back,
                c.attack,
                c.spin == Spin::Mini
            ])
        }
    }
}

#[test]
fn basics_parity() {
    let basics = fixture("basics");

    for entry in basics["rng"].as_array().unwrap() {
        let seed = entry["seed"].as_u64().unwrap() as u32;
        let expected: Vec<u32> = entry["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u32)
            .collect();
        let mut rng = Rng::from_seed(seed);
        let actual: Vec<u32> = (0..expected.len()).map(|_| rng.next_u32()).collect();
        assert_eq!(actual, expected, "rng mismatch for seed {seed}");
    }

    for entry in basics["bags"].as_array().unwrap() {
        let seed = entry["seed"].as_u64().unwrap() as u32;
        let expected = entry["pieces"].as_str().unwrap();
        let stream = PieceStream::from_seed(seed);
        let actual: String = stream
            .peek(expected.len())
            .into_iter()
            .map(Piece::letter)
            .collect();
        assert_eq!(actual, expected, "bag mismatch for seed {seed}");
    }

    for entry in basics["shapes"].as_array().unwrap() {
        let arr = entry.as_array().unwrap();
        let piece = parse_piece(arr[0].as_str().unwrap());
        let facing = Facing::from_index(arr[1].as_u64().unwrap() as usize).unwrap();
        let expected: HashSet<(i32, i32)> = arr[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|sq| {
                let s = sq.as_array().unwrap();
                (s[0].as_i64().unwrap() as i32, s[1].as_i64().unwrap() as i32)
            })
            .collect();
        let actual: HashSet<(i32, i32)> = cells_of(Placement {
            piece,
            facing,
            x: 0,
            y: 0,
        })
        .into_iter()
        .collect();
        assert_eq!(actual, expected, "shape mismatch for {piece:?} {facing:?}");
    }

    for entry in basics["kicks"].as_array().unwrap() {
        let arr = entry.as_array().unwrap();
        let piece = parse_piece(arr[0].as_str().unwrap());
        let facing = Facing::from_index(arr[1].as_u64().unwrap() as usize).unwrap();
        let turn = parse_turn(arr[2].as_str().unwrap());
        let expected: Vec<(i32, i32)> = arr[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| {
                let s = k.as_array().unwrap();
                (s[0].as_i64().unwrap() as i32, s[1].as_i64().unwrap() as i32)
            })
            .collect();
        // Fixture stores offsets with Y pointing up.
        let actual: Vec<(i32, i32)> = kicks(piece, facing, turn)
            .into_iter()
            .map(|(dx, dy)| (dx, -dy))
            .collect();
        assert_eq!(
            actual, expected,
            "kicks mismatch for {piece:?} {facing:?} {turn:?}"
        );
    }
}

fn replay_all(name: &str) {
    let traces = fixture(name);
    for (trace_idx, trace) in traces.as_array().unwrap().iter().enumerate() {
        let options = parse_options(&trace["options"]);
        let start = trace["start"].as_object().unwrap();
        let dealt = trace["pieces"].as_str().unwrap();
        let mut game = parse_game(start, dealt);
        let mut expected = start.clone();
        assert_eq!(
            view_game(&game),
            expected,
            "{name}[{trace_idx}] initial state mismatch"
        );

        for (step_idx, recorded) in trace["steps"].as_array().unwrap().iter().enumerate() {
            let fields = recorded.as_array().unwrap();
            let input = &fields[0];
            if fields.len() == 1 {
                let arr = input.as_array().unwrap();
                assert_eq!(arr[0].as_str().unwrap(), "garbage");
                let attack = Attack {
                    lines: arr[1].as_i64().unwrap() as i32,
                    hole: arr[2].as_u64().unwrap() as usize,
                    delay: arr[3].as_i64().unwrap(),
                };
                game = receive(attack, &game);
                let next_view = view_game(&game);
                expected.insert("incoming".into(), next_view["incoming"].clone());
                continue;
            }

            assert_eq!(fields.len(), 3, "unexpected step shape");
            let step = match input {
                Value::String(action) => act(&options, parse_action(action), &game),
                Value::Array(arr) => {
                    assert_eq!(arr[0].as_str().unwrap(), "tick");
                    let ms = arr[1].as_i64().unwrap();
                    Some(tick(&options, ms, &game))
                }
                other => panic!("unexpected input: {other}"),
            };

            if let Some(ref s) = step {
                game = s.game.clone();
            }
            for (k, v) in fields[1].as_object().unwrap() {
                expected.insert(k.clone(), v.clone());
            }
            let actual_view = view_game(&game);
            assert_eq!(
                actual_view, expected,
                "{name}[{trace_idx}] step {step_idx} ({input}) state mismatch"
            );
            assert_eq!(
                view_step(step.as_ref()),
                fields[2],
                "{name}[{trace_idx}] step {step_idx} ({input}) result mismatch"
            );
        }
    }
}

#[test]
fn games_parity() {
    replay_all("games");
}

#[test]
fn situations_parity() {
    replay_all("situations");
}

#[test]
fn bots_parity() {
    let choices = fixture("bots");
    for (index, choice) in choices.as_array().unwrap().iter().enumerate() {
        let difficulty = match choice["difficulty"].as_str().unwrap() {
            "easy" => Difficulty::Easy,
            "medium" => Difficulty::Medium,
            "hard" => Difficulty::Hard,
            "master" => Difficulty::Master,
            other => panic!("unknown difficulty: {other}"),
        };
        let seed = choice["seed"].as_u64().unwrap() as u32;
        let state = parse_game(
            choice["state"].as_object().unwrap(),
            choice["pieces"].as_str().unwrap(),
        );
        let expected: Vec<Action> = choice["plan"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| parse_action(a.as_str().unwrap()))
            .collect();
        let mut rng = Rng::from_seed(seed);
        let actual = bot::plan(difficulty, &state, &mut rng);
        assert_eq!(actual, expected, "bot choice {index} ({difficulty:?}) mismatch");
    }
}
