//! GatorBass the instrument: a set of real strings (one [`GbString`] each), MIDI notes placed on
//! strings and frets, Mono legato (hammer-ons, slides, re-plucks), pitch bend, the sustain pedal,
//! live muting, vibrato, articulations, playing noises, sympathetic resonance and the tone stage.
//!
//! A note goes to a string and fret like a player would put it: the forced String if it reaches
//! the note, else the lowest fret on a string that isn't already holding a key, else the lowest
//! fret on any string. One string plays one note. In Mono, the line stays on its string while it
//! can, and every other string is stopped, as a bassist mutes the strings not played.
//!
//! Threading: everything here runs on the audio thread, without allocating, except
//! [`Instrument::new`].

use crate::noise::Noise;
use crate::params::*;
use crate::string::*;

pub const MAX_STRINGS: usize = 6;
pub const MAX_HELD: usize = 16;
pub const SYM_LEN: usize = 8192; // longest open string loop: a low B at 192 kHz
const MAX_FRET: i32 = 24;
const HEADROOM: f32 = 0.35; // 0 dB Volume: a hard single note peaks well under full scale
const BLOCK: usize = 512;

const OPEN: [[i32; MAX_STRINGS]; 4] = [
    [28, 33, 38, 43, 0, 0],    // Bass 4: E A D G
    [23, 28, 33, 38, 43, 0],   // Bass 5: B E A D G
    [23, 28, 33, 38, 43, 48],  // Bass 6: B E A D G C
    [40, 45, 50, 55, 59, 64],  // Guitar: E A D G B E
];
const COUNT: [i32; 4] = [4, 5, 6, 6];

pub struct StringSlot {
    pub str: GbString,
    pub note: i32, // MIDI note it is playing (-1: none since the last silence)
    pub key_down: bool,
    pub sustained: bool,
    pub hz: f32,
    pub hz_target: f32,
    pub velocity: i32,
    vib_phase: f32,
    vib_time: f32,
    vib_rate_k: f32,
    vib_depth_k: f32,
    rng: u32,
    pub bend: f32,     // Channel per String: this string's own bend (-1..1)
    pub pressure: f32, // and aftertouch (0..1)
    semis_sm: f32,
    pub artic: i32,
    pub harm_node: i32,
    harm_left: i32,
    feel: Feel,
}

/// How this note was played, beyond the controls: Humanize's small variations of the pluck, and
/// how fast the key was let go (release velocity).
#[derive(Clone, Copy)]
struct Feel {
    pluck_pos_k: f32, // factor on Plucking Position
    bright_add: f32,  // added to Brightness
    hard_add: f32,    // added to Hardness
    release_k: f32,   // factor on Release
}
impl Feel {
    const NONE: Feel = Feel { pluck_pos_k: 1.0, bright_add: 0.0, hard_add: 0.0, release_k: 1.0 };
}

pub struct Instrument {
    pub sr: f32,
    pub p: Params,
    pub s: [StringSlot; MAX_STRINGS],
    nstrings: i32,
    held: [i32; MAX_HELD],
    held_vel: [i32; MAX_HELD],
    nheld: usize,
    pub mono_string: i32,
    pub bend: f32,
    pub cc: [f32; 128],
    pub pressure: f32,
    pub sustain: bool,
    gain: f32,
    vib_amt_smooth: f32,
    pub artic: i32,
    release_vel: i32, // of the note-off being handled
    noise: Noise,
    sym_line: [[f32; SYM_LEN]; MAX_STRINGS],
    sym_lp: [f32; MAX_STRINGS],
    sym_w: usize,
    sym_idle: bool, // the open-string loops have rung out and were cleared: skip them
    tone_lp: [f32; 2],
    eq_c: [[f32; 5]; 3],
    eq_z: [[[f32; 2]; 2]; 3],
    eq_key: [f32; 5],
}

fn note_hz(note: i32) -> f32 { 440.0 * ((note as f32 - 69.0) / 12.0).exp2() }
#[inline] fn lr(v: f32) -> i32 { v.round() as i32 }

/// A string's sound for the note it plays: the shared controls, with its articulation on top.
fn slot_params(p: &Params, artic: i32, harm_left: i32, harm_node: i32, feel: &Feel) -> StringParams {
    let mut sp = p.str;
    sp.pluck_pos = (sp.pluck_pos * feel.pluck_pos_k).clamp(1.0, 50.0);
    sp.exc_bright = (sp.exc_bright + feel.bright_add).clamp(0.0, 100.0);
    sp.exc_hardness = (sp.exc_hardness + feel.hard_add).clamp(0.0, 100.0);
    sp.release *= feel.release_k;
    let t = p.tone / 100.0;
    if t < 0.999 && any_magnetic(&sp) {
        sp.pickup_res *= 0.18 + 0.82 * t * t;
        sp.pickup_q *= 0.2 + 0.8 * t;
    }
    match artic {
        ART_FINGER => sp.exciter = EXC_PLUCK as f32,
        ART_PICK => sp.exciter = EXC_PICK as f32,
        ART_SLAP => sp.exciter = EXC_SLAP as f32,
        ART_POP => sp.exciter = EXC_POP as f32,
        ART_MUTED => sp.mute = sp.mute.max(70.0),
        ART_DEAD => sp.mute = 100.0,
        ART_HARMONIC => {
            if harm_left > 0 { sp.harmonic_node = harm_node as f32; sp.harmonic_amt = 100.0; }
            else { sp.harmonic_node = 0.0; }
        }
        _ => {}
    }
    sp
}

/// Pickup types (string::PICKUP_*) of the bridge and neck pickups.
fn pickup_kinds(sp: &StringParams) -> [i32; 2] {
    let b = lr(sp.pickup_type);
    [b, if sp.pickup2_type >= 0.5 { lr(sp.pickup2_type) - 1 } else { b }]
}
fn any_magnetic(sp: &StringParams) -> bool { pickup_kinds(sp).iter().any(|&k| k != PICKUP_DISPLACEMENT) }
fn any_displacement(sp: &StringParams) -> bool { pickup_kinds(sp).contains(&PICKUP_DISPLACEMENT) }

const HARM_NODES: [i32; 5] = [2, 3, 4, 5, 6];
const HARM_SEMIS: [i32; 5] = [12, 19, 24, 28, 31];

impl Instrument {
    /// A new instrument at `sample_rate` with default parameters. Allocates (about 1 MB): call
    /// off the audio thread.
    pub fn new(sample_rate: f32) -> Box<Instrument> {
        // Allocated zeroed straight on the heap (it is too big for the stack).
        // SAFETY: every field of Instrument is valid as all-zero bits (numbers, bools, arrays).
        let mut inst: Box<Instrument> = unsafe {
            let layout = std::alloc::Layout::new::<Instrument>();
            let ptr = std::alloc::alloc_zeroed(layout) as *mut Instrument;
            if ptr.is_null() { std::alloc::handle_alloc_error(layout); }
            Box::from_raw(ptr)
        };
        inst.p = Params::default();
        inst.set_sample_rate(sample_rate);
        inst.gain = HEADROOM;
        inst.release_vel = 64;
        for s in inst.s.iter_mut() { s.feel = Feel::NONE; }
        inst
    }

    /// Changes the sample rate (silences everything). No allocation.
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.sr = sample_rate;
        for (i, s) in self.s.iter_mut().enumerate() {
            s.str.init(sample_rate, i as u32 + 1);
            s.note = -1; s.key_down = false; s.sustained = false;
            s.hz = 0.0; s.hz_target = 0.0;
            s.rng = 0x51ED2701u32.wrapping_mul(i as u32 + 1);
        }
        self.nheld = 0; self.mono_string = -1;
        self.noise = Noise::new(sample_rate);
        for l in self.sym_line.iter_mut() { l.fill(0.0); }
        self.sym_lp = [0.0; MAX_STRINGS];
        self.sym_w = 0;
        self.sym_idle = true;
    }

    fn set_of(&self) -> usize {
        let set = lr(self.p.string_set);
        set.clamp(0, SET_COUNT - 1) as usize
    }
    /// The open note of string `str` (0 = lowest) under the current String Set and Tuning.
    pub fn open_note(&self, str: usize) -> i32 {
        let tuning = lr(self.p.tuning);
        if tuning == TUNING_CUSTOM { return lr(self.p.string_note[str]); }
        let mut n = OPEN[self.set_of()][str];
        if tuning == TUNING_DROP && str == 0 { n -= 2; }
        else if tuning == TUNING_HALF_DOWN { n -= 1; }
        else if tuning == TUNING_WHOLE_DOWN { n -= 2; }
        n
    }
    fn reaches(&self, str: usize, note: i32) -> bool {
        let open = self.open_note(str);
        note >= open && note - open <= MAX_FRET
    }

    /// Which string (0 = lowest) and fret a note would land on right now.
    pub fn place(&self, note: i32) -> (usize, i32) {
        let n = COUNT[self.set_of()] as usize;
        let mut str: i32 = -1;
        let pick = lr(self.p.string_pick);
        if pick >= 1 && pick as usize <= n && self.reaches(pick as usize - 1, note) { str = pick - 1; }
        let mut pass = 0;
        while pass < 2 && str < 0 {
            let mut best_fret = 1000;
            for i in 0..n {
                if !self.reaches(i, note) { continue; }
                if pass == 0 && self.s[i].key_down { continue; }
                let f = note - self.open_note(i);
                if f < best_fret { best_fret = f; str = i as i32; }
            }
            pass += 1;
        }
        if str < 0 {
            let (mut lo, mut hi) = (0, 0);
            for i in 1..n {
                if self.open_note(i) < self.open_note(lo) { lo = i; }
                if self.open_note(i) > self.open_note(hi) { hi = i; }
            }
            str = if note < self.open_note(lo) { lo as i32 } else { hi as i32 };
        }
        let f = note - self.open_note(str as usize);
        (str as usize, f.max(0))
    }

    fn len_frac_for(&self, str: usize, note: i32) -> f32 {
        let f = (note - self.open_note(str)).max(0);
        (-(f as f32) / 12.0).exp2()
    }
    /// Thickness follows the open pitch: 1 at B0, ~0.84 at E1, 0 at a guitar's high E.
    fn gauge_of(&self, str: usize) -> f32 {
        let g = (55.0 - self.open_note(str) as f32) / 32.0;
        g.clamp(0.0, 1.0)
    }

    fn squeak_amt(&self) -> f32 {
        const TYPE: [f32; 4] = [1.0, 0.45, 0.15, 0.3];
        let t = lr(self.p.str.string_type);
        self.p.squeak / 100.0 * TYPE[if !(0..STRTYPE_COUNT).contains(&t) { 0 } else { t as usize }]
    }
    fn finger_lift(&mut self, i: usize, ty: i32) {
        if self.s[i].str.is_silent() { return; }
        let v = self.s[i].velocity as f32 / 127.0;
        let lift = if ty == 2 && self.release_vel > 0 { 0.6 + 0.4 * self.release_vel.min(127) as f32 / 64.0 } else { 1.0 };
        self.noise.thump(ty, self.p.finger_noise / 100.0 * (0.4 + 0.6 * v) * lift);
    }

    fn choose_articulation(&self, velocity: i32) -> i32 {
        let mut art = self.artic;
        let slap = art == ART_SLAP || (art == ART_NORMAL && lr(self.p.str.exciter) == EXC_SLAP);
        if slap && velocity >= lr(self.p.pop_vel) { art = ART_POP; }
        if self.p.ghost_vel >= 1.0 && velocity <= lr(self.p.ghost_vel) { art = ART_DEAD; }
        art
    }

    fn harmonic_place(&self, note: i32) -> Option<(usize, i32)> {
        let n = COUNT[self.set_of()] as usize;
        for pass in 0..2 {
            for h in 0..5 {
                for i in 0..n {
                    if pass == 0 && self.s[i].key_down { continue; }
                    if self.open_note(i) + HARM_SEMIS[h] == note { return Some((i, HARM_NODES[h])); }
                }
            }
        }
        None
    }

    fn keyswitch(&mut self, note: i32, on: bool) -> bool {
        if self.p.ks_on < 0.5 { return false; }
        let k = note - lr(self.p.ks_base);
        if !(0..ART_COUNT).contains(&k) { return false; }
        if on { self.artic = k; }
        true
    }

    fn pluck(&mut self, str: usize, note: i32, velocity: i32) {
        let art = self.choose_articulation(velocity);
        self.pluck_at(str, note, velocity, art, 0);
    }

    fn pluck_at(&mut self, str: usize, note: i32, velocity: i32, art: i32, harm_node: i32) {
        let fretted = if harm_node != 0 { self.open_note(str) } else { note };
        let len_frac = self.len_frac_for(str, fretted);
        let gauge = self.gauge_of(str);
        let (bend, bend_range, tune, sr, humanize) = (self.bend, self.p.bend_range, self.p.tune, self.sr, self.p.humanize);
        let s = &mut self.s[str];
        s.artic = art; s.harm_node = harm_node;
        s.harm_left = if harm_node != 0 { (0.15 * sr) as i32 } else { 0 };
        s.vib_phase = 0.0; s.vib_time = 0.0; s.vib_rate_k = 1.0; s.vib_depth_k = 1.0;
        // Humanize: no two plucks land in quite the same place, with quite the same force.
        let h = (humanize / 100.0).clamp(0.0, 1.0);
        let mut r = [0.0f32; 4];
        for v in r.iter_mut() {
            s.rng = s.rng.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = (s.rng >> 8) as f32 / 8388608.0 - 1.0; // -1..1
        }
        s.feel = Feel { pluck_pos_k: 1.0 + 0.15 * h * r[0], bright_add: 8.0 * h * r[1], hard_add: 6.0 * h * r[2], release_k: 1.0 };
        let velocity = (velocity as f32 * (1.0 + 0.08 * h * r[3])).round().clamp(1.0, 127.0) as i32;
        s.note = note; s.key_down = true; s.sustained = false; s.velocity = velocity;
        s.hz = note_hz(fretted); s.hz_target = s.hz;
        s.semis_sm = (bend + s.bend) * bend_range + tune / 100.0;
        let sp = slot_params(&self.p, s.artic, s.harm_left, s.harm_node, &s.feel);
        s.str.note_on(&sp, s.hz, velocity, len_frac, gauge);
    }

    fn stop_other_strings(&mut self, keep: usize) {
        for i in 0..MAX_STRINGS {
            if i == keep { continue; }
            if !self.s[i].str.is_silent() && !self.s[i].str.is_choked() { self.finger_lift(i, 3); }
            self.s[i].key_down = false; self.s[i].sustained = false;
            self.s[i].str.choke();
        }
    }

    fn legato_to(&mut self, str: usize, note: i32, velocity: i32) {
        let mode = lr(self.p.legato_mode);
        let from = self.s[str].note;
        { let s = &mut self.s[str]; s.note = note; s.key_down = true; s.sustained = false; }
        let jump = (note - from).abs();
        if mode != LEGATO_SLIDE && jump >= 4 { let a = self.squeak_amt(); self.noise.squeak(jump as f32, a); }
        if mode == LEGATO_REPLUCK { self.pluck(str, note, velocity); return; }
        let len_frac = self.len_frac_for(str, note);
        let s = &mut self.s[str];
        s.hz_target = note_hz(note);
        let sp = slot_params(&self.p, s.artic, s.harm_left, s.harm_node, &s.feel);
        if mode == LEGATO_SLIDE {
            s.str.legato(&sp, s.hz, velocity, len_frac, 0);
        } else {
            s.hz = s.hz_target;
            s.str.legato(&sp, s.hz, velocity, len_frac, if note > from { 1 } else { 2 });
        }
    }

    fn held_remove_at(&mut self, i: usize) {
        self.held.copy_within(i + 1..self.nheld, i);
        self.held_vel.copy_within(i + 1..self.nheld, i);
        self.nheld -= 1;
    }
    fn held_push(&mut self, note: i32, velocity: i32) {
        if let Some(i) = self.held[..self.nheld].iter().position(|&h| h == note) { self.held_remove_at(i); }
        if self.nheld == MAX_HELD { self.held_remove_at(0); }
        self.held[self.nheld] = note; self.held_vel[self.nheld] = velocity; self.nheld += 1;
    }
    fn held_remove(&mut self, note: i32) {
        if let Some(i) = self.held[..self.nheld].iter().position(|&h| h == note) { self.held_remove_at(i); }
    }

    fn per_string(&self) -> bool { lr(self.p.midi_mode) == MIDI_PER_STRING }
    /// Channel per String: which string a MIDI channel (0-15) plays.
    fn channel_string(&self, channel: i32) -> Option<usize> {
        if !self.per_string() || channel < 0 { return None; }
        let idx = channel - (lr(self.p.midi_base_ch) - 1);
        let n = COUNT[self.set_of()];
        if idx < 0 || idx >= n { return None; }
        Some(if lr(self.p.midi_order) == ORDER_HIGH_FIRST { n - 1 - idx } else { idx } as usize)
    }

    /// Note on, on MIDI channel `channel` (0-15), or -1 for "any" (Omni).
    pub fn note_on_ch(&mut self, channel: i32, note: i32, velocity: i32) {
        if !self.per_string() { self.note_on(note, velocity); return; }
        if velocity > 0 && self.keyswitch(note, true) { return; }
        if velocity <= 0 { self.note_off_ch(channel, note); return; }
        if let Some(str) = self.channel_string(channel) { self.pluck(str, note, velocity); }
    }
    pub fn note_off_ch(&mut self, channel: i32, note: i32) { self.note_off_ch_vel(channel, note, 64); }
    /// Note off on a channel, with release velocity (0-127; 0 = not sent).
    pub fn note_off_ch_vel(&mut self, channel: i32, note: i32, release_vel: i32) {
        if !self.per_string() { self.note_off_vel(note, release_vel); return; }
        if self.keyswitch(note, false) { return; }
        if let Some(str) = self.channel_string(channel) {
            if self.s[str].note == note && self.s[str].key_down {
                self.release_vel = release_vel;
                self.release_slot(str);
                self.release_vel = 64;
            }
        }
    }

    /// One MIDI message (status byte with its channel).
    pub fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        let st = status & 0xF0;
        let ch = (status & 0x0F) as i32;
        let (d1, d2) = ((d1 & 0x7F) as i32, (d2 & 0x7F) as i32);
        if st == 0x90 { self.note_on_ch(ch, d1, d2); }
        else if st == 0x80 { self.note_off_ch_vel(ch, d1, d2); }
        else if st == 0xB0 { self.cc(d1, d2 as f32 / 127.0); }
        else if st == 0xE0 || st == 0xD0 {
            let v = if st == 0xE0 { ((d2 << 7 | d1) - 8192) as f32 / 8192.0 } else { d1 as f32 / 127.0 };
            if self.per_string() {
                let Some(str) = self.channel_string(ch) else { return };
                if st == 0xE0 { self.s[str].bend = v.max(-1.0); } else { self.s[str].pressure = v; }
            } else if st == 0xE0 { self.pitch_bend(v); } else { self.pressure = v; }
        }
    }

    /// Note on (Omni).
    pub fn note_on(&mut self, note: i32, velocity: i32) {
        if velocity <= 0 { self.note_off(note); return; }
        if self.keyswitch(note, true) { return; }
        if self.choose_articulation(velocity) == ART_HARMONIC {
            if let Some((hs, hn)) = self.harmonic_place(note) {
                if lr(self.p.play_mode) == PLAY_MONO {
                    self.held_push(note, velocity); self.stop_other_strings(hs); self.mono_string = hs as i32;
                }
                self.pluck_at(hs, note, velocity, ART_HARMONIC, hn);
                self.s[hs].note = note;
                return;
            }
        }
        if lr(self.p.play_mode) == PLAY_MONO {
            let ms = self.mono_string;
            let line = self.nheld > 0 && ms >= 0 && self.s[ms as usize].key_down && !self.s[ms as usize].str.is_silent();
            self.held_push(note, velocity);
            if line && self.reaches(ms as usize, note) { self.legato_to(ms as usize, note, velocity); return; }
            let (str, _) = self.place(note);
            self.stop_other_strings(str);
            self.pluck(str, note, velocity);
            self.mono_string = str as i32;
            return;
        }
        let (str, _) = self.place(note);
        self.pluck(str, note, velocity);
    }

    fn release_slot(&mut self, i: usize) {
        self.s[i].key_down = false;
        self.s[i].sustained = self.sustain;
        // A key let go fast is a hand that lifts (or damps) fast: a shorter release, a louder
        // lift-off; let go slowly, the note fades longer. 64 (and 0, "not sent") change nothing.
        let v = if self.release_vel <= 0 { 64 } else { self.release_vel.min(127) };
        self.s[i].feel.release_k = ((64 - v) as f32 / 48.0).exp2();
        if !self.s[i].sustained { self.finger_lift(i, 2); }
    }

    /// Note off with release velocity (0-127; 0 = not sent, like 64).
    pub fn note_off_vel(&mut self, note: i32, release_vel: i32) {
        self.release_vel = release_vel;
        self.note_off_any(note);
        self.release_vel = 64;
    }
    /// Note off (Omni).
    pub fn note_off(&mut self, note: i32) { self.note_off_vel(note, 64); }

    fn note_off_any(&mut self, note: i32) {
        if self.keyswitch(note, false) { return; }
        if lr(self.p.play_mode) == PLAY_MONO {
            self.held_remove(note);
            let ms = self.mono_string;
            if ms < 0 || self.s[ms as usize].note != note || !self.s[ms as usize].key_down { return; }
            let str = ms as usize;
            if self.nheld > 0 {
                let (back, vel) = (self.held[self.nheld - 1], self.held_vel[self.nheld - 1]);
                if self.reaches(str, back) { self.legato_to(str, back, vel); return; }
                let (ns, _) = self.place(back);
                self.stop_other_strings(ns);
                self.pluck(ns, back, vel);
                self.mono_string = ns as i32;
                return;
            }
            self.release_slot(str);
            return;
        }
        for i in 0..MAX_STRINGS {
            if self.s[i].note == note && self.s[i].key_down { self.release_slot(i); }
        }
    }

    pub fn all_notes_off(&mut self) {
        for s in self.s.iter_mut() { s.key_down = false; s.sustained = false; }
        self.nheld = 0;
    }

    /// A controller, value 0..1. 64 = sustain pedal; 120/123 = all sound/notes off.
    pub fn cc(&mut self, cc: i32, v: f32) {
        if !(0..=127).contains(&cc) { return; }
        if !v.is_finite() { return; }
        self.cc[cc as usize] = v;
        if cc == 64 {
            let down = v >= 0.5;
            if self.sustain && !down { for s in self.s.iter_mut() { s.sustained = false; } }
            self.sustain = down;
        } else if cc == 120 {
            for s in self.s.iter_mut() { s.str.choke(); }
            self.all_notes_off();
        } else if cc == 123 {
            self.all_notes_off();
        }
    }

    pub fn pitch_bend(&mut self, bend: f32) { if bend.is_finite() { self.bend = bend.clamp(-1.0, 1.0); } }
    pub fn set_pressure(&mut self, v: f32) { if v.is_finite() { self.pressure = v; } }
    /// The articulation a keyswitch latched (ART_*).
    pub fn articulation(&self) -> i32 { self.artic }

    /// Is `key` still sounding on any string (held, sustained, or ringing out)?
    pub fn key_sounding(&self, key: i32) -> bool {
        self.s.iter().any(|s| s.note == key && !s.str.is_silent())
    }

    /// Sympathetic resonance: each open string that isn't sounding is a light loop at its open
    /// pitch, driven by the bridge signal of the strings that are.
    fn sympathetic(&mut self, drive: &[f32], out_l: &mut [f32], out_r: &mut [f32], amt: f32) {
        let mut d = [0.0f32; MAX_STRINGS];
        let mut fb = [0.0f32; MAX_STRINGS];
        let mut on = [false; MAX_STRINGS];
        for i in 0..MAX_STRINGS {
            on[i] = (i as i32) < self.nstrings && self.s[i].str.is_silent();
            if !on[i] { self.sym_lp[i] = 0.0; continue; }
            let hz = 440.0 * ((self.open_note(i) as f32 - 69.0) / 12.0).exp2();
            d[i] = ((SYM_LEN - 4) as f32).min(self.sr / hz - 0.5);
            fb[i] = 10.0f32.powf(-3.0 / (4.0 * hz));
        }
        let in_k = 0.02 * amt;
        let out_k = 0.6 * amt * self.gain;
        let mut peak = 0.0f32;
        for k in 0..drive.len() {
            let mut y = 0.0f32;
            let w = self.sym_w;
            for i in 0..MAX_STRINGS {
                let l = &mut self.sym_line[i];
                if !on[i] { l[w] *= 0.99; continue; }
                let mut rp = w as f32 - d[i];
                if rp < 0.0 { rp += SYM_LEN as f32; }
                let i0 = rp as usize;
                let fr = rp - i0 as f32;
                let dv = l[i0] + fr * (l[(i0 + 1) & (SYM_LEN - 1)] - l[i0]);
                self.sym_lp[i] = 0.5 * (dv + self.sym_lp[i]);
                let lp = self.sym_lp[i];
                l[w] = fb[i] * lp + in_k * drive[k];
                peak = peak.max(l[w].abs());
                y += fb[i] * lp;
            }
            self.sym_w = (w + 1) & (SYM_LEN - 1);
            out_l[k] += y * out_k;
            out_r[k] += y * out_k;
        }
        // Rung out with nothing driving it (the caller checks): far below the 24-bit floor, so
        // clear the loops and stop running them until a string sounds again.
        if peak < 1e-9 && on.iter().take(self.nstrings as usize).all(|&o| o) {
            for l in self.sym_line.iter_mut() { l.fill(0.0); }
            self.sym_lp = [0.0; MAX_STRINGS];
            self.sym_idle = true;
        }
    }

    fn tone_stage(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let t = self.p.tone / 100.0;
        if t < 0.999 && any_displacement(&self.p.str) {
            let fc = 300.0 * 60.0f32.powf(t);
            let k = 1.0 - (-2.0 * 3.14159265f32 * fc / self.sr).exp();
            for (c, ch) in [&mut *out_l, &mut *out_r].into_iter().enumerate() {
                let mut z = self.tone_lp[c];
                for v in ch.iter_mut() { z += k * (*v - z); *v = z; }
                self.tone_lp[c] = if z.abs() < 1e-20 { 0.0 } else { z };
            }
        }
        if self.p.preamp < 0.5 { return; }
        let key = [self.p.eq_bass, self.p.eq_mid, self.p.eq_mid_freq, self.p.eq_treble, self.sr];
        if key.iter().zip(self.eq_key.iter()).any(|(a, b)| a.to_bits() != b.to_bits()) {
            self.eq_key = key;
            self.eq_c[0] = biquad_shelf(self.sr, 80.0, self.p.eq_bass, false);
            self.eq_c[1] = biquad_peak(self.sr, self.p.eq_mid_freq, self.p.eq_mid, 0.8);
            self.eq_c[2] = biquad_shelf(self.sr, 4000.0, self.p.eq_treble, true);
        }
        for b in 0..3 {
            let q = self.eq_c[b];
            for (c, ch) in [&mut *out_l, &mut *out_r].into_iter().enumerate() {
                let (mut z1, mut z2) = (self.eq_z[b][c][0], self.eq_z[b][c][1]);
                for v in ch.iter_mut() { // transposed direct form II
                    let x = *v;
                    let y = q[0] * x + z1;
                    z1 = q[1] * x - q[3] * y + z2;
                    z2 = q[2] * x - q[4] * y;
                    *v = y;
                }
                if z1.abs() < 1e-20 { z1 = 0.0; }
                if z2.abs() < 1e-20 { z2 = 0.0; }
                self.eq_z[b][c] = [z1, z2];
            }
        }
    }

    /// Renders stereo samples, added to out_l/out_r (which the caller clears).
    pub fn process(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        let mut pos = 0;
        while pos < n {
            let m = (n - pos).min(BLOCK);
            self.process_block(&mut out_l[pos..pos + m], &mut out_r[pos..pos + m]);
            pos += m;
        }
    }

    fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len();
        self.nstrings = COUNT[self.set_of()];
        let sr = self.sr;
        let bend_k = 1.0 - (-1.0 / (0.003 * sr)).exp();
        let src = lr(self.p.mute_src);
        let slide_k = 1.0 - (-3.0 / (self.p.slide_time.max(1.0) * 0.001 * sr)).exp();
        let target_gain = HEADROOM * 10.0f32.powf(self.p.volume / 20.0);
        let gain_k = 1.0 - (-1.0 / (0.01 * sr)).exp();

        // Vibrato. Sharp: a fretting finger pushes the string sideways, which can only raise its
        // pitch -- the pitch swings between the note and Depth above it, never below.
        // Centered: a sine around the note.
        let vmode = lr(self.p.vib_mode);
        let vsrc = lr(self.p.vib_src);
        let amt_k = 1.0 - (-1.0 / (0.01 * sr)).exp();
        let dt = 1.0 / sr;
        let vdelay = self.p.vib_delay * 0.001;
        let vfade = self.p.vib_fade * 0.001;
        let human = self.p.vib_humanize / 100.0;
        let sq_amt = self.squeak_amt();
        let src_val = |cc: &[f32; 128], s: i32, press: f32| -> f32 {
            if (0..128).contains(&s) { cc[s as usize] } else if s == 128 { press } else { 0.0 }
        };
        let mut k_last_vib_amt = (self.p.vib_amount / 100.0 + src_val(&self.cc, vsrc, self.pressure)).clamp(0.0, 1.0);

        let sym_amt = self.p.sympathetic / 100.0;
        let mut drive = [0.0f32; BLOCK];
        let p = &self.p;
        for i in 0..MAX_STRINGS {
            let s = &mut self.s[i];
            if s.str.is_silent() { continue; }
            let released = !s.key_down && !s.sustained;
            let semis = (self.bend + s.bend) * p.bend_range + p.tune / 100.0;
            let press = (self.pressure + s.pressure).min(1.0);
            let mute_ext = src_val(&self.cc, src, press);
            let vib_amt = (p.vib_amount / 100.0 + src_val(&self.cc, vsrc, press)).clamp(0.0, 1.0);
            let mut g = self.gain;
            let mut sm = s.semis_sm;
            let mut va = self.vib_amt_smooth;
            let mut sp = slot_params(p, s.artic, s.harm_left, s.harm_node, &s.feel);
            for k in 0..n {
                sm += (semis - sm) * bend_k;
                va += (vib_amt - va) * amt_k;
                let mut cents = 0.0f32;
                if vmode != VIB_OFF {
                    s.vib_time += dt;
                    let env = if s.vib_time <= vdelay { 0.0 } else if vfade > 0.0 { ((s.vib_time - vdelay) / vfade).min(1.0) } else { 1.0 };
                    let depth = p.vib_depth * va * env * s.vib_depth_k;
                    if depth > 0.0 {
                        let c = (6.2831853f32 * s.vib_phase).cos();
                        cents = if vmode == VIB_SHARP { depth * 0.5 * (1.0 - c) } else { depth * (6.2831853f32 * s.vib_phase).sin() };
                    }
                    s.vib_phase += p.vib_rate * s.vib_rate_k * dt;
                    if s.vib_phase >= 1.0 { // a new cycle: humanize its rate and depth a little
                        s.vib_phase -= 1.0;
                        s.rng = s.rng.wrapping_mul(1664525).wrapping_add(1013904223);
                        let r1 = (s.rng >> 8) as f32 / 16777216.0 - 0.5;
                        s.rng = s.rng.wrapping_mul(1664525).wrapping_add(1013904223);
                        let r2 = (s.rng >> 8) as f32 / 16777216.0 - 0.5;
                        s.vib_rate_k = 1.0 + 0.3 * human * r1;
                        s.vib_depth_k = 1.0 + 0.5 * human * r2;
                    }
                }
                let pitch_mult = (sm * (1.0 / 12.0) + cents * (1.0 / 1200.0)).exp2();
                if s.hz != s.hz_target {
                    let before = s.hz;
                    s.hz *= (s.hz_target / s.hz).powf(slide_k);
                    if (s.hz / s.hz_target - 1.0).abs() < 1e-5 { s.hz = s.hz_target; }
                    let speed = (s.hz / before).log2().abs() * 12.0 * sr;
                    let sq = self.noise.slide(i as i32, speed, sq_amt);
                    out_l[k] += sq * g; out_r[k] += sq * g;
                }
                if s.harm_left > 0 {
                    s.harm_left -= 1;
                    if s.harm_left == 0 { sp = slot_params(p, s.artic, s.harm_left, s.harm_node, &s.feel); }
                }
                // The fretting hand's share of the pitch (pitch bend, vibrato, not Tune) bends the
                // string for real: its tension changes (string.rs, set_bend).
                s.str.set_bend(sm - p.tune / 100.0 + cents * (1.0 / 100.0));
                let (_, l, r) = s.str.process(&sp, s.hz * pitch_mult, released, mute_ext);
                g += (target_gain - g) * gain_k;
                out_l[k] += l * g; out_r[k] += r * g;
                drive[k] += 0.5 * (l + r);
            }
            s.semis_sm = sm;
            if k_last_vib_amt < vib_amt { k_last_vib_amt = vib_amt; }
        }
        { // the event noises, at the output gain (heard through the pickups, before the tone stage)
            let mut tl = [0.0f32; BLOCK];
            let mut tr = [0.0f32; BLOCK];
            self.noise.process(&mut tl[..n], &mut tr[..n]);
            for k in 0..n { out_l[k] += tl[k] * self.gain; out_r[k] += tr[k] * self.gain; }
        }
        let sounding = self.s.iter().any(|s| !s.str.is_silent());
        if sounding { self.sym_idle = false; }
        if sym_amt > 0.0 && !self.sym_idle { self.sympathetic(&drive[..n], out_l, out_r, sym_amt); }
        // Silence in, filters at rest: the tone stage would only produce zeros.
        let quiet = out_l.iter().chain(out_r.iter()).all(|&v| v == 0.0)
            && self.tone_lp.iter().all(|&z| z == 0.0)
            && self.eq_z.iter().flatten().flatten().all(|&z| z == 0.0);
        if !quiet { self.tone_stage(out_l, out_r); }
        self.vib_amt_smooth += (k_last_vib_amt - self.vib_amt_smooth) * (1.0 - (1.0 - amt_k).powf(n as f32));
        self.gain += (target_gain - self.gain) * (1.0 - (1.0 - gain_k).powf(n as f32));
    }
}

fn biquad_shelf(sr: f32, f: f32, gain_db: f32, high: bool) -> [f32; 5] {
    let a = 10.0f32.powf(gain_db / 40.0);
    let w = 2.0 * 3.14159265f32 * f / sr;
    let (cw, sw) = (w.cos(), w.sin());
    let al = sw / 2.0 * 2.0f32.sqrt();
    let sa = 2.0 * a.sqrt() * al;
    let (b0, b1, b2, a0, a1, a2);
    if !high {
        b0 = a * ((a + 1.0) - (a - 1.0) * cw + sa); b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw); b2 = a * ((a + 1.0) - (a - 1.0) * cw - sa);
        a0 = (a + 1.0) + (a - 1.0) * cw + sa; a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw); a2 = (a + 1.0) + (a - 1.0) * cw - sa;
    } else {
        b0 = a * ((a + 1.0) + (a - 1.0) * cw + sa); b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw); b2 = a * ((a + 1.0) + (a - 1.0) * cw - sa);
        a0 = (a + 1.0) - (a - 1.0) * cw + sa; a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw); a2 = (a + 1.0) - (a - 1.0) * cw - sa;
    }
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

fn biquad_peak(sr: f32, f: f32, gain_db: f32, q: f32) -> [f32; 5] {
    let a = 10.0f32.powf(gain_db / 40.0);
    let w = 2.0 * 3.14159265f32 * f / sr;
    let al = w.sin() / (2.0 * q);
    let cw = w.cos();
    let a0 = 1.0 + al / a;
    [(1.0 + al * a) / a0, -2.0 * cw / a0, (1.0 - al * a) / a0, -2.0 * cw / a0, (1.0 - al / a) / a0]
}
