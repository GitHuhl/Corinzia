//! The C interface (declared in `src/engine/gb_string.h`, `src/instrument/gb_params.h` and
//! `src/instrument/gb_instrument.h`): what the C CLAP plugin, the standalone and the C tests link
//! against. Built as a static library (`make` runs cargo).
//!
//! `GbParams` / `GbStringParams` are shared structs (`#[repr(C)]` here, the same declaration in
//! C); `GbInstrument` and `GbString` are opaque on the C side.
//!
//! Every pointer argument must be valid (non-null, from the matching constructor), as with the
//! former C functions.
#![allow(clippy::missing_safety_doc)]

use crate::instrument::{Instrument, MAX_STRINGS};
use crate::params::{self, Fmt, ParamInfo, Params, PARAMS};
use crate::string::{GbString, StringParams};
use std::ffi::{c_char, c_int, c_uint, CStr};
use std::sync::OnceLock;

// ---------- Parameter table ----------

/// C view of a parameter (`GbParamInfo` in gb_params.h).
#[repr(C)]
pub struct CParamInfo {
    pub id: c_uint,
    pub key: *const c_char,
    pub name: *const c_char,
    pub group: *const c_char,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub stepped: bool,
    pub fmt: Fmt,
    pub choices: *const *const c_char,
    pub offset: usize,
}

struct Table {
    rows: Vec<CParamInfo>,
    _choices: Vec<Vec<*const c_char>>, // keeps the choice pointer arrays alive
}
// SAFETY: the table is built once and never changed; every pointer points at 'static data.
unsafe impl Send for Table {}
unsafe impl Sync for Table {}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let choices: Vec<Vec<*const c_char>> =
            PARAMS.iter().map(|p| p.choices.iter().map(|c| c.as_ptr()).collect()).collect();
        let rows = PARAMS.iter().zip(choices.iter()).map(|(p, ch)| CParamInfo {
            id: p.id, key: p.key.as_ptr(), name: p.name.as_ptr(), group: p.group.as_ptr(),
            min: p.min, max: p.max, def: p.def, stepped: p.stepped, fmt: p.fmt,
            choices: if ch.is_empty() { std::ptr::null() } else { ch.as_ptr() },
            offset: p.offset,
        }).collect();
        Table { rows, _choices: choices }
    })
}

/// The Rust row behind a C row (the tables are in the same order).
unsafe fn rust_info(info: *const CParamInfo) -> &'static ParamInfo {
    let base = table().rows.as_ptr();
    let i = (info as usize - base as usize) / std::mem::size_of::<CParamInfo>();
    &PARAMS[i.min(PARAMS.len() - 1)]
}

unsafe fn cstr<'a>(s: *const c_char) -> &'a str { CStr::from_ptr(s).to_str().unwrap_or("") }

/// Copies `s` into a C buffer of `n` bytes (truncated, NUL-terminated, like snprintf); returns
/// the full length.
unsafe fn put(s: &str, buf: *mut c_char, n: usize) -> usize {
    if !buf.is_null() && n > 0 {
        let m = s.len().min(n - 1);
        std::ptr::copy_nonoverlapping(s.as_ptr(), buf as *mut u8, m);
        *buf.add(m) = 0;
    }
    s.len()
}

#[no_mangle]
pub extern "C" fn gb_params_table() -> *const CParamInfo { table().rows.as_ptr() }
#[no_mangle]
pub extern "C" fn gb_params_count() -> c_int { PARAMS.len() as c_int }

#[no_mangle]
pub extern "C" fn gb_param_by_id(id: c_uint) -> *const CParamInfo {
    match PARAMS.iter().position(|p| p.id == id) { Some(i) => &table().rows[i], None => std::ptr::null() }
}
#[no_mangle]
pub unsafe extern "C" fn gb_param_by_key(key: *const c_char) -> *const CParamInfo {
    let k = cstr(key);
    match PARAMS.iter().position(|p| p.key_str() == k) { Some(i) => &table().rows[i], None => std::ptr::null() }
}
#[no_mangle]
pub unsafe extern "C" fn gb_param_ptr(p: *mut Params, info: *const CParamInfo) -> *mut f32 {
    (*p).slot(rust_info(info)) as *mut f32
}
#[no_mangle]
pub unsafe extern "C" fn gb_params_default(p: *mut Params) { *p = Params::default(); }
#[no_mangle]
pub unsafe extern "C" fn gb_param_set(p: *mut Params, info: *const CParamInfo, value: f32) {
    (*p).set(rust_info(info), value);
}
#[no_mangle]
pub unsafe extern "C" fn gb_param_set_key(p: *mut Params, key: *const c_char, value: f32) -> bool {
    (*p).set_key(cstr(key), value)
}
#[no_mangle]
pub unsafe extern "C" fn gb_param_format(info: *const CParamInfo, value: f32, buf: *mut c_char, n: usize) {
    put(&params::format(rust_info(info), value), buf, n);
}
#[no_mangle]
pub unsafe extern "C" fn gb_param_parse(info: *const CParamInfo, text: *const c_char, out: *mut f32) -> bool {
    match params::parse(rust_info(info), cstr(text)) { Some(v) => { *out = v; true } None => false }
}
#[no_mangle]
pub unsafe extern "C" fn gb_params_save(p: *const Params, buf: *mut c_char, n: usize) -> usize {
    put(&(*p).save(), buf, n)
}
#[no_mangle]
pub unsafe extern "C" fn gb_params_load(p: *mut Params, text: *const c_char) -> bool {
    match Params::load(&CStr::from_ptr(text).to_string_lossy()) { Some(l) => { *p = l; true } None => false }
}

// ---------- String ----------

#[no_mangle]
pub unsafe extern "C" fn gb_string_default_params(sp: *mut StringParams) { *sp = StringParams::default(); }
#[no_mangle]
pub extern "C" fn gb_string_new(sample_rate: f32, seed: c_uint) -> *mut GbString {
    Box::into_raw(GbString::new(sample_rate, seed))
}
#[no_mangle]
pub unsafe extern "C" fn gb_string_free(s: *mut GbString) { if !s.is_null() { drop(Box::from_raw(s)); } }
#[no_mangle]
pub unsafe extern "C" fn gb_string_init(s: *mut GbString, sample_rate: f32, seed: c_uint) { (*s).init(sample_rate, seed); }
#[no_mangle]
pub unsafe extern "C" fn gb_string_note_on(s: *mut GbString, sp: *const StringParams, hz: f32, velocity: c_int, len_frac: f32, gauge: f32) {
    (*s).note_on(&*sp, hz, velocity, len_frac, gauge);
}
#[no_mangle]
pub unsafe extern "C" fn gb_string_legato(s: *mut GbString, sp: *const StringParams, hz: f32, velocity: c_int, len_frac: f32, event: c_int) {
    (*s).legato(&*sp, hz, velocity, len_frac, event);
}
#[no_mangle]
pub unsafe extern "C" fn gb_string_choke(s: *mut GbString) { (*s).choke(); }
#[no_mangle]
pub unsafe extern "C" fn gb_string_process(s: *mut GbString, sp: *const StringParams, hz: f32, released: bool, mute_ext: f32,
                                           out_l: *mut f32, out_r: *mut f32) -> f32 {
    let (m, l, r) = (*s).process(&*sp, hz, released, mute_ext);
    if !out_l.is_null() { *out_l = l; }
    if !out_r.is_null() { *out_r = r; }
    m
}
#[no_mangle]
pub unsafe extern "C" fn gb_string_is_silent(s: *const GbString) -> bool { (*s).is_silent() }
#[no_mangle]
pub unsafe extern "C" fn gb_string_loop_delay(s: *const GbString) -> f32 { (*s).loop_delay() }

// ---------- Instrument ----------

#[no_mangle]
pub extern "C" fn gb_inst_new(sample_rate: f32) -> *mut Instrument { Box::into_raw(Instrument::new(sample_rate)) }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_free(inst: *mut Instrument) { if !inst.is_null() { drop(Box::from_raw(inst)); } }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_params(inst: *mut Instrument) -> *mut Params { &mut (*inst).p }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_sample_rate(inst: *const Instrument) -> f32 { (*inst).sr }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_set_sample_rate(inst: *mut Instrument, sample_rate: f32) { (*inst).set_sample_rate(sample_rate); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_midi(inst: *mut Instrument, status: u8, d1: u8, d2: u8) { (*inst).midi(status, d1, d2); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_on_ch(inst: *mut Instrument, ch: c_int, note: c_int, vel: c_int) { (*inst).note_on_ch(ch, note, vel); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_off_ch(inst: *mut Instrument, ch: c_int, note: c_int) { (*inst).note_off_ch(ch, note); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_on(inst: *mut Instrument, note: c_int, vel: c_int) { (*inst).note_on(note, vel); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_off(inst: *mut Instrument, note: c_int) { (*inst).note_off(note); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_off_vel(inst: *mut Instrument, note: c_int, release_vel: c_int) { (*inst).note_off_vel(note, release_vel); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_note_off_ch_vel(inst: *mut Instrument, ch: c_int, note: c_int, release_vel: c_int) { (*inst).note_off_ch_vel(ch, note, release_vel); }
#[no_mangle]
pub unsafe extern "C" fn gb_string_set_bend(s: *mut GbString, semis: f32) { (*s).set_bend(semis); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_cc(inst: *mut Instrument, cc: c_int, v: f32) { (*inst).cc(cc, v); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_pitch_bend(inst: *mut Instrument, b: f32) { (*inst).pitch_bend(b); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_pressure(inst: *mut Instrument, v: f32) { (*inst).set_pressure(v); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_all_notes_off(inst: *mut Instrument) { (*inst).all_notes_off(); }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_key_sounding(inst: *const Instrument, key: c_int) -> bool { (*inst).key_sounding(key) }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_process(inst: *mut Instrument, out_l: *mut f32, out_r: *mut f32, n: c_int) {
    if n <= 0 { return; }
    let l = std::slice::from_raw_parts_mut(out_l, n as usize);
    let r = std::slice::from_raw_parts_mut(out_r, n as usize);
    (*inst).process(l, r);
}
#[no_mangle]
pub unsafe extern "C" fn gb_inst_articulation(inst: *const Instrument) -> c_int { (*inst).articulation() }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_place(inst: *const Instrument, note: c_int, fret: *mut c_int) -> c_int {
    let (s, f) = (*inst).place(note);
    if !fret.is_null() { *fret = f; }
    s as c_int
}
#[no_mangle]
pub unsafe extern "C" fn gb_inst_bend(inst: *const Instrument) -> f32 { (*inst).bend }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_mono_string(inst: *const Instrument) -> c_int { (*inst).mono_string }

fn slot(inst: &Instrument, i: c_int) -> Option<&crate::instrument::StringSlot> {
    if (0..MAX_STRINGS as c_int).contains(&i) { Some(&inst.s[i as usize]) } else { None }
}
#[no_mangle]
pub unsafe extern "C" fn gb_inst_string_note(inst: *const Instrument, i: c_int) -> c_int { slot(&*inst, i).map_or(-1, |s| s.note) }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_string_bend(inst: *const Instrument, i: c_int) -> f32 { slot(&*inst, i).map_or(0.0, |s| s.bend) }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_string_artic(inst: *const Instrument, i: c_int) -> c_int { slot(&*inst, i).map_or(0, |s| s.artic) }
#[no_mangle]
pub unsafe extern "C" fn gb_inst_string_harm_node(inst: *const Instrument, i: c_int) -> c_int { slot(&*inst, i).map_or(0, |s| s.harm_node) }
