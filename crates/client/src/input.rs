//! DAS / ARR / SDF key-repeat state machine.

use red_tetris_protocol::Action;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handling {
    pub delayed_shift: i32,
    pub repeat_rate: i32,
    pub soft_drop_rate: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    sideways: Vec<(Action, f64)>,
    down: Option<f64>,
}

impl Held {
    pub const fn nothing() -> Self {
        Self {
            sideways: Vec::new(),
            down: None,
        }
    }

    pub fn is_holding(&self) -> bool {
        !self.sideways.is_empty() || self.down.is_some()
    }

    pub fn press(&self, handling: Handling, action: Action) -> Self {
        let mut next = self.clone();
        if is_sideways(action) {
            next.sideways.retain(|(held, _)| *held != action);
            next.sideways.insert(0, (action, handling.delayed_shift as f64));
        } else if action == Action::SoftDrop {
            next.down = Some(interval(handling.soft_drop_rate));
        }
        next
    }

    /// Releasing one direction gives way to the other if still held, restarting its delay.
    pub fn release(&self, handling: Handling, action: Action) -> Self {
        let mut next = self.clone();
        if is_sideways(action) {
            next.sideways.retain(|(held, _)| *held != action);
            for (_, wait) in &mut next.sideways {
                *wait = handling.delayed_shift as f64;
            }
        } else if action == Action::SoftDrop {
            next.down = None;
        }
        next
    }

    pub fn advance(&self, handling: Handling, elapsed: f64) -> (Self, Vec<Action>) {
        let mut next = self.clone();
        let mut actions = Vec::new();

        if let Some((action, wait)) = next.sideways.first_mut() {
            if handling.repeat_rate == 0 {
                let (left, bursts) = countdown(50.0, *wait - elapsed);
                *wait = left;
                let count = 9 * bursts.min(1);
                actions.extend(std::iter::repeat_n(*action, count));
            } else {
                let (left, count) = countdown(handling.repeat_rate as f64, *wait - elapsed);
                *wait = left;
                actions.extend(std::iter::repeat_n(*action, count));
            }
        }

        if let Some(wait) = next.down.as_mut() {
            let (left, count) = countdown(interval(handling.soft_drop_rate), *wait - elapsed);
            *wait = left;
            actions.extend(std::iter::repeat_n(Action::SoftDrop, count));
        }

        (next, actions)
    }
}

fn countdown(every: f64, mut left: f64) -> (f64, usize) {
    let mut count = 0;
    while left <= 0.0 {
        left += every;
        count += 1;
    }
    (left, count)
}

fn interval(rate: i32) -> f64 {
    (rate as f64).max(12.0)
}

const fn is_sideways(action: Action) -> bool {
    matches!(action, Action::MoveLeft | Action::MoveRight)
}
