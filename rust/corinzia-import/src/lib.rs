//! MusicXML import: a `score-partwise` file (plain `.musicxml`/`.xml`, or
//! compressed `.mxl`) becomes a Corinzia [`Project`] with one movement.
//!
//! What comes across:
//! * parts as players, instruments and tracks; a part's staves (a piano's
//!   two) as one staff each;
//! * notes, rests, chords, ties and up to four voices per staff;
//! * keys, time signatures, clefs (and clef changes), tempo marks;
//! * dynamics, hairpins, slurs, articulations, fermatas, ornaments,
//!   arpeggios, breath marks;
//! * lyrics (verses, hyphens, extenders), chord symbols, expression text;
//! * barlines, repeats, voltas and rehearsal marks.
//!
//! A pickup bar is padded with rests at the front so the bars line up.
//! Grace and cue notes are skipped.

use corinzia_model::{DivisiSpan, 
    BarKind, Barline, ChordSymbol, ClefChange, Ending, Event, EventKind, Head, Id, Instrument, InstrumentChange, Key, Lane, Meter, Movement, Pitch, Player, Project,
    RehearsalMark, Shown, Tempo, TextItem, TextKind, Track, Tuplet, Voice, DYNAMICS, Grace, LineKind, LineSpan, Nav, NavMark, NavTo, Break, DrumSound, Notehead,
};
use corinzia_score::score::{art, span, Lyric, Slur};
use corinzia_score::Frac;
use roxmltree::{Document, Node};
use std::collections::BTreeMap;
use std::sync::Arc;

mod lilypond;
pub use lilypond::lilypond_str;

/// Reads MusicXML from a file's bytes: compressed (.mxl) or plain.
pub fn musicxml(bytes: &[u8]) -> Result<Project, String> {
    let xml = if bytes.starts_with(b"PK") { unzip_mxl(bytes)? } else { decode_text(bytes)? };
    musicxml_str(&xml)
}

/// The score inside a compressed MusicXML file: the root file named by
/// META-INF/container.xml, else the first .xml/.musicxml entry.
fn unzip_mxl(bytes: &[u8]) -> Result<String, String> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a MusicXML archive: {e}"))?;
    let mut read = |name: &str| -> Option<Vec<u8>> {
        let mut f = zip.by_name(name).ok()?;
        let mut v = Vec::new();
        f.read_to_end(&mut v).ok()?;
        Some(v)
    };
    let root = read("META-INF/container.xml").and_then(|c| {
        let c = decode_text(&c).ok()?;
        let doc = Document::parse(&c).ok()?;
        doc.descendants().find(|n| n.has_tag_name("rootfile")).and_then(|n| n.attribute("full-path")).map(String::from)
    });
    let name = match root {
        Some(r) => r,
        None => {
            let names: Vec<String> = zip.file_names().map(String::from).collect();
            names.into_iter().find(|n| !n.starts_with("META-INF") && (n.ends_with(".xml") || n.ends_with(".musicxml"))).ok_or("no score in the archive")?
        }
    };
    let mut f = zip.by_name(&name).map_err(|e| format!("{name}: {e}"))?;
    let mut v = Vec::new();
    f.read_to_end(&mut v).map_err(|e| e.to_string())?;
    decode_text(&v)
}

/// UTF-8 (with or without a byte-order mark) or UTF-16.
fn decode_text(b: &[u8]) -> Result<String, String> {
    if let Some(rest) = b.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(rest.to_vec()).map_err(|e| e.to_string());
    }
    let utf16 = |le: bool, b: &[u8]| -> Result<String, String> {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&units).map_err(|e| e.to_string())
    };
    match b {
        [0xff, 0xfe, rest @ ..] => utf16(true, rest),
        [0xfe, 0xff, rest @ ..] => utf16(false, rest),
        _ => String::from_utf8(b.to_vec()).map_err(|e| format!("not UTF-8 text: {e}")),
    }
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(name))
}
fn children<'a, 'i: 'a>(n: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    n.children().filter(move |c| c.has_tag_name(name))
}
fn text_of(n: Node, name: &str) -> Option<String> {
    child(n, name).and_then(|c| c.text()).map(|t| t.trim().to_string())
}
fn num<T: std::str::FromStr>(n: Node, name: &str) -> Option<T> {
    text_of(n, name).and_then(|t| t.parse().ok())
}
/// A number that may be written as a decimal ("2.0", "-1").
fn int(n: Node, name: &str) -> Option<i64> {
    text_of(n, name).and_then(|t| t.parse::<f64>().ok()).map(|v| v.round() as i64)
}

/// Clef sign/line/octave to Corinzia's clef names.
fn clef_name(c: Node) -> String {
    let sign = text_of(c, "sign").unwrap_or_default();
    let line: i64 = int(c, "line").unwrap_or(0);
    let octave: i64 = int(c, "clef-octave-change").unwrap_or(0);
    let s = match sign.as_str() {
        "percussion" => return "percussion".into(),
        "TAB" => return "tab".into(),
        "F" => 'F',
        "C" => 'C',
        _ => 'G',
    };
    // The clef on that line in that octave, else the sign's usual one in
    // that octave, else its usual one.
    let line = if line == 0 { match s { 'F' => 4, 'C' => 3, _ => 2 } } else { line as i32 };
    let table = corinzia_score::score::clef::CLEFS;
    let found = table.iter().find(|c| c.1 == s && c.2 == line && c.3 == octave as i32).or_else(|| table.iter().find(|c| c.1 == s && c.3 == octave as i32)).or_else(|| table.iter().find(|c| c.1 == s && c.3 == 0));
    found.map_or("treble", |c| c.0).to_string()
}

/// A chord symbol as Corinzia writes them ("F#m7b5/E").
fn harmony_text(h: Node) -> Option<String> {
    let root = child(h, "root")?;
    let step = text_of(root, "root-step")?;
    let acc = |alter: Option<i64>| match alter {
        Some(a) if a > 0 => "#".repeat(a as usize),
        Some(a) if a < 0 => "b".repeat((-a) as usize),
        _ => String::new(),
    };
    let mut s = format!("{step}{}", acc(int(root, "root-alter")));
    let kind = text_of(h, "kind").unwrap_or_else(|| "major".into());
    s.push_str(match kind.as_str() {
        "major" => "",
        "minor" => "m",
        "augmented" => "+",
        "diminished" => "dim",
        "dominant" => "7",
        "major-seventh" => "maj7",
        "minor-seventh" => "m7",
        "diminished-seventh" => "dim7",
        "augmented-seventh" => "+7",
        "half-diminished" => "m7b5",
        "major-minor" => "m(maj7)",
        "major-sixth" => "6",
        "minor-sixth" => "m6",
        "dominant-ninth" => "9",
        "major-ninth" => "maj9",
        "minor-ninth" => "m9",
        "dominant-11th" => "11",
        "major-11th" => "maj11",
        "minor-11th" => "m11",
        "dominant-13th" => "13",
        "major-13th" => "maj13",
        "minor-13th" => "m13",
        "suspended-second" => "sus2",
        "suspended-fourth" => "sus4",
        "power" => "5",
        _ => "",
    });
    if let Some(b) = child(h, "bass") {
        if let Some(bs) = text_of(b, "bass-step") {
            s.push_str(&format!("/{bs}{}", acc(int(b, "bass-alter"))));
        }
    }
    Some(s)
}

/// A note's beam as written: (voice, bar, position in the bar, beams of
/// its value, its first `<beam>`, event).
type BeamMark = (String, usize, Frac, u32, Option<String>, Id);

/// One staff's music while reading: events per MusicXML voice.
#[derive(Default)]
struct StaffMusic {
    /// Dashes open: true a gradual change of tempo, false a hairpin in words.
    dashes: Vec<bool>,
    /// A gradual change of tempo open (true: faster).
    gradual: Option<bool>,
    clef: Option<String>,
    clefs: Vec<(Frac, String)>,
    /// Words: (at, text, written above the staff).
    texts: Vec<(Frac, String, bool)>,
    chords: Vec<(Frac, String, corinzia_model::SymbolKind)>,
    /// MusicXML voice name -> events (in time order).
    voices: BTreeMap<String, Vec<Event>>,
    /// MusicXML voice name -> its tuplets, and those still open
    /// (start, actual, normal).
    tuplets: BTreeMap<String, Vec<Tuplet>>,
    open_tuplets: BTreeMap<String, Vec<(Frac, i64, i64)>>,
    /// Octave lines and pedals, and those still open (start, kind).
    lines: Vec<LineSpan>,
    open_lines: Vec<(Frac, LineKind)>,
    /// Bar repeats and slashes (measure styles) ended: (from, to, kind).
    styled: Vec<(Frac, Frac, LineKind)>,
    /// MusicXML voice name -> grace notes waiting for their note.
    graces: BTreeMap<String, Vec<Grace>>,
    /// Dynamics and hairpins waiting for the next event at or after a time.
    dynamics: Vec<(Frac, u8)>,
    wedges: Vec<(Frac, u16)>,
    /// Beams as written: (voice, bar, position in the bar, beams of the
    /// note's value, its first `<beam>`, event).
    beam_marks: Vec<BeamMark>,
    /// Strings of a tablature staff (line from the bottom, MIDI key).
    tuning: Vec<(i64, u8)>,
    /// A tablature staff's capo fret.
    capo: u8,
    /// Voices kept in the order of their names (not the fullest first).
    ordered: bool,
}

/// A <slur> mark: (time, staff and voice, note, start?, number, side).
type SlurMark = (Frac, (usize, String), Id, bool, u8, i8);

/// A part's slurs, paired by their `number` across its voices and staves.
#[derive(Default)]
struct PartSlurs {
    /// Every <slur> mark: (time, staff and voice, note, start?, number, side).
    marks: Vec<SlurMark>,
}

impl PartSlurs {
    /// In time order, each stop takes the open start of its number, the
    /// one in its own voice if there is one (files reuse numbers across
    /// voices, and a voice written later can hold an earlier start).
    fn pair(mut self, p: &mut Project) -> Vec<Slur> {
        self.marks.sort_by(|a, b| a.0.cmp(&b.0).then(a.3.cmp(&b.3))); // stops first at a time
        let mut open: Vec<SlurMark> = Vec::new();
        let mut out = Vec::new();
        for mark in self.marks {
            let (at, voice, note, start, number, _) = mark.clone();
            if start {
                // A number reused in the same voice before its stop means
                // the earlier start was never closed: drop it, or a stray
                // stop far later would catch it (a 90-bar slur in the
                // Beethoven demo's second violin).
                open.retain(|o| !(o.4 == number && o.1 == voice));
                open.push(mark);
                continue;
            }
            let cands = || open.iter().enumerate().filter(|(_, o)| o.4 == number && o.0 < at && o.2 != note);
            let pick = cands().rfind(|(_, o)| o.1 == voice).or_else(|| cands().next_back()).map(|(i, _)| i);
            if let Some(i) = pick {
                let (_, _, from, _, _, dir) = open.remove(i);
                out.push(Slur { id: p.allocate_id(), from, to: note, dir });
            }
        }
        out
    }
}

struct PartInfo {
    name: String,
    abbr: String,
    /// `<score-instrument>`s: (id, name, MIDI key of an unpitched sound).
    instruments: Vec<(String, String, Option<u8>)>,
}

/// Parses a `score-partwise` document.
pub fn musicxml_str(xml: &str) -> Result<Project, String> {
    // MusicXML files declare their DTD; it is not needed to read them.
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(xml, opts).map_err(|e| format!("not valid XML: {e}"))?;
    let root = doc.root_element();
    if root.has_tag_name("score-timewise") {
        return Err("timewise MusicXML is not supported (export it as partwise)".into());
    }
    if !root.has_tag_name("score-partwise") {
        return Err("not a MusicXML score".into());
    }
    let mut p = Project { sample_rate: 48000.0, next_id: 1, ..Default::default() };
    let movement_title = read_header(root, &mut p);
    let info = part_list(root);
    let parts: Vec<Node> = children(root, "part").collect();
    if parts.is_empty() {
        return Err("the score has no parts".into());
    }
    let bars = Bars::read(parts[0]);
    let mut movement = Movement {
        id: 0,
        ordinal: 0,
        title: movement_title,
        length: bars.end.max(Frac::int(1)),
        revision: 0,
        tempo: vec![],
        meter: vec![],
        keys: vec![],
        barlines: vec![],
        rehearsal: vec![],
        navigation: vec![],
        slurs: vec![],
        endings: vec![],
        lanes: vec![], breaks: vec![], cross: vec![], automation: vec![], tweaks: vec![], frames: vec![], annotations: vec![],
    };
    for (pi, part) in parts.iter().enumerate() {
        let music = PartReader::read(*part, pi == 0, &bars, &mut movement, &mut p);
        let pinfo = info.get(part.attribute("id").unwrap_or_default());
        let before = movement.lanes.len();
        add_part(music, pi, pinfo, &mut movement, &mut p);
        division_part(&mut movement, &mut p, before, pinfo.map(|i| i.name.as_str()).unwrap_or(""));
    }
    divisi_from_texts(&mut movement, &mut p);
    finish_movement(&mut movement, bars.pickup);
    movement.id = p.allocate_id();
    p.movements.push(movement);
    // "Bass" and "Basses": a choir's or an orchestra's, as the score says.
    p.settle_basses(None);
    Ok(p)
}

/// The work's title, composer and the like into the project; the
/// movement's own title (when it is not the work's).
fn read_header(root: Node, p: &mut Project) -> String {
    p.title = child(root, "work").and_then(|w| text_of(w, "work-title")).or_else(|| text_of(root, "movement-title")).unwrap_or_default();
    p.composer = child(root, "identification")
        .and_then(|i| children(i, "creator").find(|c| c.attribute("type") == Some("composer")))
        .and_then(|c| c.text())
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    if let Some(ident) = child(root, "identification") {
        let creator = |kind: &str| children(ident, "creator").find(|c| c.attribute("type") == Some(kind)).and_then(|c| c.text()).map(|t| t.trim().to_string());
        p.lyricist = creator("lyricist").unwrap_or_default();
        p.arranger = creator("arranger").unwrap_or_default();
        p.copyright = text_of(ident, "rights").unwrap_or_default();
    }
    p.subtitle = children(root, "credit").find(|c| text_of(*c, "credit-type").as_deref() == Some("subtitle")).and_then(|c| text_of(c, "credit-words")).unwrap_or_default();
    text_of(root, "movement-title").filter(|t| *t != p.title).unwrap_or_default()
}

/// The `<part-list>`: each part's names and instruments, by part id.
fn part_list(root: Node) -> BTreeMap<String, PartInfo> {
    let mut info = BTreeMap::new();
    let Some(list) = child(root, "part-list") else { return info };
    for sp in children(list, "score-part") {
        let id = sp.attribute("id").unwrap_or_default().to_string();
        let name = text_of(sp, "part-name").filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
        let abbr = text_of(sp, "part-abbreviation").unwrap_or_default();
        let instruments = children(sp, "score-instrument")
            .map(|si| {
                let iid = si.attribute("id").unwrap_or_default().to_string();
                let key = children(sp, "midi-instrument").find(|mi| mi.attribute("id") == Some(iid.as_str())).and_then(|mi| int(mi, "midi-unpitched")).map(|k| (k - 1).clamp(0, 127) as u8);
                (iid, text_of(si, "instrument-name").unwrap_or_default(), key)
            })
            .collect();
        info.insert(id, PartInfo { name, abbr, instruments });
    }
    info
}

/// The longest a note, rest, `<backup>`, `<forward>` or direction offset
/// is taken to be, in whole notes: a longer one is a damaged file's, and
/// would make the movement endless.
const LONGEST_WHOLE_NOTES: i64 = 16;
/// The finest `<divisions>` (per quarter note) taken.
const MAX_DIVISIONS: i64 = 1 << 20;

/// The most staves a part has (`<staves>`, `<staff>`).
const MAX_STAVES: usize = 8;

/// A `<staff>` number (from 1) as an index (from 0), within [`MAX_STAVES`].
fn staff_index(number: Option<usize>) -> usize {
    number.unwrap_or(1).clamp(1, MAX_STAVES) - 1
}

/// An element's `<duration>`, at `divisions` per quarter note (see
/// [`LONGEST_WHOLE_NOTES`]).
fn duration(e: Node, divisions: i64) -> Frac {
    let d = int(e, "duration").unwrap_or(0).clamp(0, divisions * 4 * LONGEST_WHOLE_NOTES);
    Frac::new(d, divisions * 4)
}

/// Where the bars start (and the end), from the first part: each bar is as
/// long as its longest voice (or its time signature when empty). A short
/// first bar is a pickup.
struct Bars {
    starts: Vec<Frac>,
    end: Frac,
    pickup: Option<Frac>,
}

impl Bars {
    fn read(part: Node) -> Bars {
        let mut meter_len = Frac::int(1);
        let mut starts: Vec<Frac> = Vec::new();
        let mut pickup = None;
        let mut divisions: i64 = 1;
        let mut at = Frac::ZERO;
        for (mi, m) in children(part, "measure").enumerate() {
            starts.push(at);
            let mut cursor = Frac::ZERO;
            let mut longest = Frac::ZERO;
            let mut last_dur = Frac::ZERO;
            for e in m.children().filter(|c| c.is_element()) {
                match e.tag_name().name() {
                    "attributes" => {
                        if let Some(d) = int(e, "divisions") {
                            divisions = d.clamp(1, MAX_DIVISIONS);
                        }
                        if let Some(t) = child(e, "time") {
                            if let (Some(b), Some(bt)) = (beats(t), beat_type(t)) {
                                meter_len = Frac::new(b, bt.max(1));
                            }
                        }
                    }
                    "note" => {
                        if child(e, "grace").is_some() {
                            continue;
                        }
                        let d = duration(e, divisions);
                        if child(e, "chord").is_some() {
                            cursor = cursor - last_dur;
                        }
                        cursor = cursor + d;
                        last_dur = d;
                    }
                    "backup" => cursor = cursor - duration(e, divisions),
                    "forward" => cursor = cursor + duration(e, divisions),
                    _ => {}
                }
                longest = longest.max(cursor);
            }
            let len = if longest > Frac::ZERO { longest } else { meter_len };
            if mi == 0 && len < meter_len {
                pickup = Some(len);
            }
            at = at + len;
        }
        starts.push(at);
        Bars { starts, end: at, pickup }
    }
}

/// One part as read: its staves and slurs, and what its notes say about
/// its instruments.
struct PartReader {
    first: bool,
    staves: Vec<StaffMusic>,
    slurs: PartSlurs,
    divisions: i64,
    open_endings: BTreeMap<String, Frac>,
    /// A transposing part is written: <transpose> says what turns its
    /// written pitches into sounding ones.
    to_concert: corinzia_model::Interval,
    /// Notes per (voice, staff written on): a voice's own staff is where
    /// most of its notes are, and its few notes on another staff are
    /// written there (cross-staff).
    counts: BTreeMap<(String, usize), usize>,
    cross: Vec<(Id, i8)>,
    any_beams: bool,
    /// Notes' instruments: (start, `<score-instrument>` id), and a
    /// percussion part's sounds: (position, instrument id, notehead).
    note_insts: Vec<(Frac, String)>,
    sounds: Vec<(Pitch, String, String)>,
}

impl PartReader {
    /// Reads a part's measures; the first part also gives the movement its
    /// keys, meters, barlines and breaks.
    fn read(part: Node, first: bool, bars: &Bars, movement: &mut Movement, p: &mut Project) -> PartReader {
        let mut counts: BTreeMap<(String, usize), usize> = BTreeMap::new();
        for n in children(part, "measure").flat_map(|m| children(m, "note")) {
            let voice = text_of(n, "voice").unwrap_or_else(|| "1".into());
            *counts.entry((voice, staff_index(num::<usize>(n, "staff")))).or_default() += 1;
        }
        let mut r = PartReader {
            first,
            staves: vec![StaffMusic::default()],
            slurs: PartSlurs::default(),
            divisions: 1,
            open_endings: BTreeMap::new(),
            to_concert: corinzia_model::Interval::default(),
            counts,
            cross: Vec::new(),
            any_beams: false,
            note_insts: Vec::new(),
            sounds: Vec::new(),
        };
        for (mi, m) in children(part, "measure").enumerate() {
            let Some(&bar) = bars.starts.get(mi) else { break };
            let bar_end = bars.starts.get(mi + 1).copied().unwrap_or(bars.end);
            let mut cursor = Frac::ZERO;
            let mut last_start = Frac::ZERO;
            for e in m.children().filter(|c| c.is_element()) {
                let at = bar + cursor;
                match e.tag_name().name() {
                    "attributes" => r.attributes(e, mi, at, bar, movement),
                    "backup" => cursor = cursor - r.duration(e),
                    "forward" => cursor = cursor + r.duration(e),
                    "direction" => {
                        let longest = r.divisions * 4 * LONGEST_WHOLE_NOTES;
                        let off = int(e, "offset").map(|o| Frac::new(o.clamp(-longest, longest), r.divisions * 4)).unwrap_or(Frac::ZERO);
                        let at = (at + off).max(Frac::ZERO);
                        let staff = r.staff(staff_index(num::<usize>(e, "staff")));
                        direction(e, at, (bar, bar_end), first, staff, movement, p);
                    }
                    "harmony" => {
                        use corinzia_model::SymbolKind;
                        let staff = staff_index(num::<usize>(e, "staff"));
                        if let Some(n) = child(e, "numeral") {
                            // A Roman numeral: as written, else from its number.
                            let root = child(n, "numeral-root");
                            let text = root.and_then(|r| r.attribute("text").map(String::from)).or_else(|| root.and_then(|r| r.text()).and_then(|t| t.trim().parse::<usize>().ok()).and_then(|k| ["I", "II", "III", "IV", "V", "VI", "VII"].get(k.wrapping_sub(1)).map(|s| s.to_string())));
                            if let Some(t) = text {
                                r.staff(staff).chords.push((at, t, SymbolKind::Roman));
                            }
                        } else if let Some(t) = harmony_text(e).or_else(|| child(e, "frame").map(|_| String::new())) {
                            let t = if r.to_concert.is_zero() || t.is_empty() { t } else { corinzia_model::notation::transpose_chord_text(&t, r.to_concert) };
                            match child(e, "frame") {
                                Some(f) => {
                                    // Its frets, low string to high (x: not played).
                                    let mut frets = ["x".to_string(), "x".into(), "x".into(), "x".into(), "x".into(), "x".into()];
                                    for fnode in children(f, "frame-note") {
                                        if let (Some(st), Some(fr)) = (int(fnode, "string"), int(fnode, "fret")) {
                                            if (1..=6).contains(&st) {
                                                frets[(6 - st) as usize] = fr.to_string();
                                            }
                                        }
                                    }
                                    let frets = if frets.iter().all(|f| f.len() == 1) { frets.concat() } else { frets.join("-") };
                                    let printed = e.attribute("print-object") != Some("no");
                                    let text = if printed && !t.is_empty() { format!("{t} {frets}") } else { frets };
                                    r.staff(staff).chords.push((at, text, SymbolKind::Fret));
                                }
                                None => r.staff(staff).chords.push((at, t, SymbolKind::Chord)),
                            }
                        }
                    }
                    "figured-bass" => {
                        let mut figs = Vec::new();
                        for f in children(e, "figure") {
                            let acc = |n: &str| match text_of(f, n).as_deref() {
                                Some("sharp") => "#",
                                Some("flat") => "b",
                                Some("natural") => "n",
                                _ => "",
                            };
                            figs.push(format!("{}{}{}", acc("prefix"), text_of(f, "figure-number").unwrap_or_default(), acc("suffix")));
                        }
                        let figs: Vec<String> = figs.into_iter().filter(|f| !f.is_empty()).collect();
                        if !figs.is_empty() {
                            // Under the bass: the part's lowest staff.
                            let last = r.staves.len().saturating_sub(1);
                            r.staff(last).chords.push((at, figs.join(" "), corinzia_model::SymbolKind::Figures));
                        }
                    }
                    "print" if first && mi > 0 => {
                        let page = e.attribute("new-page") == Some("yes");
                        if page || e.attribute("new-system") == Some("yes") {
                            movement.breaks.push(Break { id: p.allocate_id(), at: bar, page, part: None });
                        }
                    }
                    "barline" if first => barline(e, bar, bar_end, &mut r.open_endings, movement, p),
                    "note" => r.note(e, mi, bar, &mut cursor, &mut last_start, p),
                    _ => {}
                }
            }
        }
        // Beams as written, against the engraver's: where they differ, by hand.
        if r.any_beams {
            for st in r.staves.iter_mut() {
                hand_beams(st, &bars.starts, &movement.meter, bars.pickup.is_some());
            }
        }
        r
    }

    /// An element's `<duration>`.
    fn duration(&self, e: Node) -> Frac {
        duration(e, self.divisions)
    }

    /// Staff `i` (counting from 0), added if the part has not had it yet.
    fn staff(&mut self, i: usize) -> &mut StaffMusic {
        while self.staves.len() <= i {
            self.staves.push(StaffMusic::default());
        }
        &mut self.staves[i]
    }

    /// The staff a voice's note belongs to (see `counts`).
    fn home(&self, voice: &str, staff: usize) -> usize {
        let mine: Vec<(usize, usize)> = self.counts.iter().filter(|((v, _), _)| v == voice).map(|((_, s), c)| (*s, *c)).collect();
        let total: usize = mine.iter().map(|x| x.1).sum();
        let here = mine.iter().find(|x| x.0 == staff).map_or(0, |x| x.1);
        match mine.iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))) {
            Some(&(main, _)) if main != staff && here * 3 < total => main,
            _ => staff,
        }
    }

    /// `<attributes>`: divisions, staves, transposition, clefs and
    /// tablature tunings; in the first part, keys and meters.
    fn attributes(&mut self, e: Node, mi: usize, at: Frac, bar: Frac, movement: &mut Movement) {
        if let Some(d) = int(e, "divisions") {
            self.divisions = d.clamp(1, MAX_DIVISIONS);
        }
        if let Some(n) = int(e, "staves") {
            while self.staves.len() < n.clamp(1, MAX_STAVES as i64) as usize {
                self.staves.push(StaffMusic::default());
            }
        }
        if let Some(t) = child(e, "transpose") {
            let oct = int(t, "octave-change").unwrap_or(0) as i32;
            self.to_concert = corinzia_model::Interval::new(int(t, "diatonic").unwrap_or(0) as i32 + 7 * oct, int(t, "chromatic").unwrap_or(0) as i32 + 12 * oct);
        }
        if self.first {
            if let Some(k) = child(e, "key") {
                if let Some(f) = int(k, "fifths") {
                    let minor = text_of(k, "mode").as_deref() == Some("minor");
                    let at = if mi == 0 { Frac::ZERO } else { at };
                    // The written key of a transposing part, at concert pitch.
                    let f = corinzia_model::shift_key(f.clamp(-7, 7) as i32, self.to_concert.fifths());
                    movement.keys.retain(|x| x.at != at);
                    movement.keys.push(Key { at, fifths: f, minor });
                }
            }
            if let Some(t) = child(e, "time") {
                if let (Some(b), Some(bt)) = (beats(t), beat_type(t)) {
                    let at = if mi == 0 { Frac::ZERO } else { bar };
                    movement.meter.retain(|x| x.at != at);
                    // (`print-object="no"`: counted, not shown.)
                    let hidden = t.attribute("print-object") == Some("no");
                    // `symbol="common"` or `"cut"`: C or ¢ for 4/4 or 2/2.
                    let common = matches!(t.attribute("symbol"), Some("common" | "cut")) && matches!((b, bt), (4, 4) | (2, 2));
                    movement.meter.push(Meter { at, num: b, den: bt.max(1), pickup: false, beams: beat_groups(t), hidden, common });
                }
            }
        }
        // Bar repeats and slashes: from the bar they start in to the bar
        // they stop in.
        for ms in children(e, "measure-style") {
            let staff = staff_index(ms.attribute("number").and_then(|n| n.parse::<usize>().ok()));
            for c in ms.children().filter(|c| c.is_element()) {
                let kind = match c.tag_name().name() {
                    "measure-repeat" => LineKind::BarRepeat(match c.text().and_then(|t| t.trim().parse::<u8>().ok()) {
                        Some(2) => 2,
                        Some(4) => 4,
                        _ => 1,
                    }),
                    "slash" | "beat-repeat" => LineKind::Slash,
                    _ => continue,
                };
                let s = self.staff(staff);
                let family = |k: &LineKind| matches!(k, LineKind::BarRepeat(_) | LineKind::Slash);
                if let Some(i) = s.open_lines.iter().rposition(|(_, k)| family(k)) {
                    let (from, k) = s.open_lines.remove(i);
                    if bar > from {
                        s.styled.push((from, bar, k));
                    }
                }
                if c.attribute("type") == Some("start") {
                    s.open_lines.push((bar, kind));
                }
            }
        }
        for sd in children(e, "staff-details") {
            let staff = staff_index(sd.attribute("number").and_then(|n| n.parse::<usize>().ok()));
            let s = self.staff(staff);
            for st in children(sd, "staff-tuning") {
                let step = text_of(st, "tuning-step").and_then(|s| "CDEFGAB".find(&s)).unwrap_or(0) as i8;
                let alter = int(st, "tuning-alter").unwrap_or(0) as i8;
                let octave = int(st, "tuning-octave").unwrap_or(2) as i8;
                let line = st.attribute("line").and_then(|l| l.parse::<i64>().ok()).unwrap_or(1);
                let key = Pitch { step, alter, octave }.midi_key().clamp(0, 127) as u8;
                s.tuning.retain(|x| x.0 != line);
                s.tuning.push((line, key));
            }
            if let Some(c) = int(sd, "capo") {
                s.capo = c.clamp(0, 24) as u8;
            }
        }
        for c in children(e, "clef") {
            let staff = staff_index(c.attribute("number").and_then(|n| n.parse::<usize>().ok()));
            let name = clef_name(c);
            let s = self.staff(staff);
            if s.clef.is_none() && at <= Frac::ZERO {
                s.clef = Some(name);
            } else if s.clef.as_deref() != Some(name.as_str()) || !s.clefs.is_empty() {
                s.clefs.push((at, name));
            }
        }
    }

    /// A `<note>` (or rest, or grace note) of bar `mi`, at `cursor` in it.
    fn note(&mut self, e: Node, mi: usize, bar: Frac, cursor: &mut Frac, last_start: &mut Frac, p: &mut Project) {
        if child(e, "grace").is_some() {
            let voice = text_of(e, "voice").unwrap_or_else(|| "1".into());
            let to_concert = self.to_concert;
            grace_note(e, self.staff(staff_index(num::<usize>(e, "staff"))), voice, to_concert, p);
            return;
        }
        let dur = self.duration(e);
        let chord = child(e, "chord").is_some();
        let start = if chord { bar + *last_start } else { bar + *cursor };
        if !chord {
            *last_start = *cursor;
            *cursor = *cursor + dur;
        }
        if dur <= Frac::ZERO {
            return;
        }
        let written = staff_index(num::<usize>(e, "staff"));
        let voice = text_of(e, "voice").unwrap_or_else(|| "1".into());
        let staff = self.home(&voice, written);
        self.staff(staff.max(written));
        if !chord {
            tuplet_marks(e, start, dur, &voice, &mut self.staves[staff]);
        }
        note(e, start, dur, chord, &mut self.staves[staff], staff, voice.clone(), self.to_concert, &mut self.slurs, p);
        let rest = child(e, "rest").is_some();
        let Some(id) = self.staves[staff].voices.get(&voice).and_then(|v| v.last()).map(|ev| ev.id) else { return };
        if !rest {
            if written != staff && !self.cross.iter().any(|c| c.0 == id) {
                self.cross.push((id, written as i8 - staff as i8));
            }
            let unpitched = note_pitch(e, corinzia_model::Interval::default()).filter(|_| child(e, "unpitched").is_some());
            let inst = child(e, "instrument").and_then(|i| i.attribute("id"));
            if let (Some(i), false) = (inst, chord) {
                self.note_insts.push((start, i.to_string()));
            }
            if let Some(pitch) = unpitched {
                self.sounds.push((pitch, inst.unwrap_or_default().to_string(), text_of(e, "notehead").unwrap_or_default()));
            }
        }
        if !chord {
            let beam = children(e, "beam").find(|b| b.attribute("number").unwrap_or("1") == "1").and_then(|b| b.text()).map(|t| t.trim().to_string());
            self.any_beams |= beam.is_some();
            let value = if rest {
                0
            } else {
                match text_of(e, "type").as_deref() {
                    Some("eighth") => 1,
                    Some("16th") => 2,
                    Some("32nd") => 3,
                    Some("64th" | "128th") => 4,
                    _ => 0,
                }
            };
            self.staves[staff].beam_marks.push((voice, mi, start - bar, value, beam, id));
        }
    }
}

/// A part read becomes a player, an instrument (and those it changes to)
/// and a track; each staff a lane.
fn add_part(mut r: PartReader, pi: usize, pinfo: Option<&PartInfo>, movement: &mut Movement, p: &mut Project) {
    // A tablature staff only repeats its notes: its strings go to the instrument.
    let mut tuning: Vec<(i64, u8)> = r.staves.iter().flat_map(|st| st.tuning.iter().copied()).collect();
    let capo = r.staves.iter().map(|st| st.capo).max().unwrap_or(0);
    if r.staves.len() > 1 && r.staves.iter().any(|st| st.clef.as_deref() == Some("tab")) {
        // The tab staff's strings go to the same notes on the notation staff.
        let mut on_tab: BTreeMap<(Frac, i32), u8> = Default::default();
        for st in r.staves.iter().filter(|st| st.clef.as_deref() == Some("tab")) {
            for e in st.voices.values().flatten() {
                for (h, s) in e.heads.iter().zip(&e.strings) {
                    if *s > 0 {
                        on_tab.insert((e.start, h.pitch.midi_key()), *s);
                    }
                }
            }
        }
        for st in r.staves.iter_mut().filter(|st| st.clef.as_deref() != Some("tab")) {
            for e in st.voices.values_mut().flatten() {
                if e.strings.iter().any(|s| *s > 0) {
                    continue;
                }
                let s: Vec<u8> = e.heads.iter().map(|h| on_tab.get(&(e.start, h.pitch.midi_key())).copied().unwrap_or(0)).collect();
                if s.iter().any(|s| *s > 0) {
                    e.strings = s;
                }
            }
        }
    }
    if r.staves.len() > 1 {
        r.staves.retain(|st| st.clef.as_deref() != Some("tab"));
        if r.staves.is_empty() {
            r.staves.push(StaffMusic::default());
        }
    }
    for st in r.staves.iter_mut().filter(|st| st.clef.as_deref() == Some("tab")) {
        st.clef = Some("treble_8".into());
    }
    tuning.sort();
    tuning.dedup_by_key(|t| t.0);
    let tuning: Vec<u8> = tuning.iter().map(|t| t.1).collect();
    // Strings the file gives that are the tab's own choice anyway stay
    // automatic: only a string chosen by hand is kept as one.
    for st in r.staves.iter_mut() {
        for e in st.voices.values_mut().flatten().filter(|e| !e.strings.is_empty()) {
            let keys: Vec<i32> = e.heads.iter().map(|h| h.pitch.midi_key()).collect();
            if tuning.is_empty() || corinzia_score::tab::assign(&keys, &e.strings, &tuning, capo) == corinzia_score::tab::assign(&keys, &[], &tuning, capo) {
                e.strings.clear();
            }
        }
    }

    let name = pinfo.map(|i| i.name.clone()).unwrap_or_else(|| format!("Part {}", pi + 1));
    let abbr = pinfo.map(|i| i.abbr.clone()).unwrap_or_default();
    let (track, player, inst) = (p.allocate_id(), p.allocate_id(), p.allocate_id());
    let clef = r.staves[0].clef.clone().unwrap_or_else(|| "treble".into());
    p.tracks.push(Track { id: track, name: name.clone(), instrument_node: None, note_port: 0, output_bus: None, midi_channel: (pi % 16) as u8, gain_db: 0.0, pan: 0.0, mute: false, solo: false, inserts: vec![], sends: vec![], dynamics_cc: None, program: None, bank: None, techniques: vec![], color: None, folder: String::new(), audio: false, clips: vec![] });
    let percussion = clef == "percussion";
    let scored = pinfo.map(|i| i.instruments.clone()).unwrap_or_default();
    let drums = if percussion { drum_sounds(&r.sounds, &scored, &name) } else { vec![] };
    let (kind, players) = Instrument::kind_from_name(&name);
    p.instruments.push(Instrument { capo: if tuning.is_empty() { 0 } else { capo }, id: inst, player, name: name.clone(), engraver_name: abbr, transposition: r.to_concert.inverse(), clef: clef.clone(), track: Some(track), drums, tuning, kind, players, lyrics: Default::default() });
    let mut held = vec![inst];
    let mut changes = Vec::new();
    if !percussion && scored.len() > 1 {
        changes = instrument_changes(&mut r, &scored, inst, &clef, &mut held, p);
    }
    p.players.push(Player { id: player, name, instruments: held });
    for mut staff in r.staves {
        // A staff starting in another clef than the instrument's (a
        // piano's left hand) gets it as a change at the start.
        let own = staff.clef.clone().unwrap_or_else(|| "treble".into());
        let inst_clef = p.instruments.last().map(|i| i.clef.clone()).unwrap_or_default();
        if own != inst_clef {
            staff.clefs.insert(0, (Frac::ZERO, own));
        }
        let mut lane = finish_staff(staff, player, inst, movement.length, p);
        for &(at, instrument) in &changes {
            lane.changes.push(InstrumentChange { id: p.allocate_id(), at, instrument });
        }
        movement.lanes.push(lane);
    }
    movement.cross.extend(r.cross.iter().copied());
    movement.slurs.extend(r.slurs.pair(p));
}

/// A drum set's sounds: each staff position used, named by its instrument
/// (else the kit's usual sounds, by the part's name).
fn drum_sounds(sounds: &[(Pitch, String, String)], scored: &[(String, String, Option<u8>)], name: &str) -> Vec<DrumSound> {
    let mut drums: Vec<DrumSound> = Vec::new();
    for (pitch, iid, head) in sounds {
        if drums.iter().any(|d| d.position.diatonic() == pitch.diatonic()) {
            continue;
        }
        let si = scored.iter().find(|x| x.0 == *iid);
        drums.push(DrumSound {
            name: si.map(|x| x.1.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Drum".into()),
            position: Pitch { alter: 0, ..*pitch },
            key: si.and_then(|x| x.2).unwrap_or(38),
            head: match head.as_str() {
                "x" | "cross" => Notehead::X,
                "circle-x" => Notehead::CircleX,
                "diamond" => Notehead::Diamond,
                "triangle" => Notehead::Triangle,
                _ => Notehead::Normal,
            },
        });
    }
    if drums.is_empty() {
        drums = corinzia_model::catalog::infer(name).map(|k| k.default_drums()).unwrap_or_default();
    }
    drums
}

/// Instrument changes: notes for another of the part's instruments. Each
/// new one is added (to `held`); the words naming it at a change are
/// dropped, the change itself says it. (time, instrument) per change.
fn instrument_changes(r: &mut PartReader, scored: &[(String, String, Option<u8>)], inst: Id, clef: &str, held: &mut Vec<Id>, p: &mut Project) -> Vec<(Frac, Id)> {
    let player = p.instrument(inst).map(|i| i.player).unwrap_or_default();
    let track = p.instrument(inst).and_then(|i| i.track);
    let mut changes: Vec<(Frac, Id)> = Vec::new();
    r.note_insts.sort_by_key(|a| a.0);
    let first_id = r.note_insts.first().map(|x| x.1.clone()).unwrap_or_default();
    let mut ids: BTreeMap<String, Id> = BTreeMap::new();
    ids.insert(first_id, inst);
    let mut current = inst;
    for (at, iid) in &r.note_insts {
        let id = match ids.get(iid) {
            Some(&id) => id,
            None => {
                let iname = scored.iter().find(|x| x.0 == *iid).map(|x| x.1.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| iid.clone());
                let id = p.allocate_id();
                let (kind, players) = Instrument::kind_from_name(&iname);
                p.instruments.push(Instrument { capo: 0, id, player, name: iname, engraver_name: String::new(), transposition: r.to_concert.inverse(), clef: clef.to_string(), track, drums: vec![], tuning: vec![], kind, players, lyrics: Default::default() });
                held.push(id);
                ids.insert(iid.clone(), id);
                id
            }
        };
        if id != current {
            changes.push((*at, id));
            current = id;
        }
    }
    for &(at, id) in &changes {
        let iname = p.instrument(id).map(|i| i.name.to_lowercase()).unwrap_or_default();
        for st in r.staves.iter_mut() {
            st.texts.retain(|t| !(t.0 == at && t.1.to_lowercase() == iname));
        }
    }
    changes
}

/// Defaults where the first part had none, everything in time order, and
/// a short first bar as a pickup in the opening meter.
fn finish_movement(movement: &mut Movement, pickup: Option<Frac>) {
    if movement.meter.is_empty() {
        movement.meter.push(Meter { at: Frac::ZERO, num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false });
    }
    if movement.keys.is_empty() {
        movement.keys.push(Key { at: Frac::ZERO, fifths: 0, minor: false });
    }
    if movement.tempo.is_empty() {
        movement.tempo.push(Tempo { at: Frac::ZERO, bpm: 120.0, ramp: false, text: String::new(), hidden: false, mark_hidden: false });
    }
    movement.meter.sort_by_key(|a| a.at);
    movement.navigation.sort_by_key(|a| a.at);
    if let Some(len) = pickup {
        if movement.meter.len() == 1 || movement.meter[1].at != len {
            movement.meter[0].at = len;
        } else {
            movement.meter.remove(0);
        }
        movement.meter.insert(0, Meter { at: Frac::ZERO, num: len.num, den: len.den, pickup: true, beams: [0; 8], hidden: false, common: false });
    }
    movement.keys.sort_by_key(|a| a.at);
    movement.tempo.sort_by_key(|a| a.at);
}

/// "2+2+3" beats: the groups (a single number: none).
fn beat_groups(t: Node) -> [u8; 8] {
    let mut out = [0u8; 8];
    let s = text_of(t, "beats").unwrap_or_default();
    let parts: Vec<u8> = s.split('+').filter_map(|x| x.trim().parse::<u8>().ok()).collect();
    if parts.len() > 1 {
        for (o, g) in out.iter_mut().zip(parts) {
            *o = g;
        }
    }
    out
}

/// Beams written in the file, set by hand where they differ from the
/// engraver's groups: a beam broken, joined across groups, or left out.
fn hand_beams(st: &mut StaffMusic, bars: &[Frac], meters: &[Meter], pickup: bool) {
    use corinzia_score::beams::{groups, BeamNote};
    let mut keys: Vec<(String, usize)> = st.beam_marks.iter().map(|m| (m.0.clone(), m.1)).collect();
    keys.sort();
    keys.dedup();
    let mut set: Vec<(Id, u16)> = Vec::new();
    for (voice, bar) in keys {
        if bar == 0 && pickup {
            continue;
        }
        let Some(&start) = bars.get(bar) else { continue };
        let Some(meter) = meters.iter().rfind(|m| m.at <= start) else { continue };
        let mut marks: Vec<&BeamMark> = st.beam_marks.iter().filter(|m| m.0 == voice && m.1 == bar).collect();
        marks.sort_by_key(|a| a.2);
        let notes: Vec<BeamNote> = marks.iter().map(|m| BeamNote { rel: m.2, beams: m.3, rest: m.3 == 0, hand: 0, tuplet: None }).collect();
        let auto = groups(meter.num, meter.den, &meter.beams, &notes);
        let auto_of = |i: usize| auto.iter().position(|g| g.contains(&i));
        // The file's groups: a "begin" starts one, "end" closes it.
        let mut file_of: Vec<Option<usize>> = vec![None; marks.len()];
        let mut g = 0;
        let mut open = false;
        for (i, m) in marks.iter().enumerate() {
            match m.4.as_deref() {
                Some("begin") => {
                    g += 1;
                    open = true;
                    file_of[i] = Some(g);
                }
                Some("continue") if open => file_of[i] = Some(g),
                Some("end") if open => {
                    file_of[i] = Some(g);
                    open = false;
                }
                _ => {}
            }
        }
        for i in 0..marks.len() {
            if notes[i].beams == 0 {
                continue;
            }
            let prev_same_file = i > 0 && file_of[i].is_some() && file_of[i] == file_of[i - 1];
            let prev_same_auto = i > 0 && auto_of(i).is_some() && auto_of(i) == auto_of(i - 1);
            let bits = if file_of[i].is_none() && auto_of(i).is_some() {
                span::NO_BEAM
            } else if prev_same_file && !prev_same_auto {
                span::BEAM_JOIN
            } else if file_of[i].is_some() && !prev_same_file && prev_same_auto {
                span::BEAM_BREAK
            } else {
                0
            };
            if bits != 0 {
                set.push((marks[i].5, bits));
            }
        }
    }
    for v in st.voices.values_mut() {
        for e in v.iter_mut() {
            if let Some(&(_, bits)) = set.iter().find(|s| s.0 == e.id) {
                e.spans = (e.spans & !span::BEAMS) | bits;
            }
        }
    }
}

/// `<beats>` may be "3+2": the sum.
fn beats(t: Node) -> Option<i64> {
    let s = text_of(t, "beats")?;
    s.split('+').map(|x| x.trim().parse::<i64>().ok()).sum::<Option<i64>>().map(|b| b.clamp(1, 64))
}

/// A `<time>`'s beat type, within what notation has (1 to 128).
fn beat_type(t: Node) -> Option<i64> {
    int(t, "beat-type").map(|b| b.clamp(1, 128))
}

/// A navigation mark from the first part (one per kind and position).
fn add_nav(movement: &mut Movement, p: &mut Project, at: Frac, kind: Nav) {
    if !movement.navigation.iter().any(|n| n.at == at && n.kind == kind) {
        movement.navigation.push(NavMark { id: p.allocate_id(), at, kind });
    }
}

fn direction(e: Node, at: Frac, (bar, bar_end): (Frac, Frac), first: bool, staff: &mut StaffMusic, movement: &mut Movement, p: &mut Project) {
    let mut words: Vec<String> = Vec::new();
    let mut bpm: Option<f64> = None;
    let mut bpm_hidden = false;
    let mut dashes: Option<bool> = None; // Some(true) start, Some(false) stop
    for dt in children(e, "direction-type") {
        for c in dt.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "dynamics" => {
                    for d in c.children().filter(|d| d.is_element()) {
                        let name = d.tag_name().name();
                        match DYNAMICS.iter().position(|x| *x == name) {
                            Some(i) => staff.dynamics.push((at, i as u8)),
                            None => {
                                let t = if name == "other-dynamics" { d.text().unwrap_or_default().trim().to_string() } else { name.to_string() };
                                staff.texts.push((at, t, false));
                            }
                        }
                    }
                }
                "wedge" => match c.attribute("type") {
                    Some("crescendo") => staff.wedges.push((at, span::CRESC_START)),
                    Some("diminuendo") => staff.wedges.push((at, span::DIM_START)),
                    Some("stop") => staff.wedges.push((at, span::HAIRPIN_END)),
                    _ => {}
                },
                "harp-pedals" => {
                    let mut notes = Vec::new();
                    for (k, t) in children(c, "pedal-tuning").enumerate() {
                        let step = text_of(t, "pedal-step").unwrap_or_default();
                        let acc = match int(t, "pedal-alter") {
                            Some(a) if a > 0 => "#",
                            Some(a) if a < 0 => "b",
                            _ => "",
                        };
                        if k == 3 {
                            notes.push("|".to_string());
                        }
                        notes.push(format!("{step}{acc}"));
                    }
                    if notes.len() == 8 {
                        staff.chords.push((at, notes.join(" "), corinzia_model::SymbolKind::Harp));
                    }
                }
                "words" => {
                    if let Some(t) = c.text().map(str::trim).filter(|t| !t.is_empty()) {
                        words.push(t.to_string());
                    }
                }
                "dashes" => match c.attribute("type") {
                    Some("start") => dashes = Some(true),
                    Some("stop") => dashes = Some(false),
                    _ => {}
                },
                "metronome" => {
                    bpm_hidden = c.attribute("print-object") == Some("no");
                    let unit = text_of(c, "beat-unit").unwrap_or_else(|| "quarter".into());
                    let dotted = child(c, "beat-unit-dot").is_some();
                    if let Some(pm) = text_of(c, "per-minute").and_then(|t| t.parse::<f64>().ok()) {
                        let quarters = match unit.as_str() {
                            "whole" => 4.0,
                            "half" => 2.0,
                            "eighth" => 0.5,
                            "16th" => 0.25,
                            _ => 1.0,
                        } * if dotted { 1.5 } else { 1.0 };
                        bpm = Some(pm * quarters);
                    }
                }
                "octave-shift" | "pedal" => {
                    let ty = c.attribute("type").unwrap_or("");
                    let octave = c.tag_name().name() == "octave-shift";
                    let close = |staff: &mut StaffMusic, p: &mut Project, pedal: bool| {
                        if let Some(i) = staff.open_lines.iter().rposition(|(_, k)| if pedal { *k == LineKind::Pedal } else { matches!(k, LineKind::Octave(_)) }) {
                            let (from, kind) = staff.open_lines.remove(i);
                            if at > from {
                                staff.lines.push(LineSpan { id: p.allocate_id(), from, to: at, kind });
                            }
                        }
                    };
                    match (octave, ty) {
                        (true, "stop") => close(staff, p, false),
                        (true, "down" | "up") => {
                            let size = c.attribute("size").and_then(|s| s.parse::<i32>().ok()).unwrap_or(8);
                            let k = if size >= 15 { 2 } else { 1 } * if ty == "down" { 1 } else { -1 };
                            staff.open_lines.push((at, LineKind::Octave(k)));
                        }
                        (false, "start") => staff.open_lines.push((at, LineKind::Pedal)),
                        (false, "stop") => close(staff, p, true),
                        (false, "change") => {
                            close(staff, p, true);
                            staff.open_lines.push((at, LineKind::Pedal));
                        }
                        _ => {}
                    }
                }
                "segno" if first => add_nav(movement, p, if at >= bar_end { bar_end } else { bar }, Nav::Segno),
                "coda" if first => add_nav(movement, p, if at >= bar_end { bar_end } else { bar }, Nav::Coda),
                "rehearsal" if first => {
                    let id = p.allocate_id();
                    if !movement.rehearsal.iter().any(|r| r.at == at) {
                        movement.rehearsal.push(RehearsalMark { id, at });
                    }
                }
                _ => {}
            }
        }
    }
    if bpm.is_none() {
        bpm = child(e, "sound").and_then(|s| s.attribute("tempo")).and_then(|t| t.parse::<f64>().ok());
    }
    // Jumps, Fine and To Coda: from the words, else from <sound>; they
    // happen at the end of their bar.
    if first {
        let sound = child(e, "sound");
        let said = |a: &str| sound.and_then(|s| s.attribute(a)).is_some_and(|v| !v.is_empty() && v != "no");
        let from_words = words.iter().position(|w| corinzia_edit::parse_nav(w).is_some_and(|n| !n.at_bar_start()));
        let kind = from_words.and_then(|i| corinzia_edit::parse_nav(&words[i])).or_else(|| {
            if said("dacapo") {
                Some(Nav::DaCapo(NavTo::End))
            } else if said("dalsegno") {
                Some(Nav::DalSegno(NavTo::End))
            } else if said("tocoda") {
                Some(Nav::ToCoda)
            } else if said("fine") {
                Some(Nav::Fine)
            } else {
                None
            }
        });
        if let Some(k) = kind {
            if let Some(i) = from_words {
                words.remove(i);
            }
            add_nav(movement, p, if at > bar { bar_end } else { bar }, k);
        }
    }
    // Words with dashes: a crescendo or diminuendo in words, or a gradual
    // change of tempo (rit., accel.), to where the dashes stop.
    if dashes == Some(true) {
        if let Some(i) = words.iter().position(|w| corinzia_edit::parse_hairpin_words(w).is_some()) {
            let cresc = corinzia_edit::parse_hairpin_words(&words.remove(i)).unwrap();
            staff.wedges.push((at, if cresc { span::CRESC_START } else { span::DIM_START } | span::TEXT_HAIRPIN));
            staff.dashes.push(false);
        } else if let Some(i) = words.iter().position(|w| corinzia_edit::parse_gradual(w).is_some()) {
            let w = words.remove(i);
            staff.dashes.push(true);
            if first {
                // (A sound tempo here is where it starts from.)
                let now = bpm.take().unwrap_or_else(|| movement.tempo.iter().filter(|t| t.at <= at).max_by_key(|t| t.at).map_or(120.0, |t| t.bpm));
                movement.tempo.retain(|t| t.at != at);
                movement.tempo.push(Tempo { at, bpm: now, ramp: true, text: w, hidden: false, mark_hidden: false });
                staff.gradual = Some(corinzia_edit::parse_gradual(&movement.tempo.last().unwrap().text).unwrap_or(false));
            }
        }
    } else if dashes == Some(false) {
        match staff.dashes.pop() {
            Some(false) => staff.wedges.push((at, span::HAIRPIN_END)),
            Some(true) => {
                // Where a gradual change arrives: its speed (a hidden mark
                // when the file gives none).
                if let (Some(faster), true, None) = (staff.gradual.take(), first, bpm) {
                    let from = movement.tempo.iter().filter(|t| t.at < at).max_by_key(|t| t.at).map_or(120.0, |t| t.bpm);
                    movement.tempo.retain(|t| t.at != at);
                    movement.tempo.push(Tempo { at, bpm: corinzia_model::bounded_bpm(from * if faster { 1.25 } else { 0.8 }), ramp: false, text: String::new(), hidden: false, mark_hidden: true });
                }
            }
            None => {}
        }
    }
    match bpm {
        Some(b) if first => {
            movement.tempo.retain(|t| t.at != at);
            movement.tempo.push(Tempo { at, bpm: corinzia_model::bounded_bpm(b), ramp: false, text: words.join(" "), hidden: false, mark_hidden: bpm_hidden && words.is_empty() });
        }
        _ => {
            // Words above the staff are directions (technique text, set
            // above); below, expression.
            let above = e.attribute("placement") == Some("above");
            for w in words {
                staff.texts.push((at, w, above));
            }
        }
    }
}

fn barline(e: Node, bar: Frac, bar_end: Frac, open: &mut BTreeMap<String, Frac>, movement: &mut Movement, p: &mut Project) {
    let right = e.attribute("location").unwrap_or("right") == "right";
    // A sign on a barline starts the bar after it.
    for (tag, kind) in [("segno", Nav::Segno), ("coda", Nav::Coda)] {
        if child(e, tag).is_some() {
            add_nav(movement, p, if right { bar_end } else { bar }, kind);
        }
    }
    let at = if right { bar_end } else { bar };
    let style = text_of(e, "bar-style").unwrap_or_default();
    let repeat = child(e, "repeat").and_then(|r| r.attribute("direction").map(String::from));
    let kind = match (repeat.as_deref(), style.as_str()) {
        (Some("forward"), _) => Some(BarKind::RepeatStart),
        (Some("backward"), _) => Some(BarKind::RepeatEnd),
        (_, "light-heavy") => Some(BarKind::Final),
        (_, "light-light") => Some(BarKind::Double),
        _ => None,
    };
    if let Some(kind) = kind {
        // A backward repeat meeting a forward one is both.
        if let Some(b) = movement.barlines.iter_mut().find(|b| b.at == at) {
            let both = matches!((b.kind, kind), (BarKind::RepeatEnd, BarKind::RepeatStart) | (BarKind::RepeatStart, BarKind::RepeatEnd));
            if both {
                b.kind = BarKind::RepeatBoth;
            }
        } else {
            let id = p.allocate_id();
            movement.barlines.push(Barline { id, at, kind });
        }
    }
    if let Some(en) = child(e, "ending") {
        let numbers = en.attribute("number").unwrap_or("1").to_string();
        match en.attribute("type") {
            Some("start") => {
                open.insert(numbers, bar);
            }
            Some("stop") | Some("discontinue") => {
                let from = open.remove(&numbers).unwrap_or(bar);
                let passes = numbers.split([',', ' ']).filter_map(|n| n.trim().parse::<u8>().ok()).filter(|n| (1..=8).contains(n)).fold(0u8, |acc, n| acc | 1 << (n - 1));
                let id = p.allocate_id();
                movement.endings.push(Ending { id, from, to: bar_end, passes: if passes == 0 { 1 } else { passes } });
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
/// A `<grace>` note: waits in its voice for the next note (a `<chord/>`
/// grace joins the one before).
fn grace_note(e: Node, staff: &mut StaffMusic, voice: String, to_concert: corinzia_model::Interval, p: &mut Project) {
    let Some(pitch) = note_pitch(e, to_concert) else { return };
    let pending = staff.graces.entry(voice).or_default();
    let head = Head { id: p.allocate_id(), pitch, tie: false, velocity: 0 };
    if child(e, "chord").is_some() {
        if let Some(g) = pending.last_mut() {
            g.heads.push(head);
            g.heads.sort_by_key(|h| h.pitch.diatonic());
            return;
        }
    }
    let base = match text_of(e, "type").as_deref() {
        Some("16th") => 16,
        Some("32nd") => 32,
        Some("64th") => 64,
        _ => 8,
    };
    let slash = child(e, "grace").and_then(|g| g.attribute("slash")) == Some("yes");
    pending.push(Grace { id: p.allocate_id(), heads: vec![head], base, slash, slur: false });
}

/// A note's pitch (unpitched notes at their display position), at concert pitch.
fn note_pitch(e: Node, to_concert: corinzia_model::Interval) -> Option<Pitch> {
    let pitch = child(e, "pitch").map(|pn| {
        let step = text_of(pn, "step").and_then(|s| "CDEFGAB".find(&s)).unwrap_or(0) as i8;
        let alter = text_of(pn, "alter").and_then(|a| a.parse::<f64>().ok()).map(|a| a.round() as i8).unwrap_or(0).clamp(-2, 2);
        let octave = num::<i8>(pn, "octave").unwrap_or(4).clamp(-1, 9);
        Pitch { step, alter, octave }.transposed(to_concert)
    });
    pitch.or_else(|| {
        child(e, "unpitched").map(|u| Pitch {
            step: text_of(u, "display-step").and_then(|s| "CDEFGAB".find(&s)).unwrap_or(6) as i8,
            alter: 0,
            octave: num::<i8>(u, "display-octave").unwrap_or(4).clamp(-1, 9),
        })
    })
}

#[allow(clippy::too_many_arguments)]
fn note(e: Node, start: Frac, dur: Frac, chord: bool, staff: &mut StaffMusic, staff_index: usize, voice: String, to_concert: corinzia_model::Interval, slurs: &mut PartSlurs, p: &mut Project) {
    let rest = child(e, "rest").is_some();
    let pitch = note_pitch(e, to_concert);
    let tie = children(e, "tie").any(|t| t.attribute("type") == Some("start"))
        || child(e, "notations").is_some_and(|n| children(n, "tied").any(|t| t.attribute("type") == Some("start")));
    let mut arts = if child(e, "cue").is_some() { art::CUE } else { 0u32 };
    let mut finger: Option<u8> = None;
    let mut string_no: Option<u8> = None;
    let mut slur_marks: Vec<(bool, u8, i8)> = Vec::new();
    let mut spans = 0u16;
    // Every <notations> of the note (some files split them).
    for nt in children(e, "notations") {
        for c in nt.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "slur" => {
                    let number = c.attribute("number").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1);
                    let dir = match c.attribute("placement").or(c.attribute("orientation")) {
                        Some("above" | "over") => 1,
                        Some("below" | "under") => -1,
                        _ => 0,
                    };
                    match c.attribute("type") {
                        Some("start") => slur_marks.push((true, number, dir)),
                        Some("stop") => slur_marks.push((false, number, 0)),
                        _ => {}
                    }
                }
                "fermata" => arts |= art::FERMATA,
                "tied" if c.attribute("type") == Some("let-ring") => spans |= span::LET_RING,
                // A glissando (wavy) or a slide (straight) to the next note.
                "glissando" | "slide" if c.attribute("type") == Some("start") => {
                    spans |= span::GLISS;
                    // A glissando is wavy unless said otherwise; a slide straight.
                    let wavy = match c.attribute("line-type") {
                        Some(t) => t == "wavy",
                        None => c.tag_name().name() == "glissando",
                    };
                    if wavy {
                        spans |= span::WAVY;
                    }
                }
                "technical" => {
                    for t in c.children().filter(|t| t.is_element()) {
                        match t.tag_name().name() {
                            "up-bow" => arts |= art::UP_BOW,
                            "down-bow" => arts |= art::DOWN_BOW,
                            "stopped" if t.attribute("smufl") == Some("pictChokeCymbal") => arts |= art::CHOKE,
                            "string" => string_no = t.text().and_then(|x| x.trim().parse::<u8>().ok()).filter(|s| (1..=10).contains(s)),
                            "fingering" => finger = t.text().and_then(|x| x.trim().parse::<u8>().ok()).filter(|f| *f <= 5),
                            _ => {}
                        }
                    }
                }
                "arpeggiate" => arts |= art::ARPEGGIO,
                "articulations" => {
                    for a in c.children().filter(|a| a.is_element()) {
                        arts |= match a.tag_name().name() {
                            "staccato" => art::STACCATO,
                            "accent" => art::ACCENT,
                            "tenuto" => art::TENUTO,
                            "detached-legato" => art::TENUTO | art::STACCATO,
                            "strong-accent" => art::MARCATO,
                            "staccatissimo" | "spiccato" => art::STACCATISSIMO,
                            "breath-mark" => art::BREATH,
                            "caesura" => art::CAESURA,
                            _ => 0,
                        };
                    }
                }
                "ornaments" => {
                    // A trill with a wavy line: the line is the trill.
                    let wavy = children(c, "wavy-line").any(|w| w.attribute("type") == Some("start"));
                    for o in c.children().filter(|o| o.is_element()) {
                        arts |= match o.tag_name().name() {
                            "trill-mark" if !wavy => art::TRILL,
                            "mordent" | "inverted-mordent" => art::MORDENT,
                            "turn" | "inverted-turn" => art::TURN,
                            // Between two notes (start on the first), or on one.
                            "tremolo" => {
                                let strokes = o.text().and_then(|t| t.trim().parse::<u8>().ok()).unwrap_or(3);
                                match o.attribute("type") {
                                    Some("start") => {
                                        spans |= span::TREM_PAIR | span::strokes_bits(strokes);
                                        0
                                    }
                                    Some("stop") => 0,
                                    // (An "unmeasured" buzz: three strokes.)
                                    _ => {
                                        spans |= span::strokes_bits(strokes);
                                        art::TREMOLO
                                    }
                                }
                            }
                            "wavy-line" => {
                                match o.attribute("type") {
                                    Some("start") => staff.open_lines.push((start, LineKind::Trill)),
                                    Some("stop") => {
                                        if let Some(i) = staff.open_lines.iter().rposition(|(_, k)| *k == LineKind::Trill) {
                                            let (from, kind) = staff.open_lines.remove(i);
                                            if start + dur > from {
                                                staff.lines.push(LineSpan { id: p.allocate_id(), from, to: start + dur, kind });
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                                0
                            }
                            _ => 0,
                        };
                    }
                }
                _ => {}
            }
        }
    }
    let lyrics: Vec<Lyric> = children(e, "lyric")
        .filter_map(|l| {
            let text = text_of(l, "text")?;
            let verse = l.attribute("number").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
            let syl = text_of(l, "syllabic").unwrap_or_default();
            Some(Lyric { verse, text, hyphen: syl == "begin" || syl == "middle", extend: child(l, "extend").is_some() })
        })
        .collect();
    let graces = if chord { vec![] } else { staff.graces.remove(&voice).unwrap_or_default() };
    let events = staff.voices.entry(voice.clone()).or_default();
    if chord && !rest {
        if let (Some(last), Some(pitch)) = (events.last_mut(), pitch) {
            if last.start == start && !last.is_rest() {
                let id = p.allocate_id();
                // Fingers stay with their heads as the chord is sorted.
                let mut fingers = std::mem::take(&mut last.fingering);
                fingers.resize(last.heads.len(), 0);
                let mut strings = std::mem::take(&mut last.strings);
                strings.resize(last.heads.len(), 0);
                let mut both: Vec<(Head, (u8, u8))> = last.heads.drain(..).zip(fingers.into_iter().zip(strings)).collect();
                both.push((Head { id, pitch, tie, velocity: 0 }, (finger.unwrap_or(0), string_no.unwrap_or(0))));
                both.sort_by_key(|(h, _)| h.pitch.diatonic());
                let (heads, marks): (Vec<Head>, Vec<(u8, u8)>) = both.into_iter().unzip();
                let (fingers, strings): (Vec<u8>, Vec<u8>) = marks.into_iter().unzip();
                last.heads = heads;
                last.fingering = if fingers.iter().any(|&f| f > 0) { fingers } else { vec![] };
                last.strings = if strings.iter().any(|&f| f > 0) { strings } else { vec![] };
                last.kind = EventKind::Chord;
                last.articulations |= arts;
                last.spans |= spans;
                let note = last.id;
                slurs.marks.extend(slur_marks.iter().map(|&(st, n, d)| (start, (staff_index, voice.clone()), note, st, n, d)));
                return;
            }
        }
    }
    let id = p.allocate_id();
    let heads = match (rest, pitch) {
        (false, Some(pitch)) => vec![Head { id: p.allocate_id(), pitch, tie, velocity: 0 }],
        _ => vec![],
    };
    let kind = if heads.is_empty() { EventKind::Rest } else { EventKind::Note };
    events.push(Event { strings: string_no.filter(|_| !rest).into_iter().collect(), id, kind, start, duration: dur, heads, articulations: arts, dynamic: None, spans, lyrics, graces, fingering: finger.filter(|_| !rest).into_iter().collect() });
    if !rest {
        slurs.marks.extend(slur_marks.iter().map(|&(st, n, d)| (start, (staff_index, voice.clone()), id, st, n, d)));
    }
}

/// `<tuplet type="start|stop">` on a note (nested ones too): the ratio
/// from `<tuplet-actual>`/`<tuplet-normal>`, else `<time-modification>`.
fn tuplet_marks(e: Node, start: Frac, dur: Frac, voice: &str, s: &mut StaffMusic) {
    let tm = child(e, "time-modification");
    let (ta, tn) = (tm.and_then(|t| int(t, "actual-notes")).unwrap_or(3), tm.and_then(|t| int(t, "normal-notes")).unwrap_or(2));
    let marks: Vec<Node> = children(e, "notations").flat_map(|n| children(n, "tuplet")).collect();
    for t in marks.iter().filter(|t| t.attribute("type") == Some("start")) {
        let number = |tag: &str| child(*t, tag).and_then(|x| int(x, "tuplet-number"));
        let (a, n) = (number("tuplet-actual").unwrap_or(ta), number("tuplet-normal").unwrap_or(tn));
        s.open_tuplets.entry(voice.to_string()).or_default().push((start, a.max(1), n.max(1)));
    }
    for _ in marks.iter().filter(|t| t.attribute("type") == Some("stop")) {
        if let Some((from, actual, normal)) = s.open_tuplets.get_mut(voice).and_then(|o| o.pop()) {
            s.tuplets.entry(voice.to_string()).or_default().push(Tuplet { start: from, length: start + dur - from, actual, normal });
        }
    }
}

/// A staff's lane: voices numbered in order of appearance (at most four;
/// further ones join the fourth), voice 1 filled with rests where it is
/// silent; dynamics and hairpins on the next note.
fn finish_staff(mut s: StaffMusic, player: Id, inst: Id, length: Frac, p: &mut Project) -> Lane {
    let mut voices: Vec<Vec<Event>> = Vec::new();
    let mut tuplets: Vec<Vec<Tuplet>> = Vec::new();
    // The voice with the most music first.
    let mut named: Vec<(String, Vec<Event>)> = std::mem::take(&mut s.voices).into_iter().collect();
    if !s.ordered {
        named.sort_by_key(|(name, evs)| (std::cmp::Reverse(evs.iter().filter(|e| !e.is_rest()).count()), name.clone()));
    }
    for (name, mut evs) in named {
        evs.sort_by_key(|e| e.start);
        let ts = s.tuplets.remove(&name).unwrap_or_default();
        if voices.len() < 4 {
            voices.push(evs);
            tuplets.push(ts);
        } else {
            voices[3].extend(evs);
            voices[3].sort_by_key(|e| e.start);
            tuplets[3].extend(ts);
        }
    }
    if voices.is_empty() {
        voices.push(Vec::new());
        tuplets.push(Vec::new());
    }
    // Dynamics and hairpins go on the first event at or after them (any voice, voice 1 first).
    let attach = |voices: &mut Vec<Vec<Event>>, at: Frac, f: &mut dyn FnMut(&mut Event)| {
        for v in voices.iter_mut() {
            if let Some(e) = v.iter_mut().find(|e| e.start >= at && !e.is_rest()) {
                f(e);
                return;
            }
        }
    };
    for (at, d) in std::mem::take(&mut s.dynamics) {
        attach(&mut voices, at, &mut |e| e.dynamic = Some(d));
    }
    for (at, w) in std::mem::take(&mut s.wedges) {
        if w == span::HAIRPIN_END {
            // A hairpin ends on the note (or rest) at its stop, as LilyPond's
            // \! does; the engraver stops one ending on a bar's first note at
            // the barline. A stop after the last note ends it there.
            let next = voices.iter_mut().flat_map(|v| v.iter_mut()).filter(|e| e.start >= at).min_by_key(|e| e.start);
            match next {
                Some(e) => e.spans |= span::HAIRPIN_END,
                None => {
                    if let Some(e) = voices.iter_mut().flat_map(|v| v.iter_mut()).filter(|e| !e.is_rest()).max_by_key(|e| e.start) {
                        e.spans |= span::HAIRPIN_END;
                    }
                }
            }
        } else {
            attach(&mut voices, at, &mut |e| e.spans |= w);
        }
    }
    // Voice 1 runs from 0 to the end without gaps; overlaps are trimmed.
    let mut v1: Vec<Event> = Vec::new();
    let mut t = Frac::ZERO;
    for e in std::mem::take(&mut voices[0]) {
        if e.start < t {
            continue;
        }
        if e.start > t {
            v1.push(rest(p, t, e.start - t));
        }
        t = e.end();
        v1.push(e);
    }
    if t < length {
        v1.push(rest(p, t, length - t));
    }
    voices[0] = v1;
    let mut lane_voices = Vec::new();
    for (i, (evs, ts)) in voices.into_iter().zip(tuplets).enumerate() {
        let id = p.allocate_id();
        let ts = corinzia_edit::tuplets::sanitize(&evs, &ts);
        lane_voices.push(Voice { id, index: i as u8 + 1, events: Arc::new(evs), tuplets: ts });
    }
    for (from, to, kind) in std::mem::take(&mut s.styled) {
        s.lines.push(LineSpan { id: p.allocate_id(), from, to: to.min(length), kind });
    }
    // Lines never stopped run to the end.
    for (from, kind) in std::mem::take(&mut s.open_lines) {
        if from < length {
            s.lines.push(LineSpan { id: p.allocate_id(), from, to: length, kind });
        }
    }
    s.lines.sort_by_key(|a| a.from);
    let change = p.allocate_id();
    let clefs = s.clefs.into_iter().map(|(at, clef)| ClefChange { id: p.allocate_id(), at, clef }).collect();
    let texts = s.texts.into_iter().map(|(at, text, above)| TextItem { id: p.allocate_id(), at, text, kind: if above { TextKind::Technique } else { TextKind::Expression }, shown: Shown::Both }).collect();
    let chords = s.chords.into_iter().map(|(at, text, kind)| ChordSymbol { id: p.allocate_id(), at, text, kind }).collect();
    Lane { player, changes: vec![InstrumentChange { id: change, at: Frac::ZERO, instrument: inst }], clefs, texts, chords, lines: s.lines, voices: lane_voices, size: 1.0, ossia: false, division: 0, divisi: vec![] }
}

fn rest(p: &mut Project, start: Frac, duration: Frac) -> Event {
    Event { strings: vec![], id: p.allocate_id(), kind: EventKind::Rest, start, duration, heads: vec![], articulations: 0, dynamic: None, spans: 0, lyrics: vec![], graces: vec![], fingering: vec![] }
}

/// A staff's "div." and "unis.": its divisi (at any beat), on the division
/// staves under it where they have notes there, else on the staff itself
/// as voices (as many divisions as it has voices there, at least two).
pub(crate) fn divisi_from_texts(m: &mut Movement, p: &mut Project) {
    for li in 0..m.lanes.len() {
        if m.lanes[li].division != 0 {
            continue;
        }
        let player = m.lanes[li].player;
        let under: Vec<usize> = (li + 1..m.lanes.len()).take_while(|&k| m.lanes[k].division >= 2 && m.lanes[k].player == player).collect();
        let is_mark = |t: &TextItem| matches!(t.text.trim().to_lowercase().as_str(), "div." | "div" | "divisi" | "unis." | "unis" | "unison");
        let mut marks: Vec<(Frac, bool)> = m.lanes[li]
            .texts
            .iter()
            .filter(|t| is_mark(t))
            .map(|t| (t.at, t.text.trim().to_lowercase().starts_with("unis")))
            .collect();
        if marks.is_empty() {
            continue;
        }
        marks.sort();
        m.lanes[li].texts.retain(|t| !is_mark(t));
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
        let staves = 1 + under.iter().map(|&k| m.lanes[k].division - 1).max().unwrap_or(1);
        for (from, to) in spans {
            let sounds = |_: &Lane, v: &Voice| v.events.iter().any(|e| !e.is_rest() && e.start >= from && e.start < to);
            let one_staff = !under.iter().any(|&k| m.lanes[k].voices.iter().any(|v| sounds(&m.lanes[k], v)));
            let voices = m.lanes[li].voices.iter().filter(|v| sounds(&m.lanes[li], v)).count() as u8;
            let parts = if one_staff && under.is_empty() { voices.clamp(2, 8) } else { staves };
            let id = p.allocate_id();
            m.lanes[li].divisi.push(DivisiSpan { id, from, to, parts, one_staff });
        }
    }
}


/// A part named "2.", "3." … right after another (as division staves are
/// exported): that staff's division, its player's, not a player of its own.
fn division_part(m: &mut Movement, p: &mut Project, before: usize, name: &str) {
    let Some(k) = name.trim().strip_suffix('.').and_then(|k| k.parse::<u8>().ok()).filter(|k| (2..=8).contains(k)) else { return };
    if before == 0 || m.lanes.len() != before + 1 {
        return;
    }
    let main = &m.lanes[before - 1];
    let expected = if main.division == 0 { 2 } else { main.division + 1 };
    if k != expected {
        return;
    }
    let (player, changes) = (main.player, main.changes.clone());
    let own = m.lanes[before].player;
    let lane = &mut m.lanes[before];
    lane.player = player;
    lane.division = k;
    lane.changes = changes.into_iter().map(|c| InstrumentChange { id: p.allocate_id(), ..c }).collect();
    // Its own player, instruments and tracks go.
    let gone: Vec<Id> = p.instruments.iter().filter(|i| i.player == own).filter_map(|i| i.track).collect();
    p.instruments.retain(|i| i.player != own);
    p.players.retain(|pl| pl.id != own);
    p.tracks.retain(|t| !gone.contains(&t.id));
}
