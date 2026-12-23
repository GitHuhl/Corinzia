//! Performance gauge: `cargo run --release --example bench` (always --release:
//! debug builds are many times slower and say nothing about the plugin).
//!
//! GatorBass is meant to share a CPU with a whole virtual orchestra, so two things matter:
//! - the average cost (% of one core) while playing, and while idle (loaded but silent: most
//!   instruments in a big project are silent most of the time);
//! - the worst block: an average can look fine while the block that starts a note runs long
//!   enough to miss its deadline, which is a dropout. At small buffers (64 samples, live
//!   playing) a fixed cost per note-on weighs most.
//!
//! Each case runs several times and keeps the fastest run (the least disturbed by the machine).
//! `-- --quick` for one pass.
use gatorbass_dsp::{params::*, string::EXC_BOW, Instrument};
use std::time::Instant;

struct Case { name: &'static str, setup: fn(&mut Instrument), notes: &'static [i32] }

struct Result { core_pct: f64, worst_us: f64, deadline_us: f64 }

fn run(case: &Case, sr: f32, block: usize, seconds: f32) -> Result {
    let mut inst = Instrument::new(sr);
    (case.setup)(&mut inst);
    let n = (seconds * sr) as usize;
    let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
    let retrigger = (0.5 * sr) as usize / block * block; // a new strike every half second, re-striking ringing strings
    let mut worst = 0.0f64;
    let start = Instant::now();
    let mut pos = 0;
    while pos < n {
        let t0 = Instant::now();
        if !case.notes.is_empty() && pos % retrigger == 0 {
            for &k in case.notes { inst.note_on(k, 100); }
        }
        l.fill(0.0);
        r.fill(0.0);
        inst.process(&mut l, &mut r);
        std::hint::black_box((&l, &r));
        if pos > 0 { worst = worst.max(t0.elapsed().as_secs_f64()); } // the first block warms caches
        pos += block;
    }
    let total = start.elapsed().as_secs_f64();
    Result { core_pct: 100.0 * total / seconds as f64, worst_us: worst * 1e6, deadline_us: block as f64 / sr as f64 * 1e6 }
}

fn main() {
    let quick = std::env::args().any(|a| a == "--quick");
    let runs = if quick { 1 } else { 5 };
    let cases = [
        Case { name: "idle (loaded, nothing playing)", setup: |_| {}, notes: &[] },
        Case { name: "1 note, defaults (Mono)", setup: |_| {}, notes: &[33] },
        Case { name: "4-note chord, Poly", setup: |i| { i.p.set_key("play_mode", PLAY_POLY as f32); }, notes: &[28, 35, 40, 43] },
        Case { name: "6 strings, Bass 6, everything on", setup: |i| {
            for (k, v) in [("play_mode", 0.0), ("string_set", 2.0), ("body", 60.0), ("pol_width", 50.0), ("buzz", 30.0),
                           ("preamp", 1.0), ("vib_amount", 50.0), ("sympathetic", 100.0), ("pickup2_type", 4.0)] { i.p.set_key(k, v); }
        }, notes: &[23, 30, 35, 40, 45, 50] },
        Case { name: "1 note, bowed", setup: |i| { i.p.set_key("exciter", EXC_BOW as f32); }, notes: &[33] },
    ];
    println!("GatorBass DSP benchmark (release build; best of {} runs)", runs);
    println!("{:<34} {:>5} {:>5} {:>10} {:>12} {:>16}", "case", "rate", "block", "% of core", "worst block", "of its deadline");
    for (sr, block) in [(48000.0f32, 256usize), (48000.0, 64), (96000.0, 256)] {
        for c in &cases {
            let mut best: Option<Result> = None;
            for _ in 0..runs {
                let r = run(c, sr, block, 4.0);
                best = Some(match best {
                    Some(b) => Result { core_pct: b.core_pct.min(r.core_pct), worst_us: b.worst_us.min(r.worst_us), deadline_us: r.deadline_us },
                    None => r,
                });
            }
            let b = best.unwrap();
            println!("{:<34} {:>4}k {:>5} {:>9.2}% {:>9.1} us {:>15.1}%", c.name, sr / 1000.0, block, b.core_pct, b.worst_us, 100.0 * b.worst_us / b.deadline_us);
        }
    }
}
