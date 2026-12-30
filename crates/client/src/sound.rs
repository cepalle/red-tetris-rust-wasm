//! Every sound effect and the Korobeiniki soundtrack, described as pure data.

use red_tetris_protocol::{Action, ClearStyle, FxEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    Square,
    Triangle,
    Sawtooth,
}

impl Wave {
    pub const fn as_str(self) -> &'static str {
        match self {
            Wave::Square => "square",
            Wave::Triangle => "triangle",
            Wave::Sawtooth => "sawtooth",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub frequency: f64,
    pub glide_to: Option<f64>,
    pub wave: Wave,
    pub volume: f64,
    pub delay: f64,
    pub duration: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Voice {
    pub wave: Wave,
    pub volume: f64,
    pub gate: f64,
    pub notes: &'static [(f64, f64)],
}

const fn tone(wave: Wave, volume: f64, duration: f64, frequency: f64) -> Tone {
    Tone {
        frequency,
        glide_to: None,
        wave,
        volume,
        delay: 0.0,
        duration,
    }
}

const fn glide(mut t: Tone, target: f64) -> Tone {
    t.glide_to = Some(target);
    t
}

fn arpeggio(gap: f64, make: impl Fn(f64) -> Tone, pitches: &[f64]) -> Vec<Tone> {
    pitches
        .iter()
        .enumerate()
        .map(|(index, &freq)| {
            let mut note = make(freq);
            note.delay = index as f64 * gap;
            note
        })
        .collect()
}

pub fn scaled(factor: f64, tones: Vec<Tone>) -> Vec<Tone> {
    tones
        .into_iter()
        .map(|mut t| {
            t.volume *= factor;
            t
        })
        .collect()
}

pub fn for_action(action: Action) -> Vec<Tone> {
    match action {
        Action::MoveLeft | Action::MoveRight => {
            vec![glide(tone(Wave::Square, 0.14, 0.035, 260.0), 290.0)]
        }
        Action::SoftDrop => vec![tone(Wave::Triangle, 0.08, 0.025, 170.0)],
        Action::HardDrop => vec![glide(tone(Wave::Sawtooth, 0.25, 0.075, 190.0), 75.0)],
        Action::Hold => arpeggio(
            0.045,
            |f| tone(Wave::Square, 0.18, 0.05, f),
            &[330.0, 495.0],
        ),
        Action::RotateClockwise | Action::RotateCounterClockwise | Action::RotateHalf => {
            vec![glide(tone(Wave::Triangle, 0.18, 0.055, 440.0), 580.0)]
        }
    }
}

pub fn for_fx(fx: &FxEvent) -> Vec<Tone> {
    match fx {
        FxEvent::Clear {
            style,
            lines,
            combo,
            ..
        } => match style {
            ClearStyle::Spin => arpeggio(
                0.04,
                |f| tone(Wave::Sawtooth, 0.22, 0.09, f),
                &[587.33, 739.99, 880.0, 1174.66],
            ),
            ClearStyle::Perfect => arpeggio(
                0.06,
                |f| tone(Wave::Square, 0.28, 0.14, f),
                &[523.25, 659.25, 783.99, 1046.5, 1318.5],
            ),
            ClearStyle::Plain | ClearStyle::Tetris => {
                let scale = (1.0 + *combo as f64 * 0.08).min(1.6);
                let freqs: Vec<f64> = chord_for(*lines).iter().map(|f| f * scale).collect();
                arpeggio(0.055, |f| tone(Wave::Square, 0.24, 0.11, f), &freqs)
            }
        },
        FxEvent::HardDrop => Vec::new(),
        FxEvent::Garbage { .. } => vec![glide(tone(Wave::Sawtooth, 0.26, 0.14, 140.0), 58.0)],
        FxEvent::LevelUp { .. } => arpeggio(
            0.05,
            |f| tone(Wave::Triangle, 0.22, 0.08, f),
            &[440.0, 554.37, 659.25, 880.0],
        ),
        FxEvent::Knockout { .. } => arpeggio(
            0.1,
            |f| tone(Wave::Sawtooth, 0.25, 0.16, f),
            &[392.0, 349.23, 311.13, 261.63],
        ),
        FxEvent::Victory { .. } => arpeggio(
            0.09,
            |f| tone(Wave::Square, 0.26, 0.14, f),
            &[523.25, 659.25, 783.99, 1046.5, 783.99, 1046.5],
        ),
    }
}

const fn chord_for(lines: usize) -> &'static [f64] {
    match lines {
        1 => &[392.0, 523.25],
        2 => &[440.0, 659.25],
        3 => &[493.88, 659.25, 880.0],
        _ => &[523.25, 659.25, 783.99, 1046.5],
    }
}

pub fn countdown() -> Vec<Tone> {
    vec![tone(Wave::Square, 0.24, 0.1, 440.0)]
}

pub fn go() -> Vec<Tone> {
    vec![tone(Wave::Square, 0.24, 0.22, 880.0)]
}

const A4: f64 = 440.0;
const B4: f64 = 493.88;
const C5: f64 = 523.25;
const D5: f64 = 587.33;
const E5: f64 = 659.25;
const F5: f64 = 698.46;
const G5: f64 = 783.99;
const A5: f64 = 880.0;
const REST: f64 = 0.0;

const A2: f64 = 110.0;
const C3: f64 = 130.81;
const D3: f64 = 146.83;
const E3: f64 = 164.81;

const LEAD: &[(f64, f64)] = &[
    (E5, 1.0),
    (B4, 0.5),
    (C5, 0.5),
    (D5, 1.0),
    (C5, 0.5),
    (B4, 0.5),
    (A4, 1.0),
    (A4, 0.5),
    (C5, 0.5),
    (E5, 1.0),
    (D5, 0.5),
    (C5, 0.5),
    (B4, 1.5),
    (C5, 0.5),
    (D5, 1.0),
    (E5, 1.0),
    (C5, 1.0),
    (A4, 1.0),
    (A4, 2.0),
    (REST, 0.5),
    (D5, 1.0),
    (F5, 0.5),
    (A5, 1.0),
    (G5, 0.5),
    (F5, 0.5),
    (E5, 1.5),
    (C5, 0.5),
    (E5, 1.0),
    (D5, 0.5),
    (C5, 0.5),
    (B4, 1.0),
    (B4, 0.5),
    (C5, 0.5),
    (D5, 1.0),
    (E5, 1.0),
    (C5, 1.0),
    (A4, 1.0),
    (A4, 2.0),
];

const BASS: &[(f64, f64)] = &[
    (E3, 0.5), (E3 * 2.0, 0.5), (E3, 0.5), (E3 * 2.0, 0.5),
    (E3, 0.5), (E3 * 2.0, 0.5), (E3, 0.5), (E3 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5), (A2, 0.5), (A2 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5), (A2, 0.5), (A2 * 2.0, 0.5),
    (E3, 0.5), (E3 * 2.0, 0.5), (E3, 0.5), (E3 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5), (A2, 0.5), (A2 * 2.0, 0.5),
    (D3, 0.5), (D3 * 2.0, 0.5), (D3, 0.5), (D3 * 2.0, 0.5),
    (C3, 0.5), (C3 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5),
    (E3, 0.5), (E3 * 2.0, 0.5), (E3, 0.5), (E3 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5), (A2, 0.5), (A2 * 2.0, 0.5),
    (E3, 0.5), (E3 * 2.0, 0.5), (E3, 0.5), (E3 * 2.0, 0.5),
    (A2, 0.5), (A2 * 2.0, 0.5), (A2, 0.5), (A2 * 2.0, 0.5),
];

pub const KOROBEINIKI: &[Voice] = &[
    Voice {
        wave: Wave::Square,
        volume: 0.12,
        gate: 0.86,
        notes: LEAD,
    },
    Voice {
        wave: Wave::Triangle,
        volume: 0.16,
        gate: 0.78,
        notes: BASS,
    },
];
