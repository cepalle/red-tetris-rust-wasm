//! Deterministic randomness: Mulberry32 PRNG and the 7-bag piece sequence.
//!
//! Bit-for-bit compatible with Red Tetris V2 and V3.

use std::collections::VecDeque;

use crate::piece::Piece;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng(u32);

impl Rng {
    pub const fn from_seed(seed: u32) -> Self {
        Self(seed)
    }

    pub fn next_u32(&mut self) -> u32 {
        let state = self.0.wrapping_add(0x6d2b_79f5);
        self.0 = state;
        let t1 = (state ^ (state >> 15)).wrapping_mul(1 | state);
        let t2 = t1.wrapping_add((t1 ^ (t1 >> 7)).wrapping_mul(61 | t1)) ^ t1;
        t2 ^ (t2 >> 14)
    }

    /// A number in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next_u32() as f64) / 4_294_967_296.0
    }

    /// A whole number in `[0, n)`.
    pub fn below(&mut self, n: usize) -> usize {
        (self.unit() * (n as f64)).floor() as usize
    }

    /// One of each piece, in Fisher-Yates order.
    pub fn bag(&mut self) -> [Piece; 7] {
        let mut dealt = Piece::ALL;
        for i in (1..=6).rev() {
            let j = self.below(i + 1);
            dealt.swap(i, j);
        }
        dealt
    }
}

/// Endless piece sequence supporting both seeded 7-bag generation and preset
/// prefixes (for golden fixture replays).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceStream {
    buffer: VecDeque<Piece>,
    rng: Rng,
}

impl PieceStream {
    pub fn from_seed(seed: u32) -> Self {
        Self {
            buffer: VecDeque::new(),
            rng: Rng::from_seed(seed),
        }
    }

    pub fn from_preset(preset: impl IntoIterator<Item = Piece>, fallback_seed: u32) -> Self {
        Self {
            buffer: preset.into_iter().collect(),
            rng: Rng::from_seed(fallback_seed),
        }
    }

    pub fn next_piece(&mut self) -> Piece {
        if self.buffer.is_empty() {
            self.buffer.extend(self.rng.bag());
        }
        self.buffer
            .pop_front()
            .expect("bag always produces 7 pieces")
    }

    pub fn peek(&self, count: usize) -> Vec<Piece> {
        let mut out = Vec::with_capacity(count);
        for &piece in self.buffer.iter().take(count) {
            out.push(piece);
        }
        let mut rng = self.rng;
        while out.len() < count {
            for piece in rng.bag() {
                if out.len() == count {
                    break;
                }
                out.push(piece);
            }
        }
        out
    }
}
