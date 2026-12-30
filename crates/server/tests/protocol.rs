use red_tetris_protocol::{
    parse_name, Action, ClientMessage, Difficulty, GarbageStyle, Mode, OptionsPatch,
};

#[test]
fn decodes_every_request() {
    let cases = [
        (
            r#"{"type":"join","room":" arena ","player":"Al-1_"}"#,
            ClientMessage::Join {
                room: "arena".into(),
                player: "Al-1_".into(),
                spectate: false,
            },
        ),
        (
            r#"{"type":"join","room":"arena","player":"Al","spectate":true}"#,
            ClientMessage::Join {
                room: "arena".into(),
                player: "Al".into(),
                spectate: true,
            },
        ),
        (r#"{"type":"leave"}"#, ClientMessage::Leave),
        (
            r#"{"type":"options","mode":"sprint","garbage":"off"}"#,
            ClientMessage::Options(OptionsPatch {
                mode: Some(Mode::Sprint),
                garbage: Some(GarbageStyle::Off),
                ..Default::default()
            }),
        ),
        (r#"{"type":"toggleSpectate"}"#, ClientMessage::ToggleSpectate),
        (
            r#"{"type":"addBot","difficulty":"master"}"#,
            ClientMessage::AddBot {
                difficulty: Difficulty::Master,
            },
        ),
        (
            r#"{"type":"kick","id":"bot-1"}"#,
            ClientMessage::Kick { id: "bot-1".into() },
        ),
        (r#"{"type":"start"}"#, ClientMessage::Start),
        (
            r#"{"type":"move","action":"180"}"#,
            ClientMessage::Move {
                action: Action::RotateHalf,
            },
        ),
        (
            r#"{"type":"chat","text":"GG!"}"#,
            ClientMessage::Chat { text: "GG!".into() },
        ),
    ];

    for (raw, expected) in cases {
        let parsed: ClientMessage = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed, expected, "failed for {raw}");
    }
}

#[test]
fn rejects_malformed_requests() {
    for raw in [
        r#"{"type":"addBot","difficulty":"nightmare"}"#,
        r#"{"type":"addBot","difficulty":{}}"#,
        r#"{"type":"options","mode":"chess"}"#,
        r#"{"type":"options","startLevel":"high"}"#,
        r#"{"type":"move","action":"UP"}"#,
        r#"{"type":"fly"}"#,
        r#"{"type":"join","room":"a","player":"Alice"}"#,
        "[]",
        "",
    ] {
        assert!(
            serde_json::from_str::<ClientMessage>(raw).is_err(),
            "expected error for {raw}"
        );
    }
}

#[test]
fn validates_names() {
    for bad in ["a", "Alice Bob", "élan", "abcdefghijklmnopq", ""] {
        assert!(parse_name(bad).is_none(), "expected None for {bad}");
    }
    assert_eq!(parse_name("ab"), Some("ab".into()));
    assert_eq!(
        parse_name("abcdefghijklmnop"),
        Some("abcdefghijklmnop".into())
    );
}
