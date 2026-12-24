//! Sung voices: a vocal part's notes and the lyrics under them, sung by
//! CHIMERA (a physical model of the voice: lungs, folds, tract, lips; see
//! docs/CHIMERA.md).
//!
//! A part is split into lines (one singer each: a voice of a staff, and the
//! notes of a chord in it from the top down), a line into phrases (notes
//! joined without a rest between them), and each phrase rendered on its own
//! and kept: editing one phrase renders that one again, not the part.
//! Rendering happens when the playback plan is built, never on the audio
//! thread.

use chimera::anatomy::human::{BodyMix, HumanBody, BODY_CHILD, BODY_FEMALE, BODY_MALE};
use chimera::phonetics::english::EnglishG2P;
use chimera::phonetics::mandarin::MandarinLexicon;
use chimera::phonetics::spanish::SpanishG2P;
use chimera::phonetics::sing::{plan_song, SongOptions, SungNote};
use chimera::phonetics::syllables::{lyrics_in, Lang};
use chimera::phonetics::Syllable;
use chimera::voice::human_voice::{HumanVoice, SourcePatch};
use corinzia_model::{Id, LyricLanguage, Movement, Project};
use corinzia_perform::Performance;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

/// Seconds a phrase's sound starts before its first beat (its first
/// consonants come before the beat, as singers place them).
pub const LEAD: f64 = 0.3;
/// Seconds rendered after a phrase's last note (the release and the room).
const TAIL: f64 = 0.4;
/// A gap longer than this between one note's end and the next's start is a
/// rest: a breath, and a new phrase.
const BREATH: f64 = 0.08;
/// A sung phrase's RMS before its dynamics (about −32 dBFS: a soloist at
/// mf sits with the built-in instruments).
const LEVEL: f64 = 0.025;

/// Whose vocal tract sings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Body {
    Male,
    Female,
    Child,
}

impl Body {
    fn tract(self) -> HumanBody {
        match self {
            Body::Male => BODY_MALE,
            Body::Female => BODY_FEMALE,
            Body::Child => BODY_CHILD,
        }
    }
    fn mix(self) -> BodyMix {
        match self {
            Body::Male => BodyMix::MALE,
            Body::Female => BodyMix::FEMALE,
            Body::Child => BodyMix::CHILD,
        }
    }
}

/// A lyric syllable under a note, as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// The word goes on to the next syllable.
    pub hyphen: bool,
    /// The language its Latin script is read in.
    pub lang: LyricLanguage,
}

/// A note to sing: seconds from the movement's start, its key (MIDI,
/// sounding), how loud (0..1) and its syllable (none: the syllable before
/// goes on, a melisma, or "ah" when there is none).
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub on: f64,
    pub off: f64,
    pub key: f64,
    pub velocity: f32,
    pub lyric: Option<Word>,
}

/// A phrase as sung: when it starts (seconds from the movement's start, of
/// its first sample: `LEAD` before its first beat) and its sound (mono).
#[derive(Clone, Debug)]
pub struct Sung {
    pub start: f64,
    pub gain: f32,
    pub samples: Arc<Vec<f32>>,
}

/// The dictionaries the lyrics are read with (English: the CMU dictionary;
/// Mandarin: its lexicon), loaded once.
fn dictionaries() -> &'static (EnglishG2P, MandarinLexicon) {
    static D: OnceLock<(EnglishG2P, MandarinLexicon)> = OnceLock::new();
    D.get_or_init(|| {
        use std::io::Read;
        let gunzip = |gz: &[u8]| {
            let mut s = String::new();
            let _ = flate2::read::GzDecoder::new(gz).read_to_string(&mut s);
            s
        };
        chimera::init();
        let mut g = EnglishG2P::new();
        g.load_dict(&gunzip(include_bytes!("../../../assets/chimera/cmudict.txt.gz")));
        let mut zh = MandarinLexicon::new();
        zh.load(&gunzip(include_bytes!("../../../assets/chimera/mandarin.txt.gz")));
        (g, zh)
    })
}

/// Lyrics -> CHIMERA's syllables, Latin script read in `lang`.
fn read(text: &str, lang: LyricLanguage) -> Vec<Syllable> {
    let (g, zh) = dictionaries();
    let lang = match lang {
        LyricLanguage::English => Lang::En,
        LyricLanguage::Turkish => Lang::Tr,
        LyricLanguage::Finnish => Lang::Fi,
        LyricLanguage::Spanish => {
            // Spanish reads its words through its own G2P (default dialect).
            static ES: OnceLock<SpanishG2P> = OnceLock::new();
            return lyrics_in(text, ES.get_or_init(SpanishG2P::new), zh, Lang::Es);
        }
    };
    lyrics_in(text, g, zh, lang)
}

/// A syllable holding the one before's vowel on (a melisma).
fn held(prev: &Syllable) -> Syllable {
    Syllable { text: "~".into(), onset: vec![], nucleus: prev.nucleus.clone(), coda: vec![], melisma: Some(true), word_end: prev.word_end, ..Default::default() }
}

/// Only what a lyric reader should see: letters, apostrophes and the
/// punctuation that marks a breath.
fn clean(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric() || matches!(c, '\'' | '’' | ',' | '.' | ';' | ':' | '!' | '?')).collect()
}

/// Each note's syllable: the words put back together from their syllables
/// (so the dictionary reads "glory", not "glo" and "ry"), split again as the
/// notes have them; when the reader splits a word differently from the
/// score, each of the score's syllables is read alone.
pub fn syllables(notes: &[Note]) -> Vec<Syllable> {
    let mut out: Vec<Option<Syllable>> = vec![None; notes.len()];
    let mut i = 0;
    while i < notes.len() {
        if notes[i].lyric.is_none() {
            i += 1;
            continue;
        }
        // A word: its syllables' notes, up to one without a hyphen.
        let mut parts = vec![i];
        let mut j = i;
        while notes[j].lyric.as_ref().is_some_and(|w| w.hyphen) {
            match (j + 1..notes.len()).find(|&k| notes[k].lyric.is_some()) {
                Some(k) => {
                    parts.push(k);
                    j = k;
                }
                None => break,
            }
        }
        let texts: Vec<String> = parts.iter().map(|&k| clean(&notes[k].lyric.as_ref().map(|w| w.text.clone()).unwrap_or_default())).collect();
        let lang = notes[i].lyric.as_ref().map(|w| w.lang).unwrap_or_default();
        let whole = read(&texts.concat(), lang);
        if whole.len() == parts.len() {
            for (k, s) in parts.iter().zip(whole) {
                out[*k] = Some(s);
            }
        } else {
            for (k, t) in parts.iter().zip(&texts) {
                let mut s = read(t, lang);
                if !s.is_empty() {
                    // A syllable read as two: its sounds as one.
                    let mut first = s.remove(0);
                    if let Some(last) = s.pop() {
                        first.coda = last.coda;
                    }
                    first.word_end = *k == j;
                    out[*k] = Some(first);
                }
            }
        }
        i = j + 1;
    }
    // Notes without a syllable hold the one before; at the start, "ah".
    let mut prev: Option<Syllable> = None;
    out.into_iter()
        .map(|s| match s {
            Some(s) => {
                prev = Some(s.clone());
                s
            }
            None => match &prev {
                Some(p) => held(p),
                None => {
                    let ah = read("ah", LyricLanguage::English).into_iter().next().unwrap_or_default();
                    prev = Some(ah.clone());
                    ah
                }
            },
        })
        .collect()
}

/// A line's notes split where it breathes (a rest, or a phrase mark in the
/// lyrics), each phrase with its notes' indices.
pub fn phrases(notes: &[Note]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..=notes.len() {
        if i == notes.len() || notes[i].on - notes[i - 1].off > BREATH {
            out.push(from..i);
            from = i;
        }
    }
    out
}

/// Renders (or finds, rendered before) every phrase of a line. `voices`
/// singers sing it (a section: each a little apart in pitch and time).
pub fn sing_line(notes: &[Note], body: Body, voices: u8, sample_rate: f64) -> Vec<Sung> {
    if let Some(kept) = sung_line(notes, body, voices, sample_rate) {
        return kept;
    }
    let out = sing_phrases(notes, body, voices, sample_rate);
    let mut lines = LINES.lock().unwrap_or_else(|e| e.into_inner());
    lines.retain(|(k, _)| *k != line_key(notes, body, voices, sample_rate));
    lines.push((line_key(notes, body, voices, sample_rate), out.clone()));
    // The lines of the last few scores.
    if lines.len() > 256 {
        lines.remove(0);
    }
    out
}

/// A line sung before, as it was (none: not yet): looked up by the notes
/// and words as given, so neither the dictionaries nor any rendering is
/// needed (a playback plan built on the interface's thread asks this).
pub fn sung_line(notes: &[Note], body: Body, voices: u8, sample_rate: f64) -> Option<Vec<Sung>> {
    let key = line_key(notes, body, voices, sample_rate);
    LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())
}

/// Lines sung (by `line_key`), oldest first.
static LINES: Mutex<Vec<(u64, Vec<Sung>)>> = Mutex::new(Vec::new());

fn line_key(notes: &[Note], body: Body, voices: u8, sample_rate: f64) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (body, voices, sample_rate.to_bits()).hash(&mut h);
    for n in notes {
        (n.on.to_bits(), n.off.to_bits(), n.key.to_bits(), n.velocity.to_bits(), n.lyric.as_ref().map(|w| (&w.text, w.hyphen))).hash(&mut h);
    }
    h.finish()
}

/// Every phrase of a line, each rendered or found kept.
fn sing_phrases(notes: &[Note], body: Body, voices: u8, sample_rate: f64) -> Vec<Sung> {
    let syl = syllables(notes);
    // Each phrase of each singer: (its notes, syllables, start, gain,
    // detune, singer), rendered side by side on the computer's cores.
    let mut tasks = Vec::new();
    for r in phrases(notes) {
        let ns = &notes[r.clone()];
        let ss = &syl[r];
        // Singers on one pitch add up almost in phase: a section of n is
        // about as loud as one singer, a little fuller (as a choir's line
        // sits beside a soloist).
        let n = voices.max(1) as f32;
        let gain = (0.35 + 0.65 * ns.iter().map(|n| n.velocity).sum::<f32>() / ns.len() as f32) * if n > 1.0 { 1.2 / n } else { 1.0 };
        for v in 0..voices.max(1) {
            // The second singer of a section a few cents flat and a little late.
            let (cents, late) = [(0.0, 0.0), (-0.07, 0.018), (0.06, -0.012), (-0.04, 0.03)][v as usize % 4];
            tasks.push((ns, ss, ns[0].on + late - LEAD, gain, cents, v));
        }
    }
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let mut out: Vec<Option<Sung>> = vec![None; tasks.len()];
    std::thread::scope(|scope| {
        // Task k on worker k mod cores (phrases of a line are alike in length).
        let workers: Vec<_> = (0..cores.min(tasks.len()))
            .map(|w| {
                let tasks = &tasks;
                scope.spawn(move || tasks.iter().enumerate().skip(w).step_by(cores).map(|(k, &(ns, ss, start, gain, cents, v))| (k, Sung { start, gain, samples: phrase(ns, ss, body, cents, v, sample_rate) })).collect::<Vec<_>>())
            })
            .collect();
        for w in workers {
            for (k, sung) in w.join().unwrap_or_default() {
                out[k] = Some(sung);
            }
        }
    });
    out.into_iter().flatten().collect()
}

/// Phrases sung, by their inputs' hash, and the order they came in.
type Kept = (HashMap<u64, Arc<Vec<f32>>>, Vec<u64>);

/// One phrase sung, kept while unchanged.
fn phrase(notes: &[Note], syl: &[Syllable], body: Body, detune: f64, singer: u8, sample_rate: f64) -> Arc<Vec<f32>> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (body, singer, detune.to_bits(), sample_rate.to_bits()).hash(&mut h);
    let t0 = notes[0].on;
    for (n, s) in notes.iter().zip(syl) {
        ((n.on - t0).to_bits(), (n.off - t0).to_bits(), n.key.to_bits(), &s.text, s.melisma, s.nucleus.ipa.as_str()).hash(&mut h);
    }
    let key = h.finish();
    static CACHE: OnceLock<Mutex<Kept>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(s) = cache.lock().unwrap_or_else(|e| e.into_inner()).0.get(&key) {
        return s.clone();
    }
    let samples = {
        let _core = Core::take();
        Arc::new(render(notes, syl, body, detune, singer, sample_rate))
    };
    let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
    c.0.insert(key, samples.clone());
    c.1.push(key);
    // About 20 minutes of sound kept at most; the oldest go first.
    let mut total: usize = c.0.values().map(|s| s.len()).sum();
    while total > (sample_rate * 1200.0) as usize && c.1.len() > 1 {
        let old = c.1.remove(0);
        if let Some(s) = c.0.remove(&old) {
            total -= s.len();
        }
    }
    samples
}

/// One core's share of rendering, held while a phrase renders. Lines and
/// their phrases each get a thread, and several scores may be sung at once
/// (tests run side by side): without a cap they would ask for cores × cores
/// threads, and the interface's thread would wait behind them all. With it,
/// at most one phrase per core but one renders in the whole process (that
/// one left to the interface); the rest sleep.
struct Core;

static CORES: (Mutex<usize>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());

impl Core {
    fn take() -> Core {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(1).max(1);
        let mut busy = CORES.0.lock().unwrap_or_else(|e| e.into_inner());
        while *busy >= cores {
            busy = CORES.1.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        *busy += 1;
        Core
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        *CORES.0.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        CORES.1.notify_one();
    }
}

fn render(notes: &[Note], syl: &[Syllable], body: Body, detune: f64, singer: u8, sample_rate: f64) -> Vec<f32> {
    let t0 = notes[0].on;
    // Each note lasts to the next one's start (a phrase is sung joined);
    // with bpm 60 a beat is a second.
    let sung: Vec<SungNote> = notes
        .iter()
        .zip(syl)
        .enumerate()
        .map(|(i, (n, s))| {
            let end = notes.get(i + 1).map_or(n.off, |m| m.on);
            SungNote { midi: n.key + detune, beats: (end - n.on).max(0.05), syl: s.clone() }
        })
        .collect();
    let opts = SongOptions { body: body.mix(), bpm: 60.0, t0: LEAD, vibrato: 30.0 + 6.0 * singer as f64 };
    let plan = plan_song(&sung, &opts);
    let mut v = HumanVoice::new(sample_rate, body.tract(), 2);
    let hz = 440.0 * 2f64.powf((notes[0].key + detune - 69.0) / 12.0);
    v.set_source(&SourcePatch { f0: Some(hz), voiced: Some(true), pressure: Some(9.0), tension: Some(0.55), ..Default::default() });
    v.schedule(&plan.gestures);
    let end = plan.end.max(notes.last().map_or(0.0, |n| n.off - t0) + LEAD);
    let mut out = vec![0f32; ((end + TAIL) * sample_rate).round() as usize];
    for block in out.chunks_mut(128) {
        v.render(block);
    }
    // To one loudness (the model's level varies with the body and the
    // pitch): RMS over the notes, so the dynamics alone set how loud it is,
    // level with the built-in instruments.
    let a = (LEAD * sample_rate) as usize;
    let b = ((end - 0.05).max(LEAD + 0.05) * sample_rate) as usize;
    let part = &out[a.min(out.len())..b.min(out.len())];
    let rms = (part.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / part.len().max(1) as f64).sqrt();
    if rms > 1e-6 {
        let k = (LEVEL / rms) as f32;
        out.iter_mut().for_each(|x| *x *= k);
    }
    out
}

/// Whose tract sings an instrument's line: a child's for a boy soprano, a
/// boys' or children's choir (or a name that says boy, child or treble
/// voice); a woman's for sopranos and altos; a man's for tenors, baritones
/// and basses; for a choir or an unnamed voice, by the line's clef (bass
/// clefs and the tenor's octave treble: a man's) and else its range.
pub fn body_of(project: &Project, instrument: Id, clef: &str, mean_key: f64) -> Body {
    let Some(inst) = project.instrument(instrument) else { return Body::Female };
    let name = inst.name.to_lowercase();
    let kind = inst.kind.map(|k| k.id).unwrap_or("");
    if matches!(kind, "boy-soprano" | "boys-choir" | "childrens-choir") || ["boy", "child", "kinder", "knaben"].iter().any(|w| name.contains(w)) {
        return Body::Child;
    }
    match kind {
        "soprano" | "alto" => Body::Female,
        "tenor" | "baritone" | "bass-voice" => Body::Male,
        _ if clef.starts_with("bass") || clef == "treble_8" => Body::Male,
        _ if clef.starts_with("treble") || clef == "soprano" || clef == "mezzo" => Body::Female,
        _ => {
            if mean_key >= 62.0 {
                Body::Female
            } else {
                Body::Male
            }
        }
    }
}

/// Whether an instrument is a voice (sung with CHIMERA).
pub fn is_voice(project: &Project, instrument: Id) -> bool {
    project.instrument(instrument).and_then(|i| i.kind).is_some_and(|k| k.family == Some(corinzia_model::catalog::Family::Voices))
}

/// A track's sung lines in a movement: (instrument, staff and voice, chord
/// rank) -> its notes, from the performance, with the lyrics of the verse
/// each pass through a repeat is on.
pub fn lines(project: &Project, m: &Movement, perf: &Performance, track: Id) -> Vec<(Body, u8, Vec<Note>)> {
    // Each notehead's event's lyrics.
    let mut lyrics: HashMap<u64, &Vec<corinzia_score::score::Lyric>> = HashMap::new();
    for lane in &m.lanes {
        for v in &lane.voices {
            for e in v.events.iter() {
                if !e.lyrics.is_empty() {
                    for p in &e.heads {
                        lyrics.insert(p.id, &e.lyrics);
                    }
                }
            }
        }
    }
    // (instrument, staff << 8 | voice, chord rank) -> its notes, sounding keys.
    type Line<'a> = Vec<(&'a corinzia_perform::PerformedNote, f64)>;
    let mut groups: HashMap<(Id, u32, usize), Line> = HashMap::new();
    let mut idx: Vec<&corinzia_perform::PerformedNote> = perf.notes.iter().filter(|n| project.instrument(n.instrument).and_then(|i| i.track) == Some(track) && is_voice(project, n.instrument)).collect();
    idx.sort_by(|a, b| a.on_q.total_cmp(&b.on_q).then(b.key.cmp(&a.key)));
    // A chord's notes from the top: the first line, the second…
    let mut rank_at: HashMap<(u32, u64), usize> = HashMap::new();
    for n in idx {
        let r = rank_at.entry((n.voice, n.on_q.to_bits())).or_insert(0);
        let rank = *r;
        *r += 1;
        let key = project.sounding_key(n.instrument, n.key) as f64;
        groups.entry((n.instrument, n.voice, rank)).or_default().push((n, key));
    }
    let mut out = Vec::new();
    let mut keys: Vec<_> = groups.keys().copied().collect();
    keys.sort();
    for g in keys {
        let list = &groups[&g];
        let notes: Vec<Note> = list
            .iter()
            .map(|(n, key)| {
                // The pass through repeats this is: the verse sung.
                let written = perf.written_quarter(n.on_q);
                let pass = perf.spans.iter().take_while(|s| s.performed_q <= n.on_q + 1e-9).filter(|s| written >= s.written_q - 1e-9 && written < s.written_q + s.length_q - 1e-9).count().max(1);
                // (Its own verse, else the first.)
                let ly = lyrics.get(&n.element).and_then(|l| l.iter().find(|x| x.verse as usize == pass).or_else(|| l.iter().find(|x| x.verse <= 1)));
                let on = n.on_sec(&perf.tempo);
                Note { on, off: n.off_sec(&perf.tempo).max(on + 0.05), key: *key, velocity: n.velocity, lyric: ly.filter(|l| !l.text.trim().is_empty()).map(|l| Word { text: l.text.clone(), hyphen: l.hyphen, lang: project.instrument(n.instrument).map(|i| i.lyrics).unwrap_or_default() }) }
            })
            .collect();
        let lane = (g.1 >> 8) as usize;
        let clef = m.lanes.get(lane).and_then(|l| l.clefs.first()).map(|c| c.clef.as_str()).unwrap_or("");
        let mean = notes.iter().map(|n| n.key).sum::<f64>() / notes.len().max(1) as f64;
        out.push((body_of(project, g.0, clef, mean), (g.1 & 0xff) as u8, notes));
    }
    out
}

#[cfg(test)]
mod tests;
