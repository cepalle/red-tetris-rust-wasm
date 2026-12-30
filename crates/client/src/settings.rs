//! Personal preferences persisted in browser localStorage.

use red_tetris_protocol::Action;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpponentView {
    Spectrum,
    Boards,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub delayed_shift: i32,
    pub repeat_rate: i32,
    pub soft_drop_rate: i32,
    pub ghost: bool,
    pub opponents: OpponentView,
    pub scanlines: bool,
    pub shake: bool,
    pub music: bool,
    pub sound: bool,
    pub music_volume: f64,
    pub sound_volume: f64,
    pub keys: Vec<(Action, String)>,
}

/// Alternatives that always work unless bound to another action.
pub const EXTRA_KEYS: [(Action, &str); 3] = [
    (Action::RotateClockwise, "KeyX"),
    (Action::Hold, "KeyS"),
    (Action::Hold, "ShiftLeft"),
];

impl Default for Settings {
    fn default() -> Self {
        Self {
            delayed_shift: 145,
            repeat_rate: 32,
            soft_drop_rate: 30,
            ghost: true,
            opponents: OpponentView::Spectrum,
            scanlines: false,
            shake: true,
            music: true,
            sound: true,
            music_volume: 0.35,
            sound_volume: 0.65,
            keys: vec![
                (Action::MoveLeft, "ArrowLeft".into()),
                (Action::MoveRight, "ArrowRight".into()),
                (Action::SoftDrop, "ArrowDown".into()),
                (Action::HardDrop, "Space".into()),
                (Action::RotateClockwise, "ArrowUp".into()),
                (Action::RotateCounterClockwise, "KeyZ".into()),
                (Action::RotateHalf, "KeyA".into()),
                (Action::Hold, "KeyC".into()),
            ],
        }
    }
}

impl Settings {
    pub fn action_for(&self, code: &str) -> Option<Action> {
        self.keys
            .iter()
            .find(|(_, bound)| bound == code)
            .map(|(action, _)| *action)
            .or_else(|| {
                EXTRA_KEYS
                    .iter()
                    .find(|(_, bound)| *bound == code)
                    .map(|(action, _)| *action)
            })
    }

    pub fn codes(&self) -> Vec<String> {
        let mut list: Vec<String> = self.keys.iter().map(|(_, code)| code.clone()).collect();
        for (_, code) in EXTRA_KEYS {
            list.push(code.to_owned());
        }
        list
    }

    pub fn code_for(&self, action: Action) -> &str {
        self.keys
            .iter()
            .find(|(bound, _)| *bound == action)
            .map(|(_, code)| code.as_str())
            .unwrap_or("")
    }

    /// Bind a key to an action. If another action already had that key, the two
    /// swap so nothing is ever left unbound.
    pub fn bind(&self, action: Action, code: impl Into<String>) -> Self {
        let code = code.into();
        let previous = self.code_for(action).to_owned();
        let mut next = self.clone();
        for (candidate, bound) in &mut next.keys {
            if *candidate == action {
                *bound = code.clone();
            } else if *bound == code {
                *bound = previous.clone();
            }
        }
        next
    }

    pub fn to_json_string(&self) -> String {
        let mut map = Map::new();
        map.insert("delayedShift".into(), Value::from(self.delayed_shift));
        map.insert("repeatRate".into(), Value::from(self.repeat_rate));
        map.insert("softDropRate".into(), Value::from(self.soft_drop_rate));
        map.insert("ghost".into(), Value::from(self.ghost));
        map.insert(
            "boards".into(),
            Value::from(self.opponents == OpponentView::Boards),
        );
        map.insert("scanlines".into(), Value::from(self.scanlines));
        map.insert("shake".into(), Value::from(self.shake));
        map.insert("music".into(), Value::from(self.music));
        map.insert("sound".into(), Value::from(self.sound));
        map.insert("musicVolume".into(), Value::from(self.music_volume));
        map.insert("soundVolume".into(), Value::from(self.sound_volume));
        for (action, code) in &self.keys {
            map.insert(key_field(*action).into(), Value::from(code.as_str()));
        }
        Value::Object(map).to_string()
    }

    /// Decode settings permissively: missing or invalid fields keep their defaults.
    pub fn from_json_str(raw: &str) -> Self {
        let defaults = Self::default();
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
            return defaults;
        };

        let get_i32 = |key: &str, fallback: i32| {
            map.get(key)
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(fallback)
        };
        let get_f64 = |key: &str, fallback: f64| {
            map.get(key).and_then(Value::as_f64).unwrap_or(fallback)
        };
        let get_bool = |key: &str, fallback: bool| {
            map.get(key).and_then(Value::as_bool).unwrap_or(fallback)
        };
        let get_str = |key: &str, fallback: &str| {
            map.get(key)
                .and_then(Value::as_str)
                .unwrap_or(fallback)
                .to_owned()
        };

        let boards = get_bool("boards", defaults.opponents == OpponentView::Boards);
        let keys = defaults
            .keys
            .iter()
            .map(|(action, fallback)| (*action, get_str(key_field(*action), fallback)))
            .collect();

        Self {
            delayed_shift: get_i32("delayedShift", defaults.delayed_shift),
            repeat_rate: get_i32("repeatRate", defaults.repeat_rate),
            soft_drop_rate: get_i32("softDropRate", defaults.soft_drop_rate),
            ghost: get_bool("ghost", defaults.ghost),
            opponents: if boards {
                OpponentView::Boards
            } else {
                OpponentView::Spectrum
            },
            scanlines: get_bool("scanlines", defaults.scanlines),
            shake: get_bool("shake", defaults.shake),
            music: get_bool("music", defaults.music),
            sound: get_bool("sound", defaults.sound),
            music_volume: get_f64("musicVolume", defaults.music_volume),
            sound_volume: get_f64("soundVolume", defaults.sound_volume),
            keys,
        }
    }
}

const fn key_field(action: Action) -> &'static str {
    match action {
        Action::MoveLeft => "keyLeft",
        Action::MoveRight => "keyRight",
        Action::SoftDrop => "keySoftDrop",
        Action::HardDrop => "keyHardDrop",
        Action::RotateClockwise => "keyClockwise",
        Action::RotateCounterClockwise => "keyCounterClockwise",
        Action::RotateHalf => "keyHalfTurn",
        Action::Hold => "keyHold",
    }
}
