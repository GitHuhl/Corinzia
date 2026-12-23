//! Systems kept across engravings, so that an edit engraves again only the
//! systems whose music it changed.
//!
//! A system's engraving is a function of what it is given: the score, the
//! options, its bars' prepared measures and notes, and the width and staff
//! distances it is set to. Each system is filed under a fingerprint of all
//! of that which can reach it: everything in the score that is not a voice's
//! notes (small, and hashed whole), the layout of every voice's events
//! (their times and span marks, so that beams, hairpins and lines starting
//! far away are seen), and, bar by bar, the events and prepared notes of its
//! bars and of the bar on either side (ties, slurs and lyric extenders cross
//! the barline). An edit to a note changes only the bars it is in, so every
//! system not touching them is taken as it was.

use super::*;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher};
use std::sync::{Arc, Mutex};

/// A hasher written to with `{:?}`, so anything with `Debug` hashes
/// without being formatted into a string first.
struct Fp(DefaultHasher);

impl std::fmt::Write for Fp {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

impl Fp {
    fn new() -> Self {
        Fp(DefaultHasher::new())
    }
    fn add(&mut self, v: &impl std::fmt::Debug) -> &mut Self {
        let _ = write!(self, "{v:?}\u{1f}");
        self
    }
    fn finish(&self) -> u64 {
        self.0.finish()
    }
}

/// The fingerprints of one engraving's inputs.
pub(super) struct Prints {
    /// Everything but the notes of the voices, and the options and width.
    global: u64,
    /// Each bar's events and prepared notes.
    bars: Vec<u64>,
}

impl Prints {
    pub(super) fn new(score: &Score, opt: &Options, ms: &[Measure], notes: &[Note], width: f32) -> Self {
        let mut g = Fp::new();
        g.add(opt).add(&width.to_bits()).add(&score.length);
        g.add(&(&score.title, &score.work_title, &score.composer, &score.instrument, &score.subtitle));
        g.add(&(&score.lyricist, &score.arranger, &score.copyright, &score.breaks));
        g.add(&(&score.tempo, &score.meter, &score.keys, &score.barlines, &score.endings, &score.marks));
        g.add(&(&score.navigation, &score.slurs, &score.frames, &score.annotations));
        for p in &score.parts {
            g.add(&(&p.name, &p.abbr, &p.clef, &p.clefs, &p.texts, &p.chords, p.brace, p.key_shift, &p.key_shifts, p.group));
            g.add(&(&p.lines, &p.head_shapes, &p.cross, &p.tab, &p.drums, &p.instruments, p.transposition, p.audio));
            g.add(&(p.scale.to_bits(), p.ossia, p.division, &p.divisi, p.voices.len()));
            for v in &p.voices {
                g.add(&(v.index, &v.tuplets, v.events.len()));
                for e in &v.events {
                    g.add(&(e.id, e.start, e.dur, e.spans, e.pitches.is_empty()));
                }
            }
        }
        let n = ms.len();
        let mut bars: Vec<Fp> = ms.iter().map(|m| {
            let mut f = Fp::new();
            f.add(m);
            f
        }).collect();
        // Events go in every bar they sound in.
        let bar_of = |t: Frac| ms.partition_point(|m| m.start <= t).saturating_sub(1);
        for (pi, p) in score.parts.iter().enumerate() {
            for (vi, v) in p.voices.iter().enumerate() {
                for e in &v.events {
                    let (a, b) = (bar_of(e.start), bar_of(e.start + e.dur).max(bar_of(e.start)));
                    for f in &mut bars[a.min(n - 1)..=b.min(n - 1)] {
                        f.add(&(pi, vi)).add(e);
                    }
                }
            }
        }
        for nt in notes {
            if let Some(f) = bars.get_mut(nt.measure) {
                f.add(nt);
            }
        }
        Prints { global: g.finish(), bars: bars.iter().map(Fp::finish).collect() }
    }

    /// The fingerprint of the system of bars [a, b) with its staves the
    /// given distances apart (empty: as they come).
    pub(super) fn system(&self, a: usize, b: usize, gaps: &[f32]) -> u64 {
        let mut f = Fp::new();
        f.add(&(self.global, a, b, gaps.iter().map(|g| g.to_bits()).collect::<Vec<_>>()));
        for h in &self.bars[a.saturating_sub(1)..(b + 1).min(self.bars.len())] {
            f.add(h);
        }
        f.finish()
    }
}

/// How many engravings a system is kept through unused.
const KEEP: u64 = 4;
/// The most systems kept.
const MOST: usize = 4096;

struct Store {
    generation: u64,
    systems: HashMap<u64, (u64, Arc<Engraved>)>,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// Whether engravings reuse systems (off: every system is engraved, as a
/// check on the reuse).
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turns the keeping of systems across engravings on or off (on by
/// default), and forgets the systems kept.
pub fn set_reuse(on: bool) {
    ON.store(on, std::sync::atomic::Ordering::Relaxed);
    *STORE.lock().unwrap() = None;
}

fn on() -> bool {
    // (The engraving debugger traces each system it engraves.)
    ON.load(std::sync::atomic::Ordering::Relaxed) && !crate::trace::on()
}

/// Starts an engraving: systems unused for a while are let go.
pub(super) fn begin() {
    if !on() {
        return;
    }
    let mut st = STORE.lock().unwrap();
    let st = st.get_or_insert_with(|| Store { generation: 0, systems: HashMap::new() });
    st.generation += 1;
    let g = st.generation;
    st.systems.retain(|_, (used, _)| *used + KEEP > g);
    if st.systems.len() > MOST {
        let mut ages: Vec<u64> = st.systems.values().map(|(u, _)| *u).collect();
        ages.sort_unstable();
        let cut = ages[ages.len() - MOST];
        st.systems.retain(|_, (u, _)| *u > cut);
    }
}

/// A system engraved before with the same fingerprint.
pub(super) fn get(key: u64) -> Option<Arc<Engraved>> {
    if !on() {
        return None;
    }
    let mut st = STORE.lock().unwrap();
    let st = st.as_mut()?;
    let g = st.generation;
    st.systems.get_mut(&key).map(|(used, e)| {
        *used = g;
        e.clone()
    })
}

/// Keeps a system engraved now.
pub(super) fn put(key: u64, e: Arc<Engraved>) {
    if !on() {
        return;
    }
    let mut st = STORE.lock().unwrap();
    if let Some(st) = st.as_mut() {
        let g = st.generation;
        st.systems.insert(key, (g, e));
    }
}
