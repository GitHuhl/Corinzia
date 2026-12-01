//! Audio export: a movement rendered offline to a WAV file, by its own
//! engine and plugin instances (the live ones go on playing), a slice at a
//! time so the caller can stay responsive and show progress.

use crate::engine::{self, Engine, EngineHandle};
use crate::pool::PluginPool;
use crate::snapshot;
use corinzia_model::Project;
use std::path::{Path, PathBuf};

/// How long the sound may ring on after the music (reverbs, releases).
pub const TAIL_SECONDS: f64 = 3.0;

pub struct Bounce {
    _handle: EngineHandle,
    engine: Engine,
    /// Kept alive while the engine plays its plugins.
    _pool: PluginPool,
    left: Vec<f32>,
    right: Vec<f32>,
    total: usize,
    pub sample_rate: f64,
    pub path: PathBuf,
    /// Plugins that could not be loaded (played by the built-in sound
    /// instead) and clips whose files could not be read.
    pub warnings: Vec<String>,
}

/// What the file holds, for the status line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub seconds: f64,
    /// The highest sample, in dBFS (before clipping to the file).
    pub peak_db: f64,
    /// Samples over full scale (clipped in the file).
    pub clipped: usize,
    /// Integrated loudness (LUFS) and true peak (dBTP), BS.1770.
    pub lufs: f64,
    pub true_peak_db: f64,
}

impl Bounce {
    /// Prepares the render of `movement` (an index), plugins loaded from
    /// the project's states; `folder`: where clips' relative paths start.
    pub fn new(project: &Project, movement: usize, sample_rate: f64, block: u32, folder: Option<&Path>, path: PathBuf) -> Result<Bounce, String> {
        if project.movements.get(movement).is_none() {
            return Err("No movement to export".into());
        }
        let mut pool = PluginPool::new(sample_rate, block);
        pool.media.base = folder.map(Into::into);
        let snap = snapshot::build_from_pool(project, sample_rate, 1, &[movement], &mut pool);
        let warnings = pool.errors.iter().chain(&snap.clip_errors).cloned().collect();
        let total = snap.end().max(0) as usize + (TAIL_SECONDS * sample_rate) as usize;
        let (mut handle, engine) = engine::new(sample_rate, block);
        handle.swap(snap);
        handle.play();
        Ok(Bounce { _handle: handle, engine, _pool: pool, left: Vec::with_capacity(total), right: Vec::with_capacity(total), total, sample_rate, path, warnings })
    }

    /// Renders up to `seconds` more; true when all is rendered.
    pub fn step(&mut self, seconds: f64) -> bool {
        let n = ((seconds * self.sample_rate) as usize).min(self.total - self.left.len());
        let (l, r) = self.engine.render_offline(n);
        self.left.extend_from_slice(&l);
        self.right.extend_from_slice(&r);
        self.left.len() >= self.total
    }

    /// How far along, 0..1.
    pub fn progress(&self) -> f32 {
        self.left.len() as f32 / self.total.max(1) as f32
    }

    /// Writes the file, as its name says: `.wv` WavPack (24-bit, lossless,
    /// smaller), `.mp3` MP3 (320 kbps, lossy, smallest), else WAV (24-bit).
    pub fn finish(self) -> Result<Summary, String> {
        let peak = self.left.iter().chain(&self.right).fold(0.0f32, |m, v| m.max(v.abs()));
        let clipped = self.left.iter().chain(&self.right).filter(|v| v.abs() > 1.0).count();
        let ext = self.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let rate = self.sample_rate as u32;
        let bytes = match ext.as_str() {
            "wv" => wavpack_24(&self.left, &self.right, rate)?,
            "mp3" => mp3_320(&self.left, &self.right, rate)?,
            _ => wav_24(&self.left, &self.right, rate),
        };
        std::fs::write(&self.path, bytes).map_err(|e| format!("{}: {e}", self.path.display()))?;
        let l = crate::loudness::measure(&self.left, &self.right, self.sample_rate);
        Ok(Summary { seconds: self.left.len() as f64 / self.sample_rate, peak_db: 20.0 * (peak.max(1e-9) as f64).log10(), clipped, lufs: l.integrated, true_peak_db: l.true_peak })
    }
}

/// A sample as 24 bits (clipped to full scale): the same in WAV and WavPack.
fn to_24(v: f32) -> i32 {
    (v.clamp(-1.0, 1.0) as f64 * 8_388_607.0).round() as i32
}

/// A stereo WavPack file of 24-bit samples (clipped to full scale):
/// lossless, the same samples as [`wav_24`]'s, in less room.
pub fn wavpack_24(left: &[f32], right: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    let frames = left.len().min(right.len());
    let samples: Vec<i32> = (0..frames).flat_map(|i| [to_24(left[i]), to_24(right[i])]).collect();
    wavicle::encode_int(wavicle::EncodeParams { channels: 2, sample_rate: rate, bits_per_sample: 24 }, &samples).map_err(|e| format!("WavPack: {e:?}"))
}

/// A stereo MP3 file at 320 kbps (LAME's high quality setting): lossy, the
/// smallest, for sharing.
pub fn mp3_320(left: &[f32], right: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Quality};
    let fail = |e: &dyn std::fmt::Debug| format!("MP3: {e:?}");
    let mut b = Builder::new().ok_or("MP3: the encoder could not start")?;
    b.set_num_channels(2).map_err(|e| fail(&e))?;
    b.set_sample_rate(rate).map_err(|e| fail(&e))?;
    b.set_brate(Bitrate::Kbps320).map_err(|e| fail(&e))?;
    b.set_quality(Quality::NearBest).map_err(|e| fail(&e))?;
    let mut enc = b.build().map_err(|e| fail(&e))?;
    let frames = left.len().min(right.len());
    // (Clipped to full scale, as the other files are.)
    let clip = |s: &[f32]| s.iter().map(|v| v.clamp(-1.0, 1.0)).collect::<Vec<f32>>();
    let (l, r) = (clip(&left[..frames]), clip(&right[..frames]));
    let mut out = Vec::with_capacity(frames / 4);
    // (The encoder writes into the room reserved: as much as LAME may need.)
    for (a, b) in l.chunks(8192).zip(r.chunks(8192)) {
        out.reserve(mp3lame_encoder::max_required_buffer_size(a.len()));
        enc.encode_to_vec(DualPcm { left: a, right: b }, &mut out).map_err(|e| fail(&e))?;
    }
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out).map_err(|e| fail(&e))?;
    Ok(out)
}

/// A stereo WAV file of 24-bit samples (clipped to full scale).
pub fn wav_24(left: &[f32], right: &[f32], rate: u32) -> Vec<u8> {
    let frames = left.len().min(right.len());
    let data = (frames * 6) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 6).to_le_bytes());
    b.extend_from_slice(&6u16.to_le_bytes());
    b.extend_from_slice(&24u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    let sample = |v: f32| to_24(v).to_le_bytes();
    for i in 0..frames {
        b.extend_from_slice(&sample(left[i])[..3]);
        b.extend_from_slice(&sample(right[i])[..3]);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of a chord, and its 24-bit samples.
    fn sound() -> (Vec<f32>, Vec<f32>) {
        let sr = 48_000.0;
        let l = (0..48_000).map(|k| 0.4 * (std::f64::consts::TAU * 220.0 * k as f64 / sr).sin() as f32).collect();
        let r = (0..48_000).map(|k| 0.3 * (std::f64::consts::TAU * 330.0 * k as f64 / sr).sin() as f32).collect();
        (l, r)
    }

    #[test]
    fn wavpack_is_lossless_and_smaller_than_wav() {
        let (l, r) = sound();
        let wv = wavpack_24(&l, &r, 48_000).unwrap();
        let wav = wav_24(&l, &r, 48_000);
        assert!(wv.starts_with(b"wvpk"));
        assert!(wv.len() < wav.len() * 3 / 4, "{} vs {}", wv.len(), wav.len());
        let d = wavicle::decode_stream(&wv).unwrap();
        assert_eq!((d.channels, d.sample_rate, d.bits_per_sample), (2, 48_000, 24));
        let want: Vec<i32> = (0..l.len()).flat_map(|i| [to_24(l[i]), to_24(r[i])]).collect();
        assert_eq!(d.samples, want, "the WAV's samples, exactly");
    }

    #[test]
    fn mp3_is_a_small_valid_stream() {
        let (l, r) = sound();
        let mp3 = mp3_320(&l, &r, 48_000).unwrap();
        // MPEG-1 Layer III frames: a sync word; 320 kbps ≈ 40 kB a second.
        let sync = mp3.windows(2).position(|w| w[0] == 0xFF && w[1] & 0xE0 == 0xE0).unwrap();
        assert_eq!(mp3[sync + 1] & 0x1E, 0x1A, "MPEG-1 layer III");
        assert!((35_000..50_000).contains(&mp3.len()), "{} bytes", mp3.len());
        // It reads back as the same sound: as long, as loud.
        let path = std::env::temp_dir().join(format!("corinzia-mp3-{}.mp3", std::process::id()));
        std::fs::write(&path, &mp3).unwrap();
        let (ch, rate) = crate::media::decode(&path).unwrap();
        std::fs::remove_file(&path).ok();
        assert_eq!((ch.len(), rate), (2, 48_000));
        assert!((ch[0].len() as i64 - 48_000).abs() < 2_400, "{} frames", ch[0].len());
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let (want, got) = (rms(&l), rms(&ch[0][4_800..43_200]));
        assert!((got / want - 1.0).abs() < 0.05, "{got} vs {want}");
    }
}
