//! Checks for the playing features: Humanize, per-pickup types (split coil), Pickup Height,
//! bend tension, release velocity. Each runs at 44.1, 48 and 96 kHz.
use gatorbass_dsp::Instrument;

const RATES: [f32; 3] = [44100.0, 48000.0, 96000.0];

fn render(inst: &mut Instrument, seconds: f32) -> Vec<f32> {
    let n = (seconds * inst.sr) as usize;
    let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
    for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) { inst.process(cl, cr); }
    l.iter().zip(r.iter()).map(|(a, b)| 0.5 * (a + b)).collect()
}
fn rms(x: &[f32]) -> f64 { (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt() }
/// Magnitude of `f` Hz in x (Hann-windowed).
fn mag(x: &[f32], sr: f32, f: f64) -> f64 {
    let n = x.len();
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (n - 1) as f64).cos();
        let ph = 2.0 * std::f64::consts::PI * f * i as f64 / sr as f64;
        re += w * *v as f64 * ph.cos(); im += w * *v as f64 * ph.sin();
    }
    (re * re + im * im).sqrt()
}
fn seg(x: &[f32], sr: f32, t0: f32, dur: f32) -> &[f32] { &x[(t0 * sr) as usize..((t0 + dur) * sr) as usize] }
fn hz(note: i32) -> f64 { 440.0 * 2f64.powf((note as f64 - 69.0) / 12.0) }

/// Humanize: the same note struck twice varies; at 0 it varies far less.
#[test]
fn humanize() {
    for sr in RATES {
        let spread = |h: f32| {
            let mut inst = Instrument::new(sr);
            inst.p.set_key("humanize", h);
            inst.p.set_key("exc_noise", 0.0);
            let mut takes = vec![];
            for _ in 0..4 {
                inst.note_on(33, 100);
                let a = render(&mut inst, 0.3);
                inst.note_off(33);
                render(&mut inst, 1.5); // rings out to silence
                takes.push(mag(seg(&a, sr, 0.0, 0.3), sr, 3.0 * hz(33)) / mag(seg(&a, sr, 0.0, 0.3), sr, hz(33)));
            }
            let mean = takes.iter().sum::<f64>() / 4.0;
            takes.iter().map(|t| (t / mean - 1.0).abs()).fold(0.0, f64::max)
        };
        let (off, on) = (spread(0.0), spread(100.0));
        assert!(off < 1e-3 && on > 0.02, "{} Hz: tone spread over 4 strikes, humanize 0: {:.5}, 100: {:.5}", sr, off, on);
    }
}

/// A split coil is a hotter single coil whose half under a low string sits nearer the neck;
/// the neck pickup's own type is used when set, and "Same as Bridge" changes nothing.
#[test]
fn pickup_types() {
    for sr in RATES {
        let level = |bridge: f32, neck: f32, mix: f32| {
            let mut inst = Instrument::new(sr);
            for (k, v) in [("pickup_type", bridge), ("pickup2_type", neck), ("pickup_mix", mix), ("humanize", 0.0)] { inst.p.set_key(k, v); }
            inst.note_on(33, 100);
            let x = render(&mut inst, 0.4);
            mag(seg(&x, sr, 0.05, 0.3), sr, hz(33))
        };
        let (single, split) = (level(1.0, 0.0, 0.0), level(3.0, 0.0, 0.0));
        assert!(split > 1.25 * single, "{} Hz: split coil {:.3} vs single coil {:.3}", sr, split, single);
        // Neck alone: its own type when set, the bridge's when "Same as Bridge".
        let (same, own) = (level(1.0, 0.0, 100.0), level(1.0, 3.0, 100.0));
        assert!(own > 1.25 * same, "{} Hz: neck split coil {:.3} vs neck same-as-bridge single {:.3}", sr, own, same);
        assert_eq!(level(2.0, 0.0, 30.0).to_bits(), level(2.0, 3.0, 30.0).to_bits(), "neck set to the bridge's type (humbucker = 2 + 1) must equal Same as Bridge");
    }
}

/// Pickup Height: a close pickup is louder, and its field is nonlinear (the string swinging
/// toward the pole pieces disturbs more flux than swinging away): a hard note grows upper
/// harmonics a distant pickup doesn't have.
#[test]
fn pickup_height() {
    for sr in RATES {
        let measure = |h: f32| {
            let mut inst = Instrument::new(sr);
            for (k, v) in [("pickup_type", 1.0), ("pickup_height", h), ("humanize", 0.0), ("pol_detune", 0.0), ("pol_coupling", 0.0),
                           ("exc_noise", 0.0)] { inst.p.set_key(k, v); }
            inst.note_on(28, 127);
            let x = render(&mut inst, 0.3);
            let s = seg(&x, sr, 0.02, 0.25);
            let f1 = mag(s, sr, hz(28));
            (f1, (5..=8).map(|k| mag(s, sr, k as f64 * hz(28))).sum::<f64>() / f1)
        };
        let ((l0, u0), (l1, u1)) = (measure(0.0), measure(100.0));
        assert!(l1 > 1.3 * l0 && u1 > 2.0 * u0, "{} Hz: level {:.3} -> {:.3}, harmonics 5-8 vs 1st {:.3} -> {:.3}", sr, l0, l1, u0, u1);
    }
}

/// A note bent up a whole step dies sooner than the same pitch fretted (finger friction).
#[test]
fn bend_tension() {
    for sr in RATES {
        let decay = |bent: bool| {
            let mut inst = Instrument::new(sr);
            for (k, v) in [("humanize", 0.0), ("bend_range", 2.0), ("vib_mode", 0.0), ("play_mode", 0.0)] { inst.p.set_key(k, v); }
            if bent { inst.pitch_bend(1.0); }
            inst.note_on(if bent { 31 } else { 33 }, 100);
            let x = render(&mut inst, 2.5);
            rms(seg(&x, sr, 2.0, 0.4)) / rms(seg(&x, sr, 0.1, 0.4))
        };
        let (fretted, bent) = (decay(false), decay(true));
        assert!(bent < 0.85 * fretted, "{} Hz: level 2 s in, fretted {:.4}, bent {:.4}", sr, fretted, bent);
    }
}

/// Release velocity: a fast release damps faster than a slow one; 64 is the plain note-off.
#[test]
fn release_velocity() {
    for sr in RATES {
        let after = |v: i32| {
            let mut inst = Instrument::new(sr);
            inst.p.set_key("humanize", 0.0);
            inst.p.set_key("release", 1.5);
            inst.note_on(33, 100);
            render(&mut inst, 0.5);
            inst.note_off_vel(33, v);
            let x = render(&mut inst, 0.5);
            rms(seg(&x, sr, 0.25, 0.2))
        };
        let (slow, plain, fast) = (after(1), after(64), after(127));
        assert!(fast < 0.7 * plain && plain < 0.7 * slow, "{} Hz: level 0.25 s after release: slow {:.5}, 64 {:.5}, fast {:.5}", sr, slow, plain, fast);
        assert_eq!(after(0).to_bits(), plain.to_bits(), "0 (not sent) must equal 64");
    }
}
