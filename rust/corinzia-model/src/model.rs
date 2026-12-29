//! Model types. Music is immutable-shared per voice (`Arc<Vec<Event>>`), so
//! snapshots for undo, engraving and playback are cheap.

pub use corinzia_score::score::{LineKind, LineSpan, Lyric, Nav, NavMark, NavTo, Slur, SymbolKind};
use corinzia_score::Frac;
use std::sync::Arc;

pub type Id = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pitch {
    pub step: i8,   // 0 = C .. 6 = B
    pub alter: i8,  // -2..2
    pub octave: i8, // C4 = middle C
}
impl Pitch {
    pub fn midi_key(self) -> i32 {
        const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        (self.octave as i32 + 1) * 12 + SEMIS[self.step.clamp(0, 6) as usize] + self.alter as i32
    }
    pub fn diatonic(self) -> i32 {
        self.step as i32 + 7 * self.octave as i32
    }
}

/// An interval: diatonic steps and semitones (a major second up = 1, 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Interval {
    pub steps: i32,
    pub semitones: i32,
}
impl Interval {
    pub const fn new(steps: i32, semitones: i32) -> Self {
        Interval { steps, semitones }
    }
    pub fn is_zero(self) -> bool {
        self.steps == 0 && self.semitones == 0
    }
    pub fn inverse(self) -> Self {
        Interval { steps: -self.steps, semitones: -self.semitones }
    }
    /// How far along the circle of fifths it moves a key (M2 up: +2).
    pub fn fifths(self) -> i32 {
        // C transposed by the interval, as a position on the line of fifths.
        let p = Pitch { step: 0, alter: 0, octave: 4 }.transposed(self);
        const LINE: [i32; 7] = [0, 2, 4, -1, 1, 3, 5];
        LINE[p.step as usize] + 7 * p.alter as i32
    }
}

/// The tempos a score can have, in quarter notes a minute.
pub const TEMPO_RANGE: std::ops::RangeInclusive<f64> = 10.0..=400.0;

/// A tempo from a file, within [`TEMPO_RANGE`] (a missing or broken one: 120).
pub fn bounded_bpm(bpm: f64) -> f64 {
    if bpm.is_finite() { bpm.clamp(*TEMPO_RANGE.start(), *TEMPO_RANGE.end()) } else { 120.0 }
}

/// A time signature from a file, within what notation has: 1 to 64 beats
/// of a 1 to 128.
pub fn bounded_meter(num: i64, den: i64) -> (i64, i64) {
    (num.clamp(1, 64), den.clamp(1, 128))
}

/// The longest a movement read from a file can be, in whole notes (bars of 4/4).
pub const MAX_MOVEMENT_WHOLE_NOTES: i64 = 10_000;

/// A key moved along the circle of fifths, kept within seven accidentals
/// (enharmonically: C# major up a M2 is E-flat major, not D# major).
pub fn shift_key(fifths: i32, by: i32) -> i32 {
    let mut f = fifths + by;
    while f > 7 {
        f -= 12;
    }
    while f < -7 {
        f += 12;
    }
    f
}

impl Pitch {
    /// The pitch moved by an interval, spelt diatonically (C up a M2 is D,
    /// E up a M2 is F#).
    pub fn transposed(self, by: Interval) -> Pitch {
        const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let dia = self.step as i32 + 7 * self.octave as i32 + by.steps;
        let (step, octave) = (dia.rem_euclid(7), dia.div_euclid(7));
        let midi = self.midi_key() + by.semitones;
        let natural = (octave + 1) * 12 + SEMIS[step as usize];
        Pitch { step: step as i8, alter: (midi - natural).clamp(-2, 2) as i8, octave: octave as i8 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub id: Id,
    pub pitch: Pitch,
    pub tie: bool,
    pub velocity: u8, // 0 = from dynamics
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Note,
    Rest,
    Chord,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub id: Id,
    pub kind: EventKind,
    pub start: Frac,
    pub duration: Frac,
    pub heads: Vec<Head>,
    pub articulations: u32, // corinzia_score::score::art bits
    pub dynamic: Option<u8>, // an index into DYNAMICS
    pub spans: u16,          // corinzia_score::score::span bits
    pub lyrics: Vec<Lyric>,  // one syllable per verse
    /// Grace notes before it, in order; they take no time of their own.
    pub graces: Vec<Grace>,
    /// Fingers, bottom head to top (0 for none).
    pub fingering: Vec<u8>,
    /// A fretted instrument's string for each head, bottom head to top
    /// (1 the highest string; 0 or missing: chosen automatically, see
    /// [`corinzia_score::tab::assign`]).
    pub strings: Vec<u8>,
}

/// A grace note (or chord): written small before its event.
#[derive(Clone, Debug, PartialEq)]
pub struct Grace {
    pub id: Id,
    pub heads: Vec<Head>,
    /// Written value: 8 = eighth, 16 = sixteenth.
    pub base: u8,
    /// Acciaccatura: a slashed stem, played as short as possible.
    pub slash: bool,
    /// Slurred to its main note (\acciaccatura, \appoggiatura).
    pub slur: bool,
}
impl Event {
    pub fn end(&self) -> Frac {
        self.start + self.duration
    }
    pub fn is_rest(&self) -> bool {
        self.kind == EventKind::Rest || self.heads.is_empty()
    }
}

/// Dynamic marks by index: the eight levels ppp..fff first, then the rest
/// of MusicXML's (and LilyPond's) set.
pub const DYNAMICS: [&str; 21] = [
    "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "pppp", "ffff", "fp", "sf", "sfz", "sffz", "sfp", "sfpp", "fz", "rf", "rfz", "pf", "n",
];

/// The dynamic named `text` ("mf", "sfz"...).
pub fn dynamic_index(text: &str) -> Option<u8> {
    DYNAMICS.iter().position(|d| *d == text).map(|i| i as u8)
}

/// How a dynamic plays, in levels 0 = ppp .. 7 = fff, given the level
/// before it: (the note it is written on, the music after it). Sforzandi
/// accent one note; fp and its kin drop straight back.
pub fn dynamic_levels(mark: u8, before: u8) -> (u8, u8) {
    match DYNAMICS.get(mark as usize).copied().unwrap_or("mf") {
        "pppp" | "n" => (0, 0),
        "ffff" => (7, 7),
        "fp" => (5, 2),
        "sfp" => (6, 2),
        "sfpp" => (6, 1),
        "sffz" => (7, before),
        "sf" | "sfz" | "fz" | "rf" | "rfz" => ((before + 2).clamp(5, 7), before),
        "pf" => (2, 5),
        _ => (mark.min(7), mark.min(7)),
    }
}

#[derive(Clone, Debug)]
pub struct Voice {
    pub id: Id,
    pub index: u8, // 1..4
    pub events: Arc<Vec<Event>>,
    /// Tuplet brackets, sorted by start; an enclosing one comes first.
    pub tuplets: Vec<Tuplet>,
}

/// `actual` notes in the time of `normal` over `[start, start + length)`
/// (5:4, 3:2, 2:3). The events inside keep their sounding durations; they
/// are written `actual / normal` times longer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuplet {
    pub start: Frac,
    pub length: Frac,
    pub actual: i64,
    pub normal: i64,
}
impl Tuplet {
    pub fn end(&self) -> Frac {
        self.start + self.length
    }
    /// Sounding time to written time.
    pub fn ratio(&self) -> Frac {
        Frac::new(self.actual, self.normal)
    }
    /// The written value of one of its `actual` notes.
    pub fn unit(&self) -> Frac {
        self.length * Frac::new(1, self.normal)
    }
    pub fn contains(&self, t: Frac) -> bool {
        t >= self.start && t < self.end()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstrumentChange {
    pub id: Id,
    pub at: Frac,
    pub instrument: Id,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClefChange {
    pub id: Id,
    pub at: Frac,
    pub clef: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKind {
    Expression,
    Technique,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextItem {
    pub id: Id,
    pub at: Frac,
    pub text: String,
    pub kind: TextKind,
    /// Where it shows: the score and the parts, or only one of them.
    pub shown: Shown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Both,
    Score,
    Parts,
}

/// A chord symbol on a staff ("Cmaj7", "F♯m7♭5/E").
#[derive(Clone, Debug, PartialEq)]
pub struct ChordSymbol {
    pub id: Id,
    pub at: Frac,
    pub text: String,
    pub kind: SymbolKind,
}

#[derive(Clone, Debug)]
pub struct Lane {
    pub player: Id,
    pub changes: Vec<InstrumentChange>, // sorted; the first at 0
    pub clefs: Vec<ClefChange>,
    pub texts: Vec<TextItem>,
    pub chords: Vec<ChordSymbol>,
    /// Octave lines and pedal (sorted by start).
    pub lines: Vec<LineSpan>,
    pub voices: Vec<Voice>,
    /// The staff's size (1 full; a small staff less, as 0.75).
    pub size: f32,
    /// An ossia staff: small, over the staff below it, shown only over
    /// the bars it has notes in, not played.
    pub ossia: bool,
    /// Where this staff's section divides (a main staff's divisi, sorted,
    /// not overlapping); empty on a division's own staff.
    pub divisi: Vec<DivisiSpan>,
    /// 0 for a player's own staff; k (2 or more) for the staff of the
    /// k-th division of the main staff above it (the same player): it
    /// shows only in the systems of the divisi it is written in.
    pub division: u8,
}

/// A section divided over `[from, to)` (at any beat): into
/// `parts` divisions, the first on the main staff, each other on its
/// division staff, or all on the main staff as voices (`one_staff`, the
/// divisions' music written up and down). "div." where it starts, "unis."
/// where it ends.
#[derive(Clone, Debug, PartialEq)]
pub struct DivisiSpan {
    pub id: Id,
    pub from: Frac,
    pub to: Frac,
    pub parts: u8,
    pub one_staff: bool,
}
impl Lane {
    pub fn instrument_at(&self, at: Frac) -> Option<Id> {
        self.changes.iter().rfind(|c| c.at <= at).map(|c| c.instrument)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tempo {
    pub at: Frac,
    pub bpm: f64,
    pub ramp: bool,
    pub text: String,
    /// Played, not engraved: a tempo map that follows a recording sets
    /// one on each beat (or bar).
    pub hidden: bool,
    /// A mark the user hid: played, not engraved (a faint sign on screen).
    pub mark_hidden: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meter {
    pub at: Frac,
    pub num: i64,
    pub den: i64,
    /// An upbeat (anacrusis): this bar is num/den long, written with the
    /// next meter's signature and not counted.
    pub pickup: bool,
    /// Beam groups in units of 1/den ("2+2+3" in 7/8), zeros after; all
    /// zero: the meter's default.
    pub beams: [u8; 8],
    /// Not shown: it counts the bars but its signature is not engraved
    /// and takes no room (unmetered music, written in bars of a meter).
    pub hidden: bool,
    /// Written as a symbol: common time (C) for 4/4, cut time (¢) for 2/2.
    pub common: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub at: Frac,
    pub fifths: i32,
    pub minor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKind {
    Double,
    Final,
    RepeatStart,
    RepeatEnd,
    RepeatBoth,
}
impl BarKind {
    pub const CODES: [&'static str; 5] = ["||", "|.", ".|:", ":|.", ":|.|:"];
    pub fn code(self) -> &'static str {
        Self::CODES[self as usize]
    }
    pub fn from_code(s: &str) -> BarKind {
        match Self::CODES.iter().position(|c| *c == s) {
            Some(1) => BarKind::Final,
            Some(2) => BarKind::RepeatStart,
            Some(3) => BarKind::RepeatEnd,
            Some(4) => BarKind::RepeatBoth,
            _ => BarKind::Double,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barline {
    pub id: Id,
    pub at: Frac,
    pub kind: BarKind,
}
#[derive(Clone, Debug, PartialEq)]
pub struct RehearsalMark {
    pub id: Id,
    pub at: Frac,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Ending {
    pub id: Id,
    pub from: Frac,
    pub to: Frac,
    pub passes: u8, // bit n-1 = pass n
}

#[derive(Clone, Debug)]
pub struct Movement {
    pub id: Id,
    pub ordinal: i64,
    pub title: String,
    pub length: Frac,
    pub revision: u64,
    pub tempo: Vec<Tempo>,
    pub meter: Vec<Meter>,
    pub keys: Vec<Key>,
    pub barlines: Vec<Barline>,
    pub rehearsal: Vec<RehearsalMark>,
    pub endings: Vec<Ending>,
    /// Segno, coda, Fine, D.C./D.S. (sorted by position).
    pub navigation: Vec<NavMark>,
    pub lanes: Vec<Lane>,
    /// Slurs between notes (event ids), in any voices or staves of a player.
    pub slurs: Vec<Slur>,
    /// System and page breaks by hand, at bar starts.
    pub breaks: Vec<Break>,
    /// Notes written on another staff of their player: (event, staves
    /// down; -1 the staff above).
    pub cross: Vec<(Id, i8)>,
    /// Mixer and plugin automation over the movement.
    pub automation: Vec<AutoLane>,
    /// How notes are played apart from how they are written (the piano
    /// roll): per notehead, sorted by head.
    pub tweaks: Vec<Tweak>,
    /// Text, pictures and blank pages between the systems.
    pub frames: Vec<Frame>,
    /// Free text boxes on the pages (a publisher's notes): only shown and
    /// printed, never played nor read into the music.
    pub annotations: Vec<Annotation>,
}

/// A text box placed on a page of the movement by hand: where (its top
/// left on page `page` of the movement, staff spaces from the page's top
/// left), how wide its lines run (they wrap), and its size.
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: Id,
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    /// The letters' size (staff spaces; 2.2 is the size of staff text).
    pub size: f64,
    pub text: String,
}

/// A frame on the page, before the system that starts at bar `at` (at the
/// end of the movement: after its last system).
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub id: Id,
    pub at: Frac,
    pub kind: FrameKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrameKind {
    /// Lines of text, centred, at this size (staff spaces).
    Text { text: String, size: f64 },
    /// A PNG or JPEG picture (its file, kept in the project), this tall in
    /// millimetres (narrowed to fit the page's width).
    Picture { data: std::sync::Arc<Vec<u8>>, height_mm: f64 },
    /// A page left empty.
    Blank,
}

/// A note's performance, changed by hand: kept apart from the notation
/// (pitch and rhythm stay the score's), applied on every pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tweak {
    /// The notehead.
    pub head: Id,
    /// Its velocity, 0..1, instead of the one its dynamics give.
    pub velocity: Option<f64>,
    /// Played this many quarters later (earlier when negative).
    pub shift: f64,
    /// Held this many quarters, instead of its written length and gate.
    pub length: Option<f64>,
}

impl Tweak {
    pub fn new(head: Id) -> Tweak {
        Tweak { head, velocity: None, shift: 0.0, length: None }
    }
    /// Changes nothing (and can go).
    pub fn is_empty(&self) -> bool {
        self.velocity.is_none() && self.shift == 0.0 && self.length.is_none()
    }
}

/// The master channel's id where a track's or bus's would be (automation).
pub const MASTER: Id = Id::MAX;

/// What an automation lane drives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoTarget {
    /// A track's, a bus's or the master's (`MASTER`) fader, in dB.
    Gain(Id),
    /// A track's or a bus's pan, -1..1.
    Pan(Id),
    /// A plugin parameter (an audio node's), in the plugin's units.
    Param { node: Id, param: u32 },
    /// A track's send to a bus, in dB.
    Send { track: Id, bus: Id },
    /// A MIDI controller to a track's instrument, 0..127.
    Cc { track: Id, cc: u8 },
    /// Pitch bend to a track's instrument, -1..1 (the instrument's range).
    PitchBend(Id),
}

/// A curve: values at positions, straight lines between them (or a step,
/// after a point that holds); before the first point its value holds, and
/// after the last.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoLane {
    pub id: Id,
    pub target: AutoTarget,
    pub points: Vec<AutoPoint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoPoint {
    pub at: Frac,
    pub value: f64,
    /// The value holds until the next point, which it then jumps to.
    pub hold: bool,
}

impl AutoLane {
    /// The value at a (written) position.
    pub fn value_at(&self, at: f64) -> Option<f64> {
        let q = |f: Frac| f.num as f64 * 4.0 / f.den as f64;
        let first = self.points.first()?;
        if at <= q(first.at) {
            return Some(first.value);
        }
        for w in self.points.windows(2) {
            let (a, b) = (q(w[0].at), q(w[1].at));
            if at < b && w[0].hold {
                return Some(w[0].value);
            }
            if at <= b {
                let k = if b > a { (at - a) / (b - a) } else { 1.0 };
                return Some(w[0].value + (w[1].value - w[0].value) * k);
            }
        }
        self.points.last().map(|p| p.value)
    }
}

/// A system (or page) break before the bar at `at`: in the full score, or
/// in one player's part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    pub id: Id,
    pub at: Frac,
    pub page: bool,
    /// The player whose part it is in; None: the full score.
    pub part: Option<Id>,
}

/// How a score (or the parts) is laid out on the page. Lengths in
/// millimetres, distances in staff spaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Portrait page size; `landscape` turns it.
    pub page_width_mm: f64,
    pub page_height_mm: f64,
    pub landscape: bool,
    /// Staff height, bottom line to top line (four staff spaces).
    pub staff_mm: f64,
    /// Margins top and bottom, and at the sides.
    pub margin_y_mm: f64,
    pub margin_x_mm: f64,
    /// Note spacing, 1.0 as LilyPond's.
    pub spacing: f64,
    /// Least distance from staff to staff (top line to top line).
    pub staff_distance: f64,
    /// Space between systems (between their outermost marks).
    pub system_gap: f64,
    /// Bars on each system; 0 to let the line breaker choose.
    pub bars_per_system: u32,
    pub page_numbers: bool,
    /// The score (not the parts) puts pairs of players of one instrument
    /// on one staff.
    pub condense: bool,
    /// The score (not the parts) leaves out, from its second system on,
    /// the staves with nothing to play there.
    pub hide_empty: bool,
    /// Which bars are numbered; in a box; under the bottom staff (else
    /// over the top one).
    pub bar_numbers: BarNumbering,
    pub bar_numbers_boxed: bool,
    pub bar_numbers_below: bool,
    /// The running header (pages after the first) and the footer (every
    /// page): text with {title}, {movement}, {composer}, {part}, {page}
    /// and {pages} filled in.
    pub header: String,
    pub footer: String,
    /// The title, composer and other credits on a page of their own, the
    /// music from the next.
    pub title_page: bool,
    /// The music font: "Bravura", "Leland", "Emmentaler" and so on.
    pub music_font: String,
    /// The text font family: "Edwin" (the default), "Academico" and so on,
    /// or "System serif".
    pub text_font: String,
    /// Each kind of text's size and face.
    pub text: TextStyles,
}

/// A kind of text's look: size (a factor of its default), italic, bold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub scale: f64,
    pub italic: bool,
    pub bold: bool,
}

/// The kinds of text with a style of their own, in the order shown.
pub const TEXT_KINDS: [&str; 8] = ["Title", "Credits", "Tempo", "Expression", "Technique", "Lyrics", "Chord symbols", "Instrument names"];

/// Text styles by kind (in `TEXT_KINDS` order).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyles(pub [TextStyle; 8]);

impl Default for TextStyles {
    fn default() -> Self {
        let s = |italic, bold| TextStyle { scale: 1.0, italic, bold };
        TextStyles([s(false, true), s(false, false), s(false, true), s(true, false), s(false, false), s(false, false), s(false, false), s(false, false)])
    }
}

/// Which bars carry their number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BarNumbering {
    None,
    /// At the start of every system but the first.
    #[default]
    Systems,
    /// Every bar whose number is a multiple of this.
    Every(u32),
    /// Every bar but the first.
    All,
}

impl BarNumbering {
    pub fn code(self) -> String {
        match self {
            BarNumbering::None => "none".into(),
            BarNumbering::Systems => "systems".into(),
            BarNumbering::All => "all".into(),
            BarNumbering::Every(n) => format!("every:{n}"),
        }
    }
    pub fn from_code(c: &str) -> Option<BarNumbering> {
        Some(match c {
            "none" => BarNumbering::None,
            "systems" => BarNumbering::Systems,
            "all" => BarNumbering::All,
            _ => BarNumbering::Every(c.strip_prefix("every:")?.parse().ok().filter(|n| *n > 0)?),
        })
    }
}

impl Default for Layout {
    /// A4 with an 18 pt staff, as LilyPond's default.
    fn default() -> Self {
        Layout { page_width_mm: 210.0, page_height_mm: 297.0, landscape: false, staff_mm: 6.35, margin_y_mm: 12.7, margin_x_mm: 12.7, spacing: 1.0, staff_distance: 9.0, system_gap: 1.0, bars_per_system: 0, page_numbers: true, condense: false, hide_empty: false, bar_numbers: BarNumbering::Systems, bar_numbers_boxed: false, bar_numbers_below: false, header: "{part}".into(), footer: String::new(), title_page: false, music_font: "Bravura".into(), text_font: "Edwin".into(), text: TextStyles::default() }
    }
}

impl Layout {
    /// The parts' default: a larger staff (7 mm), as parts are read from a stand.
    pub fn parts() -> Layout {
        Layout { staff_mm: 7.0, ..Layout::default() }
    }
    /// One staff space in millimetres.
    pub fn space_mm(&self) -> f64 {
        self.staff_mm / 4.0
    }
    /// The page in staff spaces (width, height), turned if landscape.
    pub fn page_spaces(&self) -> (f64, f64) {
        let (w, h) = if self.landscape { (self.page_height_mm, self.page_width_mm) } else { (self.page_width_mm, self.page_height_mm) };
        (w / self.space_mm(), h / self.space_mm())
    }
}

/// Named page sizes in millimetres (portrait).
pub const PAGE_SIZES: [(&str, f64, f64); 7] = [("A4", 210.0, 297.0), ("Letter", 215.9, 279.4), ("A3", 297.0, 420.0), ("B4", 250.0, 353.0), ("Legal", 215.9, 355.6), ("Tabloid", 279.4, 431.8), ("A5", 148.0, 210.0)];

impl Movement {
    /// Each note's (lane, voice index into `lane.voices`, start), by event id.
    pub fn note_places(&self) -> std::collections::HashMap<Id, (usize, usize, Frac)> {
        let mut out = std::collections::HashMap::new();
        for (li, l) in self.lanes.iter().enumerate() {
            for (vi, v) in l.voices.iter().enumerate() {
                for e in v.events.iter().filter(|e| !e.is_rest()) {
                    out.insert(e.id, (li, vi, e.start));
                }
            }
        }
        out
    }

    /// Drops the slurs whose notes are gone, that no longer go forwards,
    /// or that join two players. True if any went.
    pub fn tidy_slurs(&mut self) -> bool {
        if self.slurs.is_empty() {
            return false;
        }
        let places = self.note_places();
        let n = self.slurs.len();
        let lanes = &self.lanes;
        self.slurs.retain(|s| match (places.get(&s.from), places.get(&s.to)) {
            (Some(a), Some(b)) => a.2 < b.2 && lanes[a.0].player == lanes[b.0].player,
            _ => false,
        });
        self.slurs.len() != n
    }
}

#[derive(Clone, Debug)]
pub struct Instrument {
    pub id: Id,
    pub player: Id,
    pub name: String,
    pub engraver_name: String,
    /// Written minus sounding (a B-flat clarinet: a major second up).
    pub transposition: Interval,
    pub clef: String,
    pub track: Option<Id>,
    /// A percussion instrument's sounds by staff position (a drum set);
    /// empty: notes sound at their pitch.
    pub drums: Vec<DrumSound>,
    /// A fretted instrument's open strings (MIDI keys, lowest first): a
    /// tablature staff goes under its staff. Empty: no tablature.
    pub tuning: Vec<u8>,
    /// A capo at this fret (0: none): the open strings sound this many
    /// semitones higher, and tablature counts frets from it.
    pub capo: u8,
    /// What it is (its family, sound, timing; see [`crate::catalog`]),
    /// fixed when it is added: renaming the staff changes none of it. None:
    /// an instrument the catalogue does not know.
    pub kind: Option<&'static crate::catalog::Kind>,
    /// How many play it: a section's players (bowed strings), each heard
    /// on their own; 1 one player. None: as the score suggests (a section
    /// of the usual size in an orchestral score, else one player; see
    /// [`Instrument::players_in`]).
    pub players: Option<u8>,
    /// The language its lyrics are sung in (Latin script is read by this
    /// language's rules; Cyrillic, kana, Hangul, pinyin and Chinese
    /// characters are recognised whatever it is).
    pub lyrics: LyricLanguage,
}

/// The language lyrics in Latin script are sung in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LyricLanguage {
    #[default]
    English,
    Turkish,
    Finnish,
    Spanish,
}

impl LyricLanguage {
    pub const ALL: [LyricLanguage; 4] = [LyricLanguage::English, LyricLanguage::Turkish, LyricLanguage::Finnish, LyricLanguage::Spanish];
    /// Its code in project files: "en", "tr", "fi", "es".
    pub fn code(self) -> &'static str {
        match self {
            LyricLanguage::English => "en",
            LyricLanguage::Turkish => "tr",
            LyricLanguage::Finnish => "fi",
            LyricLanguage::Spanish => "es",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            LyricLanguage::English => "English",
            LyricLanguage::Turkish => "Turkish",
            LyricLanguage::Finnish => "Finnish",
            LyricLanguage::Spanish => "Spanish",
        }
    }
    /// From its code or its name, in English or in itself ("fi", "Finnish",
    /// "suomi").
    pub fn parse(s: &str) -> Option<LyricLanguage> {
        Some(match s.trim().to_lowercase().as_str() {
            "en" | "english" => LyricLanguage::English,
            "tr" | "turkish" | "türkçe" | "turkce" => LyricLanguage::Turkish,
            "fi" | "finnish" | "suomi" => LyricLanguage::Finnish,
            "es" | "spanish" | "español" | "espanol" => LyricLanguage::Spanish,
            _ => return None,
        })
    }
}

/// E2 A2 D3 G3 B3 E4 and E1 A1 D2 G2.
pub const GUITAR_TUNING: [u8; 6] = [40, 45, 50, 55, 59, 64];
pub const BASS_TUNING: [u8; 4] = [28, 33, 38, 43];

/// One sound of a percussion instrument: written at a staff position (a
/// pitch on the percussion clef, read as on the treble clef) with a
/// notehead, played as a MIDI key (General MIDI drums on channel 10).
#[derive(Clone, Debug, PartialEq)]
pub struct DrumSound {
    pub name: String,
    pub position: Pitch,
    pub key: u8,
    pub head: Notehead,
}

/// Notehead shapes for percussion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Notehead {
    #[default]
    Normal,
    X,
    CircleX,
    Diamond,
    Triangle,
}

impl Notehead {
    pub fn code(self) -> &'static str {
        match self {
            Notehead::Normal => "normal",
            Notehead::X => "x",
            Notehead::CircleX => "circle-x",
            Notehead::Diamond => "diamond",
            Notehead::Triangle => "triangle",
        }
    }
    pub fn from_code(c: &str) -> Notehead {
        match c {
            "x" => Notehead::X,
            "circle-x" => Notehead::CircleX,
            "diamond" => Notehead::Diamond,
            "triangle" => Notehead::Triangle,
            _ => Notehead::Normal,
        }
    }
}

impl Instrument {
    /// The kind and players a name means, for an instrument being added,
    /// imported, or loaded from a project saved before kinds.
    pub fn kind_from_name(name: &str) -> (Option<&'static crate::catalog::Kind>, Option<u8>) {
        (crate::catalog::infer(name), crate::catalog::players_of(name))
    }

    /// The most players a part can have.
    pub const MAX_PLAYERS: u8 = 32;

    /// How many play it in a score (`orchestral`: one with a string
    /// orchestra's sections): its own count, else a section of the usual
    /// size for bowed strings in an orchestral score, else one.
    pub fn players_in(&self, orchestral: bool) -> u8 {
        match self.players {
            Some(n) => n.clamp(1, Self::MAX_PLAYERS),
            None if orchestral && self.kind.is_some_and(|k| k.section_strings) => crate::catalog::section_size(self.kind),
            None => 1,
        }
    }

    /// Its family, for brackets.
    pub fn family(&self) -> Option<crate::catalog::Family> {
        self.kind.and_then(|k| k.family)
    }

    /// The drum sound written at a pitch's staff position.
    pub fn drum_at(&self, p: Pitch) -> Option<&DrumSound> {
        self.drums.iter().find(|d| d.position.step == p.step && d.position.octave == p.octave)
    }
}

#[derive(Clone, Debug)]
pub struct Player {
    pub id: Id,
    pub name: String,
    pub instruments: Vec<Id>,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: Id,
    pub name: String,
    pub instrument_node: Option<Id>, // plugin node (CLAP or VST3); none = the built-in instrument
    pub note_port: u16,
    pub output_bus: Option<Id>,
    pub midi_channel: u8,
    pub gain_db: f64,
    pub pan: f64,
    pub mute: bool,
    pub solo: bool,
    /// Effect plugins after the instrument, in order (audio node ids).
    pub inserts: Vec<Id>,
    /// Post-fader sends to buses.
    pub sends: Vec<SendLevel>,
    /// Dynamics (with hairpins) also sent as this controller (1 modulation,
    /// 11 expression), for sample libraries; none: velocity only.
    pub dynamics_cc: Option<u8>,
    /// The MIDI program (0-127) and bank the instrument is told at the
    /// start, for plugins and General MIDI files; none: left alone.
    pub program: Option<u8>,
    pub bank: Option<u16>,
    /// Its expression map: what each playing technique does to the sound.
    pub techniques: Vec<TechniqueSwitch>,
    /// Its colour in the arrange view and mixer (0xRRGGBB); none: by position.
    pub color: Option<u32>,
    /// The folder it is shown in (tracks of one folder together, which the
    /// arrange view can fold away); empty: none.
    pub folder: String,
    /// An audio track: it plays `clips` (recorded or prepared sound) and
    /// has no instrument; no instrument of the score points at it.
    pub audio: bool,
    pub clips: Vec<AudioClip>,
}

/// A sound file placed on an audio track. Its place is fixed time: seconds
/// after the start of its movement as performed (tempo changes and repeats
/// do not move it).
#[derive(Clone, Debug, PartialEq)]
pub struct AudioClip {
    pub id: Id,
    pub name: String,
    /// The file, as chosen (absolute, or relative to the project file).
    pub file: String,
    pub movement: Id,
    /// Seconds from the movement's start to the clip's start.
    pub at: f64,
    /// Seconds into the file where it starts playing (trimmed off the front).
    pub offset: f64,
    /// Seconds played (the file's length less the trims; 0: to the file's end).
    pub length: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub gain_db: f64,
    pub mute: bool,
    /// The player on whose staff its cue ("Name ▸") is engraved; none: not
    /// shown in the score.
    pub cue: Option<Id>,
    /// The cue continues as a line to the clip's end.
    pub cue_line: bool,
    /// The fades' curves.
    pub fade_in_shape: FadeShape,
    pub fade_out_shape: FadeShape,
    /// Stretch markers: points of the file pinned to points of the clip as
    /// played, the sound between them stretched or squeezed to fit (see
    /// [`AudioClip::played_at`]). Sorted, both times rising. With markers,
    /// `offset` and `length` are in seconds as played.
    pub warp: Vec<WarpMarker>,
    /// How stretched sound is made.
    pub warp_mode: WarpMode,
}

/// A stretch marker: `file` seconds into the sound file play `played`
/// seconds into the stretched sound (both from the file's start).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpMarker {
    pub file: f64,
    pub played: f64,
}

/// How a clip's sound is stretched between its markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WarpMode {
    /// Longer or shorter at the same pitch.
    #[default]
    KeepPitch,
    /// Like tape: slower is lower, faster higher.
    Varispeed,
}

impl WarpMode {
    pub const ALL: [WarpMode; 2] = [WarpMode::KeepPitch, WarpMode::Varispeed];
    pub fn name(self) -> &'static str {
        match self {
            WarpMode::KeepPitch => "Keep pitch",
            WarpMode::Varispeed => "Varispeed (like tape)",
        }
    }
}

/// How a fade's level moves (a fade in, from silence; a fade out is the
/// same curve backwards).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FadeShape {
    /// Straight in level.
    #[default]
    Linear,
    /// Constant power: two clips crossfading this way keep their loudness.
    EqualPower,
    /// Slow at both ends, quick in the middle.
    SCurve,
    /// Most of the level early.
    Fast,
    /// Most of the level late.
    Slow,
}

impl FadeShape {
    pub const ALL: [FadeShape; 5] = [FadeShape::Linear, FadeShape::EqualPower, FadeShape::SCurve, FadeShape::Fast, FadeShape::Slow];

    /// The level (0..1) at `x` (0..1) of a fade in.
    pub fn gain(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            FadeShape::Linear => x,
            FadeShape::EqualPower => (x * std::f32::consts::FRAC_PI_2).sin(),
            FadeShape::SCurve => 0.5 - 0.5 * (x * std::f32::consts::PI).cos(),
            FadeShape::Fast => 1.0 - (1.0 - x) * (1.0 - x),
            FadeShape::Slow => x * x,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FadeShape::Linear => "Linear",
            FadeShape::EqualPower => "Equal power",
            FadeShape::SCurve => "S-curve",
            FadeShape::Fast => "Fast",
            FadeShape::Slow => "Slow",
        }
    }

    /// Its index in [`FadeShape::ALL`] (stored in the project file).
    pub fn code(self) -> u64 {
        FadeShape::ALL.iter().position(|s| *s == self).unwrap_or(0) as u64
    }

    pub fn from_code(c: u64) -> FadeShape {
        FadeShape::ALL.get(c as usize).copied().unwrap_or_default()
    }
}

impl AudioClip {
    pub fn new(id: Id, name: &str, file: &str, movement: Id, at: f64) -> AudioClip {
        AudioClip { id, name: name.into(), file: file.into(), movement, at, offset: 0.0, length: 0.0, fade_in: 0.0, fade_out: 0.0, gain_db: 0.0, mute: false, cue: None, cue_line: false, fade_in_shape: FadeShape::Linear, fade_out_shape: FadeShape::Linear, warp: vec![], warp_mode: WarpMode::KeepPitch }
    }

    /// Seconds into the file -> seconds into the stretched sound: straight
    /// between markers, from (0, 0) to the first; past the last, at the
    /// last stretch (so one marker sets the whole clip's speed).
    pub fn played_at(&self, file: f64) -> f64 {
        warp_map(&self.warp, file, |m| (m.file, m.played))
    }

    /// Seconds into the stretched sound -> seconds into the file.
    pub fn file_at(&self, played: f64) -> f64 {
        warp_map(&self.warp, played, |m| (m.played, m.file))
    }

    /// The stretched sound's length, for a file `file_seconds` long.
    pub fn played_length(&self, file_seconds: f64) -> f64 {
        self.played_at(file_seconds)
    }

    /// Whether it plays its file as recorded.
    pub fn unwarped(&self) -> bool {
        self.warp.iter().all(|m| (m.file - m.played).abs() < 1e-9)
    }

    /// A marker pinning the file at `played` (seconds into the stretched
    /// sound) there. The clip's start and end (when its length is set) are
    /// pinned first, as anchors, so moving a marker inside never moves the
    /// sound at either edge (see [`AudioClip::pin_edges`]). The new
    /// marker's index; none on or past an edge.
    pub fn add_marker(&mut self, played: f64) -> Option<usize> {
        const GAP: f64 = 0.01;
        self.pin_edges();
        let m = WarpMarker { file: self.file_at(played), played };
        if m.played <= GAP || self.warp.iter().any(|w| (w.played - played).abs() < GAP) {
            return None;
        }
        if played <= self.offset || (self.length > 0.0 && played >= self.offset + self.length) {
            return None;
        }
        let i = self.warp.partition_point(|w| w.played < played);
        self.warp.insert(i, m);
        Some(i)
    }

    /// Stretch anchors at the clip's start (when trimmed) and end (when its
    /// length is set), holding the sound there as it plays now.
    pub fn pin_edges(&mut self) {
        const GAP: f64 = 0.01;
        let pin = |c: &mut AudioClip, played: f64| {
            if played > GAP && !c.warp.iter().any(|w| (w.played - played).abs() < GAP) {
                let m = WarpMarker { file: c.file_at(played), played };
                let i = c.warp.partition_point(|w| w.played < played);
                c.warp.insert(i, m);
            }
        };
        pin(self, self.offset);
        if self.length > 0.0 {
            pin(self, self.offset + self.length);
        }
    }

    /// Trimmed to play from `offset` for `length` (seconds as played): the
    /// edges' anchors move to the new edges, holding the sound there as it
    /// plays now, and markers trimmed off go; nothing inside moves.
    pub fn trim_to(&mut self, offset: f64, length: f64) {
        if !self.warp.is_empty() {
            let (start, end) = (WarpMarker { file: self.file_at(offset), played: offset }, WarpMarker { file: self.file_at(offset + length), played: offset + length });
            // Old anchors left inside stay, as inner markers: they hold the
            // sound there.
            self.warp.retain(|m| m.played > offset + 0.01 && m.played < offset + length - 0.01);
            if offset > 0.01 {
                self.warp.insert(0, start);
            }
            self.warp.push(end);
        }
        (self.offset, self.length) = (offset, length);
    }

    /// Whether marker `i` is an anchor at the clip's start or end.
    pub fn is_edge_marker(&self, i: usize) -> bool {
        const GAP: f64 = 0.01;
        self.warp.get(i).is_some_and(|m| (m.played - self.offset).abs() < GAP || (self.length > 0.0 && (m.played - self.offset - self.length).abs() < GAP))
    }

    /// Marker `i` moved to `played`: kept between its neighbours, and the
    /// sound on either side stretched or squeezed at most [`MAX_STRETCH`]
    /// times (past the last marker the clip plays at the last stretch, so
    /// a marker dragged far off would otherwise make it hours long). The
    /// anchors at the clip's start and end never move.
    pub fn move_marker(&mut self, i: usize, played: f64) {
        const GAP: f64 = 0.01;
        if self.is_edge_marker(i) {
            return;
        }
        let Some(&m) = self.warp.get(i) else { return };
        let prev = if i == 0 { WarpMarker { file: 0.0, played: 0.0 } } else { self.warp[i - 1] };
        let df = m.file - prev.file;
        let mut lo = (prev.played + GAP).max(prev.played + df / MAX_STRETCH);
        let mut hi = prev.played + df * MAX_STRETCH;
        if let Some(next) = self.warp.get(i + 1) {
            let dn = next.file - m.file;
            lo = lo.max(next.played - dn * MAX_STRETCH);
            hi = hi.min(next.played - GAP).min(next.played - dn / MAX_STRETCH);
        }
        if lo <= hi && played.is_finite() {
            self.warp[i].played = played.clamp(lo, hi);
        }
    }
}

/// The most a stretch marker stretches or squeezes the sound beside it.
pub const MAX_STRETCH: f64 = 8.0;

/// Seconds into a stretched sound -> seconds into its file, for these
/// markers (see [`AudioClip::file_at`]).
pub fn warp_file_at(markers: &[WarpMarker], played: f64) -> f64 {
    warp_map(markers, played, |m| (m.played, m.file))
}

/// The piecewise-straight map through (0, 0) and the markers (`ends`:
/// a marker's (from, to)), continued past the last at its slope.
fn warp_map(markers: &[WarpMarker], x: f64, ends: impl Fn(&WarpMarker) -> (f64, f64)) -> f64 {
    let mut prev = (0.0, 0.0);
    let mut slope = 1.0;
    for m in markers {
        let (a, b) = ends(m);
        if a <= prev.0 {
            continue;
        }
        slope = (b - prev.1) / (a - prev.0);
        if x <= a {
            return prev.1 + (x - prev.0) * slope;
        }
        prev = (a, b);
    }
    prev.1 + (x - prev.0) * slope
}

/// One line of an expression map: a technique ("pizz.", "staccato"…) and
/// how the instrument is told.
#[derive(Clone, Debug, PartialEq)]
pub struct TechniqueSwitch {
    pub technique: String,
    pub action: SwitchAction,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwitchAction {
    /// A keyswitch: this key, pressed just before the note.
    Keyswitch(u8),
    Program(u8),
    /// A controller and value.
    Cc(u8, u8),
    /// The notes go out on this channel (0-15) instead.
    Channel(u8),
}

/// A track's send: how much of it goes to a bus.
#[derive(Clone, Debug, PartialEq)]
pub struct SendLevel {
    pub bus: Id,
    pub gain_db: f64,
    /// Taken before the track's fader and pan (a monitor mix), else after.
    pub pre: bool,
}

/// An effects bus (a reverb return): fed by tracks' sends or outputs, its
/// own effects and fader, into the master.
#[derive(Clone, Debug, PartialEq)]
pub struct Bus {
    pub id: Id,
    pub name: String,
    pub inserts: Vec<Id>,
    pub gain_db: f64,
    pub pan: f64,
    pub mute: bool,
    pub solo: bool,
    /// Another bus it goes into (a section into a group); none: the master.
    pub output: Option<Id>,
}

/// The master channel: every track and bus ends here.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Master {
    pub inserts: Vec<Id>,
    pub gain_db: f64,
}

/// An audio-graph node: a plugin, a bus, or the master output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// A CLAP or VST3 plugin (the bundle's extension says which); stored
    /// as "clap".
    Plugin,
    Bus,
    Master,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioNode {
    pub id: Id,
    pub kind: NodeKind,
    pub name: String,
    pub bundle: String,    // .clap or .vst3 path ("builtin:corinzia-ensemble" for the built-in instruments)
    pub plugin_id: String, // clap_plugin_descriptor.id, or the VST3 class id in hex
    pub bypassed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioEdge {
    pub from: Id,
    pub from_port: u32,
    pub to: Id,
    pub to_port: u32,
    pub gain: f64,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub title: String,
    pub composer: String,
    /// Under the title; lyricist top left, arranger under the composer;
    /// the copyright at the foot of the first page.
    pub subtitle: String,
    pub lyricist: String,
    pub arranger: String,
    pub copyright: String,
    /// The full score's layout and the parts'.
    pub layout: Layout,
    pub part_layout: Layout,
    pub sample_rate: f64,
    pub next_id: u64,
    pub players: Vec<Player>,
    pub instruments: Vec<Instrument>,
    pub tracks: Vec<Track>,
    pub buses: Vec<Bus>,
    pub master: Master,
    pub movements: Vec<Movement>,
    /// Byzantine chants, in Chrysanthine notation (corinzia-byz), saved
    /// as JSON in the project file's settings.
    pub chants: Vec<corinzia_byz::Chant>,
    /// The audio graph and the state chunks of its plugin nodes.
    pub nodes: Vec<AudioNode>,
    pub edges: Vec<AudioEdge>,
    pub plugin_state: std::collections::BTreeMap<Id, Arc<Vec<u8>>>,
    /// Playback with the phrasing rules (corinzia-perform's `phrasing`):
    /// phrase arches, the final ritardando, accents. Off: as written.
    pub phrasing: bool,
    /// The motif bank (see [`crate::motif`]).
    pub motifs: Vec<crate::motif::Motif>,
    /// The virtual room the players sit in, heard through a three-mic
    /// tree; none: the mixer alone (pan and faders).
    pub room: Option<Room>,
    /// The drum room the drum kits are recorded in, apart from the
    /// ensemble's room, with its own microphones; none: the kits sit in
    /// the main room with everyone else.
    pub drum_room: Option<DrumRoom>,
}

/// A room to play in: its floor (metres, x across from the left wall, y
/// from the wall behind the stage out into the hall), how long
/// its sound rings (reverberation time to −60 dB, seconds), how bright
/// its walls are, where the three-mic tree stands, and where each track's
/// player sits.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    /// Heard (off: the mixer's pans and faders alone, the room kept).
    pub on: bool,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub reverb_time: f64,
    /// 0 dull (curtains, wood) .. 1 bright (stone, glass).
    pub brightness: f64,
    /// The tree's centre (between its left and right microphones), and the
    /// distance between them; the middle one stands a third of that
    /// forward, towards the players (towards the stage).
    pub tree: (f64, f64),
    pub tree_width: f64,
    /// The buses the left, centre and right microphones are heard on (the
    /// ensemble's sound comes out of them; see `Editor::set_room`).
    pub mics: [Id; 3],
    /// The microphones beyond the tree: outriggers, a hall pair, other
    /// main arrays, spots (each on a bus of its own).
    pub extra: Vec<Mic>,
    /// Where the players sit; a track without a seat is placed by default.
    pub seats: Vec<Seat>,
}

/// A microphone beyond the tree: where it stands (metres, as seats) and
/// how high, where it points on the plan (`aim`, radians: 0 at the stage,
/// positive towards the right wall, π at the hall), its pickup pattern
/// (`pattern`: the first-order p in p + (1 − p)·cos θ: 1 omni, 0.5
/// cardioid, 0.25 hypercardioid, 0 figure-8), and its channel (bus).
#[derive(Clone, Debug, PartialEq)]
pub struct Mic {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub aim: f64,
    pub pattern: f64,
    pub bus: Id,
}

/// Sets of microphones beyond the tree that can be added to a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicSet {
    /// Two omnis wide at the stage's edges, level with the tree.
    Outriggers,
    /// Two cardioids far back in the hall, facing away from the stage.
    HallPair,
    /// Two cardioids 17 cm apart, 110° between them (at the tree).
    Ortf,
    /// Two coincident cardioids, 90° between them.
    Xy,
    /// Two coincident figure-8s, 90° between them.
    Blumlein,
    /// A cardioid forward and a figure-8 sideways, decoded to left and
    /// right (as a coincident pair of wide hypercardioid-like mics).
    MidSide,
    /// Two omnis 60 cm apart (A-B).
    SpacedPair,
    /// A cardioid over each section of players, pointing at it.
    SectionSpots,
}

impl MicSet {
    pub const ALL: [MicSet; 8] = [MicSet::Outriggers, MicSet::HallPair, MicSet::Ortf, MicSet::Xy, MicSet::Blumlein, MicSet::MidSide, MicSet::SpacedPair, MicSet::SectionSpots];

    pub fn name(self) -> &'static str {
        match self {
            MicSet::Outriggers => "Outriggers",
            MicSet::HallPair => "Hall pair",
            MicSet::Ortf => "ORTF pair",
            MicSet::Xy => "XY pair",
            MicSet::Blumlein => "Blumlein pair",
            MicSet::MidSide => "Mid-side pair",
            MicSet::SpacedPair => "Spaced pair (A-B)",
            MicSet::SectionSpots => "Section spots",
        }
    }
}

impl Mic {
    pub const OMNI: f64 = 1.0;
    pub const CARDIOID: f64 = 0.5;
    pub const FIGURE_8: f64 = 0.0;

    /// The pattern's name.
    pub fn pattern_name(p: f64) -> &'static str {
        match p {
            p if p > 0.85 => "omni",
            p if p > 0.6 => "wide cardioid",
            p if p > 0.4 => "cardioid",
            p if p > 0.3 => "supercardioid",
            p if p > 0.1 => "hypercardioid",
            _ => "figure-8",
        }
    }

    /// Its sensitivity to sound arriving from `dir` (any length; x across,
    /// y into the hall, z up): negative behind a figure-8's null.
    pub fn response(&self, dir: (f64, f64, f64)) -> f64 {
        let (x, y, z) = dir;
        let n = (x * x + y * y + z * z).sqrt().max(1e-9);
        let cos = (x * self.aim.sin() - y * self.aim.cos()) / n;
        self.pattern + (1.0 - self.pattern) * cos
    }

    /// The share of a diffuse field's energy it picks up (its random
    /// energy efficiency): 1 for an omni, ⅓ for a cardioid or figure-8.
    pub fn diffuse(&self) -> f64 {
        let p = self.pattern;
        p * p + (1.0 - p) * (1.0 - p) / 3.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub track: Id,
    pub x: f64,
    pub y: f64,
}

impl Room {
    /// An instrument's direct (close) microphone's level to start with
    /// (dB): under the tree, as engineers set spot microphones.
    pub const DIRECT_MIC_DB: f64 = -10.0;

    /// A room of this kind: (name, width, depth, height, reverberation
    /// time, brightness).
    pub const KINDS: [(&'static str, f64, f64, f64, f64, f64); 4] = [
        ("Studio", 14.0, 11.0, 5.0, 0.6, 0.4),
        ("Chamber hall", 20.0, 26.0, 10.0, 1.4, 0.5),
        ("Concert hall", 30.0, 42.0, 17.0, 2.0, 0.55),
        ("Church", 22.0, 50.0, 20.0, 3.6, 0.7),
    ];

    /// A room of kind `k` (of [`Room::KINDS`]): the stage at its far end,
    /// the tree over the podium in front of it.
    pub fn of_kind(k: usize) -> Room {
        let (_, width, depth, height, reverb_time, brightness) = Room::KINDS[k.min(Room::KINDS.len() - 1)];
        Room { on: true, width, depth, height, reverb_time, brightness, tree: (width / 2.0, (depth * 0.4).min(16.0)), tree_width: 2.0, mics: [0; 3], extra: vec![], seats: vec![] }
    }

    /// The microphones of `set` for this room (their buses still to be
    /// made), each with the pan its channel starts with.
    pub fn mic_set(&self, project: &Project, set: MicSet) -> Vec<(Mic, f64)> {
        let (tx, ty) = self.tree;
        let mic = |name: String, x: f64, y: f64, height: f64, aim_deg: f64, pattern: f64| Mic { name, x: x.clamp(0.5, self.width - 0.5), y: y.clamp(0.5, self.depth - 0.5), height, aim: aim_deg.to_radians(), pattern, bus: 0 };
        let pair = |name: &str, half: f64, dy: f64, height: f64, angle: f64, pattern: f64| {
            vec![(mic(format!("{name} L"), tx - half, ty + dy, height, -angle, pattern), -1.0), (mic(format!("{name} R"), tx + half, ty + dy, height, angle, pattern), 1.0)]
        };
        match set {
            // Wide of the tree, out towards the stage's edges.
            MicSet::Outriggers => pair("Outrigger", (self.width * 0.22).clamp(2.5, 7.0), -1.0, 3.5, 0.0, Mic::OMNI),
            // Halfway from the tree to the back wall, facing away.
            MicSet::HallPair => {
                let dy = ((self.depth - ty) * 0.6).max(2.0);
                let mut p = pair("Hall", (self.width * 0.15).clamp(1.5, 5.0), dy, 4.5, 180.0, Mic::CARDIOID);
                // (Facing the back wall: its left is the hall's left still.)
                for (m, _) in &mut p {
                    m.aim = if m.x < tx { (-170f64).to_radians() } else { 170f64.to_radians() };
                }
                p
            }
            MicSet::Ortf => pair("ORTF", 0.085, 0.0, 3.4, 55.0, Mic::CARDIOID),
            MicSet::Xy => pair("XY", 0.0, 0.0, 3.4, 45.0, Mic::CARDIOID),
            MicSet::Blumlein => pair("Blumlein", 0.0, 0.0, 3.4, 45.0, Mic::FIGURE_8),
            // M (cardioid, ½ + ½cos θ) ± S (figure-8 sideways, sin θ) is a
            // first-order mic: ½ + 1.118·cos(θ ∓ 63.4°), here normalised.
            MicSet::MidSide => pair("M-S", 0.0, 0.0, 3.4, 63.43, 0.5 / (0.5 + 1.25f64.sqrt())),
            MicSet::SpacedPair => pair("A-B", 0.3, 0.0, 3.4, 0.0, Mic::OMNI),
            MicSet::SectionSpots => {
                let tracks: Vec<&Track> = project.tracks.iter().filter(|t| !t.audio).collect();
                let kind_of = |t: &Track| project.instruments.iter().find(|i| i.track == Some(t.id)).and_then(|i| i.kind).map(|k| k.id).unwrap_or("");
                let seats = self.seats_in(project);
                // The sections: tracks sharing a place on the chart.
                type Section = (Place, String, Vec<(f64, f64)>);
                let mut groups: Vec<Section> = vec![];
                for t in &tracks {
                    let place = section_place(kind_of(t), &t.name);
                    let Some((_, at)) = seats.iter().find(|(id, _)| *id == t.id) else { continue };
                    match groups.iter_mut().find(|g| g.0 == place) {
                        Some(g) => g.2.push(*at),
                        None => groups.push((place, t.name.clone(), vec![*at])),
                    }
                }
                groups
                    .into_iter()
                    .map(|(_, name, at)| {
                        let n = at.len() as f64;
                        let (x, y) = (at.iter().map(|a| a.0).sum::<f64>() / n, at.iter().map(|a| a.1).sum::<f64>() / n);
                        // 1.5 m out from the section, towards the hall,
                        // pointing back at it.
                        let pan = ((x - tx) / (self.width / 2.0)).clamp(-1.0, 1.0);
                        (mic(format!("{name} spot"), x, y + 1.5, 2.6, 0.0, Mic::CARDIOID), pan)
                    })
                    .collect()
            }
        }
    }

    /// Where every instrument track's player sits: their own seat (dragged
    /// there), else their section's place in a standard orchestral seating
    /// plan (see [`section_place`]), several tracks of one section spread
    /// across its place.
    pub fn seats_in(&self, project: &Project) -> Vec<(Id, (f64, f64))> {
        // (Drum kits in a drum room of their own are not in this one.)
        let apart = project.drum_room.as_ref().is_some_and(|d| d.on);
        let kits = project.drum_kits();
        let tracks: Vec<&Track> = project.tracks.iter().filter(|t| !t.audio && !(apart && kits.contains(&t.id))).collect();
        let kind_of = |t: &Track| project.instruments.iter().find(|i| i.track == Some(t.id)).and_then(|i| i.kind).map(|k| k.id).unwrap_or("");
        let places: Vec<Place> = tracks.iter().map(|t| section_place(kind_of(t), &t.name)).collect();
        // The conductor's podium: just before the tree, facing the stage
        // (the players towards the wall behind it). In a room too small for
        // the whole chart, it is drawn in to fit.
        let (px, py) = (self.tree.0, self.tree.1 - 1.0);
        let reach = places.iter().map(|p| p.radius).fold(1.0, f64::max);
        let fit = ((py - 0.8) / reach).min((self.width / 2.0 - 0.8) / reach).clamp(0.2, 1.0);
        tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if let Some(s) = self.seats.iter().find(|s| s.track == t.id) {
                    return (t.id, (s.x, s.y));
                }
                let p = places[i];
                // Its place among the tracks sharing its section.
                let same: Vec<usize> = (0..tracks.len()).filter(|&j| places[j] == p).collect();
                let k = same.iter().position(|&j| j == i).unwrap_or(0);
                let a = (p.from + (p.to - p.from) * (k as f64 + 0.5) / same.len() as f64).to_radians();
                let (x, y) = (px + fit * p.radius * a.sin(), py - fit * p.radius * a.cos());
                (t.id, (x.clamp(0.5, self.width - 0.5), y.clamp(0.5, self.depth - 0.5)))
            })
            .collect()
    }
}

/// A section's place on the stage, seen from the podium: its distance
/// (m), and the angles (degrees, 0 straight ahead, negative to the
/// conductor's left) it spans.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub radius: f64,
    pub from: f64,
    pub to: f64,
}

/// The usual (American) seating of a symphony orchestra, as seating
/// charts give it: strings in front (first violins on the left, then
/// second violins, violas, cellos to the right, basses behind the
/// cellos), woodwinds in two rows behind them (flutes and oboes, then
/// clarinets and bassoons), horns behind on the left, trumpets, trombones
/// and tuba behind on the right, timpani and percussion at the back, harp
/// and keyboards on the left; soloists by the podium, a choir behind
/// everyone (sopranos, altos, tenors, basses from the left). By the
/// instrument's kind (the catalogue's id), else its name.
pub fn section_place(kind: &str, name: &str) -> Place {
    let n = name.to_lowercase();
    let second = n.contains(" ii") || n.contains(" 2") || n.contains("second");
    let at = |radius: f64, from: f64, to: f64| Place { radius, from, to };
    let kind = if kind.is_empty() {
        // No kind: guess from the name.
        ["violin", "viola", "cello", "double-bass", "piccolo", "flute", "oboe", "cor-anglais", "clarinet", "bassoon", "horn", "trumpet", "trombone", "tuba", "timpani", "harp", "piano", "celesta", "soprano", "alto", "tenor", "choir"]
            .into_iter()
            .find(|k| n.contains(&k.replace('-', " ")))
            .unwrap_or("")
    } else {
        kind
    };
    match kind {
        "violin" | "string-ensemble" if second => at(4.5, -42.0, -12.0),
        "violin" | "string-ensemble" => at(4.5, -82.0, -45.0),
        "viola" => at(4.5, 12.0, 42.0),
        "cello" => at(4.5, 45.0, 80.0),
        "double-bass" | "pizzicato-strings" => at(7.5, 58.0, 82.0),
        "harp" => at(7.5, -86.0, -70.0),
        "piano" | "celesta" | "harpsichord" | "organ" | "synth" | "accordion" => at(9.0, -78.0, -62.0),
        "piccolo" => at(7.5, -24.0, -20.0),
        "flute" | "recorder" => at(7.5, -19.0, -3.0),
        "oboe" => at(7.5, 3.0, 17.0),
        "cor-anglais" => at(7.5, 18.0, 22.0),
        "clarinet" | "clarinet-a" => at(9.0, -17.0, -3.0),
        "bass-clarinet" => at(9.0, -22.0, -18.0),
        "bassoon" => at(9.0, 3.0, 15.0),
        "contrabassoon" => at(9.0, 16.0, 20.0),
        "soprano-saxophone" | "alto-saxophone" | "tenor-saxophone" | "baritone-saxophone" => at(9.0, 22.0, 34.0),
        "horn" => at(10.5, -48.0, -24.0),
        "trumpet" | "trumpet-c" => at(11.0, 0.0, 14.0),
        "trombone" | "bass-trombone" => at(11.0, 14.0, 30.0),
        "tuba" => at(11.0, 31.0, 37.0),
        "timpani" => at(12.5, -16.0, -4.0),
        "snare-drum" | "bass-drum" | "cymbals" | "glockenspiel" | "vibraphone" | "marimba" | "xylophone" | "tubular-bells" | "steel-drum" | "percussion" | "drum-set" => at(12.5, 12.0, 40.0),
        "guitar" | "guitar-tab" | "electric-guitar" | "bass-guitar" => at(7.5, -64.0, -52.0),
        "voice" | "boy-soprano" => at(2.0, -12.0, 12.0),
        "soprano" => at(14.5, -40.0, -20.0),
        "alto" => at(14.5, -20.0, 0.0),
        "tenor" | "baritone" => at(14.5, 0.0, 20.0),
        "bass-voice" => at(14.5, 20.0, 40.0),
        "choir" | "boys-choir" | "childrens-choir" => at(14.5, -40.0, 40.0),
        _ => at(6.0, -30.0, 30.0),
    }
}

impl Default for Project {
    fn default() -> Self {
        Project {
            title: String::new(),
            composer: String::new(),
            subtitle: String::new(),
            lyricist: String::new(),
            arranger: String::new(),
            copyright: String::new(),
            layout: Layout::default(),
            part_layout: Layout::parts(),
            sample_rate: 48000.0,
            next_id: 1,
            players: vec![],
            instruments: vec![],
            tracks: vec![],
            buses: vec![],
            master: Master::default(),
            movements: vec![],
            chants: vec![],
            nodes: vec![],
            edges: vec![],
            room: None,
            drum_room: None,
            plugin_state: Default::default(),
            phrasing: false,
            motifs: vec![],
        }
    }
}

impl Project {
    pub fn allocate_id(&mut self) -> Id {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    /// The MIDI key a note written at `key` sounds on `instrument`: a drum
    /// set's sound for that staff position, else the key itself.
    pub fn sounding_key(&self, instrument: Id, key: i32) -> i32 {
        self.instrument(instrument).and_then(|i| i.drums.iter().find(|d| d.position.midi_key() == key)).map_or(key, |d| d.key as i32)
    }
    pub fn player(&self, id: Id) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }
    pub fn instrument(&self, id: Id) -> Option<&Instrument> {
        self.instruments.iter().find(|i| i.id == id)
    }
    pub fn bus(&self, id: Id) -> Option<&Bus> {
        self.buses.iter().find(|b| b.id == id)
    }

    /// A bus and the buses it goes into, in order (a loop is cut).
    pub fn bus_chain(&self, bus: Id) -> Vec<Id> {
        let mut chain = vec![];
        let mut at = Some(bus);
        while let Some(b) = at.and_then(|b| self.bus(b)) {
            if chain.contains(&b.id) {
                break;
            }
            chain.push(b.id);
            at = b.output;
        }
        chain
    }
    /// Instruments named only "Bass", "Basses", "B." (a singer or a double
    /// bass) made the one their score says (see
    /// [`crate::catalog::bass_in_context`]): `only`, else every such
    /// instrument. A section size taken from the name goes with it (a
    /// choir's basses are not a string section).
    pub fn settle_basses(&mut self, only: Option<Id>) {
        let order: Vec<Id> = self.players.iter().filter_map(|p| p.instruments.first().copied()).collect();
        let kind_of = |p: &Project, id: Id| p.instrument(id).and_then(|i| i.kind);
        let mut changes = Vec::new();
        for (k, &id) in order.iter().enumerate() {
            let Some(inst) = self.instrument(id) else { continue };
            if only.is_some_and(|o| o != id) || !crate::catalog::ambiguous_bass(&inst.name) {
                continue;
            }
            let player = inst.player;
            let lyrics = self.movements.iter().any(|m| m.lanes.iter().filter(|l| l.player == player).any(|l| l.voices.iter().any(|v| v.events.iter().any(|e| !e.lyrics.is_empty()))));
            let before = k.checked_sub(1).and_then(|j| kind_of(self, order[j]));
            let after = order.get(k + 1).and_then(|&j| kind_of(self, j));
            let others: Vec<Option<&crate::catalog::Kind>> = order.iter().filter(|&&o| o != id).map(|&o| kind_of(self, o)).collect();
            if let Some(kind) = crate::catalog::bass_in_context(lyrics, before, after, &others) {
                changes.push((id, kind));
            }
        }
        for (id, kind) in changes {
            if let Some(i) = self.instruments.iter_mut().find(|i| i.id == id) {
                if i.kind.map(|k| k.id) != Some(kind.id) {
                    i.kind = Some(kind);
                    i.players = if kind.section_strings { crate::catalog::players_of(&i.name) } else { None };
                }
            }
        }
    }

    pub fn track(&self, id: Id) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }
    pub fn node(&self, id: Id) -> Option<&AudioNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
}

#[cfg(test)]
mod warp_tests {
    use super::*;

    #[test]
    fn markers_map_file_time_to_played_time_and_back() {
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        assert!(c.unwarped() && c.played_at(3.0) == 3.0);
        // One marker: the whole clip at its speed (2 s of file in 3 s).
        assert_eq!(c.add_marker(2.0), Some(0));
        c.move_marker(0, 3.0);
        assert!((c.played_at(1.0) - 1.5).abs() < 1e-9 && (c.played_at(4.0) - 6.0).abs() < 1e-9);
        assert!((c.played_length(10.0) - 15.0).abs() < 1e-9);
        // A second marker further on: past it the sound plays at its own pace.
        let i = c.add_marker(6.0).unwrap();
        assert_eq!(c.warp[i].file, 4.0);
        c.move_marker(i, 5.0);
        assert!((c.played_at(3.0) - 4.0).abs() < 1e-9, "{}", c.played_at(3.0));
        for t in [0.5, 2.0, 3.7, 4.5, 9.0] {
            assert!((c.played_at(c.file_at(t)) - t).abs() < 1e-9);
        }
        // Markers stay in order.
        c.move_marker(1, 1.0);
        assert!(c.warp[1].played > c.warp[0].played);
    }

    #[test]
    fn a_marker_stretches_at_most_eight_times() {
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        c.add_marker(1.0);
        // Dragged far off: a 3-minute file would play for hours.
        c.move_marker(0, 100.0);
        assert!((c.warp[0].played - MAX_STRETCH).abs() < 1e-9, "{:?}", c.warp);
        assert!(c.played_length(180.0) <= 180.0 * MAX_STRETCH + 1e-6);
        c.move_marker(0, 0.0);
        assert!((c.warp[0].played - 1.0 / MAX_STRETCH).abs() < 1e-9);
        // Between two markers, the sound after is limited too.
        c.move_marker(0, 1.0);
        c.add_marker(2.0);
        c.move_marker(0, 1.95);
        assert!((2.0 - c.warp[0].played) * MAX_STRETCH >= 1.0 - 1e-9, "{:?}", c.warp);
        c.move_marker(0, f64::NAN);
        assert!(c.warp[0].played.is_finite());
    }

    #[test]
    fn the_first_marker_of_a_trimmed_clip_pins_its_start() {
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        c.offset = 2.0;
        c.add_marker(4.0);
        assert_eq!(c.warp.len(), 2);
        c.move_marker(1, 5.0);
        assert!((c.file_at(2.0) - 2.0).abs() < 1e-9, "the clip still starts at the same sound");
    }

    #[test]
    fn a_clips_start_and_end_are_anchors_inner_markers_never_move() {
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        (c.offset, c.length) = (1.0, 6.0);
        let i = c.add_marker(4.0).unwrap();
        assert_eq!(c.warp.len(), 3, "start, the marker, end: {:?}", c.warp);
        assert!(c.is_edge_marker(0) && c.is_edge_marker(2) && !c.is_edge_marker(i));
        let before = c.warp.clone();
        c.move_marker(i, 6.5);
        assert!((c.warp[i].played - 6.5).abs() < 1e-9);
        assert_eq!((c.warp[0], c.warp[2]), (before[0], before[2]), "the edges hold their sound");
        assert!((c.file_at(7.0) - 7.0).abs() < 1e-9 && (c.file_at(1.0) - 1.0).abs() < 1e-9);
        // Never dragged past an edge, and the edges themselves stay put.
        c.move_marker(i, 50.0);
        assert!(c.warp[i].played < 7.0);
        c.move_marker(0, 0.2);
        c.move_marker(2, 9.0);
        assert_eq!((c.warp[0], c.warp[2]), (before[0], before[2]));
        // No marker on or past an edge.
        assert_eq!(c.add_marker(8.0), None);
    }

    #[test]
    fn trimming_moves_the_anchors_to_the_new_edges() {
        let mut c = AudioClip::new(1, "a", "a.wav", 1, 0.0);
        (c.offset, c.length) = (1.0, 6.0);
        let i = c.add_marker(4.0).unwrap();
        c.move_marker(i, 5.0);
        let sound: Vec<f64> = [2.0, 3.0, 4.5, 5.5, 6.5].iter().map(|&t| c.file_at(t)).collect();
        for (offset, length) in [(2.0, 4.0), (0.5, 7.0), (0.0, 8.0)] {
            let mut t = c.clone();
            t.trim_to(offset, length);
            assert!(t.is_edge_marker(t.warp.len() - 1) && (offset <= 0.01 || t.is_edge_marker(0)), "{:?}", t.warp);
            assert_eq!(t.warp.iter().filter(|m| (m.played - 5.0).abs() < 1e-9).count(), 1, "the inner marker stays");
            for (&p, &f) in [2.0, 3.0, 4.5, 5.5, 6.5].iter().zip(&sound) {
                assert!((t.file_at(p) - f).abs() < 1e-9, "nothing inside moves: {offset} {length} {:?}", t.warp);
            }
        }
    }
}

/// A room for the drum kits alone: its floor (metres, x across, y from the
/// wall behind the kit out into the room), reverberation and walls as a
/// [`Room`]'s, where the kit stands, and the microphones around it (each
/// on a bus of its own, as a room's). The kit faces +y: its front (the
/// bass drum's head) towards the room.
#[derive(Clone, Debug, PartialEq)]
pub struct DrumRoom {
    /// Heard (off: the kits are in the main room again).
    pub on: bool,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub reverb_time: f64,
    pub brightness: f64,
    pub kit: (f64, f64),
    pub mics: Vec<Mic>,
}

impl DrumRoom {
    /// The kit's height above the floor (m): its middle, about the snare's.
    pub const KIT_HEIGHT: f64 = 0.7;

    /// Rooms to record drums in: (name, width, depth, height,
    /// reverberation time, brightness).
    pub const KINDS: [(&'static str, f64, f64, f64, f64, f64); 4] = [
        ("Dead booth", 4.5, 4.0, 2.7, 0.25, 0.3),
        ("Studio live room", 8.0, 7.0, 3.6, 0.6, 0.55),
        ("Big wooden room", 11.0, 9.0, 5.0, 1.0, 0.5),
        ("Stone room", 14.0, 12.0, 7.0, 1.8, 0.8),
    ];

    /// A drum room of kind `k` (of [`DrumRoom::KINDS`]), its kit standing
    /// in it, without microphones (see [`DrumRoom::standard_mics`]).
    pub fn of_kind(k: usize) -> DrumRoom {
        let (_, width, depth, height, reverb_time, brightness) = DrumRoom::KINDS[k.min(DrumRoom::KINDS.len() - 1)];
        DrumRoom { on: true, width, depth, height, reverb_time, brightness, kit: (width / 2.0, depth * 0.4), mics: vec![] }
    }

    /// The kind this room is, if it is one of [`DrumRoom::KINDS`] still.
    pub fn kind(&self) -> Option<usize> {
        DrumRoom::KINDS.iter().position(|k| (k.1, k.2, k.3, k.4) == (self.width, self.depth, self.height, self.reverb_time))
    }

    /// The microphones a drum kit is recorded with, placed around the kit
    /// (close ones pointing at it), each with its channel's pan and level
    /// (dB) to start with: the bass drum, snare, hi-hat and toms close; a
    /// spaced pair of overheads; a room pair out in front.
    pub fn standard_mics(&self) -> Vec<(Mic, f64, f64)> {
        let (kx, ky) = self.kit;
        let at = |name: &str, dx: f64, dy: f64, height: f64, pattern: f64, pan: f64, db: f64| {
            let (x, y) = ((kx + dx).clamp(0.3, self.width - 0.3), (ky + dy).clamp(0.3, self.depth - 0.3));
            // Facing the kit: (sin aim, −cos aim) along (kx − x, ky − y).
            let aim = if (kx - x).abs() + (ky - y).abs() < 1e-6 { 0.0 } else { (kx - x).atan2(-(ky - y)) };
            (Mic { name: name.into(), x, y, height: height.min(self.height - 0.2), aim, pattern, bus: 0 }, pan, db)
        };
        // (The drummer sits behind the kit, at −y, its pieces where
        // StruckKit has them; the pans are the
        // drummer's view: the hi-hat left, the floor tom right.)
        vec![
            at("Kick", 0.0, 0.45, 0.3, Mic::CARDIOID, 0.0, -14.0),
            at("Snare", -0.45, -0.3, 0.8, Mic::CARDIOID, -0.1, -14.0),
            at("Hi-hat", -0.5, 0.1, 1.0, Mic::CARDIOID, -0.5, -18.0),
            at("Rack tom", 0.15, 0.3, 1.0, Mic::CARDIOID, 0.2, -18.0),
            at("Floor tom", 0.55, 0.05, 0.7, Mic::CARDIOID, 0.6, -18.0),
            at("Overhead L", -0.6, 0.0, 1.8, Mic::CARDIOID, -1.0, -8.0),
            at("Overhead R", 0.6, 0.0, 1.8, Mic::CARDIOID, 1.0, -8.0),
            at("Room L", -1.6, 2.6, 1.6, Mic::OMNI, -1.0, -4.0),
            at("Room R", 1.6, 2.6, 1.6, Mic::OMNI, 1.0, -4.0),
        ]
    }
}

impl Project {
    /// The tracks a drum kit plays (an instrument of a drum-set kind).
    pub fn drum_kits(&self) -> Vec<Id> {
        let mut kits: Vec<Id> = self.tracks.iter().filter(|t| !t.audio).map(|t| t.id).filter(|&t| self.instruments.iter().any(|i| i.track == Some(t) && i.kind.is_some_and(|k| k.drums == crate::catalog::Drums::Kit))).collect();
        kits.dedup();
        kits
    }

    /// The tracks heard in the drum room: the drum kits while it is on.
    pub fn in_drum_room(&self) -> Vec<Id> {
        if self.drum_room.as_ref().is_some_and(|d| d.on) { self.drum_kits() } else { vec![] }
    }
}
