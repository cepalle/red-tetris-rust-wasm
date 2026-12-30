//! Particles, floating callouts, and screen shake counter.

use red_tetris_protocol::{ClearStyle, FxEvent};

const SPARK_COLORS: [&str; 6] = [
    "#67e8f9", "#fde047", "#f87171", "#c084fc", "#4ade80", "#ffffff",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub size: f64,
    pub color: &'static str,
    pub age: f64,
    pub lifetime: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Callout {
    pub id: u64,
    pub title: String,
    pub details: Vec<String>,
    pub color: &'static str,
    pub age: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub particles: Vec<Particle>,
    pub callouts: Vec<Callout>,
    pub shakes: u64,
    next_id: u64,
    rng_state: u32,
}

impl Effects {
    pub const fn init(seed: u32) -> Self {
        Self {
            particles: Vec::new(),
            callouts: Vec::new(),
            shakes: 0,
            next_id: 0,
            rng_state: seed,
        }
    }

    pub fn is_active(&self) -> bool {
        !self.particles.is_empty() || !self.callouts.is_empty()
    }

    pub fn advance(&mut self, milliseconds: f64) {
        let seconds = milliseconds / 1000.0;
        for p in &mut self.particles {
            p.x += p.dx * seconds;
            p.y += p.dy * seconds;
            p.dy += 13.0 * seconds;
            p.age += seconds;
        }
        self.particles.retain(|p| p.age < p.lifetime);

        for c in &mut self.callouts {
            c.age += seconds;
        }
        self.callouts.retain(|c| c.age < 1.15);
    }

    pub fn trigger(&mut self, rows: usize, shake: bool, events: &[FxEvent]) {
        let mut spawned = Vec::new();
        for fx in events {
            match fx {
                FxEvent::Clear { rows: cleared, .. } => {
                    for &row in cleared {
                        let y = row as f64 + 0.5;
                        for _ in 0..18 {
                            let x = self.range(0.0, 10.0);
                            let dx = self.range(-3.75, 3.75);
                            let dy = self.range(-7.5, -1.7);
                            let size = self.range(0.12, 0.26);
                            let color_idx = self.next_usize(SPARK_COLORS.len());
                            let lifetime = self.range(0.45, 0.8);
                            spawned.push(Particle {
                                x,
                                y,
                                dx,
                                dy,
                                size,
                                color: SPARK_COLORS[color_idx],
                                age: 0.0,
                                lifetime,
                            });
                        }
                    }
                }
                FxEvent::HardDrop => {
                    let y = rows as f64 * 0.75;
                    for _ in 0..6 {
                        spawned.push(Particle {
                            x: self.range(2.5, 7.5),
                            y,
                            dx: self.range(-1.5, 1.5),
                            dy: self.range(-2.5, -0.8),
                            size: 0.12,
                            color: "#cbd5e1",
                            age: 0.0,
                            lifetime: 0.28,
                        });
                    }
                }
                _ => {}
            }

            if let Some((color, title, details)) = callout_for(fx) {
                let id = self.next_id;
                self.next_id += 1;
                self.callouts.push(Callout {
                    id,
                    title,
                    details,
                    color,
                    age: 0.0,
                });
            }
        }

        spawned.extend(std::mem::take(&mut self.particles));
        self.particles = spawned;

        if shake && events.iter().any(is_heavy) {
            self.shakes += 1;
        }
    }

    fn next_u32(&mut self) -> u32 {
        let state = self.rng_state.wrapping_add(0x6d2b_79f5);
        self.rng_state = state;
        let t1 = (state ^ (state >> 15)).wrapping_mul(1 | state);
        let t2 = t1.wrapping_add((t1 ^ (t1 >> 7)).wrapping_mul(61 | t1)) ^ t1;
        t2 ^ (t2 >> 14)
    }

    fn unit(&mut self) -> f64 {
        (self.next_u32() as f64) / 4_294_967_296.0
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    fn next_usize(&mut self, max: usize) -> usize {
        (self.unit() * max as f64).floor() as usize
    }
}

const fn is_heavy(fx: &FxEvent) -> bool {
    match fx {
        FxEvent::HardDrop | FxEvent::Garbage { .. } => true,
        FxEvent::Clear { style, .. } => !matches!(style, ClearStyle::Plain),
        _ => false,
    }
}

fn callout_for(fx: &FxEvent) -> Option<(&'static str, String, Vec<String>)> {
    match fx {
        FxEvent::Clear {
            label,
            style,
            combo,
            back_to_back,
            attack,
            ..
        } => {
            let mut details = Vec::new();
            if *back_to_back {
                details.push("BACK-TO-BACK".into());
            }
            if *combo > 0 {
                details.push(format!("COMBO x{combo}"));
            }
            if *attack > 0 {
                details.push(format!("+{attack} GARBAGE"));
            }
            Some((clear_color(*style), label.clone(), details))
        }
        FxEvent::HardDrop => None,
        FxEvent::Garbage { lines } => Some(("#f87171", format!("+{lines} GARBAGE"), Vec::new())),
        FxEvent::LevelUp { level } => Some(("#4ade80", format!("LEVEL {level}"), Vec::new())),
        FxEvent::Knockout { label } | FxEvent::Victory { label } => {
            Some(("#f8fafc", label.clone(), Vec::new()))
        }
    }
}

const fn clear_color(style: ClearStyle) -> &'static str {
    match style {
        ClearStyle::Plain => "#f8fafc",
        ClearStyle::Tetris => "#22d3ee",
        ClearStyle::Spin => "#c084fc",
        ClearStyle::Perfect => "#fde047",
    }
}
