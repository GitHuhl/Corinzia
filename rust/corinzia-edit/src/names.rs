//! Names and small lookups shared by the editor and the app: pitch and
//! interval names, spelling a MIDI key, dynamics typed as text, and the
//! clef and key in force at a position.

use corinzia_model::*;
use crate::key_alter;
use corinzia_score::Frac;

/// A MIDI key spelled in a key: the scale's own note where the key has
/// one, else a sharp in sharp keys (and C major), a flat in flat keys.
pub fn spell_key(key: i32, fifths: i32) -> Pitch {
    const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let pc = key.rem_euclid(12);
    let octave = key.div_euclid(12) - 1;
    let pitch = |step: i32, alter: i32| {
        // B# and Cb cross the octave line.
        let o = octave + if SEMIS[step as usize] + alter >= 12 { -1 } else if SEMIS[step as usize] + alter < 0 { 1 } else { 0 };
        Pitch { step: step as i8, alter: alter as i8, octave: o as i8 }
    };
    for step in 0..7 {
        let alter = key_alter(fifths, step);
        if (SEMIS[step as usize] + alter).rem_euclid(12) == pc {
            return pitch(step, alter);
        }
    }
    // Outside the scale: the key's own accidental, else natural, else the other.
    let first = if fifths < 0 { -1 } else { 1 };
    for alter in [first, 0, -first] {
        if let Some(step) = (0..7).find(|&s| (SEMIS[s as usize] + alter).rem_euclid(12) == pc) {
            return pitch(step, alter);
        }
    }
    pitch(0, 0)
}

/// The key signature (fifths) in force at a position.
pub fn key_fifths_at(m: &Movement, pos: Frac) -> i32 {
    m.keys.iter().rfind(|k| k.at <= pos).map(|k| k.fifths).unwrap_or(0)
}

/// "up a major 2nd", "down a perfect 5th".
pub fn interval_name(i: Interval) -> String {
    let (dir, i) = if i.semitones < 0 || (i.semitones == 0 && i.steps < 0) { ("down", i.inverse()) } else { ("up", i) };
    const BASE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let class = i.steps.rem_euclid(7);
    let diff = i.semitones - BASE[class as usize] - 12 * i.steps.div_euclid(7);
    let perfect = matches!(class, 0 | 3 | 4);
    let quality = match (perfect, diff) {
        (true, 0) => "perfect",
        (false, 0) => "major",
        (false, -1) => "minor",
        (_, d) if d > 0 => "augmented",
        _ => "diminished",
    };
    let n = i.steps + 1;
    let suffix = match (n % 10, n % 100) {
        (1, x) if x != 11 => "st",
        (2, x) if x != 12 => "nd",
        (3, x) if x != 13 => "rd",
        _ => "th",
    };
    let article = if quality.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    match (quality, n) {
        ("perfect", 8) => format!("{dir} an octave"),
        _ => format!("{dir} {article} {quality} {n}{suffix}"),
    }
}

/// A dynamic typed into its popover: `None` (empty) clears.
pub fn parse_dynamic(text: &str) -> Result<Option<u8>, String> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Ok(None);
    }
    dynamic_index(&t).map(Some).ok_or_else(|| format!("Dynamic not understood: {}", DYNAMICS.join(" ")))
}

/// A dynamic shape typed into the dynamics popover, its `<` and `>`
/// read as the hairpins they look like: "p<f" (p, a crescendo, f), "<>" (a
/// swell), "f>p", "<", ">", "mp<", "<ff", "p<>p". `None` without a `<` or
/// `>`; an error for a dynamic not understood.
pub fn parse_dynamic_shape(text: &str) -> Option<Result<DynamicShape, String>> {
    let t = text.trim().to_lowercase();
    if !t.contains(['<', '>']) {
        return None;
    }
    let first = t.find(['<', '>']).unwrap();
    let last = t.rfind(['<', '>']).unwrap();
    let (start, pins, end) = (t[..first].trim(), &t[first..=last], t[last + 1..].trim());
    let mark = |s: &str| -> Result<Option<u8>, String> {
        if s.is_empty() {
            return Ok(None);
        }
        corinzia_model::dynamic_index(s).map(Some).ok_or_else(|| format!("Dynamic not understood: {s}"))
    };
    let hairpins: Vec<bool> = pins.chars().filter(|c| !c.is_whitespace()).map(|c| c == '<').collect();
    if pins.chars().any(|c| !matches!(c, '<' | '>' | ' ')) || hairpins.is_empty() || hairpins.len() > 2 {
        return Some(Err("Try p<f, f>p, <, >, <> or p<>p".into()));
    }
    Some((|| Ok(DynamicShape { start: mark(start)?, hairpins: hairpins.clone(), end: mark(end)? }))())
}

/// A dynamic shape: a dynamic to start, one or two hairpins (true: a
/// crescendo) one after the other, a dynamic to end.
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicShape {
    pub start: Option<u8>,
    pub hairpins: Vec<bool>,
    pub end: Option<u8>,
}

/// "C♯4", "B♭3".
pub fn pitch_name(p: Pitch) -> String {
    const NAMES: [&str; 7] = ["C", "D", "E", "F", "G", "A", "B"];
    let acc = match p.alter {
        -2 => "𝄫",
        -1 => "♭",
        1 => "♯",
        2 => "𝄪",
        _ => "",
    };
    format!("{}{}{}", NAMES[p.step.clamp(0, 6) as usize], acc, p.octave)
}

/// The diatonic number (C4 = 28) of a staff's top line for a clef.
pub fn top_line(clef: &str) -> i32 {
    // Two lines (four steps) above the middle one: F5 for treble.
    corinzia_score::score::clef::middle(clef) + 4
}

/// The clef in force on a staff at a position: the last clef change, else
/// the instrument's own clef.
pub fn clef_at(project: &Project, m: &Movement, lane: usize, at: Frac) -> String {
    let l = &m.lanes[lane];
    if let Some(c) = l.clefs.iter().rfind(|c| c.at <= at) {
        return c.clef.clone();
    }
    l.instrument_at(at).and_then(|i| project.instrument(i)).map(|i| i.clef.clone()).unwrap_or_else(|| "treble".into())
}
