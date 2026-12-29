//! LilyPond import: a `.ly` file becomes a Corinzia [`Project`] with one
//! movement, read straight into the model (no other format between).
//!
//! What comes across (LilyPond is a programming language; this reads the
//! music people type and what Corinzia's LilyPond export writes):
//! * variables (`melody = \relative c' { … }` and `\melody`), `\header`,
//!   `\score`, `\book`;
//! * staves, `\new Staff = "name" \with { instrumentName = … }`, piano and
//!   grand staves (one player, a staff each), staff groups and choir staves;
//! * voices: `\new Voice`, `<< { … } \\ { … } >>`, `\change Staff`;
//! * notes, rests (`r`, bar rests `R1*4`), spacers (`s`, `\skip`), chords,
//!   `q`, ties, absolute pitches, `\relative`, `\fixed`, `\transpose`,
//!   Dutch and English note names, durations with dots and `*n/m`,
//!   `\breve`, `\longa`;
//! * `\tuplet`, `\times`, `\grace`, `\acciaccatura`, `\appoggiatura`,
//!   `\slashedGrace`, `\repeat volta` (with `\alternative`), `unfold`,
//!   `percent` and `tremolo`;
//! * `\clef`, `\key`, `\time` (with beam groups), `\partial`, `\tempo`,
//!   `\bar`, `\mark`, `\segnoMark`, `\codaMark`, `\textEndMark`, volta
//!   brackets (`repeatCommands`), `\break`, `\pageBreak`, `\ottava`;
//! * articulations, ornaments, fermatas, bowings, fingering, tremolos,
//!   dynamics, hairpins (`\<`, `\>`, `\!`, `\cresc`, `\dim`), slurs,
//!   glissandos, let ring, arpeggios, breath marks, caesuras, pedals,
//!   trill lines, texts (`^"…"`, `_\markup …`);
//! * lyrics: `\addlyrics`, `\lyricsto`, and lyrics timed by their own
//!   durations under a staff (as the export writes them);
//! * chord symbols (`\new ChordNames \chordmode { … }`).
//!
//! Scheme, layout and paper settings are passed over.

use super::*;
use corinzia_model::{DivisiSpan, Interval, SymbolKind};
use std::collections::HashMap;

/// Reads a LilyPond file's text.
pub fn lilypond_str(src: &str) -> Result<Project, String> {
    let toks = expand(lex(src)?)?;
    let mut r = Reader { toks, ..Default::default() };
    r.top()?;
    r.finish()
}

// ---------------------------------------------------------------- tokens

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Open,
    Close,
    SimOpen,
    SimClose,
    Lt,
    Gt,
    /// `\\` between voices.
    Sep,
    Bar,
    Eq,
    Cmd(String),
    Str(String),
    Word(String),
    Scheme(String),
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let n = c.len();
    while i < n {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '%' => {
                if c.get(i + 1) == Some(&'{') {
                    i += 2;
                    while i + 1 < n && !(c[i] == '%' && c[i + 1] == '}') {
                        i += 1;
                    }
                    i += 2;
                } else {
                    while i < n && c[i] != '\n' {
                        i += 1;
                    }
                }
            }
            '"' => {
                let (s, next) = string_at(&c, i)?;
                out.push(Tok::Str(s));
                i = next;
            }
            '{' => {
                out.push(Tok::Open);
                i += 1;
            }
            '}' => {
                out.push(Tok::Close);
                i += 1;
            }
            '<' if c.get(i + 1) == Some(&'<') => {
                out.push(Tok::SimOpen);
                i += 2;
            }
            '>' if c.get(i + 1) == Some(&'>') => {
                out.push(Tok::SimClose);
                i += 2;
            }
            '<' => {
                out.push(Tok::Lt);
                i += 1;
            }
            '>' => {
                out.push(Tok::Gt);
                i += 1;
            }
            '|' => {
                out.push(Tok::Bar);
                i += 1;
            }
            '=' => {
                out.push(Tok::Eq);
                i += 1;
            }
            '#' => {
                let start = i;
                i += 1;
                while i < n && matches!(c[i], '#' | '\'' | '`') {
                    i += 1;
                }
                if i < n && c[i] == '(' {
                    let mut depth = 0;
                    while i < n {
                        match c[i] {
                            '(' => depth += 1,
                            ')' => {
                                depth -= 1;
                                if depth == 0 {
                                    i += 1;
                                    break;
                                }
                            }
                            '"' => {
                                i = string_at(&c, i)?.1;
                                continue;
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                } else if i < n && c[i] == '"' {
                    i = string_at(&c, i)?.1;
                } else {
                    while i < n && !c[i].is_whitespace() && !matches!(c[i], '{' | '}' | '"' | '<' | '>') {
                        i += 1;
                    }
                }
                out.push(Tok::Scheme(c[start + 1..i.min(n)].iter().collect()));
            }
            '\\' => {
                let next = c.get(i + 1).copied().unwrap_or(' ');
                if next == '\\' {
                    out.push(Tok::Sep);
                    i += 2;
                } else if next.is_ascii_alphabetic() {
                    let start = i + 1;
                    i += 1;
                    while i < n && (c[i].is_ascii_alphabetic() || (matches!(c[i], '-' | '_') && c.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic()))) {
                        i += 1;
                    }
                    out.push(Tok::Cmd(c[start..i].iter().collect()));
                } else {
                    out.push(Tok::Cmd(next.to_string()));
                    i += 2;
                }
            }
            _ => {
                let start = i;
                while i < n {
                    let x = c[i];
                    if matches!(x, '-' | '^' | '_') && c.get(i + 1) == Some(&'>') {
                        i += 2;
                        continue;
                    }
                    if x.is_whitespace() || matches!(x, '{' | '}' | '"' | '%' | '\\' | '|' | '#' | '=' | '<' | '>') {
                        break;
                    }
                    i += 1;
                }
                if i == start {
                    i += 1; // (cannot happen: every stop character is handled above)
                    continue;
                }
                out.push(Tok::Word(c[start..i].iter().collect()));
            }
        }
    }
    Ok(out)
}

/// A string starting at `i` (the quote): its text and the index after it.
fn string_at(c: &[char], i: usize) -> Result<(String, usize), String> {
    let mut s = String::new();
    let mut j = i + 1;
    while j < c.len() {
        match c[j] {
            '"' => return Ok((s, j + 1)),
            '\\' if j + 1 < c.len() => {
                s.push(match c[j + 1] {
                    'n' => '\n',
                    't' => '\t',
                    x => x,
                });
                j += 2;
            }
            x => {
                s.push(x);
                j += 1;
            }
        }
    }
    Err("a string is not closed".into())
}

/// Top-level assignments (`name = …`) taken out and their uses (`\name`)
/// put in their place.
fn expand(toks: Vec<Tok>) -> Result<Vec<Tok>, String> {
    let mut vars: HashMap<String, Vec<Tok>> = HashMap::new();
    let mut body = Vec::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < toks.len() {
        if depth == 0 {
            if let (Tok::Word(w) | Tok::Str(w), Some(Tok::Eq)) = (&toks[i], toks.get(i + 1)) {
                let (value, next) = value_at(&toks, i + 2, &vars);
                vars.insert(w.clone(), value);
                i = next;
                continue;
            }
        }
        match toks[i] {
            Tok::Open | Tok::SimOpen => depth += 1,
            Tok::Close | Tok::SimClose => depth -= 1,
            _ => {}
        }
        body.push(toks[i].clone());
        i += 1;
    }
    fn subst(toks: &[Tok], vars: &HashMap<String, Vec<Tok>>, depth: usize, out: &mut Vec<Tok>) -> Result<(), String> {
        if depth > 32 {
            return Err("variables refer to each other without end".into());
        }
        for t in toks {
            match t {
                Tok::Cmd(name) if vars.contains_key(name) => subst(&vars[name], vars, depth + 1, out)?,
                _ => out.push(t.clone()),
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    subst(&body, &vars, 0, &mut out)?;
    Ok(out)
}

/// An assigned value from `i`: one token, or tokens up to and including
/// the first balanced block.
fn value_at(toks: &[Tok], mut i: usize, vars: &HashMap<String, Vec<Tok>>) -> (Vec<Tok>, usize) {
    let mut out = Vec::new();
    match toks.get(i) {
        Some(Tok::Str(_) | Tok::Scheme(_) | Tok::Word(_)) => return (vec![toks[i].clone()], i + 1),
        Some(Tok::Cmd(name)) if vars.contains_key(name) => return (vec![toks[i].clone()], i + 1),
        _ => {}
    }
    while i < toks.len() {
        let t = toks[i].clone();
        i += 1;
        let opens = matches!(t, Tok::Open | Tok::SimOpen);
        out.push(t);
        if opens {
            let mut depth = 1;
            while i < toks.len() && depth > 0 {
                match toks[i] {
                    Tok::Open | Tok::SimOpen => depth += 1,
                    Tok::Close | Tok::SimClose => depth -= 1,
                    _ => {}
                }
                out.push(toks[i].clone());
                i += 1;
            }
            break;
        }
    }
    (out, i)
}

// ---------------------------------------------------------------- what is read

/// A note, rest or chord as read.
#[derive(Clone)]
struct Ev {
    id: Id,
    start: Frac,
    dur: Frac,
    heads: Vec<Head>,
    rest: bool,
    arts: u32,
    dynamic: Option<u8>,
    spans: u16,
    graces: Vec<Grace>,
    fingering: Vec<u8>,
    lyrics: Vec<Lyric>,
    /// Slurs ended here (how many).
    slur_ends: usize,
    /// Notes in a slur after its first (no syllable of their own).
    melisma: bool,
}

impl Default for Ev {
    fn default() -> Self {
        Ev { id: 0, start: Frac::ZERO, dur: Frac::ZERO, heads: vec![], rest: false, arts: 0, dynamic: None, spans: 0, graces: vec![], fingering: vec![], lyrics: vec![], slur_ends: 0, melisma: false }
    }
}

#[derive(Default)]
struct VoiceRead {
    name: Option<String>,
    events: Vec<Ev>,
    tuplets: Vec<Tuplet>,
    /// Graces waiting for their note.
    graces: Vec<Grace>,
    /// Slurs open: (event, direction, number given with `\=`).
    open_slurs: Vec<(Id, i8, Option<String>)>,
    /// A hairpin is open (a dynamic ends it).
    hairpin: bool,
}

/// Something of the whole movement (or a staff's clef and words) at a time.
#[derive(Clone, Debug)]
enum Global {
    Key(i32, bool),
    Time { num: i64, den: i64, beams: [u8; 8], common: bool, hidden: bool },
    Partial(Frac),
    Tempo { text: String, bpm: Option<f64>, hidden: bool },
    Bar(BarKind),
    Mark,
    Nav(Nav),
    Volta(String),
    VoltaEnd,
    Break(bool),
}

#[derive(Default)]
struct StaffRead {
    part: usize,
    name: Option<String>,
    clef: Option<String>,
    clefs: Vec<(Frac, String)>,
    texts: Vec<(Frac, String, bool)>,
    chords: Vec<(Frac, String)>,
    lines: Vec<(Frac, Frac, LineKind)>,
    open_lines: Vec<(Frac, LineKind)>,
    size: f32,
    /// A divided section's k-th division staff (named "…-div<k>"); 0 for none.
    division: u8,
    voices: Vec<VoiceRead>,
    globals: Vec<(Frac, Global)>,
}

#[derive(Default)]
struct PartRead {
    name: String,
    abbr: String,
}

/// A line of lyrics: its syllables, and what they go under.
struct LyricLine {
    to: LyricsTo,
    syllables: Vec<Syllable>,
}

enum LyricsTo {
    /// One by one under a voice's notes (by name, or a staff's first voice).
    Voice(String),
    Staff(usize),
    /// At their own times, under a staff's notes.
    Timed(usize),
}

#[derive(Clone)]
struct Syllable {
    text: String,
    at: Frac,
    hyphen: bool,
    extend: bool,
    /// `_`: a note with no syllable.
    skip: bool,
}

impl Default for Syllable {
    fn default() -> Self {
        Syllable { text: String::new(), at: Frac::ZERO, hyphen: false, extend: false, skip: false }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Lang {
    #[default]
    Dutch,
    English,
}


/// Where a voice's music is being read.
#[derive(Clone)]
struct Cur {
    t: Frac,
    staff: usize,
    voice: usize,
    /// The staff its notes are written on (`\change Staff`).
    on: usize,
    /// `\relative`: the last pitch (diatonic, C4 = 28).
    rel: Option<i32>,
    /// `\fixed`: octaves added.
    fixed: i32,
    transpose: Interval,
    /// The last written length (whole notes) and its value.
    len: Frac,
    base: i32,
    dots: u8,
    /// Tuplets around: sounding over written.
    scale: Frac,
    chord: Vec<Pitch>,
    grace: Option<(bool, bool)>, // (slash, slur)
    /// A direction given for what follows (`^`, `_`, `-`).
    dir: i8,
    cue: bool,
    beams_off: bool,
    in_beam: bool,
    /// The last event (index in its voice) post-events go on.
    last: Option<usize>,
    /// Where the last note, rest or spacer starts (words go there).
    at: Frac,
    /// The last thing read was a grace note.
    last_grace: bool,
    /// `-\tweak style #'zigzag`: the next glissando is wavy.
    zigzag: bool,
    /// `\=n`: the number of the next slur mark.
    slur_no: Option<String>,
}

impl Cur {
    fn new(staff: usize, voice: usize) -> Cur {
        Cur {
            t: Frac::ZERO,
            staff,
            voice,
            on: staff,
            rel: None,
            fixed: 0,
            transpose: Interval::default(),
            len: Frac::new(1, 4),
            base: 4,
            dots: 0,
            scale: Frac::int(1),
            chord: vec![],
            grace: None,
            dir: 0,
            cue: false,
            beams_off: false,
            in_beam: false,
            last: None,
            at: Frac::ZERO,
            last_grace: false,
            zigzag: false,
            slur_no: None,
        }
    }
}

#[derive(Default)]
struct Reader {
    toks: Vec<Tok>,
    i: usize,
    lang: Lang,
    p: Project,
    header: BTreeMap<String, String>,
    parts: Vec<PartRead>,
    staves: Vec<StaffRead>,
    lyrics: Vec<LyricLine>,
    /// Named lyrics contexts: the staff each sits under.
    lyrics_staves: BTreeMap<String, usize>,
    /// Chord symbols waiting for the next staff.
    chords: Vec<Vec<(Frac, String)>>,
    slurs: Vec<Slur>,
    cross: Vec<(Id, i8)>,
    /// `\once \omit` for the next time signature or tempo mark.
    omit_time: bool,
    omit_tempo: bool,
    /// `\override ChordName.text = \markup …` for the next chord.
    chord_text: Option<String>,
    /// `\numericTimeSignature`: 4/4 and 2/2 written as numbers.
    numeric: bool,
}

fn real(f: Frac) -> f64 {
    f.num as f64 / f.den as f64
}

// ---------------------------------------------------------------- reading

impl Reader {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i)
    }
    fn peek_at(&self, k: usize) -> Option<&Tok> {
        self.toks.get(self.i + k)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.i).cloned();
        self.i += 1;
        t
    }
    fn is_cmd(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Tok::Cmd(c)) if c == name)
    }
    /// Passes over one block (`{ … }`, `<< … >>`) or one token.
    fn skip_one(&mut self) {
        match self.next() {
            Some(Tok::Open | Tok::SimOpen) => {
                let mut depth = 1;
                while depth > 0 {
                    match self.next() {
                        Some(Tok::Open | Tok::SimOpen) => depth += 1,
                        Some(Tok::Close | Tok::SimClose) => depth -= 1,
                        None => return,
                        _ => {}
                    }
                }
            }
            Some(Tok::Cmd(c)) if c == "markup" => self.skip_one(),
            _ => {}
        }
    }
    /// Passes over an expression: commands and their block.
    fn skip_expr(&mut self) {
        while let Some(Tok::Cmd(_)) = self.peek() {
            self.i += 1;
            if matches!(self.peek(), Some(Tok::Open | Tok::SimOpen)) {
                break;
            }
        }
        self.skip_one();
    }
    /// A string, word, or `\markup …` as plain text.
    fn text(&mut self) -> String {
        match self.next() {
            Some(Tok::Str(s) | Tok::Word(s)) => s,
            Some(Tok::Cmd(c)) if c == "markup" => self.markup().0,
            Some(Tok::Scheme(s)) => s.trim_matches(['\'', '"']).to_string(),
            _ => String::new(),
        }
    }
    /// A markup's words, and whether it is italic.
    fn markup(&mut self) -> (String, bool) {
        let mut words: Vec<String> = Vec::new();
        let mut italic = false;
        let mut depth = 0;
        loop {
            match self.next() {
                Some(Tok::Open) => depth += 1,
                Some(Tok::Close) => {
                    depth -= 1;
                    if depth <= 0 {
                        break;
                    }
                }
                Some(Tok::Str(s) | Tok::Word(s)) => {
                    words.push(s);
                    if depth == 0 {
                        break;
                    }
                }
                Some(Tok::Cmd(c)) => {
                    match c.as_str() {
                        "italic" => italic = true,
                        // Commands taking a value before the text.
                        "fontsize" | "abs-fontsize" | "hspace" | "vspace" | "raise" | "lower" | "translate" | "with-color" | "override" | "pad-markup" | "magnify" | "with-url" => {
                            self.i += 1;
                        }
                        "musicglyph" => {
                            self.text();
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                Some(Tok::Scheme(_)) => {}
                None => break,
                _ => {
                    if depth == 0 {
                        self.i -= 1;
                        break;
                    }
                }
            }
        }
        (words.join(" "), italic)
    }
    /// `\with { … }`: its settings.
    fn with_block(&mut self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        if !self.is_cmd("with") {
            return out;
        }
        self.i += 1;
        if self.peek() != Some(&Tok::Open) {
            return out;
        }
        self.i += 1;
        let mut depth = 1;
        while depth > 0 {
            match self.next() {
                Some(Tok::Open) => depth += 1,
                Some(Tok::Close) => depth -= 1,
                Some(Tok::Word(k)) if depth == 1 && self.peek() == Some(&Tok::Eq) => {
                    self.i += 1;
                    let v = self.text();
                    out.insert(k, v);
                }
                Some(Tok::Cmd(c)) if c == "magnifyStaff" => {
                    if let Some(Tok::Scheme(s)) = self.next() {
                        out.insert("magnifyStaff".into(), s);
                    }
                }
                None => break,
                _ => {}
            }
        }
        out
    }
    fn header_block(&mut self) {
        if self.peek() != Some(&Tok::Open) {
            return;
        }
        self.i += 1;
        let mut depth = 1;
        while depth > 0 {
            match self.next() {
                Some(Tok::Open) => depth += 1,
                Some(Tok::Close) => depth -= 1,
                Some(Tok::Word(k)) if depth == 1 && self.peek() == Some(&Tok::Eq) => {
                    self.i += 1;
                    let v = self.text();
                    self.header.insert(k, v);
                }
                None => break,
                _ => {}
            }
        }
    }

    /// The file: settings, the header, scores and bare music.
    fn top(&mut self) -> Result<(), String> {
        while let Some(t) = self.peek().cloned() {
            match t {
                Tok::Cmd(c) => match c.as_str() {
                    "version" | "include" => {
                        self.i += 2;
                    }
                    "language" => {
                        self.i += 1;
                        let l = self.text();
                        self.lang = if l == "english" { Lang::English } else { Lang::Dutch };
                    }
                    "header" => {
                        self.i += 1;
                        self.header_block();
                    }
                    "paper" | "layout" | "midi" => {
                        self.i += 1;
                        self.skip_one();
                    }
                    "book" | "bookpart" | "score" => {
                        self.i += 1;
                        if self.peek() == Some(&Tok::Open) {
                            self.i += 1;
                            while !matches!(self.peek(), Some(Tok::Close) | None) {
                                match self.peek() {
                                    Some(Tok::Cmd(c)) if c == "header" => {
                                        self.i += 1;
                                        self.header_block();
                                    }
                                    Some(Tok::Cmd(c)) if matches!(c.as_str(), "layout" | "midi" | "paper") => {
                                        self.i += 1;
                                        self.skip_one();
                                    }
                                    Some(Tok::Cmd(c)) if c == "score" => self.top_one()?,
                                    _ => self.context(None)?,
                                }
                            }
                            self.i += 1;
                        }
                    }
                    "markup" => {
                        self.i += 1;
                        self.skip_one();
                    }
                    _ => self.context(None)?,
                },
                Tok::Scheme(_) | Tok::Bar | Tok::Word(_) | Tok::Str(_) if !self.music_starts() => {
                    self.i += 1;
                }
                _ => self.context(None)?,
            }
        }
        Ok(())
    }

    /// A nested `\score` (in a `\book`).
    fn top_one(&mut self) -> Result<(), String> {
        self.i += 1;
        if self.peek() == Some(&Tok::Open) {
            self.i += 1;
            while !matches!(self.peek(), Some(Tok::Close) | None) {
                match self.peek() {
                    Some(Tok::Cmd(c)) if matches!(c.as_str(), "layout" | "midi" | "paper" | "header") => {
                        let h = c == "header";
                        self.i += 1;
                        if h {
                            self.header_block();
                        } else {
                            self.skip_one();
                        }
                    }
                    _ => self.context(None)?,
                }
            }
            self.i += 1;
        }
        Ok(())
    }

    /// Whether music (a note, a block) starts here.
    fn music_starts(&self) -> bool {
        match self.peek() {
            Some(Tok::Open | Tok::SimOpen | Tok::Lt) => true,
            Some(Tok::Word(w)) => w.starts_with(|c: char| "abcdefgrRsq".contains(c)),
            _ => false,
        }
    }

    fn new_part(&mut self, with: &BTreeMap<String, String>) -> usize {
        self.parts.push(PartRead { name: with.get("instrumentName").cloned().unwrap_or_default(), abbr: with.get("shortInstrumentName").cloned().unwrap_or_default() });
        self.parts.len() - 1
    }

    fn new_staff(&mut self, part: Option<usize>, name: Option<String>, with: &BTreeMap<String, String>) -> usize {
        // A division's staff: the same player's as the staff before.
        let division = name.as_deref().and_then(|n| n.rsplit_once("-div")).and_then(|(_, k)| k.parse::<u8>().ok()).filter(|k| (2..=8).contains(k)).filter(|_| !self.staves.is_empty()).unwrap_or(0);
        let part = match part {
            Some(p) => p,
            None if division != 0 => self.staves.last().map_or(0, |s| s.part),
            None => self.new_part(with),
        };
        let size = with.get("magnifyStaff").and_then(|s| s.trim_start_matches('#').parse::<f32>().ok()).unwrap_or(1.0);
        self.staves.push(StaffRead { part, name, size, division, ..Default::default() });
        let s = self.staves.len() - 1;
        if !self.chords.is_empty() {
            self.staves[s].chords = self.chords.remove(0);
        }
        s
    }

    /// A context's name and settings after `\new Kind`: `= "name" \with { … }`.
    fn context_head(&mut self) -> (Option<String>, BTreeMap<String, String>) {
        let mut name = None;
        if self.peek() == Some(&Tok::Eq) {
            self.i += 1;
            name = Some(self.text());
        }
        let with = self.with_block();
        (name, with)
    }

    /// Contexts: staves, groups, lyrics, chord names; bare music is a staff.
    /// `part`: the grand staff they belong to.
    fn context(&mut self, part: Option<usize>) -> Result<(), String> {
        match self.peek().cloned() {
            Some(Tok::SimOpen) => {
                self.i += 1;
                while !matches!(self.peek(), Some(Tok::SimClose) | None) {
                    if self.peek() == Some(&Tok::Sep) {
                        self.i += 1;
                        continue;
                    }
                    self.context(part)?;
                }
                self.i += 1;
            }
            Some(Tok::Open) if self.braced_contexts() => {
                self.i += 1;
                while !matches!(self.peek(), Some(Tok::Close) | None) {
                    self.context(part)?;
                }
                self.i += 1;
            }
            Some(Tok::Cmd(c)) if c == "new" || c == "context" => {
                self.i += 1;
                let kind = match self.next() {
                    Some(Tok::Word(k)) => k,
                    _ => return Err("\\new without a context".into()),
                };
                let (name, with) = self.context_head();
                match kind.as_str() {
                    "Staff" | "RhythmicStaff" => {
                        let s = self.new_staff(part, name, &with);
                        self.staff_music(s)?;
                        self.add_lyrics_after(s);
                    }
                    "PianoStaff" | "GrandStaff" => {
                        let p = self.new_part(&with);
                        self.context(Some(p))?;
                    }
                    "Voice" | "CueVoice" => {
                        let s = self.new_staff(part, None, &with);
                        let v = self.new_voice(s, name);
                        let mut c = Cur::new(s, v);
                        self.music(&mut c)?;
                        self.add_lyrics_after(s);
                    }
                    "Lyrics" => {
                        // Below a staff, or below another verse of one.
                        let under = with
                            .get("alignBelowContext")
                            .and_then(|n| self.staff_named(n).or_else(|| self.lyrics_staves.get(n.as_str()).copied()))
                            .or_else(|| self.staves.len().checked_sub(1));
                        if let (Some(n), Some(s)) = (name, under) {
                            self.lyrics_staves.insert(n, s);
                        }
                        self.lyrics_context(under)?;
                    }
                    "ChordNames" => {
                        let chords = self.chord_block()?;
                        self.chords.push(chords);
                    }
                    "StaffGroup" | "ChoirStaff" | "Score" => self.context(part)?,
                    _ => self.skip_expr(),
                }
            }
            Some(Tok::Cmd(c)) if c == "addlyrics" => {
                if let Some(s) = self.staves.len().checked_sub(1) {
                    self.add_lyrics_after(s);
                } else {
                    self.i += 1;
                    self.skip_one();
                }
            }
            Some(Tok::Cmd(c)) if matches!(c.as_str(), "layout" | "midi" | "paper") => {
                self.i += 1;
                self.skip_one();
            }
            Some(Tok::Cmd(c)) if c == "header" => {
                self.i += 1;
                self.header_block();
            }
            Some(_) if self.music_starts() || matches!(self.peek(), Some(Tok::Cmd(_))) => {
                let s = self.new_staff(part, None, &BTreeMap::new());
                let v = self.new_voice(s, None);
                let mut c = Cur::new(s, v);
                self.music(&mut c)?;
                self.add_lyrics_after(s);
            }
            Some(_) => self.i += 1,
            None => {}
        }
        Ok(())
    }

    /// `{ \new Staff … \new Staff … }`: a block of contexts, not music.
    fn braced_contexts(&self) -> bool {
        matches!(self.peek_at(1), Some(Tok::Cmd(c)) if c == "new" || c == "context") && !matches!(self.peek_at(2), Some(Tok::Word(k)) if k == "Voice")
    }

    fn staff_named(&self, name: &str) -> Option<usize> {
        self.staves.iter().position(|s| s.name.as_deref() == Some(name))
    }

    fn new_voice(&mut self, staff: usize, name: Option<String>) -> usize {
        self.staves[staff].voices.push(VoiceRead { name, ..Default::default() });
        self.staves[staff].voices.len() - 1
    }

    /// A staff's music: one voice, or `<< … >>` of voices.
    fn staff_music(&mut self, s: usize) -> Result<(), String> {
        if self.peek() == Some(&Tok::SimOpen) {
            self.i += 1;
            while !matches!(self.peek(), Some(Tok::SimClose) | None) {
                match self.peek().cloned() {
                    Some(Tok::Sep) => self.i += 1,
                    Some(Tok::Cmd(c)) if (c == "new" || c == "context") && matches!(self.peek_at(1), Some(Tok::Word(k)) if k == "Voice" || k == "CueVoice") => {
                        self.i += 2;
                        let (name, _) = self.context_head();
                        let v = self.new_voice(s, name);
                        let mut c = Cur::new(s, v);
                        self.music(&mut c)?;
                    }
                    Some(Tok::Cmd(c)) if c == "new" || c == "context" => self.context(None)?,
                    _ => {
                        let v = self.new_voice(s, None);
                        let mut c = Cur::new(s, v);
                        self.music(&mut c)?;
                    }
                }
            }
            self.i += 1;
        } else if self.is_cmd("new") || self.is_cmd("context") {
            self.i += 2;
            let (name, _) = self.context_head();
            let v = self.new_voice(s, name);
            let mut c = Cur::new(s, v);
            self.music(&mut c)?;
        } else {
            let v = self.new_voice(s, None);
            let mut c = Cur::new(s, v);
            self.music(&mut c)?;
        }
        Ok(())
    }

    /// `\addlyrics { … }` after a staff's music (verse after verse).
    fn add_lyrics_after(&mut self, s: usize) {
        while self.is_cmd("addlyrics") {
            self.i += 1;
            if self.is_cmd("lyricmode") {
                self.i += 1;
            }
            let syllables = self.syllables(false);
            self.lyrics.push(LyricLine { to: LyricsTo::Staff(s), syllables });
        }
    }

    /// `\new Lyrics …`: `\lyricsto "voice" { … }`, else timed by their own
    /// durations under the staff above.
    fn lyrics_context(&mut self, under: Option<usize>) -> Result<(), String> {
        if self.peek() == Some(&Tok::SimOpen) {
            self.i += 1;
            while !matches!(self.peek(), Some(Tok::SimClose) | None) {
                self.lyrics_context(under)?;
            }
            self.i += 1;
            return Ok(());
        }
        if self.is_cmd("lyricsto") {
            self.i += 1;
            let voice = self.text();
            if self.is_cmd("lyricmode") {
                self.i += 1;
            }
            let syllables = self.syllables(false);
            self.lyrics.push(LyricLine { to: LyricsTo::Voice(voice), syllables });
            return Ok(());
        }
        if self.is_cmd("lyricmode") {
            self.i += 1;
        }
        let syllables = self.syllables(true);
        if let Some(s) = under {
            self.lyrics.push(LyricLine { to: LyricsTo::Timed(s), syllables });
        }
        Ok(())
    }

    /// A block of syllables (timed: with the time each starts).
    fn syllables(&mut self, _timed: bool) -> Vec<Syllable> {
        let mut out: Vec<Syllable> = Vec::new();
        if self.peek() != Some(&Tok::Open) {
            return out;
        }
        self.i += 1;
        let mut depth = 1;
        let mut t = Frac::ZERO;
        let mut len = Frac::new(1, 4);
        while depth > 0 {
            let Some(tok) = self.next() else { break };
            match tok {
                Tok::Open => depth += 1,
                Tok::Close => depth -= 1,
                Tok::Word(w) if w == "--" => {
                    if let Some(s) = out.last_mut() {
                        s.hyphen = true;
                    }
                }
                Tok::Word(w) if w == "__" => {
                    if let Some(s) = out.last_mut() {
                        s.extend = true;
                    }
                }
                Tok::Cmd(c) if c == "skip" => {
                    if let Some(Tok::Word(d)) = self.peek().cloned() {
                        self.i += 1;
                        if let Some((l, ..)) = duration(&d).0 {
                            t = t + l;
                        }
                    }
                }
                Tok::Cmd(c) if matches!(c.as_str(), "tweak" | "override" | "set") => {
                    self.property();
                }
                Tok::Cmd(c) if c == "markup" => {
                    let (text, _) = self.markup();
                    self.syllable(&mut out, text, None, &mut t, &mut len);
                }
                Tok::Str(s) => {
                    let d = match self.peek() {
                        Some(Tok::Word(w)) if w.starts_with(|c: char| c.is_ascii_digit()) => {
                            let w = w.clone();
                            self.i += 1;
                            duration(&w).0.map(|x| x.0)
                        }
                        _ => None,
                    };
                    self.syllable(&mut out, s, d, &mut t, &mut len);
                }
                Tok::Word(w) => {
                    // A word with its duration after it ("Glo4").
                    let cut = w.char_indices().rev().take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | '*' | '/')).last().map(|(k, _)| k);
                    let (text, d) = match cut {
                        Some(k) if k > 0 && w[k..].starts_with(|c: char| c.is_ascii_digit()) => (w[..k].to_string(), duration(&w[k..]).0.map(|x| x.0)),
                        _ => (w.clone(), None),
                    };
                    if text == "_" {
                        out.push(Syllable { skip: true, at: t, ..Default::default() });
                        if let Some(d) = d {
                            len = d;
                        }
                        t = t + len;
                    } else {
                        self.syllable(&mut out, text.replace('~', "‿"), d, &mut t, &mut len);
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn syllable(&mut self, out: &mut Vec<Syllable>, text: String, d: Option<Frac>, t: &mut Frac, len: &mut Frac) {
        if let Some(d) = d {
            *len = d;
        }
        out.push(Syllable { text, at: *t, ..Default::default() });
        *t = *t + *len;
    }

    /// `\chordmode { … }`: chord symbols with their times.
    fn chord_block(&mut self) -> Result<Vec<(Frac, String)>, String> {
        if self.is_cmd("chordmode") || self.is_cmd("chords") {
            self.i += 1;
        }
        let mut out = Vec::new();
        if self.peek() != Some(&Tok::Open) {
            return Ok(out);
        }
        self.i += 1;
        let mut depth = 1;
        let mut t = Frac::ZERO;
        let mut len = Frac::new(1, 4);
        while depth > 0 {
            let Some(tok) = self.next() else { break };
            match tok {
                Tok::Open => depth += 1,
                Tok::Close => depth -= 1,
                Tok::Cmd(c) if c == "once" => {}
                Tok::Cmd(c) if matches!(c.as_str(), "override" | "set" | "tweak") => self.property(),
                Tok::Word(w) => {
                    let skip = w.starts_with(['s', 'r']);
                    let (name, rest) = if skip { (None, &w[1..]) } else { self.pitch_name(&w) };
                    let rest = rest.trim_start_matches(['\'', ',']);
                    let (d, rest) = duration(rest);
                    if let Some((l, ..)) = d {
                        len = l;
                    }
                    if let Some((step, alter)) = name {
                        let text = self.chord_text.take().unwrap_or_else(|| chord_symbol(step, alter, rest, self.lang));
                        out.push((t, text));
                    }
                    t = t + len;
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// `\override`, `\set`, `\tweak` and the like: the property and its
    /// value; what Corinzia keeps of them is taken.
    fn property(&mut self) {
        let path = match self.next() {
            Some(Tok::Word(w)) => w,
            Some(Tok::Scheme(_)) => String::new(),
            _ => return,
        };
        if self.peek() == Some(&Tok::Eq) {
            self.i += 1;
        }
        match self.peek().cloned() {
            Some(Tok::Cmd(c)) if c == "markup" => {
                self.i += 1;
                let (text, _) = self.markup();
                if path.ends_with("ChordName.text") {
                    self.chord_text = Some(text);
                }
            }
            Some(Tok::Cmd(c)) if c == "stringTuning" => {
                self.i += 1;
                self.skip_chord();
            }
            Some(Tok::Lt) => self.skip_chord(),
            Some(Tok::Open) => self.skip_one(),
            Some(_) => {
                self.i += 1;
            }
            None => {}
        }
    }

    fn skip_chord(&mut self) {
        if self.peek() == Some(&Tok::Lt) {
            while !matches!(self.next(), Some(Tok::Gt) | None) {}
        }
    }

    // ------------------------------------------------------------ music

    /// One music expression in a voice.
    fn music(&mut self, c: &mut Cur) -> Result<(), String> {
        let Some(tok) = self.next() else { return Ok(()) };
        match tok {
            Tok::Open => {
                while !matches!(self.peek(), Some(Tok::Close) | None) {
                    self.music(c)?;
                }
                self.i += 1;
            }
            Tok::SimOpen => self.simultaneous(c)?,
            Tok::Lt => self.chord(c)?,
            Tok::Word(w) => self.word(&w, c)?,
            Tok::Str(s) => {
                // Words given a direction (`^"…"`): text at the note.
                let at = c.at;
                if c.dir != 0 || c.last.is_some() {
                    self.staves[c.on].texts.push((at, s, c.dir >= 0));
                }
                c.dir = 0;
            }
            Tok::Cmd(name) => self.command(&name, c)?,
            Tok::Scheme(_) | Tok::Bar | Tok::Gt | Tok::Eq | Tok::Sep => {}
            Tok::Close | Tok::SimClose => self.i -= 1,
        }
        Ok(())
    }

    /// `<< a \\ b >>` in a voice: the first goes on, the others are voices of
    /// their own; all start together, the longest ends it.
    fn simultaneous(&mut self, c: &mut Cur) -> Result<(), String> {
        let start = c.t;
        let mut end = c.t;
        let mut first = true;
        while !matches!(self.peek(), Some(Tok::SimClose) | None) {
            match self.peek().cloned() {
                Some(Tok::Sep) => {
                    self.i += 1;
                    continue;
                }
                Some(Tok::Cmd(k)) if (k == "new" || k == "context") && matches!(self.peek_at(1), Some(Tok::Word(w)) if w == "Voice" || w == "CueVoice") => {
                    self.i += 2;
                    let (name, _) = self.context_head();
                    let v = self.new_voice(c.staff, name);
                    let mut b = Cur { voice: v, t: start, last: None, ..c.clone() };
                    self.music(&mut b)?;
                    end = end.max(b.t);
                }
                Some(Tok::Cmd(k)) if k == "new" || k == "context" => self.context(None)?,
                _ => {
                    if first {
                        self.music(c)?;
                        end = end.max(c.t);
                        first = false;
                    } else {
                        let v = self.new_voice(c.staff, None);
                        let mut b = Cur { voice: v, t: start, last: None, ..c.clone() };
                        self.music(&mut b)?;
                        end = end.max(b.t);
                    }
                }
            }
        }
        self.i += 1;
        c.t = end;
        Ok(())
    }

    fn global(&mut self, c: &Cur, g: Global) {
        self.staves[c.staff].globals.push((c.t, g));
    }

    fn command(&mut self, name: &str, c: &mut Cur) -> Result<(), String> {
        let dir = std::mem::take(&mut c.dir);
        if let Some(d) = DYNAMIC_NAMES.iter().find(|d| **d == name) {
            if let (Some(i), Some(k), false) = (dynamic_index(d), c.last, c.last_grace) {
                let v = &mut self.staves[c.staff].voices[c.voice];
                v.events[k].dynamic = Some(i);
                // (It ends a hairpin as it is drawn; `\!` says so in the model.)
                v.hairpin = false;
            }
            if dynamic_index(d).is_none() {
                self.text_at_last(c, d.to_string(), false);
            }
            return Ok(());
        }
        if let Some(bit) = articulation(name) {
            match name {
                "breathe" | "caesura" => self.on_last(c, |e| e.arts |= bit),
                _ => self.on_last(c, |e| e.arts |= bit),
            }
            return Ok(());
        }
        match name {
            "<" | ">" | "cresc" | "crescTextCresc" | "dim" | "decresc" => {
                let bits = match name {
                    "<" => span::CRESC_START,
                    ">" => span::DIM_START,
                    "cresc" | "crescTextCresc" => span::CRESC_START | span::TEXT_HAIRPIN,
                    _ => span::DIM_START | span::TEXT_HAIRPIN,
                };
                self.on_last(c, |e| e.spans |= bits);
                self.staves[c.staff].voices[c.voice].hairpin = true;
            }
            "!" => {
                self.on_last(c, |e| e.spans |= span::HAIRPIN_END);
                self.staves[c.staff].voices[c.voice].hairpin = false;
            }
            "glissando" => {
                let wavy = std::mem::take(&mut c.zigzag);
                self.on_last(c, |e| e.spans |= span::GLISS | if wavy { span::WAVY } else { 0 });
            }
            "laissezVibrer" => self.on_last(c, |e| e.spans |= span::LET_RING),
            "noBeam" => self.on_last(c, |e| e.spans |= span::NO_BEAM),
            "(" | ")" | "[" | "]" => {}
            "=" => {
                // A slur's number: `\=1 (`.
                if let Some(Tok::Word(w)) = self.peek().cloned() {
                    let digits: String = w.chars().take_while(|x| x.is_ascii_digit()).collect();
                    if !digits.is_empty() {
                        self.i += 1;
                        c.slur_no = Some(digits.clone());
                        // ("\=1(" read as one word: the mark after the number.)
                        let rest = w[digits.len()..].to_string();
                        if !rest.is_empty() {
                            c.dir = dir;
                            self.post(&rest, c);
                            return Ok(());
                        }
                    }
                }
                c.dir = dir;
            }
            "cz" => {
                self.i += 2;
            }
            "tweak" => {
                let path = match self.peek() {
                    Some(Tok::Word(w)) => w.clone(),
                    _ => String::new(),
                };
                self.i += 1;
                if let Some(Tok::Scheme(v)) = self.peek().cloned() {
                    self.i += 1;
                    if path == "style" && v.contains("zigzag") {
                        c.zigzag = true;
                    }
                } else {
                    self.i += 1;
                }
                c.dir = dir;
            }
            "once" => {
                if self.is_cmd("omit") || self.is_cmd("hide") {
                    self.i += 1;
                    if let Some(Tok::Word(w)) = self.next() {
                        if w.ends_with("TimeSignature") {
                            self.omit_time = true;
                        } else if w.ends_with("MetronomeMark") {
                            self.omit_tempo = true;
                        }
                    }
                }
            }
            "override" | "revert" | "unset" | "omit" | "hide" | "undo" | "temporary" => {
                if name == "override" || name == "unset" || name == "omit" || name == "hide" || name == "revert" {
                    self.property_or_word();
                }
            }
            "set" => {
                let path = match self.peek() {
                    Some(Tok::Word(w)) => w.clone(),
                    _ => String::new(),
                };
                if path.ends_with("repeatCommands") {
                    self.i += 1;
                    if self.peek() == Some(&Tok::Eq) {
                        self.i += 1;
                    }
                    if let Some(Tok::Scheme(v)) = self.next() {
                        if v.contains("volta #f") {
                            self.global(c, Global::VoltaEnd);
                        }
                        for part in v.split("(volta \"").skip(1) {
                            if let Some(end) = part.find('"') {
                                self.global(c, Global::Volta(part[..end].to_string()));
                            }
                        }
                    }
                } else {
                    self.property();
                }
            }
            "relative" => {
                let reference = match self.peek() {
                    Some(Tok::Word(w)) if w.starts_with(|x: char| ('a'..='g').contains(&x)) => {
                        let w = w.clone();
                        self.i += 1;
                        self.absolute(&w).map(|p| p.diatonic())
                    }
                    _ => None,
                };
                let saved = (c.rel, c.fixed);
                c.rel = Some(reference.unwrap_or(3 + 7 * 3));
                c.fixed = 0;
                self.music(c)?;
                (c.rel, c.fixed) = saved;
            }
            "fixed" => {
                let reference = match self.next() {
                    Some(Tok::Word(w)) => self.absolute(&w),
                    _ => None,
                };
                let saved = (c.rel, c.fixed);
                c.rel = None;
                c.fixed = reference.map_or(0, |p| p.octave as i32 - 3);
                self.music(c)?;
                (c.rel, c.fixed) = saved;
            }
            "transpose" => {
                let (Some(Tok::Word(a)), Some(Tok::Word(b))) = (self.next(), self.next()) else { return Ok(()) };
                let (Some(a), Some(b)) = (self.absolute(&a), self.absolute(&b)) else { return Ok(()) };
                let by = Interval::new(b.diatonic() - a.diatonic(), b.midi_key() - a.midi_key());
                let saved = c.transpose;
                c.transpose = Interval::new(saved.steps + by.steps, saved.semitones + by.semitones);
                self.music(c)?;
                c.transpose = saved;
            }
            "tuplet" | "times" => {
                let Some(Tok::Word(r)) = self.next() else { return Ok(()) };
                let (a, b) = r.split_once('/').map(|(a, b)| (a.parse::<i64>().unwrap_or(3), b.parse::<i64>().unwrap_or(2))).unwrap_or((3, 2));
                let (actual, normal) = if name == "tuplet" { (a, b) } else { (b, a) };
                // (`\tuplet 3/2 8 { … }`: the grouping is passed over.)
                if matches!(self.peek(), Some(Tok::Word(w)) if w.starts_with(|x: char| x.is_ascii_digit())) {
                    self.i += 1;
                }
                let start = c.t;
                let saved = c.scale;
                c.scale = saved * Frac::new(normal.max(1), actual.max(1));
                self.music(c)?;
                c.scale = saved;
                if c.t > start && c.grace.is_none() {
                    self.staves[c.staff].voices[c.voice].tuplets.push(Tuplet { start, length: c.t - start, actual: actual.max(1), normal: normal.max(1) });
                }
            }
            "grace" | "acciaccatura" | "appoggiatura" | "slashedGrace" => {
                let saved = c.grace;
                c.grace = Some((matches!(name, "acciaccatura" | "slashedGrace"), matches!(name, "acciaccatura" | "appoggiatura")));
                self.music(c)?;
                c.grace = saved;
            }
            "afterGrace" => {
                if matches!(self.peek(), Some(Tok::Scheme(_))) {
                    self.i += 1;
                }
                self.music(c)?;
                let saved = c.grace;
                c.grace = Some((false, false));
                self.music(c)?;
                c.grace = saved;
            }
            "repeat" => self.repeat(c)?,
            "alternative" => {
                // An alternative without its repeat: played through.
                self.music(c)?;
            }
            "skip" => {
                if let Some(Tok::Word(w)) = self.next() {
                    if let Some((l, ..)) = duration(&w).0 {
                        if c.grace.is_none() {
                            c.at = c.t;
                            c.t = c.t + l * c.scale;
                        }
                    }
                }
            }
            "clef" => {
                let name = clef(&self.text());
                let st = &mut self.staves[c.on];
                if st.clef.is_none() && c.t == Frac::ZERO && st.clefs.is_empty() {
                    st.clef = Some(name);
                } else {
                    st.clefs.retain(|x| x.0 != c.t);
                    st.clefs.push((c.t, name));
                }
            }
            "key" => {
                let tonic = match self.next() {
                    Some(Tok::Word(w)) => self.pitch_name(&w).0,
                    _ => None,
                };
                let mode = match self.next() {
                    Some(Tok::Cmd(m)) => m,
                    _ => "major".into(),
                };
                if let Some((step, alter)) = tonic {
                    let (fifths, minor) = key_fifths(step, alter, &mode);
                    self.global(c, Global::Key(fifths, minor));
                }
            }
            "time" => {
                let mut beams = [0u8; 8];
                let mut sig = match self.next() {
                    Some(Tok::Word(w)) => w,
                    _ => return Ok(()),
                };
                if !sig.contains('/') {
                    for (k, g) in sig.split(',').filter_map(|g| g.parse::<u8>().ok()).take(8).enumerate() {
                        beams[k] = g;
                    }
                    sig = match self.next() {
                        Some(Tok::Word(w)) => w,
                        _ => return Ok(()),
                    };
                }
                if let Some((n, d)) = sig.split_once('/') {
                    let (num, den) = (n.parse::<i64>().unwrap_or(4).clamp(1, 64), d.parse::<i64>().unwrap_or(4).clamp(1, 128));
                    let hidden = std::mem::take(&mut self.omit_time);
                    let common = !self.numeric;
                    self.global(c, Global::Time { num, den, beams, common: common && matches!((num, den), (4, 4) | (2, 2)), hidden });
                }
            }
            "numericTimeSignature" => self.numeric = true,
            "defaultTimeSignature" => self.numeric = false,
            "partial" => {
                if let Some(Tok::Word(w)) = self.next() {
                    if let Some((l, ..)) = duration(&w).0 {
                        self.global(c, Global::Partial(l));
                    }
                }
            }
            "tempo" => {
                let mut text = String::new();
                match self.peek().cloned() {
                    Some(Tok::Str(s)) => {
                        self.i += 1;
                        text = s;
                    }
                    Some(Tok::Cmd(m)) if m == "markup" => {
                        self.i += 1;
                        text = self.markup().0;
                    }
                    _ => {}
                }
                let mut bpm = None;
                if let (Some(Tok::Word(unit)), Some(Tok::Eq), Some(Tok::Word(v))) = (self.peek().cloned(), self.peek_at(1).cloned(), self.peek_at(2).cloned()) {
                    if let Some((l, ..)) = duration(&unit).0 {
                        self.i += 3;
                        let first = v.split('-').next().unwrap_or("").parse::<f64>().ok();
                        // (A range "100 - 120": the first.)
                        if matches!(self.peek(), Some(Tok::Word(w)) if w == "-") {
                            self.i += 2;
                        } else if v.ends_with('-') {
                            self.i += 1;
                        }
                        bpm = first.map(|b| b * real(l) * 4.0);
                    }
                }
                let hidden = std::mem::take(&mut self.omit_tempo);
                self.global(c, Global::Tempo { text, bpm, hidden });
            }
            "bar" => {
                let code = self.text();
                let kind = match code.as_str() {
                    "||" => Some(BarKind::Double),
                    "|." => Some(BarKind::Final),
                    ".|:" | "[|:" | ".|:-||" | ".|:-|" => Some(BarKind::RepeatStart),
                    ":|." | ":|]" => Some(BarKind::RepeatEnd),
                    ":|.|:" | ":..:" | ":|][|:" | ":.|.:" => Some(BarKind::RepeatBoth),
                    _ => None,
                };
                if let Some(k) = kind {
                    self.global(c, Global::Bar(k));
                }
            }
            "mark" => {
                match self.peek().cloned() {
                    Some(Tok::Cmd(d)) if d == "default" => self.i += 1,
                    Some(Tok::Cmd(m)) if m == "markup" => {
                        self.i += 1;
                        self.markup();
                    }
                    Some(Tok::Str(_) | Tok::Scheme(_)) => self.i += 1,
                    _ => {}
                }
                self.global(c, Global::Mark);
            }
            "segnoMark" | "codaMark" => {
                self.i += 1; // \default or a number
                self.global(c, Global::Nav(if name == "segnoMark" { Nav::Segno } else { Nav::Coda }));
            }
            "textEndMark" | "textMark" => {
                let text = self.text();
                match corinzia_edit::parse_nav(&text) {
                    Some(n) => self.global(c, Global::Nav(n)),
                    None => self.staves[c.on].texts.push((c.t, text, true)),
                }
            }
            "fine" => self.global(c, Global::Nav(Nav::Fine)),
            "break" => self.global(c, Global::Break(false)),
            "pageBreak" => self.global(c, Global::Break(true)),
            "ottava" => {
                let k = match self.next() {
                    Some(Tok::Scheme(s)) => s.trim().parse::<i32>().unwrap_or(0),
                    _ => 0,
                };
                self.close_line(c.on, c.t, |k| matches!(k, LineKind::Octave(_)));
                if k != 0 {
                    self.staves[c.on].open_lines.push((c.t, LineKind::Octave(k.clamp(-2, 2) as i8)));
                }
            }
            "sustainOn" => {
                let at = self.last_start(c);
                self.staves[c.on].open_lines.push((at, LineKind::Pedal));
            }
            "sustainOff" => {
                let at = self.last_start(c);
                self.close_line(c.on, at, |k| *k == LineKind::Pedal);
            }
            "startTrillSpan" => {
                let at = self.last_start(c);
                self.staves[c.on].open_lines.push((at, LineKind::Trill));
            }
            "stopTrillSpan" => {
                let at = self.last_start(c);
                self.close_line(c.on, at, |k| *k == LineKind::Trill);
            }
            "markup" => {
                let (text, italic) = self.markup();
                self.text_at_last(c, text, dir > 0 || (dir == 0 && !italic));
            }
            "change" => {
                // \change Staff = "name"
                self.i += 1;
                if self.peek() == Some(&Tok::Eq) {
                    self.i += 1;
                }
                let to = self.text();
                if let Some(s) = self.staff_named(&to) {
                    c.on = s;
                }
            }
            "autoBeamOff" => c.beams_off = true,
            "autoBeamOn" => c.beams_off = false,
            "tiny" | "teeny" | "small" => c.cue = true,
            "normalsize" => c.cue = false,
            "new" | "context" => {
                // A voice inside a voice's music: its own voice of the staff.
                self.i -= 1;
                if matches!(self.peek_at(1), Some(Tok::Word(w)) if w == "Voice" || w == "CueVoice") {
                    self.i += 2;
                    let (vname, _) = self.context_head();
                    let v = self.new_voice(c.staff, vname);
                    let mut b = Cur { voice: v, last: None, ..c.clone() };
                    self.music(&mut b)?;
                } else {
                    self.context(None)?;
                }
            }
            "chordmode" | "chords" | "drummode" | "drums" | "figuremode" | "figures" | "lyricmode" | "lyricsto" | "addlyrics" => self.skip_one(),
            "with" => self.skip_one(),
            "breve" | "longa" => {
                // A duration after a pitch read on its own (`c\breve`).
            }
            "default" | "voiceOne" | "voiceTwo" | "voiceThree" | "voiceFour" | "oneVoice" => {}
            _ => {
                c.dir = 0;
            }
        }
        Ok(())
    }

    fn property_or_word(&mut self) {
        if matches!(self.peek_at(1), Some(Tok::Eq)) || matches!(self.peek_at(1), Some(Tok::Scheme(_))) && matches!(self.peek(), Some(Tok::Word(w)) if w.contains('.')) {
            self.property();
        } else if matches!(self.peek(), Some(Tok::Word(_))) {
            self.i += 1;
        }
    }

    fn close_line(&mut self, staff: usize, at: Frac, which: impl Fn(&LineKind) -> bool) {
        let st = &mut self.staves[staff];
        if let Some(k) = st.open_lines.iter().rposition(|(_, l)| which(l)) {
            let (from, kind) = st.open_lines.remove(k);
            if at > from {
                st.lines.push((from, at, kind));
            }
        }
    }

    /// Where the last event starts (a post-event's time), else now.
    fn last_start(&self, c: &Cur) -> Frac {
        c.at
    }

    fn on_last(&mut self, c: &Cur, f: impl FnOnce(&mut Ev)) {
        if c.last_grace {
            return;
        }
        if let Some(k) = c.last {
            f(&mut self.staves[c.staff].voices[c.voice].events[k]);
        }
    }

    fn text_at_last(&mut self, c: &Cur, text: String, above: bool) {
        if text.is_empty() {
            return;
        }
        let at = self.last_start(c);
        self.staves[c.on].texts.push((at, text, above));
    }

    fn repeat(&mut self, c: &mut Cur) -> Result<(), String> {
        let kind = match self.next() {
            Some(Tok::Word(k)) => k,
            _ => return Ok(()),
        };
        let times = match self.next() {
            Some(Tok::Word(n)) => n.parse::<i64>().unwrap_or(2).max(1),
            _ => 2,
        };
        match kind.as_str() {
            "volta" => {
                let start = c.t;
                if start > Frac::ZERO {
                    self.global(c, Global::Bar(BarKind::RepeatStart));
                }
                self.music(c)?;
                if self.is_cmd("alternative") {
                    self.i += 1;
                    if self.peek() == Some(&Tok::Open) {
                        self.i += 1;
                        let mut k = 0;
                        let count = self.count_blocks();
                        // The first ending takes the passes the others leave.
                        let first = (times - count as i64 + 1).max(1);
                        while !matches!(self.peek(), Some(Tok::Close) | None) {
                            let passes: String = if k == 0 {
                                (1..=first).map(|x| format!("{x}.")).collect::<Vec<_>>().join(", ")
                            } else {
                                format!("{}.", first + k as i64)
                            };
                            self.global(c, Global::Volta(passes));
                            self.music(c)?;
                            if k + 1 < count {
                                self.global(c, Global::Bar(BarKind::RepeatEnd));
                            }
                            self.global(c, Global::VoltaEnd);
                            k += 1;
                        }
                        self.i += 1;
                    }
                } else {
                    self.global(c, Global::Bar(BarKind::RepeatEnd));
                }
            }
            "tremolo" => {
                // Two notes each written at their combined value.
                let start_ev = self.staves[c.staff].voices[c.voice].events.len();
                let saved = c.scale;
                c.scale = saved * Frac::int(times);
                self.music(c)?;
                c.scale = saved;
                let evs = &mut self.staves[c.staff].voices[c.voice].events;
                let n = evs.len() - start_ev;
                if n == 2 {
                    let unit = evs[start_ev].dur / Frac::int(times);
                    let total = evs[start_ev].dur + evs[start_ev + 1].dur;
                    let flags = corinzia_score::values::decompose(total).first().map_or(0, |v| (v.base.max(4) as f64).log2() as i32 - 2);
                    let s = (real(Frac::int(1) / unit) / 4.0).log2().round() as i32;
                    let strokes = (s - flags).clamp(1, 4) as u8;
                    evs[start_ev].spans |= span::TREM_PAIR | span::strokes_bits(strokes);
                } else if n == 1 {
                    let unit = evs[start_ev].dur / Frac::int(times);
                    let flags = corinzia_score::values::decompose(evs[start_ev].dur).first().map_or(0, |v| (v.base.max(4) as f64).log2() as i32 - 2);
                    let s = (real(Frac::int(1) / unit) / 4.0).log2().round() as i32;
                    evs[start_ev].arts |= art::TREMOLO;
                    evs[start_ev].spans |= span::strokes_bits((s - flags).clamp(1, 4) as u8);
                }
            }
            _ => {
                // unfold, percent: the music as many times as it is played.
                let from = self.i;
                for _ in 0..times {
                    self.i = from;
                    self.music(c)?;
                }
                if self.is_cmd("alternative") {
                    self.i += 1;
                    self.music(c)?;
                }
            }
        }
        Ok(())
    }

    /// How many blocks an `\alternative { … }` holds (at its first block).
    fn count_blocks(&self) -> usize {
        let mut k = self.i;
        let mut depth = 0;
        let mut n = 0;
        while let Some(t) = self.toks.get(k) {
            match t {
                Tok::Open | Tok::SimOpen => {
                    if depth == 0 {
                        n += 1;
                    }
                    depth += 1;
                }
                Tok::Close | Tok::SimClose => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                }
                _ => {}
            }
            k += 1;
        }
        n
    }

    // ------------------------------------------------------------ notes

    /// A note name's step and alteration, and what follows it.
    fn pitch_name<'a>(&self, w: &'a str) -> (Option<(i8, i8)>, &'a str) {
        let Some(first) = w.chars().next() else { return (None, w) };
        let Some(step) = "cdefgab".find(first) else { return (None, w) };
        let mut rest = &w[1..];
        let mut alter = 0i8;
        match self.lang {
            Lang::Dutch => {
                if matches!(first, 'a' | 'e') && rest.starts_with('s') && !rest.starts_with("ss") {
                    alter -= 1;
                    rest = &rest[1..];
                }
                loop {
                    if let Some(r) = rest.strip_prefix("is") {
                        alter += 1;
                        rest = r;
                    } else if let Some(r) = rest.strip_prefix("es") {
                        alter -= 1;
                        rest = r;
                    } else {
                        break;
                    }
                }
            }
            Lang::English => loop {
                if let Some(r) = rest.strip_prefix("-sharp") {
                    alter += 1;
                    rest = r;
                } else if let Some(r) = rest.strip_prefix("-flat") {
                    alter -= 1;
                    rest = r;
                } else if let Some(r) = rest.strip_prefix('x') {
                    alter += 2;
                    rest = r;
                } else if let Some(r) = rest.strip_prefix('s') {
                    alter += 1;
                    rest = r;
                } else if let Some(r) = rest.strip_prefix('f') {
                    alter -= 1;
                    rest = r;
                } else {
                    break;
                }
            },
        }
        (Some((step as i8, alter.clamp(-2, 2))), rest)
    }

    /// A pitch written absolutely ("c'" is middle C).
    fn absolute(&self, w: &str) -> Option<Pitch> {
        let (name, rest) = self.pitch_name(w);
        let (step, alter) = name?;
        let marks = rest.chars().take_while(|c| matches!(c, '\'' | ',')).fold(0i32, |m, c| if c == '\'' { m + 1 } else { m - 1 });
        Some(Pitch { step, alter, octave: (3 + marks).clamp(-1, 9) as i8 })
    }

    /// A pitch where it is read: its name, octave marks; and what follows.
    fn pitch<'a>(&self, w: &'a str, c: &mut Cur) -> Option<(Pitch, &'a str)> {
        let (name, rest) = self.pitch_name(w);
        let (step, alter) = name?;
        let marks_len = rest.chars().take_while(|c| matches!(c, '\'' | ',')).count();
        let marks = rest[..marks_len].chars().fold(0i32, |m, c| if c == '\'' { m + 1 } else { m - 1 });
        let mut rest = &rest[marks_len..];
        // An octave check (`c'=`) is passed over; `!` and `?` too.
        rest = rest.trim_start_matches(['!', '?']);
        let octave = match c.rel {
            Some(r) => {
                let base = (r - step as i32).div_euclid(7);
                let near = [base, base + 1].into_iter().min_by_key(|o| ((o * 7 + step as i32) - r).abs()).unwrap_or(base);
                let d = near * 7 + step as i32 + 7 * marks;
                c.rel = Some(d);
                d.div_euclid(7)
            }
            None => 3 + marks + c.fixed,
        };
        let p = Pitch { step, alter, octave: octave.clamp(-1, 9) as i8 };
        Some((if c.transpose.is_zero() { p } else { p.transposed(c.transpose) }, rest))
    }

    /// A note, rest, spacer or chord repeat written as one word, with what
    /// follows it on the word.
    fn word(&mut self, w: &str, c: &mut Cur) -> Result<(), String> {
        let first = w.chars().next().unwrap_or(' ');
        if "-^_~()[]:".contains(first) {
            self.post(w, c);
            return Ok(());
        }
        if first.is_ascii_digit() {
            // A duration alone: the last pitch (or chord) again.
            let pitches = c.chord.clone();
            let rest = self.length(w, c);
            if !pitches.is_empty() {
                self.put(c, pitches.into_iter().map(|p| (p, false, 0)).collect(), false);
                self.post(rest, c);
            }
            return Ok(());
        }
        match first {
            'r' | 'R' if !w[1..].starts_with(|x: char| x.is_ascii_alphabetic()) => {
                let rest = self.length(&w[1..], c);
                if c.grace.is_none() {
                    self.put(c, vec![], true);
                }
                self.post(rest, c);
            }
            's' if !w[1..].starts_with(|x: char| x.is_ascii_alphabetic()) => {
                let rest = self.length(&w[1..], c);
                if c.grace.is_none() {
                    c.at = c.t;
                    c.t = c.t + c.len * c.scale;
                }
                c.last = None;
                self.post(rest, c);
            }
            'q' => {
                let pitches = c.chord.clone();
                let rest = self.length(&w[1..], c);
                self.put(c, pitches.into_iter().map(|p| (p, false, 0)).collect(), false);
                self.post(rest, c);
            }
            _ => {
                let Some((p, rest)) = self.pitch(w, c) else { return Ok(()) };
                let rest = self.length_or_breve(rest, c);
                c.chord = vec![p];
                self.put(c, vec![(p, false, 0)], false);
                self.post(&rest, c);
            }
        }
        Ok(())
    }

    /// The duration at the start of `s` (kept for what follows); the rest.
    fn length<'a>(&mut self, s: &'a str, c: &mut Cur) -> &'a str {
        let (d, rest) = duration(s);
        if let Some((len, base, dots)) = d {
            (c.len, c.base, c.dots) = (len, base, dots);
        }
        rest
    }

    /// The same, or `\breve` / `\longa` as the next token.
    fn length_or_breve(&mut self, s: &str, c: &mut Cur) -> String {
        if s.is_empty() || !s.starts_with(|x: char| x.is_ascii_digit()) {
            if let Some(Tok::Cmd(b)) = self.peek().cloned() {
                if b == "breve" || b == "longa" {
                    self.i += 1;
                    let base = if b == "breve" { 0 } else { -1 };
                    let mut len = Frac::int(if base == 0 { 2 } else { 4 });
                    let mut dots = 0;
                    let mut tail = String::from(s);
                    if let Some(Tok::Word(w)) = self.peek().cloned() {
                        if w.starts_with(['.', '*']) {
                            self.i += 1;
                            let d = w.chars().take_while(|x| *x == '.').count();
                            dots = d as u8;
                            let mut l = len;
                            let mut add = len;
                            for _ in 0..d {
                                add = add / Frac::int(2);
                                l = l + add;
                            }
                            len = l;
                            let (m, r) = multiplier(&w[d..]);
                            len = len * m;
                            tail = format!("{s}{r}");
                        }
                    }
                    (c.len, c.base, c.dots) = (len, base, dots);
                    return tail;
                }
            }
        }
        self.length(s, c).to_string()
    }

    /// `<c e g>4`: a chord.
    fn chord(&mut self, c: &mut Cur) -> Result<(), String> {
        let mut heads: Vec<(Pitch, bool, u8)> = Vec::new();
        let mut first: Option<i32> = None;
        while let Some(t) = self.next() {
            match t {
                Tok::Gt => break,
                Tok::Word(w) => {
                    if let Some((p, rest)) = self.pitch(&w, c) {
                        first.get_or_insert(p.diatonic() - c.transpose.steps);
                        let tie = rest.contains('~');
                        let finger = rest.split('-').nth(1).and_then(|f| f.chars().next()).and_then(|x| x.to_digit(10)).map_or(0, |f| f as u8);
                        heads.push((p, tie, finger));
                    } else if let Some(f) = w.strip_prefix('-') {
                        // A finger on the last head.
                        if let (Some(h), Some(f)) = (heads.last_mut(), f.chars().next().and_then(|x| x.to_digit(10))) {
                            h.2 = f as u8;
                        }
                    } else if w == "~" {
                        if let Some(h) = heads.last_mut() {
                            h.1 = true;
                        }
                    }
                }
                Tok::Cmd(c2) if c2 == "tweak" => {
                    self.i += 2;
                }
                Tok::Cmd(c2) if c2 == "cz" => {
                    self.i += 2;
                }
                Tok::Cmd(_) | Tok::Scheme(_) => {}
                _ => {}
            }
        }
        if c.rel.is_some() {
            c.rel = first;
        }
        let rest = match self.peek().cloned() {
            Some(Tok::Word(w)) if w.starts_with(|x: char| x.is_ascii_digit()) || w.starts_with(['~', '-', '^', '_', '(', ')', ':', '[', ']']) => {
                self.i += 1;
                self.length(&w, c).to_string()
            }
            _ => self.length_or_breve("", c),
        };
        if heads.is_empty() {
            // `<>`: no time, a place for what follows to attach.
            c.at = c.t;
            c.last = None;
            self.post(&rest, c);
            return Ok(());
        }
        c.chord = heads.iter().map(|h| h.0).collect();
        self.put(c, heads, false);
        self.post(&rest, c);
        Ok(())
    }

    /// Puts a note, chord or rest (or a grace) at the cursor.
    fn put(&mut self, c: &mut Cur, heads: Vec<(Pitch, bool, u8)>, rest: bool) {
        let mut hs: Vec<(Head, u8)> = heads.iter().map(|&(pitch, tie, f)| (Head { id: self.p.allocate_id(), pitch, tie, velocity: 0 }, f)).collect();
        hs.sort_by_key(|(h, _)| h.pitch.diatonic());
        if let Some((slash, slur)) = c.grace {
            if rest || hs.is_empty() {
                return;
            }
            let base = match c.base {
                b if b >= 8 => b.min(64) as u8,
                _ => 8,
            };
            let id = self.p.allocate_id();
            self.staves[c.staff].voices[c.voice].graces.push(Grace { id, heads: hs.into_iter().map(|x| x.0).collect(), base, slash, slur });
            c.last_grace = true;
            return;
        }
        c.last_grace = false;
        let dur = c.len * c.scale;
        let id = self.p.allocate_id();
        let voice = &mut self.staves[c.staff].voices[c.voice];
        let graces = std::mem::take(&mut voice.graces);
        let fingering: Vec<u8> = if hs.iter().any(|h| h.1 > 0) { hs.iter().map(|h| h.1).collect() } else { vec![] };
        let mut ev = Ev { id, start: c.t, dur, heads: hs.into_iter().map(|x| x.0).collect(), rest, graces, fingering, ..Default::default() };
        if c.cue {
            ev.arts |= art::CUE;
        }
        if c.beams_off && !rest && !c.in_beam && c.base >= 8 {
            ev.spans |= span::NO_BEAM;
        }
        ev.melisma = !voice.open_slurs.is_empty();
        voice.events.push(ev);
        c.last = Some(voice.events.len() - 1);
        c.at = c.t;
        if c.on != c.staff && !rest {
            self.cross.push((id, (c.on as i64 - c.staff as i64).clamp(-8, 8) as i8));
        }
        c.t = c.t + dur;
    }

    /// What follows a note on its word: ties, slurs, beams, articulations,
    /// fingering, tremolo strokes; a bare direction waits for what follows.
    fn post(&mut self, s: &str, c: &mut Cur) {
        let ch: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < ch.len() {
            match ch[i] {
                '~' => self.on_last(c, |e| e.heads.iter_mut().for_each(|h| h.tie = true)),
                '(' => {
                    let dir = std::mem::take(&mut c.dir);
                    let no = c.slur_no.take();
                    if let (Some(k), false) = (c.last, c.last_grace) {
                        let voice = &mut self.staves[c.staff].voices[c.voice];
                        let id = voice.events[k].id;
                        voice.open_slurs.push((id, dir, no));
                    }
                }
                ')' => {
                    let no = c.slur_no.take();
                    if let (Some(k), false) = (c.last, c.last_grace) {
                        let voice = &mut self.staves[c.staff].voices[c.voice];
                        let to = voice.events[k].id;
                        let open = match &no {
                            Some(n) => voice.open_slurs.iter().rposition(|s| s.2.as_ref() == Some(n)),
                            None => None,
                        }
                        .or(voice.open_slurs.len().checked_sub(1));
                        if let Some((from, dir, _)) = open.map(|k| voice.open_slurs.remove(k)) {
                            if from != to {
                                let id = self.p.allocate_id();
                                self.slurs.push(Slur { id, from, to, dir });
                            }
                        }
                        voice.events[k].slur_ends += 1;
                    }
                }
                '[' => {
                    c.in_beam = true;
                    self.on_last(c, |e| {
                        e.spans &= !span::NO_BEAM;
                        e.spans |= span::BEAM_BREAK;
                    });
                }
                ']' => {
                    c.in_beam = false;
                    self.on_last(c, |e| e.spans &= !span::NO_BEAM);
                }
                ':' => {
                    let digits: String = ch[i + 1..].iter().take_while(|x| x.is_ascii_digit()).collect();
                    i += digits.len();
                    let n = digits.parse::<u32>().unwrap_or(32).max(8);
                    let flags = if c.base >= 8 { (c.base as f64).log2() as i32 - 2 } else { 0 };
                    let strokes = ((n as f64).log2() as i32 - 2 - flags).clamp(1, 4) as u8;
                    self.on_last(c, |e| {
                        e.arts |= art::TREMOLO;
                        e.spans |= span::strokes_bits(strokes);
                    });
                }
                '-' | '^' | '_' => {
                    let dir = match ch[i] {
                        '^' => 1,
                        '_' => -1,
                        _ => 0,
                    };
                    match ch.get(i + 1) {
                        Some(&x) if x.is_ascii_digit() => {
                            i += 1;
                            let f = x.to_digit(10).unwrap_or(0) as u8;
                            self.on_last(c, |e| {
                                if !e.rest && f <= 5 {
                                    e.fingering = vec![0; e.heads.len()];
                                    if let Some(l) = e.fingering.first_mut() {
                                        *l = f;
                                    }
                                }
                            });
                        }
                        Some(&x) if ".>-^!_+".contains(x) => {
                            i += 1;
                            let bit = match x {
                                '.' => art::STACCATO,
                                '>' => art::ACCENT,
                                '-' => art::TENUTO,
                                '^' => art::MARCATO,
                                '!' => art::STACCATISSIMO,
                                '_' => art::TENUTO | art::STACCATO,
                                _ => 0,
                            };
                            self.on_last(c, |e| e.arts |= bit);
                        }
                        Some('(') => {
                            c.dir = dir;
                        }
                        _ => c.dir = dir,
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    // ------------------------------------------------------------ the project

    fn finish(mut self) -> Result<Project, String> {
        if self.staves.is_empty() {
            return Err("no music found".into());
        }
        self.attach_lyrics();
        let mut p = std::mem::take(&mut self.p);
        p.sample_rate = 48000.0;
        let h = |k: &str| self.header.get(k).cloned().unwrap_or_default();
        p.title = h("title");
        p.subtitle = h("subtitle");
        p.composer = h("composer");
        p.arranger = h("arranger");
        p.lyricist = h("poet");
        p.copyright = h("copyright");
        // How long: the last note, mark or line.
        let mut length = Frac::ZERO;
        for st in &self.staves {
            for v in &st.voices {
                for e in &v.events {
                    length = length.max(e.start + e.dur);
                }
            }
            for (at, _) in &st.globals {
                length = length.max(*at);
            }
        }
        let mut movement = Movement {
            id: 0,
            ordinal: 0,
            title: h("piece"),
            length: length.max(Frac::new(1, 4)),
            revision: 0,
            tempo: vec![],
            meter: vec![],
            keys: vec![],
            barlines: vec![],
            rehearsal: vec![],
            navigation: vec![],
            slurs: vec![],
            endings: vec![],
            lanes: vec![],
            breaks: vec![],
            cross: vec![],
            automation: vec![],
            tweaks: vec![],
            frames: vec![],
            annotations: vec![],
        };
        let pickup = self.globals(&mut movement, &mut p);
        let parts = std::mem::take(&mut self.parts);
        let mut staves = std::mem::take(&mut self.staves);
        for (pi, part) in parts.iter().enumerate() {
            let mut music: Vec<StaffMusic> = Vec::new();
            let mut sizes = Vec::new();
            for st in staves.iter_mut().filter(|s| s.part == pi) {
                music.push(staff_music(st, &mut p));
                sizes.push((st.size, st.division));
            }
            if music.is_empty() {
                continue;
            }
            let r = PartReader {
                first: pi == 0,
                staves: music,
                slurs: PartSlurs::default(),
                divisions: 1,
                open_endings: BTreeMap::new(),
                to_concert: Interval::default(),
                counts: BTreeMap::new(),
                cross: vec![],
                any_beams: false,
                note_insts: vec![],
                sounds: vec![],
            };
            let name = if part.name.is_empty() { format!("Part {}", pi + 1) } else { part.name.clone() };
            let info = PartInfo { name, abbr: part.abbr.clone(), instruments: vec![] };
            let before = movement.lanes.len();
            add_part(r, pi, Some(&info), &mut movement, &mut p);
            for (lane, (size, division)) in movement.lanes[before..].iter_mut().zip(sizes) {
                lane.size = size;
                lane.division = division;
            }
        }
        divisi_from_texts(&mut movement, &mut p);
        movement.slurs.extend(std::mem::take(&mut self.slurs));
        movement.cross.extend(std::mem::take(&mut self.cross));
        finish_movement(&mut movement, pickup);
        movement.id = p.allocate_id();
        p.movements.push(movement);
        p.settle_basses(None);
        Ok(p)
    }

    /// The movement's keys, meters, tempi, barlines, marks, endings and
    /// breaks; the pickup's length.
    fn globals(&self, movement: &mut Movement, p: &mut Project) -> Option<Frac> {
        let mut pickup = None;
        let mut volta: Vec<(Frac, String)> = Vec::new();
        // Keys from the first staff that has them (others may be transposed).
        let key_staff = self.staves.iter().position(|s| s.globals.iter().any(|g| matches!(g.1, Global::Key(..))));
        for (si, st) in self.staves.iter().enumerate() {
            for (at, g) in &st.globals {
                let at = *at;
                match g {
                    Global::Key(f, minor) if Some(si) == key_staff => {
                        movement.keys.retain(|k| k.at != at);
                        movement.keys.push(Key { at, fifths: *f, minor: *minor });
                    }
                    Global::Time { num, den, beams, common, hidden } => {
                        if !movement.meter.iter().any(|m| m.at == at) {
                            movement.meter.push(Meter { at, num: *num, den: *den, pickup: false, beams: *beams, hidden: *hidden, common: *common });
                        }
                    }
                    Global::Partial(l) => pickup = Some(*l),
                    Global::Tempo { text, bpm, hidden } => {
                        if !movement.tempo.iter().any(|t| t.at == at) {
                            let before = movement.tempo.iter().filter(|t| t.at <= at).max_by_key(|t| t.at).map_or(120.0, |t| t.bpm);
                            let shown = bpm.is_some() && !hidden;
                            movement.tempo.push(Tempo { at, bpm: corinzia_model::bounded_bpm(bpm.unwrap_or(before)), ramp: false, text: text.clone(), hidden: false, mark_hidden: !shown && text.is_empty() || *hidden });
                        }
                    }
                    Global::Bar(kind) => {
                        if let Some(b) = movement.barlines.iter_mut().find(|b| b.at == at) {
                            if matches!((b.kind, kind), (BarKind::RepeatEnd, BarKind::RepeatStart) | (BarKind::RepeatStart, BarKind::RepeatEnd)) {
                                b.kind = BarKind::RepeatBoth;
                            }
                        } else {
                            movement.barlines.push(Barline { id: p.allocate_id(), at, kind: *kind });
                        }
                    }
                    Global::Mark => {
                        if !movement.rehearsal.iter().any(|r| r.at == at) {
                            movement.rehearsal.push(RehearsalMark { id: p.allocate_id(), at });
                        }
                    }
                    Global::Nav(kind) => add_nav(movement, p, at, *kind),
                    Global::Volta(nums) => {
                        if !volta.iter().any(|v| v.0 == at) && !movement.endings.iter().any(|e| e.from == at) {
                            volta.push((at, nums.clone()));
                        }
                    }
                    Global::VoltaEnd => {
                        if let Some(k) = volta.iter().position(|v| v.0 < at) {
                            let (from, nums) = volta.remove(k);
                            let passes = nums.split([',', ' ', '.']).filter_map(|n| n.trim().parse::<u8>().ok()).filter(|n| (1..=8).contains(n)).fold(0u8, |acc, n| acc | 1 << (n - 1));
                            movement.endings.push(Ending { id: p.allocate_id(), from, to: at, passes: if passes == 0 { 1 } else { passes } });
                        }
                    }
                    Global::Break(page) if at > Frac::ZERO && !movement.breaks.iter().any(|b| b.at == at) => {
                        movement.breaks.push(Break { id: p.allocate_id(), at, page: *page, part: None });
                    }
                    _ => {}
                }
            }
        }
        // A pickup's meter is the one after it.
        if let Some(l) = pickup {
            if let Some(m) = movement.meter.iter_mut().find(|m| m.at == Frac::ZERO) {
                m.at = l;
            }
        }
        movement.barlines.sort_by_key(|b| b.at);
        movement.rehearsal.sort_by_key(|r| r.at);
        movement.breaks.sort_by_key(|b| b.at);
        movement.endings.sort_by_key(|e| e.from);
        pickup
    }

    /// Each line of lyrics on the notes it goes under.
    fn attach_lyrics(&mut self) {
        let lines = std::mem::take(&mut self.lyrics);
        let mut verses: BTreeMap<(usize, usize), u8> = BTreeMap::new();
        for line in lines {
            let target = match &line.to {
                LyricsTo::Voice(name) => self.staves.iter().enumerate().find_map(|(s, st)| st.voices.iter().position(|v| v.name.as_deref() == Some(name.as_str())).map(|v| (s, v))),
                LyricsTo::Staff(s) | LyricsTo::Timed(s) => self.staves[*s].voices.iter().position(|v| v.events.iter().any(|e| !e.rest)).map(|v| (*s, v)),
            };
            let Some((s, v)) = target else { continue };
            let verse = verses.entry((s, v)).or_insert(0);
            *verse += 1;
            let verse = (*verse).min(9);
            let events = &mut self.staves[s].voices[v].events;
            match line.to {
                LyricsTo::Timed(_) => {
                    for syl in line.syllables.iter().filter(|x| !x.skip) {
                        if let Some(e) = events.iter_mut().filter(|e| !e.rest && e.start >= syl.at).min_by_key(|e| e.start) {
                            e.lyrics.push(Lyric { verse, text: syl.text.clone(), hyphen: syl.hyphen, extend: syl.extend });
                        }
                    }
                }
                _ => {
                    // One syllable a note: not the notes a tie or slur carries on to.
                    let mut tied: Vec<Pitch> = Vec::new();
                    let mut k = 0;
                    let mut syl = line.syllables.iter();
                    while k < events.len() {
                        let e = &events[k];
                        let carried = !e.rest && !e.heads.is_empty() && e.heads.iter().all(|h| tied.contains(&h.pitch));
                        tied = e.heads.iter().filter(|h| h.tie).map(|h| h.pitch).collect();
                        if e.rest || carried || e.melisma {
                            k += 1;
                            continue;
                        }
                        let Some(s) = syl.next() else { break };
                        if !s.skip {
                            events[k].lyrics.push(Lyric { verse, text: s.text.clone(), hyphen: s.hyphen, extend: s.extend });
                        }
                        k += 1;
                    }
                }
            }
        }
    }
}

/// A staff as the MusicXML reader leaves its staves, for the same assembly.
fn staff_music(st: &mut StaffRead, p: &mut Project) -> StaffMusic {
    let mut m = StaffMusic { ordered: true, ..Default::default() };
    m.clef = st.clef.clone().or_else(|| Some("treble".into()));
    m.clefs = std::mem::take(&mut st.clefs);
    m.texts = std::mem::take(&mut st.texts);
    m.chords = std::mem::take(&mut st.chords).into_iter().map(|(at, t)| (at, t, SymbolKind::Chord)).collect();
    let length = st.voices.iter().flat_map(|v| v.events.iter().map(|e| e.start + e.dur)).max().unwrap_or(Frac::ZERO);
    for (from, to, kind) in std::mem::take(&mut st.lines) {
        m.lines.push(LineSpan { id: p.allocate_id(), from, to, kind });
    }
    for (from, kind) in std::mem::take(&mut st.open_lines) {
        if length > from {
            m.lines.push(LineSpan { id: p.allocate_id(), from, to: length, kind });
        }
    }
    // LilyPond's percussion clef has middle C on the middle line; we draw
    // percussion staves as treble ones, so each note moves six steps up to
    // keep its line (the export's inverse).
    if m.clef.as_deref() == Some("percussion") {
        for v in &mut st.voices {
            for e in &mut v.events {
                for h in &mut e.heads {
                    let n = h.pitch.step as i32 + 7 * h.pitch.octave as i32 + 6;
                    h.pitch.step = n.rem_euclid(7) as i8;
                    h.pitch.octave = n.div_euclid(7) as i8;
                }
            }
        }
    }
    let mut k = 0;
    for v in std::mem::take(&mut st.voices) {
        // Voices with no notes or rests (spacers and commands) are not voices.
        if v.events.is_empty() {
            continue;
        }
        k += 1;
        let name = format!("{k:02}");
        let events: Vec<Event> = v
            .events
            .into_iter()
            .map(|e| {
                let kind = match (e.rest, e.heads.len()) {
                    (true, _) | (_, 0) => EventKind::Rest,
                    (_, 1) => EventKind::Note,
                    _ => EventKind::Chord,
                };
                Event { id: e.id, kind, start: e.start, duration: e.dur, heads: e.heads, articulations: e.arts, dynamic: e.dynamic, spans: e.spans, lyrics: e.lyrics, graces: e.graces, fingering: e.fingering }
            })
            .collect();
        m.voices.insert(name.clone(), events);
        m.tuplets.insert(name, v.tuplets);
    }
    m
}

// ---------------------------------------------------------------- words

/// LilyPond's dynamics by name.
const DYNAMIC_NAMES: [&str; 24] = ["ppppp", "pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "fffff", "fp", "sf", "sff", "sp", "spp", "sfz", "rfz", "sfp", "fz", "rf", "n", "sfpp"];

fn dynamic_index(d: &str) -> Option<u8> {
    DYNAMICS.iter().position(|x| *x == d).map(|i| i as u8)
}

fn articulation(name: &str) -> Option<u32> {
    Some(match name {
        "staccato" => art::STACCATO,
        "accent" => art::ACCENT,
        "tenuto" => art::TENUTO,
        "portato" => art::TENUTO | art::STACCATO,
        "marcato" => art::MARCATO,
        "staccatissimo" | "spiccato" => art::STACCATISSIMO,
        "fermata" | "shortfermata" | "longfermata" | "verylongfermata" | "henzeshortfermata" | "henzelongfermata" => art::FERMATA,
        "trill" => art::TRILL,
        "mordent" | "prall" | "prallprall" | "upprall" | "downprall" => art::MORDENT,
        "turn" | "reverseturn" => art::TURN,
        "upbow" => art::UP_BOW,
        "downbow" => art::DOWN_BOW,
        "arpeggio" => art::ARPEGGIO,
        "breathe" => art::BREATH,
        "caesura" => art::CAESURA,
        _ => return None,
    })
}

/// A duration at the start of `s`: (length in whole notes, value, dots)
/// and what follows.
fn duration(s: &str) -> (Option<(Frac, i32, u8)>, &str) {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return (None, s);
    }
    let base: i64 = digits.parse().unwrap_or(4);
    if base == 0 || base & (base - 1) != 0 || base > 256 {
        return (None, s);
    }
    let mut rest = &s[digits.len()..];
    let dots = rest.chars().take_while(|c| *c == '.').count();
    rest = &rest[dots..];
    let mut len = Frac::new(1, base);
    let mut add = len;
    for _ in 0..dots {
        add = add / Frac::int(2);
        len = len + add;
    }
    let (m, rest) = multiplier(rest);
    (Some((len * m, base as i32, dots as u8)), rest)
}

/// `*n` or `*n/m` (repeated): the factor and what follows.
fn multiplier(mut s: &str) -> (Frac, &str) {
    let mut f = Frac::int(1);
    while let Some(r) = s.strip_prefix('*') {
        let num: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
        let mut r2 = &r[num.len()..];
        let mut den = 1i64;
        if let Some(r3) = r2.strip_prefix('/') {
            let d: String = r3.chars().take_while(|c| c.is_ascii_digit()).collect();
            den = d.parse().unwrap_or(1).max(1);
            r2 = &r3[d.len()..];
        }
        f = f * Frac::new(num.parse().unwrap_or(1), den);
        s = r2;
    }
    (f, s)
}

/// The clef Corinzia knows by a LilyPond clef name.
fn clef(name: &str) -> String {
    let n = match name {
        "violin" | "G" | "G2" => "treble",
        "F" => "bass",
        "C" => "alto",
        "G_8" | "tenorG" | "violin_8" => "treble_8",
        "GG" => "treble_8",
        "F_8" => "bass_8",
        "varC" | "altovarC" => "alto",
        "tenorvarC" => "tenor",
        "perc" | "percussion" => "percussion",
        "tab" | "moderntab" => "treble_8",
        other => other,
    };
    if corinzia_score::score::clef::CLEFS.iter().any(|c| c.0 == n) {
        n.to_string()
    } else {
        "treble".into()
    }
}

/// A key's fifths (and whether it is minor) from its tonic and mode.
fn key_fifths(step: i8, alter: i8, mode: &str) -> (i32, bool) {
    const LINE: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
    let major = LINE[step as usize] + 7 * alter as i32;
    let (shift, minor) = match mode {
        "minor" | "aeolian" => (-3, true),
        "dorian" => (-2, false),
        "phrygian" => (-4, false),
        "lydian" => (1, false),
        "mixolydian" => (-1, false),
        "locrian" => (-5, false),
        _ => (0, false),
    };
    ((major + shift).clamp(-7, 7), minor)
}

/// A chord in chord mode as Corinzia writes chord symbols ("Bb7/D").
fn chord_symbol(step: i8, alter: i8, rest: &str, lang: Lang) -> String {
    let name = |step: i8, alter: i8| {
        let mut s = ["C", "D", "E", "F", "G", "A", "B"][step as usize].to_string();
        for _ in 0..alter.max(0) {
            s.push('#');
        }
        for _ in 0..(-alter).max(0) {
            s.push('b');
        }
        s
    };
    let (quality, bass) = match rest.split_once('/') {
        Some((q, b)) => (q, Some(b)),
        None => (rest, None),
    };
    let q = quality.trim_start_matches(':');
    let q = match q {
        "" => "",
        "m" | "min" => "m",
        "7" => "7",
        "maj7" | "maj" => "maj7",
        "m7" => "m7",
        "dim" => "dim",
        "dim7" => "dim7",
        "m7.5-" => "m7b5",
        "aug" => "aug",
        "sus4" | "sus" => "sus4",
        "sus2" => "sus2",
        "7.4.5" | "7sus4" => "7sus4",
        "6" => "6",
        "m6" => "m6",
        "9" => "9",
        "maj9" => "maj9",
        "m9" => "m9",
        "11" => "11",
        "13" => "13",
        "7.9-" => "7b9",
        "7.9+" => "7#9",
        "7.11+" => "7#11",
        "7.5-" => "7b5",
        "5.9" => "add9",
        other => other,
    };
    let mut out = format!("{}{q}", name(step, alter));
    if let Some(b) = bass {
        let r = Reader { lang, ..Default::default() };
        if let (Some((s, a)), _) = r.pitch_name(b.trim_start_matches('+')) {
            out.push('/');
            out.push_str(&name(s, a));
        }
    }
    // As the chord symbol tool spells it ("F♯m7", "A7♭9").
    corinzia_edit::parse_chord(&out).unwrap_or(out)
}

/// A main staff's "div." and "unis." (with division staves under it): its
/// divisi, on the division staves where they have notes, else on the main
/// staff as voices.
fn divisi_from_texts(m: &mut Movement, p: &mut Project) {
    for li in 0..m.lanes.len() {
        if m.lanes[li].division != 0 {
            continue;
        }
        let player = m.lanes[li].player;
        let under: Vec<usize> = (li + 1..m.lanes.len()).take_while(|&k| m.lanes[k].division >= 2 && m.lanes[k].player == player).collect();
        if under.is_empty() {
            continue;
        }
        let mut marks: Vec<(Frac, bool)> = m.lanes[li]
            .texts
            .iter()
            .filter(|t| t.kind == TextKind::Technique && matches!(t.text.as_str(), "div." | "unis."))
            .map(|t| (t.at, t.text == "unis."))
            .collect();
        marks.sort();
        m.lanes[li].texts.retain(|t| !(t.kind == TextKind::Technique && matches!(t.text.as_str(), "div." | "unis.")));
        let mut open: Option<Frac> = None;
        let mut spans = Vec::new();
        for (at, unis) in marks.into_iter().chain(std::iter::once((m.length, true))) {
            match (open, unis) {
                (None, false) => open = Some(at),
                (Some(from), true) if from < at => {
                    spans.push((from, at));
                    open = None;
                }
                _ => {}
            }
        }
        let parts = 1 + under.iter().map(|&k| m.lanes[k].division - 1).max().unwrap_or(1);
        for (from, to) in spans {
            let one_staff = !under.iter().any(|&k| m.lanes[k].voices.iter().any(|v| v.events.iter().any(|e| !e.is_rest() && e.start >= from && e.start < to)));
            let id = p.allocate_id();
            m.lanes[li].divisi.push(DivisiSpan { id, from, to, parts, one_staff });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Read = Vec<(Frac, Frac, Vec<(i8, i8, i8)>)>;

    fn events(p: &Project) -> Read {
        p.movements[0].lanes[0].voices[0].events.iter().filter(|e| !e.is_rest()).map(|e| (e.start, e.duration, e.heads.iter().map(|h| (h.pitch.step, h.pitch.alter, h.pitch.octave)).collect())).collect()
    }

    #[test]
    fn relative_pitches_and_durations() {
        let p = lilypond_str("\\relative c' { c4 d8 e f2 | g,4. a'8 <c e g>2 q4 }").unwrap();
        let e = events(&p);
        let pitch = |k: usize| e[k].2[0];
        assert_eq!(pitch(0), (0, 0, 4));
        assert_eq!(pitch(1), (1, 0, 4));
        assert_eq!(e[1].1, Frac::new(1, 8));
        assert_eq!(e[2].1, Frac::new(1, 8)); // sticky
        assert_eq!(pitch(4), (4, 0, 3)); // g, from f: down
        assert_eq!(e[4].1, Frac::new(3, 8));
        assert_eq!(pitch(5), (5, 0, 4)); // a' from g: up an octave and a step
        assert_eq!(e[6].2, vec![(0, 0, 5), (2, 0, 5), (4, 0, 5)]);
        assert_eq!(e[7].2, e[6].2);
    }

    #[test]
    fn names_variables_and_staves() {
        let src = r#"
            \version "2.24.0"
            \header { title = "Song" composer = "Someone" }
            melody = \relative c'' { \clef treble \key g \major \time 3/4 \partial 4 d4 | g2 fis4 | e2. \bar "|." }
            bass = { \clef bass g,2. | c2. | d2. }
            \score { << \new Staff \with { instrumentName = "Flute" } \melody
                        \new Staff \bass >> }
        "#;
        let p = lilypond_str(src).unwrap();
        assert_eq!(p.title, "Song");
        assert_eq!(p.composer, "Someone");
        let m = &p.movements[0];
        assert_eq!(m.lanes.len(), 2);
        assert_eq!(m.keys[0].fifths, 1);
        assert!(m.meter[0].pickup);
        assert_eq!(m.meter[1].num, 3);
        assert_eq!(p.instruments[0].name, "Flute");
        assert_eq!(p.instruments[1].clef, "bass");
        assert!(m.barlines.iter().any(|b| b.kind == BarKind::Final));
        let fis = &m.lanes[0].voices[0].events.iter().filter(|e| !e.is_rest()).nth(2).unwrap().heads[0].pitch;
        assert_eq!((fis.step, fis.alter, fis.octave), (3, 1, 5));
    }

    #[test]
    fn voices_marks_and_lyrics() {
        let src = r#"
            \new Staff << { \voiceOne e''4( d''4) c''2\fermata } \\ { c'4-. b4-> g2\p\< } >>
            \addlyrics { Glo -- ri -- a }
        "#;
        let p = lilypond_str(src).unwrap();
        let m = &p.movements[0];
        let lane = &m.lanes[0];
        assert_eq!(lane.voices.len(), 2);
        let v1 = &lane.voices[0].events;
        assert_eq!(m.slurs.len(), 1);
        assert!(v1[2].articulations & art::FERMATA != 0);
        let v2 = &lane.voices[1].events;
        assert!(v2[0].articulations & art::STACCATO != 0);
        assert!(v2[1].articulations & art::ACCENT != 0);
        assert_eq!(v2[2].dynamic, dynamic_index("p"));
        assert!(v2[2].spans & span::CRESC_START != 0);
        // The slur carries "Glo" over d'': "ri" on c''.
        assert_eq!(v1[0].lyrics[0].text, "Glo");
        assert!(v1[0].lyrics[0].hyphen);
        assert!(v1[1].lyrics.is_empty());
        assert_eq!(v1[2].lyrics[0].text, "ri");
    }

    #[test]
    fn tuplets_graces_and_chord_names() {
        let src = r#"
            << \new ChordNames \chordmode { c2:m7 g:7/b }
               \new Staff { \tuplet 3/2 { c''8 d'' e'' } \grace f''16 e''4 \acciaccatura d''8 c''2 } >>
        "#;
        let p = lilypond_str(src).unwrap();
        let lane = &p.movements[0].lanes[0];
        let v = &lane.voices[0];
        assert_eq!(v.tuplets.len(), 1);
        assert_eq!(v.events[0].duration, Frac::new(1, 12));
        assert_eq!(v.events[3].graces.len(), 1);
        assert_eq!(v.events[3].start, Frac::new(1, 4));
        assert!(v.events[4].graces[0].slash);
        let chords: Vec<&str> = lane.chords.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(chords, ["Cm7", "G7/B"]);
        assert_eq!(chord_symbol(6, -1, ":7.9-/d", Lang::Dutch), "B♭7♭9/D");
    }
}

