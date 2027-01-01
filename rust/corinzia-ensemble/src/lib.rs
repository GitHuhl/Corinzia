//! Corinzia Ensemble: Corinzia's built-in instruments, as a CLAP plugin.
//!
//! Tracks without a plugin play through it, in-process via [`entry`]; as a
//! cdylib it is also a regular `.clap` bundle any host can load, and the
//! test plugin of Corinzia's CLAP host. It also holds the built-in effects
//! ([`effects`]).
//!
//! Sixteen MIDI channels, each with its own sound, chosen by General MIDI
//! program (bank 1: string sections and choir; bank 128: the drum kit; see
//! [`patches`]). The sounds are calibrated against each other, so a score
//! is balanced with every fader at 0 dB ([`patches::trims`]).
//!
//! Controllers: CC1 the dynamic of held notes (hairpins), CC3 the playing
//! technique ([`voice::tech`]), CC9 the articulation ([`voice::articulation`]),
//! CC7 volume, CC11 expression, CC68 legato
//! (slurred notes join), CC120/123 all sound/notes off, pitch bend ±2
//! semitones.

#![allow(clippy::missing_safety_doc)]

use clap_sys::events::*;
use clap_sys::ext::audio_ports::*;
use clap_sys::ext::note_ports::*;
use clap_sys::ext::state::*;
use clap_sys::factory::plugin_factory::*;
use clap_sys::host::clap_host;
use clap_sys::id::CLAP_INVALID_ID;
use clap_sys::plugin::*;
use clap_sys::process::*;
use clap_sys::stream::*;
use clap_sys::version::CLAP_VERSION;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;

pub mod bass;
pub mod kit;
pub mod piano;
pub mod dsp;
pub mod effects;
pub mod hds_fx;
pub mod patches;
pub mod body;
pub mod bowed;
pub mod lanes;
mod bowed_tuning;
pub mod bowed_levels;
pub mod voice;

use voice::Voice;

pub const PLUGIN_ID: &CStr = c"org.corinzia.ensemble";
/// The controller giving how many players play a channel's part (a string
/// section's size, 1 to 32; 0: the sound's own).
pub const PLAYERS_CC: u8 = 86;
/// How long the next slurred note's move takes (`slide_value`), sent
/// before it by a player that knows the score; 0: the sound's own.
pub const SLIDE_CC: u8 = 88;

/// How many sources a section is heard from in the room: its second
/// output port ("Sources"), one mono channel each, carries what each desk
/// plays (see [`voice::source_of`]). Only a section's players spread:
/// everything else is heard from the main output alone, which carries
/// everything (the sources' sound included).
pub const SOURCES: usize = 8;

/// A slide's time (seconds) as [`SLIDE_CC`]'s value: 1 ms to about 245 ms
/// by sixteenths of an octave (1 and up; 0 is "the sound's own").
pub fn slide_value(seconds: f64) -> u8 {
    ((seconds.max(0.001) / 0.001).log2() * 16.0).round().clamp(1.0, 127.0) as u8
}

/// The next stroke's bow speed and pressure against the usual
/// (`pace_value`: 64 the usual, half to twice), sent at a stroke's first
/// note; and the next note's share of its vibrato (0..127).
pub const BOW_CC: u8 = 90;
pub const VIBRATO_CC: u8 = 91;
/// The string a coming note is played on, as a score's tablature has it:
/// `STRING_KEY_CC` names the note's key, then `STRING_CC` its string (1:
/// the highest; 0: the instrument's own choice). The note takes it.
pub const STRING_KEY_CC: u8 = 92;
pub const STRING_CC: u8 = 93;

/// A bow's pace (0.5..2) as [`BOW_CC`]'s value.
pub fn pace_value(pace: f64) -> u8 {
    (64.0 + 32.0 * pace.clamp(0.5, 2.0).log2()).round().clamp(0.0, 127.0) as u8
}

/// [`BOW_CC`]'s value as a pace.
pub fn pace_of(value: u8) -> f32 {
    ((value as f32 - 64.0) / 32.0).exp2()
}

/// [`SLIDE_CC`]'s value as seconds (`None`: the sound's own).
pub fn slide_seconds(value: u8) -> Option<f32> {
    (value > 0).then(|| 0.001 * (value as f32 / 16.0).exp2())
}

/// The id of the instrument this one replaced; projects that name it get this.
pub const OLD_PLUGIN_ID: &CStr = c"org.corinzia.sine";

pub struct Sync<T>(pub T);
unsafe impl<T> std::marker::Sync for Sync<T> {}

static FEATURES: Sync<[*const c_char; 4]> = Sync([c"instrument".as_ptr(), c"synthesizer".as_ptr(), c"stereo".as_ptr(), ptr::null()]);

static DESCRIPTOR: Sync<clap_plugin_descriptor> = Sync(clap_plugin_descriptor {
    clap_version: CLAP_VERSION,
    id: PLUGIN_ID.as_ptr(),
    name: c"Corinzia Ensemble".as_ptr(),
    vendor: c"Corinzia".as_ptr(),
    url: c"".as_ptr(),
    manual_url: c"".as_ptr(),
    support_url: c"".as_ptr(),
    version: c"0.3.2".as_ptr(),
    description: c"Synthesized orchestral, keyboard and percussion instruments".as_ptr(),
    features: &FEATURES.0 as *const _ as *const *const c_char,
});

/// The name the built-in instruments go by.
pub const NAME: &str = "Corinzia Ensemble";

const VOICES: usize = 48;
const STATE_MAGIC: &[u8; 4] = b"CZE1";

#[derive(Clone, Copy)]
struct Channel {
    program: u8,
    bank_msb: u8,
    bank_lsb: u8,
    patch: usize,
    /// CC1 once received: held notes follow it.
    dynamic: Option<f32>,
    technique: u8,
    /// The articulation controller (CC9), and a bowed line's next stroke.
    articulation: u8,
    down_bow: bool,
    legato: bool,
    expression: f32,
    volume: f32,
    /// Pitch bend in semitones (the usual ±2 range).
    bend: f32,
    /// The pedals' controllers (64 sustain, 66 sostenuto, 67 soft).
    pedals: [u8; 3],
    /// How many play its part (0: the sound's own).
    players: u8,
    /// The next slurred note's move (`SLIDE_CC`), if the player said.
    slide: Option<f32>,
    /// The next stroke's bow pace (`BOW_CC`, taken by the stroke's first
    /// note) and the next note's vibrato (`VIBRATO_CC`).
    bow: f32,
    vibrato: f32,
    /// The key named by the last `STRING_KEY_CC`, and each coming note's
    /// string by its key (`STRING_CC`; 0: none).
    string_key: u8,
    strings: [u8; 128],
}

impl Default for Channel {
    fn default() -> Self {
        Channel { program: 0, bank_msb: 0, bank_lsb: 0, patch: patches::patch_for(0, 0), dynamic: None, technique: 0, articulation: 0, down_bow: true, legato: false, expression: 1.0, volume: 1.0, bend: 0.0, pedals: [0; 3], players: 0, slide: None, bow: 1.0, vibrato: 1.0, string_key: 0, strings: [0; 128] }
    }
}

struct Synth {
    plugin: clap_plugin,
    host: *const clap_host,
    sample_rate: f64,
    gain: f32,
    channels: [Channel; 16],
    voices: Vec<Voice>,
    /// The bowed strings' players, shared by the voices.
    pool: voice::PlayerPool,
    /// The electric basses (GatorBass), one per channel playing one.
    basses: bass::BassPool,
    /// The pianos (unsampled-piano's engine), one per channel playing one.
    pianos: piano::PianoPool,
    /// The drum kits (StruckKit), one per channel playing one.
    kits: kit::KitPool,
    /// The kits' side (their stereo mix's), for the main output.
    side: Vec<f32>,
    clock: u64,
    trims: &'static [f32; patches::COUNT],
    scratch: Vec<f32>,
    /// Each source's stretch of a block, for one voice.
    desks: Vec<f32>,
}

impl Synth {
    unsafe fn from<'a>(p: *const clap_plugin) -> &'a mut Synth {
        &mut *((*p).plugin_data as *mut Synth)
    }

    fn new_voices(&mut self) {
        self.voices = (0..VOICES).map(|_| Voice::new(self.sample_rate)).collect();
        self.pool = voice::PlayerPool::new(self.sample_rate, voice::SOLOS, voice::GROUPS);
        self.basses = bass::BassPool::new(self.sample_rate, bass::BASSES);
        self.pianos = piano::PianoPool::new(self.sample_rate);
        self.pianos.prepare(piano::PIANOS);
        self.kits = kit::KitPool::new(self.sample_rate, kit::KITS);
        self.side = vec![0.0; 1024];
        self.scratch = vec![0.0; 1024];
        self.desks = vec![0.0; SOURCES * 1024];
    }

    fn note_on(&mut self, note_id: i32, port: i16, channel: i16, key: i16, velocity: f64) {
        self.clock += 1;
        let ch = (channel & 15).max(0) as usize;
        let c = self.channels[ch];
        let velocity = velocity.clamp(0.0, 1.0) as f32;
        // A slur: the line's held note moves on instead of a new attack.
        if c.legato {
            if let Some(v) = self.voices.iter_mut().filter(|v| v.active && !v.releasing && v.sustained && v.channel as usize == ch && v.patch == c.patch && v.key != key).max_by_key(|v| v.age) {
                if patches::PATCHES[c.patch].legato {
                    v.legato_to(note_id, key, velocity, self.clock);
                    if let Some(t) = c.slide {
                        v.slide_in(t);
                    }
                    // (The stroke goes on: its bow as it was.)
                    v.express(None, c.vibrato);
                    return;
                }
            }
        }
        // A free voice, else the oldest releasing one, else the oldest.
        let i = (0..self.voices.len())
            .find(|&i| !self.voices[i].active)
            .or_else(|| (0..self.voices.len()).filter(|&i| self.voices[i].releasing).min_by_key(|&i| self.voices[i].age))
            .unwrap_or_else(|| (0..self.voices.len()).min_by_key(|&i| self.voices[i].age).unwrap());
        let seed = self.clock as u32;
        // A note right after another on the instrument, still ringing: a
        // bow change or a new breath, not a start from silence.
        let follows = self.voices.iter().any(|v| v.is_ringing() && v.channel as usize == ch && v.patch == c.patch);
        self.voices[i].start(c.patch, c.technique, note_id, port, channel, key, velocity, c.dynamic, self.clock, seed);
        // The electric bass: the note on the channel's GatorBass.
        if let patches::Model::ElectricBass(style) = patches::PATCHES[c.patch].model {
            let ch16 = ch as i16;
            let b = self.basses.bind(ch16, c.patch, style, self.clock);
            self.voices[i].bass = b;
            match b.and_then(|b| self.basses.of(b, ch16)) {
                Some(inst) => {
                    inst.pitch_bend(c.bend / 2.0);
                    // On the string the score gives (1: the highest), else
                    // where GatorBass places it.
                    let string = std::mem::take(&mut self.channels[ch].strings[(key as usize).min(127)]);
                    let count = (0..6).take_while(|&i| inst.open_note(i) > 0).count() as i32;
                    if string > 0 && (string as i32) <= count {
                        inst.note_on_string(key as i32, bass::velocity(velocity), count - string as i32);
                    } else {
                        inst.note_on(key as i32, bass::velocity(velocity));
                    }
                }
                None => self.voices[i].active = false,
            }
            return;
        }
        // The drum kit: the hit on the channel's StruckKit (which chokes
        // an open hi-hat itself).
        if patches::PATCHES[c.patch].model == patches::Model::Kit {
            let ch16 = ch as i16;
            if let Some(kit) = self.kits.bind(ch16, c.patch, self.clock).and_then(|k| self.kits.of(k, ch16)) {
                kit.note_on16(key.clamp(0, 127) as u8, kit::velocity(velocity));
            }
            return;
        }
        // The piano: the note on the channel's engine.
        if patches::PATCHES[c.patch].model == patches::Model::Piano {
            let ch16 = ch as i16;
            let p = self.pianos.bind(ch16, c.patch, self.clock);
            self.voices[i].piano = p;
            match p.and_then(|p| self.pianos.of(p, ch16)) {
                Some(piano) => {
                    // The pedals as the channel has them, on an engine just taken.
                    for (cc, v) in [(64, c.pedals[0]), (66, c.pedals[1]), (67, c.pedals[2])] {
                        piano.pedal(cc, v);
                    }
                    piano.note_on(key, velocity);
                }
                None => self.voices[i].active = false,
            }
            return;
        }
        self.voices[i].express(Some(c.bow), c.vibrato);
        // The stroke: as written, else down and up by turns.
        use voice::articulation as a;
        let down = if c.articulation & a::DOWN_BOW != 0 {
            true
        } else if c.articulation & a::UP_BOW != 0 {
            false
        } else {
            c.down_bow
        };
        self.channels[ch].down_bow = !down;
        self.voices[i].articulate(c.articulation, down);
        // Bowed strings: physically modelled players, as many as the part
        // has (else the sound's own). With every player busy, the oldest
        // notes already ending give theirs up, then the oldest held.
        if self.voices[i].wants_players() {
            let n = if c.players > 0 { c.players as usize } else { patches::PATCHES[c.patch].unison.max(1) as usize };
            let mut seats = self.take_players(i, n);
            if seats.is_empty() {
                let mut order: Vec<usize> = (0..self.voices.len()).filter(|&o| o != i && self.voices[o].players() > 0).collect();
                order.sort_by_key(|&o| (!self.voices[o].releasing, self.voices[o].age));
                for o in order {
                    // Silenced, its players free.
                    self.voices[o].active = false;
                    seats = self.take_players(i, n);
                    if !seats.is_empty() {
                        break;
                    }
                }
            }
            self.voices[i].attach_players(seats, &mut self.pool, down);
        }
        if follows && self.voices[i].sustained {
            self.voices[i].connect();
        }
    }

    /// Seats for up to `n` players for voice `i`.
    fn take_players(&mut self, i: usize, n: usize) -> voice::Seats {
        let voices = &self.voices;
        self.pool.take(i as u32, n, |o, seat| voices.get(o as usize).is_some_and(|v| v.holds(seat)))
    }

    fn note_off(&mut self, note_id: i32, channel: i16, key: i16) {
        for v in self.voices.iter_mut().filter(|v| v.active && !v.releasing) {
            let by_id = note_id >= 0 && v.note_id == note_id;
            let by_key = note_id < 0 && (key < 0 || v.key == key) && (channel < 0 || v.channel == channel);
            if by_id || by_key {
                if let Some(inst) = v.bass.and_then(|b| self.basses.of(b, v.channel)) {
                    inst.note_off(v.key as i32);
                }
                if let Some(p) = v.piano.and_then(|p| self.pianos.of(p, v.channel)) {
                    p.note_off(v.key);
                }
                v.release();
            }
        }
    }

    /// The channel's drum kit, if it plays one.
    fn kit_on(&mut self, channel: i16) -> Option<&mut struckkit_dsp::kit::Instrument> {
        let c = self.channels.get(channel as usize)?;
        if patches::PATCHES[c.patch].model != patches::Model::Kit {
            return None;
        }
        self.kits.on(channel)
    }

    /// A choke: on a drum kit, a hand grabs the cymbal the key plays (it
    /// rings on through a plain note-off); anything else just stops.
    fn choke(&mut self, note_id: i32, channel: i16, key: i16) {
        if (0..16).contains(&channel) && key >= 0 {
            if let Some(kit) = self.kit_on(channel) {
                kit.choke(key as i32);
                return;
            }
        }
        self.note_off(note_id, channel, key);
    }

    fn control(&mut self, ch: usize, cc: u8, value: u8) {
        let x = value as f32 / 127.0;
        let c = &mut self.channels[ch];
        match cc {
            0 => c.bank_msb = value,
            32 => c.bank_lsb = value,
            1 => {
                c.dynamic = Some(x);
                for v in self.voices.iter_mut().filter(|v| v.active && v.sustained && v.channel as usize == ch) {
                    v.dyn_target = x;
                }
            }
            3 => {
                c.technique = value;
                for v in self.voices.iter_mut().filter(|v| v.active && !v.releasing && v.channel as usize == ch) {
                    v.set_technique(value);
                }
            }
            7 => c.volume = x,
            11 => c.expression = x,
            9 => c.articulation = value,
            68 => c.legato = value >= 64,
            PLAYERS_CC => c.players = value.min(voice::MAX_SECTION as u8),
            SLIDE_CC => c.slide = slide_seconds(value),
            BOW_CC => c.bow = pace_of(value),
            VIBRATO_CC => c.vibrato = value as f32 / 127.0,
            STRING_KEY_CC => c.string_key = value.min(127),
            STRING_CC => c.strings[c.string_key as usize] = value,
            64 | 66 | 67 => {
                c.pedals[match cc { 64 => 0, 66 => 1, _ => 2 }] = value;
                if let Some(p) = self.pianos.on(ch as i16) {
                    p.pedal(cc, value);
                }
            }
            // The hi-hat's pedal (0 open, 127 closed).
            4 => {
                if let Some(k) = self.kits.on(ch as i16) {
                    k.cc(4, x);
                }
            }
            120 | 123 => {
                if let Some(p) = self.pianos.on(ch as i16) {
                    p.all_notes_off();
                }
                if let Some(k) = self.kits.on(ch as i16) {
                    k.cc(cc as i32, 1.0);
                }
                for b in self.basses.basses.iter_mut().filter(|b| b.channel as usize == ch) {
                    if cc == 120 {
                        b.inst.cc(120, 1.0);
                    }
                    b.inst.all_notes_off();
                }
                for v in self.voices.iter_mut().filter(|v| v.active && v.channel as usize == ch) {
                    if cc == 120 {
                        v.active = false;
                    } else {
                        v.release();
                    }
                }
            }
            121 => {
                c.dynamic = None;
                c.technique = 0;
                c.articulation = 0;
                c.down_bow = true;
                c.legato = false;
                c.slide = None;
                c.strings = [0; 128];
                (c.bow, c.vibrato) = (1.0, 1.0);
                c.expression = 1.0;
                c.bend = 0.0;
                c.pedals = [0; 3];
                if let Some(p) = self.pianos.on(ch as i16) {
                    for cc in [64, 66, 67] {
                        p.pedal(cc, 0);
                    }
                }
            }
            _ => {}
        }
    }

    fn program(&mut self, ch: usize, program: u8) {
        let c = &mut self.channels[ch];
        c.program = program & 0x7f;
        let bank = ((c.bank_msb as u16) << 7) | c.bank_lsb as u16;
        c.patch = patches::patch_for(c.program, bank);
    }

    fn event(&mut self, h: *const clap_event_header) {
        unsafe {
            if (*h).space_id != CLAP_CORE_EVENT_SPACE_ID {
                return;
            }
            match (*h).type_ {
                CLAP_EVENT_NOTE_ON => {
                    let n = &*(h as *const clap_event_note);
                    self.note_on(n.note_id, n.port_index, n.channel, n.key, n.velocity);
                }
                CLAP_EVENT_NOTE_OFF => {
                    let n = &*(h as *const clap_event_note);
                    self.note_off(n.note_id, n.channel, n.key);
                }
                CLAP_EVENT_NOTE_CHOKE => {
                    let n = &*(h as *const clap_event_note);
                    self.choke(n.note_id, n.channel, n.key);
                }
                CLAP_EVENT_MIDI => {
                    let m = &*(h as *const clap_event_midi);
                    let (status, key, vel) = (m.data[0] & 0xF0, m.data[1] as i16, m.data[2]);
                    let ch = (m.data[0] & 0x0F) as usize;
                    match (status, vel) {
                        (0x90, v) if v > 0 => self.note_on(-1, m.port_index as i16, ch as i16, key, v as f64 / 127.0),
                        (0x80, _) | (0x90, _) => self.note_off(-1, ch as i16, key),
                        (0xB0, v) => self.control(ch, key as u8, v),
                        // Key pressure: the electronic kits' cymbal choke.
                        (0xA0, v) => {
                            if let Some(kit) = self.kit_on(ch as i16) {
                                kit.key_pressure(key as i32, v as f32 / 127.0);
                            }
                        }
                        (0xE0, msb) => {
                            let value = (key as u16 & 0x7f) | ((msb as u16 & 0x7f) << 7);
                            self.channels[ch].bend = (value as f32 - 8192.0) / 8192.0 * 2.0;
                        }
                        (0xC0, _) => self.program(ch, key as u8),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// Renders frames into the output buffers (mono, both sides).
    /// The next `left.len()` samples; `sources` (empty: not wanted) gets
    /// each source's share of the sections' players.
    fn render(&mut self, left: &mut [f32], right: &mut [f32], sources: &mut [&mut [f32]], out: *const clap_output_events, time: u32) {
        let n = left.len();
        if self.scratch.len() < n {
            self.scratch.resize(n, 0.0);
        }
        let spread = sources.len() == SOURCES;
        if spread && self.desks.len() < SOURCES * n {
            self.desks.resize(SOURCES * n, 0.0);
        }
        let trims = self.trims;
        self.render_basses(left, trims);
        if self.side.len() < n {
            self.side.resize(n, 0.0);
        }
        let side = &mut self.side[..n];
        side.fill(0.0);
        {
            let (gain, channels) = (self.gain, &self.channels);
            let srcs: &mut [&mut [f32]] = if spread { sources } else { &mut [] };
            self.kits.render(left, side, srcs, |ch, patch| {
                let c = channels[(ch & 15) as usize];
                gain * c.expression * c.volume * trims[patch]
            });
        }
        let (gain, channels) = (self.gain, &self.channels);
        self.pianos.render(left, |ch, patch| {
            let c = channels[(ch & 15) as usize];
            gain * c.expression * c.volume * trims[patch]
        });
        for v in self.voices.iter_mut().filter(|v| v.active) {
            let c = self.channels[(v.channel & 15).max(0) as usize];
            let buf = &mut self.scratch[..n];
            buf.fill(0.0);
            let alive = match v.bass {
                // An electric bass's note lasts as long as its string sounds.
                Some(b) => {
                    let sounding = self.basses.of(b, v.channel).is_some_and(|inst| inst.key_sounding(v.key as i32));
                    v.active = sounding || !v.releasing;
                    v.active
                }
                None => match v.piano {
                    // A piano's note lasts as long as its string sounds.
                    Some(p) => {
                        let sounding = self.pianos.of(p, v.channel).is_some_and(|p| p.key_sounding(v.key));
                        v.active = sounding || !v.releasing;
                        v.active
                    }
                    // A hit is over at once: its drum rings on in the kit.
                    None if patches::PATCHES[v.patch].model == patches::Model::Kit => {
                        v.active = false;
                        false
                    }
                    None if spread => {
                        let desks = &mut self.desks[..SOURCES * n];
                        desks.fill(0.0);
                        v.render_spread(buf, desks, c.bend, trims, &mut self.pool)
                    }
                    None => v.render_with(buf, c.bend, trims, &mut self.pool),
                },
            };
            let g = self.gain * c.expression * c.volume;
            for (l, x) in left.iter_mut().zip(buf.iter()) {
                *l += x * g;
            }
            if spread && v.players() > 1 {
                for (k, src) in sources.iter_mut().enumerate() {
                    for (o, x) in src.iter_mut().zip(&self.desks[k * n..(k + 1) * n]) {
                        *o += x * g;
                    }
                }
            }
            if !alive && !out.is_null() {
                // Tell the host the voice is gone.
                let end = clap_event_note {
                    header: clap_event_header { size: std::mem::size_of::<clap_event_note>() as u32, time, space_id: CLAP_CORE_EVENT_SPACE_ID, type_: CLAP_EVENT_NOTE_END, flags: 0 },
                    note_id: v.note_id,
                    port_index: v.port,
                    channel: v.channel,
                    key: v.key,
                    velocity: 0.0,
                };
                unsafe {
                    if let Some(push) = (*out).try_push {
                        push(out, &end.header);
                    }
                }
            }
        }
        right.copy_from_slice(left);
        // The kits' stereo mix.
        for ((l, r), s) in left.iter_mut().zip(right.iter_mut()).zip(&self.side[..n]) {
            *l += s;
            *r -= s;
        }
    }

    /// Adds the electric basses (mono, as the other sounds) to `out`.
    fn render_basses(&mut self, out: &mut [f32], trims: &[f32; patches::COUNT]) {
        let n = out.len();
        let pool = &mut self.basses;
        if pool.left.len() < n {
            pool.left.resize(n, 0.0);
            pool.right.resize(n, 0.0);
        }
        for b in pool.basses.iter_mut().filter(|b| b.channel >= 0) {
            let c = self.channels[(b.channel & 15) as usize];
            b.inst.pitch_bend(c.bend / 2.0);
            let (l, r) = (&mut pool.left[..n], &mut pool.right[..n]);
            l.fill(0.0);
            r.fill(0.0);
            b.inst.process(l, r);
            let g = 0.5 * self.gain * c.expression * c.volume * trims[b.patch];
            for ((o, a), b) in out.iter_mut().zip(l.iter()).zip(r.iter()) {
                *o += (a + b) * g;
            }
        }
    }
}

// ------------------------------------------------------------ plugin calls --
unsafe extern "C" fn init(_p: *const clap_plugin) -> bool {
    true
}
unsafe extern "C" fn destroy(p: *const clap_plugin) {
    drop(Box::from_raw((*p).plugin_data as *mut Synth));
}
unsafe extern "C" fn activate(p: *const clap_plugin, sr: f64, _min: u32, max: u32) -> bool {
    let s = Synth::from(p);
    s.sample_rate = sr;
    s.new_voices();
    // The largest block, so the audio thread never allocates.
    s.scratch = vec![0.0; (max as usize).max(1024)];
    s.desks = vec![0.0; SOURCES * (max as usize).max(1024)];
    s.side = vec![0.0; (max as usize).max(1024)];
    s.kits.reserve((max as usize).max(1024));
    true
}
unsafe extern "C" fn deactivate(_p: *const clap_plugin) {}
unsafe extern "C" fn start_processing(_p: *const clap_plugin) -> bool {
    true
}
unsafe extern "C" fn stop_processing(_p: *const clap_plugin) {}
unsafe extern "C" fn reset(p: *const clap_plugin) {
    let s = Synth::from(p);
    for v in s.voices.iter_mut() {
        v.active = false;
    }
    s.basses.reset();
    s.pianos.reset();
    s.kits.reset();
    for c in s.channels.iter_mut() {
        c.bend = 0.0;
        c.dynamic = None;
        c.legato = false;
        c.technique = 0;
        c.articulation = 0;
        c.down_bow = true;
        c.pedals = [0; 3];
    }
}

unsafe extern "C" fn process(p: *const clap_plugin, process: *const clap_process) -> clap_process_status {
    let s = Synth::from(p);
    let pr = &*process;
    if pr.audio_outputs_count == 0 || (*pr.audio_outputs).channel_count < 2 {
        return CLAP_PROCESS_ERROR;
    }
    let frames = pr.frames_count as usize;
    let chans = (*pr.audio_outputs).data32;
    let left = std::slice::from_raw_parts_mut(*chans, frames);
    let right = std::slice::from_raw_parts_mut(*chans.add(1), frames);
    left.fill(0.0);
    right.fill(0.0);
    // The sources, when the host asks for them (its second port).
    let srcs = if pr.audio_outputs_count >= 2 && (*pr.audio_outputs.add(1)).channel_count as usize == SOURCES { (*pr.audio_outputs.add(1)).data32 } else { std::ptr::null_mut() };
    // SAFETY: the host's buffers, `frames` long, none the same as another.
    let sources = |from: usize, to: usize| -> [&mut [f32]; SOURCES] { std::array::from_fn(|k| if srcs.is_null() { &mut [][..] } else { std::slice::from_raw_parts_mut((*srcs.add(k)).add(from), to - from) }) };
    if !srcs.is_null() {
        for src in sources(0, frames) {
            src.fill(0.0);
        }
    }
    let want = if srcs.is_null() { 0 } else { SOURCES };
    let events = pr.in_events;
    let count = if events.is_null() { 0 } else { (*events).size.map(|f| f(events)).unwrap_or(0) };
    // Sample-accurate: render up to each event, apply it, continue.
    let mut at = 0usize;
    for i in 0..count {
        let Some(h) = (*events).get.map(|g| g(events, i)) else { continue };
        if h.is_null() {
            continue;
        }
        let t = ((*h).time as usize).min(frames);
        if t > at {
            s.render(&mut left[at..t], &mut right[at..t], &mut sources(at, t)[..want], pr.out_events, t as u32);
            at = t;
        }
        s.event(h);
    }
    if at < frames {
        s.render(&mut left[at..], &mut right[at..], &mut sources(at, frames)[..want], pr.out_events, frames as u32 - 1);
    }
    if s.voices.iter().any(|v| v.active) {
        CLAP_PROCESS_CONTINUE
    } else {
        CLAP_PROCESS_SLEEP
    }
}

// ------------------------------------------------------------- extensions --
unsafe extern "C" fn audio_ports_count(_p: *const clap_plugin, is_input: bool) -> u32 {
    if is_input {
        0
    } else {
        2
    }
}
unsafe extern "C" fn audio_ports_get(_p: *const clap_plugin, index: u32, is_input: bool, info: *mut clap_audio_port_info) -> bool {
    if is_input || index > 1 {
        return false;
    }
    let i = &mut *info;
    if index == 1 {
        // A section's players by where they sit (see `SOURCES`).
        i.id = 1;
        write_name(&mut i.name, "Sources");
        i.flags = 0;
        i.channel_count = SOURCES as u32;
        i.port_type = std::ptr::null();
        i.in_place_pair = CLAP_INVALID_ID;
        return true;
    }
    i.id = 0;
    write_name(&mut i.name, "Output");
    i.flags = CLAP_AUDIO_PORT_IS_MAIN;
    i.channel_count = 2;
    i.port_type = CLAP_PORT_STEREO.as_ptr();
    i.in_place_pair = CLAP_INVALID_ID;
    true
}
static AUDIO_PORTS: clap_plugin_audio_ports = clap_plugin_audio_ports { count: Some(audio_ports_count), get: Some(audio_ports_get) };

unsafe extern "C" fn note_ports_count(_p: *const clap_plugin, is_input: bool) -> u32 {
    if is_input {
        1
    } else {
        0
    }
}
unsafe extern "C" fn note_ports_get(_p: *const clap_plugin, index: u32, is_input: bool, info: *mut clap_note_port_info) -> bool {
    if !is_input || index != 0 {
        return false;
    }
    let i = &mut *info;
    i.id = 0;
    i.supported_dialects = CLAP_NOTE_DIALECT_CLAP | CLAP_NOTE_DIALECT_MIDI;
    i.preferred_dialect = CLAP_NOTE_DIALECT_CLAP;
    write_name(&mut i.name, "Notes");
    true
}
static NOTE_PORTS: clap_plugin_note_ports = clap_plugin_note_ports { count: Some(note_ports_count), get: Some(note_ports_get) };

unsafe extern "C" fn state_save(p: *const clap_plugin, stream: *const clap_ostream) -> bool {
    let s = Synth::from(p);
    let mut bytes = STATE_MAGIC.to_vec();
    bytes.extend_from_slice(&s.gain.to_le_bytes());
    for c in &s.channels {
        bytes.extend_from_slice(&[c.program, c.bank_msb, c.bank_lsb]);
    }
    write_all(stream, &bytes)
}

/// Writes all of `bytes` to a CLAP stream.
pub(crate) unsafe fn write_all(stream: *const clap_ostream, bytes: &[u8]) -> bool {
    let Some(write) = (*stream).write else { return false };
    let mut done = 0;
    while done < bytes.len() {
        let n = write(stream, bytes[done..].as_ptr() as *const c_void, (bytes.len() - done) as u64);
        if n <= 0 {
            return false;
        }
        done += n as usize;
    }
    true
}

/// Reads a CLAP stream to its end.
pub(crate) unsafe fn read_all(stream: *const clap_istream) -> Option<Vec<u8>> {
    let read = (*stream).read?;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 64];
    loop {
        let n = read(stream, buf.as_mut_ptr() as *mut c_void, buf.len() as u64);
        if n < 0 {
            return None;
        }
        if n == 0 {
            return Some(bytes);
        }
        bytes.extend_from_slice(&buf[..n as usize]);
    }
}

unsafe extern "C" fn state_load(p: *const clap_plugin, stream: *const clap_istream) -> bool {
    let Some(bytes) = read_all(stream) else { return false };
    // Corinzia Sine's state ("CZS1": its gain) is taken too.
    if bytes.len() < 8 || (&bytes[..4] != STATE_MAGIC && &bytes[..4] != b"CZS1") {
        return false;
    }
    let s = Synth::from(p);
    s.gain = f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if &bytes[..4] == STATE_MAGIC {
        for (ch, c) in bytes[8..].as_chunks::<3>().0.iter().take(16).enumerate() {
            s.channels[ch].bank_msb = c[1] & 0x7f;
            s.channels[ch].bank_lsb = c[2] & 0x7f;
            s.program(ch, c[0]);
        }
    }
    true
}
static STATE: clap_plugin_state = clap_plugin_state { save: Some(state_save), load: Some(state_load) };

unsafe extern "C" fn get_extension(_p: *const clap_plugin, id: *const c_char) -> *const c_void {
    let id = CStr::from_ptr(id);
    if id == CLAP_EXT_AUDIO_PORTS {
        &AUDIO_PORTS as *const _ as *const c_void
    } else if id == CLAP_EXT_NOTE_PORTS {
        &NOTE_PORTS as *const _ as *const c_void
    } else if id == CLAP_EXT_STATE {
        &STATE as *const _ as *const c_void
    } else {
        ptr::null()
    }
}
unsafe extern "C" fn on_main_thread(_p: *const clap_plugin) {}

pub(crate) fn write_name(dst: &mut [c_char], s: &str) {
    let n = dst.len();
    for (d, b) in dst.iter_mut().take(n.saturating_sub(1)).zip(s.bytes()) {
        *d = b as c_char;
    }
    if let Some(end) = dst.get_mut(s.len().min(n.saturating_sub(1))) {
        *end = 0;
    }
}

/// Sets the output gain of an instance (tests and the built-in default).
pub unsafe fn set_gain(p: *const clap_plugin, gain: f32) {
    Synth::from(p).gain = gain;
}

// ------------------------------------------------------- factory and entry --
unsafe extern "C" fn factory_count(_f: *const clap_plugin_factory) -> u32 {
    7 + hds_fx::EFFECTS.len() as u32
}
unsafe extern "C" fn factory_descriptor(_f: *const clap_plugin_factory, index: u32) -> *const clap_plugin_descriptor {
    match index {
        0 => &DESCRIPTOR.0,
        1 => &effects::GAIN_DESCRIPTOR.0,
        2 => &effects::REVERB_DESCRIPTOR.0,
        3 => &effects::EQ_DESCRIPTOR.0,
        4 => &effects::LIMITER_DESCRIPTOR.0,
        5 => &effects::COMPRESSOR_DESCRIPTOR.0,
        6 => &effects::GATE_DESCRIPTOR.0,
        i => hds_fx::DESCRIPTORS.0.get(i as usize - 7).map_or(ptr::null(), |d| d as *const _),
    }
}
unsafe extern "C" fn factory_create(_f: *const clap_plugin_factory, host: *const clap_host, id: *const c_char) -> *const clap_plugin {
    if id.is_null() {
        return ptr::null();
    }
    let wanted = CStr::from_ptr(id);
    if wanted != PLUGIN_ID && wanted != OLD_PLUGIN_ID {
        let p = effects::create(host, wanted);
        return if p.is_null() { hds_fx::create(host, wanted) } else { p };
    }
    let synth = Box::into_raw(Box::new(Synth {
        plugin: clap_plugin {
            desc: &DESCRIPTOR.0,
            plugin_data: ptr::null_mut(),
            init: Some(init),
            destroy: Some(destroy),
            activate: Some(activate),
            deactivate: Some(deactivate),
            start_processing: Some(start_processing),
            stop_processing: Some(stop_processing),
            reset: Some(reset),
            process: Some(process),
            get_extension: Some(get_extension),
            on_main_thread: Some(on_main_thread),
        },
        host,
        sample_rate: 48000.0,
        gain: 1.0,
        channels: [Channel::default(); 16],
        voices: Vec::new(),
        pool: voice::PlayerPool::empty(),
        basses: bass::BassPool::empty(),
        pianos: piano::PianoPool::empty(),
        kits: kit::KitPool::empty(),
        side: Vec::new(),
        clock: 0,
        trims: {
            // Made here, on the main thread, never on the audio thread.
            for b in 0..body::BODIES as u8 {
                body::ready(b, false);
            }
            patches::trims()
        },
        scratch: Vec::new(),
        desks: Vec::new(),
    }));
    (*synth).new_voices();
    (*synth).plugin.plugin_data = synth as *mut c_void;
    let _ = (*synth).host;
    &(*synth).plugin
}
static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(factory_count),
    get_plugin_descriptor: Some(factory_descriptor),
    create_plugin: Some(factory_create),
};

unsafe extern "C" fn entry_init(_path: *const c_char) -> bool {
    true
}
unsafe extern "C" fn entry_deinit() {}
unsafe extern "C" fn entry_get_factory(id: *const c_char) -> *const c_void {
    if !id.is_null() && CStr::from_ptr(id) == CLAP_PLUGIN_FACTORY_ID {
        &FACTORY as *const _ as *const c_void
    } else {
        ptr::null()
    }
}

/// The CLAP entry point (exported for `.clap` bundles; the host also uses
/// it in-process for the built-in instrument).
#[allow(non_upper_case_globals)]
#[no_mangle]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(entry_init),
    deinit: Some(entry_deinit),
    get_factory: Some(entry_get_factory),
};

pub use clap_sys::entry::clap_plugin_entry;

/// The entry as a pointer, for in-process hosting.
pub fn entry() -> &'static clap_plugin_entry {
    &clap_entry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth() -> &'static mut Synth {
        unsafe { Synth::from(factory_create(ptr::null(), ptr::null(), PLUGIN_ID.as_ptr())) }
    }

    /// A violin section of `players` (or the solo violin) on channel 0.
    fn violins(s: &mut Synth, section: bool, players: u8) {
        if section {
            s.control(0, 0, (patches::SECTION_BANK >> 7) as u8);
            s.control(0, 32, (patches::SECTION_BANK & 0x7f) as u8);
        }
        s.program(0, 40);
        s.control(0, PLAYERS_CC, players);
    }

    fn render(s: &mut Synth, seconds: f32) -> Vec<f32> {
        let n = (s.sample_rate as f32 * seconds) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        for (lc, rc) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            s.render(lc, rc, &mut [], ptr::null(), 0);
        }
        l
    }


    fn db(x: &[f32]) -> f32 {
        10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).max(1e-20).log10()
    }

    #[test]
    fn the_electric_bass_plays_through_gatorbass_and_its_notes_end() {
        let s = synth();
        s.program(3, 33);
        s.note_on(1, 0, 3, 40, 0.7);
        let v = s.voices.iter().find(|v| v.active).unwrap();
        assert!(v.bass.is_some(), "on the channel's GatorBass");
        let x = render(s, 0.3);
        assert!(db(&x) > -60.0, "sounds: {:.1} dB", db(&x));
        s.note_off(1, 3, 40);
        let tail = render(s, 3.0);
        assert!(db(&tail[tail.len() - 4800..]) < db(&x) - 40.0, "stopped on release");
        assert!(s.voices.iter().all(|v| !v.active), "the note has ended");
    }

    #[test]
    fn the_electric_bass_plays_a_note_on_the_string_the_score_gives() {
        let s = synth();
        s.program(3, 33);
        // A1 (33): GatorBass's own choice is the open A string; the score
        // puts it on the E string (the 4th from the top), at the 5th fret.
        s.control(3, STRING_KEY_CC, 33);
        s.control(3, STRING_CC, 4);
        s.note_on(1, 0, 3, 33, 0.7);
        let b = s.voices.iter().find(|v| v.active).and_then(|v| v.bass).unwrap();
        let inst = s.basses.of(b, 3).unwrap();
        assert!(inst.s[0].note == 33 && inst.s[0].key_down, "on the E string");
        assert_eq!(s.channels[3].strings[33], 0, "taken by the note");
        // With nothing said, GatorBass places it.
        s.note_on(2, 0, 3, 38, 0.7);
        let inst = s.basses.of(b, 3).unwrap();
        assert!(inst.s.iter().any(|x| x.note == 38 && x.key_down));
    }

    #[test]
    fn the_piano_plays_through_its_engine_and_the_pedal_holds_it() {
        let s = synth();
        s.program(2, 0);
        s.note_on(1, 0, 2, 60, 0.7);
        assert!(s.voices.iter().find(|v| v.active).unwrap().piano.is_some(), "on the channel's piano");
        let x = render(s, 0.3);
        assert!(db(&x) > -60.0, "sounds: {:.1} dB", db(&x));
        // Pedal down, key up: the string rings on.
        s.control(2, 64, 127);
        s.note_off(1, 2, 60);
        let held = render(s, 1.0);
        assert!(db(&held[held.len() - 4800..]) > db(&x) - 30.0, "held by the pedal");
        assert!(s.voices.iter().any(|v| v.active), "still sounding");
        // Pedal up: damped, the note ends.
        s.control(2, 64, 0);
        let tail = render(s, 2.0);
        assert!(db(&tail[tail.len() - 4800..]) < db(&x) - 40.0, "damped when the pedal lifts");
        assert!(s.voices.iter().all(|v| !v.active), "the note has ended");
    }

    /// A section's players come out of the sources by desk, adding up to
    /// the whole; a soloist leaves them silent (heard from one point).
    #[test]
    fn a_section_is_heard_from_its_desks() {
        for (players, used) in [(12u8, 6usize), (1, 0)] {
            let s = synth();
            violins(s, players > 1, players);
            s.note_on(1, 0, 0, 67, 0.6);
            let n = 9600;
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            let mut src = vec![vec![0.0f32; n]; SOURCES];
            for c in 0..n / 64 {
                let (a, b) = (c * 64, c * 64 + 64);
                let mut parts: Vec<&mut [f32]> = src.iter_mut().map(|v| &mut v[a..b]).collect();
                s.render(&mut l[a..b], &mut r[a..b], &mut parts, ptr::null(), 0);
            }
            let heard = src.iter().filter(|v| db(v) > -80.0).count();
            assert_eq!(heard, used, "{players} players");
            if used > 0 {
                let sum: Vec<f32> = (0..n).map(|f| src.iter().map(|v| v[f]).sum()).collect();
                let err: Vec<f32> = (0..n).map(|f| sum[f] - l[f]).collect();
                assert!(db(&err) < db(&l) - 80.0, "the desks add up to the whole");
                // Each desk its own: its players' own tuning and timing.
                assert!(db(&(0..n).map(|f| src[0][f] - src[1][f]).collect::<Vec<_>>()) > db(&src[0]) - 10.0);
            }
        }
    }

    #[test]
    fn a_section_plays_with_as_many_players_as_it_has() {
        // Over several notes: one note's sum of a few players is a throw of
        // the dice (their tuning and timing are each their own).
        let mut levels = Vec::new();
        for players in [4u8, 14] {
            let mut power = 0.0;
            for key in [62i16, 64, 66, 67, 69, 71, 72, 74] {
                let s = synth();
                violins(s, true, players);
                s.note_on(1, 0, 0, key, 0.6);
                let v = s.voices.iter().find(|v| v.active).unwrap();
                assert_eq!(v.players(), players as usize, "physically modelled players");
                let x = render(s, 0.8);
                power += 10f32.powf(db(&x[x.len() / 2..]) / 10.0);
            }
            levels.push(10.0 * power.log10());
        }
        // More players, louder: as their number, not in step with it.
        let more = levels[1] - levels[0];
        let expected = 10.0 * (14.0f32 / 4.0).log10();
        assert!((more - expected).abs() < 2.0, "14 players against 4: {more:+.1} dB (about {expected:+.1})");
    }

    #[test]
    fn with_every_player_busy_the_oldest_ending_notes_give_theirs_up() {
        let s = synth();
        violins(s, true, 32);
        // Four notes of 32 players fill the pool; the first two end.
        for (i, key) in [57i16, 62, 67, 71].into_iter().enumerate() {
            s.note_on(i as i32, 0, 0, key, 0.6);
        }
        s.note_off(0, 0, 57);
        s.note_off(1, 0, 62);
        render(s, 0.05);
        // A fifth: the oldest ending note gives way, the held ones sound on.
        s.note_on(4, 0, 0, 76, 0.6);
        let playing: Vec<&Voice> = s.voices.iter().filter(|v| v.active).collect();
        assert!(playing.iter().all(|v| v.physical && v.players() > 0), "every note on its players");
        assert!(playing.iter().any(|v| v.key == 76) && playing.iter().any(|v| v.key == 67) && playing.iter().any(|v| v.key == 71));
        assert!(!playing.iter().any(|v| v.key == 57), "the oldest ending note gave way");
        assert!(db(&render(s, 0.3)) > -80.0);
    }

    /// Prints what whole string sections cost through the synth, player for
    /// player (run by hand, in release): the share of one core a second of
    /// sound takes.
    #[test]
    #[ignore]
    fn cost_of_string_sections() {
        // (violins I, violins II, violas, cellos, basses), notes per part.
        for (label, sizes, notes) in [
            ("chamber 6/5/4/3/2, one note each", [6u8, 5, 4, 3, 2], 1usize),
            ("full 16/14/12/10/8, one note each", [16, 14, 12, 10, 8], 1),
            ("full 16/14/12/10/8, divisi a 2", [16, 14, 12, 10, 8], 2),
            ("full 16/14/12/10/8, divisi a 3", [16, 14, 12, 10, 8], 3),
        ] {
            let s = synth();
            let programs = [40u8, 40, 41, 42, 43];
            let mut asked = 0;
            for (ch, (&n, &prog)) in sizes.iter().zip(programs.iter()).enumerate() {
                let c = ch as i16;
                s.control(ch, 0, (patches::SECTION_BANK >> 7) as u8);
                s.control(ch, 32, (patches::SECTION_BANK & 0x7f) as u8);
                s.program(ch, prog);
                s.control(ch, PLAYERS_CC, n);
                for k in 0..notes {
                    let key = 48 + 7 * (4 - c) + 4 * k as i16;
                    s.note_on((ch as i32) * 8 + k as i32, 0, c, key, 0.7);
                    asked += n as usize;
                }
            }
            render(s, 0.2);
            let seated: usize = s.voices.iter().filter(|v| v.active).map(|v| v.players()).sum();
            let seconds = 4.0;
            let t = std::time::Instant::now();
            let x = render(s, seconds);
            let took = t.elapsed().as_secs_f64() / seconds as f64;
            println!("{label}: {seated} of {asked} players seated, {:.1}% of a core ({:.2} ms a player-second; {:.1} dB)", took * 100.0, took * 1000.0 / seated.max(1) as f64, db(&x));
        }
    }
}

#[cfg(test)]
mod techniques {
    use super::*;
    use voice::tech;

    fn synth() -> &'static mut Synth {
        unsafe { Synth::from(factory_create(ptr::null(), ptr::null(), PLUGIN_ID.as_ptr())) }
    }

    fn section(s: &mut Synth) {
        s.control(0, 0, (patches::SECTION_BANK >> 7) as u8);
        s.control(0, 32, (patches::SECTION_BANK & 0x7f) as u8);
        s.program(0, 40);
        s.control(0, PLAYERS_CC, 8);
        s.control(0, 1, 79);
    }

    fn render(s: &mut Synth, seconds: f32) -> Vec<f32> {
        let n = (s.sample_rate as f32 * seconds) as usize;
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        for (lc, rc) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
            s.render(lc, rc, &mut [], ptr::null(), 0);
        }
        l
    }

    /// What the player says of a note (bow, vibrato, a slur's move) is
    /// what the voice plays; a slurred note keeps its stroke's bow.
    #[test]
    fn the_players_word_reaches_the_voice() {
        let s = synth();
        section(s);
        s.control(0, BOW_CC, pace_value(0.8));
        s.control(0, VIBRATO_CC, 0);
        s.note_on(1, 0, 0, 69, 0.6);
        let v = s.voices.iter().find(|v| v.active).unwrap();
        assert!((v.bow_pace() - 0.8).abs() < 0.02 && v.vib_share() == 0.0);
        s.control(0, 68, 127);
        s.control(0, BOW_CC, pace_value(1.25));
        s.control(0, VIBRATO_CC, 127);
        s.control(0, SLIDE_CC, slide_value(0.09));
        s.note_on(2, 0, 0, 78, 0.6);
        let v = s.voices.iter().find(|v| v.active && v.key == 78).unwrap();
        assert!((v.bow_pace() - 0.8).abs() < 0.02, "the stroke goes on");
        assert!(v.vib_share() == 1.0 && (v.glide_seconds() - 0.09).abs() < 0.005);
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// The level every 5 ms.
    fn envelope(x: &[f32]) -> Vec<f32> {
        x.chunks(240).map(rms).collect()
    }

    #[test]
    fn arco_pizz_tremolo_and_back_each_on_the_players_in_their_technique() {
        let s = synth();
        section(s);
        let mut out = Vec::new();
        for (i, (t, name)) in [(tech::ORD, "arco"), (tech::PIZZ, "pizz."), (tech::TREM, "trem."), (tech::COL_LEGNO, "col legno"), (tech::HARMONICS, "harmonics"), (tech::ORD, "arco")].into_iter().enumerate() {
            s.control(0, 3, t);
            s.note_on(i as i32, 0, 0, 69, 0.62);
            let v = s.voices.iter().filter(|v| v.active && !v.releasing).max_by_key(|v| v.age).unwrap();
            assert!(v.physical && v.players() == 8, "{name}: on its players");
            assert_eq!(v.technique(), t, "{name}");
            assert_eq!(v.plucked(), matches!(t, tech::PIZZ | tech::COL_LEGNO), "{name}: plucked or bowed");
            let x = render(s, 0.6);
            s.note_off(i as i32, 0, 69);
            assert!(rms(&x) > 1e-4, "{name}: sounds");
            out.extend(x);
        }
        // No click at any change: no 5 ms step jumps out of its neighbours.
        let d: Vec<f32> = out.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        let typical = rms(&d);
        assert!(d.iter().all(|&x| x < 25.0 * typical), "a click: {} against {typical}", d.iter().fold(0.0f32, |m, &x| m.max(x)));
    }

    #[test]
    fn a_pizzicato_dies_away_and_a_bowed_note_holds() {
        for (t, holds) in [(tech::ORD, true), (tech::PIZZ, false)] {
            let s = synth();
            section(s);
            s.control(0, 3, t);
            s.note_on(1, 0, 0, 62, 0.62);
            let e = envelope(&render(s, 1.5));
            let (early, late) = (e[10..30].iter().cloned().fold(0.0, f32::max), e[250..290].iter().sum::<f32>() / 40.0);
            if holds {
                assert!(late > 0.5 * early, "arco holds: {late} against {early}");
            } else {
                assert!(late < 0.3 * early, "pizz. dies away: {late} against {early}");
            }
        }
    }

    #[test]
    fn a_tremolo_comes_in_quick_strokes() {
        let s = synth();
        s.program(0, 40); // one player: the strokes are clear
        s.control(0, 1, 79);
        s.control(0, 3, tech::TREM);
        s.note_on(1, 0, 0, 69, 0.62);
        let e = envelope(&render(s, 2.0));
        // Strokes: the level dips at each change of bow; count them over a second.
        let e = &e[100..300];
        let mean = e.iter().sum::<f32>() / e.len() as f32;
        let dips = e.windows(2).filter(|w| w[0] >= 0.7 * mean && w[1] < 0.7 * mean).count();
        assert!((8..=16).contains(&dips), "{dips} strokes a second");
        // Arco on the same pitch: steady.
        let s = synth();
        s.program(0, 40);
        s.control(0, 1, 79);
        s.note_on(1, 0, 0, 69, 0.62);
        let e = envelope(&render(s, 2.0));
        let e = &e[100..300];
        let mean = e.iter().sum::<f32>() / e.len() as f32;
        assert!(e.windows(2).filter(|w| w[0] >= 0.7 * mean && w[1] < 0.7 * mean).count() <= 2, "arco is steady");
    }

    #[test]
    fn a_new_technique_leaves_an_ending_note_as_it_was() {
        let s = synth();
        section(s);
        s.note_on(1, 0, 0, 69, 0.62);
        render(s, 0.3);
        s.note_off(1, 0, 69);
        s.control(0, 3, tech::TREM);
        s.note_on(2, 0, 0, 72, 0.62);
        let ending = s.voices.iter().find(|v| v.active && v.releasing).unwrap();
        assert_eq!(ending.technique(), tech::ORD, "its tail is not tremolo");
        let new = s.voices.iter().find(|v| v.active && !v.releasing).unwrap();
        assert_eq!(new.technique(), tech::TREM);
    }
}

#[cfg(test)]
mod demo {
    use super::*;
    use voice::tech;

    /// Writes a demo of the strings' techniques and a slurred phrase:
    /// CORINZIA_DEMO=file.wav cargo test --release -p corinzia-ensemble write_techniques -- --ignored
    #[test]
    #[ignore]
    fn write_techniques() {
        let Ok(path) = std::env::var("CORINZIA_DEMO") else { return };
        let mut all = Vec::new();
        for section in [true, false] {
            let s = unsafe { Synth::from(factory_create(ptr::null(), ptr::null(), PLUGIN_ID.as_ptr())) };
            if section {
                s.control(0, 0, (patches::SECTION_BANK >> 7) as u8);
                s.control(0, 32, (patches::SECTION_BANK & 0x7f) as u8);
            }
            s.program(0, 40);
            s.control(0, PLAYERS_CC, 8);
            s.control(0, 1, 85);
            let mut id = 0;
            let mut play = |s: &mut Synth, t: u8, keys: &[i16], secs: f32, out: &mut Vec<f32>| {
                s.control(0, 3, t);
                for &k in keys {
                    id += 1;
                    s.note_on(id, 0, 0, k, 0.7);
                    let n = (48000.0 * secs) as usize;
                    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
                    for (lc, rc) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
                        s.render(lc, rc, &mut [], ptr::null(), 0);
                    }
                    s.note_off(id, 0, k);
                    out.extend(l);
                }
            };
            for t in [tech::ORD, tech::PIZZ, tech::TREM, tech::COL_LEGNO, tech::HARMONICS, tech::ORD] {
                play(s, t, &[67, 71, 74, 79], 0.45, &mut all);
            }
            // A slur: the players' fingers each in their own time.
            s.control(0, 68, 127);
            play(s, tech::ORD, &[69, 71, 72, 74, 76, 77, 79, 81], 0.35, &mut all);
            s.control(0, 68, 0);
            play(s, tech::ORD, &[], 0.0, &mut all);
            let n = 48000;
            let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
            for (lc, rc) in l.chunks_mut(64).zip(r.chunks_mut(64)) {
                s.render(lc, rc, &mut [], ptr::null(), 0);
            }
            all.extend(l);
        }
        let peak = all.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
        let mut bytes = Vec::new();
        let data = (all.len() * 2) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        // Size, PCM, mono, rate, bytes a second, block, bits.
        bytes.extend_from_slice(&16u32.to_le_bytes());
        for v in [1u16, 1] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for v in [48000u32, 96000] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for v in [2u16, 16] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for x in all {
            bytes.extend_from_slice(&((x / peak * 0.5 * 32767.0) as i16).to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }
}
