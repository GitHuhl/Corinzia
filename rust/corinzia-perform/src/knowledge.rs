//! What Corinzia Ensemble knows about how each instrument is played: a
//! store of performance facts, by instrument kind, that the performance
//! and the physical models read instead of constants of their own. Each
//! fact carries the source it comes from (see [`SOURCES`]), so a value
//! can be traced, checked and refined as better measurements turn up.
//!
//! The store is static data: [`entry`] finds a kind's entry once, when
//! a piece is prepared ([`crate::Style::of`]), and playback only follows
//! the reference it got, so lookups cost nothing in realtime.
//!
//! Strumming is its first subject; other instruments' playing knowledge
//! (bowing, tonguing, articulation profiles...) is meant to move in here.

/// Where a fact comes from: a key into [`SOURCES`], and how directly it
/// does (measured there, or an estimate read from it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cite {
    pub source: &'static str,
    pub measured: bool,
}

/// A value and where it comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fact<T> {
    pub value: T,
    pub cite: Cite,
}

const fn measured<T>(value: T, source: &'static str) -> Fact<T> {
    Fact { value, cite: Cite { source, measured: true } }
}

const fn estimate<T>(value: T, source: &'static str) -> Fact<T> {
    Fact { value, cite: Cite { source, measured: false } }
}

/// The works the facts cite: (key, reference).
pub const SOURCES: &[(&str, &str)] = &[
    (
        "erkut-2000",
        "C. Erkut, V. Välimäki, M. Karjalainen, M. Laurson: Extraction of physical and expressive parameters for model-based sound synthesis of the classical guitar. AES 108th Convention, 2000.",
    ),
    (
        "laurson-2001",
        "M. Laurson, C. Erkut, V. Välimäki, M. Kuuskankare: Methods for modeling realistic playing in acoustic guitar synthesis. Computer Music Journal 25(3), 2001, pp. 38-49.",
    ),
    (
        "camara-2024",
        "G. S. Câmara, A. Danielsen et al. (RITMO, University of Oslo): Sound-producing actions in guitar performance of groove-based microrhythm. 2024.",
    ),
    (
        "ismir-2022",
        "A multimodal approach to acoustic guitar strumming action transcription. ISMIR 2022, late-breaking demo.",
    ),
    (
        "pedagogy",
        "Standard strumming pedagogy: the strumming hand keeps a steady down-up motion on the subdivision, down on the beat, missing the strings where the rhythm rests.",
    ),
];

/// The reference for a source key.
pub fn source(key: &str) -> Option<&'static str> {
    SOURCES.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
}

/// An instrument kind's playing knowledge.
#[derive(Debug, PartialEq)]
pub struct Entry {
    /// The catalog kind ids it is for.
    pub kinds: &'static [&'static str],
    /// How it strums a chord (`None`: it doesn't).
    pub strum: Option<Strum>,
}

/// How a chord is strummed: the pick sweeping the strings in turn.
#[derive(Debug, PartialEq)]
pub struct Strum {
    /// The sweep across six strings at a moderate dynamic and tempo
    /// (seconds, first string to last); fewer strings take their share.
    pub sweep: Fact<f64>,
    /// The sweep's time at the loudest against the softest: a harder
    /// stroke moves the hand faster (sweep × lerp(soft, loud, velocity)).
    pub sweep_by_velocity: Fact<(f64, f64)>,
    /// The longest share of the stroke's grid unit the sweep may take, so
    /// fast strumming sweeps faster.
    pub sweep_share: Fact<f64>,
    /// How the pick's speed changes over the sweep: the onset of string
    /// i of n is at `(i / (n - 1)) ^ curve` of the sweep (below 1, it
    /// slows; above, it speeds up).
    pub curve: Fact<f64>,
    /// Where within the sweep the beat falls (0: the first string, 1:
    /// the last): the stroke's perceived onset, not its first string.
    pub anchor: Fact<f64>,
    /// The grid the hand swings on, as a share of a quarter: down on its
    /// even steps, up on the odd ones.
    pub grid_q: Fact<f64>,
    /// The loudness across the strings struck in a downstroke, from the
    /// first string hit (the lowest) to the last: gains at the ends,
    /// interpolated between.
    pub down_gain: Fact<(f64, f64)>,
    /// An upstroke's: from its first string (the highest) to its last.
    pub up_gain: Fact<(f64, f64)>,
    /// An upstroke's level against a downstroke's.
    pub up_level: Fact<f64>,
    /// How many of the chord's strings an upstroke reaches, from the top
    /// (the rest it misses or barely brushes, at `up_missed_gain`).
    pub up_reach: Fact<usize>,
    pub up_missed_gain: Fact<f64>,
}

const GUITAR_STRUM: Strum = Strum {
    sweep: estimate(0.030, "erkut-2000"),
    sweep_by_velocity: estimate((1.5, 0.6), "camara-2024"),
    sweep_share: estimate(0.4, "pedagogy"),
    curve: estimate(0.9, "laurson-2001"),
    anchor: estimate(0.4, "camara-2024"),
    grid_q: measured(0.5, "pedagogy"),
    down_gain: estimate((1.0, 0.8), "laurson-2001"),
    up_gain: estimate((1.0, 0.75), "laurson-2001"),
    up_level: estimate(0.8, "ismir-2022"),
    up_reach: estimate(4, "pedagogy"),
    up_missed_gain: estimate(0.35, "pedagogy"),
};

/// The store: each kind's entry.
pub const ENTRIES: &[Entry] = &[Entry { kinds: &["guitar", "electric-guitar", "guitar-tab"], strum: Some(GUITAR_STRUM) }];

/// A kind's entry, by its catalog id.
pub fn entry(kind_id: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.kinds.contains(&kind_id))
}

/// A stroke's direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Down,
    Up,
}

/// One string of a stroke: when it sounds against the beat (seconds,
/// − ahead) and its loudness against the chord's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub offset_sec: f64,
    pub gain: f32,
}

impl Strum {
    /// The direction of a stroke at `on_q` (quarters): the hand's swing on
    /// the grid, unless the score marks one.
    pub fn direction(&self, on_q: f64, marked: Option<Stroke>) -> Stroke {
        if let Some(s) = marked {
            return s;
        }
        let step = (on_q / self.grid_q.value + 1e-6).floor() as i64;
        if step.rem_euclid(2) == 0 {
            Stroke::Down
        } else {
            Stroke::Up
        }
    }

    /// Each string of a stroke over `n` strings in string order (lowest
    /// first), at `velocity` (0..1), with `unit_sec` the grid step's
    /// length: per string, in the same order.
    pub fn strike(&self, n: usize, stroke: Stroke, velocity: f32, unit_sec: f64, out: &mut Vec<Struck>) {
        out.clear();
        if n == 0 {
            return;
        }
        if n == 1 {
            out.push(Struck { offset_sec: 0.0, gain: 1.0 });
            return;
        }
        let (soft, loud) = self.sweep_by_velocity.value;
        let v = velocity.clamp(0.0, 1.0) as f64;
        let sweep = (self.sweep.value * (n - 1) as f64 / 5.0 * (soft + (loud - soft) * v)).min(self.sweep_share.value * unit_sec);
        let (g0, g1) = match stroke {
            Stroke::Down => self.down_gain.value,
            Stroke::Up => self.up_gain.value,
        };
        let level = if stroke == Stroke::Up { self.up_level.value } else { 1.0 };
        for i in 0..n {
            // The order the pick meets them in: up from the lowest, down
            // from the highest.
            let k = match stroke {
                Stroke::Down => i,
                Stroke::Up => n - 1 - i,
            };
            let x = k as f64 / (n - 1) as f64;
            let mut gain = (g0 + (g1 - g0) * x) * level;
            if stroke == Stroke::Up && k >= self.up_reach.value {
                gain *= self.up_missed_gain.value;
            }
            out.push(Struck { offset_sec: sweep * (x.powf(self.curve.value) - self.anchor.value), gain: gain as f32 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strum() -> &'static Strum {
        entry("electric-guitar").and_then(|e| e.strum.as_ref()).unwrap()
    }

    #[test]
    fn every_fact_cites_a_known_source() {
        let s = strum();
        for c in [s.sweep.cite, s.sweep_by_velocity.cite, s.sweep_share.cite, s.curve.cite, s.anchor.cite, s.grid_q.cite, s.down_gain.cite, s.up_gain.cite, s.up_level.cite, s.up_reach.cite, s.up_missed_gain.cite] {
            assert!(source(c.source).is_some(), "{}", c.source);
        }
    }

    #[test]
    fn the_hand_swings_down_on_the_beat_and_up_between() {
        let s = strum();
        assert_eq!(s.direction(0.0, None), Stroke::Down);
        assert_eq!(s.direction(0.5, None), Stroke::Up);
        assert_eq!(s.direction(1.0, None), Stroke::Down);
        assert_eq!(s.direction(0.5, Some(Stroke::Down)), Stroke::Down);
    }

    #[test]
    fn a_downstroke_sweeps_up_from_the_lowest_and_an_upstroke_down() {
        let s = strum();
        let mut out = Vec::new();
        s.strike(6, Stroke::Down, 0.6, 0.25, &mut out);
        assert!(out.windows(2).all(|w| w[0].offset_sec < w[1].offset_sec));
        assert!(out[0].offset_sec < 0.0 && out[5].offset_sec > 0.0, "the beat falls inside the sweep");
        s.strike(6, Stroke::Up, 0.6, 0.25, &mut out);
        assert!(out.windows(2).all(|w| w[0].offset_sec > w[1].offset_sec));
        assert!(out[0].gain < out[5].gain, "an upstroke barely reaches the low strings");
    }

    #[test]
    fn louder_and_faster_strokes_sweep_quicker() {
        let s = strum();
        let span = |v, unit| {
            let mut out = Vec::new();
            s.strike(6, Stroke::Down, v, unit, &mut out);
            out[5].offset_sec - out[0].offset_sec
        };
        assert!(span(1.0, 0.25) < span(0.2, 0.25));
        assert!(span(0.6, 0.05) < span(0.6, 0.25));
    }
}
