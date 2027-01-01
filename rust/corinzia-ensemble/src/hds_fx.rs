//! HDS's effects, built in: the C effect bus of HDS
//! (<https://github.com/GitHuhl/HDS>), copied verbatim into `hds/src` and
//! compiled by `build.rs`; `hds/corinzia_hds.c` wraps one effect slot. Each
//! effect is its own CLAP effect in this library, stereo in and out, with
//! HDS's own parameters (0..1, as HDS stores them) and a Mix.
//!
//! Left out: HDS's Broadcast Delay (no use here) and NAM (set aside). The
//! HDS copies are licensed AGPL-3.0 as part of Corinzia only; the
//! ports inside them keep their own licences (see `THIRD-PARTY-NOTICES.md`).

use crate::{read_all, write_all, write_name, Sync};
use clap_sys::events::*;
use clap_sys::ext::audio_ports::*;
use clap_sys::ext::params::*;
use clap_sys::ext::state::*;
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::plugin::*;
use clap_sys::process::*;
use clap_sys::stream::*;
use clap_sys::version::CLAP_VERSION;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};

extern "C" {
    fn czhds_new(kind: c_int, sample_rate: f32) -> *mut c_void;
    fn czhds_free(h: *mut c_void);
    fn czhds_set_rate(h: *mut c_void, sample_rate: f32);
    fn czhds_set_param(h: *mut c_void, index: c_int, value: f32);
    fn czhds_set_mix(h: *mut c_void, percent: f32);
    fn czhds_process(h: *mut c_void, in_l: *const f32, in_r: *const f32, out_l: *mut f32, out_r: *mut f32, n: c_int);
}

/// One HDS effect: its HDS type number (`FX_TYPE_*` in `fx_types.h`), id,
/// name and parameter labels (HDS's own, from its FX window).
pub struct HdsEffect {
    pub kind: i32,
    pub id: &'static CStr,
    pub name: &'static CStr,
    pub params: &'static [&'static str],
}

const fn fx(kind: i32, id: &'static CStr, name: &'static CStr, params: &'static [&'static str]) -> HdsEffect {
    HdsEffect { kind, id, name, params }
}

/// Every HDS effect Corinzia offers (HDS's type numbers: Broadcast Delay, 24,
/// and NAM, 10, are left out).
pub static EFFECTS: [HdsEffect; 23] = [
    fx(1, c"org.corinzia.hds.ensemble", c"HDS Ensemble", &["Depth", "Level"]),
    fx(2, c"org.corinzia.hds.creamcoat", c"HDS CreamCoat", &["Select", "Regen", "DeRez", "Pre-delay", "Wet"]),
    fx(3, c"org.corinzia.hds.density3", c"HDS Density3", &["Density", "High-pass", "Output"]),
    fx(4, c"org.corinzia.hds.stereochorus", c"HDS StereoChorus", &["Speed", "Depth"]),
    fx(5, c"org.corinzia.hds.stereodoubler", c"HDS StereoDoubler", &["Detune", "Dry/Wet"]),
    fx(6, c"org.corinzia.hds.tapedelay2", c"HDS TapeDelay2", &["Time", "Regen", "Freq", "Reso", "Flutter", "Dry/Wet", "Ping-pong"]),
    fx(7, c"org.corinzia.hds.pointyguitar", c"HDS PointyGuitar", &["Drive", "Presence", "High", "Mid", "Low", "Sub", "High speaker", "Low speaker", "Gate", "Output"]),
    fx(8, c"org.corinzia.hds.guitarconditioner", c"HDS GuitarConditioner", &[]),
    fx(9, c"org.corinzia.hds.cabs2", c"HDS Cabs2", &["Low-pass", "High-pass"]),
    fx(11, c"org.corinzia.hds.gate", c"HDS Gate", &["Threshold", "Attack", "Release", "Range", "Hysteresis", "Hold"]),
    fx(12, c"org.corinzia.hds.eq3", c"HDS EQ3", &["Low freq", "Low gain", "Mid freq", "Mid gain", "Mid Q", "High freq", "High gain"]),
    fx(13, c"org.corinzia.hds.limiter", c"HDS Limiter", &["Ceiling", "Input gain", "Release"]),
    fx(14, c"org.corinzia.hds.fetcomp", c"HDS FetComp", &["Input", "Output", "Ratio", "Attack", "Release", "Limit", "Character", "Iron"]),
    fx(15, c"org.corinzia.hds.fairkid67", c"HDS FairKid67", &["Input", "Output", "Threshold", "Time constant", "Link", "Bias", "Iron", "Sidechain gain"]),
    fx(16, c"org.corinzia.hds.peakmax", c"HDS PeakMax", &["Threshold", "Ceiling", "Auto release", "Release", "Quantize", "Dither", "Shape"]),
    fx(17, c"org.corinzia.hds.multifilter", c"HDS MultiFilter", &["Type", "Cutoff", "Resonance", "Slope"]),
    fx(18, c"org.corinzia.hds.optocomp", c"HDS OptoComp", &["Threshold", "Ratio", "Attack", "Release", "Makeup"]),
    fx(19, c"org.corinzia.hds.deesser", c"HDS DeEsser", &["Freq", "Threshold", "Ratio", "Attack", "Release", "Listen"]),
    fx(20, c"org.corinzia.hds.hardtune", c"HDS HardTune", &["Key", "Scale", "Target", "Amount", "Retune", "Track", "Voice", "Vibrato rate", "Vibrato depth", "Vibrato source"]),
    fx(21, c"org.corinzia.hds.fdnverb", c"HDS FDNVerb", &["Decay", "Size", "Pre-delay", "Damping", "Diffusion", "Mod rate", "Mod depth", "ER level", "ER decay", "Freeze"]),
    fx(22, c"org.corinzia.hds.ssl4k", c"HDS SSL4K", &["HPF freq", "LF freq", "LF gain", "LMF freq", "LMF gain", "LMF Q", "HMF freq", "HMF gain", "HF freq", "HF gain", "E/G"]),
    fx(23, c"org.corinzia.hds.dbx160", c"HDS DBX160", &["Threshold", "Ratio", "Makeup", "Saturation", "Sidechain HP"]),
    fx(25, c"org.corinzia.hds.dbx120x", c"HDS DBX120X", &["Track freq", "Threshold", "Release", "Synth level", "Octave", "Glide"]),
];

static FEATURES: Sync<[*const c_char; 3]> = Sync([c"audio-effect".as_ptr(), c"stereo".as_ptr(), ptr::null()]);

const fn descriptor(e: &HdsEffect) -> clap_plugin_descriptor {
    clap_plugin_descriptor {
        clap_version: CLAP_VERSION,
        id: e.id.as_ptr(),
        name: e.name.as_ptr(),
        vendor: c"Corinzia (HDS effects)".as_ptr(),
        url: c"".as_ptr(),
        manual_url: c"".as_ptr(),
        support_url: c"".as_ptr(),
        version: c"0.1.0".as_ptr(),
        description: c"An effect from HDS".as_ptr(),
        features: &FEATURES.0 as *const _ as *const *const c_char,
    }
}

macro_rules! descriptors {
    ($($i:literal)*) => { [$(descriptor(&EFFECTS[$i])),*] };
}
pub static DESCRIPTORS: Sync<[clap_plugin_descriptor; 23]> = Sync(descriptors!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22));

/// The Mix parameter's index: after the effect's own.
fn mix_index(e: &HdsEffect) -> usize {
    e.params.len()
}

struct Instance {
    plugin: clap_plugin,
    fx: &'static HdsEffect,
    /// The C slot (built on activation, on the main thread).
    slot: *mut c_void,
    /// Values (f32 bits): the effect's params, then Mix (0..100).
    values: Vec<AtomicU32>,
    /// What the slot was last given (the audio thread's copy).
    applied: Vec<f32>,
    scratch: [Vec<f32>; 2],
}

impl Instance {
    unsafe fn from<'a>(p: *const clap_plugin) -> &'a mut Instance {
        &mut *((*p).plugin_data as *mut Instance)
    }
    fn range(&self, i: usize) -> (f64, f64, f64) {
        if i == mix_index(self.fx) {
            (0.0, 100.0, 100.0)
        } else if self.fx.kind == 11 && i == 4 {
            (0.0, 1.0, 0.25) // HDS seeds a new Gate's Hysteresis (~3 dB)
        } else {
            (0.0, 1.0, 0.0) // HDS's own default for every other param
        }
    }
    fn count(&self) -> usize {
        self.fx.params.len() + 1
    }
    fn get(&self, i: usize) -> f64 {
        self.values.get(i).map_or(0.0, |v| f32::from_bits(v.load(Ordering::Relaxed)) as f64)
    }
    fn set(&self, i: usize, v: f64) {
        if i < self.count() {
            let (lo, hi, _) = self.range(i);
            self.values[i].store((v.clamp(lo, hi) as f32).to_bits(), Ordering::Relaxed);
        }
    }
    /// Hands changed values to the slot (audio thread: no allocation).
    fn apply(&mut self) {
        if self.slot.is_null() {
            return;
        }
        for i in 0..self.count() {
            let v = self.get(i) as f32;
            if self.applied[i] != v {
                self.applied[i] = v;
                unsafe {
                    if i == mix_index(self.fx) {
                        czhds_set_mix(self.slot, v);
                    } else {
                        czhds_set_param(self.slot, i as c_int, v);
                    }
                }
            }
        }
    }
    fn param_event(&mut self, h: *const clap_event_header) {
        unsafe {
            if (*h).space_id == CLAP_CORE_EVENT_SPACE_ID && (*h).type_ == CLAP_EVENT_PARAM_VALUE {
                let e = &*(h as *const clap_event_param_value);
                self.set(e.param_id as usize, e.value);
            }
        }
    }
    fn run(&mut self, il: &[f32], ir: &[f32], ol: &mut [f32], or: &mut [f32]) {
        self.apply();
        if self.slot.is_null() {
            ol.copy_from_slice(il);
            or.copy_from_slice(ir);
            return;
        }
        unsafe { czhds_process(self.slot, il.as_ptr(), ir.as_ptr(), ol.as_mut_ptr(), or.as_mut_ptr(), il.len() as c_int) };
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if !self.slot.is_null() {
            unsafe { czhds_free(self.slot) };
        }
    }
}

unsafe extern "C" fn init(_p: *const clap_plugin) -> bool {
    true
}
unsafe extern "C" fn destroy(p: *const clap_plugin) {
    drop(Box::from_raw((*p).plugin_data as *mut Instance));
}
unsafe extern "C" fn activate(p: *const clap_plugin, sr: f64, _min: u32, max: u32) -> bool {
    let e = Instance::from(p);
    if e.slot.is_null() {
        e.slot = czhds_new(e.fx.kind, sr as f32);
        if e.slot.is_null() {
            return false;
        }
    } else {
        czhds_set_rate(e.slot, sr as f32);
    }
    e.applied.iter_mut().for_each(|v| *v = f32::NAN); // everything goes to the new slot
    e.scratch = [vec![0.0; max as usize], vec![0.0; max as usize]];
    true
}
unsafe extern "C" fn deactivate(_p: *const clap_plugin) {}
unsafe extern "C" fn start_processing(_p: *const clap_plugin) -> bool {
    true
}
unsafe extern "C" fn stop_processing(_p: *const clap_plugin) {}
// Reset runs on the audio thread: rebuilding HDS state would allocate, so it keeps its tail.
unsafe extern "C" fn reset(_p: *const clap_plugin) {}

unsafe extern "C" fn process(p: *const clap_plugin, process: *const clap_process) -> clap_process_status {
    let e = Instance::from(p);
    let pr = &*process;
    if pr.audio_outputs_count == 0 || (*pr.audio_outputs).channel_count < 2 {
        return CLAP_PROCESS_ERROR;
    }
    let frames = pr.frames_count as usize;
    let outs = (*pr.audio_outputs).data32;
    let (ol, or) = (std::slice::from_raw_parts_mut(*outs, frames), std::slice::from_raw_parts_mut(*outs.add(1), frames));
    let events = pr.in_events;
    let count = if events.is_null() { 0 } else { (*events).size.map(|f| f(events)).unwrap_or(0) };
    let has_input = pr.audio_inputs_count > 0 && !pr.audio_inputs.is_null() && (*pr.audio_inputs).channel_count >= 1;
    let [mut il, mut ir] = std::mem::take(&mut e.scratch);
    if il.len() < frames || ir.len() < frames {
        e.scratch = [il, ir];
        return CLAP_PROCESS_ERROR;
    }
    // Inputs may share memory with the outputs: copy them first.
    for (ch, buf) in [&mut il, &mut ir].into_iter().enumerate() {
        if has_input {
            let ins = (*pr.audio_inputs).data32;
            let n = (*pr.audio_inputs).channel_count as usize;
            buf[..frames].copy_from_slice(std::slice::from_raw_parts(*ins.add(ch.min(n - 1)), frames));
        } else {
            buf[..frames].fill(0.0);
        }
    }
    let mut at = 0usize;
    for i in 0..count {
        let Some(h) = (*events).get.map(|g| g(events, i)).filter(|h| !h.is_null()) else { continue };
        let t = ((*h).time as usize).min(frames);
        if t > at {
            e.run(&il[at..t], &ir[at..t], &mut ol[at..t], &mut or[at..t]);
            at = t;
        }
        e.param_event(h);
    }
    if at < frames {
        e.run(&il[at..frames], &ir[at..frames], &mut ol[at..], &mut or[at..]);
    }
    e.scratch = [il, ir];
    CLAP_PROCESS_CONTINUE
}

unsafe extern "C" fn ports_count(_p: *const clap_plugin, _is_input: bool) -> u32 {
    1
}
unsafe extern "C" fn ports_get(_p: *const clap_plugin, index: u32, is_input: bool, info: *mut clap_audio_port_info) -> bool {
    if index != 0 {
        return false;
    }
    let i = &mut *info;
    i.id = 0;
    write_name(&mut i.name, if is_input { "Input" } else { "Output" });
    i.flags = CLAP_AUDIO_PORT_IS_MAIN;
    i.channel_count = 2;
    i.port_type = CLAP_PORT_STEREO.as_ptr();
    i.in_place_pair = 0;
    true
}
static PORTS: clap_plugin_audio_ports = clap_plugin_audio_ports { count: Some(ports_count), get: Some(ports_get) };

unsafe extern "C" fn params_count(p: *const clap_plugin) -> u32 {
    Instance::from(p).count() as u32
}
unsafe extern "C" fn params_info(p: *const clap_plugin, index: u32, info: *mut clap_param_info) -> bool {
    let e = Instance::from(p);
    let i = index as usize;
    if i >= e.count() {
        return false;
    }
    let (lo, hi, default) = e.range(i);
    let info = &mut *info;
    info.id = index as clap_id;
    info.flags = CLAP_PARAM_IS_AUTOMATABLE;
    info.cookie = ptr::null_mut();
    write_name(&mut info.name, e.fx.params.get(i).copied().unwrap_or("Mix"));
    write_name(&mut info.module, "");
    info.min_value = lo;
    info.max_value = hi;
    info.default_value = default;
    true
}
unsafe extern "C" fn params_value(p: *const clap_plugin, id: clap_id, out: *mut f64) -> bool {
    let e = Instance::from(p);
    if (id as usize) < e.count() {
        *out = e.get(id as usize);
        true
    } else {
        false
    }
}
unsafe extern "C" fn params_to_text(p: *const clap_plugin, id: clap_id, value: f64, buf: *mut c_char, cap: u32) -> bool {
    let e = Instance::from(p);
    if (id as usize) >= e.count() {
        return false;
    }
    let t = if id as usize == mix_index(e.fx) { format!("{value:.0} %") } else { format!("{value:.3}") };
    write_name(std::slice::from_raw_parts_mut(buf, cap as usize), &t);
    true
}
unsafe extern "C" fn params_from_text(p: *const clap_plugin, id: clap_id, text: *const c_char, out: *mut f64) -> bool {
    if (id as usize) >= Instance::from(p).count() {
        return false;
    }
    match CStr::from_ptr(text).to_string_lossy().trim().trim_end_matches('%').trim().parse::<f64>() {
        Ok(v) => {
            *out = v;
            true
        }
        Err(_) => false,
    }
}
unsafe extern "C" fn params_flush(p: *const clap_plugin, input: *const clap_input_events, _out: *const clap_output_events) {
    let e = Instance::from(p);
    let n = if input.is_null() { 0 } else { (*input).size.map(|f| f(input)).unwrap_or(0) };
    for i in 0..n {
        if let Some(h) = (*input).get.map(|g| g(input, i)).filter(|h| !h.is_null()) {
            e.param_event(h);
        }
    }
}
static PARAMS: clap_plugin_params = clap_plugin_params {
    count: Some(params_count),
    get_info: Some(params_info),
    get_value: Some(params_value),
    value_to_text: Some(params_to_text),
    text_to_value: Some(params_from_text),
    flush: Some(params_flush),
};

const MAGIC: &[u8; 4] = b"CZH1";
unsafe extern "C" fn state_save(p: *const clap_plugin, stream: *const clap_ostream) -> bool {
    let e = Instance::from(p);
    let mut bytes = MAGIC.to_vec();
    for i in 0..e.count() {
        bytes.extend_from_slice(&e.get(i).to_le_bytes());
    }
    write_all(stream, &bytes)
}
unsafe extern "C" fn state_load(p: *const clap_plugin, stream: *const clap_istream) -> bool {
    let Some(bytes) = read_all(stream) else { return false };
    if bytes.len() < 4 || &bytes[..4] != MAGIC {
        return false;
    }
    let e = Instance::from(p);
    for (i, chunk) in bytes[4..].as_chunks::<8>().0.iter().enumerate() {
        e.set(i, f64::from_le_bytes(*chunk));
    }
    true
}
static STATE: clap_plugin_state = clap_plugin_state { save: Some(state_save), load: Some(state_load) };

unsafe extern "C" fn get_extension(_p: *const clap_plugin, id: *const c_char) -> *const c_void {
    let id = CStr::from_ptr(id);
    if id == CLAP_EXT_AUDIO_PORTS {
        &PORTS as *const _ as *const c_void
    } else if id == CLAP_EXT_PARAMS {
        &PARAMS as *const _ as *const c_void
    } else if id == CLAP_EXT_STATE {
        &STATE as *const _ as *const c_void
    } else {
        ptr::null()
    }
}
unsafe extern "C" fn on_main_thread(_p: *const clap_plugin) {}

/// A new instance of an HDS effect, or null for another id.
pub unsafe fn create(_host: *const clap_host, id: &CStr) -> *const clap_plugin {
    let Some(k) = EFFECTS.iter().position(|e| e.id == id) else { return ptr::null() };
    let fx = &EFFECTS[k];
    let e = Box::into_raw(Box::new(Instance {
        plugin: clap_plugin {
            desc: &DESCRIPTORS.0[k],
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
        fx,
        slot: ptr::null_mut(),
        values: vec![],
        applied: vec![],
        scratch: [vec![], vec![]],
    }));
    let inst = &mut *e;
    inst.values = (0..inst.count()).map(|i| AtomicU32::new((inst.range(i).2 as f32).to_bits())).collect();
    inst.applied = vec![f32::NAN; inst.count()];
    inst.plugin.plugin_data = e as *mut c_void;
    &inst.plugin
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An activated instance at `sr`, its parameters set.
    unsafe fn effect(k: usize, sr: f64, params: &[(usize, f64)]) -> &'static mut Instance {
        let p = create(ptr::null(), EFFECTS[k].id);
        assert!(activate(p, sr, 1, 256));
        let e = Instance::from(p);
        for &(i, v) in params {
            e.set(i, v);
        }
        e
    }

    fn noise(n: usize) -> Vec<f32> {
        let mut s = 12345u32;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect()
    }

    fn through(e: &mut Instance, x: &[f32]) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        for (k, c) in x.chunks(256).enumerate() {
            let at = k * 256;
            e.run(c, c, &mut l[at..at + c.len()], &mut r[at..at + c.len()]);
        }
        l
    }

    #[test]
    #[allow(clippy::needless_range_loop)] // k is also the create index
    fn every_hds_effect_stays_finite_at_any_rate() {
        for sr in [44100.0, 48000.0, 96000.0] {
            let x = noise(sr as usize / 2);
            for k in 0..EFFECTS.len() {
                // Mid-range settings: every param at 0.5.
                let mid: Vec<(usize, f64)> = (0..EFFECTS[k].params.len()).map(|i| (i, 0.5)).collect();
                let e = unsafe { effect(k, sr, &mid) };
                let y = through(e, &x);
                assert!(y.iter().all(|v| v.is_finite() && v.abs() < 100.0), "{} at {sr}", EFFECTS[k].name.to_string_lossy());
                unsafe { destroy(&e.plugin) };
            }
        }
    }

    #[test]
    fn mix_at_zero_is_dry() {
        let x = noise(4800);
        let k = EFFECTS.iter().position(|e| e.kind == 21).unwrap(); // FDNVerb
        let e = unsafe { effect(k, 48000.0, &[(0, 0.7), (mix_index(&EFFECTS[k]), 0.0)]) };
        let y = through(e, &x);
        assert!(x.iter().zip(&y).all(|(a, b)| (a - b).abs() < 1e-6));
        unsafe { destroy(&e.plugin) };
    }

    #[test]
    fn the_hds_eq3_boosts_its_low_band() {
        // EQ3 low gain at 1.0 (HDS's +max): a 60 Hz tone comes out louder.
        let sr = 48000.0;
        let k = EFFECTS.iter().position(|e| e.kind == 12).unwrap();
        let x: Vec<f32> = (0..24000).map(|i| (i as f32 * 60.0 / sr as f32 * std::f32::consts::TAU).sin() * 0.1).collect();
        let flat = unsafe { effect(k, sr, &[(1, 0.5), (0, 0.2)]) };
        let y0 = through(flat, &x);
        let boost = unsafe { effect(k, sr, &[(1, 1.0), (0, 0.2)]) };
        let y1 = through(boost, &x);
        let rms = |y: &[f32]| (y[12000..].iter().map(|v| v * v).sum::<f32>() / 12000.0).sqrt();
        assert!(rms(&y1) > rms(&y0) * 1.5, "{} vs {}", rms(&y1), rms(&y0));
        unsafe {
            destroy(&flat.plugin);
            destroy(&boost.plugin);
        }
    }

    /// Cost at full load: every HDS effect at once on one second of sound
    /// (run by hand: `cargo test -p corinzia-ensemble --release hds_load -- --ignored --nocapture`).
    #[test]
    #[ignore]
    #[allow(clippy::needless_range_loop)]
    fn hds_load() {
        let sr = 48000.0;
        let x = noise(sr as usize);
        let mut total = 0.0;
        for k in 0..EFFECTS.len() {
            let mid: Vec<(usize, f64)> = (0..EFFECTS[k].params.len()).map(|i| (i, 0.5)).collect();
            let e = unsafe { effect(k, sr, &mid) };
            let t = std::time::Instant::now();
            let _ = through(e, &x);
            let s = t.elapsed().as_secs_f64();
            total += s;
            println!("{:24} {:6.1}x real time", EFFECTS[k].name.to_string_lossy(), 1.0 / s);
            unsafe { destroy(&e.plugin) };
        }
        println!("all {} at once: {:.1}% of a core", EFFECTS.len(), total * 100.0);
    }
}
