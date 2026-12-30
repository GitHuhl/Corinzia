//! The engraver: a score into a display list, on one endless line (the
//! editor's Panorama view, [`layout_line`]) or on pages ([`layout_pages`]).
//!
//! Pipeline: split events at barlines into notatable pieces (`music`) -> per
//! measure, rhythmic columns shared by all staves -> x positions (`spacing`)
//! -> the staves, notes and marks into a display list -> systems on pages
//! (`pages`).
//!
//! Here: the options, the data the modules share (measures, notes,
//! spanners) and the [`Engraver`]'s core: preparing the notes, the order
//! things are drawn in, and the skylines that keep marks apart. The drawing
//! is in the modules, one per kind of thing: `staff`, `notes`, `beams`,
//! `ties`, `scripts`, `spanners` (slurs), `tuplets`, `dynamics`, `text`.

mod music;
mod spacing;
mod prefatory;
mod staff;
mod notes;
mod beams;
mod ties;
mod scripts;
mod spanners;
mod tuplets;
mod dynamics;
mod text;
mod pages;
mod page_breaking;
mod spacer;
mod outside;
mod system_cache;
pub use system_cache::set_reuse;
pub mod symbols;

use music::*;
use spacing::*;
use staff::*;
use notes::*;
use text::*;
use pages::*;
pub use music::clef_middle;
pub use pages::{annotation_height, annotation_lines, first_system_indent, layout_pages, PageSpec, ANNOTATION_LEADING};

use crate::display::{pt, text_width, Column, DisplayList, Item, StaffGeom};
use crate::skyline::Skyline;
use crate::font::{Font, Glyph};
use corinzia_score::score::{art, ids, span, BarKind, Frame, FrameKind, Key, LineKind, Nav, Part, Pitch, Score, SymbolKind};
use corinzia_score::values::{decompose, decompose_rest, NoteValue};
use corinzia_score::beams::beam_beat;
use corinzia_score::Frac;

#[derive(Clone, Debug)]
pub struct Options {
    /// Least distance between adjacent staves (top line to top line), in
    /// staff spaces: LilyPond's `basic-distance` of `staff-staff-spacing`.
    pub staff_distance: f32,
    pub margin: f32,
    /// Instrument names left of the system.
    pub names: bool,
    /// Runs of empty bars as one multi-bar rest (parts).
    pub multirest: bool,
    /// Note spacing, 1.0 as LilyPond's.
    pub spacing: f32,
    /// Staves with nothing to play in a system left out of it (from the
    /// second system on: a "French" score).
    pub hide_empty: bool,
    /// Which bars are numbered, and how.
    pub bar_numbers: BarNumberStyle,
    /// The music font.
    pub music_font: crate::font::MusicFont,
    /// Points per staff space when printed, for the line thickness (0:
    /// the font's own).
    pub space_pt: f32,
    /// Sizes and faces of each kind of text.
    pub text: TextStyles,
    /// The text font family (see `display::TEXT_FAMILIES`).
    pub text_font: String,
    /// The first system's indent from the margin, in staff spaces (set from
    /// LilyPond's 15 mm when laid out on pages; 0: none). Its instrument
    /// names are centred in it.
    pub indent: f32,
}

/// A kind of text's look: its size (a factor of the default), italic,
/// bold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub scale: f32,
    pub italic: bool,
    pub bold: bool,
}

impl TextStyle {
    const fn new(italic: bool, bold: bool) -> TextStyle {
        TextStyle { scale: 1.0, italic, bold }
    }
}

/// The text styles of a layout, by kind of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyles {
    pub title: TextStyle,
    /// Subtitle, composer, lyricist, arranger.
    pub credits: TextStyle,
    /// A tempo mark's words (its metronome mark follows their size).
    pub tempo: TextStyle,
    pub expression: TextStyle,
    pub technique: TextStyle,
    pub lyrics: TextStyle,
    pub chords: TextStyle,
    /// Instrument names left of the staves.
    pub names: TextStyle,
}

impl Default for TextStyles {
    fn default() -> Self {
        TextStyles {
            title: TextStyle::new(false, true),
            credits: TextStyle::new(false, false),
            tempo: TextStyle::new(false, true),
            expression: TextStyle::new(true, false),
            technique: TextStyle::new(false, false),
            lyrics: TextStyle::new(false, false),
            chords: TextStyle::new(false, false),
            names: TextStyle::new(false, false),
        }
    }
}
impl Default for Options {
    fn default() -> Self {
        Options { staff_distance: 9.0, margin: 1.0, names: true, multirest: false, spacing: 1.0, hide_empty: false, bar_numbers: BarNumberStyle::default(), music_font: crate::font::MusicFont::Bravura, text: TextStyles::default(), text_font: "Edwin".into(), indent: 0.0, space_pt: 0.0 }
    }
}

/// Which bars carry their number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BarNumbers {
    None,
    /// The first bar of every system but the first.
    #[default]
    Systems,
    /// Every bar whose number is a multiple of this.
    Every(u32),
    /// Every bar but the first.
    All,
}

/// Bar numbers: which, in a box or not, above the top staff or under the
/// bottom one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct BarNumberStyle {
    pub show: BarNumbers,
    pub boxed: bool,
    pub below: bool,
}

/// A box of a column's outline (see `Engraver::column_boxes`).
#[derive(Clone, Copy, Debug)]
struct ColBox {
    part: usize,
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    /// Grace notes before the column's heads (a column of their own in
    /// LilyPond).
    grace: bool,
}

/// A stem for the optical spacing corrections; y in spaces up from the
/// middle line.
#[derive(Clone, Copy, Debug)]
struct StemInfo {
    part: usize,
    up: bool,
    attach: f32, // the head the stem leaves
    tip: f32,
    flag: bool,
}
impl StemInfo {
    /// The stem's extent, from just off its head to its tip.
    fn span(&self) -> (f32, f32) {
        if self.up { (self.attach + STEM_ATTACH, self.tip) } else { (self.tip, self.attach - STEM_ATTACH) }
    }
    /// Stem length inside the staff (next to a barline).
    fn in_staff(&self) -> f32 {
        overlap(self.span(), (-2.0, 2.0))
    }
}

// ----------------------------------------------------------------- measures --
#[derive(Clone, Debug)]
struct Measure {
    start: Frac,
    len: Frac,
    num: i64,
    den: i64,
    show_time: bool,
    /// The meter in force (its index in the score's, for its signature's
    /// id), and whether this bar starts one whose signature is hidden (an
    /// on-screen sign stands for it).
    meter: Option<usize>,
    hidden_time: bool,
    /// The signature written as C or ¢ (4/4, 2/2).
    common: bool,
    key: Option<Key>, // key signature shown at this barline
    x0: f32,          // after the opening barline
    x1: f32,          // closing barline
    last: bool,       // the movement's last bar (final barline)
    shortest: Frac,   // the movement's common shortest duration (spacing)
    stretch: f32,     // the stretchability of the bar's springs
    squeeze: f32,     // how far they give when compressed, rods kept
    lead: (f32, f32), // of those, the barline-to-first-note spring's (none at a line's start)
    phase: Frac,      // a pickup's missing beginning (beats count from it)
    number: usize,    // the bar number (a pickup is bar 0)
    multi: usize,     // bars of rest it stands for (a multi-bar rest when > 1)
    beams: [u8; 8],   // the meter's beam groups (zeros: its default)
}

// ------------------------------------------------------------------- pieces --
/// A grace note before a note: small heads on one stem.
#[derive(Clone, Debug)]
struct GraceGeom {
    id: u64,
    heads: Vec<Head>, // bottom to top
    base: u8,
    slash: bool,
    slur: bool,
}

#[derive(Clone, Debug)]
struct Head {
    id: u64,
    pos: i32, // half-spaces above the middle line
    step: u8,
    alter: i8,
    dia: i32,
    tie_out: bool,
    tied_in: bool, // tied from the previous note (maybe in the previous system)
    accidental: Option<Glyph>,
    acc_x: f32, // accidental origin, relative to the column
    shift: f32, // notehead offset from the column (seconds in chords)
    shape: u8,  // 0 normal; percussion: 1 x, 2 circled x, 3 diamond, 4 triangle
}

#[derive(Clone, Debug)]
struct Note {
    part: usize, // the staff it is drawn on
    home: usize, // the staff whose voice it belongs to (differs when cross-staff)
    voice: u8,
    measure: usize,
    start: Frac,
    dur: Frac,
    value: NoteValue,
    rest: bool,
    whole_bar: bool,
    id: u64,
    heads: Vec<Head>, // bottom to top
    first: bool,      // first piece of its event (marks go here)
    art: u32,
    dynamic: Option<String>,
    lyrics: Vec<corinzia_score::score::Lyric>, // on the first piece only
    tuplets: Vec<usize>, // the explicit tuplets around it (`tuplet_list`), outermost first
    graces: Vec<GraceGeom>, // grace notes before it (first piece only)
    beam: u16,              // `span::BEAMS` bits set by hand (first piece only)
    gliss: bool,            // a glissando from here to the next note (its last piece)
    trem: u8,               // a tremolo between two notes: 1 the first, 2 the second
    strokes: u8,            // a tremolo's strokes (on the note, or between a pair)
    bar_style: (u8, u16),   // a rest standing for a bar repeat (1, 2, 4) or slashes (8), and its bar in the run
    wavy: bool,             // the glissando is a wavy line
    let_ring: bool,         // short ties into nothing (its last piece)
    // layout
    /// Moved right of its column, clear of another voice's notes at the
    /// same time (LilyPond's NoteCollision: see `note_collisions`).
    col_shift: f32,
    stem_up: bool,
    beamed: bool,
    stem_x: f32,
    stem_end: f32,
    x: f32,
}

impl Note {
    fn head_glyph(&self) -> Glyph {
        match self.value.base {
            // A longa: a square breve with a stem (as modern editions).
            -1 => Glyph::NoteheadDoubleWholeSquare,
            0 => Glyph::NoteheadDoubleWhole,
            1 => Glyph::NoteheadWhole,
            2 => Glyph::NoteheadHalf,
            _ => Glyph::NoteheadBlack,
        }
    }
    fn has_stem(&self) -> bool {
        !self.rest && (self.value.base >= 2 || self.value.base == -1)
    }
    fn beams(&self) -> u32 {
        match self.value.base {
            8 => 1,
            16 => 2,
            32 => 3,
            64 => 4,
            128 => 5,
            _ => 0,
        }
    }
}

// ------------------------------------------------------------------- engine --
struct Engraver<'a> {
    score: &'a Score,
    font: &'static Font,
    opt: Options,
    ms: Vec<Measure>,
    notes: Vec<Note>,
    out: DisplayList,
    left: f32,                               // where the staves start (after instrument names)
    clef_changes: Vec<(usize, Frac, String)>, // (part, at, clef), at > 0
    sky: Vec<Skyline>,                       // per staff, filled after the notes
    first_system: bool,                      // full instrument names (else abbreviations)
    width: Option<f32>,                      // justify the system to this width
    range: (Frac, Frac),                     // written span of this system
    ragged: bool,                            // the only system: not stretched
    above_line: bool,                        // placing Score marks over a chord-names line
    tops: Vec<f32>,                          // y of each staff's top line
    beam_of: Vec<usize>,                     // per note: its beam group + 1 (0: none)
    /// The next system's first bar, when it changes the key or the time:
    /// its signature is shown after this system's last barline.
    courtesy: Option<Measure>,
    /// Each staff's index in the full score (staves left out of this
    /// system: see `Options::hide_empty`); empty: the same.
    orig: Vec<usize>,
    /// The spacing's columns, as LilyPond's line breaker and justification
    /// see them (see `SpCol`).
    cols: Vec<SpCol>,
    /// Marks waiting to be placed outside the staff (see `outside.rs`).
    outside: Vec<outside::Outside>,
    /// Slurs drawn: (staff, midline, the notes under them), for scripts that
    /// avoid them (`avoid-slur` outside or around).
    slurs_drawn: Vec<(usize, crate::slur::Bezier, Vec<u64>)>,
    /// Scripts drawn before the slurs that must avoid them afterwards:
    /// (item index, note, staff, up, how).
    around_slur: Vec<(usize, u64, usize, bool, scripts::AvoidSlur)>,
    /// Ornaments stacked outside the staff that wait for the slurs:
    /// (item, note, how, priority).
    outside_slur: Vec<(Item, u64, scripts::AvoidSlur, f32)>,
    /// Build `DisplayList::headers` (Panorama).
    headers: bool,
}

/// A column of the spacing (LilyPond's paper column): a bar's opening
/// (its barline with what follows it, or the line's start) or a moment's
/// notes. Unstretched at `x`; the spring to the next column; the rods
/// holding later ones off.
#[derive(Clone, Debug)]
struct SpCol {
    x: f32,
    when: Frac,
    /// The bar it opens (a breakable column; the last bar's closing
    /// barline opens none: `ms.len()`).
    bar: Option<usize>,
    spring: spacer::Spring,
    rods: Vec<(usize, f64)>,
    /// For a bar's opening column: the same opening at a line's start
    /// (clef and key restated, no barline), as the spring from the line's
    /// left edge to the bar's first notes.
    start: Option<spacer::Spring>,
}

const HEAD_W: f32 = 1.18;

/// A chord's accidentals placed as LilyPond's AccidentalPlacement places
/// them (`lily/accidental-placement.cc`; GNU LilyPond, GPL-3.0-or-later):
/// those on one note name (its octaves) together in one column; the
/// columns with most accidentals first, then from the outside in (the
/// highest, the lowest, the next highest…), each as far right as it
/// clears what is placed already, 0.2 apart and 0.15 from the heads.
/// Each glyph fitted by its outline (24 bands), as LilyPond fits them by
/// their skylines.
/// A box (x0, x1, y0, y1).
type AccBox = (f32, f32, f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpanKind {
    Slur,
    Cresc,
    Dim,
}

/// A slur or hairpin: from its start event to the event that ends it.
#[derive(Clone, Copy, Debug)]
struct Spanner {
    part: usize,
    voice: u8,
    /// Where a slur ends (another voice or staff, or the same).
    to_part: usize,
    to_voice: u8,
    from: Frac,
    to: Frac,
    kind: SpanKind,
    id: u64,
    /// A slur's side chosen by hand.
    dir: i8,
    /// A hairpin written in words ("cresc." and a dashed line).
    words: bool,
}

/// A chord symbol cut into text and SMuFL chord-symbol glyphs: accidentals
/// (♯ ♭ ♮, or # and b after the root/bass letter and before a degree) and
/// the qualities ° ø Δ.
#[derive(Clone, Debug, PartialEq)]
enum ChordRun {
    Text(String),
    Glyph(Glyph, f32), // centre height above the baseline, staff spaces
}

impl<'a> Engraver<'a> {
    fn new(score: &'a Score, opt: &Options, ms: Vec<Measure>, notes: Vec<Note>, first_system: bool, width: Option<f32>) -> Self {
        let range = (
            ms.first().map(|m| m.start).unwrap_or(Frac::ZERO),
            ms.last().map(|m| m.start + m.len).unwrap_or(Frac::ZERO),
        );
        // (Later systems carry only the abbreviation: see `part_name`.)
        let name = |p: &Part| if first_system { p.name.clone() } else { p.abbr.clone() };
        let names_w = if opt.names { score.parts.iter().map(|p| text_width(&name(p), NAME_SIZE * opt.text.names.scale, opt.text.names.bold)).fold(0.0f32, f32::max) } else { 0.0 };
        // The first system starts at its indent (LilyPond's `indent`: its
        // names may run into the margin), the others after their names.
        // On pages, as LilyPond: the first system indented by `indent`, the
        // rest by `short-indent` (0), their names and delimiters hanging
        // into the margin.
        let left = if first_system && opt.indent > 0.0 { opt.margin + opt.indent } else if opt.indent > 0.0 { opt.margin } else { opt.margin + if names_w > 0.0 { names_w + 1.5 } else { 0.0 } + decoration_width(score) };
        let mut clef_changes: Vec<(usize, Frac, String)> = score
            .parts
            .iter()
            .enumerate()
            .flat_map(|(pi, p)| p.clefs.iter().filter(|c| c.at > range.0 && c.at < range.1).map(move |c| (pi, c.at, c.clef.clone())))
            .collect();
        clef_changes.sort_by_key(|a| a.1);
        // Text is measured in the chosen family.
        crate::display::set_engraving_text_font(&opt.text_font);
        Engraver {
            score,
            font: Font::sized(opt.music_font, opt.space_pt),
            opt: opt.clone(),
            ms,
            notes,
            out: DisplayList::default(),
            left,
            clef_changes,
            sky: Vec::new(),
            first_system,
            width,
            range,
            ragged: false,
            above_line: false,
            tops: (0..score.parts.len()).map(|p| p as f32 * opt.staff_distance).collect(),
            beam_of: vec![],
            courtesy: None,
            orig: vec![],
            cols: vec![],
            outside: vec![],
            slurs_drawn: vec![],
            around_slur: vec![],
            outside_slur: vec![],
            headers: false,
        }
    }

    /// Everything after `prepare`: spacing and drawing.
    /// The display list and each staff's skyline.
    fn engrave(mut self) -> (DisplayList, Vec<Skyline>) {
        let groups = self.beam_groups();
        self.beam_of = vec![0; self.notes.len()];
        for (k, g) in groups.iter().enumerate() {
            for &i in g {
                self.beam_of[i] = k + 1;
            }
        }
        self.note_collisions();
        self.space();
        self.draw_staves();
        self.draw_measure_furniture();
        self.draw_courtesy();
        self.draw_clef_changes();
        self.draw_notes();
        self.draw_graces();
        self.draw_beams(&groups);
        self.draw_tremolos_and_glissandi();
        self.draw_ties();
        self.draw_marks();
        // The ornaments before the slurs: a slur encompasses the ones that
        // keep inside it (the turn), and the rest move off it afterwards
        // (`avoid-slur`).
        self.build_skylines();
        self.draw_fingering();
        self.draw_ornaments();
        self.draw_slurs();
        self.avoid_slurs_after();
        self.draw_grace_slurs();
        self.draw_tabs();
        self.build_skylines();
        self.draw_tuplets();
        self.draw_dynamics_and_hairpins();
        self.draw_lines(false);
        self.draw_texts(true);
        self.draw_lines(true);
        self.draw_texts(false);
        self.draw_tempo_marks_endings();
        // Chord names and lyrics are contexts of their own in LilyPond,
        // outside the staff's marks. The Score's marks (tempo, rehearsal
        // and segno marks, voltas, bar numbers) go on the topmost line,
        // which is the chord names' when the top staff has them: there
        // they stack over the chord names.
        let top_chords = self.score.parts.first().is_some_and(|p| p.chords.iter().any(|c| c.at >= self.range.0 && c.at < self.range.1));
        let score_level = |o: &outside::Outside| o.part == 0 && o.up && [outside::priority::VOLTA, outside::priority::METRONOME, outside::priority::REHEARSAL, outside::priority::SEGNO_CODA, outside::priority::JUMP].contains(&o.priority);
        let later: Vec<outside::Outside> = if top_chords {
            let (later, now): (Vec<_>, Vec<_>) = std::mem::take(&mut self.outside).into_iter().partition(|o| score_level(o));
            self.outside = now;
            later
        } else {
            Vec::new()
        };
        self.place_outside();
        self.draw_chord_symbols();
        if !later.is_empty() {
            self.outside = later;
            self.above_line = true;
            self.place_outside();
            self.above_line = false;
        }
        self.draw_lyrics();
        self.draw_symbols_below();
        let staves = self.score.parts.len().max(1);
        self.out.height = self.top(staves - 1) + 4.0;
        // Staves left out of this system: each named by its score number.
        if !self.orig.is_empty() {
            for st in self.out.staves.iter_mut() {
                st.part = self.orig.get(st.part).copied().unwrap_or(st.part);
            }
        }
        self.shrink_small_staves();
        if self.headers {
            self.build_headers();
        }
        self.out.text_font = self.opt.text_font.clone();
        // Glyphs the chosen music font has are drawn in it.
        self.font.mark(&mut self.out.items);
        self.font.mark(&mut self.out.signposts);
        for h in &mut self.out.headers {
            self.font.mark(&mut h.items);
        }
        self.out.barlines = self.ms.iter().map(|m| { let end = m.start + m.len; Column { quarter: end.num as f64 / end.den as f64 * 4.0, x: m.x1, system: 0 } }).collect();
        (self.out, self.sky)
    }

    fn top(&self, part: usize) -> f32 {
        self.tops.get(part).copied().unwrap_or(part as f32 * self.opt.staff_distance)
    }
    fn y(&self, part: usize, pos: i32) -> f32 {
        self.top(part) + 2.0 - pos as f32 * 0.5
    }
    fn width(&self, g: Glyph) -> f32 {
        self.font.bbox(g).width()
    }
    fn push(&mut self, item: Item) {
        self.out.items.push(item);
    }

    /// Stem directions (voice rule in polyphony, furthest-head rule
    /// otherwise), seconds in chords, and accidentals with their columns.
    fn prepare(&mut self) {
        let n = self.notes.len();
        for i in 0..n {
            let (part, measure, voice) = (self.notes[i].part, self.notes[i].measure, self.notes[i].voice);
            let poly = self.notes.iter().any(|o| o.part == part && o.measure == measure && o.voice != voice && !o.whole_bar);
            let note = &mut self.notes[i];
            note.stem_up = if poly {
                voice % 2 == 1
            } else if note.heads.is_empty() {
                true
            } else {
                let (lo, hi) = (note.heads[0].pos, note.heads[note.heads.len() - 1].pos);
                // The head furthest from the middle line decides; balanced or on the line: down.
                if hi.abs() == lo.abs() { hi + lo < 0 } else { lo.abs() > hi.abs() }
            };
        }
        // Accidentals: per part and bar, against the key and earlier notes.
        // A note tied over the barline keeps its accidental for itself alone
        // (a later one in the bar restates it); a note altered in the bar
        // before gets its accidental back, as a courtesy, the first time its
        // step and octave come again (not after a key signature's change).
        let mut state: std::collections::HashMap<(usize, usize, i32), i8> = Default::default();
        let mut altered: std::collections::HashSet<(usize, usize, i32)> = Default::default();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| (self.notes[a].part, self.notes[a].start).cmp(&(self.notes[b].part, self.notes[b].start)));
        let mut tied_into: std::collections::HashSet<(usize, u8, i32, i8)> = Default::default();
        let mut next_tied: Vec<(usize, u8, i32, i8)> = Vec::new();
        let mut last_start: Option<(usize, Frac)> = None;
        // Percussion staves have neither key nor accidentals.
        let percussion: Vec<bool> = self.score.parts.iter().map(|p| p.unpitched()).collect();
        for &i in &order {
            let (part, measure, start) = (self.notes[i].part, self.notes[i].measure, self.notes[i].start);
            if last_start.is_some_and(|(p, s)| p != part || s != start) {
                tied_into.extend(next_tied.drain(..));
            }
            last_start = Some((part, start));
            let fifths = part_key(self.score, part, key_at(self.score, start), start);
            let voice = self.notes[i].voice;
            // Grace notes come first and count for the bar.
            for g in self.notes[i].graces.iter_mut() {
                for h in g.heads.iter_mut() {
                    let key = (part, measure, h.dia);
                    let current = *state.get(&key).unwrap_or(&key_alter(fifths, h.step));
                    if h.alter != current {
                        h.accidental = Some(accidental_glyph(h.alter));
                    }
                    state.insert(key, h.alter);
                }
            }
            for h in self.notes[i].heads.iter_mut() {
                let key = (part, measure, h.dia);
                let first_here = !state.contains_key(&key);
                let current = *state.get(&key).unwrap_or(&key_alter(fifths, h.step));
                let tied = tied_into.remove(&(part, voice, h.dia, h.alter));
                h.tied_in = tied;
                if tied {
                    // Its accidental is the tie's, not the bar's.
                    if h.tie_out {
                        next_tied.push((part, voice, h.dia, h.alter));
                    }
                    continue;
                }
                let courtesy = first_here && measure > 0 && altered.contains(&(part, measure - 1, h.dia)) && state.get(&(part, measure - 1, h.dia)).is_some_and(|&a| a != h.alter);
                if h.alter != current || courtesy {
                    h.accidental = Some(accidental_glyph(h.alter));
                }
                if h.alter != key_alter(fifths, h.step) {
                    altered.insert(key);
                }
                state.insert(key, h.alter);
                if h.tie_out {
                    next_tied.push((part, voice, h.dia, h.alter));
                }
            }
        }
        for note in self.notes.iter_mut().filter(|n| percussion.get(n.part).copied().unwrap_or(false)) {
            note.heads.iter_mut().for_each(|h| h.accidental = None);
            note.graces.iter_mut().flat_map(|g| g.heads.iter_mut()).for_each(|h| h.accidental = None);
        }
        // Seconds and accidental columns.
        for note in self.notes.iter_mut() {
            let k = note.heads.len();
            if k > 1 {
                if note.stem_up {
                    // From the bottom: a head a second above an unshifted one goes right.
                    for j in 1..k {
                        if note.heads[j].pos - note.heads[j - 1].pos == 1 && note.heads[j - 1].shift == 0.0 {
                            note.heads[j].shift = HEAD_W - 0.12;
                        }
                    }
                } else {
                    for j in (0..k - 1).rev() {
                        if note.heads[j + 1].pos - note.heads[j].pos == 1 && note.heads[j + 1].shift == 0.0 {
                            note.heads[j].shift = -(HEAD_W - 0.12);
                        }
                    }
                }
            }
            place_accidentals(note);
        }
    }

    /// Skylines from everything drawn so far; each item goes to the nearest staff.
    fn build_skylines(&mut self) {
        let mut sky: Vec<Skyline> = (0..self.score.parts.len()).map(|p| Skyline::new(self.top(p))).collect();
        for st in &self.out.staves {
            sky[st.part].add_staff([st.left, st.top, st.right, st.top + 4.0]);
            sky[st.part].add_pair(crate::shape::SkyPair::from_box([st.left, st.top, st.right, st.top + 4.0]));
        }
        // Notes and what hangs off them belong to their part.
        let mut owner: std::collections::HashMap<u64, usize> = Default::default();
        for n in &self.notes {
            owner.insert(n.id, n.part);
            for h in &n.heads {
                owner.insert(h.id, n.part);
            }
        }
        // Stems and beams of a beam joining notes on different staves are
        // cross-staff: LilyPond leaves them out of the skylines (they
        // reach as far as the staves are apart, so would push them ever
        // further apart).
        let mut parts_of = std::collections::HashMap::<usize, (usize, bool)>::new();
        for (i, n) in self.notes.iter().enumerate() {
            let g = self.beam_of.get(i).copied().unwrap_or(0);
            if g > 0 {
                let e = parts_of.entry(g).or_insert((n.part, false));
                e.1 |= e.0 != n.part;
            }
        }
        let cross: std::collections::HashSet<u64> = self.notes.iter().enumerate().filter(|(i, _)| parts_of.get(&self.beam_of.get(*i).copied().unwrap_or(0)).is_some_and(|e| e.1)).map(|(_, n)| n.id).collect();
        // Slurs and the like belong to their part too: a slur high over a
        // staff is nearer the staff above, and as that staff's it would
        // let the two come too close.
        for sp in self.spanners() {
            owner.entry(sp.id).or_insert(sp.part);
        }
        for item in &self.out.items {
            let r = item.bounds(self.font);
            // Instrument names, braces and brackets live left of the
            // staves, the System's and not a staff's (LilyPond's
            // SystemStartBrace, a grand staff's InstrumentName): spanning
            // the staves, they would move apart with them.
            if r[0] < self.left {
                continue;
            }
            // Barlines and brackets that join staves belong to none of
            // them, nor do cross-staff stems and beams (LilyPond leaves
            // `cross-staff` grobs out of the skylines): they reach as far
            // as the staves are apart, so would push them ever further.
            if (0..sky.len()).filter(|&p| r[1] < self.top(p) + 4.0 && r[3] > self.top(p)).count() >= 2 {
                continue;
            }
            if matches!(item, Item::Line { .. } | Item::Quad { .. }) && cross.contains(&item.id()) {
                continue;
            }
            if let Some(&p) = owner.get(&item.id()).filter(|_| item.id() != 0) {
                sky[p].add(r);
                sky[p].add_pair(crate::shape::item_pair(item, self.font));
                continue;
            }
            let cy = (r[1] + r[3]) / 2.0;
            if let Some(k) = (0..sky.len()).min_by(|&a, &b| {
                (cy - (sky[a].staff_top + 2.0)).abs().partial_cmp(&(cy - (sky[b].staff_top + 2.0)).abs()).unwrap()
            }) {
                // Barlines and clefs within the staff are the staff's own:
                // dynamics keep the staff's 0.1 from them, not the notes' 0.6.
                let inside = r[1] >= sky[k].staff_top - 0.2 && r[3] <= sky[k].staff_top + 4.2;
                sky[k].add_pair(crate::shape::item_pair(item, self.font));
                if item.id() == 0 && inside {
                    sky[k].add_staff(r);
                } else {
                    sky[k].add(r);
                }
            }
        }
        self.sky = sky;
    }

    /// Places `item` by its box against the part's skyline and records it.
    fn place(&mut self, part: usize, item: Item) {
        self.sky[part].add(item.bounds(self.font));
        self.sky[part].add_pair(crate::shape::item_pair(&item, self.font));
        self.out.items.push(item);
    }
}

/// Lays the whole movement out on one system.
pub fn layout_line(score: &Score, opt: &Options) -> DisplayList {
    let (ms, notes) = prepared(score, opt);
    engrave_with(score, opt, ms, notes, true, None, &Extra { headers: true, ..Default::default() }).list
}

/// Lays the whole movement out on one system justified to `width` (staff
/// spaces, margins included).
pub fn layout_line_at(score: &Score, opt: &Options, width: f32) -> DisplayList {
    let (ms, notes) = prepared(score, opt);
    engrave_spaced(score, opt, ms, notes, true, Some(width))
}

#[cfg(test)]
mod dot_tests {
    #[test]
    fn chord_dots_as_lilypond_sets_them() {
        use super::dot_rows;
        // A line note's dot goes up; a voice 2 note's down.
        assert_eq!(dot_rows(&[-2], 0), vec![-1]);
        assert_eq!(dot_rows(&[-2], -1), vec![-3]);
        // c' e' g' (lines -6 -4 -2): a dot each, all in spaces.
        assert_eq!(dot_rows(&[-6, -4, -2], 0), vec![-5, -3, -1]);
        // A second: e' f' a' share no space, so one moves.
        let r = dot_rows(&[-4, -3, -1], 0);
        assert_eq!(r.len(), 3);
        assert!(r.iter().all(|p| p % 2 != 0), "{r:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_signature_tables() {
        assert_eq!(key_alter(1, 3), 1); // G major: F#
        assert_eq!(key_alter(-3, 5), -1); // E-flat major: A-flat
        assert_eq!(key_alter(-3, 1), 0);
        // Bass clef sharps sit a third... one step lower than treble (F3 on the 4th line: +2).
        assert_eq!(key_positions(1, "bass")[0].0, 2);
        assert_eq!(key_positions(1, "treble")[0].0, 4);
        assert_eq!(key_positions(-1, "alto")[0].0, -1);
    }

    #[test]
    fn spacing_follows_lilypond_defaults() {
        let s = Frac::new(1, 8);
        let (e, q, h) = (ideal_space(Frac::new(1, 8), s), ideal_space(Frac::new(1, 4), s), ideal_space(Frac::new(1, 2), s));
        assert!((e - 2.4).abs() < 1e-4 && (q - e - 1.2).abs() < 1e-4 && (h - q - 1.2).abs() < 1e-4);
        // Shorter than the shortest: linear (half the ratio below, not a whole increment).
        let sixteenth = ideal_space(Frac::new(1, 16), s);
        assert!((sixteenth - 1.2 * 1.5).abs() < 1e-4, "{sixteenth}");
    }
}

impl<'a> Engraver<'a> {
    /// Small staves (and ossias), engraved full size, drawn smaller: every
    /// point in a small staff's band moves towards its middle line by the
    /// staff's scale, and towards the column (note) it belongs to, so the
    /// staff keeps the system's columns; glyphs, text and strokes shrink
    /// alike. An ossia keeps only the bars it has notes in.
    fn shrink_small_staves(&mut self) {
        let n = self.score.parts.len();
        if self.score.parts.iter().all(|p| p.scale >= 0.999 && !p.ossia) {
            return;
        }
        let tops: Vec<f32> = (0..n).map(|p| self.top(p)).collect();
        // Each staff's band: halfway to its neighbours.
        let band = |y: f32| -> usize {
            (0..n).find(|&p| p + 1 == n || y < (tops[p] + 4.0 + tops[p + 1]) / 2.0).unwrap_or(0)
        };
        let scale: Vec<f32> = self.score.parts.iter().map(|p| p.scale.clamp(0.4, 1.0)).collect();
        // A note's items (by id) keep to its column; others (barlines,
        // slurs, the staff's start) shrink in place.
        let mut columns: Vec<Vec<f32>> = vec![vec![]; n];
        let mut own: std::collections::HashSet<u64> = Default::default();
        for note in &self.notes {
            if note.part < n && scale[note.part] < 0.999 {
                columns[note.part].push(note.x);
                own.insert(note.id);
                own.extend(note.heads.iter().map(|h| h.id));
            }
        }
        // An ossia's bars: those it has notes in, as x ranges.
        let mut keep: Vec<Option<Vec<(f32, f32)>>> = vec![None; n];
        for p in (0..n).filter(|&p| self.score.parts[p].ossia) {
            let mut ranges: Vec<(f32, f32)> = Vec::new();
            for (mi, m) in self.ms.iter().enumerate() {
                if self.notes.iter().any(|x| x.part == p && x.measure == mi && !x.rest) {
                    match ranges.last_mut() {
                        Some(r) if (r.1 - m.x0).abs() < 0.01 => r.1 = m.x1,
                        _ => ranges.push((m.x0, m.x1)),
                    }
                }
            }
            keep[p] = Some(ranges);
        }
        // A point moved within staff `p`'s band: towards its middle line,
        // and (a note's item) towards its column `c`.
        let within = |p: usize, x: f32, y: f32, c: f32| -> (f32, f32) {
            let s = scale[p];
            if s >= 0.999 {
                return (x, y);
            }
            let mid = tops[p] + 2.0;
            (c + (x - c) * s, mid + (y - mid) * s)
        };
        let column = |p: usize, x: f32, id: u64| -> f32 {
            if own.contains(&id) { columns[p].iter().copied().filter(|c| (x - c).abs() < 2.5).min_by(|a, b| (x - a).abs().total_cmp(&(x - b).abs())).unwrap_or(x) } else { x }
        };
        let moved = |x: f32, y: f32, id: u64| -> (f32, f32) {
            let p = band(y);
            within(p, x, y, column(p, x, id))
        };
        let shown = |x: f32, y: f32| -> bool {
            let p = band(y);
            keep[p].as_ref().is_none_or(|r| r.iter().any(|(a, b)| x >= a - 0.05 && x <= b + 0.05))
        };
        let transform = |item: Item| -> Option<Item> {
            let k = |y: f32| scale[band(y)];
            Some(match item {
                Item::Glyph { glyph, at, scale: sc, id } => {
                    if !shown(at.x, at.y) {
                        return None;
                    }
                    let s = k(at.y);
                    let (x, y) = moved(at.x, at.y, id);
                    Item::Glyph { glyph, at: pt(x, y), scale: sc * s, id }
                }
                Item::Text { text, at, size, italic, bold, anchor, id, angle } => {
                    if !shown(at.x, at.y) {
                        return None;
                    }
                    let s = k(at.y);
                    let (x, y) = moved(at.x, at.y, id);
                    Item::Text { text, at: pt(x, y), size: size * s, italic, bold, anchor, id, angle }
                }
                Item::Line { from, to, width, id } => {
                    if !shown(from.x, from.y) || !shown(to.x, to.y) {
                        return None;
                    }
                    let s = k(from.y).min(k(to.y));
                    let (pa, pb) = (band(from.y), band(to.y));
                    let (a, b) = if pa == pb {
                        // An upright line (a stem) keeps upright; others take
                        // each end's column.
                        let ca = column(pa, from.x, id);
                        let cb = if (from.x - to.x).abs() < 0.01 { ca } else { column(pa, to.x, id) };
                        (within(pa, from.x, from.y, ca), within(pa, to.x, to.y, cb))
                    } else {
                        // Across staves (a barline): each end in its own, in place.
                        (within(pa, from.x, from.y, from.x), within(pb, to.x, to.y, to.x))
                    };
                    Item::Line { from: pt(a.0, a.1), to: pt(b.0, b.1), width: width * s, id }
                }
                Item::Quad { p, id } => {
                    if !p.iter().all(|q| shown(q.x, q.y)) {
                        return None;
                    }
                    // All its corners in the band (and column) of its first.
                    let b = band(p[0].y);
                    let c = column(b, p[0].x, id);
                    let c2 = column(b, p[1].x, id);
                    Item::Quad { p: p.map(|q| { let cc = if (q.x - c).abs() <= (q.x - c2).abs() { c } else { c2 }; let (x, y) = within(b, q.x, q.y, cc); pt(x, y) }), id }
                }
                Item::Crescent { from, c1, c2, to, d1, d2, id } => {
                    if !shown(from.x, from.y) || !shown(to.x, to.y) {
                        return None;
                    }
                    // A tie or slur keeps its shape: all of it in the band of
                    // its start, each end (and its side's controls) by its column.
                    let b = band(from.y);
                    let (ca, cb) = (column(b, from.x, id), column(band(to.y), to.x, id));
                    let mid_x = (from.x + to.x) / 2.0;
                    let m = |q: crate::display::Point| { let (x, y) = within(b, q.x, q.y, if q.x <= mid_x { ca } else { cb }); pt(x, y) };
                    Item::Crescent { from: m(from), c1: m(c1), c2: m(c2), to: m(to), d1: m(d1), d2: m(d2), id }
                }
            })
        };
        self.out.items = std::mem::take(&mut self.out.items).into_iter().filter_map(transform).collect();
        self.out.signposts = std::mem::take(&mut self.out.signposts).into_iter().filter_map(transform).collect();
        // The staves themselves: smaller, an ossia in its pieces.
        let mut staves = Vec::new();
        for st in std::mem::take(&mut self.out.staves) {
            let p = st.part.min(n - 1);
            let s = scale[p];
            let mid = tops[p] + 2.0;
            let base = StaffGeom { top: mid - 2.0 * s, space: s, line_width: st.line_width * s.max(0.8), ..st };
            match &keep[p] {
                Some(ranges) => staves.extend(ranges.iter().map(|&(a, b)| StaffGeom { left: a.max(st.left), right: b.min(st.right), ..base.clone() })),
                None => staves.push(base),
            }
        }
        self.out.staves = staves;
    }
}

impl<'a> Engraver<'a> {
    /// The middle of a note's head, as the chosen font draws it (a whole
    /// note's is wider than a black one's; a cue's smaller): where marks
    /// over or under it centre.
    pub(super) fn head_mid(&self, n: &Note) -> f32 {
        let b = self.font.bbox(n.head_glyph());
        let s = if n.art & art::CUE != 0 { CUE_SCALE } else { 1.0 };
        n.x + (b.sw.0 + b.ne.0) / 2.0 * s
    }
}
