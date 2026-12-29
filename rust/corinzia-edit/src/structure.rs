//! Score structure and text: popover parsing and edits on a movement's maps
//! (key, time, tempo), barlines, endings, rehearsal marks, per-staff clefs and
//! text, plus inserting and deleting bars.

use crate::Ids;
use corinzia_model::*;
use corinzia_score::score::art;
use corinzia_score::Frac;

// ---------------------------------------------------------------- parsing --
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySig {
    pub fifths: i32,
    pub minor: bool,
}

fn ascii_accidentals(s: &str) -> String {
    s.replace('♭', "b").replace('♯', "#").replace('♮', "")
}

/// "C", "Eb", "F#", "Bbm", "f#" (lower case = minor), "a minor", "D major", "E♭".
pub fn parse_key(text: &str) -> Option<KeySig> {
    let text = ascii_accidentals(text.trim());
    let first = text.chars().next()?;
    let mut minor = first.is_lowercase();
    let mut t = text.to_lowercase();
    for suffix in [" minor", "minor", " min", "min", "m"] {
        if t.len() > suffix.len() && t.ends_with(suffix) {
            t.truncate(t.len() - suffix.len());
            minor = true;
            break;
        }
    }
    for suffix in [" major", "major", " maj", "maj"] {
        if t.len() > suffix.len() && t.ends_with(suffix) {
            t.truncate(t.len() - suffix.len());
            minor = false;
            break;
        }
    }
    const MAJOR: [(&str, i32); 15] = [
        ("cb", -7),
        ("gb", -6),
        ("db", -5),
        ("ab", -4),
        ("eb", -3),
        ("bb", -2),
        ("f", -1),
        ("c", 0),
        ("g", 1),
        ("d", 2),
        ("a", 3),
        ("e", 4),
        ("b", 5),
        ("f#", 6),
        ("c#", 7),
    ];
    let t = t.trim();
    let major = MAJOR.iter().find(|(n, _)| *n == t)?.1;
    // A minor key has the signature of its relative major (three fifths lower).
    let fifths = if minor { major - 3 } else { major };
    (-7..=7).contains(&fifths).then_some(KeySig { fifths, minor })
}

/// What the Transpose popover asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransposeSpec {
    /// By an interval (negative: down).
    By(Interval),
    /// To the key whose tonic this is (step 0 = C, alter), from the key in
    /// force, by the nearer way.
    To { step: i8, alter: i8 },
}

/// An interval as musicians write it: quality and number ("M2", "m3",
/// "P5", "A4", "d5", "P8", "M9"), up unless "down" or "-"; also "octave".
pub fn parse_interval(text: &str) -> Option<Interval> {
    let mut t = text.trim();
    let mut down = false;
    // "up"/"down" as words, then a sign.
    let lower = t.to_lowercase();
    for (word, d) in [("down ", true), ("up ", false)] {
        if lower.starts_with(word) {
            t = t[word.len()..].trim();
            down = d;
        }
    }
    if let Some(r) = t.strip_prefix('-') {
        t = r.trim();
        down = !down;
    } else if let Some(r) = t.strip_prefix('+') {
        t = r.trim();
    }
    let lower = t.to_lowercase();
    let lower = lower.strip_prefix("an ").or(lower.strip_prefix("a ")).unwrap_or(&lower);
    let (quality, number) = match lower {
        "octave" => ('p', 8),
        "unison" => ('p', 1),
        "tritone" => ('a', 4),
        _ => {
            // The quality letter keeps its case: M major, m minor.
            let q = t.chars().next()?;
            let n: i32 = t[q.len_utf8()..].trim().parse().ok()?;
            let q = match q {
                'M' => 'M',
                'm' => 'm',
                'P' | 'p' => 'p',
                'A' | 'a' => 'a',
                'd' | 'D' => 'd',
                _ => return None,
            };
            (q, n)
        }
    };
    if !(1..=22).contains(&number) {
        return None;
    }
    let steps = number - 1;
    const BASE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let class = steps.rem_euclid(7);
    let perfect = matches!(class, 0 | 3 | 4);
    let adjust = match (quality, perfect) {
        ('p', true) | ('M', false) => 0,
        ('m', false) => -1,
        ('a', _) => 1,
        ('d', true) => -1,
        ('d', false) => -2,
        _ => return None,
    };
    let semitones = BASE[class as usize] + 12 * (steps / 7) + adjust;
    let i = Interval::new(steps, semitones);
    Some(if down { i.inverse() } else { i })
}

/// "up M2", "down P5", "-m3", "octave"; or "to Eb", "to f#" (the new tonic).
pub fn parse_transpose(text: &str) -> Option<TransposeSpec> {
    let t = text.trim();
    if let Some(key) = t.strip_prefix("to ").or(t.strip_prefix("To ")) {
        let key = ascii_accidentals(key.trim());
        let mut chars = key.chars();
        let letter = chars.next()?.to_ascii_uppercase();
        let step = "CDEFGAB".find(letter)? as i8;
        let rest: String = chars.collect();
        let rest = rest.split_whitespace().next().unwrap_or("");
        let alter = rest.chars().take_while(|c| *c == '#' || *c == 'b').map(|c| if c == '#' { 1 } else { -1 }).sum::<i8>();
        let tail = &rest[rest.chars().take_while(|c| *c == '#' || *c == 'b').count()..];
        if !(tail.is_empty() || tail == "m") || alter.abs() > 1 {
            return None;
        }
        return Some(TransposeSpec::To { step, alter });
    }
    parse_interval(t).map(TransposeSpec::By)
}

/// The tonic of a key (step, alter): fifths on the line of fifths, a minor
/// key's three fifths further on.
pub fn key_tonic(fifths: i32, minor: bool) -> (i8, i8) {
    let f = fifths + if minor { 3 } else { 0 };
    let i = f + 1; // F is -1
    let step = "CDEFGAB".find("FCGDAEB".as_bytes()[i.rem_euclid(7) as usize] as char).unwrap() as i8;
    (step, i.div_euclid(7) as i8)
}

/// The nearer interval from one tonic to another (up to a tritone up, else
/// down).
pub fn interval_between(from: (i8, i8), to: (i8, i8)) -> Interval {
    const BASE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let mut steps = to.0 as i32 - from.0 as i32;
    let mut semis = BASE[to.0 as usize] - BASE[from.0 as usize] + (to.1 - from.1) as i32;
    if steps < 0 {
        steps += 7;
        semis += 12;
    }
    if semis > 6 {
        steps -= 7;
        semis -= 12;
    }
    Interval::new(steps, semis)
}

/// Whether a time signature is typed as a symbol: "C" (common time) or
/// "C|", "¢", "cut", "alla breve" (cut time).
pub fn time_is_symbol(text: &str) -> bool {
    matches!(text.trim().to_lowercase().as_str(), "c" | "common" | "common time" | "c|" | "¢" | "cut" | "cut time" | "alla breve")
}

/// "3/4", "6/8", "c" (= 4/4), "C|" or "cut" (= 2/2).
pub fn parse_time(text: &str) -> Option<(i64, i64)> {
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "c" | "common" | "common time" => return Some((4, 4)),
        "c|" | "¢" | "cut" | "cut time" | "alla breve" => return Some((2, 2)),
        _ => {}
    }
    let (n, d) = t.split_once('/')?;
    let n: i64 = n.trim().parse().ok()?;
    let d: i64 = d.trim().parse().ok()?;
    let pow2 = d > 0 && d & (d - 1) == 0 && d <= 64;
    ((1..=32).contains(&n) && pow2).then_some((n, d))
}

/// Clef names and letters -> the engraver's clef name.
pub fn parse_clef(text: &str) -> Option<&'static str> {
    Some(match text.trim().to_lowercase().as_str() {
        "treble" | "g" | "violin" => "treble",
        "bass" | "f" => "bass",
        "alto" | "c" | "viola" => "alto",
        "tenor" => "tenor",
        "treble_8" | "g8" | "treble 8vb" | "tenor g" => "treble_8",
        "treble^8" | "g8va" | "treble 8va" => "treble^8",
        "treble_15" | "treble 15mb" => "treble_15",
        "treble^15" | "treble 15ma" => "treble^15",
        "french" | "french violin" => "french",
        "soprano" => "soprano",
        "mezzosoprano" | "mezzo-soprano" | "mezzo" => "mezzosoprano",
        "baritone" | "baritone c" => "baritone",
        "varbaritone" | "baritone f" => "varbaritone",
        "bass_8" | "f8" | "bass 8vb" => "bass_8",
        "bass^8" | "bass 8va" => "bass^8",
        "bass_15" | "bass 15mb" => "bass_15",
        "subbass" | "sub-bass" => "subbass",
        "percussion" | "perc" => "percussion",
        _ => return None,
    })
}

/// "||", "|.", "|:", ":|", ":|:" or words (double, final, start/end repeat).
pub fn parse_barline(text: &str) -> Option<BarKind> {
    Some(match text.trim().to_lowercase().as_str() {
        "||" | "double" => BarKind::Double,
        "|." | "final" | "end" => BarKind::Final,
        "|:" | ".|:" | "start repeat" | "start-repeat" => BarKind::RepeatStart,
        ":|" | ":|." | "end repeat" | "end-repeat" | "repeat" => BarKind::RepeatEnd,
        ":|:" | ":|.|:" | "double repeat" => BarKind::RepeatBoth,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct TempoSpec {
    pub text: String,
    pub bpm: f64,
}

/// "Allegro 132", "q=96", "♩=96", "96", "Adagio" (a word alone: its usual tempo).
pub fn parse_tempo(text: &str) -> Option<TempoSpec> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (mut words, number) = if let Some((w, n)) = text.split_once('=') {
        let w = w.trim();
        let w = if matches!(w, "q" | "Q" | "♩" | "crotchet" | "quarter") { "" } else { w };
        (w.to_string(), Some(n.trim()))
    } else {
        let p = text.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        if p < text.len() {
            (text[..p].trim().to_string(), Some(&text[p..]))
        } else {
            (text.to_string(), None)
        }
    };
    let bpm = match number {
        Some(n) => {
            let b: f64 = n.parse().ok()?;
            if !corinzia_model::TEMPO_RANGE.contains(&b) {
                return None;
            }
            b
        }
        None => match words.to_lowercase().as_str() {
            "grave" => 40.0,
            "largo" => 50.0,
            "lento" => 56.0,
            "adagio" => 70.0,
            "andante" => 90.0,
            "andantino" => 96.0,
            "moderato" => 110.0,
            "allegretto" => 116.0,
            "allegro" => 132.0,
            "vivace" => 156.0,
            "presto" => 168.0,
            "prestissimo" => 200.0,
            _ => return None,
        },
    };
    words = words.trim().to_string();
    Some(TempoSpec { text: words, bpm })
}

/// Ending (volta) numbers: "1", "2.", "1,2", "1-3", "1.2." -> pass bitmask.
pub fn parse_ending(text: &str) -> Option<u8> {
    let text = text.trim();
    let mut mask = 0u32;
    let mut prev = 0u32;
    let mut range = false;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if let Some(n) = c.to_digit(10) {
            if !(1..=8).contains(&n) || chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
            if range {
                if n < prev {
                    return None;
                }
                for k in prev..=n {
                    mask |= 1 << (k - 1);
                }
                range = false;
            }
            mask |= 1 << (n - 1);
            prev = n;
        } else if (c == '-' || c == '–') && prev != 0 {
            range = true;
        } else if !matches!(c, '.' | ',' | ' ') {
            return None;
        }
    }
    (!range && mask != 0).then_some(mask as u8)
}

/// "1." / "1., 2." / "1.–3." as engraved.
pub fn ending_label(passes: u8) -> String {
    let on = |n: u32| passes & (1 << (n - 1)) != 0;
    let mut out = String::new();
    let mut n = 1;
    while n <= 8 {
        if !on(n) {
            n += 1;
            continue;
        }
        let mut last = n;
        while last < 8 && on(last + 1) {
            last += 1;
        }
        if !out.is_empty() {
            out += ", ";
        }
        out += &format!("{n}.");
        if last - n >= 2 {
            out += &format!("–{last}.");
        } else if last > n {
            out += &format!(", {last}.");
        }
        n = last + 1;
    }
    out
}

/// Ornament / articulation popover text -> articulation bit.
pub fn parse_ornament(text: &str) -> Option<u32> {
    Some(match text.trim().to_lowercase().as_str() {
        "tr" | "trill" => art::TRILL,
        "mordent" | "mord" | "m" => art::MORDENT,
        "turn" | "~" => art::TURN,
        "trem" | "tremolo" | "///" => art::TREMOLO,
        "arp" | "arpeggio" | "roll" => art::ARPEGGIO,
        "breath" | "," => art::BREATH,
        "caesura" | "//" => art::CAESURA,
        "staccatissimo" | "!" => art::STACCATISSIMO,
        "staccato" | "." => art::STACCATO,
        "accent" | ">" => art::ACCENT,
        "tenuto" | "-" => art::TENUTO,
        "marcato" | "^" => art::MARCATO,
        "fermata" | "ferm" => art::FERMATA,
        "choke" | "'" => art::CHOKE,
        "up bow" | "upbow" | "up-bow" | "v" => art::UP_BOW,
        "down bow" | "downbow" | "down-bow" | "n" => art::DOWN_BOW,
        _ => return None,
    })
}

/// A tremolo's strokes typed as slashes after its name ("trem//" two,
/// "trem2/" one): the name, and the `span::STROKES` bits (none: three).
fn strokes_suffix(text: &str) -> (&str, Option<u16>) {
    let name = text.trim_end_matches('/');
    let n = text.len() - name.len();
    if n == 0 || name.is_empty() || n > 4 {
        return (text, None);
    }
    (name.trim_end(), Some(corinzia_score::score::span::strokes_bits(n as u8)))
}

/// A single-note tremolo with its strokes ("trem/", "trem//", "trem///",
/// "trem////"): the `span::STROKES` bits. Plain "trem" is an ornament.
pub fn parse_tremolo(text: &str) -> Option<u16> {
    let t = text.trim().to_lowercase();
    match strokes_suffix(&t) {
        ("trem" | "tremolo", Some(bits)) => Some(bits),
        _ => None,
    }
}

/// A mark joining a note to the next, typed into the ornament popover:
/// "gliss" (`span::GLISS`), "gliss~" or "wavy gliss" (with `span::WAVY`),
/// "trem2" or "tremolo between" (`span::TREM_PAIR`, with its strokes as
/// slashes: "trem2/" one, "trem2//" two), "lv" (`span::LET_RING`).
pub fn parse_note_link(text: &str) -> Option<u16> {
    use corinzia_score::score::span;
    let t = text.trim().to_lowercase();
    let (name, strokes) = strokes_suffix(&t);
    if let Some(bits) = strokes {
        return matches!(name, "trem2" | "tremolo between" | "tremolo pair" | "trem between").then_some(span::TREM_PAIR | bits);
    }
    Some(match t.as_str() {
        "gliss~" | "gliss.~" | "wavy gliss" | "wavy glissando" | "glissando~" => span::GLISS | span::WAVY,
        "gliss" | "gliss." | "glissando" | "port." | "portamento" | "slide" => corinzia_score::score::span::GLISS,
        "trem2" | "tremolo between" | "tremolo pair" | "two-note tremolo" | "trem between" => corinzia_score::score::span::TREM_PAIR,
        "lv" | "l.v." | "let ring" | "laissez vibrer" | "let-ring" => corinzia_score::score::span::LET_RING,
        _ => return None,
    })
}

/// A trill line typed into the ornament popover ("tr~", "trill line").
pub fn parse_trill_line(text: &str) -> bool {
    matches!(text.trim().to_lowercase().as_str(), "tr~" | "trill~" | "trill line" | "tr line" | "tr ~")
}

/// Bowings typed into the technique popover.
pub fn parse_bowing(text: &str) -> Option<u32> {
    parse_ornament(text).filter(|b| *b & (art::UP_BOW | art::DOWN_BOW) != 0)
}

/// The fingering popover: "1", "1 3 5" (a chord's fingers, bottom up),
/// "0" for the thumb (or open string); "" clears. Fingers 0-5.
pub fn parse_fingering(text: &str) -> Option<Vec<u8>> {
    let t = text.trim();
    if t.is_empty() || t == "-" {
        return Some(vec![]);
    }
    t.split(|c: char| c.is_whitespace() || c == ',').filter(|x| !x.is_empty()).map(|x| x.parse::<u8>().ok().filter(|d| *d <= 5)).collect()
}

/// A chord symbol as typed ("C", "f#m7", "Bbmaj7", "Eb7(#9)/G", "Do",
/// "C°7", "Cø") -> its engraved spelling ("F♯m7", "B♭maj7", "E♭7(♯9)/G").
/// The root (and bass) letter is A–G with ♯/♭ (#, b); the rest is a
/// quality and extensions from the usual vocabulary.
pub fn parse_chord(text: &str) -> Option<String> {
    let t = text.trim();
    let (main, bass) = match t.rsplit_once('/') {
        Some((m, b)) if !b.is_empty() && !b.chars().all(|c| c.is_ascii_digit()) => (m, Some(b)), // "6/9" is not a bass
        _ => (t, None),
    };
    fn root(s: &str) -> Option<(String, &str)> {
        let mut chars = s.chars();
        let letter = chars.next()?.to_ascii_uppercase();
        if !('A'..='G').contains(&letter) {
            return None;
        }
        let rest = chars.as_str();
        let (acc, rest) = match rest.chars().next() {
            Some('#') | Some('♯') => ("♯", &rest[rest.chars().next().unwrap().len_utf8()..]),
            Some('b') | Some('♭') if !rest.starts_with("b5") || rest.len() == 1 => ("♭", &rest[rest.chars().next().unwrap().len_utf8()..]),
            _ => ("", rest),
        };
        Some((format!("{letter}{acc}"), rest))
    }
    let (r, quality) = root(main)?;
    // Quality and extensions: a known vocabulary, accidentals spelled.
    let q = quality.replace('#', "♯").replace("dim", "°").replace("o", "°");
    let q = {
        // b before a digit is a flat: "7b9" -> "7♭9".
        let mut out = String::new();
        let cs: Vec<char> = q.chars().collect();
        for (i, &c) in cs.iter().enumerate() {
            if c == 'b' && cs.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
                out.push('♭');
            } else {
                out.push(c);
            }
        }
        out
    };
    const WORDS: [&str; 12] = ["maj", "min", "m", "M", "aug", "sus", "add", "alt", "omit", "no", "Δ", "+"];
    let mut rest = q.as_str();
    while !rest.is_empty() {
        if let Some(w) = WORDS.iter().find(|w| rest.starts_with(**w)) {
            rest = &rest[w.len()..];
            continue;
        }
        let c = rest.chars().next().unwrap();
        if c.is_ascii_digit() || "♯♭°ø()-+,/ ".contains(c) {
            rest = &rest[c.len_utf8()..];
            continue;
        }
        return None;
    }
    let mut out = format!("{r}{q}");
    if let Some(b) = bass {
        let (br, tail) = root(b)?;
        if !tail.is_empty() {
            return None;
        }
        out = format!("{out}/{br}");
    }
    Some(out)
}

// ------------------------------------------------------------ positions --
/// The length of the bar containing `pos`: its meter's, ended early by a
/// time signature coming inside it (the barline is there), as engraved.
pub fn bar_length(m: &Movement, pos: Frac) -> Frac {
    let start = bar_start_at_or_before(m, pos);
    let len = meter_length(m, pos);
    match m.meter.iter().find(|x| x.at > start && x.at < start + len) {
        Some(next) => next.at - start,
        None => len,
    }
}

/// The length of a whole bar of the meter at `pos`.
pub fn meter_length(m: &Movement, pos: Frac) -> Frac {
    m.meter.iter().rfind(|x| x.at <= pos).map(|x| Frac::new(x.num, x.den)).unwrap_or(Frac::int(1))
}

/// Start of the bar containing `pos`.
pub fn bar_start_at_or_before(m: &Movement, pos: Frac) -> Frac {
    let start = m.meter.iter().rfind(|x| x.at <= pos).map(|x| x.at).unwrap_or(Frac::ZERO);
    let len = meter_length(m, pos);
    let rel = pos - start;
    let bars = (rel.num * len.den) / (rel.den * len.num);
    start + len * Frac::int(bars)
}

/// The barline nearest `pos` (bar starts and the final barline).
pub fn nearest_barline(m: &Movement, pos: Frac) -> Frac {
    let a = bar_start_at_or_before(m, pos);
    let b = (a + bar_length(m, pos)).min(m.length);
    if pos - a <= b - pos {
        a
    } else {
        b
    }
}

/// Bar starts in `[0, length)`.
pub fn bar_starts(m: &Movement) -> Vec<Frac> {
    let mut out = Vec::new();
    let mut at = Frac::ZERO;
    while at < m.length {
        out.push(at);
        at = at + bar_length(m, at);
    }
    out
}

/// 1-based bar number and the position inside the bar.
pub fn bar_number(m: &Movement, pos: Frac) -> (usize, Frac) {
    let starts = bar_starts(m);
    let i = starts.iter().rposition(|&s| s <= pos).unwrap_or(0);
    let s = starts.get(i).copied().unwrap_or(Frac::ZERO);
    // A pickup is bar 0.
    let first = if pickup(m).is_some() { 0 } else { 1 };
    if pos >= m.length && !starts.is_empty() {
        // Past the end: count on in the last bar's meter.
        let len = meter_length(m, pos);
        let extra = (pos - m.length) * Frac::new(len.den, len.num);
        let n = starts.len() + (extra.num / extra.den) as usize - pickup(m).is_some() as usize;
        return (n + 1, pos - (m.length + len * Frac::int(extra.num / extra.den)));
    }
    (i + first, pos - s)
}

/// `end` rounded up to whole bars (at least `m.length`).
pub fn round_up_to_bar(m: &Movement, end: Frac) -> Frac {
    if end <= m.length {
        return m.length;
    }
    let s = bar_start_at_or_before(m, end);
    if s == end {
        s
    } else {
        s + bar_length(m, end)
    }
}

// --------------------------------------------------------- header edits --
fn replace_at<T>(v: &mut Vec<T>, at: Frac, item: T, at_of: impl Fn(&T) -> Frac) {
    v.retain(|x| at_of(x) != at);
    v.push(item);
    v.sort_by_key(|a| at_of(a));
}

pub fn set_key(m: &mut Movement, at: Frac, key: KeySig) {
    replace_at(&mut m.keys, at, Key { at, fifths: key.fifths, minor: key.minor }, |k| k.at);
}
/// A meter at the start of a pickup bar applies from the bar after it.
pub fn set_meter(m: &mut Movement, at: Frac, num: i64, den: i64) {
    set_meter_grouped(m, at, num, den, [0; 8], false);
}

/// As [`set_meter`], with its beam groups (in 1/den; zeros: the default)
/// and, for 4/4 or 2/2, whether it is written as C or ¢.
pub fn set_meter_grouped(m: &mut Movement, at: Frac, num: i64, den: i64, beams: [u8; 8], common: bool) {
    let common = common && matches!((num, den), (4, 4) | (2, 2));
    let at = match m.meter.iter().find(|x| x.at == at && x.pickup) {
        Some(p) => at + Frac::new(p.num, p.den),
        None => at,
    };
    // (A hidden one retyped stays hidden.)
    let hidden = m.meter.iter().any(|x| x.at == at && x.hidden);
    replace_at(&mut m.meter, at, Meter { at, num, den, pickup: false, beams, hidden, common }, |k| k.at);
}

/// [`set_meter_grouped`], and if the bars of the new meter do not reach
/// the next time signature evenly, the bar left over before it gets a
/// time signature of its own length (4/4 where 6/4 was, before the 6/4
/// comes back: a bar of 4/4, then one of 2/4), so the score says what
/// each bar holds.
pub fn change_meter(m: &mut Movement, at: Frac, num: i64, den: i64, beams: [u8; 8], common: bool) {
    let at = match m.meter.iter().find(|x| x.at == at && x.pickup) {
        Some(p) => at + Frac::new(p.num, p.den),
        None => at,
    };
    set_meter_grouped(m, at, num, den, beams, common);
    let Some(next) = m.meter.iter().find(|x| x.at > at).map(|x| x.at) else { return };
    let len = Frac::new(num.max(1), den.max(1));
    let span = next - at;
    let whole = span * Frac::new(len.den, len.num);
    let rem = span - len * Frac::int(whole.num / whole.den);
    if rem > Frac::ZERO {
        let r = rem * Frac::int(den);
        let (n, d) = if r.den == 1 { (r.num, den) } else { (rem.num, rem.den) };
        set_meter(m, next - rem, n, d);
    }
}

/// A time signature with its beam groups: "7/8 2+2+3", "2+2+3/8",
/// "(3+2)/8", or a plain one ("6/8": default groups). The groups must fill
/// the bar.
pub fn parse_time_grouped(text: &str) -> Option<(i64, i64, [u8; 8])> {
    let t = text.trim().replace(['(', ')'], "");
    let parse_groups = |g: &str| -> Option<Vec<u8>> { g.split('+').map(|x| x.trim().parse::<u8>().ok().filter(|n| (1..=32).contains(n))).collect() };
    let (num, den, groups) = if let Some((sig, groups)) = t.split_once(char::is_whitespace) {
        let (n, d) = parse_time(sig)?;
        (n, d, parse_groups(groups.trim())?)
    } else if let Some((groups, d)) = t.split_once('/').filter(|(g, _)| g.contains('+')) {
        let g = parse_groups(groups)?;
        let d: i64 = d.trim().parse().ok()?;
        (g.iter().map(|x| *x as i64).sum(), d, g)
    } else {
        let (n, d) = parse_time(&t)?;
        return Some((n, d, [0; 8]));
    };
    if groups.len() > 8 || groups.iter().map(|x| *x as i64).sum::<i64>() != num {
        return None;
    }
    let mut b = [0u8; 8];
    b[..groups.len()].copy_from_slice(&groups);
    Some((num, den, b))
}

/// The pickup (upbeat) bar's length, if the movement starts with one.
pub fn pickup(m: &Movement) -> Option<Frac> {
    m.meter.first().filter(|x| x.at == Frac::ZERO && x.pickup).map(|x| Frac::new(x.num, x.den))
}

/// Sets, changes or removes (`None`) the pickup bar. A new pickup is an
/// empty bar of `len` before the music; removing one deletes its music.
pub fn set_pickup(m: &mut Movement, len: Option<Frac>) {
    if let Some(old) = pickup(m) {
        m.meter.remove(0);
        // The main meter moves back to 0 with everything else.
        delete_span(m, Frac::ZERO, old);
        for l in m.lanes.iter_mut() {
            for v in l.voices.iter_mut() {
                v.events = delete_span_events(&v.events, Frac::ZERO, old).into();
                v.tuplets = crate::tuplets::cut(&v.tuplets, Frac::ZERO, old);
            }
        }
    }
    let Some(len) = len.filter(|l| *l > Frac::ZERO) else { return };
    insert_span(m, Frac::ZERO, len);
    for l in m.lanes.iter_mut() {
        for v in l.voices.iter_mut() {
            v.events = insert_span_events(&v.events, Frac::ZERO, len).into();
            v.tuplets = crate::tuplets::shift(&v.tuplets, Frac::ZERO, len);
        }
    }
    // Entries at 0 (the meter, key, tempo, instruments) stay at 0: the
    // pickup is in the movement's opening meter, key and tempo. The meter
    // itself moves to the first full bar.
    for x in m.meter.iter_mut().filter(|x| x.at == Frac::ZERO) {
        x.at = len;
    }
    if m.meter.iter().all(|x| x.at != len) {
        m.meter.push(Meter { at: len, num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false });
    }
    m.meter.insert(0, Meter { at: Frac::ZERO, num: len.num, den: len.den, pickup: true, beams: [0; 8], hidden: false, common: false });
    m.meter.sort_by_key(|a| a.at);
}

/// Pickup lengths typed into the time popover: "pickup 1/4" (a note value
/// or fraction of a whole), "pickup 2" (beats of `beat`), "no pickup".
pub fn parse_pickup(text: &str, beat: Frac) -> Option<Option<Frac>> {
    let t = text.trim().to_lowercase();
    if matches!(t.as_str(), "no pickup" | "pickup 0" | "nopickup" | "no upbeat") {
        return Some(None);
    }
    let rest = t.strip_prefix("pickup").or_else(|| t.strip_prefix("upbeat")).or_else(|| t.strip_prefix("anacrusis"))?.trim();
    let len = match rest.split_once('/') {
        Some((n, d)) => Frac::new(n.trim().parse().ok()?, d.trim().parse().ok()?),
        None => beat * Frac::int(rest.parse().ok()?),
    };
    (len > Frac::ZERO).then_some(Some(len))
}
/// A gradual change of tempo typed in words: `Some(false)` slowing ("rit.",
/// "rall.", "allarg."), `Some(true)` quickening ("accel.", "string.").
pub fn parse_gradual(text: &str) -> Option<bool> {
    let t = text.trim().to_lowercase();
    let t = t.trim_end_matches('.');
    match t {
        "rit" | "ritard" | "ritardando" | "rall" | "rallentando" | "allarg" | "allargando" | "poco rit" | "molto rit" => Some(false),
        "accel" | "accelerando" | "string" | "stringendo" | "poco accel" => Some(true),
        _ => None,
    }
}

/// A crescendo or diminuendo typed in words: `Some(true)` "cresc.",
/// `Some(false)` "dim." or "decresc.".
pub fn parse_hairpin_words(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().trim_end_matches('.') {
        "cresc" | "crescendo" => Some(true),
        "dim" | "dimin" | "diminuendo" | "decresc" | "decrescendo" => Some(false),
        _ => None,
    }
}

/// A gradual change of tempo over `[from, to)`, in words ("rit.", shown with
/// a dashed line): the tempo there changing to a fifth slower (a quarter
/// faster for accel.) by `to`, where a mark (hidden, unless one is already
/// there) holds the speed it arrives at.
pub fn set_gradual(m: &mut Movement, from: Frac, to: Frac, words: &str, faster: bool) {
    if to <= from {
        return;
    }
    let now = m.tempo.iter().filter(|t| t.at <= from).max_by_key(|t| t.at).map_or(120.0, |t| t.bpm);
    let target = (now * if faster { 1.25 } else { 0.8 }).clamp(*corinzia_model::TEMPO_RANGE.start(), *corinzia_model::TEMPO_RANGE.end());
    m.tempo.retain(|t| !(t.at > from && t.at < to));
    replace_at(&mut m.tempo, from, Tempo { at: from, bpm: now, ramp: true, text: words.trim().to_string(), hidden: false, mark_hidden: false }, |k| k.at);
    if !m.tempo.iter().any(|t| t.at == to) && to < m.length {
        replace_at(&mut m.tempo, to, Tempo { at: to, bpm: target, ramp: false, text: String::new(), hidden: false, mark_hidden: true }, |k| k.at);
    }
}

pub fn set_tempo(m: &mut Movement, at: Frac, t: &TempoSpec) {
    replace_at(&mut m.tempo, at, Tempo { at, bpm: t.bpm, ramp: false, text: t.text.clone(), hidden: false, mark_hidden: false }, |k| k.at);
}
pub fn set_barline(m: &mut Movement, at: Frac, kind: BarKind, ids: &mut Ids) {
    replace_at(&mut m.barlines, at, Barline { id: ids.next(), at, kind }, |k| k.at);
}
/// Replaces any ending overlapping `[from, to)`.
pub fn set_ending(m: &mut Movement, from: Frac, to: Frac, passes: u8, ids: &mut Ids) {
    m.endings.retain(|e| !(e.from < to && from < e.to));
    m.endings.push(Ending { id: ids.next(), from, to, passes });
    m.endings.sort_by_key(|a| a.from);
}
/// The navigation popover (Shift+R, with endings): "segno", "coda",
/// "to coda", "fine", "D.C.", "D.C. al Fine", "DS al Coda"...
pub fn parse_nav(text: &str) -> Option<Nav> {
    let t: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let al = |rest: &str| -> Option<NavTo> {
        match rest.trim() {
            "" => Some(NavTo::End),
            "al fine" | "fine" => Some(NavTo::Fine),
            "al coda" | "coda" => Some(NavTo::Coda),
            _ => None,
        }
    };
    Some(match t.as_str() {
        "segno" | "sign" | "s" => Nav::Segno,
        "coda" => Nav::Coda,
        "to coda" | "tocoda" => Nav::ToCoda,
        "fine" => Nav::Fine,
        _ => {
            for (prefix, dc) in [("dc", true), ("d c", true), ("da capo", true), ("ds", false), ("d s", false), ("dal segno", false)] {
                if let Some(rest) = t.strip_prefix(prefix).filter(|r| r.is_empty() || r.starts_with(' ')) {
                    let to = al(rest)?;
                    return Some(if dc { Nav::DaCapo(to) } else { Nav::DalSegno(to) });
                }
            }
            return None;
        }
    })
}

/// Puts a navigation mark at `at` (one per kind and position; the same
/// mark again removes it).
pub fn toggle_nav(m: &mut Movement, at: Frac, kind: Nav, ids: &mut Ids) {
    let n = m.navigation.len();
    m.navigation.retain(|x| !(x.at == at && x.kind == kind));
    if m.navigation.len() == n {
        m.navigation.push(NavMark { id: ids.next(), at, kind });
        m.navigation.sort_by_key(|a| a.at);
    }
}

/// Octave lines in the clef popover: "8va", "8vb", "15ma", "15mb", "loco"
/// (`Some(None)` removes).
pub fn parse_octave_line(text: &str) -> Option<Option<LineKind>> {
    let t = text.trim().to_lowercase().replace(['.', ' '], "");
    match t.as_str() {
        "loco" | "noottava" | "8vaoff" => Some(None),
        "8va" | "8" | "ottava" | "8^" => Some(Some(LineKind::Octave(1))),
        "8vb" | "8va bassa" | "8vabassa" | "8_" | "ottavabassa" => Some(Some(LineKind::Octave(-1))),
        "15ma" | "15" | "15^" => Some(Some(LineKind::Octave(2))),
        "15mb" | "15mabassa" | "15_" => Some(Some(LineKind::Octave(-2))),
        _ => None,
    }
}

/// The pedal in the technique popover: "ped" (held over the selection) or
/// "*" (released: removes it). `Some(true)` puts one down.
pub fn parse_pedal(text: &str) -> Option<bool> {
    match text.trim().to_lowercase().trim_end_matches('.') {
        "ped" | "pedal" | "sus" | "sustain" => Some(true),
        "*" | "no ped" | "pedal off" | "senza ped" => Some(false),
        _ => None,
    }
}

/// Puts a line over `[from, to)` of a lane: what it overlaps of the same
/// family (octave lines, or pedals) gives way.
pub fn set_line(m: &mut Movement, lane: usize, from: Frac, to: Frac, kind: LineKind, ids: &mut Ids) {
    if from >= to {
        return;
    }
    remove_lines(m, lane, from, to, kind.family(), ids);
    if let Some(l) = m.lanes.get_mut(lane) {
        l.lines.push(LineSpan { id: ids.next(), from, to, kind });
        l.lines.sort_by_key(|a| a.from);
    }
}

/// Removes lines of a family (`LineKind::family`: octave lines, pedals,
/// cues, trills) overlapping `[from, to)`; one reaching out of the span
/// keeps the part outside.
pub fn remove_lines(m: &mut Movement, lane: usize, from: Frac, to: Frac, family: u8, ids: &mut Ids) {
    let Some(l) = m.lanes.get_mut(lane) else { return };
    let mut out = Vec::new();
    for x in l.lines.drain(..) {
        if x.kind.family() != family || x.to <= from || x.from >= to {
            out.push(x);
            continue;
        }
        if x.from < from {
            out.push(LineSpan { to: from, ..x });
        }
        if x.to > to {
            out.push(LineSpan { from: to, id: ids.next(), ..x });
        }
    }
    l.lines = out;
}

pub fn toggle_rehearsal_mark(m: &mut Movement, at: Frac, ids: &mut Ids) {
    let n = m.rehearsal.len();
    m.rehearsal.retain(|r| r.at != at);
    if m.rehearsal.len() == n {
        replace_at(&mut m.rehearsal, at, RehearsalMark { id: ids.next(), at }, |r| r.at);
    }
}
pub fn set_clef(m: &mut Movement, player: Id, at: Frac, clef: &str, ids: &mut Ids) {
    for l in m.lanes.iter_mut().filter(|l| l.player == player) {
        replace_at(&mut l.clefs, at, ClefChange { id: ids.next(), at, clef: clef.to_string() }, |c| c.at);
    }
}
/// Sets (replaces) the chord symbol of a staff at a position.
pub fn set_chord(m: &mut Movement, player: Id, at: Frac, text: &str, ids: &mut Ids) {
    set_symbol(m, player, at, text, SymbolKind::Chord, ids);
}

/// Sets (replaces) a symbol of a kind (chord, fret diagram, figures, Roman
/// numeral, harp pedals) at a position, on the player's first staff
/// (figures and numerals on its last: under the bass). A chord symbol and
/// its fret diagram take each other's place. Empty text removes it.
pub fn set_symbol(m: &mut Movement, player: Id, at: Frac, text: &str, kind: SymbolKind, ids: &mut Ids) {
    let staves: Vec<usize> = (0..m.lanes.len()).filter(|&i| m.lanes[i].player == player).collect();
    let Some(&li) = (if matches!(kind, SymbolKind::Figures | SymbolKind::Roman | SymbolKind::Harp) { staves.last() } else { staves.first() }) else { return };
    let same = |k: SymbolKind| k == kind || (k.is_chord() && kind.is_chord());
    for &i in &staves {
        m.lanes[i].chords.retain(|c| !(c.at == at && same(c.kind)));
    }
    if !text.trim().is_empty() {
        let l = &mut m.lanes[li];
        l.chords.push(ChordSymbol { id: ids.next(), at, text: text.trim().to_string(), kind });
        l.chords.sort_by_key(|c| c.at);
    }
}

/// "parts: …" or "score: …" before a text keeps it to the parts or the
/// score; the rest is the text.
pub fn parse_shown(text: &str) -> (Shown, &str) {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    for (prefix, shown) in [("parts:", Shown::Parts), ("part:", Shown::Parts), ("score:", Shown::Score)] {
        if lower.starts_with(prefix) {
            return (shown, t[prefix.len()..].trim());
        }
    }
    (Shown::Both, t)
}

/// The popover form of a text: its words, after "parts: " or "score: ".
pub fn shown_text(t: &TextItem) -> String {
    match t.shown {
        Shown::Both => t.text.clone(),
        Shown::Score => format!("score: {}", t.text),
        Shown::Parts => format!("parts: {}", t.text),
    }
}

pub fn add_text(m: &mut Movement, player: Id, at: Frac, text: &str, kind: TextKind, ids: &mut Ids) {
    let (shown, text) = parse_shown(text);
    for l in m.lanes.iter_mut().filter(|l| l.player == player) {
        l.texts.push(TextItem { id: ids.next(), at, text: text.to_string(), kind, shown });
        l.texts.sort_by_key(|a| a.at);
    }
}

/// Describes the barline, mark, ending, clef change or text with this id.
pub fn describe_item(m: &Movement, id: Id) -> Option<String> {
    const BAR: [&str; 5] = ["Double barline", "Final barline", "Start repeat", "End repeat", "End/start repeat"];
    if let Some(b) = m.barlines.iter().find(|b| b.id == id) {
        return Some(BAR[b.kind as usize].into());
    }
    if m.rehearsal.iter().any(|r| r.id == id) {
        return Some("Rehearsal mark".into());
    }
    if let Some(n) = m.navigation.iter().find(|n| n.id == id) {
        return Some(match n.kind {
            Nav::Segno => "Segno".into(),
            Nav::Coda => "Coda".into(),
            k => k.text().into(),
        });
    }
    if let Some(e) = m.endings.iter().find(|e| e.id == id) {
        return Some(format!("Ending {}", ending_label(e.passes)));
    }
    if let Some(f) = m.frames.iter().find(|f| f.id == id) {
        return Some(match f.kind {
            FrameKind::Text { .. } => "Text frame",
            FrameKind::Picture { .. } => "Picture",
            FrameKind::Blank => "Blank page",
        }
        .into());
    }
    for l in &m.lanes {
        if let Some(c) = l.clefs.iter().find(|c| c.id == id) {
            return Some(format!("Clef {}", c.clef));
        }
        if let Some(c) = l.chords.iter().find(|c| c.id == id) {
            return Some(format!("Chord symbol {}", c.text));
        }
        if let Some(x) = l.lines.iter().find(|x| x.id == id) {
            return Some(match x.kind {
                LineKind::Pedal => "Pedal".into(),
                k => format!("{} line", k.code()),
            });
        }
        if let Some(t) = l.texts.iter().find(|t| t.id == id) {
            let k = if t.kind == TextKind::Expression { "Expression" } else { "Technique" };
            return Some(format!("{k} \"{}\"", t.text));
        }
    }
    None
}

/// Removes the item with this id; returns its description.
pub fn remove_item(m: &mut Movement, id: Id) -> Option<String> {
    let what = describe_item(m, id)?;
    m.barlines.retain(|x| x.id != id);
    m.rehearsal.retain(|x| x.id != id);
    m.navigation.retain(|x| x.id != id);
    m.endings.retain(|x| x.id != id);
    m.frames.retain(|x| x.id != id);
    for l in m.lanes.iter_mut() {
        l.clefs.retain(|x| x.id != id);
        l.texts.retain(|x| x.id != id);
        l.chords.retain(|x| x.id != id);
        l.lines.retain(|x| x.id != id);
    }
    Some(what)
}

// ------------------------------------------------------ insert / delete --
/// Voice content: events at/after `at` move right by `length`.
pub fn insert_span_events(list: &[Event], at: Frac, length: Frac) -> Vec<Event> {
    list.iter()
        .map(|e| {
            let mut e = e.clone();
            if e.start >= at {
                e.start = e.start + length;
            }
            e
        })
        .collect()
}

/// Removes `[from, to)` (truncating an event that crosses `from`) and closes the gap.
pub fn delete_span_events(list: &[Event], from: Frac, to: Frac) -> Vec<Event> {
    let gap = to - from;
    list.iter()
        .filter_map(|e| {
            let mut m = e.clone();
            if e.start >= to {
                m.start = e.start - gap;
            } else if e.start < from {
                if e.end() > from {
                    m.duration = from - e.start;
                    m.heads.iter_mut().for_each(|h| h.tie = false);
                }
            } else {
                return None;
            }
            Some(m)
        })
        .collect()
}

trait At {
    fn at(&self) -> Frac;
    fn at_mut(&mut self) -> &mut Frac;
}
macro_rules! impl_at {
    ($($t:ty),*) => {$(impl At for $t {
        fn at(&self) -> Frac { self.at }
        fn at_mut(&mut self) -> &mut Frac { &mut self.at }
    })*};
}
impl_at!(Tempo, Meter, Key, InstrumentChange, ClefChange, TextItem, ChordSymbol, RehearsalMark, Barline, NavMark);

/// Maps (tempo, meter, key, instrument changes) keep their entry at 0 and
/// hold one entry per position; marks and text are plain items.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Map,
    Items,
}

fn shift_items<T: At>(v: &mut [T], at: Frac, delta: Frac, kind: Kind) {
    for x in v.iter_mut() {
        let a = x.at_mut();
        if *a >= at && (kind == Kind::Items || *a > Frac::ZERO) {
            *a = *a + delta;
        }
    }
}

fn delete_items<T: At>(v: &mut Vec<T>, from: Frac, to: Frac, kind: Kind) {
    v.retain(|x| !(x.at() >= from && x.at() < to && (kind == Kind::Items || x.at() > Frac::ZERO)));
    for x in v.iter_mut() {
        let a = x.at_mut();
        if *a >= to {
            *a = *a - (to - from);
        }
    }
    v.sort_by_key(|x| x.at());
    if kind == Kind::Items {
        return;
    }
    // An entry shifted onto `from` supersedes the one kept there.
    let mut out: Vec<T> = Vec::with_capacity(v.len());
    for x in v.drain(..) {
        if let Some(last) = out.last_mut() {
            if last.at() == x.at() && x.at() == from {
                *last = x;
                continue;
            }
        }
        out.push(x);
    }
    *v = out;
}

/// Header: items at/after `at` move and the movement grows by `length`. Map
/// entries at 0 stay; a barline at `at` ends the previous bar and stays
/// (unless it is a start repeat).
pub fn insert_span(m: &mut Movement, at: Frac, length: Frac) {
    shift_items(&mut m.tempo, at, length, Kind::Map);
    shift_items(&mut m.meter, at, length, Kind::Map);
    shift_items(&mut m.keys, at, length, Kind::Map);
    for b in m.barlines.iter_mut() {
        if b.at > at || (b.at == at && b.kind == BarKind::RepeatStart) {
            b.at = b.at + length;
        }
    }
    shift_items(&mut m.rehearsal, at, length, Kind::Items);
    // A mark ending the bar before stays there.
    for n in m.navigation.iter_mut() {
        if n.at > at || n.at == at && n.kind.at_bar_start() {
            n.at = n.at + length;
        }
    }
    for e in m.endings.iter_mut() {
        if e.from >= at {
            e.from = e.from + length;
        }
        if e.to > at {
            e.to = e.to + length;
        }
    }
    for l in m.lanes.iter_mut() {
        shift_items(&mut l.changes, at, length, Kind::Map);
        shift_items(&mut l.clefs, at, length, Kind::Items);
        shift_items(&mut l.texts, at, length, Kind::Items);
        shift_items(&mut l.chords, at, length, Kind::Items);
        for x in l.lines.iter_mut() {
            if x.from >= at {
                x.from = x.from + length;
            }
            if x.to > at {
                x.to = x.to + length;
            }
        }
        // A divisi moves with its music; bars inserted inside it widen it.
        for d in l.divisi.iter_mut() {
            if d.from >= at {
                d.from = d.from + length;
            }
            if d.to > at {
                d.to = d.to + length;
            }
        }
    }
    m.length = m.length + length;
}

/// Header: items inside `[from, to)` go (map entries at 0 stay; one shifted
/// onto `from` replaces the one there), later ones move left. Barlines
/// strictly inside go; the one at `to` replaces the one at `from`.
pub fn delete_span(m: &mut Movement, from: Frac, to: Frac) {
    let gap = to - from;
    delete_items(&mut m.tempo, from, to, Kind::Map);
    delete_items(&mut m.meter, from, to, Kind::Map);
    delete_items(&mut m.keys, from, to, Kind::Map);
    m.barlines.retain(|b| !(b.at > from && b.at < to));
    for b in m.barlines.iter_mut() {
        if b.at >= to {
            b.at = b.at - gap;
        }
    }
    m.barlines.sort_by_key(|a| a.at);
    if let Some(i) = (0..m.barlines.len().saturating_sub(1)).find(|&i| m.barlines[i].at == from && m.barlines[i + 1].at == from) {
        m.barlines.remove(i); // the moved one comes second
    }
    delete_items(&mut m.rehearsal, from, to, Kind::Items);
    m.navigation.retain(|n| !(n.at > from && n.at < to || n.at == from && n.kind.at_bar_start() || n.at == to && !n.kind.at_bar_start()));
    for n in m.navigation.iter_mut() {
        if n.at >= to {
            n.at = n.at - (to - from);
        }
    }
    let cut = |x: Frac| {
        if x <= from {
            x
        } else if x >= to {
            x - gap
        } else {
            from
        }
    };
    for e in m.endings.iter_mut() {
        e.from = cut(e.from);
        e.to = cut(e.to);
    }
    m.endings.retain(|e| e.from < e.to);
    for l in m.lanes.iter_mut() {
        delete_items(&mut l.changes, from, to, Kind::Map);
        delete_items(&mut l.clefs, from, to, Kind::Items);
        delete_items(&mut l.texts, from, to, Kind::Items);
        delete_items(&mut l.chords, from, to, Kind::Items);
        for x in l.lines.iter_mut() {
            x.from = cut(x.from);
            x.to = cut(x.to);
        }
        l.lines.retain(|x| x.from < x.to);
        // A divisi loses the deleted bars; one wholly inside them goes.
        for d in l.divisi.iter_mut() {
            d.from = cut(d.from);
            d.to = cut(d.to);
        }
        l.divisi.retain(|d| d.from < d.to);
        // (Two that now meet stay two: "unis." and "div." at one place.)
    }
    m.length = m.length - gap;
}

/// Bar repeats and slashes typed into the barline popover: "%" (or
/// "repeat") the bar before, "%2" / "%4" (or "repeat 2", "repeat 4") two or
/// four bars, "slash" (or "slashes", "/") rhythm slashes; "normal" (or
/// "no repeat", "notes") writes the music again. `Some(None)` for that.
pub fn parse_bar_style(text: &str) -> Option<Option<LineKind>> {
    let t = text.trim().to_lowercase();
    Some(match t.as_str() {
        "%" | "repeat" | "repeat bar" | "bar repeat" | "simile" | "%1" | "repeat 1" => Some(LineKind::BarRepeat(1)),
        "%2" | "repeat 2" | "repeat 2 bars" | "2 bar repeat" => Some(LineKind::BarRepeat(2)),
        "%4" | "repeat 4" | "repeat 4 bars" | "4 bar repeat" => Some(LineKind::BarRepeat(4)),
        "/" | "slash" | "slashes" | "rhythm slashes" => Some(LineKind::Slash),
        "normal" | "no repeat" | "notes" | "no slashes" | "unrepeat" => None,
        _ => return None,
    })
}

/// Bars written as repeats keep the music they repeat: each bar of a
/// `BarRepeat(n)` run is a copy of the bar `n` before it (every voice),
/// renewed where it differs. Bars of another length are left alone.
/// Returns whether anything changed.
pub fn sync_bar_repeats(m: &mut Movement, ids: &mut Ids) -> bool {
    let starts = bar_starts(m);
    let mut changed = false;
    for li in 0..m.lanes.len() {
        let runs: Vec<(Frac, Frac, usize)> = m.lanes[li].lines.iter().filter_map(|l| match l.kind { LineKind::BarRepeat(n) => Some((l.from, l.to, n.max(1) as usize)), _ => None }).collect();
        for (from, to, n) in runs {
            for (bi, &b) in starts.iter().enumerate().filter(|(_, b)| **b >= from && **b < to) {
                let Some(&src) = bi.checked_sub(n).and_then(|k| starts.get(k)) else { continue };
                let len = bar_length(m, b);
                if bar_length(m, src) != len {
                    continue;
                }
                for v in m.lanes[li].voices.iter_mut() {
                    let want = crate::slice_range(&v.events, src, src + len);
                    let have = crate::slice_range(&v.events, b, b + len);
                    if same_music(&want, &have) {
                        continue;
                    }
                    let r = crate::paste_events(&v.events, &want, b, len, v.index == 1, ids);
                    v.events = std::sync::Arc::new(r.events);
                    v.tuplets.retain(|t| t.start < b || t.start >= b + len);
                    let copies: Vec<_> = v.tuplets.iter().filter(|t| t.start >= src && t.start < src + len).map(|t| corinzia_model::Tuplet { start: t.start - src + b, ..*t }).collect();
                    v.tuplets.extend(copies);
                    v.tuplets.sort_by_key(|t| t.start);
                    changed = true;
                }
            }
        }
    }
    changed
}

/// The same notes and marks, ids aside (times from each bar's start).
fn same_music(a: &[Event], b: &[Event]) -> bool {
    let key = |e: &Event| (e.start, e.duration, e.heads.iter().map(|h| (h.pitch, h.tie)).collect::<Vec<_>>(), e.articulations, e.spans, e.dynamic, e.graces.iter().map(|g| g.heads.iter().map(|h| h.pitch).collect::<Vec<_>>()).collect::<Vec<_>>());
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| key(x) == key(y))
}

// ---------------------------------------------------------------- rests --
/// Each bar's start, length and where its beats count from (a pickup's
/// missing beginning), and its beat: as the engraver measures them.
fn rest_bars(m: &Movement) -> Vec<(Frac, Frac, Frac, Frac)> {
    let mut out = Vec::new();
    let mut at = Frac::ZERO;
    while at < m.length && out.len() < 100_000 {
        let cur = m.meter.iter().rfind(|x| x.at <= at);
        let (mut num, mut den) = cur.map(|x| (x.num.max(1), x.den.max(1))).unwrap_or((4, 4));
        let mut len = Frac::new(num, den);
        let mut phase = Frac::ZERO;
        if let Some(pm) = cur.filter(|x| x.pickup) {
            if let Some(next) = m.meter.iter().find(|x| x.at > pm.at && !x.pickup) {
                (num, den) = (next.num.max(1), next.den.max(1));
                let full = Frac::new(num, den);
                phase = if full > len { full - len } else { Frac::ZERO };
            }
        }
        if let Some(next) = m.meter.iter().find(|x| x.at > at && x.at < at + len) {
            len = next.at - at;
        }
        len = len.min(m.length - at);
        let beat = if den >= 8 && num % 3 == 0 && num > 3 { Frac::new(3, den) } else { Frac::new(1, den) };
        out.push((at, len, phase, beat));
        at = at + len;
    }
    out
}

/// Notes and rests as they are written, each its own: never across a
/// barline, and inside a bar cut into the values the engraver writes. A
/// note's pieces are tied; a rest's follow the meter's rules (each starts
/// on a multiple of its value and none hides a beat; see
/// `decompose_rest`), a whole bar's rest staying one. What sits in a
/// tuplet, or is half of a two-note tremolo, is left as it is. Whether
/// anything changed.
pub fn split_written(m: &mut Movement, ids: &mut Ids) -> bool {
    use corinzia_score::score::span;
    let bars = rest_bars(m);
    let mut changed = false;
    for lane in m.lanes.iter_mut() {
        for v in lane.voices.iter_mut() {
            let in_tuplet = |a: Frac, b: Frac| v.tuplets.iter().any(|t| t.start < b && a < t.end());
            // (Where two-note tremolos end: their second halves start there.)
            let trem_ends: Vec<Frac> = v.events.iter().filter(|o| o.spans & span::TREM_PAIR != 0).map(|o| o.end()).collect();
            let pieces = |e: &Event| -> Option<Vec<(Frac, Frac)>> {
                if in_tuplet(e.start, e.end()) || e.spans & span::TREM_PAIR != 0 || trem_ends.contains(&e.start) {
                    return None;
                }
                // Only the bars it overlaps (they run on, in order): each
                // edit splits every voice, so a long score must not cost
                // bars × notes.
                let near = &bars[bars.partition_point(|x| x.0 + x.1 <= e.start)..bars.partition_point(|x| x.0 < e.end())];
                let p = if e.is_rest() { rest_pieces(near, e.start, e.end()) } else { note_pieces(near, e.start, e.end()) };
                (p.len() > 1).then_some(p)
            };
            let cut: Vec<Option<Vec<(Frac, Frac)>>> = v.events.iter().map(pieces).collect();
            if cut.iter().all(Option::is_none) {
                continue;
            }
            let mut out = Vec::with_capacity(v.events.len() + 4);
            for (e, p) in v.events.iter().zip(cut) {
                let Some(p) = p else {
                    out.push(e.clone());
                    continue;
                };
                let n = p.len();
                // What goes on to the next note (a glissando, letting it
                // ring) stays with the last piece; the rest with the first.
                let onward = span::GLISS | span::WAVY | span::LET_RING;
                for (k, (start, duration)) in p.into_iter().enumerate() {
                    let mut piece = e.clone();
                    piece.start = start;
                    piece.duration = duration;
                    if k > 0 {
                        piece.id = ids.next();
                        piece.dynamic = None;
                        piece.lyrics.clear();
                        piece.articulations = 0;
                        piece.graces.clear();
                        piece.fingering.clear();
                        piece.strings.clear();
                        piece.spans &= span::STROKES;
                        for h in piece.heads.iter_mut() {
                            h.id = ids.next();
                        }
                    }
                    if k + 1 < n {
                        piece.spans &= !onward;
                        // Tied on into the next piece.
                        for h in piece.heads.iter_mut() {
                            h.tie = true;
                        }
                    } else {
                        piece.spans |= e.spans & onward;
                    }
                    out.push(piece);
                }
            }
            v.events = std::sync::Arc::new(out);
            changed = true;
        }
    }
    changed
}

/// A note over `[a, b)` cut at barlines and into written values.
fn note_pieces(bars: &[(Frac, Frac, Frac, Frac)], a: Frac, b: Frac) -> Vec<(Frac, Frac)> {
    let mut out = Vec::new();
    for &(start, len, _, _) in bars {
        let (x, y) = (a.max(start), b.min(start + len));
        if x >= y {
            continue;
        }
        let mut t = x;
        for nv in corinzia_score::values::decompose(y - x) {
            let d = nv.length().min(y - t);
            if d <= Frac::ZERO {
                break;
            }
            out.push((t, d));
            t = t + d;
        }
        if t < y {
            // (A sliver too short to write joins the piece before it.)
            match out.last_mut() {
                Some(last) if last.0 >= x => last.1 = last.1 + (y - t),
                _ => out.push((t, y - t)),
            }
        }
    }
    // Past the last bar (the movement still growing): as it is.
    match out.last() {
        Some(&(s, d)) if s + d < b => out.push((s + d, b - s - d)),
        None => out.push((a, b - a)),
        _ => {}
    }
    out
}

/// A rest over `[a, b)` cut at barlines and by the meter.
fn rest_pieces(bars: &[(Frac, Frac, Frac, Frac)], a: Frac, b: Frac) -> Vec<(Frac, Frac)> {
    let mut out = Vec::new();
    for &(start, len, phase, beat) in bars {
        let (x, y) = (a.max(start), b.min(start + len));
        if x >= y {
            continue;
        }
        if x == start && y == start + len && phase.is_zero() {
            out.push((x, y - x));
            continue;
        }
        let mut t = x;
        for nv in corinzia_score::values::decompose_rest(x - start + phase, y - x, beat) {
            let d = nv.length().min(y - t);
            if d <= Frac::ZERO {
                break;
            }
            out.push((t, d));
            t = t + d;
        }
        if t < y {
            out.push((t, y - t));
        }
    }
    if out.is_empty() {
        out.push((a, b - a));
    }
    out
}
