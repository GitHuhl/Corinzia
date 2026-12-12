//! The electric bass: GatorBass, a physically modelled bass (its own
//! repository, a git dependency: every change to the model is made there).
//!
//! A bassist plays one instrument: the notes of a channel go to one
//! GatorBass, which puts each on a string and fret as a player would and
//! lets it ring there as a real string does. The channel's voices only keep
//! the notes' account (their ids, when each has ended); the sound is the instrument's, rendered once per block
//! and calibrated like every other sound ([`crate::patches::trims`]).
//!
//! The instruments are made when the plugin activates (each about 1 MB);
//! nothing here allocates on the audio thread.

use gatorbass_dsp::Instrument;

/// How many channels can play an electric bass at once. A fifth takes the
/// instrument of the one played longest ago.
pub const BASSES: usize = 4;

/// How a sound sets GatorBass up: the playing style.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Style {
    Finger,
    Pick,
    Slap,
    Fretless,
}

/// A GatorBass parameter (by its stable key) set for a style.
fn configure(inst: &mut Instrument, style: Style) {
    let p = &mut inst.p;
    // The defaults (a four-string, fingered, round-wound) with what a part
    // in a score needs: notes below the bass's range are notes, not
    // keyswitches, and every note of a chord sounds (Poly: each on its
    // own string, placed as a player would).
    p.set_key("ks_on", 0.0);
    p.set_key("play_mode", 0.0);
    match style {
        Style::Finger => {}
        Style::Pick => {
            p.set_key("exciter", 1.0);
            p.set_key("exc_hardness", 75.0);
        }
        Style::Slap => {
            p.set_key("exciter", 5.0);
            p.set_key("pickup_pos", 8.0);
            p.set_key("preamp", 1.0);
            p.set_key("eq_bass", 4.0);
            p.set_key("eq_mid", -5.0);
            p.set_key("eq_treble", 5.0);
        }
        Style::Fretless => {
            // Flatwounds, the slide between joined notes.
            p.set_key("string_type", 2.0);
            p.set_key("legato_mode", 1.0);
        }
    }
}

pub struct Bass {
    pub inst: Box<Instrument>,
    /// The channel it plays (-1: none) and its sound.
    pub channel: i16,
    pub patch: usize,
    used: u64,
}

pub struct BassPool {
    pub basses: Vec<Bass>,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl BassPool {
    pub fn new(sample_rate: f64, n: usize) -> BassPool {
        BassPool {
            basses: (0..n).map(|_| Bass { inst: Instrument::new(sample_rate as f32), channel: -1, patch: usize::MAX, used: 0 }).collect(),
            left: vec![0.0; 1024],
            right: vec![0.0; 1024],
        }
    }

    pub fn empty() -> BassPool {
        BassPool { basses: Vec::new(), left: Vec::new(), right: Vec::new() }
    }

    /// The instrument playing `channel`'s `patch`, else a free one, else
    /// the one played longest ago (silenced first). None with no
    /// instruments.
    pub fn bind(&mut self, channel: i16, patch: usize, style: Style, clock: u64) -> Option<usize> {
        let i = self
            .basses
            .iter()
            .position(|b| b.channel == channel)
            .or_else(|| self.basses.iter().position(|b| b.channel < 0))
            .or_else(|| (0..self.basses.len()).min_by_key(|&i| self.basses[i].used))?;
        let b = &mut self.basses[i];
        if b.channel != channel || b.patch != patch {
            let sr = b.inst.sr;
            b.inst.set_sample_rate(sr);
            b.inst.all_notes_off();
            b.inst.p = Default::default();
            configure(&mut b.inst, style);
        }
        b.channel = channel;
        b.patch = patch;
        b.used = clock;
        Some(i)
    }

    /// The instrument `i`, if it still plays `channel`.
    pub fn of(&mut self, i: usize, channel: i16) -> Option<&mut Instrument> {
        self.basses.get_mut(i).filter(|b| b.channel == channel).map(|b| &mut *b.inst)
    }

    /// Everything silenced, every instrument free.
    pub fn reset(&mut self) {
        for b in self.basses.iter_mut() {
            b.inst.cc(120, 1.0);
            b.inst.all_notes_off();
            b.channel = -1;
        }
    }
}

/// A note's velocity (0..1) as GatorBass takes it.
pub fn velocity(v: f32) -> i32 {
    ((v.clamp(0.0, 1.0) * 127.0).round() as i32).max(1)
}

/// One note on a fresh instrument, mono, for the calibration.
pub fn render_note(style: Style, sample_rate: f64, key: i16, velocity_01: f32, out: &mut [f32]) {
    render_held(style, sample_rate, key, velocity_01, usize::MAX, out)
}

/// One note on a fresh instrument, mono, let go after `hold` samples.
pub fn render_held(style: Style, sample_rate: f64, key: i16, velocity_01: f32, hold: usize, out: &mut [f32]) {
    let mut inst = Instrument::new(sample_rate as f32);
    configure(&mut inst, style);
    inst.note_on(key as i32, velocity(velocity_01));
    let mut l = vec![0.0f32; out.len()];
    let mut r = vec![0.0f32; out.len()];
    let split = hold.min(out.len());
    inst.process(&mut l[..split], &mut r[..split]);
    inst.note_off(key as i32);
    inst.process(&mut l[split..], &mut r[split..]);
    for ((o, a), b) in out.iter_mut().zip(&l).zip(&r) {
        *o = 0.5 * (a + b);
    }
}

/// A sound's note as the plugin plays it (calibrated), for the tests.
pub fn play(patch: usize, sample_rate: f64, key: i16, velocity_01: f32, hold: usize, out: &mut [f32]) -> bool {
    let crate::patches::Model::ElectricBass(style) = crate::patches::PATCHES[patch].model else { return false };
    render_held(style, sample_rate, key, velocity_01, hold, out);
    let t = crate::patches::trims()[patch];
    out.iter_mut().for_each(|x| *x *= t);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patches::{patch_for, trims, Model, PATCHES};

    #[test]
    fn electric_basses_are_gatorbass() {
        for (program, style) in [(33, Style::Finger), (34, Style::Pick), (35, Style::Fretless), (36, Style::Slap), (37, Style::Slap)] {
            assert_eq!(PATCHES[patch_for(program, 0)].model, Model::ElectricBass(style), "program {program}");
        }
    }

    #[test]
    fn every_style_sounds_and_is_calibrated() {
        let t = trims();
        for (i, p) in PATCHES.iter().enumerate() {
            let Model::ElectricBass(style) = p.model else { continue };
            let mut buf = vec![0.0f32; 4800];
            render_note(style, 48000.0, 40, 0.62, &mut buf);
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 1e-3 && peak.is_finite(), "{}: peak {peak}", p.name);
            assert!(t[i].is_finite() && t[i] > 0.0 && t[i] != 1.0, "{}: trim {}", p.name, t[i]);
        }
    }

    #[test]
    fn a_channel_keeps_its_bass_and_the_fifth_takes_the_oldest() {
        let mut pool = BassPool::new(48000.0, BASSES);
        for ch in 0..BASSES as i16 {
            assert_eq!(pool.bind(ch, 47, Style::Finger, ch as u64 + 1), Some(ch as usize));
        }
        assert_eq!(pool.bind(2, 47, Style::Finger, 10), Some(2));
        assert_eq!(pool.bind(9, 49, Style::Slap, 11), Some(0));
        assert!(pool.of(0, 0).is_none() && pool.of(0, 9).is_some());
    }
}
