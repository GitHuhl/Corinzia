//! A fixed workload for valgrind's callgrind: exact instruction counts, repeatable on any
//! machine (timings on a shared machine are not). `cargo run --release --example profile` prints the totals.
use gatorbass_dsp::Instrument;
fn main() {
    let which = std::env::args().nth(1).unwrap_or_default();
    let mut inst = Instrument::new(48000.0);
    let notes: &[i32] = match which.as_str() {
        "idle" => &[],
        "chord" => { inst.p.set_key("play_mode", 0.0); &[28, 35, 40, 43] }
        _ => { for (k, v) in [("play_mode", 0.0), ("string_set", 2.0), ("sympathetic", 100.0)] { inst.p.set_key(k, v); } &[23, 30, 35, 40, 45, 50] }
    };
    let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
    for b in 0..(48000 * 2 / 64) {
        if b % 375 == 0 { for &k in notes { inst.note_on(k, 100); } }
        l.fill(0.0); r.fill(0.0);
        inst.process(&mut l, &mut r);
        std::hint::black_box((&l, &r));
    }
}
