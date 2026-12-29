//! The notation of one movement, as the engraver and the exporters read it
//! (built from the model by `corinzia_model::notation::score`): maps,
//! structure marks and parts with voices of events. Positions and durations
//! are exact whole-note fractions.

use crate::frac::Frac;

/// Ids for what is drawn but is not an element with an id of its own: the
/// page header, tempo marks (by index) and dynamics (by their event).
pub mod ids {
    pub const PROJECT_TITLE: u64 = u64::MAX - 1;
    pub const MOVEMENT_TITLE: u64 = u64::MAX - 2;
    pub const COMPOSER: u64 = u64::MAX - 3;
    pub const SUBTITLE: u64 = u64::MAX - 4;
    pub const LYRICIST: u64 = u64::MAX - 5;
    pub const ARRANGER: u64 = u64::MAX - 6;
    pub const COPYRIGHT: u64 = u64::MAX - 7;
    const TEMPO: u64 = 1 << 62;
    const DYNAMIC: u64 = 1 << 61;
    const LYRIC: u64 = 1 << 60; // verse in bits 52..60
    const HAIRPIN: u64 = TEMPO | DYNAMIC;
    const METER: u64 = TEMPO | LYRIC;
    const TAGS: u64 = TEMPO | DYNAMIC | LYRIC;
    pub fn tempo(index: usize) -> u64 {
        TEMPO | index as u64
    }
    pub fn dynamic(event: u64) -> u64 {
        DYNAMIC | event
    }
    /// A hairpin, by the event it starts on.
    pub fn hairpin(event: u64) -> u64 {
        HAIRPIN | event
    }
    pub fn lyric(event: u64, verse: u8) -> u64 {
        LYRIC | (verse as u64) << 52 | event
    }
    /// A divisi's "div." (`end` false) or "unis." text, by the divisi's id.
    pub fn divisi(id: u64, end: bool) -> u64 {
        1 << 59 | (end as u64) << 58 | id
    }
    /// A time signature, by its meter's index.
    pub fn meter(index: usize) -> u64 {
        METER | index as u64
    }
    /// The meter's index, if `id` is a time signature's.
    pub fn as_meter(id: u64) -> Option<usize> {
        (id < PROJECT_TITLE - 8 && id & TAGS == METER).then_some((id & !TAGS) as usize)
    }
    /// The tempo mark's index, if `id` is one.
    pub fn as_tempo(id: u64) -> Option<usize> {
        (id < PROJECT_TITLE - 8 && id & TAGS == TEMPO).then_some((id & !TAGS) as usize)
    }
    /// The event whose dynamic this is, if `id` is one.
    pub fn as_dynamic(id: u64) -> Option<u64> {
        (id < PROJECT_TITLE - 8 && id & TAGS == DYNAMIC).then_some(id & !TAGS)
    }
    /// The event a hairpin starts on, if `id` is one.
    pub fn as_hairpin(id: u64) -> Option<u64> {
        (id < PROJECT_TITLE - 8 && id & TAGS == HAIRPIN).then_some(id & !TAGS)
    }
    /// The event and verse of a lyric, if `id` is one.
    pub fn as_lyric(id: u64) -> Option<(u64, u8)> {
        (id < PROJECT_TITLE - 8 && id & TAGS == LYRIC).then_some((id & ((1 << 52) - 1), (id >> 52) as u8))
    }
}

#[derive(Debug, Clone)]
pub struct Score {
    /// The movement's title.
    pub title: String,
    /// The work's title and composer (the page header).
    pub work_title: String,
    pub composer: String,
    /// A part's instrument, printed top left of the first page.
    pub instrument: String,
    /// The work's subtitle; lyricist (left) and arranger (under the
    /// composer); the copyright line at the foot of the first page.
    pub subtitle: String,
    pub lyricist: String,
    pub arranger: String,
    pub copyright: String,
    /// Breaks by hand before the bars starting here: (at, page break).
    pub breaks: Vec<(Frac, bool)>,
    pub length: Frac,
    pub tempo: Vec<Tempo>,
    pub meter: Vec<Meter>,
    pub keys: Vec<Key>,
    pub barlines: Vec<Barline>,
    pub endings: Vec<Ending>,
    pub marks: Vec<Frac>,
    /// Segno, coda, Fine and the D.C./D.S. jumps.
    pub navigation: Vec<NavMark>,
    pub parts: Vec<Part>,
    pub slurs: Vec<Slur>,
    /// Text, pictures and blank pages between the systems.
    pub frames: Vec<Frame>,
    /// Text boxes placed on the pages by hand (see [`Annotation`]).
    pub annotations: Vec<Annotation>,
}

/// A text box on page `page` of the movement: its top left (staff spaces
/// from the page's top left), its lines' width (they wrap), its size.
#[derive(Debug, Clone, PartialEq)]
pub struct Annotation {
    pub id: u64,
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub size: f32,
    pub text: String,
}

/// A frame on the page before the system starting at `at` (after the
/// last one at the end).
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub id: u64,
    pub at: Frac,
    pub kind: FrameKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FrameKind {
    /// Lines of text, centred, this size (staff spaces).
    Text { text: String, size: f32 },
    /// A PNG or JPEG file's bytes, this tall in millimetres.
    Picture { data: std::sync::Arc<Vec<u8>>, height_mm: f32 },
    /// A page left empty.
    Blank,
}

/// A navigation mark: the segno and coda signs at the start of their bar;
/// "To Coda", Fine and the jumps at the end of theirs (`at` is that
/// barline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Segno,
    Coda,
    ToCoda,
    Fine,
    /// D.C. / D.S., then `al`: play to the end, to Fine, or to "To Coda"
    /// and on at the coda.
    DaCapo(NavTo),
    DalSegno(NavTo),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTo {
    End,
    Fine,
    Coda,
}

impl Nav {
    /// The words written for it (the signs have none).
    pub fn text(self) -> &'static str {
        match self {
            Nav::Segno | Nav::Coda => "",
            Nav::ToCoda => "To Coda",
            Nav::Fine => "Fine",
            Nav::DaCapo(NavTo::End) => "D.C.",
            Nav::DaCapo(NavTo::Fine) => "D.C. al Fine",
            Nav::DaCapo(NavTo::Coda) => "D.C. al Coda",
            Nav::DalSegno(NavTo::End) => "D.S.",
            Nav::DalSegno(NavTo::Fine) => "D.S. al Fine",
            Nav::DalSegno(NavTo::Coda) => "D.S. al Coda",
        }
    }
    /// A short code for files: "segno", "coda", "tocoda", "fine", "dc",
    /// "dc-fine", "dc-coda", "ds", "ds-fine", "ds-coda".
    pub fn code(self) -> &'static str {
        match self {
            Nav::Segno => "segno",
            Nav::Coda => "coda",
            Nav::ToCoda => "tocoda",
            Nav::Fine => "fine",
            Nav::DaCapo(NavTo::End) => "dc",
            Nav::DaCapo(NavTo::Fine) => "dc-fine",
            Nav::DaCapo(NavTo::Coda) => "dc-coda",
            Nav::DalSegno(NavTo::End) => "ds",
            Nav::DalSegno(NavTo::Fine) => "ds-fine",
            Nav::DalSegno(NavTo::Coda) => "ds-coda",
        }
    }
    pub fn from_code(c: &str) -> Option<Nav> {
        [
            Nav::Segno,
            Nav::Coda,
            Nav::ToCoda,
            Nav::Fine,
            Nav::DaCapo(NavTo::End),
            Nav::DaCapo(NavTo::Fine),
            Nav::DaCapo(NavTo::Coda),
            Nav::DalSegno(NavTo::End),
            Nav::DalSegno(NavTo::Fine),
            Nav::DalSegno(NavTo::Coda),
        ]
        .into_iter()
        .find(|n| n.code() == c)
    }
    /// Marks at the start of a bar (the signs); the rest end one.
    pub fn at_bar_start(self) -> bool {
        matches!(self, Nav::Segno | Nav::Coda)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavMark {
    pub id: u64,
    pub at: Frac,
    pub kind: Nav,
}

#[derive(Debug, Clone)]
pub struct Tempo {
    pub id: u64, // `ids::tempo(index)`
    pub at: Frac,
    pub bpm: f64,
    pub text: String,
    /// Changing gradually to the next mark (rit., accel.).
    pub ramp: bool,
    /// Not engraved (a faint sign on screen).
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy)]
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
    /// Its signature not engraved (and taking no room).
    pub hidden: bool,
    /// Written as C (4/4) or ¢ (2/2).
    pub common: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub at: Frac,
    pub fifths: i32,
    pub minor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarKind {
    Double,
    Final,
    RepeatStart,
    RepeatEnd,
    RepeatBoth,
}

#[derive(Debug, Clone, Copy)]
pub struct Barline {
    pub at: Frac,
    pub kind: BarKind,
}

#[derive(Debug, Clone)]
pub struct Ending {
    pub from: Frac,
    pub to: Frac,
    pub numbers: Vec<u8>,
}

impl Part {
    /// The key shift in force at `at`.
    pub fn key_shift_at(&self, at: Frac) -> i32 {
        self.key_shifts.iter().rev().find(|(t, _)| *t <= at).map(|(_, s)| *s).unwrap_or(self.key_shift)
    }

    /// Unpitched (a percussion staff, whatever its clef: a percussion
    /// clef, a drum map or notehead shapes): no key signature, no
    /// accidentals.
    pub fn unpitched(&self) -> bool {
        !self.head_shapes.is_empty() || !self.drums.is_empty() || self.clef == "percussion"
    }
}

#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub abbr: String,
    pub clef: String,
    pub clefs: Vec<ClefChange>,
    pub texts: Vec<Text>,
    /// Chord symbols above the staff.
    pub chords: Vec<ChordSymbol>,
    pub voices: Vec<Voice>,
    /// This staff and the next are one instrument's (a piano's): joined by
    /// a brace and barlines, named once.
    pub brace: bool,
    /// The staff's key differs from the score's by this many fifths (a
    /// transposing instrument in a transposed score).
    pub key_shift: i32,
    /// Later changes of `key_shift` (an instrument change to one that
    /// transposes differently), at bar starts, sorted.
    pub key_shifts: Vec<(Frac, i32)>,
    /// Staves next to each other with the same non-zero group share a
    /// bracket (an instrument family) and barlines.
    pub group: u32,
    /// Octave lines and pedal marks on this staff.
    pub lines: Vec<LineSpan>,
    /// Notehead shapes by staff position (a percussion map): (diatonic
    /// position, step + 7 × octave; 1 x, 2 circled x, 3 diamond, 4 triangle).
    pub head_shapes: Vec<(i32, u8)>,
    /// Events written on another staff: (event id, staves down; -1 up).
    pub cross: Vec<(u64, i8)>,
    /// A tablature staff under this one: open strings (MIDI keys, lowest
    /// first); empty for none.
    pub tab: Vec<u8>,
    /// The tablature's capo fret (0: none).
    pub capo: u8,
    /// A percussion staff's sounds: (diatonic position, name, MIDI key).
    pub drums: Vec<(i32, String, u8)>,
    /// The instruments the staff's player holds from when on (the first at 0).
    pub instruments: Vec<(Frac, String)>,
    /// The instrument's transposition as (diatonic steps, semitones),
    /// written minus sounding: (1, 2) for a B♭ clarinet.
    pub transposition: (i32, i32),
    /// An audio track's staff: one line, no clef, key or time signature;
    /// its clips are its texts (each a file's name, boxed, where the clip
    /// starts) with a [`LineKind::Cue`] line each to where it ends.
    pub audio: bool,
    /// The staff's size: 1 full, less for a small staff (its staff space
    /// this much of the others').
    pub scale: f32,
    /// An ossia: a small staff over the next one, shown only over the bars
    /// it has notes in.
    pub ossia: bool,
    /// 0 for a player's own staff; k (2 or more) for the staff of a
    /// divided section's k-th division, under the main staff.
    pub division: u8,
    /// A division's staff: the passages it shows in (systems without one
    /// leave it out).
    pub divisi: Vec<(Frac, Frac)>,
}

/// A line over `[from, to)` of a staff.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineSpan {
    pub id: u64,
    pub from: Frac,
    pub to: Frac,
    pub kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Notes written this many octaves from where they sound: 1 = 8va
    /// (written an octave lower), -1 = 8vb, 2 = 15ma, -2 = 15mb.
    Octave(i8),
    /// The sustain pedal held.
    Pedal,
    /// An audio clip sounding: its cue text (the part's text with the same
    /// id) and a line to where the clip ends.
    Cue,
    /// A trill held through the span: "tr" and a wavy line.
    Trill,
    /// Whole bars written as a repeat of the bar (1), two bars (2) or four
    /// bars (4) before: the sign in place of the music, which is still
    /// there (a copy kept in step) and plays.
    BarRepeat(u8),
    /// Whole bars written as rhythm slashes, one a beat (the music, if any,
    /// still plays).
    Slash,
}

impl LineKind {
    pub fn code(self) -> &'static str {
        match self {
            LineKind::Octave(1) => "8va",
            LineKind::Octave(-1) => "8vb",
            LineKind::Octave(2) => "15ma",
            LineKind::Octave(-2) => "15mb",
            LineKind::Octave(_) => "8va",
            LineKind::Pedal => "ped",
            LineKind::Cue => "cue",
            LineKind::Trill => "trill",
            LineKind::BarRepeat(2) => "repeat2",
            LineKind::BarRepeat(4) => "repeat4",
            LineKind::BarRepeat(_) => "repeat1",
            LineKind::Slash => "slash",
        }
    }

    /// Lines of one family give way to each other (octave lines, pedals,
    /// cues, trills, bar repeats and slashes).
    pub fn family(self) -> u8 {
        match self {
            LineKind::Octave(_) => 0,
            LineKind::Pedal => 1,
            LineKind::Cue => 2,
            LineKind::Trill => 3,
            LineKind::BarRepeat(_) | LineKind::Slash => 4,
        }
    }
    pub fn from_code(c: &str) -> Option<LineKind> {
        Some(match c {
            "8va" => LineKind::Octave(1),
            "8vb" => LineKind::Octave(-1),
            "15ma" => LineKind::Octave(2),
            "15mb" => LineKind::Octave(-2),
            "ped" => LineKind::Pedal,
            "cue" => LineKind::Cue,
            "trill" => LineKind::Trill,
            "repeat1" => LineKind::BarRepeat(1),
            "repeat2" => LineKind::BarRepeat(2),
            "repeat4" => LineKind::BarRepeat(4),
            "slash" => LineKind::Slash,
            _ => return None,
        })
    }
}

/// A chord symbol: written root, quality and bass, e.g. "F♯m7♭5/E".
#[derive(Debug, Clone)]
pub struct ChordSymbol {
    pub at: Frac,
    pub text: String,
    pub id: u64,
    pub kind: SymbolKind,
}

/// What a chord-symbol-like mark is: a chord symbol, a chord symbol with
/// its fretboard diagram, figured bass, a Roman numeral, or a harp's
/// pedal diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum SymbolKind {
    #[default]
    Chord,
    Fret,
    Figures,
    Roman,
    Harp,
}

impl SymbolKind {
    pub fn code(self) -> &'static str {
        match self {
            SymbolKind::Chord => "chord",
            SymbolKind::Fret => "fret",
            SymbolKind::Figures => "figures",
            SymbolKind::Roman => "roman",
            SymbolKind::Harp => "harp",
        }
    }
    pub fn from_code(c: &str) -> SymbolKind {
        match c {
            "fret" => SymbolKind::Fret,
            "figures" => SymbolKind::Figures,
            "roman" => SymbolKind::Roman,
            "harp" => SymbolKind::Harp,
            _ => SymbolKind::Chord,
        }
    }
    /// A chord name (transposed with the music).
    pub fn is_chord(self) -> bool {
        matches!(self, SymbolKind::Chord | SymbolKind::Fret)
    }
}


/// One syllable of a verse under a note.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyric {
    pub verse: u8,
    pub text: String,
    /// A hyphen joins it to the next syllable (the word goes on).
    pub hyphen: bool,
    /// An extender line runs through the following notes (a melisma).
    pub extend: bool,
}

#[derive(Debug, Clone)]
pub struct ClefChange {
    pub at: Frac,
    pub clef: String,
}

#[derive(Debug, Clone)]
pub struct Text {
    pub id: u64,
    pub at: Frac,
    pub text: String,
    pub technique: bool,
}

#[derive(Debug, Clone)]
pub struct Voice {
    pub index: u8,
    pub events: Vec<Event>,
    /// Tuplets: `actual` in the time of `normal` over `[start, start + length)`.
    pub tuplets: Vec<Tuplet>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tuplet {
    pub start: Frac,
    pub length: Frac,
    pub actual: i64,
    pub normal: i64,
}

#[derive(Debug, Clone)]
pub struct Event {
    pub id: u64, // ElementId (rests: the event; notes: see Pitch::id)
    pub start: Frac,
    pub dur: Frac,
    pub pitches: Vec<Pitch>, // empty = rest
    pub art: u32,
    pub dynamic: Option<String>, // "pp" .. "fff"
    pub spans: u16,
    pub lyrics: Vec<Lyric>,
    /// Grace notes before it.
    pub graces: Vec<Grace>,
    /// Fingers, bottom head to top (0 for none).
    pub fingering: Vec<u8>,
    /// Strings chosen by hand, bottom head to top (1 the highest; 0 auto).
    pub strings: Vec<u8>,
}

/// A slur from one note to another: event ids, possibly in different
/// voices or staves of a player. Slurs may nest and overlap. `dir`: the
/// side chosen by hand (0 automatic, 1 above, -1 below); the shape is
/// always the engraver's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slur {
    pub id: u64,
    pub from: u64,
    pub to: u64,
    pub dir: i8,
}

#[derive(Debug, Clone)]
pub struct Grace {
    pub id: u64,
    pub pitches: Vec<Pitch>,
    pub base: u8,
    pub slash: bool,
    pub slur: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Pitch {
    pub id: u64, // notehead ElementId
    pub step: u8, // 0 = C .. 6 = B
    pub alter: i8,
    pub octave: i8,
    pub tie: bool,
}

// Bits shared with corinzia::model (Articulation, SpanMark).
pub mod art {
    pub const STACCATO: u32 = 1 << 0;
    pub const ACCENT: u32 = 1 << 1;
    pub const TENUTO: u32 = 1 << 2;
    pub const MARCATO: u32 = 1 << 3;
    pub const FERMATA: u32 = 1 << 4;
    pub const STACCATISSIMO: u32 = 1 << 5;
    pub const TRILL: u32 = 1 << 6;
    pub const MORDENT: u32 = 1 << 7;
    pub const TURN: u32 = 1 << 8;
    pub const TREMOLO: u32 = 1 << 9;
    pub const ARPEGGIO: u32 = 1 << 10;
    pub const BREATH: u32 = 1 << 11;
    pub const CAESURA: u32 = 1 << 12;
    pub const UP_BOW: u32 = 1 << 13;
    pub const DOWN_BOW: u32 = 1 << 14;
    /// A cue: written small, not played.
    pub const CUE: u32 = 1 << 15;
    /// A choke (a cymbal's): the player grabs it as the note ends, so it
    /// rings for the note's written length and stops.
    pub const CHOKE: u32 = 1 << 16;
}
/// The clefs by name.
pub mod clef {
    /// The clefs: name (LilyPond's), sign, the line it sits on (1 the
    /// bottom), octaves up or down. Percussion and tablature read as treble.
    pub const CLEFS: [(&str, char, i32, i32); 18] = [
        ("treble", 'G', 2, 0),
        ("treble_8", 'G', 2, -1),
        ("treble^8", 'G', 2, 1),
        ("treble_15", 'G', 2, -2),
        ("treble^15", 'G', 2, 2),
        ("french", 'G', 1, 0),
        ("soprano", 'C', 1, 0),
        ("mezzosoprano", 'C', 2, 0),
        ("alto", 'C', 3, 0),
        ("tenor", 'C', 4, 0),
        ("baritone", 'C', 5, 0),
        ("varbaritone", 'F', 3, 0),
        ("bass", 'F', 4, 0),
        ("bass_8", 'F', 4, -1),
        ("bass^8", 'F', 4, 1),
        ("bass_15", 'F', 4, -2),
        ("subbass", 'F', 5, 0),
        ("percussion", 'P', 3, 0),
    ];

    /// A clef's sign, line and octave (treble for an unknown name).
    pub fn spec(clef: &str) -> (char, i32, i32) {
        CLEFS.iter().find(|c| c.0 == clef).map_or(('G', 2, 0), |c| (c.1, c.2, c.3))
    }

    /// Diatonic step (step + 7 * octave; C4 = 28) on the clef's middle
    /// line: the sign's note (G4, F3, C4) on its line, an octave clef's
    /// octaves away. Percussion reads as treble (as in MusicXML).
    pub fn middle(clef: &str) -> i32 {
        let (sign, line, octave) = spec(clef);
        let note = match sign {
            'F' => 3 + 7 * 3,
            'C' => 7 * 4,
            'P' => return 6 + 7 * 4,
            _ => 4 + 7 * 4,
        };
        note - 2 * (line - 3) + 7 * octave
    }
}

pub mod span {
    /// A glissando from this note to the next of its voice.
    pub const GLISS: u16 = 1 << 0;
    /// This note and the next of its voice are a tremolo between them,
    /// written each at their combined value with strokes between.
    pub const TREM_PAIR: u16 = 1 << 1;
    pub const CRESC_START: u16 = 1 << 2;
    pub const DIM_START: u16 = 1 << 3;
    pub const HAIRPIN_END: u16 = 1 << 4;
    /// Beams by hand: a new beam starts at this note; the beam goes on
    /// from the previous note into this one; no beam (a flag).
    pub const BEAM_BREAK: u16 = 1 << 5;
    pub const BEAM_JOIN: u16 = 1 << 6;
    pub const NO_BEAM: u16 = 1 << 7;
    pub const BEAMS: u16 = BEAM_BREAK | BEAM_JOIN | NO_BEAM;
    /// Let ring (laissez vibrer): short ties into nothing; the note rings on.
    pub const LET_RING: u16 = 1 << 8;
    /// A crescendo or diminuendo starting here written in words ("cresc.",
    /// "dim.") and a dashed line, not a hairpin.
    pub const TEXT_HAIRPIN: u16 = 1 << 9;
    /// A tremolo's strokes (on one note, or between two): two bits, 0 for
    /// three (the unmeasured default), else 1, 2 or 4. See `strokes`.
    pub const STROKES: u16 = 0b11 << 10;
    /// A glissando drawn as a wavy line.
    pub const WAVY: u16 = 1 << 12;

    /// How many strokes a tremolo on this note has (1 to 4).
    pub fn strokes(spans: u16) -> u8 {
        match (spans & STROKES) >> 10 {
            0 => 3,
            1 => 1,
            2 => 2,
            _ => 4,
        }
    }
    /// The `STROKES` bits for `n` strokes (3 and anything else unknown: 0).
    pub fn strokes_bits(n: u8) -> u16 {
        (match n {
            1 => 1,
            2 => 2,
            4 => 3,
            _ => 0,
        }) << 10
    }
    /// The length of one repeated note of a tremolo of `strokes` strokes on
    /// a note whose written value has `flags` flags or beams (a pair counts
    /// its combined value): an eighth per stroke and flag. Three or more
    /// strokes are unmeasured: as fast as they go, written as 32nds.
    pub fn tremolo_unit(strokes: u8, flags: u8) -> crate::frac::Frac {
        let s = (strokes + flags).clamp(1, 5);
        crate::frac::Frac::new(1, 4 << s)
    }
}

