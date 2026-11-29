//! Accompaniment from the motif bank, following the harmony as it is
//! played (see [`crate::harmony`]).
//!
//! A motif is read against its own harmony: the chord its notes make (in
//! the key it was written in), each note then a tone of that chord (root,
//! third, fifth, seventh...) or so many steps of the chord's scale above
//! one, in an octave above the chord's root. Played over another chord,
//! each note becomes the same tone of the new chord, or the same steps of
//! the new chord's scale above it: an arpeggio stays an arpeggio, a scale
//! run stays a run, a bass line keeps its shape on the new root, and the
//! notes stay in the motif's register (the whole pattern moves to the
//! nearest placement of the new root, never more than a tritone). A tone
//! the new chord lacks (a seventh over a triad) becomes its root an octave
//! up. A bass part can put the chord's own bass note (an inversion's) in
//! place of its root.
//!
//! The [`Accompanist`] loops each part's pattern in time (quarters) and,
//! asked what is due up to a moment, realises each note on the chord heard
//! when it is due: a chord change is followed at the next note.

use crate::harmony::{chord_scale, recognise, Chord, Key, Quality};
use corinzia_model::motif::Motif;
use corinzia_score::score::art;

/// A note of a pattern, against the pattern's own chord.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// From the pattern's start, and how long it sounds (quarters).
    pub onset: f64,
    pub length: f64,
    pub velocity: f32,
    /// The chord tone it is (index into [`Quality::tones`]), the octave
    /// above the root's placement, the scale steps above the tone, and any
    /// semitones left over (a chromatic note).
    pub tone: usize,
    pub octave: i32,
    pub steps: u8,
    pub chroma: i8,
}

/// A motif made ready to follow any chord.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub notes: Vec<Shape>,
    /// Its length (quarters): it repeats after this.
    pub length: f64,
    /// The chord it was written over, and the key around it.
    pub chord: Chord,
    pub key: Key,
    /// Where the chord's root was placed (MIDI key, at or below the lowest
    /// note): the register the pattern keeps.
    pub root: i32,
}

/// The chord a set of notes (MIDI key, weight) makes, else the key's own
/// triad.
fn chord_of(notes: &[(i32, f32)], key: Key) -> Chord {
    let mut w = [0.0f32; 12];
    for &(k, x) in notes {
        w[k.rem_euclid(12) as usize] += x;
    }
    let bass = notes.iter().map(|n| n.0).min().map(|k| k.rem_euclid(12) as u8);
    recognise(&w, bass).map(|c| c.0).unwrap_or_else(|| Chord::new(key.tonic, if key.minor { Quality::Minor } else { Quality::Major }))
}

/// The tones a note is read against: the triad, and a seventh where the
/// chord has one (an added sixth or ninth is a step of the scale).
fn structural(chord: &Chord) -> Vec<i32> {
    let tones = chord.quality.tones();
    let n = match chord.quality {
        Quality::Dominant7 | Quality::Major7 | Quality::Minor7 | Quality::HalfDiminished7 | Quality::Diminished7 | Quality::MinorMajor7 => 4,
        _ => 3,
    };
    tones.iter().take(n).map(|&t| t as i32).collect()
}

/// The chord's scale as semitones above its root, ascending.
fn scale_above(chord: &Chord, key: Key) -> Vec<i32> {
    let mut s: Vec<i32> = chord_scale(chord, key).iter().map(|&pc| (pc as i32 - chord.root as i32).rem_euclid(12)).collect();
    s.sort_unstable();
    s.dedup();
    s
}

impl Pattern {
    /// A motif read against its own harmony. Tied notes are joined.
    pub fn from_motif(m: &Motif) -> Pattern {
        let key = Key::from_signature(m.fifths, m.minor);
        // Its notes (onset and length in quarters), ties joined.
        let q = |t: corinzia_model::motif::Time| t.0 as f64 * 4.0 / t.1.max(1) as f64;
        let mut notes: Vec<(f64, f64, i32, f32, u16)> = Vec::new();
        let mut tied: Vec<usize> = Vec::new();
        let mut sorted: Vec<_> = m.notes.iter().collect();
        sorted.sort_by(|a, b| q(a.start).total_cmp(&q(b.start)));
        for n in sorted {
            let key = n.pitch().midi_key();
            let (on, len) = (q(n.start), q(n.duration));
            if let Some(pos) = tied.iter().position(|&i| notes[i].2 == key && (notes[i].0 + notes[i].1 - on).abs() < 1e-6) {
                let i = tied.remove(pos);
                notes[i].1 += len;
                if n.tie {
                    tied.push(i);
                }
                continue;
            }
            let velocity = n.dynamic.map_or(0.6, |d| 0.25 + 0.1 * d.min(7) as f32);
            let velocity = if n.arts & (art::ACCENT | art::MARCATO) != 0 { (velocity + 0.15).min(1.0) } else { velocity };
            notes.push((on, len, key, velocity, n.arts));
            if n.tie {
                tied.push(notes.len() - 1);
            }
        }
        let weighted: Vec<(i32, f32)> = notes.iter().map(|n| (n.2, n.1.max(0.1) as f32)).collect();
        let chord = chord_of(&weighted, key);
        let lowest = notes.iter().map(|n| n.2).min().unwrap_or(60);
        // The root at or below the lowest note.
        let root = lowest - (lowest - chord.root as i32).rem_euclid(12);
        let tones = structural(&chord);
        let scale = scale_above(&chord, key);
        let shapes = notes
            .iter()
            .map(|&(onset, len, k, velocity, arts)| {
                let rel = k - root;
                let (octave, pc) = (rel.div_euclid(12), rel.rem_euclid(12));
                // The chord tone at or below it, then scale steps up to it.
                let (tone, base) = tones.iter().enumerate().filter(|(_, &t)| t % 12 <= pc).max_by_key(|(_, &t)| t % 12).map(|(i, &t)| (i, t % 12)).unwrap_or((0, 0));
                let above: Vec<i32> = scale.iter().copied().filter(|&s| s > base && s <= pc).collect();
                let last = above.last().copied().unwrap_or(base);
                let gate = if arts & (art::STACCATO | art::STACCATISSIMO) != 0 { 0.5 } else { 0.92 };
                Shape { onset, length: len * gate, velocity, tone, octave, steps: above.len() as u8, chroma: (pc - last) as i8 }
            })
            .collect();
        Pattern { notes: shapes, length: q(m.length).max(0.25), chord, key, root }
    }

    /// Where the new chord's root goes: the placement nearest the
    /// pattern's own (a tritone at most, down on a tie).
    fn root_for(&self, chord: &Chord) -> i32 {
        let up = (chord.root as i32 - self.root).rem_euclid(12);
        if up <= 6 {
            self.root + up - if up == 6 { 12 } else { 0 }
        } else {
            self.root + up - 12
        }
    }

    /// A note of the pattern over a chord in a key: its MIDI key. `bass`:
    /// the root's own notes at the lowest octave take the chord's bass.
    pub fn realise(&self, shape: &Shape, chord: &Chord, key: Key, bass: bool) -> i32 {
        let root = self.root_for(chord);
        let tones = structural(chord);
        // A tone the chord lacks: its root, an octave up.
        let mut base = match tones.get(shape.tone) {
            Some(&t) => t % 12,
            None => 12,
        };
        if bass && shape.tone == 0 && shape.octave == 0 && shape.steps == 0 && chord.bass != chord.root {
            // The inversion's bass, below the root (a bass line under it).
            base = (chord.bass as i32 - chord.root as i32).rem_euclid(12) - 12;
        }
        let scale = scale_above(chord, key);
        let mut pitch = base;
        for _ in 0..shape.steps {
            let pc = pitch.rem_euclid(12);
            let next = scale.iter().copied().find(|&s| s > pc).map(|s| s - pc).unwrap_or(12 - pc + scale.first().copied().unwrap_or(0));
            pitch += next;
        }
        root + 12 * shape.octave + pitch + shape.chroma as i32
    }
}

/// A part of the accompaniment: a pattern, played on something (`T`: a
/// track), shifted by octaves, perhaps as a bass.
#[derive(Clone, Debug)]
pub struct Part<T> {
    pub pattern: Pattern,
    pub on: T,
    /// Semitones up (octaves, usually).
    pub shift: i32,
    /// The chord's own bass note (an inversion's) in place of its root.
    pub bass: bool,
    /// How loud against the pattern's own (0..2).
    pub level: f32,
}

/// A note due: its part, when (quarters from the start), for how long, the
/// key and velocity (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Due {
    pub part: usize,
    pub at: f64,
    pub length: f64,
    pub key: u8,
    pub velocity: f32,
}

/// Plays the parts round and round, over the chords as they come.
#[derive(Clone, Debug)]
pub struct Accompanist<T> {
    pub parts: Vec<Part<T>>,
    /// What has been handed out: notes before this (quarters) are done.
    done: f64,
}

impl<T> Accompanist<T> {
    pub fn new(parts: Vec<Part<T>>) -> Self {
        Accompanist { parts, done: 0.0 }
    }

    /// From the start again.
    pub fn restart(&mut self) {
        self.done = 0.0;
    }

    /// Carry on from a moment (quarters): nothing before it is due.
    pub fn skip_to(&mut self, at: f64) {
        self.done = at.max(0.0);
    }

    /// The notes starting in [done, upto) (quarters from the start), each
    /// realised over `chord` in `key`; none without a chord yet.
    pub fn due(&mut self, upto: f64, chord: Option<Chord>, key: Key) -> Vec<Due> {
        let from = self.done;
        if upto <= from {
            return Vec::new();
        }
        self.done = upto;
        let Some(chord) = chord else { return Vec::new() };
        let mut out = Vec::new();
        for (pi, part) in self.parts.iter().enumerate() {
            let p = &part.pattern;
            if p.notes.is_empty() {
                continue;
            }
            let first_loop = (from / p.length).floor() as i64;
            let last_loop = (upto / p.length).ceil() as i64;
            for l in first_loop..=last_loop {
                let start = l as f64 * p.length;
                for s in &p.notes {
                    let at = start + s.onset;
                    if at < from - 1e-9 || at >= upto - 1e-9 {
                        continue;
                    }
                    let k = p.realise(s, &chord, key, part.bass) + part.shift;
                    out.push(Due { part: pi, at, length: s.length, key: k.clamp(0, 127) as u8, velocity: (s.velocity * part.level).clamp(0.05, 1.0) });
                }
            }
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corinzia_model::motif::MotifNote;

    /// A motif in C major of quarter notes (MIDI keys).
    fn motif(keys: &[i32]) -> Motif {
        let notes = keys
            .iter()
            .enumerate()
            .map(|(i, &k)| {
                const SPELL: [(i8, i8); 12] = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (3, 1), (4, 0), (4, 1), (5, 0), (5, 1), (6, 0)];
                let (step, alter) = SPELL[k.rem_euclid(12) as usize];
                MotifNote { start: (i as i64, 4), duration: (1, 4), step, alter, octave: (k.div_euclid(12) - 1) as i8, voice: 1, arts: 0, tie: false, dynamic: None }
            })
            .collect();
        Motif { id: 1, name: "m".into(), notes, length: (keys.len() as i64, 4), meter: (4, 4), fifths: 0, minor: false, bpm: 100.0, source: None, roles: vec![], tags: vec![], comment: String::new() }
    }

    fn over(p: &Pattern, root: u8, q: Quality, key: Key) -> Vec<i32> {
        p.notes.iter().map(|s| p.realise(s, &Chord::new(root, q), key, false)).collect()
    }

    const C: Key = Key { tonic: 0, minor: false };

    #[test]
    fn an_arpeggio_follows_the_chord_in_its_register() {
        let p = Pattern::from_motif(&motif(&[48, 52, 55, 60, 55, 52]));
        assert_eq!(p.chord, Chord::new(0, Quality::Major));
        assert_eq!(over(&p, 0, Quality::Major, C), [48, 52, 55, 60, 55, 52], "as written");
        assert_eq!(over(&p, 5, Quality::Major, C), [53, 57, 60, 65, 60, 57], "F: up a fourth");
        assert_eq!(over(&p, 7, Quality::Dominant7, C), [43, 47, 50, 55, 50, 47], "G: down a fourth (the nearer)");
        assert_eq!(over(&p, 9, Quality::Minor, C), [45, 48, 52, 57, 52, 48], "Am");
    }

    #[test]
    fn steps_move_in_the_new_chords_scale_and_missing_tones_take_the_root() {
        // C D E F G: steps above the root and third.
        let p = Pattern::from_motif(&motif(&[60, 62, 64, 65, 67]));
        assert_eq!(over(&p, 0, Quality::Major, C), [60, 62, 64, 65, 67]);
        // Over D7 in C (scale D E F# G A B C): D E F# G A.
        assert_eq!(over(&p, 2, Quality::Dominant7, C), [62, 64, 66, 67, 69]);
        // A seventh over a triad: the root an octave up.
        let p = Pattern::from_motif(&motif(&[55, 59, 62, 65]));
        assert_eq!(p.chord, Chord::new(7, Quality::Dominant7));
        assert_eq!(over(&p, 0, Quality::Major, C), [60, 64, 67, 72], "C nearest G3 is C4");
    }

    #[test]
    fn a_bass_takes_the_inversions_bass() {
        let p = Pattern::from_motif(&motif(&[36, 43, 48, 43]));
        let c_over_e = Chord { root: 0, quality: Quality::Major, bass: 4 };
        let notes: Vec<i32> = p.notes.iter().map(|s| p.realise(s, &c_over_e, C, true)).collect();
        assert_eq!(notes, [28, 43, 48, 43], "E under the C chord");
    }

    #[test]
    fn the_accompanist_loops_and_follows_chord_changes() {
        let p = Pattern::from_motif(&motif(&[48, 52, 55, 52]));
        let mut a = Accompanist::new(vec![Part { pattern: p, on: (), shift: 0, bass: false, level: 1.0 }]);
        assert!(a.due(1.0, None, C).is_empty(), "silent until a chord");
        let c = Chord::new(0, Quality::Major);
        let first = a.due(4.0, Some(c), C);
        assert_eq!(first.iter().map(|d| (d.at, d.key)).collect::<Vec<_>>(), [(1.0, 52), (2.0, 55), (3.0, 52)]);
        let f = Chord::new(5, Quality::Major);
        let next = a.due(6.0, Some(f), C);
        assert_eq!(next.iter().map(|d| (d.at, d.key)).collect::<Vec<_>>(), [(4.0, 53), (5.0, 57)], "round again, on F");
    }
}
