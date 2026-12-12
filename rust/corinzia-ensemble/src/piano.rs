//! The piano: the physical piano engine of unsampled-piano (`piano-core`,
//! by Mathieu Grenet, GPL-3.0-or-later; a git dependency, pinned to a
//! commit: every change to the model is made there).
//!
//! It is a whole instrument, not a note generator: strings struck by
//! hammers, dampers, a soundboard and frame that every string shares
//! (sympathetic resonance, the sustain pedal's halo). So a pianist plays
//! one engine: the notes and pedals of a channel go to that channel's
//! engine, as with the electric bass ([`crate::bass`]). The channel's
//! voices only keep the notes' account; the sound is the engine's.
//!
//! The pedals come from the score, as a player reads it (the sustain
//! pedal's lines, see `corinzia-audio`'s snapshot): controllers 64, 66
//! and 67 reach the engine as they are. The engine's own room is off:
//! the piano sounds in Corinzia's room like every other instrument.
//!
//! The instrument (strings, board, ≈ 0.5 s to build) is built once on
//! first use from the main thread and shared by the engines; nothing here
//! allocates on the audio thread.

use piano_core::{Engine, EngineConfig, Event, Quality, TimedEvent};
use std::sync::{Arc, OnceLock};

/// How many channels can play a piano at once. A third takes the engine of
/// the one played longest ago.
pub const PIANOS: usize = 2;

/// The engine's largest block: longer blocks are rendered in pieces.
const BLOCK: usize = 128;

/// How long a damped string takes to fall silent (s), and the strings
/// above the dampers' last key ring for (they have no damper).
const DAMPING: f64 = 0.5;
const UNDAMPED: f64 = 4.0;
const FIRST_UNDAMPED: i16 = 89;

/// Events a block can carry to an engine (more wait for the next block).
const QUEUE: usize = 256;

/// The engine's set-up: the default concert grand, its room left to
/// Corinzia's. `Balanced` keeps sympathetic strings below 2 kHz and 96
/// voices: about a third less than `Full` in dense music, for an engine
/// that shares the audio thread with a whole orchestra.
fn config(sample_rate: f64) -> EngineConfig {
    let mut cfg = EngineConfig { sample_rate, max_block: BLOCK, quality: Quality::Balanced, ..Default::default() };
    cfg.model.room.enabled = false;
    cfg
}

/// The instrument, built once per sample rate (the usual one kept).
fn instrument(sample_rate: f64) -> Arc<piano_core::instrument::Instrument> {
    static AT_48K: OnceLock<Arc<piano_core::instrument::Instrument>> = OnceLock::new();
    let cfg = config(sample_rate);
    let build = || Arc::new(cfg.quality.instrument(&cfg.model, sample_rate));
    if sample_rate == 48000.0 { AT_48K.get_or_init(build).clone() } else { build() }
}

pub struct Piano {
    pub engine: Box<Engine>,
    /// The channel it plays (-1: none).
    pub channel: i16,
    pub patch: usize,
    used: u64,
    queue: Vec<TimedEvent>,
    held: [bool; 128],
    /// Samples since each key was let go with the sustain pedal up (its
    /// damper on the string).
    damped: [u32; 128],
    sustain: bool,
}

impl Piano {
    fn send(&mut self, event: Event) {
        if self.queue.len() < QUEUE {
            self.queue.push(TimedEvent { frame: 0, event });
        }
    }

    pub fn note_on(&mut self, key: i16, velocity: f32) {
        if (0..128).contains(&key) {
            self.held[key as usize] = true;
            self.damped[key as usize] = 0;
            self.send(Event::NoteOn { note: key as u8, velocity: velocity_of(velocity) });
        }
    }

    pub fn note_off(&mut self, key: i16) {
        if (0..128).contains(&key) {
            self.held[key as usize] = false;
            self.send(Event::NoteOff { note: key as u8, velocity: 64 });
        }
    }

    /// A pedal (64 sustain, 66 sostenuto, 67 soft); other controllers
    /// mean nothing to a piano.
    pub fn pedal(&mut self, cc: u8, value: u8) {
        if cc == 64 {
            self.sustain = value >= 64;
        }
        if piano_core::PEDAL_CCS.contains(&cc) {
            self.send(Event::Control { cc, value });
        }
    }

    pub fn all_notes_off(&mut self) {
        self.held = [false; 128];
        self.send(Event::AllNotesOff);
    }

    /// Whether `key` still sounds: held, the sustain pedal down, or its
    /// damper on the string for less than [`DAMPING`] (or, above the
    /// dampers, [`UNDAMPED`]); and the engine not yet silent.
    pub fn key_sounding(&self, key: i16) -> bool {
        if !(0..128).contains(&key) || self.engine.sounding_voices() == 0 && !self.held[key as usize] {
            return false;
        }
        let limit = if key >= FIRST_UNDAMPED { UNDAMPED } else { DAMPING };
        self.held[key as usize] || self.sustain || (self.damped[key as usize] as f64) < limit * self.engine.config().sample_rate
    }

    /// Counts the time each key has been damped, over `n` samples.
    fn tick(&mut self, n: usize) {
        if self.sustain {
            return;
        }
        for (d, &h) in self.damped.iter_mut().zip(&self.held) {
            if !h {
                *d = d.saturating_add(n as u32);
            }
        }
    }
}

pub struct PianoPool {
    pub pianos: Vec<Piano>,
    sample_rate: f64,
    left: Vec<f32>,
    right: Vec<f32>,
}

impl PianoPool {
    /// No engines yet: they are built by [`PianoPool::prepare`].
    pub fn new(sample_rate: f64) -> PianoPool {
        PianoPool { pianos: Vec::new(), sample_rate, left: vec![0.0; BLOCK], right: vec![0.0; BLOCK] }
    }

    pub fn empty() -> PianoPool {
        PianoPool::new(48000.0)
    }

    /// Builds the engines (main thread: ≈ 0.5 s the first time).
    pub fn prepare(&mut self, n: usize) {
        if self.pianos.len() >= n {
            return;
        }
        let inst = instrument(self.sample_rate);
        let cfg = config(self.sample_rate);
        while self.pianos.len() < n {
            self.pianos.push(Piano { engine: Box::new(Engine::with_instrument(cfg, inst.clone())), channel: -1, patch: usize::MAX, used: 0, queue: Vec::with_capacity(QUEUE), held: [false; 128], damped: [u32::MAX; 128], sustain: false });
        }
    }

    /// The engine playing `channel`, else a free one, else the one played
    /// longest ago (silenced first). None with no engines.
    pub fn bind(&mut self, channel: i16, patch: usize, clock: u64) -> Option<usize> {
        let i = self
            .pianos
            .iter()
            .position(|p| p.channel == channel)
            .or_else(|| self.pianos.iter().position(|p| p.channel < 0))
            .or_else(|| (0..self.pianos.len()).min_by_key(|&i| self.pianos[i].used))?;
        let p = &mut self.pianos[i];
        if p.channel != channel {
            p.queue.clear();
            p.all_notes_off();
            for cc in piano_core::PEDAL_CCS {
                p.pedal(cc, 0);
            }
        }
        p.channel = channel;
        p.patch = patch;
        p.used = clock;
        Some(i)
    }

    /// The engine `i`, if it still plays `channel`.
    pub fn of(&mut self, i: usize, channel: i16) -> Option<&mut Piano> {
        self.pianos.get_mut(i).filter(|p| p.channel == channel)
    }

    /// The engine playing `channel`, if any.
    pub fn on(&mut self, channel: i16) -> Option<&mut Piano> {
        self.pianos.iter_mut().find(|p| p.channel == channel)
    }

    /// Everything silenced, every engine free.
    pub fn reset(&mut self) {
        for p in self.pianos.iter_mut() {
            p.queue.clear();
            p.all_notes_off();
            for cc in piano_core::PEDAL_CCS {
                p.pedal(cc, 0);
            }
            p.channel = -1;
        }
    }

    /// Adds every engine in use to `out` (mono, as the other sounds), each
    /// by `gain(channel, patch)`.
    pub fn render(&mut self, out: &mut [f32], mut gain: impl FnMut(i16, usize) -> f32) {
        let (left, right) = (&mut self.left, &mut self.right);
        for p in self.pianos.iter_mut().filter(|p| p.channel >= 0) {
            let g = 0.5 * gain(p.channel, p.patch);
            let mut first = true;
            for chunk in out.chunks_mut(BLOCK) {
                let n = chunk.len();
                let events: &[TimedEvent] = if first { &p.queue } else { &[] };
                p.engine.process_stereo(events, &mut left[..n], &mut right[..n]);
                first = false;
                for ((o, a), b) in chunk.iter_mut().zip(left.iter()).zip(right.iter()) {
                    *o += (a + b) * g;
                }
            }
            p.queue.clear();
            p.tick(out.len());
        }
    }
}

/// A note's velocity (0..1) as MIDI has it.
pub fn velocity_of(v: f32) -> u8 {
    ((v.clamp(0.0, 1.0) * 127.0).round() as u8).max(1)
}

/// One note on a fresh engine, mono, for the calibration.
pub fn render_note(sample_rate: f64, key: i16, velocity_01: f32, out: &mut [f32]) {
    render_held(sample_rate, key, velocity_01, usize::MAX, out)
}

/// One note on a fresh engine, mono, let go after `hold` samples.
pub fn render_held(sample_rate: f64, key: i16, velocity_01: f32, hold: usize, out: &mut [f32]) {
    let mut pool = PianoPool::new(sample_rate);
    pool.prepare(1);
    pool.bind(0, 0, 0);
    pool.pianos[0].note_on(key, velocity_01);
    out.fill(0.0);
    let split = hold.min(out.len());
    pool.render(&mut out[..split], |_, _| 1.0);
    pool.pianos[0].note_off(key);
    pool.render(&mut out[split..], |_, _| 1.0);
}

/// A sound's note as the plugin plays it (calibrated), for the tests.
pub fn play(patch: usize, sample_rate: f64, key: i16, velocity_01: f32, hold: usize, out: &mut [f32]) -> bool {
    if crate::patches::PATCHES[patch].model != crate::patches::Model::Piano {
        return false;
    }
    render_held(sample_rate, key, velocity_01, hold, out);
    let t = crate::patches::trims()[patch];
    out.iter_mut().for_each(|x| *x *= t);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pedalled_chord_renders_in_real_time() {
        let mut pool = PianoPool::new(48000.0);
        pool.prepare(1);
        pool.bind(0, 0, 0);
        let p = &mut pool.pianos[0];
        p.pedal(64, 127);
        for key in [36, 48, 55, 60, 64, 67, 72, 76, 79, 84] {
            p.note_on(key, 0.7);
        }
        let mut out = vec![0.0f32; 512];
        let t = std::time::Instant::now();
        for _ in 0..(2 * 48000 / 512) {
            pool.render(&mut out, |_, _| 1.0);
        }
        let s = t.elapsed().as_secs_f64();
        eprintln!("2 s of a pedalled ten-note chord in {s:.2} s");
        assert!(out.iter().all(|x| x.is_finite()));
        assert!(s < 2.0, "{s} s");
    }
}
