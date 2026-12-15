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
use corinzia_layout::{layout_pages, DisplayList, Options, PageSpec};
use std::collections::BTreeMap;

/// What was drawn, for the collision check.
#[derive(Clone, Debug)]
struct Drawn {
    kind: String,
    id: u64,
    /// Its skylines from its outline (LilyPond's), to tell ink touching
    /// from boxes overlapping.
    sky: corinzia_layout::shape::SkyPair,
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
        out.push(Drawn { kind, id: item.id(), sky: corinzia_layout::shape::item_pair(item, font), bounds, points, stroke });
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
                    // Boxes overlapping, and the ink too: neither clears the
                    // other without moving (by its outline's skylines).
                    let ink = a.sky.down.distance(&b.sky.up, 0.0) > tol as f64 && b.sky.down.distance(&a.sky.up, 0.0) > tol as f64;
                    (ink && r[0] < s[2] - tol && s[0] < r[2] - tol && r[1] < s[3] - tol && s[1] < r[3] - tol).then_some(((r[0].max(s[0]) + r[2].min(s[2])) / 2.0, (r[1].max(s[1]) + r[3].min(s[3])) / 2.0))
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
const KNOWN: &[(&str, &str, usize)] = &[];

fn preview(name: &str, list: &DisplayList) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("engraving");
    std::fs::create_dir_all(&dir).unwrap();
    let pm = corinzia_layout::raster::render(list, 12.0, 2.0);
    pm.save_png(dir.join(format!("{name}.png"))).unwrap();
}

#[test]
fn the_stress_test_score_collides_no_more_than_known() {
    let s = common::scores::stress_score();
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
    let Some(c) = common::compare("stress", &common::scores::stress_score(), &PageSpec::default()) else {
        eprintln!("lilypond not found: skipped");
        return;
    };
    println!("{}", c.report);
    assert!(c.complaints.is_empty(), "LilyPond could not read the export:\n{}", c.complaints.join("\n"));
    common::hold("stress", &c);
}

/// Notes against every kind of barline: heads, accidentals and chords at
/// the end of a bar before "||", "|.", ":|" or ":|.|:" and at the start of
/// one after them or "|:" keep over half a space from the lines and dots,
/// on one staff and across a grand staff and a percussion staff.
#[test]
fn notes_keep_clear_of_special_barlines() {
    use corinzia_layout::notation::score;
    use corinzia_score::score::{BarKind, Barline};
    use corinzia_score::Frac;
    // Every kind of barline, with notes, chords, accidentals and x-heads on
    // both sides of it (beat 1 after, the last beat before).
    let mut s = score(
        &[
            ("treble", &["c''4 d'' e'' fis'' | gis''2 <cis'' eis''>2 | <bes' d'' f''>2 ais'2 | b'1 | cis''4 d'' e'' <fis'' a''> | bes'2 b'4 cis'' | dis''1 | eis''2 f''4 gis'' | aes'1"]),
            ("bass", &["c2 g,2 | a,1 | <cis e>2 d2 | g,1 | fis,4 g, a, b, | c2 d4 e | f1 | g2 a4 b | c1"]),
            ("treble", &["f''4 f'' f'' f'' | f''1 | f''2 f''2 | f''1 | f''4 f'' f'' f'' | f''2 f''4 f'' | f''1 | f''2 f''4 f'' | f''1"]),
        ],
        (4, 4),
        0,
    );
    s.parts[2].head_shapes = vec![(3 + 7 * 5, 1)];
    s.barlines = vec![
        Barline { at: Frac::int(1), kind: BarKind::RepeatStart },
        Barline { at: Frac::int(2), kind: BarKind::RepeatBoth },
        Barline { at: Frac::int(3), kind: BarKind::RepeatEnd },
        Barline { at: Frac::int(4), kind: BarKind::RepeatStart },
        Barline { at: Frac::int(5), kind: BarKind::Double },
        Barline { at: Frac::int(6), kind: BarKind::Final },
        Barline { at: Frac::int(7), kind: BarKind::RepeatEnd },
        Barline { at: Frac::int(8), kind: BarKind::RepeatBoth },
    ];
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let font = Font::bravura();
    preview("special-barlines", &pages[0]);
    // The least room between a barline (its lines and dots) and the music
    // beside it (things at the same height): LilyPond keeps over half a
    // space, the barline's whole drawn width counted.
    let d = drawn(&pages[0], font);
    let bars: Vec<&Drawn> = d.iter().filter(|x| x.kind == "repeatDot" || (x.kind == "vertical line" && x.id == 0)).collect();
    let music: Vec<&Drawn> = d.iter().filter(|x| x.kind.starts_with("notehead") || x.kind.starts_with("accidental")).collect();
    let mut least = (f32::MAX, String::new());
    for a in &bars {
        for m in &music {
            if a.bounds[1] < m.bounds[3] && m.bounds[1] < a.bounds[3] {
                let gap = if m.bounds[0] >= a.bounds[2] { m.bounds[0] - a.bounds[2] } else { a.bounds[0] - m.bounds[2] };
                if gap < least.0 {
                    least = (gap, format!("{} at ({:.1}, {:.1}) and {}", a.kind, a.bounds[0], a.bounds[1], m.kind));
                }
            }
        }
    }
    // And spaced as LilyPond spaces it.
    if let Some(c) = common::compare("special-barlines", &s, &PageSpec::default()) {
        println!("{}", c.report);
        assert!(c.complaints.is_empty(), "LilyPond could not read the export:\n{}", c.complaints.join("\n"));
        common::hold("special-barlines", &c);
    }
    eprintln!("least room beside a barline: {:.2} ({})", least.0, least.1);
    assert!(least.0 >= 0.55, "music {:.2} spaces from a barline: {}", least.0, least.1);
}

/// Panorama names its staves as page 1 does: each name in the same place
/// relative to its staff's start (centred in the first system's indent).
#[test]
fn panorama_names_sit_as_on_the_first_page() {
    let s = common::scores::stress_score();
    let spec = PageSpec::default();
    let opt = Options { indent: corinzia_layout::first_system_indent(&spec), ..Options::default() };
    let line = corinzia_layout::layout_line(&s, &opt);
    let page = &layout_pages(&s, &Options::default(), &spec)[0];
    let names = |l: &DisplayList| -> Vec<(String, f32, u8)> {
        let left = l.staves.iter().filter(|g| g.system == 0).map(|g| g.left).fold(f32::INFINITY, f32::min);
        l.items
            .iter()
            .filter_map(|i| match i {
                Item::Text { text, at, anchor, .. } if s.parts.iter().any(|p| &p.name == text) && at.x < left => Some((text.clone(), at.x - left, *anchor)),
                _ => None,
            })
            .collect()
    };
    let (a, b) = (names(&line), names(page));
    assert!(!a.is_empty());
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (x, y) in a.iter().zip(&b) {
        assert_eq!((&x.0, x.2), (&y.0, y.2));
        assert!((x.1 - y.1).abs() < 1e-3, "{a:?} vs {b:?}");
    }
}
