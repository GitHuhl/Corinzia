//! Harmony heard as it is played: the chord under the hands and the key
//! around it, in real time.
//!
//! * **Chords** by template matching (as Pardo and Birmingham's): every
//!   root and quality is scored by the weight of the pitch classes it
//!   explains, less the weight of those it does not and a little for each
//!   of its tones missing (a missing fifth costs least: it is often left
//!   out). The lowest note leans the choice towards the chord built on it,
//!   and names the inversion. Notes held count fully; notes let go fade
//!   over a few tenths of a second, so a broken chord is heard as one.
//! * **Keys** by correlating a fading histogram of the pitch classes heard
//!   with the Krumhansl–Kessler key profiles (the probe-tone ratings of
//!   how well each degree fits a major or minor key), over all 24 keys.
//! * The chord's function in the key (a Roman numeral), and the scale that
//!   fits the chord in the key, for the accompaniment to move in.
//!
//! Both change only when the evidence clearly moves (hysteresis): a passing
//! note does not change the chord, nor one chromatic chord the key.

/// A chord's kind: its tones above the root (semitones).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Quality {
    Major,
    Minor,
    Diminished,
    Augmented,
    Sus2,
    Sus4,
    Dominant7,
    Major7,
    Minor7,
    HalfDiminished7,
    Diminished7,
    Major6,
    Minor6,
    MinorMajor7,
    Add9,
}

impl Quality {
    pub const ALL: [Quality; 15] = [
        Quality::Major,
        Quality::Minor,
        Quality::Diminished,
        Quality::Augmented,
        Quality::Sus2,
        Quality::Sus4,
        Quality::Dominant7,
        Quality::Major7,
        Quality::Minor7,
        Quality::HalfDiminished7,
        Quality::Diminished7,
        Quality::Major6,
        Quality::Minor6,
        Quality::MinorMajor7,
        Quality::Add9,
    ];

    /// The tones (semitones above the root), the root first, then the
    /// third (or what stands for it), the fifth, then the rest.
    pub fn tones(self) -> &'static [u8] {
        match self {
            Quality::Major => &[0, 4, 7],
            Quality::Minor => &[0, 3, 7],
            Quality::Diminished => &[0, 3, 6],
            Quality::Augmented => &[0, 4, 8],
            Quality::Sus2 => &[0, 2, 7],
            Quality::Sus4 => &[0, 5, 7],
            Quality::Dominant7 => &[0, 4, 7, 10],
            Quality::Major7 => &[0, 4, 7, 11],
            Quality::Minor7 => &[0, 3, 7, 10],
            Quality::HalfDiminished7 => &[0, 3, 6, 10],
            Quality::Diminished7 => &[0, 3, 6, 9],
            Quality::Major6 => &[0, 4, 7, 9],
            Quality::Minor6 => &[0, 3, 7, 9],
            Quality::MinorMajor7 => &[0, 3, 7, 11],
            Quality::Add9 => &[0, 4, 7, 2],
        }
    }

    /// How much less likely than a plain triad (a simpler chord wins a tie).
    fn rarity(self) -> f32 {
        match self {
            Quality::Major | Quality::Minor => 0.0,
            Quality::Dominant7 | Quality::Minor7 | Quality::Major7 => 0.01,
            Quality::Diminished | Quality::HalfDiminished7 | Quality::Sus4 => 0.02,
            Quality::Major6 | Quality::Minor6 | Quality::Diminished7 => 0.025,
            Quality::Augmented | Quality::Sus2 | Quality::MinorMajor7 | Quality::Add9 => 0.03,
        }
    }

    /// The chord symbol's suffix ("m7", "maj7", "°").
    pub fn suffix(self) -> &'static str {
        match self {
            Quality::Major => "",
            Quality::Minor => "m",
            Quality::Diminished => "°",
            Quality::Augmented => "+",
            Quality::Sus2 => "sus2",
            Quality::Sus4 => "sus4",
            Quality::Dominant7 => "7",
            Quality::Major7 => "maj7",
            Quality::Minor7 => "m7",
            Quality::HalfDiminished7 => "ø7",
            Quality::Diminished7 => "°7",
            Quality::Major6 => "6",
            Quality::Minor6 => "m6",
            Quality::MinorMajor7 => "m(maj7)",
            Quality::Add9 => "add9",
        }
    }

    /// Minor-sounding (a lower-case numeral).
    fn minorish(self) -> bool {
        matches!(self, Quality::Minor | Quality::Diminished | Quality::Minor7 | Quality::HalfDiminished7 | Quality::Diminished7 | Quality::Minor6 | Quality::MinorMajor7)
    }
}

/// A chord: its root and lowest note (pitch classes, 0 = C) and its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub root: u8,
    pub quality: Quality,
    pub bass: u8,
}

impl Chord {
    pub fn new(root: u8, quality: Quality) -> Chord {
        Chord { root: root % 12, quality, bass: root % 12 }
    }

    /// Its pitch classes, the root first (see [`Quality::tones`]).
    pub fn pitch_classes(&self) -> Vec<u8> {
        self.quality.tones().iter().map(|t| (self.root + t) % 12).collect()
    }

    pub fn contains(&self, pc: u8) -> bool {
        self.quality.tones().iter().any(|t| (self.root + t) % 12 == pc % 12)
    }

    /// Its symbol, spelled for the key ("F#m7", "Bb/D").
    pub fn name(&self, key: Option<Key>) -> String {
        let flats = key.is_some_and(|k| k.prefers_flats());
        let mut s = format!("{}{}", pc_name(self.root, flats), self.quality.suffix());
        if self.bass != self.root {
            s.push('/');
            s.push_str(pc_name(self.bass, flats));
        }
        s
    }
}

/// A key: its tonic (pitch class) and mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub tonic: u8,
    pub minor: bool,
}

impl Key {
    /// From a key signature (fifths, minor).
    pub fn from_signature(fifths: i32, minor: bool) -> Key {
        let major = (fifths * 7).rem_euclid(12) as u8;
        Key { tonic: if minor { (major + 9) % 12 } else { major }, minor }
    }

    /// Its scale (pitch classes from the tonic): major, or minor with the
    /// leading note raised (harmonic minor, as its dominants have it).
    pub fn scale(&self) -> [u8; 7] {
        let steps: [u8; 7] = if self.minor { [0, 2, 3, 5, 7, 8, 11] } else { [0, 2, 4, 5, 7, 9, 11] };
        steps.map(|s| (self.tonic + s) % 12)
    }

    /// Written with flats (F major, and the keys of the flat side).
    pub fn prefers_flats(&self) -> bool {
        let major = if self.minor { (self.tonic + 3) % 12 } else { self.tonic };
        matches!(major, 5 | 10 | 3 | 8 | 1)
    }

    pub fn name(&self) -> String {
        format!("{} {}", pc_name(self.tonic, self.prefers_flats()), if self.minor { "minor" } else { "major" })
    }
}

/// A pitch class's name, with sharps or flats.
pub fn pc_name(pc: u8, flats: bool) -> &'static str {
    const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    (if flats { FLATS } else { SHARPS })[(pc % 12) as usize]
}

/// The chord that best explains a weighting of the pitch classes (any
/// scale: they are normalised), with the lowest note's class if known;
/// `None` for silence, or a single pitch class (no chord yet). Its score
/// (higher is better, 1 at most) goes with it.
pub fn recognise(weights: &[f32; 12], bass: Option<u8>) -> Option<(Chord, f32)> {
    let total: f32 = weights.iter().sum();
    if total <= 1e-6 || weights.iter().filter(|w| **w > 0.02 * total).count() < 2 {
        return None;
    }
    let mut best: Option<(Chord, f32)> = None;
    for root in 0..12u8 {
        for q in Quality::ALL {
            let c = Chord::new(root, q);
            let score = fit(&c, weights, bass);
            if best.is_none_or(|b| score > b.1) {
                best = Some((c, score));
            }
        }
    }
    best.map(|(mut c, s)| {
        if let Some(b) = bass.filter(|b| c.contains(*b)) {
            c.bass = b;
        }
        (c, s)
    })
}

/// How well the chord explains the weighting: the share of the weight on
/// its tones, less the share off them, less a little for each of its tones
/// missing (the fifth least: it is often left out; a tone added to the
/// triad, a seventh or sixth or ninth, missing unless clearly there), less
/// its rarity; more if its root is in the bass.
pub fn fit(chord: &Chord, weights: &[f32; 12], bass: Option<u8>) -> f32 {
    let total: f32 = weights.iter().sum();
    if total <= 1e-6 {
        return f32::NEG_INFINITY;
    }
    let w = weights.map(|x| x / total);
    let tones = chord.quality.tones();
    let (mut inside, mut missing) = (0.0, 0.0);
    for (i, t) in tones.iter().enumerate() {
        let x = w[((chord.root + t) % 12) as usize];
        let (present, penalty) = match i {
            2 if tones[2] == 7 => (0.02, 0.04),
            0..=2 => (0.02, 0.12),
            _ => (0.12, 0.12),
        };
        if x < present {
            missing += penalty;
        }
        // An added tone only faintly there explains nothing (it is heard
        // as a passing note, outside the chord).
        if i < 3 || x >= present {
            inside += x;
        }
    }
    let mut s = inside - (1.0 - inside) - missing - chord.quality.rarity() + 0.03 * w[chord.root as usize];
    if bass == Some(chord.root) {
        s += 0.06;
    }
    s
}

/// The Krumhansl–Kessler profiles: how well each degree (from the tonic)
/// was heard to fit a major and a minor key.
const MAJOR_PROFILE: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

/// The keys ranked by how well the histogram correlates with each key's
/// profile (Pearson's r, -1..1), the best first.
pub fn keys(histogram: &[f32; 12]) -> Vec<(Key, f32)> {
    let mean = |x: &[f32; 12]| x.iter().sum::<f32>() / 12.0;
    let corr = |a: &[f32; 12], b: &[f32; 12]| {
        let (ma, mb) = (mean(a), mean(b));
        let (mut num, mut da, mut db) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            num += (a[i] - ma) * (b[i] - mb);
            da += (a[i] - ma).powi(2);
            db += (b[i] - mb).powi(2);
        }
        if da <= 1e-12 || db <= 1e-12 {
            0.0
        } else {
            num / (da * db).sqrt()
        }
    };
    let mut out = Vec::with_capacity(24);
    for tonic in 0..12u8 {
        for minor in [false, true] {
            let p = if minor { MINOR_PROFILE } else { MAJOR_PROFILE };
            let rotated: [f32; 12] = std::array::from_fn(|pc| p[(pc + 12 - tonic as usize) % 12]);
            out.push((Key { tonic, minor }, corr(histogram, &rotated)));
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

/// The chord's function in the key: a Roman numeral ("V7", "ii", "bVI",
/// "vii°7"), its case by the chord's third.
pub fn numeral(chord: &Chord, key: Key) -> String {
    const NUMERALS: [&str; 7] = ["I", "II", "III", "IV", "V", "VI", "VII"];
    // Degrees by the major scale; the minor key's own degrees spelled
    // plainly (its third, sixth and seventh read b3, b6, b7 against the
    // major: written as the minor key names them).
    let interval = (chord.root + 12 - key.tonic) % 12;
    let natural: [u8; 7] = if key.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    // Chromatic roots as usually spelled: bII, bIII, #IV, bVI, bVII in
    // major; bII in minor, its other altered degrees raised.
    let flat = if key.minor { interval == 1 } else { matches!(interval, 1 | 3 | 8 | 10) };
    let (degree, accidental) = match natural.iter().position(|&n| n == interval) {
        Some(d) => (d, ""),
        None if flat => (natural.iter().position(|&n| (n + 11) % 12 == interval).unwrap_or(0), "b"),
        None => (natural.iter().position(|&n| (n + 1) % 12 == interval).unwrap_or(0), "#"),
    };
    let mut s = String::from(accidental);
    let n = NUMERALS[degree];
    if chord.quality.minorish() {
        s.push_str(&n.to_lowercase());
    } else {
        s.push_str(n);
    }
    s.push_str(match chord.quality {
        Quality::Diminished => "°",
        Quality::Augmented => "+",
        Quality::Dominant7 | Quality::Minor7 => "7",
        Quality::Major7 => "maj7",
        Quality::HalfDiminished7 => "ø7",
        Quality::Diminished7 => "°7",
        Quality::Major6 | Quality::Minor6 => "6",
        Quality::MinorMajor7 => "(maj7)",
        Quality::Sus2 => "sus2",
        Quality::Sus4 => "sus4",
        Quality::Add9 => "add9",
        Quality::Major | Quality::Minor => "",
    });
    s
}

/// The scale to move in over the chord in the key: the key's scale, each
/// of the chord's tones put in place of the scale's tone a semitone from
/// it (a secondary dominant's raised note, a borrowed chord's lowered one),
/// sorted from the chord's root. Seven tones (or fewer where two merge).
pub fn chord_scale(chord: &Chord, key: Key) -> Vec<u8> {
    let mut scale: Vec<u8> = key.scale().to_vec();
    for pc in chord.pitch_classes() {
        if scale.contains(&pc) {
            continue;
        }
        if let Some(i) = scale.iter().position(|&s| (s + 1) % 12 == pc || (pc + 1) % 12 == s) {
            scale[i] = pc;
        } else {
            scale.push(pc);
        }
    }
    scale.sort_by_key(|&s| (s + 12 - chord.root) % 12);
    scale.dedup();
    scale
}

/// What is heard: the chord and the key, kept up to date as notes come
/// and go (times in seconds, from any origin that only moves forward).
#[derive(Clone, Debug)]
pub struct Listener {
    /// Held notes: key, weight (by velocity) and when pressed.
    held: Vec<(u8, f32, f64)>,
    /// Notes let go: key, weight and when.
    released: Vec<(u8, f32, f64)>,
    /// The pitch classes heard lately (fading), for the key.
    histogram: [f32; 12],
    last: f64,
    chord: Option<Chord>,
    key: Option<Key>,
    /// The key it starts from (the score's), until the playing says otherwise.
    prior: Option<Key>,
    /// How much has been played lately (note weights, fading with the
    /// key's memory): a key is named, or changed, only on enough of it.
    evidence: f32,
}

/// How quickly a note let go stops counting towards the chord, and the
/// key's memory (half-lives, seconds); how much clearer a new chord or key
/// must be than the one heard.
const RELEASE_HALF_LIFE: f64 = 0.35;
/// How long a struck note takes to count fully (seconds).
const ONSET: f64 = 0.2;
const KEY_HALF_LIFE: f64 = 8.0;
const CHORD_MARGIN: f32 = 0.08;
const KEY_MARGIN: f32 = 0.06;
/// The notes' worth (about) heard lately before a key is changed (half
/// that to name one at first).
const KEY_EVIDENCE: f32 = 6.0;

impl Default for Listener {
    fn default() -> Self {
        Listener::new(None)
    }
}

impl Listener {
    /// Listening from scratch, or expecting a key (the score's).
    pub fn new(prior: Option<Key>) -> Listener {
        let mut histogram = [0.0; 12];
        if let Some(k) = prior {
            // A faint start: the key's own profile, outweighed in a few bars.
            let p = if k.minor { MINOR_PROFILE } else { MAJOR_PROFILE };
            for (pc, h) in histogram.iter_mut().enumerate() {
                *h = 0.15 * p[(pc + 12 - k.tonic as usize) % 12];
            }
        }
        Listener { held: Vec::new(), released: Vec::new(), histogram, last: 0.0, chord: None, key: prior, prior, evidence: 0.0 }
    }

    /// A key pressed (velocity 1..127) at `now`.
    pub fn note_on(&mut self, key: u8, velocity: u8, now: f64) {
        self.age(now);
        let weight = 0.5 + 0.5 * velocity.min(127) as f32 / 127.0;
        self.held.retain(|h| h.0 != key);
        self.released.retain(|r| r.0 != key);
        self.held.push((key, weight, now));
        // The key hears every note, the bass a little more.
        let lowest = self.held.iter().map(|h| h.0).min() == Some(key);
        self.histogram[(key % 12) as usize] += weight * if lowest { 1.5 } else { 1.0 };
        self.evidence += weight;
        self.update();
    }

    /// A key let go at `now`.
    pub fn note_off(&mut self, key: u8, now: f64) {
        self.age(now);
        if let Some(i) = self.held.iter().position(|h| h.0 == key) {
            let (k, w, _) = self.held.remove(i);
            self.released.push((k, w, now));
        }
        self.update();
    }

    /// Time passing: let-go notes fade (call now and then, e.g. each frame).
    pub fn tick(&mut self, now: f64) {
        self.age(now);
        self.update();
    }

    /// Everything let go and forgotten (the key's start kept).
    pub fn reset(&mut self) {
        *self = Listener::new(self.prior);
    }

    /// Nothing heard yet.
    pub fn is_fresh(&self) -> bool {
        self.held.is_empty() && self.released.is_empty() && self.chord.is_none() && self.evidence == 0.0
    }

    pub fn chord(&self) -> Option<Chord> {
        self.chord
    }

    pub fn key(&self) -> Option<Key> {
        self.key
    }

    /// Notes held now.
    pub fn held(&self) -> impl Iterator<Item = u8> + '_ {
        self.held.iter().map(|h| h.0)
    }

    fn age(&mut self, now: f64) {
        let dt = (now - self.last).max(0.0);
        self.last = self.last.max(now);
        let k = 0.5f64.powf(dt / KEY_HALF_LIFE) as f32;
        for h in &mut self.histogram {
            *h *= k;
        }
        self.evidence *= k;
        self.released.retain(|r| now - r.2 < 6.0 * RELEASE_HALF_LIFE);
    }

    /// The weights the chord is heard from now, and the lowest note.
    fn weights(&self) -> ([f32; 12], Option<u8>) {
        let mut w = [0.0f32; 12];
        let mut lowest: Option<u8> = None;
        for &(k, x, on) in &self.held {
            // A note just struck counts fully after a moment (a passing
            // note weighs little; a chord struck together, alike).
            let settled = 0.3 + 0.7 * ((self.last - on) / ONSET).clamp(0.0, 1.0) as f32;
            w[(k % 12) as usize] += x * settled;
            lowest = Some(lowest.map_or(k, |l| l.min(k)));
        }
        // A full chord held stands by itself: notes let go count little
        // (a broken chord, little held, is heard from them).
        let mut classes: Vec<u8> = self.held.iter().map(|h| h.0 % 12).collect();
        classes.sort_unstable();
        classes.dedup();
        let full = classes.len() >= 3;
        for &(k, x, t) in &self.released {
            let fade = 0.5f64.powf((self.last - t) / RELEASE_HALF_LIFE) as f32 * if full { 0.25 } else { 1.0 };
            w[(k % 12) as usize] += x * fade;
            // A bass note let go a moment ago still stands under the chord.
            if !full && fade > 0.5 && self.held.iter().all(|h| h.0 > k) {
                lowest = Some(lowest.map_or(k, |l| l.min(k)));
            }
        }
        (w, lowest.map(|l| l % 12))
    }

    fn update(&mut self) {
        let (w, bass) = self.weights();
        if let Some((best, score)) = recognise(&w, bass) {
            // The chord heard holds until another is clearly better (a
            // passing note does not change it); its bass follows.
            // (On the same root, the clearer reading wins at once: the
            // margin keeps the root from flickering, not the quality.)
            let keep = self.chord.filter(|c| c.root != best.root && fit(c, &w, bass) + CHORD_MARGIN > score);
            self.chord = Some(match keep {
                Some(mut c) => {
                    if let Some(b) = bass.filter(|b| c.contains(*b)) {
                        c.bass = b;
                    }
                    c
                }
                None => best,
            });
        }
        // (Silence keeps the last chord: the accompaniment plays on it.)
        let ranked = keys(&self.histogram);
        if let Some(&(best, r)) = ranked.first() {
            let current = self.key.and_then(|k| ranked.iter().find(|x| x.0 == k)).map(|x| x.1);
            // A key named on a few notes; changed only on a phrase's worth
            // (one chord is no modulation).
            let enough = if self.key.is_some() { KEY_EVIDENCE } else { KEY_EVIDENCE / 2.0 };
            if current.is_none_or(|c| r > c + KEY_MARGIN) && self.evidence >= enough {
                self.key = Some(best);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(keys: &[u8]) -> Option<Chord> {
        let mut w = [0.0; 12];
        for k in keys {
            w[(k % 12) as usize] += 1.0;
        }
        recognise(&w, keys.iter().min().map(|k| k % 12)).map(|c| c.0)
    }

    #[test]
    fn chords_are_named_with_their_inversions() {
        let c = Key { tonic: 0, minor: false };
        let name = |keys: &[u8]| heard(keys).map(|ch| ch.name(Some(c))).unwrap_or_default();
        assert_eq!(name(&[60, 64, 67]), "C");
        assert_eq!(name(&[64, 67, 72]), "C/E");
        assert_eq!(name(&[57, 60, 64]), "Am");
        assert_eq!(name(&[55, 59, 62, 65]), "G7");
        assert_eq!(name(&[48, 64, 70]), "C7", "no fifth: still a seventh");
        assert_eq!(name(&[62, 65, 69, 72]), "Dm7");
        assert_eq!(name(&[60, 64, 67, 71]), "Cmaj7");
        assert_eq!(name(&[59, 62, 65, 69]), "Bø7");
        assert_eq!(name(&[60, 65, 67]), "Csus4");
        assert_eq!(name(&[60, 64, 67, 69]), "C6", "the bass decides C6 against Am7");
        assert_eq!(name(&[57, 60, 64, 67]), "Am7");
        assert_eq!(heard(&[60]), None, "one note: no chord yet");
        let f = Key { tonic: 5, minor: false };
        assert_eq!(heard(&[58, 62, 65]).unwrap().name(Some(f)), "Bb");
    }

    #[test]
    fn keys_are_found_from_what_is_played() {
        // A G major scale, then its tonic triad.
        let mut h = [0.0; 12];
        for k in [67, 69, 71, 72, 74, 76, 78, 79, 67, 71, 74] {
            h[k % 12] += 1.0;
        }
        assert_eq!(keys(&h)[0].0, Key { tonic: 7, minor: false });
        // A minor, with its raised leading note.
        let mut h = [0.0; 12];
        for k in [57, 59, 60, 62, 64, 65, 68, 69, 57, 60, 64, 64, 68] {
            h[k % 12] += 1.0;
        }
        assert_eq!(keys(&h)[0].0, Key { tonic: 9, minor: true });
        assert_eq!(Key::from_signature(-3, false), Key { tonic: 3, minor: false });
        assert_eq!(Key::from_signature(1, true), Key { tonic: 4, minor: true });
    }

    #[test]
    fn numerals_name_the_chords_function() {
        let c = Key { tonic: 0, minor: false };
        let a = Key { tonic: 9, minor: true };
        assert_eq!(numeral(&Chord::new(7, Quality::Dominant7), c), "V7");
        assert_eq!(numeral(&Chord::new(2, Quality::Minor), c), "ii");
        assert_eq!(numeral(&Chord::new(8, Quality::Major), c), "bVI");
        assert_eq!(numeral(&Chord::new(11, Quality::HalfDiminished7), c), "viiø7");
        assert_eq!(numeral(&Chord::new(4, Quality::Major), a), "V");
        assert_eq!(numeral(&Chord::new(5, Quality::Major), a), "VI");
        assert_eq!(numeral(&Chord::new(9, Quality::Minor), a), "i");
    }

    #[test]
    fn a_chords_scale_takes_its_tones_into_the_key() {
        let c = Key { tonic: 0, minor: false };
        // D7 in C: F becomes F#.
        assert_eq!(chord_scale(&Chord::new(2, Quality::Dominant7), c), [2, 4, 6, 7, 9, 11, 0]);
        // Fm in C (borrowed): A becomes Ab.
        assert!(chord_scale(&Chord::new(5, Quality::Minor), c).contains(&8));
        assert_eq!(chord_scale(&Chord::new(0, Quality::Major), c).len(), 7);
    }

    #[test]
    fn the_listener_hears_broken_chords_and_ignores_passing_notes() {
        let mut l = Listener::new(Some(Key { tonic: 0, minor: false }));
        // C E G broken, each let go before the next.
        for (i, k) in [48u8, 64, 67].iter().enumerate() {
            let t = i as f64 * 0.15;
            l.note_on(*k, 90, t);
            l.note_off(*k, t + 0.1);
        }
        assert_eq!(l.chord().map(|c| (c.root, c.quality)), Some((0, Quality::Major)));
        // A C chord held, a passing D: still C.
        let mut l = Listener::new(None);
        for k in [48u8, 64, 67] {
            l.note_on(k, 90, 1.0);
        }
        l.note_on(74, 60, 1.2);
        assert_eq!(l.chord().map(|c| (c.root, c.quality)), Some((0, Quality::Major)));
        // Then F A C: F.
        for k in [48u8, 64, 67, 74] {
            l.note_off(k, 2.0);
        }
        for k in [53u8, 69, 72] {
            l.note_on(k, 90, 2.0);
        }
        l.tick(3.0);
        assert_eq!(l.chord().map(|c| (c.root, c.quality)), Some((5, Quality::Major)));
        // Silence keeps it.
        for k in [53u8, 69, 72] {
            l.note_off(k, 3.5);
        }
        l.tick(10.0);
        assert_eq!(l.chord().map(|c| c.root), Some(5));
    }

    #[test]
    fn the_key_follows_a_modulation_but_not_one_chord() {
        let mut l = Listener::new(Some(Key { tonic: 0, minor: false }));
        let mut t = 0.0;
        let mut play = |l: &mut Listener, chord: &[u8]| {
            for &k in chord {
                l.note_on(k, 90, t);
            }
            t += 1.0;
            for &k in chord {
                l.note_off(k, t);
            }
        };
        // C: I IV V7 I, then one D7.
        for c in [[48, 64, 67, 72], [53, 65, 69, 72], [55, 59, 62, 65], [48, 64, 67, 72], [50, 62, 66, 72]] {
            play(&mut l, &c);
        }
        assert_eq!(l.key(), Some(Key { tonic: 0, minor: false }), "one D7 is no modulation");
        // One chord against the score's key: it stays.
        let mut d = Listener::new(Some(Key { tonic: 2, minor: false }));
        for k in [43u8, 59, 62, 65] {
            d.note_on(k, 90, 0.0);
        }
        assert_eq!(d.key(), Some(Key { tonic: 2, minor: false }));
        // G: I IV V7 I, twice.
        for _ in 0..3 {
            for c in [[55, 59, 62, 67], [48, 60, 64, 67], [50, 62, 66, 69], [55, 59, 62, 67]] {
                play(&mut l, &c);
            }
        }
        assert_eq!(l.key(), Some(Key { tonic: 7, minor: false }));
    }
}
