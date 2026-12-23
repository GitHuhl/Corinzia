//! The drum kit: StruckKit, a physically modelled acoustic kit (its own
//! repository, a git dependency: every change to the model is made there).
//!
//! A drummer plays one kit: the hits of a channel go to one StruckKit,
//! whose heads, shells, cymbals, snare wires and hi-hat air are simulated
//! and which rings on after each hit as a real kit does (one drum's
//! strike sets the others ringing in sympathy). The channel's voices only
//! keep the hits' account; the sound is the kit's, rendered once per block
//! and calibrated like every other sound ([`crate::patches::trims`]).
//!
//! It renders a stereo close-mic mix (the track's own sound) and eight dry
//! mono sources, one per piece or group of pieces (kick, snare, rack
//! toms, floor tom, hi-hat, crashes, ride, percussion: StruckKit's
//! default grouping), which add up to the mix's middle. With a room
//! (the drum room), each source is heard from where its piece stands:
//! [`source_positions`].
//!
//! The kits are made when the plugin activates; nothing here allocates on
//! the audio thread.

use struckkit_dsp::kit::{Instrument, DEFAULT_SOURCES, MAX_SOURCES, PIECES, PIECE_INFO};

/// How many channels can play a drum kit at once. A third takes the kit
/// of the one played longest ago.
pub const KITS: usize = 2;

const _: () = assert!(MAX_SOURCES == crate::SOURCES);

/// Where each of a kit's sources sits (the middle of its pieces), in
/// metres from the kit's centre on the floor: `x` to the drummer's right,
/// `y` away from the drummer (towards the front of the kit), `z` up.
pub fn source_positions() -> [[f32; 3]; MAX_SOURCES] {
    let mut c = [[0.0f32; 3]; MAX_SOURCES];
    let mut n = [0usize; MAX_SOURCES];
    for (p, s) in DEFAULT_SOURCES.iter().enumerate().take(PIECES) {
        if let Some(s) = s {
            let s = *s as usize;
            for (c, x) in c[s].iter_mut().zip(PIECE_INFO[p].position) {
                *c += x;
            }
            n[s] += 1;
        }
    }
    for s in 0..MAX_SOURCES {
        let d = n[s].max(1) as f32;
        c[s] = c[s].map(|x| x / d);
    }
    c
}

pub struct Kit {
    pub inst: Box<Instrument>,
    /// The channel it plays (-1: none) and its sound.
    pub channel: i16,
    pub patch: usize,
    used: u64,
}

pub struct KitPool {
    pub kits: Vec<Kit>,
    left: Vec<f32>,
    right: Vec<f32>,
    /// Each source's block (`MAX_SOURCES` runs of the block's length).
    sources: Vec<f32>,
}

impl KitPool {
    pub fn new(sample_rate: f64, n: usize) -> KitPool {
        KitPool {
            kits: (0..n).map(|_| Kit { inst: Instrument::new(sample_rate as f32), channel: -1, patch: usize::MAX, used: 0 }).collect(),
            left: vec![0.0; 1024],
            right: vec![0.0; 1024],
            sources: vec![0.0; MAX_SOURCES * 1024],
        }
    }

    pub fn empty() -> KitPool {
        KitPool { kits: Vec::new(), left: Vec::new(), right: Vec::new(), sources: Vec::new() }
    }

    /// Room for blocks of `frames` (off the audio thread).
    pub fn reserve(&mut self, frames: usize) {
        self.left.resize(frames.max(self.left.len()), 0.0);
        self.right.resize(frames.max(self.right.len()), 0.0);
        self.sources.resize((MAX_SOURCES * frames).max(self.sources.len()), 0.0);
    }

    /// The kit playing `channel`, else a free one, else the one played
    /// longest ago (silenced first). None with no kits.
    pub fn bind(&mut self, channel: i16, patch: usize, clock: u64) -> Option<usize> {
        let i = self
            .kits
            .iter()
            .position(|k| k.channel == channel)
            .or_else(|| self.kits.iter().position(|k| k.channel < 0))
            .or_else(|| (0..self.kits.len()).min_by_key(|&i| self.kits[i].used))?;
        let k = &mut self.kits[i];
        if k.channel != channel {
            k.inst.cc(120, 1.0);
            k.inst.all_notes_off();
        }
        k.channel = channel;
        k.patch = patch;
        k.used = clock;
        Some(i)
    }

    /// The kit `i`, if it still plays `channel`.
    pub fn of(&mut self, i: usize, channel: i16) -> Option<&mut Instrument> {
        self.kits.get_mut(i).filter(|k| k.channel == channel).map(|k| &mut *k.inst)
    }

    /// The kit playing `channel`, if one does.
    pub fn on(&mut self, channel: i16) -> Option<&mut Instrument> {
        self.kits.iter_mut().find(|k| k.channel == channel).map(|k| &mut *k.inst)
    }

    /// Everything silenced, every kit free.
    pub fn reset(&mut self) {
        for k in self.kits.iter_mut() {
            k.inst.cc(120, 1.0);
            k.inst.all_notes_off();
            k.channel = -1;
        }
    }

    /// Renders every kit in use: its mix's middle, times its channel's
    /// gain (`gain(channel, patch)`), added to `mid`, its side to `side`;
    /// with `sources` (else empty), each source added to its own.
    pub fn render(&mut self, mid: &mut [f32], side: &mut [f32], sources: &mut [&mut [f32]], gain: impl Fn(i16, usize) -> f32) {
        let n = mid.len();
        if self.left.len() < n || self.sources.len() < MAX_SOURCES * n {
            // (Only if the host's block is larger than it said.)
            self.reserve(n);
        }
        for k in self.kits.iter_mut().filter(|k| k.channel >= 0) {
            let g = gain(k.channel, k.patch);
            let (l, r) = (&mut self.left[..n], &mut self.right[..n]);
            let mut it = self.sources[..MAX_SOURCES * n].chunks_exact_mut(n);
            let mut src: [&mut [f32]; MAX_SOURCES] = std::array::from_fn(|_| it.next().unwrap());
            k.inst.render(&[], l, r, if sources.is_empty() { &mut [] } else { &mut src });
            for (((m, s), a), b) in mid.iter_mut().zip(side.iter_mut()).zip(l.iter()).zip(r.iter()) {
                *m += 0.5 * (a + b) * g;
                *s += 0.5 * (a - b) * g;
            }
            for (out, x) in sources.iter_mut().zip(src.iter()) {
                for (o, x) in out.iter_mut().zip(x.iter()) {
                    *o += x * g;
                }
            }
        }
    }
}

/// A hit's velocity (0..1) as StruckKit takes it (16 bits).
pub fn velocity(v: f32) -> u16 {
    ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).max(1)
}

/// One hit on a fresh kit, its mix's middle, for the calibration.
pub fn render_note(sample_rate: f64, key: i16, velocity_01: f32, out: &mut [f32]) {
    let mut inst = Instrument::new(sample_rate as f32);
    inst.note_on16(key.clamp(0, 127) as u8, velocity(velocity_01));
    let mut l = vec![0.0f32; out.len()];
    let mut r = vec![0.0f32; out.len()];
    for ((o, l), r) in out.chunks_mut(512).zip(l.chunks_mut(512)).zip(r.chunks_mut(512)) {
        inst.process(l, r);
        for ((o, a), b) in o.iter_mut().zip(l.iter()).zip(r.iter()) {
            *o = 0.5 * (a + b);
        }
    }
}

/// A sound's hit as the plugin plays it (calibrated), for the tests.
pub fn play(patch: usize, sample_rate: f64, key: i16, velocity_01: f32, _hold: usize, out: &mut [f32]) -> bool {
    if crate::patches::PATCHES[patch].model != crate::patches::Model::Kit {
        return false;
    }
    render_note(sample_rate, key, velocity_01, out);
    let t = crate::patches::trims()[patch];
    out.iter_mut().for_each(|x| *x *= t);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patches::{trims, KIT};

    #[test]
    fn the_kit_sounds_and_is_calibrated() {
        for key in [36, 38, 42, 49] {
            let mut buf = vec![0.0f32; 9600];
            render_note(48000.0, key, 0.62, &mut buf);
            let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 1e-4 && peak.is_finite(), "key {key}: peak {peak}");
        }
        let t = trims()[KIT];
        assert!(t.is_finite() && t > 0.0 && t != 1.0, "trim {t}");
    }

    #[test]
    fn the_sources_add_up_to_the_middle_and_sit_around_the_kit() {
        let mut pool = KitPool::new(48000.0, 1);
        let k = pool.bind(9, KIT, 1).unwrap();
        pool.of(k, 9).unwrap().note_on16(38, velocity(0.8));
        let n = 512;
        let (mut mid, mut side) = (vec![0.0; n], vec![0.0; n]);
        let mut bufs = vec![vec![0.0f32; n]; MAX_SOURCES];
        let mut srcs: Vec<&mut [f32]> = bufs.iter_mut().map(|b| b.as_mut_slice()).collect();
        pool.render(&mut mid, &mut side, &mut srcs, |_, _| 1.0);
        let sum: Vec<f32> = (0..n).map(|f| bufs.iter().map(|b| b[f]).sum()).collect();
        let err = mid.iter().zip(&sum).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        let peak = mid.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.0 && err <= 1e-4 * peak.max(1e-3), "err {err} peak {peak}");
        // The snare's source the loudest.
        let rms = |b: &[f32]| b.iter().map(|x| x * x).sum::<f32>();
        assert!((0..MAX_SOURCES).all(|s| s == 1 || rms(&bufs[s]) <= rms(&bufs[1])));
        let at = source_positions();
        assert!(at.iter().all(|p| p.iter().all(|x| x.abs() < 1.5)) && at[0] != at[1]);
    }

    #[test]
    fn a_channel_keeps_its_kit_and_the_third_takes_the_oldest() {
        let mut pool = KitPool::new(48000.0, KITS);
        assert_eq!(pool.bind(9, KIT, 1), Some(0));
        assert_eq!(pool.bind(10, KIT, 2), Some(1));
        assert_eq!(pool.bind(9, KIT, 3), Some(0));
        assert_eq!(pool.bind(11, KIT, 4), Some(1));
        assert!(pool.of(1, 10).is_none() && pool.of(1, 11).is_some());
    }
}
