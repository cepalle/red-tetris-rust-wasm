//! Pure-Rust Web Audio API synthesizer and lookahead Korobeiniki conductor.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{AudioContext, AudioContextState, OscillatorType, Window};

use crate::model::Tempo;
use crate::sound::{Tone, Wave, KOROBEINIKI};

const LOOKAHEAD_SECS: f64 = 0.22;

struct MusicState {
    tempo: Tempo,
    heads: Vec<(usize, f64)>,
}

pub struct AudioEngine {
    ctx: Option<AudioContext>,
    music: Rc<RefCell<Option<MusicState>>>,
    interval_id: Option<i32>,
    _interval_cb: Option<Closure<dyn FnMut()>>,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            ctx: None,
            music: Rc::new(RefCell::new(None)),
            interval_id: None,
            _interval_cb: None,
        }
    }

    pub fn unlock(&mut self) -> Option<&AudioContext> {
        if self.ctx.is_none() {
            self.ctx = AudioContext::new().ok();
        }
        if let Some(ctx) = self.ctx.as_ref() {
            if ctx.state() == AudioContextState::Suspended {
                let _ = ctx.resume();
            }
        }
        self.ctx.as_ref()
    }

    pub fn play_tones(&mut self, tones: &[Tone]) {
        let Some(ctx) = self.unlock() else {
            return;
        };
        let now = ctx.current_time();
        for tone in tones {
            play_tone(ctx, tone, now + tone.delay);
        }
    }

    pub fn set_music(&mut self, window: &Window, next: Option<Tempo>) {
        match next {
            None => {
                if let Some(id) = self.interval_id.take() {
                    window.clear_interval_with_handle(id);
                }
                self._interval_cb = None;
                *self.music.borrow_mut() = None;
            }
            Some(tempo) => {
                if let Some(ref mut state) = *self.music.borrow_mut() {
                    state.tempo = tempo;
                    return;
                }
                let Some(ctx) = self.unlock().cloned() else {
                    return;
                };
                let start = ctx.current_time() + 0.06;
                let heads = KOROBEINIKI.iter().map(|_| (0usize, start)).collect();
                *self.music.borrow_mut() = Some(MusicState { tempo, heads });

                let music_ref = Rc::clone(&self.music);
                let cb = Closure::<dyn FnMut()>::new(move || {
                    schedule_notes(&ctx, &music_ref);
                });
                if let Ok(id) = window
                    .set_interval_with_callback_and_timeout_and_arguments_0(
                        cb.as_ref().unchecked_ref(),
                        60,
                    )
                {
                    self.interval_id = Some(id);
                    self._interval_cb = Some(cb);
                }
            }
        }
    }
}

fn schedule_notes(ctx: &AudioContext, music_ref: &Rc<RefCell<Option<MusicState>>>) {
    let mut guard = music_ref.borrow_mut();
    let Some(state) = guard.as_mut() else {
        return;
    };
    let now = ctx.current_time();
    for (voice, head) in KOROBEINIKI.iter().zip(state.heads.iter_mut()) {
        while head.1 < now + LOOKAHEAD_SECS {
            let (frequency, beats) = voice.notes[head.0];
            let length = beats * 60.0 / state.tempo.beats_per_minute;
            if frequency > 0.0 && head.1 >= now {
                let tone = Tone {
                    frequency,
                    glide_to: None,
                    wave: voice.wave,
                    volume: voice.volume * state.tempo.volume,
                    delay: 0.0,
                    duration: length * voice.gate,
                };
                play_tone(ctx, &tone, head.1);
            }
            head.1 += length;
            head.0 = (head.0 + 1) % voice.notes.len();
        }
    }
}

fn play_tone(ctx: &AudioContext, tone: &Tone, start: f64) {
    let Ok(osc) = ctx.create_oscillator() else {
        return;
    };
    let Ok(env) = ctx.create_gain() else {
        return;
    };
    osc.set_type(match tone.wave {
        Wave::Square => OscillatorType::Square,
        Wave::Triangle => OscillatorType::Triangle,
        Wave::Sawtooth => OscillatorType::Sawtooth,
    });
    let _ = osc.frequency().set_value_at_time(tone.frequency as f32, start);
    if let Some(target) = tone.glide_to {
        let _ = osc
            .frequency()
            .exponential_ramp_to_value_at_time(target.max(1.0) as f32, start + tone.duration);
    }

    let _ = env.gain().set_value_at_time(0.0001, start);
    let _ = env
        .gain()
        .linear_ramp_to_value_at_time(tone.volume.max(0.0001) as f32, start + 0.008);
    let _ = env
        .gain()
        .exponential_ramp_to_value_at_time(0.0001, start + tone.duration);

    let dest = ctx.destination();
    if osc.connect_with_audio_node(&env).is_err() {
        return;
    }
    if env.connect_with_audio_node(&dest).is_err() {
        return;
    }
    let _ = osc.start_with_when(start);
    let _ = osc.stop_with_when(start + tone.duration + 0.02);
}
