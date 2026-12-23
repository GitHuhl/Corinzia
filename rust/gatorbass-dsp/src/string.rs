//! The string model: a port of `src/engine/gb_string.c` (see that file for the full description).
//!
//! A digital waveguide string, one delay loop per transverse polarization (one round trip
//! nut -> bridge -> nut), with a fractional-delay read, stiffness allpasses and a per-note loss
//! filter at the bridge; physical exciters, magnetic pickups, a palm mute and fretted legato.
//!
//! Everything here runs on the audio thread without allocating. A [`GbString`] is about 100 KB
//! (its delay lines), so it lives in a `Box` made once by [`GbString::new`].
//!
//! The arithmetic follows the C code operation for operation (f32 throughout, same order), so
//! the two render the same samples.

use std::f32::consts::PI;

pub const EXC_PLUCK: i32 = 0;
pub const EXC_PICK: i32 = 1;
pub const EXC_HAMMER: i32 = 2;
pub const EXC_NOISE: i32 = 3;
pub const EXC_BOW: i32 = 4;
pub const EXC_SLAP: i32 = 5;
pub const EXC_POP: i32 = 6;
pub const EXC_COUNT: i32 = 7;

/// Pickup types: an ideal point sensor of displacement, a magnetic single coil, a humbucker
/// (two magnetic coils side by side, in series), a split coil (two half-width coils side by side
/// across the strings, offset along them: each string passes over one half).
pub const PICKUP_DISPLACEMENT: i32 = 0;
pub const PICKUP_SINGLE: i32 = 1;
pub const PICKUP_HUMBUCKER: i32 = 2;
pub const PICKUP_SPLIT: i32 = 3;
pub const PICKUP_COUNT: i32 = 4;

/// Split coil: how far each half sits from the pickup's middle, as a fraction of the open
/// string's length: the low strings' half toward the neck, the high strings' toward the bridge.
const SPLIT_OFFSET: f32 = 0.012;

/// Humbucker: distance between its two coils' pole rows (~19 mm on a 34" scale), as a fraction
/// of the open string's length.
const HB_SPACING: f32 = 0.022;
/// Humbucker: the two coils in series, against one single coil at the fundamental: hotter.
const HB_LEVEL: f32 = 1.4; // about +3 dB; more and a hard slap at default Volume clips

pub const STRTYPE_ROUND: i32 = 0;
pub const STRTYPE_HALF: i32 = 1;
pub const STRTYPE_FLAT: i32 = 2;
pub const STRTYPE_NYLON: i32 = 3;
pub const STRTYPE_COUNT: i32 = 4;

pub const LINE_LEN: usize = 8192; // power of two: lowest note ~12 Hz at 96 kHz
const LINE_MASK: i32 = (LINE_LEN - 1) as i32;
const DISP_STAGES: usize = 4;
const BODY_MODES: usize = 3;

const CTL_INTERVAL: i32 = 16;
const OUT_GAIN: f32 = 5.0; // calibrated so a default pluck sits near a plain Saw's level
const BODY_GAIN_ALL: f32 = 2.5;
const POL2_SHARE: f32 = 0.6; // second polarization's share of the excitation (pluck angle)

const BODY_FREQ: [f32; BODY_MODES] = [104.0, 203.0, 395.0];
const BODY_BW: [f32; BODY_MODES] = [14.0, 22.0, 45.0];
const BODY_GAIN: [f32; BODY_MODES] = [1.0, 0.7, 0.5];

/// The string's controls, in the units the GUI and parameter list show.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct StringParams {
    pub exciter: f32,        // EXC_*
    pub exc_hardness: f32,   // 0-100
    pub exc_bright: f32,     // 0-100
    pub exc_vel_bright: f32, // 0-100
    pub exc_noise: f32,      // 0-100
    pub bow_pressure: f32,   // 0-100
    pub bow_speed: f32,      // 0-100
    pub pluck_pos: f32,      // 1-50 % of the open string from the bridge
    pub pickup_pos: f32,     // 1-50
    pub pickup2_pos: f32,    // 1-50
    pub pickup_mix: f32,     // 0-100
    pub pickup_type: f32,    // PICKUP_*: 0 displacement, 1 single coil, 2 humbucker
    pub pickup_res: f32,     // 500-8000 Hz
    pub pickup_q: f32,       // 0-100
    pub decay: f32,          // 0.05-30 s at middle C
    pub damping: f32,        // 0-100
    pub decay_keytrack: f32, // 0-100
    pub release: f32,        // 0.01-10 s
    pub stiffness: f32,      // 0-100
    pub nonlinear: f32,      // 0-100
    pub harmonic_node: f32,  // 0 off, 2-9
    pub harmonic_amt: f32,   // 0-100
    pub buzz: f32,           // 0-100
    pub pol_detune: f32,     // 0-20 cents
    pub pol_coupling: f32,   // 0-100
    pub pol_width: f32,      // 0-100
    pub body: f32,           // 0-100
    pub body_size: f32,      // 0-100
    pub mute: f32,           // 0-100
    pub string_type: f32,    // STRTYPE_*
    pub string_age: f32,     // 0-100
    pub legato_amt: f32,     // 0-100
    pub pickup2_type: f32,   // the neck pickup's PICKUP_* + 1, or 0 = the same as the bridge pickup
    pub pickup_height: f32,  // 0-100: magnetic pickups' closeness to the string (output, growl)
}

const NPARAMS: usize = 34;

impl StringParams {
    pub const ZERO: StringParams = StringParams {
        exciter: 0.0, exc_hardness: 0.0, exc_bright: 0.0, exc_vel_bright: 0.0, exc_noise: 0.0,
        bow_pressure: 0.0, bow_speed: 0.0, pluck_pos: 0.0, pickup_pos: 0.0, pickup2_pos: 0.0,
        pickup_mix: 0.0, pickup_type: 0.0, pickup_res: 0.0, pickup_q: 0.0, decay: 0.0, damping: 0.0,
        decay_keytrack: 0.0, release: 0.0, stiffness: 0.0, nonlinear: 0.0, harmonic_node: 0.0,
        harmonic_amt: 0.0, buzz: 0.0, pol_detune: 0.0, pol_coupling: 0.0, pol_width: 0.0, body: 0.0,
        body_size: 0.0, mute: 0.0, string_type: 0.0, string_age: 0.0, legato_amt: 0.0,
        pickup2_type: 0.0, pickup_height: 0.0,
    };

    fn as_array(&self) -> [f32; NPARAMS] {
        [
            self.exciter, self.exc_hardness, self.exc_bright, self.exc_vel_bright, self.exc_noise,
            self.bow_pressure, self.bow_speed, self.pluck_pos, self.pickup_pos, self.pickup2_pos,
            self.pickup_mix, self.pickup_type, self.pickup_res, self.pickup_q, self.decay, self.damping,
            self.decay_keytrack, self.release, self.stiffness, self.nonlinear, self.harmonic_node,
            self.harmonic_amt, self.buzz, self.pol_detune, self.pol_coupling, self.pol_width, self.body,
            self.body_size, self.mute, self.string_type, self.string_age, self.legato_amt,
            self.pickup2_type, self.pickup_height,
        ]
    }

    /// Bit-for-bit equality (the C code compares with memcmp).
    pub fn same_bits(&self, o: &StringParams) -> bool {
        let (a, b) = (self.as_array(), o.as_array());
        a.iter().zip(b.iter()).all(|(x, y)| x.to_bits() == y.to_bits())
    }
}

impl Default for StringParams {
    fn default() -> Self {
        let mut sp = StringParams::ZERO;
        sp.exciter = EXC_PLUCK as f32;
        sp.exc_hardness = 55.0; sp.exc_bright = 55.0; sp.exc_vel_bright = 50.0; sp.exc_noise = 8.0;
        sp.bow_pressure = 50.0; sp.bow_speed = 50.0;
        sp.pluck_pos = 14.0;
        sp.pickup_type = PICKUP_HUMBUCKER as f32; sp.pickup_pos = 8.0; sp.pickup2_pos = 22.0; sp.pickup_mix = 50.0;
        sp.pickup_res = 3000.0; sp.pickup_q = 35.0;
        sp.decay = 9.0; sp.damping = 45.0; sp.decay_keytrack = 40.0; sp.release = 0.08;
        sp.stiffness = 25.0; sp.nonlinear = 20.0;
        sp.harmonic_node = 0.0; sp.harmonic_amt = 50.0; sp.buzz = 0.0;
        sp.pol_detune = 0.6; sp.pol_coupling = 4.0; sp.pol_width = 0.0;
        sp.body = 0.0; sp.body_size = 50.0;
        sp.mute = 0.0;
        sp.string_type = STRTYPE_ROUND as f32; sp.string_age = 0.0;
        sp.legato_amt = 50.0;
        sp.pickup2_type = 0.0; sp.pickup_height = 40.0;
        sp
    }
}

#[derive(Clone, Copy)]
struct Pol {
    line: [f32; LINE_LEN],
    d_cur: f32,
    d_target: f32,
    d_offset: f32,
    pitch_k: f32,
    ni: i32,
    disp_c: f32,
    disp_x1: [f32; DISP_STAGES],
    disp_y1: [f32; DISP_STAGES],
    loss_g: f32,
    loss_a: f32,
    loss_y1: f32,
}

impl Pol {
    const ZERO: Pol = Pol {
        line: [0.0; LINE_LEN], d_cur: 0.0, d_target: 0.0, d_offset: 0.0, pitch_k: 0.0, ni: 0,
        disp_c: 0.0, disp_x1: [0.0; DISP_STAGES], disp_y1: [0.0; DISP_STAGES],
        loss_g: 0.0, loss_a: 0.0, loss_y1: 0.0,
    };

    #[inline]
    fn read(&self, w: i32, age: f32) -> f32 {
        let mut age = age;
        if age < 0.0 { age = 0.0; }
        if age > (self.ni - 2) as f32 { age = (self.ni - 2) as f32; }
        let a0 = trunc_index(age);
        let fr = age - a0 as f32;
        let v0 = self.line[((w - 1 - a0) & LINE_MASK) as usize];
        let v1 = self.line[((w - 2 - a0) & LINE_MASK) as usize];
        v0 + fr * (v1 - v0)
    }
    #[inline]
    fn add(&mut self, w: i32, age: f32, v: f32) {
        let mut age = age;
        if age < 0.0 { age = 0.0; }
        if age > (self.ni - 2) as f32 { age = (self.ni - 2) as f32; }
        let a0 = trunc_index(age);
        let fr = age - a0 as f32;
        self.line[((w - 1 - a0) & LINE_MASK) as usize] += v * (1.0 - fr);
        self.line[((w - 2 - a0) & LINE_MASK) as usize] += v * fr;
    }
    /// Displacement at position x (0 nut .. 1 bridge).
    #[inline]
    fn disp(&self, w: i32, half: f32, x: f32) -> f32 {
        self.read(w, half * (1.0 + x)) - self.read(w, half * (1.0 - x))
    }
    /// Adds displacement d at position x (half to each travelling wave).
    #[inline]
    fn push(&mut self, w: i32, half: f32, x: f32, d: f32) {
        self.add(w, half * (1.0 + x), 0.5 * d);
        self.add(w, half * (1.0 - x), -0.5 * d);
    }
    #[inline]
    fn aperture(&self, w: i32, half: f32, x: f32) -> f32 {
        let ap = 0.02f32;
        0.25 * self.disp(w, half, x - ap) + 0.5 * self.disp(w, half, x) + 0.25 * self.disp(w, half, x + ap)
    }
    /// What a magnetic pickup of `kind` at x sees (before its field's nonlinearity). A humbucker
    /// sums its two coils at x -/+ `d` (half the spacing): partials whose wavelength along the
    /// string puts the coils in opposite phase cancel -- its darker, rounder voice. A split coil's
    /// half under this string sits at x + `d` (signed). Both are wound hotter than a single coil.
    #[inline]
    fn coils(&self, w: i32, half: f32, x: f32, kind: i32, d: f32) -> f32 {
        match kind {
            PICKUP_HUMBUCKER => 0.5 * HB_LEVEL * (self.aperture(w, half, fmaxf(x - d, 0.005)) + self.aperture(w, half, x + d)),
            PICKUP_SPLIT => HB_LEVEL * self.aperture(w, half, clampf(x + d, 0.005, 0.5)),
            _ => self.aperture(w, half, x),
        }
    }
    #[inline]
    fn damp_at(&mut self, w: i32, half: f32, x: f32, amt: f32) {
        let y = self.disp(w, half, x);
        self.push(w, half, x, -amt * y);
    }
    #[inline]
    fn buzz(&mut self, w: i32, half: f32, th: f32) {
        let xb = 0.04f32;
        let y = self.disp(w, half, xb);
        if y > th { self.push(w, half, xb, -0.9 * (y - th)); }
        else if y < -th { self.push(w, half, xb, -0.9 * (y + th)); }
    }

    /// The bridge: cubic Lagrange read at d_cur, dispersion allpasses, loss filter.
    #[inline]
    fn bridge(&mut self, w: i32) -> f32 {
        let dd = self.d_cur;
        let n = trunc_index(dd); // d_cur is clamped to [2, LINE_LEN - 8]
        let f = dd - n as f32;
        let xm1 = self.line[((w - (n - 1)) & LINE_MASK) as usize];
        let x0 = self.line[((w - n) & LINE_MASK) as usize];
        let x1 = self.line[((w - (n + 1)) & LINE_MASK) as usize];
        let x2 = self.line[((w - (n + 2)) & LINE_MASK) as usize];
        let mut y = -f * (f - 1.0) * (f - 2.0) * (1.0 / 6.0) * xm1 + (f + 1.0) * (f - 1.0) * (f - 2.0) * 0.5 * x0
            - (f + 1.0) * f * (f - 2.0) * 0.5 * x1 + (f + 1.0) * f * (f - 1.0) * (1.0 / 6.0) * x2;
        if self.disp_c != 0.0 {
            let c = self.disp_c;
            for st in 0..DISP_STAGES {
                let out = c * y + self.disp_x1[st] - c * self.disp_y1[st];
                self.disp_x1[st] = y;
                self.disp_y1[st] = out;
                y = out;
            }
        }
        // A tiny alternating offset (~-360 dBFS) keeps every recursive filter out of denormals.
        y = self.loss_g * (1.0 - self.loss_a) * y + self.loss_a * self.loss_y1 + if (w & 1) != 0 { 1e-18 } else { -1e-18 };
        self.loss_y1 = y;
        y
    }
}

// --- Both polarizations at once ---
// The pickups read both polarizations at the same positions every sample. The position math
// (clamping, splitting an age into a sample index and a fraction) is the expensive part of a
// read and is the same for both, so it is done once. The arithmetic per polarization is exactly
// that of Pol::read / disp / aperture / coils, so the results are bit-identical.

/// Displacement at the points `xs` along the string, on the first `n` polarizations, added up
/// with `weights`: one pickup's whole reading. The ages of all the reads are worked out
/// together (the compiler vectorizes it), then the line samples fetched; the arithmetic per
/// read and per point is exactly Pol::read and Pol::disp, so results are bit-identical.
#[inline(always)]
fn weighted_disp<const N: usize>(pol: &[Pol; 2], n: usize, w: i32, half: f32, xs: &[f32; N], weights: &[f32; N]) -> [f32; 2] {
    let mut out = [0.0f32; 2];
    for p in 0..n {
        let pp = &pol[p];
        let top = (pp.ni - 2) as f32;
        let mut a0 = [[0i32; N]; 2];
        let mut fr = [[0.0f32; N]; 2];
        for side in 0..2 {
            for i in 0..N {
                let age = half * if side == 0 { 1.0 + xs[i] } else { 1.0 - xs[i] };
                let age = if age < 0.0 { 0.0 } else { age };
                let age = if age > top { top } else { age };
                let a = trunc_index(age);
                a0[side][i] = a;
                fr[side][i] = age - a as f32;
            }
        }
        let mut acc = 0.0f32;
        for i in 0..N {
            let mut d = [0.0f32; 2];
            for side in 0..2 {
                let a = a0[side][i];
                let v0 = pp.line[((w - 1 - a) & LINE_MASK) as usize];
                let v1 = pp.line[((w - 2 - a) & LINE_MASK) as usize];
                d[side] = v0 + fr[side][i] * (v1 - v0);
            }
            let disp = d[0] - d[1];
            acc = if i == 0 { weights[0] * disp } else { acc + weights[i] * disp };
        }
        out[p] = acc;
    }
    out
}
#[inline(always)]
fn disp2(pol: &[Pol; 2], n: usize, w: i32, half: f32, x: f32) -> [f32; 2] {
    let mut o = [0.0f32; 2];
    for p in 0..n { o[p] = pol[p].disp(w, half, x); }
    o
}
/// Pol::coils on the first `n` polarizations.
#[inline(always)]
fn coils2(pol: &[Pol; 2], n: usize, w: i32, half: f32, x: f32, kind: i32, d: f32) -> [f32; 2] {
    let ap = 0.02f32;
    match kind {
        PICKUP_HUMBUCKER => {
            // 0.5 * HB_LEVEL * (aperture(x - d) + aperture(x + d)), each aperture 0.25/0.5/0.25.
            let (xa, xb) = (fmaxf(x - d, 0.005), x + d);
            let a = weighted_disp(pol, n, w, half, &[xa - ap, xa, xa + ap], &[0.25, 0.5, 0.25]);
            let b = weighted_disp(pol, n, w, half, &[xb - ap, xb, xb + ap], &[0.25, 0.5, 0.25]);
            [0.5 * HB_LEVEL * (a[0] + b[0]), 0.5 * HB_LEVEL * (a[1] + b[1])]
        }
        PICKUP_SPLIT => {
            let xc = clampf(x + d, 0.005, 0.5);
            let a = weighted_disp(pol, n, w, half, &[xc - ap, xc, xc + ap], &[0.25, 0.5, 0.25]);
            [HB_LEVEL * a[0], HB_LEVEL * a[1]]
        }
        _ => weighted_disp(pol, n, w, half, &[x - ap, x, x + ap], &[0.25, 0.5, 0.25]),
    }
}

/// Everything a string holds except its scratch buffer; cleared as a whole on a fresh note.
#[derive(Clone, Copy)]
struct State {
    sr: f32,
    k48: f32,
    sounding: bool,
    w: i32,
    pol: [Pol; 2],
    pol2_on: bool,
    half_len: f32,
    f0: f32,
    tension_mult: f32,
    rot_c: f32,
    rot_s: f32,
    cache_valid: bool,
    cache_f: f32,
    cache_rel: f32,
    cache_sp: StringParams,
    ctl_count: i32,
    rel_mix: f32,
    energy: f32,
    vel01: f32,
    exc_type: i32,
    exc_t: i32,
    exc_len: i32,
    exc_amp: f32,
    exc_lp: f32,
    exc_lp_a: f32,
    exc_env: f32,
    exc_decay: f32,
    hammer_pos: f32,
    hammer_vel: f32,
    hammer_m_inv: f32,
    hammer_k: f32,
    hammer_on: bool,
    bow_env: f32,
    rng: u32,
    body_b0: [f32; BODY_MODES],
    body_a1: [f32; BODY_MODES],
    body_a2: [f32; BODY_MODES],
    body_x1: [f32; BODY_MODES],
    body_x2: [f32; BODY_MODES],
    body_y1: [f32; BODY_MODES],
    body_y2: [f32; BODY_MODES],
    dc_x1: f32,
    dc_y1: f32,
    dc_x1b: f32,
    dc_y1b: f32,
    mute_cur: f32,
    tap_t: i32,
    tap_len: i32,
    tap_amp: f32,
    snap_env: f32,
    snap_decay: f32,
    choked: bool,
    len_frac: f32,
    gauge: f32,
    pk_prev: [[f32; 2]; 2],
    pk_on: [bool; 2],        // pickup k is magnetic (its resonance filter runs)
    pk_c: [[f32; 5]; 2],     // pickup k's resonance: b0 b1 b2 a1 a2
    pk_z: [[[f32; 4]; 2]; 2], // [pickup][mono, side][x1 x2 y1 y2]
    bend: f32,               // semitones the string is bent up (pitch bend, vibrato): its tension
    cache_bend: f32,
    silence: f32,
}

impl State {
    const ZERO: State = State {
        sr: 0.0, k48: 0.0, sounding: false, w: 0, pol: [Pol::ZERO; 2], pol2_on: false, half_len: 0.0,
        f0: 0.0, tension_mult: 0.0, rot_c: 0.0, rot_s: 0.0, cache_valid: false, cache_f: 0.0,
        cache_rel: 0.0, cache_sp: StringParams::ZERO, ctl_count: 0, rel_mix: 0.0, energy: 0.0,
        vel01: 0.0, exc_type: 0, exc_t: 0, exc_len: 0, exc_amp: 0.0, exc_lp: 0.0, exc_lp_a: 0.0,
        exc_env: 0.0, exc_decay: 0.0, hammer_pos: 0.0, hammer_vel: 0.0, hammer_m_inv: 0.0,
        hammer_k: 0.0, hammer_on: false, bow_env: 0.0, rng: 0, body_b0: [0.0; BODY_MODES],
        body_a1: [0.0; BODY_MODES], body_a2: [0.0; BODY_MODES], body_x1: [0.0; BODY_MODES],
        body_x2: [0.0; BODY_MODES], body_y1: [0.0; BODY_MODES], body_y2: [0.0; BODY_MODES],
        dc_x1: 0.0, dc_y1: 0.0, dc_x1b: 0.0, dc_y1b: 0.0, mute_cur: 0.0, tap_t: 0, tap_len: 0,
        tap_amp: 0.0, snap_env: 0.0, snap_decay: 0.0, choked: false, len_frac: 0.0, gauge: 0.0,
        pk_prev: [[0.0; 2]; 2], pk_on: [false; 2], pk_c: [[0.0; 5]; 2],
        pk_z: [[[0.0; 4]; 2]; 2], bend: 0.0, cache_bend: 0.0, silence: 0.0,
    };
}

/// One physical string of the instrument.
pub struct GbString {
    s: State,
    scratch: [f32; LINE_LEN], // note-on pluck shape, legato resampling
}

/// float -> int for a value already known to be finite and in range (clamped just before):
/// `as i32` would add saturation and NaN checks, which cost more than the read it indexes.
#[inline(always)]
fn trunc_index(v: f32) -> i32 {
    debug_assert!(v.is_finite() && v >= 0.0 && v < LINE_LEN as f32);
    // SAFETY: every caller clamps v to [0, LINE_LEN) first (and it is never NaN: positions and
    // delays are built from finite parameters, which the parameter table enforces).
    unsafe { v.to_int_unchecked::<i32>() }
}

/// A pitch from outside (host, MIDI, the C interface) that isn't a finite positive number is
/// replaced: positions along the string are computed from it, and must never be NaN.
#[inline(always)]
fn sane_hz(hz: f32, fallback: f32) -> f32 {
    if hz.is_finite() && hz > 0.0 { hz } else if fallback.is_finite() && fallback > 0.0 { fallback } else { 440.0 }
}

#[inline] fn clampf(v: f32, lo: f32, hi: f32) -> f32 { if v < lo { lo } else if v > hi { hi } else { v } }
#[inline] fn clamp01(v: f32) -> f32 { clampf(v, 0.0, 1.0) }
// fminf/fmaxf: the non-NaN argument wins, like C's.
#[inline] fn fminf(a: f32, b: f32) -> f32 { a.min(b) }
#[inline] fn fmaxf(a: f32, b: f32) -> f32 { a.max(b) }

#[inline]
fn rng_bipolar(s: &mut u32) -> f32 {
    *s = s.wrapping_mul(1664525).wrapping_add(1013904223);
    (*s >> 8) as f32 * (1.0 / 8388608.0) - 1.0
}

/// Phase delay (samples) at radian frequency w of the first-order allpass (c + z^-1)/(1 + c z^-1).
fn allpass_phase_delay(c: f32, w: f32) -> f32 {
    let sw = w.sin();
    let cw = w.cos();
    let phase = -sw.atan2(c + cw) + (c * sw).atan2(1.0 + c * cw);
    -phase / w
}

impl GbString {
    /// Clears the string and sets its sample rate. Allocates; call off the audio thread.
    pub fn new(sample_rate: f32, seed: u32) -> Box<GbString> {
        let mut b: Box<GbString> = Box::new(GbString { s: State::ZERO, scratch: [0.0; LINE_LEN] });
        b.init(sample_rate, seed);
        b
    }

    /// Clears the string and sets its sample rate (no allocation).
    pub fn init(&mut self, sample_rate: f32, seed: u32) {
        self.s = State::ZERO;
        self.scratch = [0.0; LINE_LEN];
        let s = &mut self.s;
        s.sr = if sample_rate > 8000.0 { sample_rate } else { 48000.0 };
        s.k48 = 48000.0 / s.sr;
        s.rng = 0x9e3779b9u32 ^ seed.wrapping_mul(2654435761);
        s.len_frac = 1.0;
        s.gauge = 0.5;
    }

    /// True once the string has fallen silent (nothing to render until the next note).
    pub fn is_silent(&self) -> bool {
        !self.s.sounding || self.s.silence > 0.3 * self.s.sr
    }

    /// The loop's current delay (samples): the pitch the string is at, for tests.
    pub fn loop_delay(&self) -> f32 { self.s.pol[0].d_cur }

    /// Another note took this string: mute it out.
    pub fn is_choked(&self) -> bool { self.s.choked }

    /// Clears what the string holds, keeping its sample rate, rng, length and gauge.
    fn clear(&mut self) {
        let (sr, k48, rng, lf, g) = (self.s.sr, self.s.k48, self.s.rng, self.s.len_frac, self.s.gauge);
        self.s = State::ZERO;
        let s = &mut self.s;
        s.sr = sr; s.k48 = k48; s.rng = rng; s.len_frac = lf; s.gauge = g;
    }

    #[inline]
    fn string_pos(&self, pct: f32) -> f32 {
        clampf(pct / 100.0 / fmaxf(self.s.len_frac, 0.25), 0.01, 0.5)
    }

    /// Pickup k's type (PICKUP_*): 0 the bridge pickup, 1 the neck pickup.
    #[inline]
    fn pickup_kind(sp: &StringParams, k: usize) -> i32 {
        let t = if k == 1 && sp.pickup2_type >= 0.5 { sp.pickup2_type - 1.0 } else { sp.pickup_type };
        let t = (t + 0.5) as i32;
        if (0..PICKUP_COUNT).contains(&t) { t } else { PICKUP_SINGLE }
    }

    /// Where pickup k's coils sit around its position (see Pol::coils), along the vibrating
    /// length: they stay put on the instrument as the note is fretted.
    #[inline]
    fn coil_offset(&self, kind: i32) -> f32 {
        let lf = fmaxf(self.s.len_frac, 0.25);
        match kind {
            PICKUP_HUMBUCKER => 0.5 * HB_SPACING / lf,
            // Thick (low) strings pass over the half nearer the neck.
            PICKUP_SPLIT => if self.s.gauge >= 0.5 { SPLIT_OFFSET / lf } else { -SPLIT_OFFSET / lf },
            _ => 0.0,
        }
    }

    /// The pickups' magnetic field: a string swinging toward the pole pieces disturbs more flux
    /// than one swinging away, so a close pickup adds even harmonics on hard notes -- the growl.
    #[inline]
    fn field(sp: &StringParams, y: f32) -> f32 {
        let h = clamp01(sp.pickup_height / 100.0);
        let a = 0.9 * h * h; // gentle at the default height, a growl only when close
        let u = clampf(a * y, -0.6, 0.6);
        y / (1.0 - u)
    }

    /// What pickup k reads from polarization p (magnetic pickups: before differencing).
    #[inline]
    fn pickup_read(&self, sp: &StringParams, k: usize, p: usize, x: f32) -> f32 {
        let kind = Self::pickup_kind(sp, k);
        let (w, half) = (self.s.w, self.s.half_len);
        if kind == PICKUP_DISPLACEMENT { return self.s.pol[p].disp(w, half, x); }
        let y = self.s.pol[p].coils(w, half, x, kind, self.coil_offset(kind));
        // The field's pull is across the pole pieces: the first polarization, toward them.
        if p == 0 { Self::field(sp, y) } else { y }
    }

    fn update_coeffs(&mut self, sp: &StringParams, hz: f32) {
        let s = &mut self.s;
        let mut f = clampf(hz, 16.0, 7000.0);
        s.tension_mult = 1.0 + fminf(0.025, (sp.nonlinear / 100.0) * 0.4 * s.energy);
        f *= s.tension_mult;
        if s.cache_valid && (f / s.cache_f - 1.0).abs() < 0.0002 && (s.rel_mix - s.cache_rel).abs() < 0.002
            && (s.bend - s.cache_bend).abs() < 0.05 && s.cache_sp.same_bits(sp) {
            return;
        }
        s.cache_valid = true; s.cache_f = f; s.cache_rel = s.rel_mix; s.cache_sp = *sp; s.cache_bend = s.bend;

        const TYPE_DECAY: [f32; 4] = [1.0, 0.85, 0.7, 0.6];
        const TYPE_DAMP: [f32; 4] = [0.0, 0.3, 0.6, 0.5];
        const TYPE_STIFF: [f32; 4] = [1.0, 0.8, 0.6, 0.3];
        let mut stype = (sp.string_type + 0.5) as i32;
        if !(0..STRTYPE_COUNT).contains(&stype) { stype = STRTYPE_ROUND; }
        let stype = stype as usize;
        let age = clamp01(sp.string_age / 100.0);
        let t60 = clampf(sp.decay, 0.05, 30.0) * (261.63f32 / f).powf(clamp01(sp.decay_keytrack / 100.0))
            * TYPE_DECAY[stype] * (1.0 - 0.5 * age)
            // A bend is a fingertip dragging the string across the fret: its friction shortens the
            // sustain (up to a quarter at a whole step and beyond).
            * (1.0 - 0.25 * clamp01(s.bend / 2.0));
        let mut tr = clampf(sp.release, 0.01, 10.0);
        if tr > t60 { tr = t60; }
        let td = t60;
        let t = (t60.ln() + (tr.ln() - t60.ln()) * s.rel_mix).exp();

        let mut d = clamp01(sp.damping / 100.0);
        d += (1.0 - d) * TYPE_DAMP[stype];
        d += (1.0 - d) * 0.5 * age;
        if s.gauge >= 0.0 { d += (1.0 - d) * 0.25 * s.gauge; }
        let hi_ratio = 1.0 - 0.967 * d.powf(0.8);

        let stiff = clamp01(sp.stiffness / 100.0);
        let mut c = 0.0f32;
        if stiff > 0.005 {
            let mut b = 0.01 * stiff.powf(2.0) * TYPE_STIFF[stype];
            // Bent, the string is under more tension (it goes with pitch squared) against the
            // same bending stiffness: B falls as 1/tension, so a bent note is less inharmonic.
            if s.bend > 0.0 { b *= (-s.bend / 6.0).exp2(); }
            if s.gauge >= 0.0 {
                let th = 0.35 + s.gauge;
                b *= fminf(8.0, 1.2 * th * th / (s.len_frac * s.len_frac));
            }
            let w0 = 2.0 * PI * f / s.sr;
            let mut n_ref = 8i32;
            while n_ref > 2 && n_ref as f32 * w0 * (1.0 + b * (n_ref * n_ref) as f32).sqrt() > 0.85 * PI { n_ref -= 1; }
            let stretch = (1.0 + b * (n_ref * n_ref) as f32).sqrt();
            let wn = n_ref as f32 * w0 * stretch;
            let need = (s.sr / f) * (1.0 - 1.0 / stretch) / DISP_STAGES as f32;
            let (mut lo, mut hi) = (-0.9f32, 0.0f32);
            for _ in 0..20 {
                let mid = 0.5 * (lo + hi);
                let got = allpass_phase_delay(mid, w0) - allpass_phase_delay(mid, wn);
                if got < need { hi = mid; } else { lo = mid; }
            }
            c = 0.5 * (lo + hi);
        }

        let pol2 = sp.pol_detune > 0.01 || sp.pol_coupling > 0.01 || sp.pol_width > 0.01;
        if pol2 && !s.pol2_on { s.pol[1] = Pol::ZERO; } // starts silent, not with stale audio
        s.pol2_on = pol2;

        for p in 0..(if pol2 { 2 } else { 1 }) {
            let sr = s.sr;
            let pp = &mut s.pol[p];
            let fp = if p != 0 { f * (clampf(sp.pol_detune, 0.0, 20.0) / 1200.0).exp2() } else { f };
            let tp = if p != 0 { td * 0.85 } else { td };
            let tg = if p != 0 { t * 0.85 } else { t };
            let w = 2.0 * PI * fp / sr;
            let g0 = 10.0f32.powf(-3.0 / (tp * fp));
            let rp = if p != 0 { hi_ratio * 0.8 } else { hi_ratio };
            let gh = 10.0f32.powf(-3.0 / (tp * rp * fp));
            let wh = fminf(8.0 * w, 0.9 * PI);
            let q = gh / g0;
            let (mut lo, mut hi, mut ap) = (0.0f32, 0.995f32, 0.0f32);
            for _ in 0..18 {
                ap = 0.5 * (lo + hi);
                let hw = 1.0 / (1.0 - 2.0 * ap * w.cos() + ap * ap).sqrt();
                let hh = 1.0 / (1.0 - 2.0 * ap * wh.cos() + ap * ap).sqrt();
                if hh / hw > q { lo = ap; } else { hi = ap; }
            }
            let h_w = (1.0 - ap) / (1.0 - 2.0 * ap * w.cos() + ap * ap).sqrt();
            pp.loss_a = ap;
            let g_now = 10.0f32.powf(-3.0 / (tg * fp));
            pp.loss_g = fminf(0.99999, g_now / h_w);
            let d_loss = (ap * w.sin()).atan2(1.0 - ap * w.cos()) / w;
            pp.disp_c = c;
            let d_disp = if c != 0.0 { DISP_STAGES as f32 * allpass_phase_delay(c, w) } else { 0.0 };
            pp.d_offset = d_loss + d_disp;
            pp.pitch_k = fp / fmaxf(hz, 1.0);
            let target = clampf(sr / fp - pp.d_offset, 2.0, (LINE_LEN - 8) as f32);
            pp.d_target = target;
            if pp.d_cur <= 0.0 { pp.d_cur = target; }
            pp.ni = target as i32;
        }
        s.half_len = 0.5 * s.pol[0].d_target;
        let th = 2.0 * PI * 0.6 * clamp01(sp.pol_coupling / 100.0) / f;
        s.rot_c = th.cos(); s.rot_s = th.sin();
        s.f0 = f;

        let scale = ((50.0 - clampf(sp.body_size, 0.0, 100.0)) / 50.0).exp2();
        for m in 0..BODY_MODES {
            let r = (-PI * BODY_BW[m] * scale / s.sr).exp();
            let fw = 2.0 * PI * fminf(BODY_FREQ[m] * scale, 8000.0) / s.sr;
            s.body_a1[m] = -2.0 * r * fw.cos();
            s.body_a2[m] = r * r;
            s.body_b0[m] = 0.5 * (1.0 - r * r);
        }

        // A pickup close to the strings has a stronger field: more output (1 at the default 40).
        let height_gain = 0.7 + 0.75 * clamp01(sp.pickup_height / 100.0);
        for k in 0..2 {
            let kind = Self::pickup_kind(sp, k);
            let mut pw = 2.0 * PI * clampf(sp.pickup_res, 500.0, 8000.0) / s.sr;
            let mut pq = 0.5 + clamp01(sp.pickup_q / 100.0) * 5.5;
            // Two coils in series (humbucker, split coil): more inductance, so the peak sits lower and softer.
            if kind == PICKUP_HUMBUCKER || kind == PICKUP_SPLIT { pq *= 0.75; pw *= 0.6; }
            let alpha = pw.sin() / (2.0 * pq);
            let cw = pw.cos();
            let a0 = 1.0 + alpha;
            let g = if kind == PICKUP_DISPLACEMENT { 1.0 } else { height_gain };
            s.pk_on[k] = kind != PICKUP_DISPLACEMENT;
            s.pk_c[k] = [g * 0.5 * (1.0 - cw) / a0, g * (1.0 - cw) / a0, g * 0.5 * (1.0 - cw) / a0, -2.0 * cw / a0, (1.0 - alpha) / a0];
        }
    }

    /// Triangular displacement peaking at x0, rounded by a forward-backward one-pole.
    fn add_pluck_shape(&mut self, p: usize, x0: f32, amp: f32, width: f32) {
        let w = self.s.w;
        let pp = &mut self.s.pol[p];
        let n = pp.ni.max(0) as usize;
        let half = 0.5 * pp.ni as f32;
        let sh = &mut self.scratch;
        for a in 0..n {
            let left = (a as f32) < half;
            let mut x = if left { 1.0 - a as f32 / half } else { a as f32 / half - 1.0 };
            x = clamp01(x);
            let y = if x < x0 { x / x0 } else { (1.0 - x) / (1.0 - x0) };
            sh[a] = (if left { -0.5 } else { 0.5 }) * amp * y;
        }
        let k = (-1.0 / fmaxf(0.3, width)).exp();
        let mut st = 0.0f32;
        for v in sh.iter_mut().take(n) { st += (1.0 - k) * (*v - st); *v = st; }
        st = 0.0;
        for v in sh[..n].iter_mut().rev() { st += (1.0 - k) * (*v - st); *v = st; }
        for (a, v) in sh.iter().enumerate().take(n) { pp.line[((w - 1 - a as i32) & LINE_MASK) as usize] += *v; }
    }

    fn excite(&mut self, sp: &StringParams, velocity: i32, fresh: bool) {
        self.s.vel01 = clamp01(velocity as f32 / 127.0);
        let mut ty = sp.exciter as i32;
        if !(0..EXC_COUNT).contains(&ty) { ty = EXC_PLUCK; }
        self.s.exc_type = ty;
        const TYPE_BRIGHT: [f32; 4] = [1.0, 0.85, 0.7, 0.75];
        let mut stype = (sp.string_type + 0.5) as i32;
        if !(0..STRTYPE_COUNT).contains(&stype) { stype = STRTYPE_ROUND; }
        let vel01 = self.s.vel01;
        let bright = clamp01((sp.exc_bright / 100.0 + (sp.exc_vel_bright / 100.0) * (vel01 - 0.65) * 1.2)
            * TYPE_BRIGHT[stype as usize] * (1.0 - 0.3 * clamp01(sp.string_age / 100.0)));
        let hard = clamp01(sp.exc_hardness / 100.0);
        let noise = clamp01(sp.exc_noise / 100.0);
        let fc = 150.0 * (bright * 7.0).exp2();
        let sr = self.s.sr;
        let k48 = self.s.k48;
        self.s.exc_lp_a = (-2.0 * PI * fminf(fc, 20000.0) / sr).exp();
        let x0 = self.string_pos(sp.pluck_pos);

        self.s.choked = false;
        self.s.snap_env = 0.0;
        if !fresh && ty != EXC_BOW {
            for p in 0..2 { for v in self.s.pol[p].line.iter_mut() { *v *= 0.35; } }
        }
        self.s.exc_t = 0; self.s.exc_len = 0; self.s.exc_amp = 0.0; self.s.hammer_on = false;
        self.s.exc_env = 1.0;
        let ni0 = self.s.pol[0].ni as f32;
        match ty {
            EXC_PLUCK | EXC_PICK => {
                let sharp = clamp01(0.55 * bright + 0.45 * hard + if ty == EXC_PICK { 0.35 } else { 0.0 });
                let width = 0.3 + (1.0 - sharp) * (1.0 - sharp) * 0.12 * ni0;
                self.add_pluck_shape(0, x0, 0.5, width);
                if self.s.pol2_on { self.add_pluck_shape(1, x0, 0.5 * POL2_SHARE, width); }
                self.s.exc_len = (sr * (0.0008 + (1.0 - hard) * 0.003)) as i32;
                self.s.exc_amp = noise * if ty == EXC_PICK { 0.25 } else { 0.08 };
            }
            EXC_HAMMER => {
                let mut contact = (20.0 + (1.0 - hard).powf(1.5) * 260.0) / k48;
                contact = fminf(contact, fmaxf(4.0, 0.4 * ni0));
                let s = &mut self.s;
                s.hammer_m_inv = 1.0 / contact;
                s.hammer_k = 0.3 + hard * hard * 30.0;
                s.hammer_vel = (0.15 + 0.85 * s.vel01) * 4.0 / contact;
                s.hammer_pos = s.pol[0].disp(s.w, s.half_len, x0);
                s.hammer_on = true;
                s.exc_len = contact as i32;
                s.exc_amp = noise * 0.03;
            }
            EXC_NOISE => {
                let s = &mut self.s;
                s.exc_len = (sr * (0.002 + (1.0 - hard) * (1.0 - hard) * 0.08)) as i32;
                s.exc_amp = fminf(0.5, (0.25 + 0.75 * s.vel01) * 14.0 / (s.exc_len as f32).sqrt());
            }
            EXC_SLAP => {
                let mut contact = (6.0 + (1.0 - hard) * 18.0) / k48;
                contact = fminf(contact, fmaxf(3.0, 0.3 * ni0));
                let s = &mut self.s;
                s.hammer_m_inv = 1.0 / contact;
                s.hammer_k = 40.0 + hard * 60.0;
                s.hammer_vel = (0.3 + 0.7 * s.vel01) * 6.0 / contact;
                s.hammer_pos = s.pol[0].disp(s.w, s.half_len, x0);
                s.hammer_on = true;
                s.exc_len = (0.001 * sr) as i32;
                s.exc_amp = 0.12 + 0.25 * noise;
                s.snap_env = 0.4 + 0.6 * s.vel01;
                s.snap_decay = (-1.0 / (0.06 * sr)).exp();
            }
            EXC_POP => {
                let amp = 0.35 + 0.35 * vel01;
                self.add_pluck_shape(0, x0, amp, 0.3);
                if self.s.pol2_on { self.add_pluck_shape(1, x0, amp * POL2_SHARE, 0.3); }
                let s = &mut self.s;
                s.exc_len = (0.0015 * sr) as i32;
                s.exc_amp = 0.08 + 0.2 * noise;
                s.snap_env = 0.6 + 0.4 * s.vel01;
                s.snap_decay = (-1.0 / (0.09 * sr)).exp();
            }
            _ => { // EXC_BOW
                self.s.exc_len = (sr * 0.03) as i32;
                self.s.exc_amp = noise * 0.01;
            }
        }
        self.s.exc_decay = if self.s.exc_len > 0 { (-5.0 / self.s.exc_len as f32).exp() } else { 0.0 };
    }

    /// A velocity pickup must not hear a shape written straight into the loop as one huge spike.
    fn pickup_resync(&mut self, sp: &StringParams) {
        let xps = [self.string_pos(sp.pickup_pos), self.string_pos(sp.pickup2_pos)];
        for k in 0..2 { for p in 0..2 { self.s.pk_prev[k][p] = self.pickup_read(sp, k, p, xps[k]); } }
    }

    fn legato_event(&mut self, sp: &StringParams, event: i32, velocity: i32) {
        let amt = clamp01(sp.legato_amt / 100.0) * (0.3 + 0.7 * clamp01(velocity as f32 / 127.0));
        if amt <= 0.0 { return; }
        let npol = if self.s.pol2_on { 2 } else { 1 };
        let k = if event == 1 { 0.9 } else { 0.95 };
        for p in 0..npol { for v in self.s.pol[p].line.iter_mut() { *v *= k; } }
        if event == 1 {
            self.s.tap_t = 0; self.s.tap_len = (0.002 * self.s.sr) as i32; self.s.tap_amp = 0.35 * amt;
        } else {
            self.add_pluck_shape(0, 0.05, 0.25 * amt, 2.0);
            if self.s.pol2_on { self.add_pluck_shape(1, 0.05, 0.25 * amt * POL2_SHARE, 2.0); }
            self.pickup_resync(sp);
        }
    }

    /// Plucks/strikes the string for a new note at `hz`, `velocity` 1-127, fretted so the
    /// vibrating length is `len_frac` of the open string, on a string of thickness `gauge` (0..1).
    pub fn note_on(&mut self, sp: &StringParams, hz: f32, velocity: i32, len_frac: f32, gauge: f32) {
        let hz = sane_hz(hz, 440.0);
        let len_frac = if len_frac.is_finite() { len_frac.clamp(1e-4, 1.0) } else { 1.0 };
        let gauge = if gauge.is_finite() { gauge } else { 0.5 };
        let fresh = self.is_silent();
        if fresh { self.clear(); }
        let s = &mut self.s;
        s.sounding = true; s.silence = 0.0;
        s.len_frac = len_frac; s.gauge = gauge;
        s.rel_mix = 0.0;
        s.mute_cur = clamp01(sp.mute / 100.0);
        s.cache_valid = false;
        self.update_coeffs(sp, hz);
        self.s.ctl_count = CTL_INTERVAL;
        self.excite(sp, velocity, fresh);
        self.pickup_resync(sp);
    }

    /// The same string moves to a new fret while sounding: `event` 1 = hammer-on, 2 = pull-off,
    /// 0 = just change pitch (a slide's glide is the caller's business).
    pub fn legato(&mut self, sp: &StringParams, hz: f32, velocity: i32, len_frac: f32, event: i32) {
        let hz = sane_hz(hz, self.s.f0);
        let len_frac = if len_frac.is_finite() { len_frac.clamp(1e-4, 1.0) } else { self.s.len_frac };
        if self.is_silent() { let g = self.s.gauge; self.note_on(sp, hz, velocity, len_frac, g); return; }
        self.s.len_frac = len_frac;
        self.s.rel_mix = 0.0; self.s.choked = false; self.s.silence = 0.0;
        self.s.cache_valid = false;
        let d_old = [self.s.pol[0].d_cur, self.s.pol[1].d_cur];
        self.update_coeffs(sp, hz);
        self.s.ctl_count = CTL_INTERVAL;
        if event == 1 || event == 2 {
            // Resample the period in the loop to the new length (no seam at the cut).
            let npol = if self.s.pol2_on { 2 } else { 1 };
            let w = self.s.w;
            for p in 0..npol {
                let pp = &mut self.s.pol[p];
                let (n0, n1) = (d_old[p], pp.d_target);
                if n0 < 2.0 || n1 < 2.0 || (n0 / n1 - 1.0).abs() < 0.01 { continue; }
                let mut m = n1 as i32;
                if m > LINE_LEN as i32 - 8 { m = LINE_LEN as i32 - 8; }
                let r = n0 / n1;
                for a in 0..m {
                    let pos = a as f32 * r;
                    let i0 = pos as i32;
                    let fr = pos - i0 as f32;
                    let y0 = pp.line[((w - 1 - i0) & LINE_MASK) as usize];
                    let y1 = pp.line[((w - 2 - i0) & LINE_MASK) as usize];
                    self.scratch[a as usize] = y0 + fr * (y1 - y0);
                }
                for a in 0..m { pp.line[((w - 1 - a) & LINE_MASK) as usize] = self.scratch[a as usize]; }
            }
            for p in 0..2 { self.s.pol[p].d_cur = self.s.pol[p].d_target; }
            self.s.half_len = 0.5 * self.s.pol[0].d_cur;
            self.pickup_resync(sp);
            self.legato_event(sp, event, velocity);
        }
    }

    /// Another note took this string: it is stopped quickly (a fretting finger).
    /// How far the string is bent up by the fretting hand (semitones; pitch bend, vibrato), for
    /// its physics: more tension (less inharmonic) and finger friction (shorter sustain). The pitch
    /// itself is `hz` in process(). Downward bends are not something a finger can do: no effect.
    pub fn set_bend(&mut self, semis: f32) {
        self.s.bend = if semis > 0.0 { semis } else { 0.0 };
    }

    pub fn choke(&mut self) {
        if !self.is_silent() { self.s.choked = true; }
    }

    /// The two pickups, blended: (mono, side). Displacement: the string's displacement at one
    /// point. Magnetic: what a coil hears -- the string's velocity (rate of change of the flux
    /// it disturbs), averaged over the pole pieces, normalized at the fundamental so levels
    /// match across the keyboard, then the coil/cable resonance. Each pickup has its own type;
    /// their positions' comb filters interact the way a real neck+bridge pair does.
    fn pickups(&mut self, sp: &StringParams, xps: [f32; 2], npol: usize) -> (f32, f32) {
        let mix = clamp01(sp.pickup_mix / 100.0);
        let vnorm = self.s.sr / (2.0 * PI * fmaxf(self.s.f0, 20.0));
        let width = clamp01(sp.pol_width / 100.0);
        let (mut mono, mut side) = (0.0f32, 0.0f32);
        for k in 0..2 {
            let wk = if k != 0 { mix } else { 1.0 - mix };
            if wk <= 0.0 { continue; }
            let magnetic = self.s.pk_on[k];
            let kind = Self::pickup_kind(sp, k);
            let (w, half) = (self.s.w, self.s.half_len);
            let mut rd = if kind == PICKUP_DISPLACEMENT {
                disp2(&self.s.pol, npol, w, half, xps[k])
            } else {
                coils2(&self.s.pol, npol, w, half, xps[k], kind, self.coil_offset(kind))
            };
            // The field's pull is across the pole pieces: the first polarization, toward them.
            if kind != PICKUP_DISPLACEMENT { rd[0] = Self::field(sp, rd[0]); }
            let mut y = [0.0f32; 2];
            for p in 0..npol {
                let r = rd[p];
                y[p] = if magnetic {
                    let v = 0.38 * (r - self.s.pk_prev[k][p]) * vnorm;
                    self.s.pk_prev[k][p] = r;
                    v
                } else { r };
            }
            let pol2 = self.s.pol2_on;
            let mut ms = [
                if pol2 { (y[0] + POL2_SHARE * y[1]) / (1.0 + POL2_SHARE) } else { y[0] },
                if pol2 { width * 0.5 * (y[0] - y[1]) } else { 0.0 },
            ];
            if magnetic {
                let c = self.s.pk_c[k];
                for (ch, v) in ms.iter_mut().enumerate() {
                    let z = &mut self.s.pk_z[k][ch];
                    let out = c[0] * *v + c[1] * z[0] + c[2] * z[1] - c[3] * z[2] - c[4] * z[3];
                    z[1] = z[0]; z[0] = *v; z[3] = z[2]; z[2] = out;
                    *v = out;
                }
            }
            mono += wk * ms[0];
            side += wk * ms[1];
        }
        (mono, side)
    }

    /// One output sample at the current pitch `hz`. `released`: the note is off (the damper).
    /// `mute_ext` 0..1 adds to the Mute control live. Returns (mono, left, right).
    pub fn process(&mut self, sp: &StringParams, hz: f32, released: bool, mute_ext: f32) -> (f32, f32, f32) {
        if self.is_silent() { return (0.0, 0.0, 0.0); }
        let hz = sane_hz(hz, self.s.f0);
        {
            let s = &mut self.s;
            s.rel_mix += ((if released { 1.0 } else { 0.0 }) - s.rel_mix) * 0.002 * s.k48;
            if s.choked { s.mute_cur += (1.0 - s.mute_cur) * 0.02 * s.k48; }
            else { s.mute_cur += (clamp01(sp.mute / 100.0 + mute_ext) - s.mute_cur) * 0.004 * s.k48; }
            s.ctl_count -= 1;
        }
        if self.s.ctl_count <= 0 { self.update_coeffs(sp, hz); self.s.ctl_count = CTL_INTERVAL; }

        // 1. Bridge.
        let npol = if self.s.pol2_on { 2 } else { 1 };
        {
            let s = &mut self.s;
            for p in 0..npol {
                let pp = &mut s.pol[p];
                pp.d_cur = clampf(s.sr / (fmaxf(hz, 1.0) * pp.pitch_k) - pp.d_offset, 2.0, (LINE_LEN - 8) as f32);
            }
            s.half_len = 0.5 * s.pol[0].d_cur;
            let w = s.w;
            let mut y0 = s.pol[0].bridge(w);
            let mut y1 = if s.pol2_on { s.pol[1].bridge(w) } else { 0.0 };
            if s.pol2_on {
                if s.rot_s != 0.0 {
                    let a = s.rot_c * y0 + s.rot_s * y1;
                    let b = -s.rot_s * y0 + s.rot_c * y1;
                    y0 = a; y1 = b;
                }
                s.pol[1].line[(w & LINE_MASK) as usize] = y1;
            }
            s.pol[0].line[(w & LINE_MASK) as usize] = y0;
            s.w = (w + 1) & LINE_MASK;
        }
        let x0 = self.string_pos(sp.pluck_pos);
        let xps = [self.string_pos(sp.pickup_pos), self.string_pos(sp.pickup2_pos)];
        let s = &mut self.s;
        let w = s.w;
        let half = s.half_len;

        // 2. Touch points: a harmonic node, a fret.
        let node = (sp.harmonic_node + 0.5) as i32;
        let hamt = clamp01(sp.harmonic_amt / 100.0);
        if node >= 2 && hamt > 0.0 {
            let xh = 1.0 / node as f32;
            for p in 0..npol { s.pol[p].damp_at(w, half, xh, 0.5 * hamt); }
        }
        let buzz = clamp01(sp.buzz / 100.0);
        let mut th = if buzz > 0.0 { 0.02 + (1.0 - buzz) * 0.3 } else { 1e9 };
        if s.snap_env > 0.002 {
            th = fminf(th, 0.03 + 0.4 * (1.0 - s.snap_env));
            s.snap_env *= s.snap_decay;
        }
        if th < 1e8 { for p in 0..npol { s.pol[p].buzz(w, half, th); } }

        // Release damper and palm mute: touches near the bridge.
        if s.rel_mix > 0.002 {
            let amt = 0.12 * s.rel_mix;
            for p in 0..npol { s.pol[p].damp_at(w, half, 0.93, amt); }
        }
        if s.mute_cur > 0.0005 {
            let amt = 0.45 * s.mute_cur;
            for p in 0..npol {
                s.pol[p].damp_at(w, half, 0.90, amt);
                s.pol[p].damp_at(w, half, 0.94, amt);
            }
        }

        // 3. Excitation.
        let mut e = 0.0f32;
        if s.exc_t < s.exc_len {
            if s.exc_t == 0 { s.exc_env = 1.0; }
            e += s.exc_amp * s.exc_env * rng_bipolar(&mut s.rng);
            s.exc_env *= s.exc_decay;
            s.exc_t += 1;
        }
        if s.tap_t < s.tap_len {
            let ph = s.tap_t as f32 / s.tap_len as f32;
            let tap = s.tap_amp * (1.0 - (2.0 * PI * ph).cos()) / s.tap_len as f32;
            for p in 0..npol { s.pol[p].push(w, half, 0.03, if p != 0 { tap * POL2_SHARE } else { tap }); }
            s.tap_t += 1;
        }
        if s.hammer_on {
            let ys = s.pol[0].disp(w, half, x0);
            let comp = s.hammer_pos - ys;
            let force = if comp > 0.0 { fminf(0.25 * s.k48, s.hammer_k * comp * comp.sqrt()) } else { 0.0 };
            s.hammer_vel -= force * s.hammer_m_inv;
            s.hammer_pos += s.hammer_vel;
            if (comp <= 0.0 && s.hammer_vel < 0.0) || s.exc_t as f32 > 20000.0 / s.k48 { s.hammer_on = false; }
            e += force;
        }
        s.exc_lp += (1.0 - s.exc_lp_a) * (e - s.exc_lp);
        if s.exc_lp.abs() < 1e-12 { s.exc_lp = 0.0; }
        e = s.exc_lp;
        if s.exc_type == EXC_BOW {
            let target = if released { 0.0 } else { 1.0 };
            s.bow_env += (target - s.bow_env) * (if target > s.bow_env { 0.0008 } else { 0.0015 }) * s.k48;
            let vs = s.pol[0].disp(w, half, x0);
            let vb = s.bow_env * (0.03 + 0.14 * clamp01(sp.bow_speed / 100.0)) * (0.4 + 0.6 * s.vel01);
            let dv = vb - vs;
            let slope = 5.0 - 4.0 * clamp01(sp.bow_pressure / 100.0);
            let u = (dv * slope).abs() + 0.75;
            let u2 = u * u;
            let stick = 1.0 / (u2 * u2);
            e += dv * fminf(1.0, stick);
        }
        if e.abs() > 1e-12 {
            s.pol[0].push(w, half, x0, e);
            if s.pol2_on { s.pol[1].push(w, half, x0, e * POL2_SHARE); }
        }

        // 4. Pickups, body, output.
        let e0 = s.pol[0].disp(w, half, xps[0]);
        s.energy += 0.0005 * s.k48 * (4.0 * e0 * e0 - s.energy);
        let (mut mono, side) = self.pickups(sp, xps, npol);
        let s = &mut self.s;
        let body = clamp01(sp.body / 100.0);
        if body > 0.0 {
            let mut bsum = 0.0f32;
            for m in 0..BODY_MODES {
                let y = s.body_b0[m] * (mono - s.body_x2[m]) - s.body_a1[m] * s.body_y1[m] - s.body_a2[m] * s.body_y2[m];
                s.body_x2[m] = s.body_x1[m]; s.body_x1[m] = mono;
                s.body_y2[m] = s.body_y1[m]; s.body_y1[m] = y;
                bsum += BODY_GAIN[m] * y;
            }
            mono += body * BODY_GAIN_ALL * bsum;
        }

        let dc = 1.0 - 0.005 * s.k48;
        let mut m_out = mono - s.dc_x1 + dc * s.dc_y1; s.dc_x1 = mono; s.dc_y1 = m_out;
        let mut s_out = side - s.dc_x1b + dc * s.dc_y1b; s.dc_x1b = side; s.dc_y1b = s_out;
        let mut gain = OUT_GAIN;
        if s.exc_type == EXC_BOW { gain *= 0.3 * (261.63 / fmaxf(s.f0, 20.0)).sqrt(); }
        m_out *= gain; s_out *= gain;
        if m_out.abs() > 3.0 { let ex = m_out.abs() - 3.0; m_out = (3.0 + ex / (1.0 + ex)).copysign(m_out); }
        if m_out.abs() < 1e-5 && s.exc_t >= s.exc_len && !s.hammer_on && s.bow_env < 1e-4 { s.silence += 1.0; }
        else { s.silence = 0.0; }
        (m_out, 0.70710678 * (m_out + s_out), 0.70710678 * (m_out - s_out))
    }
}
