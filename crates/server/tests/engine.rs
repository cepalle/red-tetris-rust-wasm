use proptest::prelude::*;
use red_tetris_protocol::Action;
use red_tetris_server::board::{Board, Cell, GarbageRow, HIDDEN_ROWS, WIDTH};
use red_tetris_server::engine::{act, new_game, receive, tick, Attack, Fx, Game, Outcome};
use red_tetris_server::piece::{Facing, Piece, Placement};
use red_tetris_server::rng::PieceStream;
use red_tetris_server::rules::{visible_rows_for, Options, MAX_LOCK_RESETS};

fn dealing(letters: &str) -> PieceStream {
    let preset: Vec<Piece> = letters
        .chars()
        .map(|ch| Piece::from_letter(ch).unwrap())
        .collect();
    PieceStream::from_preset(preset, 0)
}

fn board_with(bottom: &[&str]) -> Board {
    let mut rows = vec![[Cell::Empty; WIDTH]; HIDDEN_ROWS + 20 - bottom.len()];
    for line in bottom {
        let mut row = [Cell::Empty; WIDTH];
        for (x, ch) in line.chars().enumerate() {
            row[x] = if ch == '.' {
                Cell::Empty
            } else {
                Cell::Garbage
            };
        }
        rows.push(row);
    }
    Board::from_rows(rows)
}

fn game_with(bottom: &[&str], dealt: &str) -> Game {
    let mut game = new_game(&Options::default(), 20, dealing(dealt));
    game.board = board_with(bottom);
    game
}

fn run(options: &Options, actions: &[Action], mut game: Game) -> Game {
    for &action in actions {
        if let Some(step) = act(options, action, &game) {
            game = step.game;
        }
    }
    game
}

fn row_strings(board: &Board) -> Vec<String> {
    board
        .rows()
        .iter()
        .map(|row| row.iter().map(|c| c.letter()).collect())
        .collect()
}

fn attack_of(count: i32) -> Attack {
    Attack {
        lines: count,
        hole: 0,
        delay: 0,
    }
}

#[test]
fn lock_delay_restarts_up_to_fifteen_times() {
    let opts = Options::default();
    let mut grounded = game_with(&[], "OIJ");
    grounded.active = Some(Placement {
        piece: Piece::O,
        facing: Facing::Spawn,
        x: 4,
        y: 22,
    });

    let wiggle = |n: usize| {
        let mut g = grounded.clone();
        for i in 0..n {
            let side = if i % 2 == 0 {
                Action::MoveLeft
            } else {
                Action::MoveRight
            };
            g = tick(&opts, 200, &g).game;
            g = run(&opts, &[side], g);
        }
        g
    };

    let at_max = wiggle(MAX_LOCK_RESETS);
    assert_eq!(at_max.lock_clock, 0);
    assert_eq!(at_max.placed, 0);

    let past_max = wiggle(MAX_LOCK_RESETS + 1);
    assert_eq!(past_max.lock_clock, 200);
    assert_eq!(tick(&opts, 300, &past_max).game.placed, 1);
}

#[test]
fn garbage_rules() {
    let opts = Options::default();
    let drop_with = |attacks: Vec<Attack>, mut game: Game| {
        game.incoming = attacks;
        act(&opts, Action::HardDrop, &game).unwrap()
    };

    let delayed = drop_with(
        vec![Attack {
            lines: 2,
            hole: 0,
            delay: 50,
        }],
        game_with(&[], "OIJ"),
    );
    assert_eq!(
        delayed.game.incoming,
        vec![Attack {
            lines: 2,
            hole: 0,
            delay: 50
        }]
    );
    assert!(!row_strings(&delayed.game.board)
        .iter()
        .any(|r| r.contains("GG")));

    let capped = drop_with(vec![attack_of(5), attack_of(6)], game_with(&[], "OIJ"));
    assert_eq!(
        row_strings(&capped.game.board)
            .iter()
            .filter(|r| r.as_str() == ".GGGGGGGGG")
            .count(),
        8
    );
    assert_eq!(
        capped
            .game
            .incoming
            .iter()
            .map(|a| a.lines)
            .collect::<Vec<_>>(),
        vec![3]
    );

    let held_back = drop_with(
        vec![attack_of(4)],
        game_with(&["GGGG..GGGG", "GGGG..GGGG"], "OIJ"),
    );
    assert_eq!(held_back.game.lines, 2);
    assert_eq!(held_back.attack, 3);
    assert!(held_back.game.incoming.is_empty());

    let tower = vec!["GG........"; 18];
    let topped = drop_with(vec![attack_of(8)], game_with(&tower, "OIJ"));
    assert_eq!(topped.outcome, Outcome::ToppedOut);
    assert_eq!(
        topped.fx.last(),
        Some(&Fx::KnockedOut("TOP OUT".to_owned()))
    );
}

#[test]
fn steel_never_clears() {
    let (board, _) = Board::empty(20).push_up(2, GarbageRow::SolidSteel);
    assert!(board.clear_full_rows().1.is_empty());
}

#[test]
fn allows_one_hold_per_piece() {
    let opts = Options::default();
    let first = run(&opts, &[Action::Hold], game_with(&[], "ITOJ"));
    assert_eq!(first.held, Some(Piece::I));
    assert_eq!(first.active.map(|a| a.piece), Some(Piece::T));
    assert!(act(&opts, Action::Hold, &first).is_none());

    let second = run(&opts, &[Action::HardDrop, Action::Hold], first);
    assert_eq!(second.held, Some(Piece::O));
    assert_eq!(second.active.map(|a| a.piece), Some(Piece::I));
}

#[test]
fn ground_resizer_grows_boards() {
    let resized = Options {
        ground_resizer: true,
        ..Options::default()
    };
    assert_eq!(
        [1, 3, 10].map(|n| visible_rows_for(&resized, n)),
        [20, 24, 28]
    );
    assert_eq!(visible_rows_for(&Options::default(), 5), 20);
}

#[derive(Debug, Clone)]
enum FuzzInput {
    Act(Action),
    Wait(i64),
    Garbage(i32),
}

fn fuzz_input() -> impl Strategy<Value = FuzzInput> {
    prop_oneof![
        8 => prop_oneof![
            Just(Action::MoveLeft),
            Just(Action::MoveRight),
            Just(Action::SoftDrop),
            Just(Action::HardDrop),
            Just(Action::Hold),
            Just(Action::RotateClockwise),
            Just(Action::RotateCounterClockwise),
            Just(Action::RotateHalf),
        ].prop_map(FuzzInput::Act),
        3 => (1i64..=400).prop_map(FuzzInput::Wait),
        1 => (1i32..=10).prop_map(FuzzInput::Garbage),
    ]
}

proptest! {
    #[test]
    fn game_invariants_hold(inputs in prop::collection::vec(fuzz_input(), 0..80), seed in any::<u32>()) {
        let opts = Options {
            start_level: 12,
            ..Options::default()
        };
        let mut game = new_game(&opts, 20, PieceStream::from_seed(seed));
        for input in inputs {
            game = match input {
                FuzzInput::Act(action) => run(&opts, &[action], game),
                FuzzInput::Wait(elapsed) => tick(&opts, elapsed, &game).game,
                FuzzInput::Garbage(count) => receive(attack_of(count), &game),
            };
        }
        prop_assert_eq!(game.board.rows().len(), 24);
        prop_assert!(game.active.is_none_or(|at| game.board.fits(at)));
        prop_assert!(game.lock_resets <= MAX_LOCK_RESETS && game.score >= 0);
        prop_assert!(game.board.clear_full_rows().1.is_empty());
        prop_assert!(game.active.is_some() || game.placed > 0);
    }
}
