//! Stretched sound for audio clips with stretch markers: the part of a
//! file a clip plays, made longer or shorter between its markers, either
//! at the same pitch (WSOLA: overlapping grains of the file, each taken
//! where it best continues the last) or like tape (resampled). Rendered on
//! the main thread when a snapshot is built and kept, so playback and
//! export only read samples.

use crate::media::AudioData;
use corinzia_model::{AudioClip, WarpMode};
use std::sync::{Arc, Mutex};

/// Grain length (frames) at 48 kHz; scaled with the rate.
const GRAIN_48K: usize = 2048;

/// `played` seconds [from, to) of a clip's stretched sound: frame k is
/// what plays `from + k / rate` seconds into it. `file_at` maps seconds
/// into the stretched sound to seconds into `data`.
pub fn render(data: &AudioData, file_at: impl Fn(f64) -> f64, from: f64, to: f64, mode: WarpMode) -> AudioData {
    let sr = data.sample_rate;
    let frames = ((to - from).max(0.0) * sr).round() as usize;
    let channels = match mode {
        WarpMode::Varispeed => data.channels.iter().map(|ch| (0..frames).map(|k| sample(ch, file_at(from + k as f64 / sr) * sr)).collect()).collect(),
        WarpMode::KeepPitch => wsola(data, &file_at, from, frames),
    };
    AudioData::from_channels(channels, sr)
}

/// `ch` at fractional frame `x` (linear; silence outside).
fn sample(ch: &[f32], x: f64) -> f32 {
    if x < 0.0 {
        return 0.0;
    }
    let i = x.floor() as usize;
    let t = (x - i as f64) as f32;
    let a = ch.get(i).copied().unwrap_or(0.0);
    let b = ch.get(i + 1).copied().unwrap_or(0.0);
    a + (b - a) * t
}

fn wsola(data: &AudioData, file_at: &impl Fn(f64) -> f64, from: f64, frames: usize) -> Vec<Vec<f32>> {
    let sr = data.sample_rate;
    let n = ((GRAIN_48K as f64 * sr / 48_000.0).round() as usize).max(64) & !1;
    let hop = n / 2;
    let tolerance = (n / 4) as i64;
    // A periodic Hann window: at half overlap the grains sum to one.
    let window: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    let mono: Vec<f32> = match data.channels.len() {
        0 => vec![],
        1 => data.channels[0].clone(),
        _ => data.channels[0].iter().zip(&data.channels[1]).map(|(a, b)| 0.5 * (a + b)).collect(),
    };
    let at = |k: i64| if k < 0 { 0.0 } else { mono.get(k as usize).copied().unwrap_or(0.0) };
    let mut out = vec![vec![0.0f32; frames + n]; data.channels.len()];
    // Grain g is laid at output frame g*hop - hop (so the first one's
    // second half starts the clip); `prev` is where the last was taken.
    let mut prev: Option<i64> = None;
    let mut g = 0usize;
    loop {
        let o = g as i64 * hop as i64 - hop as i64;
        if o >= frames as i64 {
            break;
        }
        // Where the grain's centre should come from.
        let centre = from + (o + hop as i64) as f64 / sr;
        let ideal = (file_at(centre) * sr).round() as i64 - hop as i64;
        let take = match prev {
            None => ideal,
            Some(p) => {
                // The sound that would naturally follow the last grain:
                // the candidate whose start best matches it.
                let natural = p + hop as i64;
                let score = |c: i64, step: i64| -> f32 {
                    let mut s = 0.0;
                    let mut k = 0;
                    while k < hop as i64 {
                        s += at(natural + k) * at(c + k);
                        k += step;
                    }
                    s
                };
                let mut best = (f32::MIN, ideal);
                let mut d = -tolerance;
                while d <= tolerance {
                    let v = score(ideal + d, 4);
                    if v > best.0 {
                        best = (v, ideal + d);
                    }
                    d += 4;
                }
                let coarse = best.1;
                best = (score(coarse, 2), coarse);
                for c in coarse - 3..=coarse + 3 {
                    let v = score(c, 2);
                    if v > best.0 {
                        best = (v, c);
                    }
                }
                best.1
            }
        };
        for (ch, dst) in data.channels.iter().zip(out.iter_mut()) {
            for (i, w) in window.iter().enumerate() {
                let (oi, si) = (o + i as i64, take + i as i64);
                if oi >= 0 && si >= 0 {
                    if let (Some(d), Some(&v)) = (dst.get_mut(oi as usize), ch.get(si as usize)) {
                        *d += v * w;
                    }
                }
            }
        }
        prev = Some(take);
        g += 1;
    }
    for ch in &mut out {
        ch.truncate(frames);
    }
    out
}

/// What a clip plays from its file: the stretched part of it when it has
/// markers (rendered once and kept while unchanged), else the file as it
/// is. With (data, frame offset into it, frames).
pub fn clip_sound(c: &AudioClip, data: &Arc<AudioData>) -> (Arc<AudioData>, usize, usize) {
    let sr = data.sample_rate;
    let frames = |s: f64| (s.max(0.0) * sr).round() as usize;
    if c.unwarped() {
        let offset = frames(c.offset).min(data.frames());
        let len = (data.frames() - offset).min(if c.length > 0.0 { frames(c.length) } else { usize::MAX });
        return (data.clone(), offset, len);
    }
    // Markers saved before stretches were limited can map the file onto
    // hours: never more than the most a marker may stretch it.
    let most = data.seconds() * corinzia_model::MAX_STRETCH;
    let total = c.played_length(data.seconds());
    let total = if total.is_finite() { total.clamp(0.0, most) } else { data.seconds() };
    let from = c.offset.clamp(0.0, total);
    let to = if c.length > 0.0 { (from + c.length).min(total) } else { total }.max(from);
    let key = Key { data: Arc::as_ptr(data) as usize, warp: c.warp.iter().flat_map(|m| [m.file.to_bits(), m.played.to_bits()]).collect(), mode: c.warp_mode, from: from.to_bits(), to: to.to_bits() };
    static CACHE: Mutex<Vec<Rendered>> = Mutex::new(Vec::new());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = cache.iter().position(|(k, src, _)| *k == key && Arc::ptr_eq(src, data)) {
        let hit = cache.remove(i);
        let out = hit.2.clone();
        cache.push(hit);
        let n = out.frames();
        return (out, 0, n);
    }
    let out = Arc::new(render(data, |t| c.file_at(t), from, to, c.warp_mode));
    cache.push((key, data.clone(), out.clone()));
    // The most recent few (a drag renders each place it lets go), within a
    // budget: each is a whole clip's sound, tens of megabytes for minutes.
    const KEEP: usize = 24;
    const BUDGET: usize = 256 << 20;
    let bytes = |r: &Rendered| r.2.channels.iter().map(|ch| ch.len() * 4).sum::<usize>();
    let mut used: usize = cache.iter().map(bytes).sum();
    while cache.len() > 1 && (cache.len() > KEEP || used > BUDGET) {
        used -= bytes(&cache[0]);
        cache.remove(0);
    }
    let n = out.frames();
    (out, 0, n)
}

/// A stretched sound kept: its key, the file it came from, the sound.
type Rendered = (Key, Arc<AudioData>, Arc<AudioData>);

#[derive(PartialEq)]
struct Key {
    data: usize,
    warp: Vec<u64>,
    mode: WarpMode,
    from: u64,
    to: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn tone(freq: f64, seconds: f64) -> AudioData {
        let ch: Vec<f32> = (0..(seconds * SR) as usize).map(|k| (std::f64::consts::TAU * freq * k as f64 / SR).sin() as f32 * 0.5).collect();
        AudioData::from_channels(vec![ch], SR)
    }

    /// The frequency of a steady tone, from its zero crossings.
    fn freq(ch: &[f32]) -> f64 {
        let mid = &ch[ch.len() / 4..ch.len() * 3 / 4];
        let ups = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f64 / (mid.len() as f64 / SR)
    }

    fn rms(ch: &[f32]) -> f64 {
        let mid = &ch[ch.len() / 4..ch.len() * 3 / 4];
        (mid.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / mid.len() as f64).sqrt()
    }

    #[test]
    fn keep_pitch_stretches_without_changing_the_pitch() {
        let d = tone(440.0, 2.0);
        // Twice as long.
        let out = render(&d, |t| t / 2.0, 0.0, 4.0, WarpMode::KeepPitch);
        assert_eq!(out.frames(), (4.0 * SR) as usize);
        let f = freq(&out.channels[0]);
        assert!((f - 440.0).abs() < 5.0, "{f} Hz");
        assert!((rms(&out.channels[0]) - rms(&d.channels[0])).abs() < 0.05, "level kept");
        // Half as long.
        let out = render(&d, |t| t * 2.0, 0.0, 1.0, WarpMode::KeepPitch);
        assert!((freq(&out.channels[0]) - 440.0).abs() < 5.0);
    }

    #[test]
    fn varispeed_changes_pitch_like_tape() {
        let d = tone(440.0, 2.0);
        let out = render(&d, |t| t / 2.0, 0.0, 4.0, WarpMode::Varispeed);
        assert!((freq(&out.channels[0]) - 220.0).abs() < 3.0);
    }

    #[test]
    fn unstretched_sound_comes_through_as_it_was() {
        let d = tone(330.0, 1.0);
        let out = render(&d, |t| t, 0.0, 1.0, WarpMode::KeepPitch);
        let err = out.channels[0][4000..40_000].iter().zip(&d.channels[0][4000..40_000]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-3, "{err}");
    }

    #[test]
    fn a_clip_with_markers_plays_its_stretched_part_kept_between_builds() {
        let d = Arc::new(tone(440.0, 2.0));
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        let (same, off, len) = clip_sound(&c, &d);
        assert!(Arc::ptr_eq(&same, &d) && off == 0 && len == d.frames());
        c.add_marker(1.0);
        c.move_marker(0, 1.5);
        let (a, off, len) = clip_sound(&c, &d);
        assert_eq!((off, len), (0, (3.0 * SR) as usize));
        let (b, ..) = clip_sound(&c, &d);
        assert!(Arc::ptr_eq(&a, &b), "rendered once");
    }

    #[test]
    fn markers_saved_far_off_never_render_hours_of_sound() {
        // A marker 1 s into the file pinned at 100 s (before stretches were
        // limited): the 2-second file would play 200 s past it.
        let d = Arc::new(tone(440.0, 2.0));
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        c.warp = vec![corinzia_model::WarpMarker { file: 1.0, played: 100.0 }];
        let (_, _, len) = clip_sound(&c, &d);
        assert!(len as f64 <= 2.0 * corinzia_model::MAX_STRETCH * SR + 1.0, "{len}");
        c.warp = vec![corinzia_model::WarpMarker { file: 1e-300, played: 1.0 }];
        let (_, _, len) = clip_sound(&c, &d);
        assert!(len as f64 <= 2.0 * corinzia_model::MAX_STRETCH * SR + 1.0, "{len}");
    }
}
