//! Every GatorBass parameter in one table: its stable id, its key (for state files and --set),
//! its display name and group, its range and default, and how its value reads. The CLAP plugin,
//! the standalone and saved state all go through this table, so they can't disagree.
//!
//! Ids and keys are stable: append new parameters with new ids, never renumber or reuse one
//! (they are the CLAP param ids and the state-file keys).

use crate::string::StringParams;
use std::ffi::CStr;
use std::mem::offset_of;

pub const SET_BASS4: i32 = 0;
pub const SET_BASS5: i32 = 1;
pub const SET_BASS6: i32 = 2;
pub const SET_GUITAR6: i32 = 3;
pub const SET_COUNT: i32 = 4;
pub const PLAY_POLY: i32 = 0;
pub const PLAY_MONO: i32 = 1;
pub const LEGATO_HAMMER: i32 = 0;
pub const LEGATO_SLIDE: i32 = 1;
pub const LEGATO_REPLUCK: i32 = 2;
pub const MIDI_OMNI: i32 = 0;
pub const MIDI_PER_STRING: i32 = 1;
pub const ORDER_LOW_FIRST: i32 = 0;
pub const ORDER_HIGH_FIRST: i32 = 1;
pub const ART_NORMAL: i32 = 0;
pub const ART_FINGER: i32 = 1;
pub const ART_PICK: i32 = 2;
pub const ART_SLAP: i32 = 3;
pub const ART_POP: i32 = 4;
pub const ART_MUTED: i32 = 5;
pub const ART_HARMONIC: i32 = 6;
pub const ART_DEAD: i32 = 7;
pub const ART_COUNT: i32 = 8;
/// Vibrato: Off, Sharp (a fretting finger: only ever raises the pitch), Centered.
pub const VIB_OFF: i32 = 0;
pub const VIB_SHARP: i32 = 1;
pub const VIB_CENTERED: i32 = 2;
pub const TUNING_STANDARD: i32 = 0;
pub const TUNING_DROP: i32 = 1;
pub const TUNING_HALF_DOWN: i32 = 2;
pub const TUNING_WHOLE_DOWN: i32 = 3;
pub const TUNING_CUSTOM: i32 = 4;

/// Everything a GatorBass patch is. `#[repr(C)]`, all f32: the C side (`gb_params.h`) declares
/// the same struct.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub str: StringParams,     // the strings' sound (shared by every string)
    pub string_set: f32,       // SET_*
    pub string_pick: f32,      // 0 = Auto, 1-6 = play on that string (1 = lowest)
    pub play_mode: f32,        // PLAY_*
    pub legato_mode: f32,      // LEGATO_*
    pub slide_time: f32,       // 10-1000 ms
    pub bend_range: f32,       // 0-48 semitones
    pub tune: f32,             // -100..100 cents
    pub mute_src: f32,         // -1 none, 0-127 CC, 128 channel aftertouch
    pub volume: f32,           // -60..+12 dB
    pub tuning: f32,           // TUNING_*
    pub string_note: [f32; 6], // Custom tuning: each string's open note (MIDI)
    pub vib_mode: f32,         // VIB_*
    pub vib_rate: f32,         // 0.5-12 Hz
    pub vib_depth: f32,        // 0-200 cents
    pub vib_amount: f32,       // 0-100 %
    pub vib_src: f32,          // -1 none, 0-127 CC, 128 aftertouch
    pub vib_delay: f32,        // 0-2000 ms
    pub vib_fade: f32,         // 0-2000 ms
    pub vib_humanize: f32,     // 0-100
    pub midi_mode: f32,        // MIDI_*
    pub midi_base_ch: f32,     // 1-16
    pub midi_order: f32,       // ORDER_*
    pub ks_on: f32,            // 0/1
    pub ks_base: f32,          // MIDI note of the first keyswitch
    pub pop_vel: f32,          // 1-128 (128 = off)
    pub ghost_vel: f32,        // 0-127 (0 = off)
    pub tone: f32,             // 0-100
    pub preamp: f32,           // 0/1
    pub eq_bass: f32,          // -15..15 dB
    pub eq_mid: f32,           // -15..15 dB
    pub eq_mid_freq: f32,      // 200-2000 Hz
    pub eq_treble: f32,        // -15..15 dB
    pub squeak: f32,           // 0-100
    pub finger_noise: f32,     // 0-100
    pub sympathetic: f32,      // 0-100
    pub humanize: f32,         // 0-100: each note's pluck varies a little (position, force, tone)
}

const NFLOATS: usize = std::mem::size_of::<Params>() / 4;
const _: () = assert!(std::mem::size_of::<Params>() == NFLOATS * 4);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    Number = 0, // plain number
    Percent,    // "18%"
    Seconds,    // "250 ms" / "4.00 s"
    Ms,         // "120 ms"
    Hz,         // "3.5 kHz"
    Cents,      // "+1.5 c"
    Db,         // "-6.0 dB"
    Semi,       // "2 st"
    Choice,     // one of `choices`
    Node,       // "Off" / "1/3"
    Source,     // "Off" / "CC 7" / "Mod Wheel" / "Aftertouch"
    Note,       // "E1" (MIDI note, 60 = C4)
}

pub struct ParamInfo {
    pub id: u32,
    pub key: &'static CStr,
    pub name: &'static CStr,
    pub group: &'static CStr,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub stepped: bool,
    pub fmt: Fmt,
    pub choices: &'static [&'static CStr],
    pub offset: usize, // byte offset into Params
}

impl ParamInfo {
    pub fn key_str(&self) -> &'static str { self.key.to_str().unwrap_or("") }
    pub fn name_str(&self) -> &'static str { self.name.to_str().unwrap_or("") }
    pub fn group_str(&self) -> &'static str { self.group.to_str().unwrap_or("") }
}

const STATE_HEADER: &str = "GatorBass 1";

const EXCITERS: &[&CStr] = &[c"Pluck", c"Pick", c"Hammer", c"Noise", c"Bow", c"Slap", c"Pop"];
const PICKUP_TYPES: &[&CStr] = &[c"Displacement", c"Single Coil", c"Humbucker", c"Split Coil"];
const PICKUP2_TYPES: &[&CStr] = &[c"Same as Bridge", c"Displacement", c"Single Coil", c"Humbucker", c"Split Coil"];
const STRING_TYPES: &[&CStr] = &[c"Roundwound", c"Halfwound", c"Flatwound", c"Nylon"];
const STRING_SETS: &[&CStr] = &[c"Bass 4 (EADG)", c"Bass 5 (BEADG)", c"Bass 6 (BEADGC)", c"Guitar (EADGBE)"];
const STRING_PICKS: &[&CStr] = &[c"Auto", c"1", c"2", c"3", c"4", c"5", c"6"];
const PLAY_MODES: &[&CStr] = &[c"Poly", c"Mono"];
const LEGATO_MODES: &[&CStr] = &[c"Hammer-on", c"Slide", c"Re-pluck"];
const VIB_MODES: &[&CStr] = &[c"Off", c"Sharp", c"Centered"];
const OFF_ON: &[&CStr] = &[c"Off", c"On"];
const MIDI_MODES: &[&CStr] = &[c"Omni", c"Channel per String"];
const MIDI_ORDERS: &[&CStr] = &[c"Lowest string first", c"Highest string first"];
const TUNINGS: &[&CStr] = &[c"Standard", c"Drop", c"Half Down", c"Whole Down", c"Custom"];
const NONE: &[&CStr] = &[];

macro_rules! s { ($f:ident) => { offset_of!(Params, str) + offset_of!(StringParams, $f) }; }
macro_rules! i { ($f:ident) => { offset_of!(Params, $f) }; }
macro_rules! p {
    ($id:expr, $key:expr, $name:expr, $group:expr, $min:expr, $max:expr, $def:expr, $st:expr, $fmt:ident, $ch:expr, $off:expr) => {
        ParamInfo { id: $id, key: $key, name: $name, group: $group, min: $min as f32, max: $max as f32,
                    def: $def as f32, stepped: $st, fmt: Fmt::$fmt, choices: $ch, offset: $off }
    };
}
const SN: usize = offset_of!(Params, string_note);

pub static PARAMS: &[ParamInfo] = &[
    p!(1, c"exciter", c"Exciter", c"Excitation", 0, 6, 0, true, Choice, EXCITERS, s!(exciter)),
    p!(2, c"exc_hardness", c"Hardness", c"Excitation", 0, 100, 55, false, Number, NONE, s!(exc_hardness)),
    p!(3, c"exc_bright", c"Brightness", c"Excitation", 0, 100, 55, false, Number, NONE, s!(exc_bright)),
    p!(4, c"exc_vel_bright", c"Velocity > Brightness", c"Excitation", 0, 100, 50, false, Number, NONE, s!(exc_vel_bright)),
    p!(5, c"exc_noise", c"Attack Noise", c"Excitation", 0, 100, 8, false, Number, NONE, s!(exc_noise)),
    p!(6, c"pluck_pos", c"Plucking Position", c"Excitation", 1, 50, 14, false, Percent, NONE, s!(pluck_pos)),
    p!(7, c"bow_pressure", c"Bow Pressure", c"Excitation", 0, 100, 50, false, Number, NONE, s!(bow_pressure)),
    p!(8, c"bow_speed", c"Bow Speed", c"Excitation", 0, 100, 50, false, Number, NONE, s!(bow_speed)),

    p!(10, c"decay", c"Decay", c"String", 0.05f32, 30, 9, false, Seconds, NONE, s!(decay)),
    p!(11, c"damping", c"Damping", c"String", 0, 100, 45, false, Number, NONE, s!(damping)),
    p!(12, c"decay_keytrack", c"Decay Key Track", c"String", 0, 100, 40, false, Number, NONE, s!(decay_keytrack)),
    p!(13, c"release", c"Release", c"String", 0.01f32, 10, 0.08f32, false, Seconds, NONE, s!(release)),
    p!(14, c"stiffness", c"Stiffness", c"String", 0, 100, 25, false, Number, NONE, s!(stiffness)),
    p!(15, c"nonlinear", c"Tension", c"String", 0, 100, 20, false, Number, NONE, s!(nonlinear)),
    p!(16, c"string_type", c"String Type", c"String", 0, 3, 0, true, Choice, STRING_TYPES, s!(string_type)),
    p!(17, c"string_age", c"String Age", c"String", 0, 100, 0, false, Number, NONE, s!(string_age)),

    p!(20, c"pickup_type", c"Bridge Pickup Type", c"Pickups", 0, 3, 2, true, Choice, PICKUP_TYPES, s!(pickup_type)),
    p!(21, c"pickup_pos", c"Bridge Pickup", c"Pickups", 1, 50, 8, false, Percent, NONE, s!(pickup_pos)),
    p!(22, c"pickup2_pos", c"Neck Pickup", c"Pickups", 1, 50, 22, false, Percent, NONE, s!(pickup2_pos)),
    p!(23, c"pickup_mix", c"Pickup Blend", c"Pickups", 0, 100, 50, false, Number, NONE, s!(pickup_mix)),
    p!(24, c"pickup_res", c"Pickup Resonance", c"Pickups", 500, 8000, 3000, false, Hz, NONE, s!(pickup_res)),
    p!(25, c"pickup_q", c"Resonance Peak", c"Pickups", 0, 100, 35, false, Number, NONE, s!(pickup_q)),
    p!(26, c"pickup2_type", c"Neck Pickup Type", c"Pickups", 0, 4, 0, true, Choice, PICKUP2_TYPES, s!(pickup2_type)),
    p!(27, c"pickup_height", c"Pickup Height", c"Pickups", 0, 100, 40, false, Number, NONE, s!(pickup_height)),

    p!(30, c"mute", c"Palm Mute", c"Muting", 0, 100, 0, false, Number, NONE, s!(mute)),
    p!(31, c"mute_src", c"Mute Source", c"Muting", -1, 128, -1, true, Source, NONE, i!(mute_src)),

    p!(40, c"harmonic_node", c"Harmonic", c"Touch", 0, 9, 0, true, Node, NONE, s!(harmonic_node)),
    p!(41, c"harmonic_amt", c"Harmonic Touch", c"Touch", 0, 100, 50, false, Number, NONE, s!(harmonic_amt)),
    p!(42, c"buzz", c"Fret Buzz", c"Touch", 0, 100, 0, false, Number, NONE, s!(buzz)),

    p!(50, c"pol_detune", c"Polarization Detune", c"Character", 0, 20, 0.6f32, false, Cents, NONE, s!(pol_detune)),
    p!(51, c"pol_coupling", c"Polarization Coupling", c"Character", 0, 100, 4, false, Number, NONE, s!(pol_coupling)),
    p!(52, c"pol_width", c"Stereo Width", c"Character", 0, 100, 0, false, Number, NONE, s!(pol_width)),
    p!(53, c"body", c"Body", c"Character", 0, 100, 0, false, Number, NONE, s!(body)),
    p!(54, c"body_size", c"Body Size", c"Character", 0, 100, 50, false, Number, NONE, s!(body_size)),

    p!(60, c"string_set", c"String Set", c"Instrument", 0, 3, 0, true, Choice, STRING_SETS, i!(string_set)),
    p!(61, c"string_pick", c"String", c"Instrument", 0, 6, 0, true, Choice, STRING_PICKS, i!(string_pick)),
    p!(62, c"play_mode", c"Play Mode", c"Instrument", 0, 1, 1, true, Choice, PLAY_MODES, i!(play_mode)),
    p!(63, c"legato_mode", c"Legato", c"Instrument", 0, 2, 0, true, Choice, LEGATO_MODES, i!(legato_mode)),
    p!(64, c"legato_amt", c"Hammer-on Tap", c"Instrument", 0, 100, 50, false, Number, NONE, s!(legato_amt)),
    p!(65, c"slide_time", c"Slide Time", c"Instrument", 10, 1000, 120, false, Ms, NONE, i!(slide_time)),
    p!(66, c"bend_range", c"Bend Range", c"Instrument", 0, 48, 2, true, Semi, NONE, i!(bend_range)),
    p!(67, c"tune", c"Tune", c"Instrument", -100, 100, 0, false, Cents, NONE, i!(tune)),
    p!(68, c"volume", c"Volume", c"Instrument", -60, 12, 0, false, Db, NONE, i!(volume)),

    p!(70, c"tuning", c"Tuning", c"Tuning", 0, 4, 0, true, Choice, TUNINGS, i!(tuning)),
    p!(71, c"string1_note", c"String 1 (lowest)", c"Tuning", 0, 127, 28, true, Note, NONE, SN),
    p!(72, c"string2_note", c"String 2", c"Tuning", 0, 127, 33, true, Note, NONE, SN + 4),
    p!(73, c"string3_note", c"String 3", c"Tuning", 0, 127, 38, true, Note, NONE, SN + 8),
    p!(74, c"string4_note", c"String 4", c"Tuning", 0, 127, 43, true, Note, NONE, SN + 12),
    p!(75, c"string5_note", c"String 5", c"Tuning", 0, 127, 48, true, Note, NONE, SN + 16),
    p!(76, c"string6_note", c"String 6", c"Tuning", 0, 127, 53, true, Note, NONE, SN + 20),

    p!(80, c"vib_mode", c"Vibrato", c"Vibrato", 0, 2, 1, true, Choice, VIB_MODES, i!(vib_mode)),
    p!(81, c"vib_rate", c"Vibrato Rate", c"Vibrato", 0.5f32, 12, 5.5f32, false, Hz, NONE, i!(vib_rate)),
    p!(82, c"vib_depth", c"Vibrato Depth", c"Vibrato", 0, 200, 40, false, Cents, NONE, i!(vib_depth)),
    p!(83, c"vib_amount", c"Vibrato Amount", c"Vibrato", 0, 100, 0, false, Percent, NONE, i!(vib_amount)),
    p!(84, c"vib_src", c"Vibrato Source", c"Vibrato", -1, 128, 1, true, Source, NONE, i!(vib_src)),
    p!(85, c"vib_delay", c"Vibrato Delay", c"Vibrato", 0, 2000, 0, false, Ms, NONE, i!(vib_delay)),
    p!(86, c"vib_fade", c"Vibrato Fade-in", c"Vibrato", 0, 2000, 150, false, Ms, NONE, i!(vib_fade)),
    p!(87, c"vib_humanize", c"Vibrato Humanize", c"Vibrato", 0, 100, 30, false, Number, NONE, i!(vib_humanize)),

    p!(90, c"midi_mode", c"MIDI Mode", c"MIDI", 0, 1, 0, true, Choice, MIDI_MODES, i!(midi_mode)),
    p!(91, c"midi_base_ch", c"First String Channel", c"MIDI", 1, 16, 1, true, Number, NONE, i!(midi_base_ch)),
    p!(100, c"ks_on", c"Keyswitches", c"Articulation", 0, 1, 1, true, Choice, OFF_ON, i!(ks_on)),
    p!(101, c"ks_base", c"Keyswitch Start", c"Articulation", 0, 120, 12, true, Note, NONE, i!(ks_base)),
    p!(102, c"pop_vel", c"Slap to Pop Velocity", c"Articulation", 1, 128, 128, true, Number, NONE, i!(pop_vel)),
    p!(103, c"ghost_vel", c"Ghost Note Velocity", c"Articulation", 0, 127, 0, true, Number, NONE, i!(ghost_vel)),
    p!(110, c"tone", c"Tone", c"Tone", 0, 100, 100, false, Number, NONE, i!(tone)),
    p!(111, c"preamp", c"Active Preamp", c"Tone", 0, 1, 0, true, Choice, OFF_ON, i!(preamp)),
    p!(112, c"eq_bass", c"Bass", c"Tone", -15, 15, 0, false, Db, NONE, i!(eq_bass)),
    p!(113, c"eq_mid", c"Mid", c"Tone", -15, 15, 0, false, Db, NONE, i!(eq_mid)),
    p!(114, c"eq_mid_freq", c"Mid Frequency", c"Tone", 200, 2000, 500, false, Hz, NONE, i!(eq_mid_freq)),
    p!(115, c"eq_treble", c"Treble", c"Tone", -15, 15, 0, false, Db, NONE, i!(eq_treble)),
    p!(120, c"squeak", c"Fret Squeak", c"Noises", 0, 100, 35, false, Number, NONE, i!(squeak)),
    p!(121, c"finger_noise", c"Finger Noise", c"Noises", 0, 100, 35, false, Number, NONE, i!(finger_noise)),
    p!(122, c"sympathetic", c"Sympathetic", c"Noises", 0, 100, 20, false, Number, NONE, i!(sympathetic)),
    p!(123, c"humanize", c"Humanize", c"Instrument", 0, 100, 30, false, Number, NONE, i!(humanize)),
    p!(92, c"midi_order", c"Channel Order", c"MIDI", 0, 1, 1, true, Choice, MIDI_ORDERS, i!(midi_order)),
];

pub fn by_id(id: u32) -> Option<&'static ParamInfo> { PARAMS.iter().find(|p| p.id == id) }
pub fn by_key(key: &str) -> Option<&'static ParamInfo> { PARAMS.iter().find(|p| p.key_str() == key) }
pub fn index_of(info: &ParamInfo) -> usize {
    PARAMS.iter().position(|p| std::ptr::eq(p, info)).unwrap_or(0)
}

impl Params {
    fn floats(&self) -> &[f32; NFLOATS] {
        // SAFETY: Params is #[repr(C)] and made only of f32 fields (checked above).
        unsafe { &*(self as *const Params as *const [f32; NFLOATS]) }
    }
    fn floats_mut(&mut self) -> &mut [f32; NFLOATS] {
        // SAFETY: as above.
        unsafe { &mut *(self as *mut Params as *mut [f32; NFLOATS]) }
    }
    pub fn get(&self, info: &ParamInfo) -> f32 { self.floats()[info.offset / 4] }
    pub fn slot(&mut self, info: &ParamInfo) -> &mut f32 { &mut self.floats_mut()[info.offset / 4] }

    /// Sets a parameter, clamped (and rounded when stepped).
    pub fn set(&mut self, info: &ParamInfo, value: f32) {
        let mut v = if value.is_finite() { value } else { info.def };
        if v < info.min { v = info.min; }
        if v > info.max { v = info.max; }
        if info.stepped { v = v.round(); }
        *self.slot(info) = v;
    }
    /// Sets by key; false for an unknown key.
    pub fn set_key(&mut self, key: &str, value: f32) -> bool {
        match by_key(key) { Some(i) => { self.set(i, value); true } None => false }
    }
    pub fn get_key(&self, key: &str) -> Option<f32> { by_key(key).map(|i| self.get(i)) }

    /// Bit-for-bit equality.
    pub fn same_bits(&self, o: &Params) -> bool {
        self.floats().iter().zip(o.floats().iter()).all(|(a, b)| a.to_bits() == b.to_bits())
    }

    /// State: "key=value" lines under a "GatorBass <version>" header line.
    pub fn save(&self) -> String {
        let mut s = String::with_capacity(2048);
        s.push_str(STATE_HEADER);
        s.push('\n');
        for p in PARAMS {
            // Shortest text that reads back to the same f32 (the C side wrote %.9g: same values).
            s.push_str(p.key_str());
            s.push('=');
            s.push_str(&format!("{}", self.get(p)));
            s.push('\n');
        }
        s
    }

    /// Loads saved state: unknown keys are ignored and missing ones keep their defaults.
    pub fn load(text: &str) -> Option<Params> {
        if !text.starts_with("GatorBass ") { return None; }
        let mut loaded = Params::default();
        for line in text.split('\n').skip(1) {
            if line.is_empty() || line.len() >= 160 { continue; }
            if let Some(eq) = line.find('=') {
                let v = strtof_prefix(&line[eq + 1..]).map(|(v, _)| v).unwrap_or(0.0);
                loaded.set_key(&line[..eq], v);
            }
        }
        Some(loaded)
    }
}

impl Default for Params {
    fn default() -> Self {
        // SAFETY: all-zero bits are a valid Params (only f32 fields).
        let mut p: Params = unsafe { std::mem::zeroed() };
        p.str = StringParams::default();
        for info in PARAMS { p.set(info, info.def); }
        p
    }
}

/// Parses the longest leading float (after spaces/tabs), like strtof: returns (value, bytes used).
pub(crate) fn strtof_prefix(t: &str) -> Option<(f32, usize)> {
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() && (b[i] == b' ' || (b'\t'..=b'\r').contains(&b[i])) { i += 1; }
    let start = i;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') { i += 1; }
    let rest = &t[i..];
    for word in ["infinity", "inf", "nan"] {
        if rest.len() >= word.len() && rest[..word.len()].eq_ignore_ascii_case(word) {
            let end = i + word.len();
            return t[start..end].parse::<f32>().ok().map(|v| (v, end));
        }
    }
    let digits_start = i;
    while i < b.len() && b[i].is_ascii_digit() { i += 1; }
    let mut nd = i - digits_start;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() { i += 1; }
        nd += i - f0;
    }
    if nd == 0 { return None; }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') { j += 1; }
        let e0 = j;
        while j < b.len() && b[j].is_ascii_digit() { j += 1; }
        if j > e0 { i = j; }
    }
    let mut s = &t[start..i];
    if s.ends_with('.') && s.len() > 1 { s = &s[..s.len() - 1]; }
    let s = s.strip_prefix('+').unwrap_or(s);
    let s = if let Some(r) = s.strip_prefix("-.") { format!("-0.{}", r) } else if let Some(r) = s.strip_prefix('.') { format!("0.{}", r) } else { s.to_string() };
    s.parse::<f32>().ok().map(|v| (v, i))
}

fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// "E1", "F#2", "Bb0", "c4" -> MIDI note (60 = C4).
fn parse_note_name(t: &str) -> Option<f32> {
    const BASE: [i32; 7] = [9, 11, 0, 2, 4, 5, 7]; // A B C D E F G
    let b = t.as_bytes();
    let c = (*b.first()?).to_ascii_uppercase();
    if !(b'A'..=b'G').contains(&c) { return None; }
    let mut note = BASE[(c - b'A') as usize];
    let mut i = 1;
    if b.get(i) == Some(&b'#') { note += 1; i += 1; } else if b.get(i) == Some(&b'b') { note -= 1; i += 1; }
    let rest = t[i..].trim_start();
    let oct: i64 = rest.parse().ok()?; // the whole rest must be the octave (strtol + *end == 0)
    Some(((oct + 1) * 12 + note as i64) as f32)
}

/// Formats a value for display ("18%", "Slap", ...).
pub fn format(info: &ParamInfo, v: f32) -> String {
    let r = |x: f32| x.round() as i32;
    match info.fmt {
        Fmt::Percent => format!("{}%", r(v)),
        Fmt::Seconds => if v < 1.0 { format!("{} ms", r(v * 1000.0)) } else { format!("{:.2} s", v) },
        Fmt::Ms => format!("{} ms", r(v)),
        Fmt::Hz => if v >= 1000.0 { format!("{:.2} kHz", v / 1000.0) } else if v < 20.0 { format!("{:.1} Hz", v) } else { format!("{} Hz", r(v)) },
        Fmt::Cents => format!("{:+.1} c", v),
        Fmt::Db => format!("{:+.1} dB", v),
        Fmt::Semi => format!("{} st", r(v)),
        Fmt::Choice => {
            let i = r(v - info.min);
            let count = (info.max - info.min) as i32 + 1;
            let i = if i < 0 { 0 } else if i >= count { count - 1 } else { i };
            info.choices[i as usize].to_str().unwrap_or("").to_string()
        }
        Fmt::Node => { let n = r(v); if n < 2 { "Off".into() } else { format!("1/{}", n) } }
        Fmt::Source => match r(v) {
            c if c < 0 => "Off".into(),
            128 => "Aftertouch".into(),
            1 => "Mod Wheel".into(),
            2 => "Breath".into(),
            4 => "Foot".into(),
            11 => "Expression".into(),
            c => format!("CC {}", c),
        },
        Fmt::Note => {
            const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
            let n = r(v);
            format!("{}{}", NAMES[n.rem_euclid(12) as usize], n / 12 - 1)
        }
        Fmt::Number => format!("{:.1}", v),
    }
}

/// Parses display text back into a value (a choice label, or a number with or without its unit).
pub fn parse(info: &ParamInfo, text: &str) -> Option<f32> {
    let mut text = text.trim_start_matches(' ');
    if info.fmt == Fmt::Note {
        if let Some(v) = parse_note_name(text) { return Some(v); }
    }
    if info.fmt == Fmt::Choice && !text.is_empty() {
        let count = (info.max - info.min) as i32 + 1;
        for i in 0..count {
            if starts_with_ci(info.choices[i as usize].to_str().unwrap_or(""), text) { return Some(info.min + i as f32); }
        }
    }
    if info.fmt == Fmt::Source || info.fmt == Fmt::Node {
        if text.eq_ignore_ascii_case("off") { return Some(if info.fmt == Fmt::Source { -1.0 } else { 0.0 }); }
        if info.fmt == Fmt::Source && starts_with_ci(text, "after") { return Some(128.0); }
        if info.fmt == Fmt::Source && starts_with_ci(text, "cc") { text = &text[2..]; }
        if info.fmt == Fmt::Node && text.starts_with("1/") { text = &text[2..]; }
    }
    let (mut v, used) = strtof_prefix(text)?;
    let end = text[used..].trim_start_matches(' ');
    if info.fmt == Fmt::Seconds && starts_with_ci(end, "ms") { v /= 1000.0; }
    if info.fmt == Fmt::Hz && (end.starts_with('k') || end.starts_with('K')) { v *= 1000.0; }
    Some(v)
}
