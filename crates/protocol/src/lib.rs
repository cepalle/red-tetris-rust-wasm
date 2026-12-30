//! Shared JSON wire protocol for Red Tetris V4.
//!
//! Wire-compatible with Red Tetris V3 (Haskell/Elm edition).

use serde::{de, Deserialize, Deserializer, Serialize};

/// Validate and trim a room or player name.
///
/// Names must be 2-16 ASCII characters consisting of letters, digits, `_`, or `-`.
pub fn parse_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let len = trimmed.len();
    if (2..=16).contains(&len)
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn deserialize_name<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    parse_name(&raw).ok_or_else(|| {
        de::Error::custom(
            "Room and player names must be 2-16 characters (letters, numbers, _ or -).",
        )
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Battle,
    Marathon,
    Sprint,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Battle, Mode::Sprint, Mode::Marathon];

    pub const fn as_str(self) -> &'static str {
        match self {
            Mode::Battle => "battle",
            Mode::Marathon => "marathon",
            Mode::Sprint => "sprint",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GarbageStyle {
    Holes,
    Indestructible,
    Off,
}

impl GarbageStyle {
    pub const ALL: [GarbageStyle; 3] = [
        GarbageStyle::Holes,
        GarbageStyle::Indestructible,
        GarbageStyle::Off,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            GarbageStyle::Holes => "holes",
            GarbageStyle::Indestructible => "indestructible",
            GarbageStyle::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Targeting {
    #[serde(rename = "all")]
    Everyone,
    Random,
    Leader,
}

impl Targeting {
    pub const ALL: [Targeting; 3] = [Targeting::Everyone, Targeting::Random, Targeting::Leader];

    pub const fn as_str(self) -> &'static str {
        match self {
            Targeting::Everyone => "all",
            Targeting::Random => "random",
            Targeting::Leader => "leader",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
    Master,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Easy,
        Difficulty::Medium,
        Difficulty::Hard,
        Difficulty::Master,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Medium => "medium",
            Difficulty::Hard => "hard",
            Difficulty::Master => "master",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    #[serde(rename = "left")]
    MoveLeft,
    #[serde(rename = "right")]
    MoveRight,
    #[serde(rename = "down")]
    SoftDrop,
    #[serde(rename = "drop")]
    HardDrop,
    #[serde(rename = "cw")]
    RotateClockwise,
    #[serde(rename = "ccw")]
    RotateCounterClockwise,
    #[serde(rename = "180")]
    RotateHalf,
    #[serde(rename = "hold")]
    Hold,
}

impl Action {
    pub const ALL: [Action; 8] = [
        Action::MoveLeft,
        Action::MoveRight,
        Action::SoftDrop,
        Action::HardDrop,
        Action::RotateClockwise,
        Action::RotateCounterClockwise,
        Action::RotateHalf,
        Action::Hold,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Action::MoveLeft => "left",
            Action::MoveRight => "right",
            Action::SoftDrop => "down",
            Action::HardDrop => "drop",
            Action::RotateClockwise => "cw",
            Action::RotateCounterClockwise => "ccw",
            Action::RotateHalf => "180",
            Action::Hold => "hold",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub mode: Mode,
    pub start_level: i32,
    pub garbage: GarbageStyle,
    pub targeting: Targeting,
    pub ground_resizer: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Battle,
            start_level: 1,
            garbage: GarbageStyle::Holes,
            targeting: Targeting::Everyone,
            ground_resizer: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_level: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub garbage: Option<GarbageStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targeting: Option<Targeting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground_resizer: Option<bool>,
}

/// Messages sent from a client to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ClientMessage {
    #[serde(rename = "join")]
    Join {
        #[serde(deserialize_with = "deserialize_name")]
        room: String,
        #[serde(deserialize_with = "deserialize_name")]
        player: String,
        #[serde(default)]
        spectate: bool,
    },
    #[serde(rename = "leave")]
    Leave,
    #[serde(rename = "options")]
    Options(OptionsPatch),
    #[serde(rename = "toggleSpectate")]
    ToggleSpectate,
    #[serde(rename = "addBot")]
    AddBot { difficulty: Difficulty },
    #[serde(rename = "kick")]
    Kick { id: String },
    #[serde(rename = "start")]
    Start,
    #[serde(rename = "move")]
    Move { action: Action },
    #[serde(rename = "chat")]
    Chat { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSummary {
    pub name: String,
    pub phase: String,
    pub mode: Mode,
    pub humans: usize,
    pub players: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLine {
    pub id: u64,
    pub sender: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseView<'a> {
    Lobby,
    Countdown(i32),
    Playing,
    Finished(Option<&'a str>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomState {
    pub name: String,
    pub phase: String,
    pub countdown: i32,
    pub winner: Option<String>,
    pub elapsed: i64,
    pub rows: usize,
    pub options: Options,
    pub players: Vec<PlayerState>,
}

impl RoomState {
    pub fn phase_enum(&self) -> PhaseView<'_> {
        match self.phase.as_str() {
            "countdown" => PhaseView::Countdown(self.countdown),
            "playing" => PhaseView::Playing,
            "finished" => PhaseView::Finished(self.winner.as_deref()),
            _ => PhaseView::Lobby,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerStatus {
    #[serde(rename = "spectator")]
    Spectating,
    Ready,
    #[serde(rename = "playing")]
    InPlay,
    Won,
    Lost,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub id: String,
    pub name: String,
    pub host: bool,
    pub bot: Option<Difficulty>,
    pub status: PlayerStatus,
    pub wins: u32,
    pub fx: FxEnvelope,
    pub game: Option<GameView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FxEnvelope {
    pub serial: u64,
    pub events: Vec<FxEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClearStyle {
    Plain,
    Tetris,
    Spin,
    Perfect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum FxEvent {
    #[serde(rename = "clear", rename_all = "camelCase")]
    Clear {
        label: String,
        style: ClearStyle,
        rows: Vec<usize>,
        lines: usize,
        combo: i32,
        back_to_back: bool,
        attack: i32,
    },
    #[serde(rename = "hardDrop")]
    HardDrop,
    #[serde(rename = "garbage")]
    Garbage { lines: i32 },
    #[serde(rename = "levelUp")]
    LevelUp { level: i32 },
    #[serde(rename = "knockout")]
    Knockout { label: String },
    #[serde(rename = "victory")]
    Victory { label: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncomingAttack {
    pub lines: i32,
    pub delay: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    pub board: Vec<String>,
    pub piece: Option<char>,
    pub cells: Vec<(i32, i32)>,
    pub ghost: Vec<(i32, i32)>,
    pub hold: Option<char>,
    pub can_hold: bool,
    pub next: String,
    pub incoming: Vec<IncomingAttack>,
    pub score: i64,
    pub level: i32,
    pub lines: i32,
    pub combo: i32,
    pub back_to_back: bool,
    pub pieces_per_second: f64,
    pub attack_per_minute: f64,
    pub spectrum: Vec<usize>,
    pub finished_at: Option<i64>,
}

/// Messages sent from the server to a client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ServerMessage {
    #[serde(rename = "welcome")]
    Welcome { id: String },
    #[serde(rename = "rooms")]
    Rooms { rooms: Vec<RoomSummary> },
    #[serde(rename = "joined")]
    Joined { room: String, chat: Vec<ChatLine> },
    #[serde(rename = "state")]
    State(RoomState),
    #[serde(rename = "chat")]
    Chat { line: ChatLine },
    #[serde(rename = "left")]
    Left { reason: Option<String> },
    #[serde(rename = "error")]
    Error { code: String, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_rejects_names() {
        for bad in ["a", "Alice Bob", "élan", "abcdefghijklmnopq", ""] {
            assert_eq!(parse_name(bad), None, "expected {bad:?} to be rejected");
        }
        assert_eq!(parse_name(" ab "), Some("ab".into()));
        assert_eq!(
            parse_name("abcdefghijklmnop"),
            Some("abcdefghijklmnop".into())
        );
        assert_eq!(parse_name("Al-1_"), Some("Al-1_".into()));
    }

    #[test]
    fn encodes_requests_like_v3() {
        let requests = [
            (
                ClientMessage::Join {
                    room: "arena".into(),
                    player: "Al".into(),
                    spectate: true,
                },
                r#"{"type":"join","room":"arena","player":"Al","spectate":true}"#,
            ),
            (
                ClientMessage::Options(OptionsPatch {
                    mode: Some(Mode::Sprint),
                    garbage: Some(GarbageStyle::Off),
                    ..Default::default()
                }),
                r#"{"type":"options","mode":"sprint","garbage":"off"}"#,
            ),
            (
                ClientMessage::AddBot {
                    difficulty: Difficulty::Hard,
                },
                r#"{"type":"addBot","difficulty":"hard"}"#,
            ),
            (
                ClientMessage::Move {
                    action: Action::RotateHalf,
                },
                r#"{"type":"move","action":"180"}"#,
            ),
        ];

        for (msg, expected) in requests {
            assert_eq!(serde_json::to_string(&msg).unwrap(), expected);
        }
    }

    #[test]
    fn decodes_recorded_v3_state() {
        let recorded = r#"{
          "countdown": 0,
          "elapsed": 3000,
          "name": "cap",
          "options": {
            "garbage": "holes",
            "groundResizer": false,
            "mode": "battle",
            "startLevel": 1,
            "targeting": "all"
          },
          "phase": "playing",
          "players": [
            {
              "bot": null,
              "fx": { "events": [], "serial": 0 },
              "game": {
                "attackPerMinute": 0,
                "backToBack": false,
                "board": ["..........","..........","..........",".........."],
                "canHold": true,
                "cells": [[4,2],[5,2],[4,3],[5,3]],
                "combo": 0,
                "finishedAt": null,
                "ghost": [[4,18],[5,18],[4,19],[5,19]],
                "hold": null,
                "incoming": [{ "delay": 500, "lines": 2 }],
                "level": 1,
                "lines": 0,
                "next": "JIZTL",
                "piece": "O",
                "piecesPerSecond": 0,
                "score": 0,
                "spectrum": [0,0,0,0,0,0,0,0,0,0]
              },
              "host": true,
              "id": "player-5",
              "name": "Cap",
              "status": "playing",
              "wins": 0
            },
            {
              "bot": "master",
              "fx": {
                "events": [
                  {
                    "attack": 2,
                    "backToBack": false,
                    "combo": 0,
                    "label": "TRIPLE",
                    "lines": 3,
                    "rows": [17,18,19],
                    "style": "plain",
                    "type": "clear"
                  }
                ],
                "serial": 17
              },
              "game": {
                "attackPerMinute": 40,
                "backToBack": false,
                "board": ["....SZZ...","..OOSSLLL.","..OOTSLOO.","IZZTTTJOO."],
                "canHold": true,
                "cells": [],
                "combo": 0,
                "finishedAt": null,
                "ghost": [[4,13],[3,14],[4,14],[5,14]],
                "hold": "Z",
                "incoming": [],
                "level": 1,
                "lines": 4,
                "next": "LJSZO",
                "piece": "T",
                "piecesPerSecond": 5.67,
                "score": 1192,
                "spectrum": [1,1,3,3,5,5,4,3,3,0]
              },
              "host": false,
              "id": "bot-2",
              "name": "BOT-MAS-1",
              "status": "playing",
              "wins": 0
            }
          ],
          "rows": 20,
          "type": "state",
          "winner": null
        }"#;

        let msg: ServerMessage = serde_json::from_str(recorded).unwrap();
        let ServerMessage::State(room) = msg else {
            panic!("expected State, got {msg:?}");
        };
        assert_eq!(room.name, "cap");
        assert_eq!(room.phase_enum(), PhaseView::Playing);
        assert_eq!(room.options, Options::default());
        assert_eq!(room.players[0].bot, None);
        assert_eq!(room.players[1].bot, Some(Difficulty::Master));
        assert_eq!(room.players[0].status, PlayerStatus::InPlay);
        assert_eq!(room.players[1].status, PlayerStatus::InPlay);
        assert_eq!(room.players[1].fx.events.len(), 1);
        assert_eq!(room.players[0].game.as_ref().unwrap().incoming.len(), 1);
    }
}
