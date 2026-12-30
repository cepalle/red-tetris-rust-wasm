use std::collections::HashSet;

use proptest::prelude::*;
use red_tetris_protocol::{Action, Difficulty, GarbageStyle, Mode, OptionsPatch};
use red_tetris_server::bot;
use red_tetris_server::engine::Game;
use red_tetris_server::rng::Rng;
use red_tetris_server::room::{
    MatchResult, PlayerId, Refusal, Room, Signal, Stage, COUNTDOWN_LENGTH, COUNTDOWN_STEP,
    TICK_LENGTH,
};

fn alice() -> PlayerId {
    PlayerId("a".into())
}
fn bob() -> PlayerId {
    PlayerId("b".into())
}
fn carol() -> PlayerId {
    PlayerId("c".into())
}

fn countdown(room: &mut Room) {
    for _ in 0..(3 * COUNTDOWN_STEP / TICK_LENGTH) {
        room.tick();
    }
}

fn duel(patch: OptionsPatch) -> Room {
    let mut room = Room::new("arena".into(), 1);
    room.join(alice(), "Alice".into(), false).unwrap();
    room.join(bob(), "Bob".into(), false).unwrap();
    room.set_options(&alice(), &patch).unwrap();
    room.start(7, &alice()).unwrap();
    countdown(&mut room);
    room
}

fn games(room: &Room) -> Vec<&Game> {
    room.seats
        .iter()
        .filter_map(|s| match &s.stage {
            Stage::InPlay(g) | Stage::Done(_, _, g) => Some(g),
            _ => None,
        })
        .collect()
}

fn statuses(room: &Room) -> Vec<(String, &'static str)> {
    room.seats
        .iter()
        .map(|s| {
            let status = match s.stage {
                Stage::Watching => "watching",
                Stage::Ready => "ready",
                Stage::InPlay(_) => "playing",
                Stage::Done(MatchResult::Won, _, _) => "Won",
                Stage::Done(MatchResult::Lost, _, _) => "Lost",
            };
            (s.name.clone(), status)
        })
        .collect()
}

fn said(room: &Room) -> Vec<&str> {
    room.chat_log.iter().map(|l| l.text.as_str()).collect()
}

fn until_attack(room: &mut Room) {
    for _ in 0..400 {
        if games(room).iter().any(|g| g.sent > 0) {
            return;
        }
        let plan = room
            .seats
            .iter()
            .find(|s| s.ident == alice())
            .and_then(|s| match &s.stage {
                Stage::InPlay(g) => Some(bot::plan(Difficulty::Master, g, &mut Rng::from_seed(0))),
                _ => None,
            })
            .unwrap_or_default();
        for action in plan {
            room.move_piece(&alice(), action);
        }
    }
    panic!("nobody attacked");
}

#[test]
fn membership_rules() {
    let mut room = Room::new("arena".into(), 1);
    room.join(alice(), "Alice".into(), false).unwrap();
    room.join(bob(), "Bob".into(), false).unwrap();
    assert_eq!(room.host, alice());

    let mut dup = Room::new("arena".into(), 1);
    dup.join(alice(), "Alice".into(), false).unwrap();
    assert_eq!(
        dup.join(bob(), "aLICE".into(), false),
        Err(Refusal::DuplicateName)
    );

    let mut full = Room::new("arena".into(), 1);
    for n in 1..=12 {
        let name = format!("p{n}");
        full.join(PlayerId(name.clone()), name, false).unwrap();
    }
    assert_eq!(
        full.join(alice(), "Alice".into(), false),
        Err(Refusal::RoomFull)
    );

    let mut transfer = Room::new("arena".into(), 1);
    transfer.join(alice(), "Alice".into(), false).unwrap();
    transfer.add_bot(&alice(), Difficulty::Easy).unwrap();
    transfer.join(bob(), "Bob".into(), false).unwrap();
    transfer.leave(&alice());
    assert_eq!(transfer.host, bob());
    assert!(said(&transfer).contains(&"Bob is now room host"));

    let mut bots_only = Room::new("arena".into(), 1);
    bots_only.join(alice(), "Alice".into(), false).unwrap();
    bots_only.add_bot(&alice(), Difficulty::Easy).unwrap();
    assert!(!bots_only.deserted());
    bots_only.leave(&alice());
    assert!(bots_only.deserted());
}

#[test]
fn host_privileges() {
    let mut room = Room::new("arena".into(), 1);
    room.join(alice(), "Alice".into(), false).unwrap();
    room.join(bob(), "Bob".into(), false).unwrap();

    assert_eq!(room.start(1, &bob()), Err(Refusal::NotHost));
    assert_eq!(
        room.add_bot(&bob(), Difficulty::Easy),
        Err(Refusal::NotHost)
    );
    assert_eq!(room.kick(&bob(), &alice()), Err(Refusal::NotHost));
    assert_eq!(
        room.set_options(&bob(), &OptionsPatch::default()),
        Err(Refusal::NotHost)
    );

    let signals = room.kick(&alice(), &bob()).unwrap();
    assert!(signals.contains(&Signal::Evicted(bob(), "Removed from room by host".into())));
    assert_eq!(
        room.seats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["Alice"]
    );

    let mut active = duel(OptionsPatch::default());
    assert_eq!(
        active.add_bot(&alice(), Difficulty::Easy),
        Err(Refusal::MatchInProgress)
    );
    assert_eq!(
        active.set_options(&alice(), &OptionsPatch::default()),
        Err(Refusal::MatchInProgress)
    );
    assert_eq!(
        active.toggle_spectate(&alice()),
        Err(Refusal::MatchInProgress)
    );
}

#[test]
fn bot_naming_and_limit() {
    let mut room = Room::new("arena".into(), 1);
    room.join(alice(), "Alice".into(), false).unwrap();
    room.add_bot(&alice(), Difficulty::Master).unwrap();
    room.add_bot(&alice(), Difficulty::Master).unwrap();
    assert_eq!(
        room.seats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["Alice", "BOT-MAS-1", "BOT-MAS-2"]
    );

    let first_bot = room.seats[1].ident.clone();
    room.kick(&alice(), &first_bot).unwrap();
    room.add_bot(&alice(), Difficulty::Master).unwrap();
    assert_eq!(
        room.seats.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["Alice", "BOT-MAS-2", "BOT-MAS-1"]
    );
    let ids: HashSet<_> = room.seats.iter().map(|s| s.ident.clone()).collect();
    assert_eq!(ids.len(), 3);

    let mut capped = Room::new("arena".into(), 1);
    capped.join(alice(), "Alice".into(), false).unwrap();
    for _ in 0..7 {
        capped.add_bot(&alice(), Difficulty::Easy).unwrap();
    }
    assert_eq!(
        capped.add_bot(&alice(), Difficulty::Easy),
        Err(Refusal::TooManyBots)
    );
}

#[test]
fn match_lifecycle() {
    let mut empty = Room::new("arena".into(), 1);
    empty.join(alice(), "Alice".into(), true).unwrap();
    assert_eq!(empty.start(1, &alice()), Err(Refusal::NoPlayers));

    let mut cd = Room::new("arena".into(), 1);
    cd.join(alice(), "Alice".into(), false).unwrap();
    cd.start(7, &alice()).unwrap();
    assert_eq!(cd.phase, red_tetris_server::room::Phase::Countdown(COUNTDOWN_LENGTH));
    let before = games(&cd)[0].active;
    cd.move_piece(&alice(), Action::MoveLeft);
    assert_eq!(games(&cd)[0].active, before);
    countdown(&mut cd);
    assert_eq!(cd.phase, red_tetris_server::room::Phase::Playing);

    let mut shared = Room::new("arena".into(), 1);
    shared.join(alice(), "Alice".into(), false).unwrap();
    shared.join(bob(), "Bob".into(), false).unwrap();
    shared.add_bot(&alice(), Difficulty::Easy).unwrap();
    shared.start(7, &alice()).unwrap();
    let dealt: Vec<_> = games(&shared)
        .into_iter()
        .map(|g| (g.active.map(|a| a.piece), g.upcoming.peek(30)))
        .collect();
    assert_eq!(dealt.len(), 3);
    assert!(dealt.iter().all(|d| d == &dealt[0]));

    let mut spec = Room::new("arena".into(), 1);
    spec.join(carol(), "Carol".into(), true).unwrap();
    spec.toggle_spectate(&carol()).unwrap();
    spec.toggle_spectate(&carol()).unwrap();
    assert_eq!(statuses(&spec), vec![("Carol".into(), "watching")]);

    let mut late = duel(OptionsPatch::default());
    late.join(carol(), "Carol".into(), false).unwrap();
    assert_eq!(
        statuses(&late),
        vec![
            ("Alice".into(), "playing"),
            ("Bob".into(), "playing"),
            ("Carol".into(), "watching")
        ]
    );

    let mut last_standing = duel(OptionsPatch::default());
    for _ in 0..30 {
        last_standing.move_piece(&bob(), Action::HardDrop);
    }
    assert_eq!(
        statuses(&last_standing),
        vec![("Alice".into(), "Won"), ("Bob".into(), "Lost")]
    );
    assert_eq!(
        last_standing.phase,
        red_tetris_server::room::Phase::Finished(Some("Alice".into()))
    );
    assert_eq!(
        last_standing.seats.iter().map(|s| s.wins).collect::<Vec<_>>(),
        vec![1, 0]
    );

    let mut forfeited = duel(OptionsPatch::default());
    forfeited.leave(&bob());
    assert_eq!(
        forfeited.phase,
        red_tetris_server::room::Phase::Finished(Some("Alice".into()))
    );

    let mut solo = Room::new("arena".into(), 1);
    solo.join(alice(), "Alice".into(), false).unwrap();
    solo.start(7, &alice()).unwrap();
    countdown(&mut solo);
    solo.tick();
    assert_eq!(solo.phase, red_tetris_server::room::Phase::Playing);
    for _ in 0..30 {
        solo.move_piece(&alice(), Action::HardDrop);
    }
    assert_eq!(solo.phase, red_tetris_server::room::Phase::Finished(None));

    let mut marathon = duel(OptionsPatch {
        mode: Some(Mode::Marathon),
        ..Default::default()
    });
    for _ in 0..5 {
        marathon.move_piece(&bob(), Action::SoftDrop);
    }
    for _ in 0..30 {
        marathon.move_piece(&alice(), Action::HardDrop);
    }
    assert_eq!(marathon.phase, red_tetris_server::room::Phase::Playing);
    for _ in 0..30 {
        marathon.move_piece(&bob(), Action::HardDrop);
    }
    assert_eq!(
        marathon.phase,
        red_tetris_server::room::Phase::Finished(Some("Alice".into()))
    );

    forfeited.start(8, &alice()).unwrap();
    assert_eq!(statuses(&forfeited), vec![("Alice".into(), "playing")]);
}

#[test]
fn attacks_and_chat() {
    let mut room = duel(OptionsPatch::default());
    room.join(carol(), "Carol".into(), true).unwrap();
    until_attack(&mut room);
    assert!(statuses(&room).contains(&("Carol".into(), "watching")));
    let bob_incoming: i32 = room
        .seats
        .iter()
        .find(|s| s.ident == bob())
        .and_then(|s| match &s.stage {
            Stage::InPlay(g) => Some(g.incoming.iter().map(|a| a.lines).sum()),
            _ => None,
        })
        .unwrap();
    let alice_incoming: i32 = room
        .seats
        .iter()
        .find(|s| s.ident == alice())
        .and_then(|s| match &s.stage {
            Stage::InPlay(g) => Some(g.incoming.iter().map(|a| a.lines).sum()),
            _ => None,
        })
        .unwrap();
    assert!(bob_incoming > 0);
    assert_eq!(alice_incoming, 0);

    let mut quiet = duel(OptionsPatch {
        garbage: Some(GarbageStyle::Off),
        ..Default::default()
    });
    until_attack(&mut quiet);
    assert!(games(&quiet).iter().map(|g| g.sent).sum::<i32>() > 0);
    assert!(games(&quiet).iter().all(|g| g.incoming.is_empty()));

    let mut chat_room = Room::new("arena".into(), 1);
    chat_room.join(alice(), "Alice".into(), false).unwrap();
    chat_room.chat(&alice(), &format!(" {} ", "x".repeat(200)));
    chat_room.chat(&alice(), "  ");
    assert_eq!(said(&chat_room).len(), 2);
    assert_eq!(said(&chat_room)[1].len(), 140);

    let mut capped = Room::new("arena".into(), 1);
    capped.join(alice(), "Alice".into(), false).unwrap();
    for n in 1..=60 {
        capped.chat(&alice(), &n.to_string());
    }
    assert_eq!(capped.chat_log.len(), 50);
    assert_eq!(said(&capped)[0], "11");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(6))]
    #[test]
    fn bot_match_always_ends_with_one_winner(seed in any::<u32>()) {
        let mut room = Room::new("arena".into(), 1);
        room.join(alice(), "Alice".into(), true).unwrap();
        room.add_bot(&alice(), Difficulty::Easy).unwrap();
        room.add_bot(&alice(), Difficulty::Easy).unwrap();
        room.add_bot(&alice(), Difficulty::Medium).unwrap();
        room.set_options(&alice(), &OptionsPatch {
            start_level: Some(18),
            garbage: Some(GarbageStyle::Indestructible),
            ..Default::default()
        }).unwrap();
        room.start(seed, &alice()).unwrap();

        while room.running() {
            room.tick();
        }
        let results: Vec<_> = statuses(&room).into_iter().map(|(_, s)| s).collect();
        prop_assert_eq!(results.iter().filter(|&&s| s == "Won").count(), 1);
        prop_assert_eq!(results.iter().filter(|&&s| s == "Lost").count(), 2);
        prop_assert_eq!(results[0], "watching");
        prop_assert!(matches!(room.phase, red_tetris_server::room::Phase::Finished(Some(_))));
    }
}
