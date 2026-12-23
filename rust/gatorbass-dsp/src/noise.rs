//! Playing noises beside the strings themselves: fret squeak (a fingertip crossing the winding of
//! a wound string while sliding or shifting position), the soft thump of a fretting finger lifting
//! off, and the thud of a ringing string being stopped. Synthesized, mixed after the strings.
//!
//! Squeak: a wound string's outer winding is a row of ridges (~35 per fret on a bass string); a
//! fingertip sliding over them plucks them one after another, so the squeak is a train of tiny
//! noise clicks at (frets per second x 35), band-passed where real string squeak lives (2-5 kHz).

pub const NOISE_EVENTS: usize = 8;
const WINDINGS_PER_FRET: f32 = 35.0;
const PI_F: f32 = 3.14159265;

#[derive(Clone, Copy, Default)]
struct Event {
    ty: i32, // 0 free, 1 squeak burst, 2 release thump, 3 stop thud
    t: i32,
    len: i32,
    amp: f32,
    rate: f32,
    phase: f32,
    z: [f32; 4],
}

#[derive(Clone, Copy, Default)]
pub struct Noise {
    sr: f32,
    rng: u32,
    ev: [Event; NOISE_EVENTS],
    slide_phase: [f32; 6],
    slide_z: [[f32; 4]; 6],
}

#[inline]
fn rnd(s: &mut u32) -> f32 {
    *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    (*s >> 8) as f32 * (1.0 / 8388608.0) - 1.0
}

/// State-variable band-pass on z[0], z[1]; f in Hz.
#[inline]
fn svf_bp(z: &mut [f32], x: f32, f: f32, q: f32, sr: f32) -> f32 {
    let g = (PI_F * f.min(0.45 * sr) / sr).tan();
    let k = 1.0 / q;
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    let v1 = a1 * z[0] + a2 * (x - z[1]);
    let v2 = z[1] + g * v1;
    z[0] = 2.0 * v1 - z[0];
    z[1] = 2.0 * v2 - z[1];
    v1
}

#[inline]
fn onepole_lp(z: &mut f32, x: f32, f: f32, sr: f32) -> f32 {
    let k = 1.0 - (-2.0 * PI_F * f / sr).exp();
    *z += k * (x - *z);
    *z
}

/// A train of clicks at `rate` Hz shaped from noise: the zip of the winding.
#[inline]
fn zip(rng: &mut u32, phase: &mut f32, rate: f32, sr: f32) -> f32 {
    *phase += rate / sr;
    if *phase >= 1.0 { *phase -= phase.floor(); }
    let c = 0.5 - 0.5 * (6.2831853f32 * *phase).cos();
    rnd(rng) * c * c * c
}

impl Noise {
    pub fn new(sample_rate: f32) -> Noise {
        Noise { sr: sample_rate, rng: 0x2545F491, ..Default::default() }
    }

    fn slot(&mut self) -> &mut Event {
        let mut best = 0;
        for i in 0..NOISE_EVENTS {
            if self.ev[i].ty == 0 { return &mut self.ev[i]; }
            if self.ev[i].t > self.ev[best].t { best = i; } // all busy: replace the oldest
        }
        &mut self.ev[best]
    }

    /// A short squeak: the hand shifting `frets` along a wound string (amp 0..1).
    pub fn squeak(&mut self, frets: f32, amp: f32) {
        if amp <= 0.0 || frets <= 0.0 { return; }
        let sr = self.sr;
        let e = self.slot();
        *e = Event::default();
        e.ty = 1;
        e.len = (0.07 * sr) as i32;
        e.amp = amp;
        e.rate = (frets / 0.07 * WINDINGS_PER_FRET * 0.5).min(1500.0);
    }

    /// A fretting finger lifting off (type 2) or a ringing string being stopped (type 3).
    pub fn thump(&mut self, ty: i32, amp: f32) {
        if amp <= 0.0 { return; }
        let sr = self.sr;
        let e = self.slot();
        *e = Event::default();
        e.ty = ty;
        e.amp = amp;
        e.len = ((if ty == 2 { 0.015 } else { 0.03 }) * sr) as i32;
    }

    /// One sample of string `str`'s slide squeak while it glides at `semis_per_sec`.
    pub fn slide(&mut self, str: i32, semis_per_sec: f32, amp: f32) -> f32 {
        if amp <= 0.0 || semis_per_sec < 0.5 || !(0..6).contains(&str) { return 0.0; }
        let i = str as usize;
        let sr = self.sr;
        let rate = (semis_per_sec * WINDINGS_PER_FRET).min(2000.0);
        let x = zip(&mut self.rng, &mut self.slide_phase[i], rate, sr);
        let z = &mut self.slide_z[i];
        let y = svf_bp(&mut z[0..2], x, 2800.0, 1.5, sr) + 0.5 * svf_bp(&mut z[2..4], x, 5000.0, 2.0, sr);
        y * amp * (semis_per_sec / 15.0).min(1.0) * 0.05
    }

    /// Adds every event in flight to out_l/out_r.
    pub fn process(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let sr = self.sr;
        for i in 0..NOISE_EVENTS {
            let e = &mut self.ev[i];
            if e.ty == 0 { continue; }
            let mut k = 0;
            while k < n && e.t < e.len {
                let ph = e.t as f32 / e.len as f32;
                let mut y;
                if e.ty == 1 {
                    let env = (PI_F * ph).sin();
                    let x = zip(&mut self.rng, &mut e.phase, e.rate * (0.6 + 0.8 * ph), sr);
                    let (za, zb) = e.z.split_at_mut(2);
                    y = (svf_bp(za, x, 2800.0, 1.5, sr) + 0.5 * svf_bp(zb, x, 5000.0, 2.0, sr)) * env * 0.05;
                } else if e.ty == 2 {
                    let env = (-6.0 * ph).exp();
                    let r = rnd(&mut self.rng);
                    y = onepole_lp(&mut e.z[0], r, 500.0, sr) * env * 0.08;
                    if e.t < (0.002 * sr) as i32 {
                        let r = rnd(&mut self.rng);
                        y += svf_bp(&mut e.z[1..3], r, 3000.0, 1.0, sr) * 0.02;
                    }
                } else {
                    let env = (-5.0 * ph).exp();
                    let r = rnd(&mut self.rng);
                    let (za, zb) = e.z.split_at_mut(1);
                    let inner = onepole_lp(&mut zb[0], r, 300.0, sr);
                    y = onepole_lp(&mut za[0], inner, 300.0, sr) * env * 0.12;
                }
                y *= e.amp;
                out_l[k] += y;
                out_r[k] += y;
                k += 1;
                e.t += 1;
            }
            if e.t >= e.len { e.ty = 0; }
        }
    }
}
