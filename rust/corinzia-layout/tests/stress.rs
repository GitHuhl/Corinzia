//! The stress-test score: every kind of object Corinzia engraves, packed
//! into a few bars, laid out on pages and checked for collisions: any two
//! things drawn for different objects that overlap (a dynamic on a note, a
//! lyric on a chord symbol, a slur through an accidental…).
//!
//! The collisions found today are listed in [`KNOWN`]: the test fails when
//! any kind of collision grows, and says so when one shrinks, so the list
//! only ever gets shorter. Previews of the pages are written to
//! target/…/engraving/stress-page*.png.

use corinzia_layout::display::Item;
use corinzia_layout::font::{Font, Glyph};
use corinzia_layout::notation::score;
use corinzia_layout::{layout_pages, DisplayList, Options, PageSpec};
use corinzia_score::score::*;
use corinzia_score::Frac;
use std::collections::BTreeMap;

/// The score: a soprano with lyrics, a piano (two voices over a pedalled
/// left hand) and a percussion staff of every notehead shape, under tempo
/// and rehearsal marks, repeats and endings, navigation, a key change and a
/// change of meter.
pub fn stress_score() -> Score {
    let soprano = "d''8-.(\\f\\cr\\ly=Glo- e''-.\\ly=ri- fis''->\\ly=a g''--\\ly=in a''4)\\ff\\ly=ex- \\grace b''16 a''4\\fermata\\ly=cel- \
                   | \\tuplet 3/2 { b''8\\ly=sis a''\\ly=De- g''\\ly=o } fis''4\\trill\\ly=et e''8-1\\ly=in d''-2\\ly=ter- cis''4\\mordent\\ly=ra \
                   | <d'' fis'' a''>2\\arpeggio\\p\\decr b'4\\turn a'4\\! \
                   | a'16\\ff\\ly=pax b' cis''\\ly=ho- d'' e''\\ly=mi- fis'' g''\\ly=ni- a'' b''2\\breathe\\ly=bus \
                   | g''4\\upbow fis''\\downbow e''-^ d''-! \
                   | d''1\\fermata\\pp";
    let right = "<fis' a' d''>4-> <e' g' cis''> <d' fis' b'>2 | e''8 dis'' e'' fis'' g''4 gis'' | a''2 <a' cis'' e''>4. r8 \
                 | \\acciaccatura b''8 a''4 g''8 fis'' e''4 eis'' | fis''1 | <d'' fis'' a'' d'''>1";
    let inner = "a4 b cis' d' | cis'2 b | a1 | d'2 cis' | d'1 | a1";
    let left = "d,4\\mf fis, a, d | a,2 g, | fis,8 a, d fis a4 a, | b,4 cis d eis | d,1 | d,1";
    let drums = "f''8\\mp f'' d''4 a'8 a' e''4 | f''8 f'' d''4 a'8 a' e''4 | f''4 d'' a' e'' | f''8 f'' d''4 a'8 a' e''4 | f''2 d'' | e''1";
    let mut s = score(&[("treble", &[soprano]), ("treble", &[right, inner]), ("bass", &[left]), ("treble", &[drums])], (4, 4), 2);
    s.title = "Stress Test".into();
    for (p, (name, abbr)) in s.parts.iter_mut().zip([("Soprano", "S."), ("Piano", "Pno."), ("", ""), ("Percussion", "Perc.")]) {
        p.name = name.into();
        p.abbr = abbr.into();
    }
    s.parts[1].brace = true;
    // Every notehead shape: x, circled x, diamond, triangle.
    s.parts[3].head_shapes = vec![(3 + 7 * 5, 1), (2 + 7 * 5, 2), (1 + 7 * 5, 3), (5 + 7 * 4, 4)];
    s.tempo = vec![
        Tempo { id: 0, at: Frac::ZERO, bpm: 132.0, text: "Allegro".into(), ramp: false, hidden: false },
        Tempo { id: 0, at: Frac::int(4), bpm: 96.0, text: "Meno mosso".into(), ramp: false, hidden: false },
    ];
    s.marks = vec![Frac::int(1), Frac::int(4)];
    s.barlines = vec![
        Barline { at: Frac::int(1), kind: BarKind::RepeatStart },
        Barline { at: Frac::int(3), kind: BarKind::RepeatEnd },
        Barline { at: Frac::int(4), kind: BarKind::Double },
        Barline { at: Frac::int(5), kind: BarKind::RepeatBoth },
    ];
    s.endings = vec![Ending { from: Frac::int(2), to: Frac::int(3), numbers: vec![1] }, Ending { from: Frac::int(3), to: Frac::int(4), numbers: vec![2] }];
    s.navigation = vec![
        NavMark { id: 501, at: Frac::int(1), kind: Nav::Segno },
        NavMark { id: 502, at: Frac::int(3), kind: Nav::ToCoda },
        NavMark { id: 503, at: Frac::int(4), kind: Nav::DalSegno(NavTo::Coda) },
        NavMark { id: 504, at: Frac::int(5), kind: Nav::Coda },
    ];
    s.keys.push(Key { at: Frac::int(4), fifths: -1, minor: false });
    s.meter.push(Meter { at: Frac::int(4), num: 2, den: 2, pickup: false, beams: [0; 8], hidden: false, common: false });
    s.parts[0].texts = vec![Text { id: 601, at: Frac::ZERO, text: "dolce".into(), technique: false }, Text { id: 602, at: Frac::int(2), text: "molto espress.".into(), technique: false }];
    s.parts[1].texts = vec![Text { id: 603, at: Frac::int(1), text: "sim.".into(), technique: true }];
    s.parts[3].texts = vec![Text { id: 604, at: Frac::ZERO, text: "l.v.".into(), technique: true }];
    s.parts[1].chords = ["D", "A7/C♯", "Bm", "E7", "Asus4", "A", "D", "Gmaj7", "D/F♯", "Em7", "A7♭9", "D"]
        .iter()
        .enumerate()
        .map(|(i, t)| ChordSymbol { at: Frac::new(i as i64, 2), text: (*t).into(), id: 700 + i as u64, kind: Default::default() })
        .collect();
    s.parts[0].lines = vec![LineSpan { id: 801, from: Frac::int(3), to: Frac::int(4), kind: LineKind::Octave(1) }, LineSpan { id: 802, from: Frac::int(5), to: Frac::int(6), kind: LineKind::Trill }];
    s.parts[2].lines = vec![LineSpan { id: 803, from: Frac::ZERO, to: Frac::int(2), kind: LineKind::Pedal }, LineSpan { id: 804, from: Frac::int(2), to: Frac::int(3), kind: LineKind::Pedal }];
    s.parts[2].clefs = vec![ClefChange { at: Frac::new(9, 2), clef: "tenor".into() }];
    s
}

/// What was drawn, for the collision check.
#[derive(Clone, Debug)]
struct Drawn {
    kind: String,
    id: u64,
    bounds: [f32; 4],
    /// Points along a curve (slurs, ties): checked one by one, as a
    /// curve's box covers much it does not touch.
    points: Vec<(f32, f32)>,
    /// Lines and beams: they cross each other and staff furniture by design.
    stroke: bool,
}

fn glyph_names() -> BTreeMap<u32, &'static str> {
    Glyph::all().into_iter().map(|g| (g.codepoint(), g.name())).collect()
}

fn bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
    (f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1))
}

fn drawn(list: &DisplayList, font: &Font) -> Vec<Drawn> {
    let names = glyph_names();
    let mut out = Vec::new();
    for item in &list.items {
        let bounds = item.bounds(font);
        let (kind, points, stroke) = match item {
            Item::Glyph { glyph, .. } => (names.get(glyph).map_or_else(|| format!("glyph U+{glyph:04X}"), |n| n.to_string()), vec![], false),
            Item::Text { text, .. } => (format!("text \"{text}\""), vec![], false),
            Item::Line { from, to, id, .. } => {
                // Staff lines (and other furniture without an object) are not checked.
                if *id == 0 && (from.y - to.y).abs() < 1e-3 {
                    continue;
                }
                let kind = if (from.x - to.x).abs() < 1e-3 {
                    "vertical line"
                } else if (from.y - to.y).abs() < 1e-3 {
                    "horizontal line"
                } else {
                    "slanted line"
                };
                (kind.to_string(), vec![], true)
            }
            Item::Quad { .. } => ("beam".to_string(), vec![], true),
            Item::Crescent { from, c1, c2, to, d1, d2, .. } => {
                let p = |q: &corinzia_layout::display::Point| (q.x, q.y);
                // The ends meet notes by design: the middle 80% is checked.
                let points = (2..=18).flat_map(|k| {
                    let t = k as f32 / 20.0;
                    [bezier(p(from), p(c1), p(c2), p(to), t), bezier(p(from), p(d1), p(d2), p(to), t)]
                });
                ("curve".to_string(), points.collect(), false)
            }
        };
        out.push(Drawn { kind, id: item.id(), bounds, points, stroke });
    }
    out
}

/// Pairs of things drawn for different objects that overlap by more than
/// `tol` staff spaces each way, by kind (sorted names) with where.
fn collisions(list: &DisplayList, font: &Font, tol: f32) -> Vec<(String, String, [f32; 2])> {
    let d = drawn(list, font);
    let inside = |p: (f32, f32), r: [f32; 4]| p.0 > r[0] + tol && p.0 < r[2] - tol && p.1 > r[1] + tol && p.1 < r[3] - tol;
    let mut found = Vec::new();
    for (i, a) in d.iter().enumerate() {
        for b in &d[i + 1..] {
            if a.id != 0 && a.id == b.id {
                continue; // one object's own parts
            }
            if a.stroke && b.stroke {
                continue; // stems through beams, hairpins over barlines
            }
            // A notehead on its stem and its ledger lines (both drawn for
            // the note or chord, the head for its pitch).
            let head_on_stroke = |h: &Drawn, l: &Drawn| h.kind.starts_with("notehead") && l.stroke && l.id != 0 && l.kind != "slanted line" && l.kind != "beam";
            if head_on_stroke(a, b) || head_on_stroke(b, a) {
                continue;
            }
            let hit = match (a.points.is_empty(), b.points.is_empty()) {
                (false, false) => None, // curves crossing: ties under slurs
                (false, true) if !b.stroke => a.points.iter().find(|p| inside(**p, b.bounds)).copied(),
                (true, false) if !a.stroke => b.points.iter().find(|p| inside(**p, a.bounds)).copied(),
                (true, true) => {
                    let (r, s) = (a.bounds, b.bounds);
                    (r[0] < s[2] - tol && s[0] < r[2] - tol && r[1] < s[3] - tol && s[1] < r[3] - tol).then_some(((r[0].max(s[0]) + r[2].min(s[2])) / 2.0, (r[1].max(s[1]) + r[3].min(s[3])) / 2.0))
                }
                _ => None,
            }
            .is_some();
            if hit {
                let (x, y) = ((a.bounds[0] + a.bounds[2]) / 2.0, (a.bounds[1] + a.bounds[3]) / 2.0);
                let (k1, k2) = if a.kind <= b.kind { (a.kind.clone(), b.kind.clone()) } else { (b.kind.clone(), a.kind.clone()) };
                found.push((k1, k2, [x, y]));
            }
        }
    }
    found
}

/// The collisions of the stress-test score today, by kind: (one kind,
/// the other, how many). Shrinks as the engraver learns; never grows.
const KNOWN: &[(&str, &str, usize)] = &[
    ("accidentalNatural", "repeatDot", 1),
    ("accidentalNatural", "vertical line", 1),
    ("accidentalSharp", "horizontal line", 1),
    ("coda", "vertical line", 1),
    ("flag16thUp", "noteheadBlack", 1),
    ("flag8thUp", "noteheadBlack", 1),
];

fn preview(name: &str, list: &DisplayList) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("engraving");
    std::fs::create_dir_all(&dir).unwrap();
    let pm = corinzia_layout::raster::render(list, 12.0, 2.0);
    pm.save_png(dir.join(format!("{name}.png"))).unwrap();
}

#[test]
fn the_stress_test_score_collides_no_more_than_known() {
    let s = stress_score();
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let font = Font::bravura();
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut report = String::new();
    for (pi, p) in pages.iter().enumerate() {
        preview(&format!("stress-page{}", pi + 1), p);
        for (a, b, at) in collisions(p, font, 0.05) {
            report += &format!("page {} ({:.1}, {:.1}): {a} × {b}\n", pi + 1, at[0], at[1]);
            *counts.entry((a, b)).or_default() += 1;
        }
    }
    let known: BTreeMap<(String, String), usize> = KNOWN.iter().map(|(a, b, n)| ((a.to_string(), b.to_string()), *n)).collect();
    let mut worse = Vec::new();
    let mut better = Vec::new();
    for (k, n) in &counts {
        let was = known.get(k).copied().unwrap_or(0);
        if *n > was {
            worse.push(format!("{} × {}: {n} (known {was})", k.0, k.1));
        }
    }
    for (k, was) in &known {
        let n = counts.get(k).copied().unwrap_or(0);
        if n < *was {
            better.push(format!("{} × {}: {n} (known {was})", k.0, k.1));
        }
    }
    // The table as it stands, for KNOWN.
    let table: String = counts.iter().map(|((a, b), n)| format!("    ({a:?}, {b:?}, {n}),\n")).collect();
    println!("Collisions:\n{report}\nBy kind:\n{table}");
    if !better.is_empty() {
        println!("Fewer collisions than known (lower KNOWN):\n{}", better.join("\n"));
    }
    assert!(worse.is_empty(), "more collisions than known:\n{}\n\nall of them:\n{report}", worse.join("\n"));
}


// ---------------------------------------------------------------------
// Against LilyPond: tests/data/stress.ly is the same score as LilyPond
// writes it. LilyPond reports every object it draws (its grob class, the
// moment and column it belongs to, its box); what we draw is sorted into
// the same classes and both are placed by musical time, so each LilyPond
// object finds its counterpart and the difference is measured: where it
// stands from its column and from its staff, and how big it is.

/// An object, LilyPond's or ours: its class (LilyPond's grob name), system,
/// box (x0, y0, x1, y1; y up, staff spaces) and what it says.
#[derive(Clone, Debug)]
struct Obj {
    class: String,
    system: usize,
    bx: [f32; 4],
    text: String,
    /// LilyPond's: the moment (whole notes) and a grace note's.
    when: f64,
    grace: bool,
    col: f32,
}

struct Side {
    objs: Vec<Obj>,
    /// Staff centres by system, top to bottom (y up).
    staves: Vec<Vec<f32>>,
    /// Musical columns: (system, whole notes, x).
    columns: Vec<(usize, f64, f32)>,
    /// Bar ends: (system, whole notes, x).
    bars: Vec<(usize, f64, f32)>,
}

impl Side {
    /// The x of the musical column at `t` in `sys` (a bar's end where no note starts).
    fn x_at(&self, sys: usize, t: f64) -> Option<f32> {
        let near = |v: &[(usize, f64, f32)]| v.iter().find(|c| c.0 == sys && (c.1 - t).abs() < 1e-6).map(|c| c.2);
        near(&self.columns).or_else(|| near(&self.bars))
    }
    fn staff_of(&self, sys: usize, y: f32) -> usize {
        let st = &self.staves[sys];
        (0..st.len()).min_by(|&a, &b| (st[a] - y).abs().total_cmp(&(st[b] - y).abs())).unwrap_or(0)
    }
}

/// LilyPond's side; None without LilyPond.
fn lilypond_side(png: Option<&std::path::Path>) -> Option<Side> {
    let ly = include_str!("data/stress.ly");
    let dir = std::env::temp_dir().join(format!("corinzia-stress-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(dir.join("stress.ly"), ly).ok()?;
    let args: &[&str] = if png.is_some() { &["--png", "-dresolution=192", "stress.ly"] } else { &["-dbackend=null", "stress.ly"] };
    let out = std::process::Command::new("lilypond").current_dir(&dir).args(args).output().ok()?;
    if let Some(png) = png {
        let _ = std::fs::copy(dir.join("stress.png"), png);
    }
    std::fs::remove_dir_all(&dir).ok();
    let text = String::from_utf8_lossy(&out.stdout);
    let mut side = Side { objs: vec![], staves: vec![], columns: vec![], bars: vec![] };
    for l in text.lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let num = |i: usize| f[i].parse::<f32>().unwrap();
        match f[0] {
            "STAFF" => {
                let sys = f[1].parse::<usize>().unwrap() - 1;
                if side.staves.len() <= sys {
                    side.staves.resize(sys + 1, vec![]);
                }
                side.staves[sys].push((num(2) + num(3)) / 2.0);
            }
            "GROB" => {
                let when = f[3].parse::<f64>().unwrap() / f[4].parse::<f64>().unwrap();
                let text = f[11..].join(" ").replace('_', " ");
                side.objs.push(Obj { class: f[2].into(), system: f[1].parse::<usize>().unwrap() - 1, bx: [num(7), num(9), num(8), num(10)], text, when, grace: f[5] == "1", col: num(6) });
            }
            _ => {}
        }
    }
    if side.objs.is_empty() {
        eprintln!("LilyPond reported nothing:\n{}", String::from_utf8_lossy(&out.stderr));
        return None;
    }
    for st in &mut side.staves {
        st.sort_by(|a, b| b.total_cmp(a));
    }
    for o in &side.objs {
        if matches!(o.class.as_str(), "NoteHead" | "Rest") && !o.grace {
            side.columns.push((o.system, o.when, o.col));
        }
        if o.class == "BarLine" {
            side.bars.push((o.system, o.when, o.col));
        }
    }
    side.columns.sort_by(|a, b| a.partial_cmp(b).unwrap());
    side.columns.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    side.objs.retain(|o| !matches!(o.class.as_str(), "StaffSymbol" | "LedgerLineSpanner" | "VerticalAxisGroup"));
    Some(side)
}

/// What LilyPond calls the thing we drew (None: not compared).
fn class_of(item: &Item, name: &str, lines: &BTreeMap<u64, &'static str>) -> Option<&'static str> {
    Some(match item {
        Item::Glyph { id, .. } => match name {
            n if n.starts_with("notehead") => "NoteHead",
            "accidentalNatural" if *id == 0 => "KeyCancellation",
            n if n.starts_with("accidental") && *id == 0 => "KeySignature",
            n if n.starts_with("accidental") => "Accidental",
            n if n.starts_with("timeSig") => "TimeSignature",
            n if n.ends_with("Clef") || n.starts_with("cClef") || n.starts_with("gClef") || n.starts_with("fClef") => "Clef",
            n if n.starts_with("dynamic") => "DynamicText",
            n if n.starts_with("fingering") => "Fingering",
            n if n.starts_with("flag") => "Flag",
            "augmentationDot" => "Dots",
            n if n.starts_with("rest") => "Rest",
            "repeatDot" | "repeatDots" => "BarLine",
            "segno" => "SegnoMark",
            "coda" if lines.get(id) == Some(&"TextMark") => "TextMark",
            "coda" => "CodaMark",
            n if n.starts_with("tuplet") => "TupletNumber",
            n if n.starts_with("breathMark") || n.starts_with("caesura") => "BreathingSign",
            n if n.starts_with("ottava") => "OttavaBracket",
            n if n.starts_with("keyboardPedal") => "SustainPedal",
            n if n.starts_with("metNote") => "MetronomeMark",
            n if n.starts_with("csym") => "ChordName",
            n if n.starts_with("arpeggiato") || n.starts_with("wiggleArpeggiato") => "Arpeggio",
            n if n.starts_with("wiggleTrill") => "TrillSpanner",
            "ornamentTrill" if lines.get(id) == Some(&"TrillSpanner") => "TrillSpanner",
            n if n.starts_with("artic") || n.starts_with("fermata") || n.starts_with("ornament") || n.starts_with("strings") => "Script",
            n if n.starts_with("brace") => "SystemStartBrace",
            _ => return None,
        },
        Item::Text { text, id, .. } => {
            if let Some(c) = lines.get(id) {
                return Some(c);
            }
            match text.trim() {
                "-" => "LyricHyphen",
                "1." | "2." => "VoltaBracket",
                "A" | "B" if *id == 0 => "RehearsalMark",
                t if t.starts_with('(') || t.starts_with('=') || t == "Allegro" || t == "Meno mosso" => "MetronomeMark",
                "Soprano" | "Piano" | "Percussion" | "S." | "Pno." | "Perc." => "InstrumentName",
                "Stress Test" => return None,
                t if t.parse::<u32>().is_ok() => "BarNumber",
                _ => "TextScript",
            }
        }
        Item::Line { from, to, id, .. } => {
            if let Some(c) = lines.get(id) {
                return Some(c);
            }
            let vertical = (from.x - to.x).abs() < 1e-3;
            if !vertical && (from.y - to.y).abs() > 1e-3 {
                return Some("Hairpin");
            }
            if vertical && *id != 0 {
                "Stem"
            } else if vertical {
                "BarLine"
            } else {
                return None; // staff and ledger lines
            }
        }
        Item::Quad { .. } => "Beam",
        Item::Crescent { id, .. } => {
            if *id == 0 {
                "SystemStartBrace"
            } else {
                "Slur"
            }
        }
    })
}

/// Our side: each object's parts gathered into one box.
fn our_side(s: &Score, pages: &[DisplayList], font: &Font) -> Side {
    let names = glyph_names();
    // Ids drawn for objects whose class the score says.
    let mut by_id: BTreeMap<u64, &'static str> = BTreeMap::new();
    for p in &s.parts {
        for l in &p.lines {
            by_id.insert(l.id, match l.kind {
                LineKind::Octave(_) => "OttavaBracket",
                LineKind::Trill => "TrillSpanner",
                LineKind::Pedal => "SustainPedal",
                _ => "TextSpanner",
            });
        }
        for c in &p.chords {
            by_id.insert(c.id, "ChordName");
        }
        for t in &p.texts {
            by_id.insert(t.id, "TextScript");
        }
    }
    for n in &s.navigation {
        by_id.insert(n.id, match n.kind {
            Nav::Segno => "SegnoMark",
            Nav::Coda => "CodaMark",
            _ => "TextMark",
        });
    }
    let mut side = Side { objs: vec![], staves: vec![], columns: vec![], bars: vec![] };
    let mut base = 0;
    for p in pages {
        let systems = p.staves.iter().map(|st| st.system as usize + 1).max().unwrap_or(0);
        side.staves.resize(base + systems, vec![]);
        for st in &p.staves {
            side.staves[base + st.system as usize].push(-(st.top + st.height() / 2.0));
        }
        for c in &p.columns {
            side.columns.push((base + c.system as usize, c.quarter / 4.0, c.x));
        }
        for c in &p.barlines {
            side.bars.push((base + c.system as usize, c.quarter / 4.0, c.x));
        }
        // A system is the staves' span; things above the first staff belong to the system below.
        let tops: Vec<(f32, usize)> = {
            let mut t: Vec<(f32, usize)> = p.staves.iter().map(|st| (st.top, st.system as usize)).collect();
            t.sort_by(|a, b| a.0.total_cmp(&b.0));
            t
        };
        let system_at = |y: f32| -> usize {
            // The system whose staves are nearest.
            let mut best = (f32::MAX, 0);
            for st in &p.staves {
                let d = if y < st.top { st.top - y } else if y > st.top + st.height() { y - st.top - st.height() } else { 0.0 };
                if d < best.0 {
                    best = (d, st.system as usize);
                }
            }
            let _ = &tops;
            best.1
        };
        // Gather: same class and id (non-zero) are one object; id 0 parts
        // that touch are one object.
        let mut groups: Vec<Obj> = Vec::new();
        let mut keyed: BTreeMap<(String, u64, usize), usize> = BTreeMap::new();
        for item in &p.items {
            let name = match item {
                Item::Glyph { glyph, .. } => names.get(glyph).copied().unwrap_or(""),
                _ => "",
            };
            let Some(class) = class_of(item, name, &by_id) else { continue };
            let b = item.bounds(font);
            let bx = [b[0], -b[3], b[2], -b[1]];
            let sys = base + system_at((b[1] + b[3]) / 2.0);
            let text = match item {
                Item::Text { text, .. } => text.clone(),
                _ => String::new(),
            };
            let id = item.id();
            // Stems, beams, noteheads, lyrics: one per item.
            let single = matches!(class, "NoteHead" | "Stem" | "Beam" | "Slur" | "LyricText" | "LyricHyphen" | "Accidental" | "Flag" | "Script" | "Fingering");
            let staff = side.staff_of_y(sys, (bx[1] + bx[3]) / 2.0);
            if !single && id != 0 {
                if let Some(&g) = keyed.get(&(class.to_string(), id, staff)) {
                    let o: &mut Obj = &mut groups[g];
                    o.bx = union(o.bx, bx);
                    o.text += &text;
                    continue;
                }
                keyed.insert((class.to_string(), id, staff), groups.len());
            } else if !single {
                // Touching id-0 parts of a class: one object.
                if let Some(o) = groups.iter_mut().rev().take(12).find(|o| o.class == class && o.system == sys && touches(o.bx, bx, 0.6)) {
                    o.bx = union(o.bx, bx);
                    o.text += &text;
                    continue;
                }
            }
            groups.push(Obj { class: class.into(), system: sys, bx, text, when: 0.0, grace: false, col: 0.0 });
        }
        side.objs.extend(groups);
        base += systems;
    }
    // Lyrics: the syllables (texts with a lyric's id are not known by id; by text).
    let syllables: Vec<String> = s.parts.iter().flat_map(|p| p.voices.iter()).flat_map(|v| v.events.iter()).flat_map(|e| e.lyrics.iter()).map(|l| l.text.trim_end_matches(['-', '_']).to_string()).collect();
    for o in &mut side.objs {
        if o.class == "TextScript" && syllables.contains(&o.text) {
            o.class = "LyricText".into();
        }
    }
    side
}

impl Side {
    fn staff_of_y(&self, sys: usize, y: f32) -> usize {
        if self.staves.get(sys).is_none_or(|s| s.is_empty()) {
            return 0;
        }
        self.staff_of(sys, y)
    }
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn touches(a: [f32; 4], b: [f32; 4], gap: f32) -> bool {
    a[0] - gap <= b[2] && b[0] - gap <= a[2] && a[1] - gap <= b[3] && b[1] - gap <= a[3]
}

/// One LilyPond object and ours: (class, what, staff, LilyPond box and
/// ours relative to the column and staff centre).
struct Pair {
    class: String,
    what: String,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
}

/// A fraction of a bar as "3/8".
fn frac(t: f64) -> String {
    let f = Frac::new(((t - t.floor()) * 64.0).round() as i64, 64);
    format!("{}/{}", f.num, f.den)
}

fn describe(o: &Obj) -> String {
    let t = if o.text.is_empty() { String::new() } else { format!(" \"{}\"", o.text) };
    let bar = (o.when + 1e-9).floor() as i64 + 1;
    format!("bar {bar} +{}{}{t}", frac(o.when), if o.grace { " (grace)" } else { "" })
}

/// Matches LilyPond's objects with ours: (pairs, LilyPond's we lack, ours LilyPond lacks).
fn match_sides(ly: &Side, us: &Side) -> (Vec<Pair>, Vec<String>, Vec<String>) {
    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    let rel = |side: &Side, o: &Obj, staff: usize, col: f32| -> [f32; 4] {
        let c = side.staves[o.system].get(staff).copied().unwrap_or(0.0);
        [o.bx[0] - col, o.bx[1] - c, o.bx[2] - col, o.bx[3] - c]
    };
    for (i, l) in ly.objs.iter().enumerate() {
        let staff = ly.staff_of(l.system, (l.bx[1] + l.bx[3]) / 2.0);
        let (Some(lc), Some(oc)) = (ly.x_at(l.system, l.when), us.x_at(l.system, l.when)) else { continue };
        let lr = rel(ly, l, staff, lc);
        for (j, o) in us.objs.iter().enumerate() {
            if o.class != l.class || o.system != l.system {
                continue;
            }
            let or = rel(us, o, staff, oc);
            let cost = ((lr[0] + lr[2]) - (or[0] + or[2])).abs() / 2.0 + ((lr[1] + lr[3]) - (or[1] + or[3])).abs() / 2.0;
            let text_ok = l.text.is_empty() || o.text.is_empty() || l.text.contains(o.text.trim()) || o.text.contains(l.text.trim());
            if cost < 8.0 && text_ok {
                cands.push((cost, i, j));
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut lu, mut ou) = (vec![false; ly.objs.len()], vec![false; us.objs.len()]);
    let mut pairs = Vec::new();
    for (_, i, j) in cands {
        if lu[i] || ou[j] {
            continue;
        }
        lu[i] = true;
        ou[j] = true;
        let (l, o) = (&ly.objs[i], &us.objs[j]);
        let staff = ly.staff_of(l.system, (l.bx[1] + l.bx[3]) / 2.0);
        let (lc, oc) = (ly.x_at(l.system, l.when).unwrap(), us.x_at(l.system, l.when).unwrap());
        let (lr, or) = (rel(ly, l, staff, lc), rel(us, o, staff, oc));
        pairs.push(Pair {
            class: l.class.clone(),
            what: format!("staff {} {}", staff + 1, describe(l)),
            dx: or[0] - lr[0],
            dy: (or[1] + or[3]) / 2.0 - (lr[1] + lr[3]) / 2.0,
            dw: (or[2] - or[0]) - (lr[2] - lr[0]),
            dh: (or[3] - or[1]) - (lr[3] - lr[1]),
        });
    }
    let missing = ly.objs.iter().zip(&lu).filter(|(_, u)| !**u).map(|(l, _)| format!("{} system {} {}", l.class, l.system + 1, describe(l))).collect();
    let extra = us
        .objs
        .iter()
        .zip(&ou)
        .filter(|(_, u)| !**u)
        .map(|(o, _)| format!("{} system {} at x {:.1} y {:.1}{}", o.class, o.system + 1, o.bx[0], o.bx[1], if o.text.is_empty() { String::new() } else { format!(" \"{}\"", o.text) }))
        .collect();
    (pairs, missing, extra)
}

#[test]
fn the_stress_test_score_against_lilypond() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("engraving");
    std::fs::create_dir_all(&dir).unwrap();
    let Some(ly) = lilypond_side(Some(&dir.join("stress-lilypond.png"))) else {
        eprintln!("lilypond not found: skipped");
        return;
    };
    let s = stress_score();
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let us = our_side(&s, &pages, Font::bravura());
    let (pairs, missing, extra) = match_sides(&ly, &us);
    let mut r = String::new();
    // Spacing: each musical column from the system's first.
    r += "Columns (x from the system's first note; ours, LilyPond, difference):\n";
    for sys in 0..ly.staves.len() {
        let lcols: Vec<_> = ly.columns.iter().filter(|c| c.0 == sys).collect();
        let (Some(l0), Some(o0)) = (lcols.first().map(|c| c.2), us.columns.iter().find(|c| c.0 == sys).map(|c| c.2)) else { continue };
        for c in &lcols {
            if let Some(ox) = us.x_at(sys, c.1) {
                let (l, o) = (c.2 - l0, ox - o0);
                r += &format!("  system {} bar {} +{:<6} {o:7.2} {l:7.2} {:+6.2}\n", sys + 1, c.1.floor() as i64 + 1, frac(c.1), o - l);
            }
        }
    }
    r += "\nStaves (centre below the first; ours, LilyPond):\n";
    for sys in 0..ly.staves.len().min(us.staves.len()) {
        for k in 1..ly.staves[sys].len().min(us.staves[sys].len()) {
            r += &format!("  system {} staff {}: {:6.2} {:6.2}\n", sys + 1, k + 1, us.staves[sys][0] - us.staves[sys][k], ly.staves[sys][0] - ly.staves[sys][k]);
        }
    }
    // By class: how far ours stands from LilyPond's.
    let mut classes: BTreeMap<&str, Vec<&Pair>> = BTreeMap::new();
    for p in &pairs {
        classes.entry(p.class.as_str()).or_default().push(p);
    }
    r += "\nBy class (matched; mean |dx| |dy| |dw| |dh|; worst):\n";
    for (c, ps) in &classes {
        let n = ps.len() as f32;
        let m = |f: fn(&Pair) -> f32| ps.iter().map(|p| f(p).abs()).sum::<f32>() / n;
        let worst = ps.iter().max_by(|a, b| (a.dx.abs() + a.dy.abs()).total_cmp(&(b.dx.abs() + b.dy.abs()))).unwrap();
        r += &format!("  {c:<16} {:>3}  {:5.2} {:5.2} {:5.2} {:5.2}   worst {} (dx {:+.2} dy {:+.2})\n", ps.len(), m(|p| p.dx), m(|p| p.dy), m(|p| p.dw), m(|p| p.dh), worst.what, worst.dx, worst.dy);
    }
    r += "\nEvery pair off by more than half a space:\n";
    let mut off: Vec<&Pair> = pairs.iter().filter(|p| p.dx.abs() > 0.5 || p.dy.abs() > 0.5).collect();
    off.sort_by(|a, b| (b.dx.abs() + b.dy.abs()).total_cmp(&(a.dx.abs() + a.dy.abs())));
    for p in off {
        r += &format!("  {:<16} {:<40} dx {:+6.2} dy {:+6.2} dw {:+5.2} dh {:+5.2}\n", p.class, p.what, p.dx, p.dy, p.dw, p.dh);
    }
    r += &format!("\nLilyPond draws, we do not ({}):\n", missing.len());
    for m in &missing {
        r += &format!("  {m}\n");
    }
    r += &format!("\nWe draw, LilyPond does not ({}):\n", extra.len());
    for e in &extra {
        r += &format!("  {e}\n");
    }
    std::fs::write(dir.join("stress-vs-lilypond.txt"), &r).unwrap();
    println!("{r}");
}
