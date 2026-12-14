//! Sound files for audio tracks, on the main thread: decoded (WAV, FLAC,
//! MP3, Ogg Vorbis), reduced to mono or stereo, resampled to the engine's
//! rate, with peaks for drawing the waveform; kept by path, so a snapshot
//! rebuild never decodes a file again.
//!
//! Decoded sound is not held in memory: it is written once into a cache
//! folder and read from there mapped, so the system pages it in as it
//! plays and lets it go when memory is wanted (a project reopened finds
//! its files decoded already). A [`ReadAhead`] thread reads the next few
//! seconds before they play, so the audio thread never waits for the disk.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Frames per waveform peak.
pub const PEAK_FRAMES: usize = 256;

/// Changes when the cache files' layout does (older ones are not read).
const CACHE_FORMAT: u8 = 1;

/// One channel's samples.
enum Samples {
    Memory(Vec<f32>),
    /// Sound made elsewhere and kept there (a sung line).
    Shared(Arc<Vec<f32>>),
    /// A file of samples (native f32), mapped.
    Mapped(Mapped),
}

struct Mapped {
    map: Option<memmap2::Mmap>,
    /// A file of its own, removed with it (where it could not be removed
    /// while mapped).
    temporary: Option<PathBuf>,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // Unmapped first: Windows keeps a mapped file from being removed.
        self.map = None;
        if let Some(p) = self.temporary.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl Samples {
    fn as_slice(&self) -> &[f32] {
        match self {
            Samples::Memory(v) => v,
            Samples::Shared(v) => v,
            Samples::Mapped(m) => match &m.map {
                // SAFETY: a mapping starts on a page boundary (aligned for
                // f32) and is read as whole samples; the files are
                // Corinzia's own, complete before they are mapped and never
                // written after.
                Some(map) => unsafe { std::slice::from_raw_parts(map.as_ptr().cast::<f32>(), map.len() / 4) },
                None => &[],
            },
        }
    }
}

/// A decoded file at the engine's rate.
pub struct AudioData {
    /// One channel (mono) or two.
    channels: Vec<Samples>,
    pub sample_rate: f64,
    /// (min, max) of the channels together, per [`PEAK_FRAMES`] frames.
    pub peaks: Vec<(f32, f32)>,
}

/// Its size, not its samples: the arrange view fingerprints its clips by
/// their debug text every frame, and minutes of sound written out as
/// numbers took most of a second.
impl std::fmt::Debug for AudioData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioData").field("channels", &self.channels.len()).field("frames", &self.frames()).field("sample_rate", &self.sample_rate).field("peaks", &self.peaks.len()).field("on_disk", &self.on_disk()).finish()
    }
}

impl AudioData {
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, |c| c.as_slice().len())
    }
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.sample_rate
    }
    pub fn channel_count(&self) -> usize {
        self.channels.len()
    }
    /// Channel `i`'s samples (empty past the last).
    pub fn channel(&self, i: usize) -> &[f32] {
        self.channels.get(i).map_or(&[][..], Samples::as_slice)
    }
    pub fn channels(&self) -> Vec<&[f32]> {
        self.channels.iter().map(Samples::as_slice).collect()
    }
    /// Read from a file as it plays, not held in memory.
    pub fn on_disk(&self) -> bool {
        self.channels.iter().any(|c| matches!(c, Samples::Mapped(_)))
    }
    /// The bytes of samples it holds in memory.
    pub fn resident_bytes(&self) -> usize {
        self.channels.iter().map(|c| if let Samples::Memory(v) = c { v.len() * 4 } else { 0 }).sum()
    }
    /// From samples already at `sample_rate` (tests, generated sound).
    pub fn from_channels(channels: Vec<Vec<f32>>, sample_rate: f64) -> AudioData {
        let peaks = peaks(&channels);
        AudioData { channels: channels.into_iter().map(Samples::Memory).collect(), sample_rate, peaks }
    }
    /// Mono sound kept elsewhere, used as it is (not copied).
    pub fn from_shared(samples: Arc<Vec<f32>>, sample_rate: f64) -> AudioData {
        let peaks = peaks(&[samples.as_slice()]);
        AudioData { channels: vec![Samples::Shared(samples)], sample_rate, peaks }
    }
}

fn peaks(channels: &[impl AsRef<[f32]>]) -> Vec<(f32, f32)> {
    let frames = channels.first().map_or(0, |c| c.as_ref().len());
    (0..frames.div_ceil(PEAK_FRAMES))
        .map(|k| {
            let r = k * PEAK_FRAMES..((k + 1) * PEAK_FRAMES).min(frames);
            channels.iter().flat_map(|c| c.as_ref()[r.clone()].iter()).fold((0.0f32, 0.0f32), |(lo, hi), &v| (lo.min(v), hi.max(v)))
        })
        .collect()
}

/// Decodes a file to (channels, its sample rate): the first two channels.
pub fn decode(path: &Path) -> Result<(Vec<Vec<f32>>, u32), String> {
    let mut out: Vec<Vec<f32>> = Vec::new();
    let rate = decode_blocks(path, &mut |block, _| {
        out.resize(block.len().max(out.len()), Vec::new());
        for (o, b) in out.iter_mut().zip(block) {
            o.extend_from_slice(b);
        }
        Ok(())
    })?;
    Ok((out, rate))
}

/// What [`decode_blocks`] hands each packet to.
type Blocks<'a> = dyn FnMut(&[&[f32]], u32) -> Result<(), String> + 'a;

/// Decodes a file a packet at a time: `block` gets the first two
/// channels of each, with the file's rate. The file's rate.
fn decode_blocks(path: &Path, block: &mut Blocks)  -> Result<u32, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let name = path.display().to_string();
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("{name}: not a sound file Corinzia reads (WAV, FLAC, MP3, Ogg Vorbis): {e}"))?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(format!("{name}: no audio in it"))?;
    let (id, params) = (track.id, track.codec_params.clone());
    let rate = params.sample_rate.ok_or(format!("{name}: unknown sample rate"))?;
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(|e| format!("{name}: {e}"))?;
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut keep = 0;
    let mut any = false;
    let mut split: Vec<Vec<f32>> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("{name}: {e}")),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_)) => continue, // a damaged packet: skipped
            Err(e) => return Err(format!("{name}: {e}")),
        };
        let spec = *decoded.spec();
        let n = spec.channels.count().max(1);
        let b = buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if b.capacity() < decoded.capacity() * n {
            *b = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        b.copy_interleaved_ref(decoded);
        // The channels the first packet had, all through.
        if keep == 0 {
            keep = n.min(2);
            split = vec![Vec::new(); keep];
        }
        for ch in split.iter_mut() {
            ch.clear();
        }
        for frame in b.samples().chunks(n) {
            for (c, ch) in split.iter_mut().enumerate() {
                ch.push(frame[c.min(n - 1)]);
            }
        }
        if !split[0].is_empty() {
            any = true;
            let refs: Vec<&[f32]> = split.iter().map(|c| c.as_slice()).collect();
            block(&refs, rate)?;
        }
    }
    if !any {
        return Err(format!("{name}: no audio in it"));
    }
    Ok(rate)
}

/// Sound written as it comes (decoded, resampled, stretched), with its
/// peaks: into files then mapped, or kept in memory.
pub(crate) struct Spill {
    sample_rate: f64,
    to: SpillTo,
    peaks: Vec<(f32, f32)>,
    window: (f32, f32),
    in_window: usize,
}

enum SpillTo {
    Memory(Vec<Vec<f32>>),
    /// Each channel's file being written (its name while it is), to `base`
    /// with the channel's extension when done; `temporary`: gone with the
    /// sound, not kept for another time.
    Files { parts: Vec<(PathBuf, std::io::BufWriter<std::fs::File>)>, base: PathBuf, temporary: bool },
}

/// `base` with `.ext` after it.
fn with_ext(base: &Path, ext: &str) -> PathBuf {
    let mut s = base.as_os_str().to_owned();
    s.push(".");
    s.push(ext);
    PathBuf::from(s)
}

impl Spill {
    pub(crate) fn memory(channels: usize, sample_rate: f64) -> Spill {
        Spill { sample_rate, to: SpillTo::Memory(vec![Vec::new(); channels]), peaks: Vec::new(), window: (0.0, 0.0), in_window: 0 }
    }

    /// Into files named from `base` (`base.c0`, `base.c1`, `base.peaks`).
    pub(crate) fn files(channels: usize, sample_rate: f64, base: &Path, temporary: bool) -> Result<Spill, String> {
        let mut parts = Vec::new();
        for c in 0..channels {
            let part = with_ext(base, &format!("c{c}.part{}", std::process::id()));
            let f = std::fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
            parts.push((part, std::io::BufWriter::with_capacity(1 << 16, f)));
        }
        Ok(Spill { sample_rate, to: SpillTo::Files { parts, base: base.into(), temporary }, peaks: Vec::new(), window: (0.0, 0.0), in_window: 0 })
    }

    /// The next frames, a slice per channel (all as long).
    pub(crate) fn push(&mut self, block: &[&[f32]]) -> Result<(), String> {
        let Some(n) = block.first().map(|b| b.len()) else { return Ok(()) };
        for k in 0..n {
            for ch in block {
                let v = ch[k];
                self.window = (self.window.0.min(v), self.window.1.max(v));
            }
            self.in_window += 1;
            if self.in_window == PEAK_FRAMES {
                self.peaks.push(std::mem::take(&mut self.window));
                self.in_window = 0;
            }
        }
        match &mut self.to {
            SpillTo::Memory(chs) => {
                for (c, b) in chs.iter_mut().zip(block) {
                    c.extend_from_slice(b);
                }
            }
            SpillTo::Files { parts, .. } => {
                let mut bytes = Vec::with_capacity(n * 4);
                for ((path, w), b) in parts.iter_mut().zip(block) {
                    bytes.clear();
                    bytes.extend(b.iter().flat_map(|v| v.to_ne_bytes()));
                    w.write_all(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<AudioData, String> {
        if self.in_window > 0 {
            self.peaks.push(self.window);
        }
        let channels = match std::mem::replace(&mut self.to, SpillTo::Memory(vec![])) {
            SpillTo::Memory(chs) => chs.into_iter().map(Samples::Memory).collect(),
            SpillTo::Files { parts, base, temporary } => {
                let mut done = Vec::new();
                for (c, (part, w)) in parts.into_iter().enumerate() {
                    let f = w.into_inner().map_err(|e| format!("{}: {e}", part.display()))?;
                    f.sync_all().ok();
                    drop(f);
                    let file = with_ext(&base, &format!("c{c}"));
                    std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
                    done.push(file);
                }
                if !temporary {
                    // Last: a cache entry with its peaks is whole.
                    let part = with_ext(&base, &format!("peaks.part{}", std::process::id()));
                    let bytes: Vec<u8> = self.peaks.iter().flat_map(|p| [p.0.to_ne_bytes(), p.1.to_ne_bytes()]).flatten().collect();
                    std::fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
                    std::fs::rename(&part, with_ext(&base, "peaks")).map_err(|e| format!("{}: {e}", base.display()))?;
                }
                let mut chs = Vec::new();
                for file in done {
                    chs.push(map_file(&file, temporary)?);
                }
                chs
            }
        };
        Ok(AudioData { channels, sample_rate: self.sample_rate, peaks: std::mem::take(&mut self.peaks) })
    }
}

/// A file of samples, mapped (`temporary`: removed with it; at once where
/// the system lets a mapped file go on without its name).
fn map_file(file: &Path, temporary: bool) -> Result<Samples, String> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let len = f.metadata().map_err(|e| format!("{}: {e}", file.display()))?.len();
    let map = if len == 0 {
        None
    } else {
        // SAFETY: see `Samples::as_slice`.
        Some(unsafe { memmap2::Mmap::map(&f) }.map_err(|e| format!("{}: {e}", file.display()))?)
    };
    let temporary = temporary.then(|| file.to_path_buf());
    #[cfg(unix)]
    let temporary = temporary.and_then(|t| std::fs::remove_file(&t).err().map(|_| t));
    Ok(Samples::Mapped(Mapped { map, temporary }))
}

/// Resampling as the sound comes, into a [`Spill`].
struct Rerate {
    r: Option<rubato::FftFixedIn<f32>>,
    pending: Vec<Vec<f32>>,
    ratio: f64,
    frames_in: usize,
    trim: Trim,
}

/// The resampler's delay left off the start; no more than `limit` frames out.
struct Trim {
    delay: usize,
    skipped: usize,
    written: usize,
}

impl Trim {
    fn emit(&mut self, out: &[Vec<f32>], spill: &mut Spill, limit: usize) -> Result<usize, String> {
        let len = out.first().map_or(0, Vec::len);
        let skip = (self.delay - self.skipped).min(len);
        self.skipped += skip;
        let take = (len - skip).min(limit.saturating_sub(self.written));
        if take > 0 {
            let refs: Vec<&[f32]> = out.iter().map(|c| &c[skip..skip + take]).collect();
            spill.push(&refs)?;
            self.written += take;
        }
        Ok(len)
    }
}

impl Rerate {
    fn new(channels: usize, from: f64, to: f64) -> Result<Rerate, String> {
        let r = if (from - to).abs() < 0.5 || channels == 0 { None } else { Some(rubato::FftFixedIn::<f32>::new(from.round() as usize, to.round() as usize, 1024, 2, channels).map_err(|e| e.to_string())?) };
        let delay = r.as_ref().map_or(0, rubato::Resampler::output_delay);
        Ok(Rerate { r, pending: vec![Vec::new(); channels], ratio: to / from, frames_in: 0, trim: Trim { delay, skipped: 0, written: 0 } })
    }

    fn push(&mut self, block: &[&[f32]], spill: &mut Spill) -> Result<(), String> {
        use rubato::Resampler;
        let Some(r) = self.r.as_mut() else { return spill.push(block) };
        self.frames_in += block.first().map_or(0, |b| b.len());
        for (p, b) in self.pending.iter_mut().zip(block) {
            p.extend_from_slice(b);
        }
        while self.pending[0].len() >= r.input_frames_next() {
            let n = r.input_frames_next();
            let chunk: Vec<&[f32]> = self.pending.iter().map(|c| &c[..n]).collect();
            let out = r.process(&chunk, None).map_err(|e| e.to_string())?;
            self.trim.emit(&out, spill, usize::MAX)?;
            for p in self.pending.iter_mut() {
                p.drain(..n);
            }
        }
        Ok(())
    }

    fn finish(mut self, spill: &mut Spill) -> Result<(), String> {
        use rubato::Resampler;
        let Some(r) = self.r.as_mut() else { return Ok(()) };
        let want = (self.frames_in as f64 * self.ratio).round() as usize;
        let rest: Vec<&[f32]> = self.pending.iter().map(|c| c.as_slice()).collect();
        let out = r.process_partial(Some(&rest), None).map_err(|e| e.to_string())?;
        self.trim.emit(&out, spill, want)?;
        // Flush the filter until the whole file is out.
        while self.trim.written < want {
            let out = r.process_partial::<&[f32]>(None, None).map_err(|e| e.to_string())?;
            if self.trim.emit(&out, spill, want)? == 0 {
                break;
            }
        }
        Ok(())
    }
}

/// Resamples every channel from `from` Hz to `to` Hz.
pub fn resample(channels: Vec<Vec<f32>>, from: f64, to: f64) -> Result<Vec<Vec<f32>>, String> {
    let mut spill = Spill::memory(channels.len(), to);
    let mut r = Rerate::new(channels.len(), from, to)?;
    let refs: Vec<&[f32]> = channels.iter().map(|c| c.as_slice()).collect();
    r.push(&refs, &mut spill)?;
    r.finish(&mut spill)?;
    let d = spill.finish()?;
    Ok(d.channels().iter().map(|c| c.to_vec()).collect())
}

/// Where decoded sound is kept (`$XDG_CACHE_HOME/corinzia/audio`,
/// `~/.cache/corinzia/audio`, `%LOCALAPPDATA%\Corinzia\audio`, or `~/Library/Caches/Corinzia/audio`), made
/// if need be; the first time, entries unused for a month go.
pub fn cache_folder() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|a| PathBuf::from(a).join("Corinzia"))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches/Corinzia"))
    } else {
        std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).map(|d| d.join("corinzia"))
    };
    let dir = base?.join("audio");
    std::fs::create_dir_all(&dir).ok()?;
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| {
        let d = dir.clone();
        let _ = std::thread::Builder::new().name("audio cache".into()).spawn(move || prune(&d, std::time::SystemTime::now()));
    });
    Some(dir)
}

/// Removes cache entries last used over a month before `now`, and files
/// left half written or stretched sound left behind (a day old).
fn prune(dir: &Path, now: std::time::SystemTime) {
    const DAY: u64 = 24 * 3600;
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let age = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok()).map_or(0, |d| d.as_secs());
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".peaks") && age(&path) > 30 * DAY {
            let base = path.with_extension("");
            for ext in ["c0", "c1"] {
                let _ = std::fs::remove_file(with_ext(&base, ext));
            }
            let _ = std::fs::remove_file(&path);
        } else if (name.contains(".part") || name.starts_with("render-")) && age(&path) > DAY {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// A file's entry in the cache: from its full path, size, time written,
/// and the engine's rate (a file changed, or another rate, is another).
fn cache_key(path: &Path, rate: f64) -> Option<String> {
    fn fnv(h: &mut u64, bytes: &[u8]) {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    let meta = std::fs::metadata(path).ok()?;
    let written = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    fnv(&mut h, full.to_string_lossy().as_bytes());
    fnv(&mut h, &meta.len().to_le_bytes());
    fnv(&mut h, &written.to_le_bytes());
    fnv(&mut h, &rate.to_bits().to_le_bytes());
    fnv(&mut h, &[CACHE_FORMAT]);
    Some(format!("{h:016x}"))
}

/// A cache entry decoded before, if it is whole.
fn open_cached(base: &Path, rate: f64) -> Option<AudioData> {
    let peaks_file = with_ext(base, "peaks");
    let bytes = std::fs::read(&peaks_file).ok()?;
    let f = |b: &[u8]| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
    let peaks: Vec<(f32, f32)> = bytes.as_chunks::<8>().0.iter().map(|c| (f(&c[..4]), f(&c[4..]))).collect();
    let mut channels = vec![map_file(&with_ext(base, "c0"), false).ok()?];
    if with_ext(base, "c1").exists() {
        channels.push(map_file(&with_ext(base, "c1"), false).ok()?);
    }
    let d = AudioData { channels, sample_rate: rate, peaks };
    let frames = d.frames();
    if frames == 0 || d.channels().iter().any(|c| c.len() != frames) || d.peaks.len() != frames.div_ceil(PEAK_FRAMES) {
        return None;
    }
    // Used: kept another month.
    if let Ok(f) = std::fs::File::options().append(true).open(&peaks_file) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Some(d)
}

/// A file decoded at `rate`: from the cache folder `cache` (decoded into
/// it the first time), or into memory without one.
fn load(path: &Path, rate: f64, cache: Option<&Path>) -> Result<AudioData, String> {
    let base = cache.and_then(|dir| Some(dir.join(cache_key(path, rate)?)));
    if let Some(d) = base.as_deref().and_then(|b| open_cached(b, rate)) {
        return Ok(d);
    }
    let mut spill: Option<Spill> = None;
    let mut rerate: Option<Rerate> = None;
    let mut failed: Option<String> = None;
    decode_blocks(path, &mut |block, from| {
        if spill.is_none() {
            let n = block.len();
            spill = Some(match base.as_deref().map(|b| Spill::files(n, rate, b, false)) {
                Some(Ok(s)) => s,
                Some(Err(e)) => {
                    failed = Some(e);
                    Spill::memory(n, rate)
                }
                None => Spill::memory(n, rate),
            });
            rerate = Some(Rerate::new(n, from as f64, rate)?);
        }
        match (rerate.as_mut(), spill.as_mut()) {
            (Some(r), Some(s)) => r.push(block, s),
            _ => Ok(()),
        }
    })?;
    let (Some(r), Some(mut s)) = (rerate, spill) else { return Err(format!("{}: no audio in it", path.display())) };
    r.finish(&mut s)?;
    if let Some(e) = failed {
        eprintln!("audio cache: {e} (kept in memory)");
    }
    s.finish()
}

/// A place for sound stretched or made for a while (removed with it), when
/// there is a cache folder.
pub(crate) fn temporary_base() -> Option<PathBuf> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Some(cache_folder()?.join(format!("render-{}-{n}", std::process::id())))
}

/// Decoded files by path, for one engine rate.
pub struct Media {
    pub sample_rate: f64,
    /// Where relative paths start (the project file's folder).
    pub base: Option<PathBuf>,
    /// Where decoded files are kept (none: in memory).
    pub cache: Option<PathBuf>,
    files: HashMap<PathBuf, Result<Arc<AudioData>, String>>,
}

impl Media {
    pub fn new(sample_rate: f64) -> Media {
        Media { sample_rate, base: None, cache: cache_folder(), files: HashMap::new() }
    }

    pub fn resolve(&self, file: &str) -> PathBuf {
        let p = PathBuf::from(file);
        match (&self.base, p.is_relative()) {
            (Some(b), true) => b.join(p),
            _ => p,
        }
    }

    /// The file decoded at the engine's rate (decoded once; a failure is
    /// remembered too, until [`Media::forget`]).
    pub fn get(&mut self, file: &str) -> Result<Arc<AudioData>, String> {
        let path = self.resolve(file);
        let rate = self.sample_rate;
        let cache = self.cache.as_deref();
        self.files
            .entry(path.clone())
            .or_insert_with(|| {
                // A cache that cannot be written: in memory, as before.
                let d = load(&path, rate, cache).or_else(|e| if cache.is_some() { load(&path, rate, None) } else { Err(e) })?;
                Ok(Arc::new(d))
            })
            .clone()
    }

    /// Already decoded (no work): for drawing.
    pub fn loaded(&self, file: &str) -> Option<Arc<AudioData>> {
        self.files.get(&self.resolve(file)).and_then(|r| r.as_ref().ok().cloned())
    }

    /// Puts sound in under a name (tests, generated audio).
    pub fn insert(&mut self, file: &str, data: AudioData) {
        let path = self.resolve(file);
        self.files.insert(path, Ok(Arc::new(data)));
    }

    /// Drops files no clip uses, and failures (to try them again).
    pub fn retain(&mut self, used: &[String]) {
        let keep: Vec<PathBuf> = used.iter().map(|f| self.resolve(f)).collect();
        self.files.retain(|p, r| r.is_ok() && keep.contains(p));
    }
}

/// Frames of a sound.
pub type Part = (Arc<AudioData>, std::ops::Range<usize>);

/// The parts of mapped sound about to play, read on a thread of its own
/// just before, so the audio thread finds them in memory.
pub struct ReadAhead {
    tx: Option<std::sync::mpsc::Sender<Vec<Part>>>,
}

impl Default for ReadAhead {
    fn default() -> Self {
        ReadAhead::new()
    }
}

impl ReadAhead {
    pub fn new() -> ReadAhead {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<Part>>();
        let spawned = std::thread::Builder::new().name("audio read-ahead".into()).spawn(move || {
            while let Ok(mut parts) = rx.recv() {
                // Only the latest wish counts.
                while let Ok(p) = rx.try_recv() {
                    parts = p;
                }
                touch(&parts);
            }
        });
        ReadAhead { tx: spawned.is_ok().then_some(tx) }
    }

    /// These frames of these sounds are wanted soon.
    pub fn request(&self, parts: Vec<Part>) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(parts);
        }
    }
}

/// Reads a sample in each page of the parts (on disk) of these sounds, so
/// the system brings them into memory.
pub fn touch(parts: &[Part]) {
    const PAGE: usize = 1024; // samples in 4 KiB
    let mut sum = 0.0f32;
    for (d, r) in parts.iter().filter(|(d, _)| d.on_disk()) {
        for ch in d.channels() {
            let r = r.start.min(ch.len())..r.end.min(ch.len());
            for k in r.step_by(PAGE) {
                sum += ch[k];
            }
        }
    }
    std::hint::black_box(sum);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_wav(path: &Path, rate: u32, samples: &[i16]) {
        let mut b = Vec::new();
        let data = (samples.len() * 2) as u32;
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes()); // PCM
        b.extend_from_slice(&1u16.to_le_bytes()); // mono
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn a_wav_file_is_decoded_and_resampled() {
        let dir = std::env::temp_dir().join(format!("corinzia-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // One second of 441 Hz at 44.1 kHz.
        let tone: Vec<i16> = (0..44100).map(|i| ((i as f64 * 441.0 / 44100.0 * std::f64::consts::TAU).sin() * 16000.0) as i16).collect();
        write_wav(&dir.join("tone.wav"), 44100, &tone);
        let mut m = Media::new(48000.0);
        m.base = Some(dir.clone());
        m.cache = None;
        let a = m.get("tone.wav").unwrap();
        assert!(!a.on_disk());
        assert_eq!(a.channel_count(), 1);
        assert_eq!(a.frames(), 48000);
        // Still 441 Hz: a period is 48000 / 441 frames; compare a stretch
        // away from the ends with the ideal sine.
        let err = (10000..11000).map(|i| (a.channel(0)[i] as f64 - (i as f64 * 441.0 / 48000.0 * std::f64::consts::TAU).sin() * 16000.0 / 32768.0).abs()).fold(0.0, f64::max);
        assert!(err < 0.01, "{err}");
        assert!(a.peaks.iter().any(|p| p.1 > 0.45));
        assert!(Arc::ptr_eq(&a, &m.get("tone.wav").unwrap()), "decoded once");
        assert!(m.get("missing.wav").is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_file_is_decoded_once_onto_disk_and_read_from_there() {
        let dir = std::env::temp_dir().join(format!("corinzia-media-cache-{}", std::process::id()));
        let cache = dir.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        // Ten seconds of 441 Hz at 44.1 kHz, longer than a resampler block.
        let tone: Vec<i16> = (0..441_000).map(|i| ((i as f64 * 441.0 / 44100.0 * std::f64::consts::TAU).sin() * 16000.0) as i16).collect();
        write_wav(&dir.join("tone.wav"), 44100, &tone);
        let open = || {
            let mut m = Media::new(48000.0);
            m.base = Some(dir.clone());
            m.cache = Some(cache.clone());
            m.get("tone.wav").unwrap()
        };
        let a = open();
        assert!(a.on_disk() && a.resident_bytes() == 0, "{a:?}");
        assert_eq!(a.frames(), 480_000);
        let ideal = |i: usize| (i as f64 * 441.0 / 48000.0 * std::f64::consts::TAU).sin() * 16000.0 / 32768.0;
        for at in [10_000, 200_000, 470_000] {
            let err = (at..at + 1000).map(|i| (a.channel(0)[i] as f64 - ideal(i)).abs()).fold(0.0, f64::max);
            assert!(err < 0.01, "at {at}: {err}");
        }
        // As decoded in memory.
        let (ch, rate) = decode(&dir.join("tone.wav")).unwrap();
        let mem = resample(ch, rate as f64, 48000.0).unwrap();
        assert_eq!(mem[0].len(), a.frames());
        assert!(mem[0].iter().zip(a.channel(0)).all(|(x, y)| (x - y).abs() < 1e-6), "streamed as at once");
        assert_eq!(a.peaks.len(), a.frames().div_ceil(PEAK_FRAMES));
        let files = || std::fs::read_dir(&cache).unwrap().count();
        assert_eq!(files(), 2, "the samples and their peaks");
        // Opened again (another session): from the cache, not decoded.
        std::fs::write(dir.join("other.wav"), b"").unwrap();
        let b = open();
        assert!(b.on_disk() && b.frames() == a.frames() && b.peaks == a.peaks);
        assert_eq!(files(), 2);
        // A month unused: gone.
        drop((a, b));
        prune(&cache, std::time::SystemTime::now() + std::time::Duration::from_secs(31 * 24 * 3600));
        assert_eq!(files(), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn half_written_or_broken_cache_entries_are_decoded_again() {
        let dir = std::env::temp_dir().join(format!("corinzia-media-broken-{}", std::process::id()));
        let cache = dir.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let tone: Vec<i16> = (0..4410).map(|i| (i % 100) as i16 * 100).collect();
        write_wav(&dir.join("t.wav"), 44100, &tone);
        let key = cache_key(&dir.join("t.wav"), 48000.0).unwrap();
        // Samples without their peaks (the program stopped while writing).
        std::fs::write(cache.join(format!("{key}.c0")), [0u8; 16]).unwrap();
        let mut m = Media::new(48000.0);
        (m.base, m.cache) = (Some(dir.clone()), Some(cache.clone()));
        assert_eq!(m.get("t.wav").unwrap().frames(), 4800);
        std::fs::remove_dir_all(&dir).ok();
    }
}
