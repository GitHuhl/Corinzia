//! Fretted instruments' tunings and where their notes are played: the data
//! tablature and playback share (see [`corinzia_score::tab`]).

use crate::{Event, Instrument};
pub use corinzia_score::tab::{Placed, MAX_FRET};

/// Named tunings: (names, open strings lowest first).
pub const PRESETS: &[(&[&str], &[u8])] = &[
    (&["guitar", "standard", "e standard"], &[40, 45, 50, 55, 59, 64]),
    (&["drop d"], &[38, 45, 50, 55, 59, 64]),
    (&["d standard"], &[38, 43, 48, 53, 57, 62]),
    (&["eb standard", "e flat standard", "half step down"], &[39, 44, 49, 54, 58, 63]),
    (&["dadgad"], &[38, 45, 50, 55, 57, 62]),
    (&["open d"], &[38, 45, 50, 54, 57, 62]),
    (&["open g"], &[38, 43, 50, 55, 59, 62]),
    (&["open e"], &[40, 47, 52, 56, 59, 64]),
    (&["7-string", "seven string"], &[35, 40, 45, 50, 55, 59, 64]),
    (&["bass", "bass standard", "4-string bass"], &[28, 33, 38, 43]),
    (&["bass drop d", "drop d bass"], &[26, 33, 38, 43]),
    (&["5-string bass", "bass 5", "five string bass"], &[23, 28, 33, 38, 43]),
    (&["5-string bass high c", "bass 5 high c"], &[28, 33, 38, 43, 48]),
    (&["6-string bass", "bass 6", "six string bass"], &[23, 28, 33, 38, 43, 48]),
];

/// A tuning from a preset name ("drop d", "5-string bass") or its open
/// strings lowest first, as note names ("B0 E1 A1 D2 G2", "D2 A2 D3 F#3
/// A3 D4") or MIDI keys. One to ten strings.
pub fn parse(text: &str) -> Option<Vec<u8>> {
    let t = text.trim().to_lowercase();
    if let Some((_, k)) = PRESETS.iter().find(|(names, _)| names.contains(&t.as_str())) {
        return Some(k.to_vec());
    }
    let keys: Option<Vec<u8>> = t.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(note_key).collect();
    keys.filter(|k| (1..=10).contains(&k.len()))
}

/// "e2", "f#3", "bb1", "40": a MIDI key.
fn note_key(w: &str) -> Option<u8> {
    if let Ok(k) = w.parse::<u8>() {
        return (k < 128).then_some(k);
    }
    let mut c = w.chars();
    let step = "cdefgab".find(c.next()?)?;
    let rest: String = c.collect();
    let (alter, oct) = if let Some(r) = rest.strip_prefix('#') { (1, r) } else if let Some(r) = rest.strip_prefix('b').filter(|r| !r.is_empty()) { (-1, r) } else { (0, rest.as_str()) };
    let octave: i32 = oct.parse().ok()?;
    const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let k = (octave + 1) * 12 + SEMIS[step] + alter;
    (0..128).contains(&k).then_some(k as u8)
}

/// A tuning written as note names, lowest first ("E1 A1 D2 G2").
pub fn describe(tuning: &[u8]) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    tuning.iter().map(|&k| format!("{}{}", NAMES[k as usize % 12], k as i32 / 12 - 1)).collect::<Vec<_>>().join(" ")
}

impl Instrument {
    /// Where each head of `e` is played (bottom head to top): its chosen
    /// string, else the engraver's choice; None where the instrument
    /// cannot play it. Empty without a tuning. Playback reads this, so it
    /// always agrees with the tablature.
    pub fn placements(&self, e: &Event) -> Vec<Option<Placed>> {
        placements(&self.tuning, self.capo, e)
    }
}

/// [`Instrument::placements`] for a tuning and a capo.
pub fn placements(tuning: &[u8], capo: u8, e: &Event) -> Vec<Option<Placed>> {
    if tuning.is_empty() {
        return vec![];
    }
    let keys: Vec<i32> = e.heads.iter().map(|h| h.pitch.midi_key()).collect();
    let mut out = corinzia_score::tab::assign(&keys, &e.strings, tuning, capo);
    // Tied-on heads are still sounding; they keep a place too.
    out.truncate(e.heads.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_and_note_names() {
        assert_eq!(parse("Drop D").unwrap()[0], 38);
        assert_eq!(parse("5-string bass").unwrap().len(), 5);
        assert_eq!(parse("B0 E1 A1 D2 G2"), parse("5-string bass"));
        assert_eq!(parse("D2 A2 D3 F#3 A3 D4"), parse("open d"));
        assert_eq!(parse("28 33 38 43"), parse("bass"));
        assert_eq!(parse("Bb1 Eb2"), Some(vec![34, 39]));
        assert_eq!(parse("nonsense"), None);
        assert_eq!(describe(&[23, 28, 33, 38, 43]), "B0 E1 A1 D2 G2");
    }
}
