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

mod common;

/// The stress-test score against LilyPond's engraving of it. The report
/// (target/tmp/engraving/stress-vs-lilypond.txt) is the engraver's to-do
/// list; skipped without LilyPond.
#[test]
fn the_stress_test_score_against_lilypond() {
    let Some(c) = common::compare("stress", &stress_score(), &PageSpec::default()) else {
        eprintln!("lilypond not found: skipped");
        return;
    };
    println!("{}", c.report);
    assert!(c.complaints.is_empty(), "LilyPond could not read the export:\n{}", c.complaints.join("\n"));
    common::hold("stress", &c);
}
