//! Chord diagrams, figured bass, Roman numerals and harp pedals as typed:
//! what they are made of (shared by the engraver and the exporters).

/// The chord name of a fret diagram's text: "Am7" as is; "Am7 x02010"
/// (a name and frets) the name only; frets alone have no name.
pub fn chord_name(text: &str) -> String {
    let t = text.trim();
    match t.rsplit_once(' ') {
        Some((name, frets)) if parse_frets(frets).is_some() => name.trim().to_string(),
        _ if parse_frets(t).is_some() => String::new(),
        _ => t.to_string(),
    }
}

/// Frets typed out, low E to high E: "x32010", "x-3-2-0-1-0", "8 10 10 9 8 8"
/// (x: not played). Six of them.
fn parse_frets(t: &str) -> Option<[i8; 6]> {
    let t = t.trim().to_lowercase();
    let tokens: Vec<&str> = if t.contains([' ', ',', '-']) { t.split([' ', ',', '-']).filter(|s| !s.is_empty()).collect() } else { t.split("").filter(|s| !s.is_empty()).collect() };
    if tokens.len() != 6 {
        return None;
    }
    let mut out = [0i8; 6];
    for (k, s) in tokens.iter().enumerate() {
        out[k] = if *s == "x" { -1 } else { s.parse::<i8>().ok().filter(|f| (0..=24).contains(f))? };
    }
    Some(out)
}

/// A guitar chord's shape, low E to high E (-1: not played, 0: open):
/// typed out, else the common open shape, else a barre on the sixth or
/// fifth string, whichever is lower on the neck.
pub fn fret_shape(text: &str) -> Option<[i8; 6]> {
    let t = text.trim();
    if let Some(f) = t.rsplit_once(' ').and_then(|(_, f)| parse_frets(f)).or_else(|| parse_frets(t)) {
        return Some(f);
    }
    let t = t.replace('♯', "#").replace('♭', "b").replace('°', "dim").replace('ø', "m7b5").replace('Δ', "maj7");
    let t = t.split('/').next().unwrap_or("");
    let mut chars = t.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let base = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest: String = chars.collect();
    let (alter, quality) = if let Some(q) = rest.strip_prefix('#') { (1, q) } else if let Some(q) = rest.strip_prefix('b') { (-1, q) } else { (0, rest.as_str()) };
    let root = (base + alter + 12) % 12;
    let q = match quality {
        "" | "maj" | "M" => "",
        "m" | "min" | "-" => "m",
        "7" | "dom7" => "7",
        "m7" | "min7" | "-7" => "m7",
        "maj7" | "M7" | "ma7" => "maj7",
        "dim" | "o" => "dim",
        "m7b5" | "min7b5" => "m7b5",
        "sus4" | "sus" => "sus4",
        q if q.starts_with("maj") => "maj7",
        q if q.starts_with('m') => "m",
        _ => "",
    };
    const OPEN: [(&str, [i8; 6]); 22] = [
        ("C", [-1, 3, 2, 0, 1, 0]),
        ("A", [-1, 0, 2, 2, 2, 0]),
        ("G", [3, 2, 0, 0, 0, 3]),
        ("E", [0, 2, 2, 1, 0, 0]),
        ("D", [-1, -1, 0, 2, 3, 2]),
        ("Am", [-1, 0, 2, 2, 1, 0]),
        ("Em", [0, 2, 2, 0, 0, 0]),
        ("Dm", [-1, -1, 0, 2, 3, 1]),
        ("C7", [-1, 3, 2, 3, 1, 0]),
        ("A7", [-1, 0, 2, 0, 2, 0]),
        ("G7", [3, 2, 0, 0, 0, 1]),
        ("E7", [0, 2, 0, 1, 0, 0]),
        ("D7", [-1, -1, 0, 2, 1, 2]),
        ("B7", [-1, 2, 1, 2, 0, 2]),
        ("Am7", [-1, 0, 2, 0, 1, 0]),
        ("Em7", [0, 2, 0, 0, 0, 0]),
        ("Dm7", [-1, -1, 0, 2, 1, 1]),
        ("Cmaj7", [-1, 3, 2, 0, 0, 0]),
        ("Amaj7", [-1, 0, 2, 1, 2, 0]),
        ("Dmaj7", [-1, -1, 0, 2, 2, 2]),
        ("Fmaj7", [-1, -1, 3, 2, 1, 0]),
        ("Gmaj7", [3, 2, 0, 0, 0, 2]),
    ];
    let names = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    let key = format!("{}{q}", names[root as usize]);
    if let Some((_, f)) = OPEN.iter().find(|(n, _)| *n == key) {
        return Some(*f);
    }
    // Barre shapes: on the sixth string (E shape) or the fifth (A shape).
    let e: [i8; 6] = match q {
        "m" => [0, 2, 2, 0, 0, 0],
        "7" => [0, 2, 0, 1, 0, 0],
        "m7" => [0, 2, 0, 0, 0, 0],
        "sus4" => [0, 2, 2, 2, 0, 0],
        _ => [0, 2, 2, 1, 0, 0],
    };
    let a: [i8; 6] = match q {
        "m" => [-1, 0, 2, 2, 1, 0],
        "7" => [-1, 0, 2, 0, 2, 0],
        "m7" => [-1, 0, 2, 0, 1, 0],
        "maj7" => [-1, 0, 2, 1, 2, 0],
        "dim" => [-1, 0, 1, 2, 1, -1],
        "m7b5" => [-1, 0, 1, 0, 1, -1],
        "sus4" => [-1, 0, 2, 2, 3, 0],
        _ => [-1, 0, 2, 2, 2, 0],
    };
    let (re, ra) = ((root - 4 + 12) % 12, (root - 9 + 12) % 12);
    let only_a = matches!(q, "maj7" | "dim" | "m7b5");
    let (shape, r) = if !only_a && (re <= ra || re == 0) { (e, re) } else { (a, if ra == 0 { 12 } else { ra }) };
    let r = if r == 0 { 12 } else { r };
    Some(shape.map(|f| if f < 0 { -1 } else { f + r }))
}

/// A harp's pedals, D C B | E F G A: -1 flat (raised), 0 natural, 1 sharp
/// (lowered). Typed as notes ("D C# Bb | E F G A", in that order) or as
/// marks ("^-v|v--^": ^ flat, - natural, v sharp).
pub fn harp_pedals(text: &str) -> Option<[i8; 7]> {
    let t = text.trim();
    let marks: Vec<char> = t.chars().filter(|c| !c.is_whitespace() && *c != '|').collect();
    if marks.len() == 7 && marks.iter().all(|c| matches!(c, '^' | '-' | 'v' | 'V')) {
        let mut out = [0i8; 7];
        for (k, c) in marks.iter().enumerate() {
            out[k] = match c {
                '^' => -1,
                '-' => 0,
                _ => 1,
            };
        }
        return Some(out);
    }
    let notes: Vec<&str> = t.split([' ', '|', ',']).filter(|s| !s.is_empty()).collect();
    if notes.len() != 7 {
        return None;
    }
    let order = ['D', 'C', 'B', 'E', 'F', 'G', 'A'];
    let mut out = [0i8; 7];
    for (k, n) in notes.iter().enumerate() {
        let mut cs = n.chars();
        if cs.next()?.to_ascii_uppercase() != order[k] {
            return None;
        }
        out[k] = match cs.as_str() {
            "" | "n" | "♮" => 0,
            "#" | "♯" => 1,
            "b" | "♭" => -1,
            _ => return None,
        };
    }
    Some(out)
}

/// Figured bass as typed: figures from the top down, split by spaces or
/// "/"; "#", "b", "n" (or ♯ ♭ ♮) for accidentals, "+" a raised figure.
pub fn figures(text: &str) -> Vec<String> {
    text.split([' ', '/']).filter(|s| !s.is_empty()).map(|f| f.replace('#', "♯").replace('b', "♭").replace('n', "♮")).collect()
}

/// A Roman numeral split into the numeral (with its quality) and its
/// figures stacked after it: "V7" -> ("V", ["7"]), "ii6/5" -> ("ii",
/// ["6", "5"]), "I64" -> ("I", ["6", "4"]), "viiø7" -> ("viiø", ["7"]).
pub fn roman(text: &str) -> (String, Vec<String>) {
    let t = text.trim();
    let split = t.find(|c: char| c.is_ascii_digit()).unwrap_or(t.len());
    let (numeral, figs) = t.split_at(split);
    let figs: Vec<String> = if figs.contains('/') {
        figs.split('/').map(String::from).collect()
    } else if figs.len() == 2 && figs.chars().all(|c| c.is_ascii_digit()) && figs != "11" && figs != "13" {
        figs.chars().map(String::from).collect()
    } else if figs.is_empty() {
        vec![]
    } else {
        vec![figs.to_string()]
    };
    (numeral.replace("o7", "°7").replace('o', "°"), figs)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_pedals_figures_and_numerals_from_text() {
        assert_eq!(fret_shape("C"), Some([-1, 3, 2, 0, 1, 0]));
        assert_eq!(fret_shape("Am7"), Some([-1, 0, 2, 0, 1, 0]));
        // F: a barre at the first fret (E shape); Bb: at the first fret (A shape).
        assert_eq!(fret_shape("F"), Some([1, 3, 3, 2, 1, 1]));
        assert_eq!(fret_shape("Bb"), Some([-1, 1, 3, 3, 3, 1]));
        assert_eq!(fret_shape("C#m"), Some([-1, 4, 6, 6, 5, 4]));
        assert_eq!(fret_shape("G x x 0 0 3 3"), None.or(fret_shape("G")));
        assert_eq!(fret_shape("x32010"), Some([-1, 3, 2, 0, 1, 0]));
        assert_eq!(fret_shape("Cadd9 x32030"), Some([-1, 3, 2, 0, 3, 0]));
        assert_eq!(chord_name("Cadd9 x32030"), "Cadd9");
        assert_eq!(harp_pedals("D C# Bb | E F G A"), Some([0, 1, -1, 0, 0, 0, 0]));
        assert_eq!(harp_pedals("^-v|v--^"), Some([-1, 0, 1, 1, 0, 0, -1]));
        assert_eq!(harp_pedals("C D"), None);
        assert_eq!(figures("6 4"), ["6", "4"]);
        assert_eq!(figures("7/#"), ["7", "♯"]);
        assert_eq!(roman("V7"), ("V".into(), vec!["7".into()]));
        assert_eq!(roman("ii6/5"), ("ii".into(), vec!["6".into(), "5".into()]));
        assert_eq!(roman("I64"), ("I".into(), vec!["6".into(), "4".into()]));
        assert_eq!(roman("viio7").0, "vii°");
    }
}
