//! Bit-exact fingerprints of fixed renders, against tests/golden.txt, hashed with FNV-1a over
//! the raw f32 bytes of the left channel.
use gatorbass_dsp::{params::*, string::*, Instrument};

const SR: usize = 48000;
const BLOCK: usize = 256;

enum Ev { On(f64, i32, i32), Off(f64, i32) }

fn run(inst: &mut Instrument, ev: &[Ev], seconds: f64) -> (Vec<f32>, Vec<f32>) {
    let n = (seconds * SR as f64) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut e = 0;
    let mut pos = 0;
    while pos < n {
        while e < ev.len() {
            let t = match ev[e] { Ev::On(t, ..) | Ev::Off(t, _) => t };
            if t * SR as f64 >= (pos + BLOCK) as f64 { break; }
            match ev[e] { Ev::On(_, k, v) => inst.note_on(k, v), Ev::Off(_, k) => inst.note_off(k) }
            e += 1;
        }
        let len = (n - pos).min(BLOCK);
        inst.process(&mut l[pos..pos + len], &mut r[pos..pos + len]);
        pos += len;
    }
    (l, r)
}

/// The expected fingerprint from tests/golden.txt.
fn golden(name: &str) -> String {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.txt")).unwrap();
    text.lines().find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(' ')).map(|v| v.trim().to_string()))
        .unwrap_or_else(|| panic!("{} not in tests/golden.txt", name))
}

fn fnv(x: &[f32]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for v in x { for b in v.to_ne_bytes() { h ^= b as u64; h = h.wrapping_mul(1099511628211); } }
    h
}

#[test]
fn mono_line() {
    let mut inst = Instrument::new(SR as f32);
    let ev = [Ev::On(0.0, 28, 110), Ev::On(0.25, 31, 100), Ev::Off(0.5, 31), Ev::Off(0.75, 28), Ev::On(0.9, 33, 90), Ev::Off(1.2, 33)];
    let (l, _) = run(&mut inst, &ev, 1.6);
    assert_eq!(format!("{:016x}", fnv(&l)), golden("instrument/render/mono_line"));
}

#[test]
fn slap_octave() {
    let mut inst = Instrument::new(SR as f32);
    inst.p.set_key("play_mode", PLAY_POLY as f32);
    inst.p.set_key("exciter", EXC_SLAP as f32);
    let ev = [Ev::On(0.0, 28, 120), Ev::On(0.0, 40, 100), Ev::Off(0.5, 28), Ev::Off(0.5, 40)];
    let (l, _) = run(&mut inst, &ev, 1.0);
    assert_eq!(format!("{:016x}", fnv(&l)), golden("instrument/render/slap_octave"));
    assert!(l.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
}
