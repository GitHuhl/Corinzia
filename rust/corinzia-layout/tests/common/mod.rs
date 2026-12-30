//! Our engraving measured against LilyPond's, object by object.
//!
//! The score is exported to LilyPond (`corinzia_export::lilypond`) with
//! every object carrying the id our engraver gives the same object, and
//! with its systems breaking where ours do. LilyPond reports each object it
//! draws (its class, the moment and column it belongs to, its box, its
//! ids); what we draw is sorted into the same classes. Each LilyPond object
//! is paired with ours (by id, else by where it stands from its column and
//! staff) and the difference measured: where it stands, how big it is, and
//! what either side draws that the other does not.

#![allow(dead_code)]

pub mod scores;

use corinzia_export::lilypond;
use corinzia_layout::display::Item;
use corinzia_layout::font::{Font, Glyph, MusicFont};
use corinzia_layout::{layout_pages, DisplayList, Options, PageSpec};
use corinzia_score::score::*;
use corinzia_score::Frac;
use std::collections::BTreeMap;

/// An object, LilyPond's or ours: its class (LilyPond's grob name), system,
/// box (x0, y0, x1, y1; y up, staff spaces), id and what it says.
#[derive(Clone, Debug)]
pub struct Obj {
    pub class: String,
    pub system: usize,
    pub bx: [f32; 4],
    pub id: u64,
    pub text: String,
    /// LilyPond's: the moment (whole notes), a grace note's, its column's x.
    pub when: f64,
    pub grace: bool,
    pub col: f32,
    /// LilyPond's: where its reference point (origin) stands in its box,
    /// as fractions of the width and height from the left and bottom.
    pub refpoint: Option<[f32; 2]>,
}

pub struct Side {
    pub objs: Vec<Obj>,
    /// Staff centres by system, top to bottom (y up).
    pub staves: Vec<Vec<f32>>,
    /// Where each system's staves start (x).
    pub starts: Vec<f32>,
    /// Musical columns: (system, whole notes, x).
    pub columns: Vec<(usize, f64, f32)>,
    /// Bar ends: (system, whole notes, x).
    pub bars: Vec<(usize, f64, f32)>,
}

impl Side {
    /// The x of the musical column at `t` in `sys` (a bar's end where no note starts).
    /// Between columns, in proportion to the time.
    pub fn x_at(&self, sys: usize, t: f64) -> Option<f32> {
        let near = |v: &[(usize, f64, f32)]| v.iter().find(|c| c.0 == sys && (c.1 - t).abs() < 1e-6).map(|c| c.2);
        if let Some(x) = near(&self.columns).or_else(|| near(&self.bars)) {
            return Some(x);
        }
        let all = self.columns.iter().chain(&self.bars).filter(|c| c.0 == sys);
        let before = all.clone().filter(|c| c.1 < t).max_by(|a, b| a.1.total_cmp(&b.1))?;
        let after = all.filter(|c| c.1 > t).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(before.2 + (after.2 - before.2) * ((t - before.1) / (after.1 - before.1)) as f32)
    }
    pub fn staff_of(&self, sys: usize, y: f32) -> usize {
        let Some(st) = self.staves.get(sys) else { return 0 };
        (0..st.len()).min_by(|&a, &b| (st[a] - y).abs().total_cmp(&(st[b] - y).abs())).unwrap_or(0)
    }
}

/// The staff space in millimetres of a page.
pub fn space_mm(page: &PageSpec) -> f32 {
    if page.space_pt > 0.0 {
        page.space_pt * 25.4 / 72.27
    } else {
        210.0 / page.width
    }
}

/// Where our systems start (whole notes).
pub fn system_starts(pages: &[DisplayList]) -> Vec<Frac> {
    let mut starts = vec![Frac::ZERO];
    for p in pages {
        let systems = p.staves.iter().map(|st| st.system + 1).max().unwrap_or(0);
        for sys in 0..systems {
            if let Some(end) = p.barlines.iter().filter(|b| b.system == sys).map(|b| b.quarter).reduce(f64::max) {
                starts.push(Frac::new((end * 64.0).round() as i64, 256));
            }
        }
    }
    starts.pop();
    starts
}

/// Runs LilyPond on `ly` in a scratch folder: its stdout and its errors and
/// warnings, and with `png` a picture of the first page there. None
/// without LilyPond.
pub fn run(ly: &str, png: Option<&std::path::Path>) -> Option<(String, Vec<String>)> {
    static RUN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("corinzia-ly-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(dir.join("t.ly"), ly).ok()?;
    let args: &[&str] = if png.is_some() { &["--png", "-dresolution=192", "-o", "t", "t.ly"] } else { &["-dbackend=svg", "-o", "t", "t.ly"] };
    let mut cmd = std::process::Command::new("lilypond");
    cmd.current_dir(&dir).args(args);
    // LilyPond's text fonts, pinned (the flake sets this in the dev shell
    // and the build alike): its words then measure the same everywhere.
    if let Some(conf) = std::env::var_os("CORINZIA_LILYPOND_FONTCONFIG") {
        // The font cache's folder made before LilyPond runs: tests run
        // side by side, and a LilyPond finding it missing while another
        // makes it reports no writable cache (in the Nix build's sandbox).
        let cache = std::env::temp_dir().join("corinzia-lilypond-cache");
        let _ = std::fs::create_dir_all(cache.join("fontconfig"));
        cmd.env("FONTCONFIG_FILE", conf).env("XDG_CACHE_HOME", cache);
    }
    let out = cmd.output().ok()?;
    if let Some(png) = png {
        let first = if dir.join("t.png").exists() { dir.join("t.png") } else { dir.join("t-page1.png") };
        let _ = std::fs::copy(first, png);
    }
    std::fs::remove_dir_all(&dir).ok();
    let err = String::from_utf8_lossy(&out.stderr);
    // Complaints about the file (not about the output formats, nor a page
    // squeezed to hold the systems we asked for).
    let complaints = err
        .lines()
        .filter(|l| (l.contains("error") || l.contains("warning")) && !l.contains("Fontconfig") && !l.contains("unsupported formats") && !l.contains("ignoring option") && !l.contains("compressing over-full page") && !l.contains("has been compressed"))
        .map(str::to_string)
        .collect();
    Some((String::from_utf8_lossy(&out.stdout).into_owned(), complaints))
}

/// LilyPond's side from its report.
pub fn lilypond_side(text: &str) -> Side {
    let mut side = Side { objs: vec![], staves: vec![], starts: vec![], columns: vec![], bars: vec![] };
    for l in text.lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let num = |i: usize| f[i].parse::<f32>().unwrap_or(0.0);
        match f[0] {
            "STAFF" if f.len() >= 4 => {
                let sys = f[1].parse::<usize>().unwrap() - 1;
                if side.staves.len() <= sys {
                    side.staves.resize(sys + 1, vec![]);
                }
                side.staves[sys].push((num(2) + num(3)) / 2.0);
            }
            "GROB" if f.len() >= 13 => {
                let when = f[3].parse::<f64>().unwrap() / f[4].parse::<f64>().unwrap();
                let class = f[2].to_string();
                let (pid, eid): (u64, u64) = (f[11].parse().unwrap_or(0), f[12].parse().unwrap_or(0));
                let id = if matches!(class.as_str(), "NoteHead" | "Accidental" | "Tie") && pid != 0 { pid } else { eid };
                let text = f[13..].join(" ").replace('_', " ");
                side.objs.push(Obj { class, system: f[1].parse::<usize>().unwrap() - 1, bx: [num(7), num(9), num(8), num(10)], id, text, when, grace: f[5] == "1", col: num(6), refpoint: None });
            }
            // Only for glyphs and words, whose sizes are the font's: a
            // line's or a curve's origin says nothing about its shape.
            "REF" if f.len() >= 3 => {
                if let Some(o) = side.objs.last_mut().filter(|o| GLYPHS.contains(&o.class.as_str())) {
                    let frac = |v: f32, a: f32, b: f32| if b - a > 1e-3 { ((v - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
                    o.refpoint = Some([frac(num(1), o.bx[0], o.bx[2]), frac(num(2), o.bx[1], o.bx[3])]);
                }
            }
            _ => {}
        }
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
    // Bar rests are rests (their column is the bar's, not a note's).
    for o in &mut side.objs {
        if o.class == "MultiMeasureRest" {
            o.class = "Rest".into();
        }
    }
    // Not compared: the staves themselves, ledger lines (LilyPond draws a
    // staff's as one object), span bars (ours are the barlines'), and the
    // spacer voices' empty chords.
    for o in side.objs.iter().filter(|o| o.class == "StaffSymbol") {
        if side.starts.len() <= o.system {
            side.starts.resize(o.system + 1, f32::MAX);
        }
        side.starts[o.system] = side.starts[o.system].min(o.bx[0]);
    }
    side.objs.retain(|o| !matches!(o.class.as_str(), "StaffSymbol" | "LedgerLineSpanner" | "VerticalAxisGroup" | "SpanBar"));
    // A clef's 8 is part of ours.
    let (modifiers, mut objs): (Vec<Obj>, Vec<Obj>) = std::mem::take(&mut side.objs).into_iter().partition(|o| o.class == "ClefModifier");
    for m in modifiers {
        match objs.iter_mut().find(|o| o.class == "Clef" && o.system == m.system && touches(o.bx, m.bx, 0.5)) {
            Some(c) => c.bx = union(c.bx, m.bx),
            None => objs.push(m),
        }
    }
    side.objs = objs;
    side
}

fn glyph_names() -> BTreeMap<u32, &'static str> {
    Glyph::all().into_iter().map(|g| (g.codepoint(), g.name())).collect()
}

/// What LilyPond calls the thing we drew (None: not compared).
fn class_of(item: &Item, name: &str, by_id: &BTreeMap<u64, &'static str>) -> Option<&'static str> {
    let id = item.id();
    // Ties are known by their heads' ids, which other things carry too.
    let marked = by_id.get(&id).copied().filter(|&c| c != "Tie");
    if ids::as_lyric(id).is_some() {
        return Some(if matches!(item, Item::Line { .. }) { "LyricHyphen" } else { "LyricText" });
    }
    if ids::as_dynamic(id).is_some() {
        return Some("DynamicText");
    }
    if ids::as_hairpin(id).is_some() {
        return Some(if matches!(item, Item::Text { .. }) { "DynamicTextSpanner" } else { "Hairpin" });
    }
    if ids::as_meter(id).is_some() {
        return Some("TimeSignature");
    }
    if ids::as_tempo(id).is_some() {
        return Some("MetronomeMark");
    }
    Some(match item {
        Item::Glyph { .. } => match name {
            n if n.starts_with("notehead") => "NoteHead",
            "accidentalNatural" if id == 0 => "KeyCancellation",
            n if n.starts_with("accidental") && id == 0 => "KeySignature",
            n if n.starts_with("accidental") => "Accidental",
            n if n.starts_with("timeSig") => "TimeSignature",
            n if n.ends_with("Clef") || n.starts_with("cClef") || n.starts_with("gClef") || n.starts_with("fClef") || n.starts_with("unpitchedPercussionClef") => "Clef",
            n if n.starts_with("dynamic") => "DynamicText",
            n if n.starts_with("fingering") => "Fingering",
            n if n.starts_with("flag") => "Flag",
            "augmentationDot" => "Dots",
            n if n.starts_with("rest") => "Rest",
            "repeatDot" | "repeatDots" => "BarLine",
            _ if marked.is_some() => return marked,
            "segno" => "SegnoMark",
            "coda" => "CodaMark",
            n if n.starts_with("tuplet") => "TupletNumber",
            n if n.starts_with("tremolo") || n.starts_with("buzzRoll") => "StemTremolo",
            n if n.starts_with("breathMark") || n.starts_with("caesura") => "BreathingSign",
            n if n.starts_with("metNote") => "MetronomeMark",
            n if n.starts_with("csym") => "ChordName",
            n if n.starts_with("arpeggiato") || n.starts_with("wiggleArpeggiato") => "Arpeggio",
            n if n.starts_with("artic") || n.starts_with("fermata") || n.starts_with("ornament") || n.starts_with("strings") => "Script",
            n if n.starts_with("brace") => "SystemStartBrace",
            n if n.starts_with("bracket") => "SystemStartBracket",
            _ => return None,
        },
        Item::Text { text, .. } => {
            if let Some(c) = marked {
                return Some(c);
            }
            match text.trim() {
                "-" => "LyricHyphen",
                t if t.ends_with('.') && t.trim_end_matches(['.', ',', ' ']).chars().all(|c| c.is_ascii_digit() || c == ',' || c == ' ') && !t.is_empty() => "VoltaBracket",
                t if t.len() <= 2 && t.chars().all(|c| c.is_ascii_uppercase()) => "RehearsalMark",
                t if t.starts_with('(') || t.starts_with('=') => "MetronomeMark",
                t if t.parse::<u32>().is_ok() => "BarNumber",
                _ => return None,
            }
        }
        Item::Line { from, to, .. } => {
            if let Some(c) = marked {
                return Some(c);
            }
            let vertical = (from.x - to.x).abs() < 1e-3;
            if vertical && id != 0 {
                "Stem"
            } else if vertical {
                "BarLine"
            } else if id == 0 && (from.y - to.y).abs() < 1e-3 {
                "Loose" // staff lines, or a bracket's or a box's: sorted out by place
            } else {
                return None; // ledger lines, grace slashes
            }
        }
        Item::Quad { .. } if by_id.get(&(id | 1 << 63)) == Some(&"StemTremolo") => "StemTremolo",
        Item::Quad { .. } => "Beam",
        Item::Crescent { .. } => {
            if id == 0 {
                "SystemStartBrace"
            } else if by_id.get(&id) == Some(&"Tie") {
                "Tie"
            } else {
                "Slur"
            }
        }
    })
}

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn touches(a: [f32; 4], b: [f32; 4], gap: f32) -> bool {
    a[0] - gap <= b[2] && b[0] - gap <= a[2] && a[1] - gap <= b[3] && b[1] - gap <= a[3]
}

/// Our side: each object's parts gathered into one box.
pub fn our_side(s: &Score, pages: &[DisplayList], font: &Font) -> Side {
    let names = glyph_names();
    // Ids drawn for objects whose class the score says.
    let mut by_id: BTreeMap<u64, &'static str> = BTreeMap::new();
    for p in &s.parts {
        for l in &p.lines {
            by_id.insert(
                l.id,
                match l.kind {
                    LineKind::Octave(_) => "OttavaBracket",
                    LineKind::Trill => "TrillSpanner",
                    LineKind::Pedal => "SustainPedal",
                    _ => "TextSpanner",
                },
            );
        }
        // Ties carry the id of the head they leave.
        for v in &p.voices {
            for e in &v.events {
                for q in e.pitches.iter().chain(e.graces.iter().flat_map(|g| &g.pitches)) {
                    by_id.insert(q.id, "Tie");
                }
                // A stem tremolo's strokes carry the note's id.
                if e.art & corinzia_score::score::art::TREMOLO != 0 {
                    by_id.insert(e.id | 1 << 63, "StemTremolo"); // (not the stem's, which has the same id)
                }
            }
        }
        for c in &p.chords {
            by_id.insert(c.id, "ChordName");
        }
        for t in &p.texts {
            by_id.insert(t.id, "TextScript");
        }
    }
    for n in &s.navigation {
        by_id.insert(
            n.id,
            match n.kind {
                Nav::Segno => "SegnoMark",
                Nav::Coda => "CodaMark",
                _ => "TextMark",
            },
        );
    }
    let mut side = Side { objs: vec![], staves: vec![], starts: vec![], columns: vec![], bars: vec![] };
    let mut base = 0;
    for p in pages {
        let systems = p.staves.iter().map(|st| st.system as usize + 1).max().unwrap_or(0);
        side.staves.resize(base + systems, vec![]);
        let mut staves: Vec<_> = p.staves.iter().filter(|st| !st.single).collect();
        staves.sort_by(|a, b| a.top.total_cmp(&b.top));
        side.starts.resize(base + systems, f32::MAX);
        for st in &staves {
            side.staves[base + st.system as usize].push(-(st.top + st.height() / 2.0));
            let k = base + st.system as usize;
            side.starts[k] = side.starts[k].min(st.left);
        }
        for c in &p.columns {
            side.columns.push((base + c.system as usize, c.quarter / 4.0, c.x));
        }
        for c in &p.barlines {
            side.bars.push((base + c.system as usize, c.quarter / 4.0, c.x));
        }
        let system_at = |y: f32| -> usize {
            let mut best = (f32::MAX, 0);
            for st in &staves {
                let d = if y < st.top { st.top - y } else if y > st.top + st.height() { y - st.top - st.height() } else { 0.0 };
                if d < best.0 {
                    best = (d, st.system as usize);
                }
            }
            best.1
        };
        let mut groups: Vec<Obj> = Vec::new();
        let mut keyed: BTreeMap<(String, u64, usize, usize), usize> = BTreeMap::new();
        for item in &p.items {
            let name = match item {
                Item::Glyph { glyph, .. } => names.get(&(glyph & !corinzia_layout::font::FONT_FLAGS)).copied().unwrap_or(""),
                _ => "",
            };
            let b = item.bounds(font);
            let text = match item {
                Item::Text { text, .. } => text.clone(),
                _ => String::new(),
            };
            let id = item.id();
            let named = |t: &str| !t.trim().is_empty() && s.parts.iter().any(|p| p.name.trim() == t.trim() || p.abbr.trim() == t.trim());
            let tempo = |t: &str| !t.trim().is_empty() && s.tempo.iter().any(|m| m.text.trim() == t.trim());
            let class = match class_of(item, name, &by_id) {
                None if tempo(&text) => Some("MetronomeMark"),
                None if named(&text) => Some("InstrumentName"),
                c => c,
            };
            let Some(mut class) = class else { continue };
            // Tempo marks are drawn without their id: found by their words.
            let id = match (class, id) {
                ("MetronomeMark", 0) => s.tempo.iter().find(|m| !m.text.trim().is_empty() && m.text.trim() == text.trim()).map_or(0, |m| m.id),
                _ => id,
            };
            // A horizontal line off the staves is a bracket's or a box's.
            if class == "Loose" && staves.iter().any(|st| b[1] > st.top - 0.1 && b[3] < st.top + st.height() + 0.1) {
                continue;
            }
            // Lines through several staves (barlines of a group, the
            // system's start): a barline on each staff.
            let mut boxes = vec![[b[0], -b[3], b[2], -b[1]]];
            if let Item::Line { from, to, .. } = item {
                if class == "BarLine" && (from.x - to.x).abs() < 1e-3 {
                    let on: Vec<_> = staves.iter().filter(|st| b[1] < st.top + st.height() - 0.1 && b[3] > st.top + 0.1).collect();
                    let left = on.first().is_some_and(|st| (from.x - st.left).abs() < 0.3);
                    let before = on.first().is_some_and(|st| from.x < st.left - 0.3);
                    if before {
                        class = "SystemStartBracket"; // the bracket's stroke
                    } else if left && on.len() > 1 {
                        class = "SystemStartBar";
                    } else if on.is_empty() {
                        class = "Loose"; // a bracket's hook or a box's side
                    } else {
                        boxes = on.iter().map(|st| [b[0], -(st.top + st.height()), b[2], -st.top]).collect();
                    }
                }
            }
            for bx in boxes {
                let y = -(bx[1] + bx[3]) / 2.0;
                let above = matches!(class, "RehearsalMark" | "TextMark" | "MetronomeMark" | "VoltaBracket" | "BarNumber" | "SegnoMark" | "CodaMark" | "TrillSpanner" | "Loose");
                let below = staves.iter().filter(|st| st.top > y).min_by(|a, b| a.top.total_cmp(&b.top));
                let first_of_system = below.is_some_and(|st| staves.iter().all(|o| o.system != st.system || o.top >= st.top));
                // A fermata over its note is stacked outside the staff, so it
                // belongs to the staff below it (other scripts drawn as
                // `…Above` can sit under a staff, over a low note).
                let above = above || (class == "Script" && name.starts_with("fermata") && name.ends_with("Above"));
                // Lyrics hang below their staff (alignBelowContext), however
                // near the next system stands.
                let lyric = class.starts_with("Lyric");
                let over = staves.iter().filter(|st| st.top < y).max_by(|a, b| a.top.total_cmp(&b.top));
                let sys = base + if above && first_of_system { below.unwrap().system as usize } else if lyric && over.is_some() { over.unwrap().system as usize } else { system_at(y) };
                let staff = side.staff_of(sys, (bx[1] + bx[3]) / 2.0);
                // One object per item: noteheads, stems, beams and the like
                // (and ties: a note held over several bars draws each tie
                // under its head's id).
                let single = matches!(class, "Tie" | "NoteHead" | "Rest" | "Stem" | "Slur" | "LyricText" | "LyricHyphen" | "Accidental" | "Flag" | "Script" | "Fingering" | "Dots" | "SustainPedal");
                // A pedal sign's glyphs, set edge to edge, are one
                // SustainPedal ("*Ped.").
                if class == "SustainPedal" {
                    if let Some(o) = groups.iter_mut().rev().take(8).find(|o| o.class == "SustainPedal" && o.id == id && o.system == sys && (o.bx[2] - bx[0]).abs() < 0.02) {
                        o.bx = union(o.bx, bx);
                        continue;
                    }
                }
                // A head's dots are one object (LilyPond's Dots).
                if class == "Dots" {
                    if let Some(o) = groups.iter_mut().rev().take(8).find(|o| o.class == "Dots" && o.id == id && o.system == sys && (o.bx[1] - bx[1]).abs() < 0.1 && touches(o.bx, bx, 0.5)) {
                        o.bx = union(o.bx, bx);
                        continue;
                    }
                }
                if !single && id != 0 {
                    let key = (class.to_string(), id, sys, staff);
                    if let Some(&g) = keyed.get(&key) {
                        let o: &mut Obj = &mut groups[g];
                        o.bx = union(o.bx, bx);
                        o.text += &text;
                        continue;
                    }
                    keyed.insert(key, groups.len());
                } else if !single {
                    if let Some(o) = groups.iter_mut().rev().take(16).find(|o| o.class == class && o.system == sys && o.id == 0 && touches(o.bx, bx, 0.6)) {
                        o.bx = union(o.bx, bx);
                        o.text += &text;
                        continue;
                    }
                }
                groups.push(Obj { class: class.into(), system: sys, bx, id, text: text.clone(), when: 0.0, grace: false, col: 0.0, refpoint: None });
            }
        }
        // Loose lines: a mark's box or a volta's bracket.
        let (loose, mut rest): (Vec<Obj>, Vec<Obj>) = groups.into_iter().partition(|o| o.class == "Loose");
        for l in loose {
            let marks = ["VoltaBracket", "RehearsalMark", "TextMark", "BarNumber", "MetronomeMark"];
            // In the marks' order: a volta's label before a mark stacked against its line.
            let at = marks.iter().find_map(|m| rest.iter().position(|o| o.system == l.system && o.class == *m && touches(o.bx, l.bx, 0.4)));
            match at.map(|k| &mut rest[k]) {
                Some(o) => o.bx = union(o.bx, l.bx),
                None => rest.push(Obj { class: "VoltaBracket".into(), ..l }),
            }
        }
        // Volta pieces that touch: one bracket.
        let mut merged: Vec<Obj> = Vec::new();
        for o in rest {
            if o.class == "VoltaBracket" {
                if let Some(m) = merged.iter_mut().find(|m| m.class == "VoltaBracket" && m.system == o.system && touches(m.bx, o.bx, 0.4)) {
                    m.bx = union(m.bx, o.bx);
                    m.text += &o.text;
                    continue;
                }
            }
            merged.push(o);
        }
        side.objs.extend(merged);
        base += systems;
    }
    side
}

/// One LilyPond object and ours: how far ours stands from LilyPond's
/// (from its column and its staff's centre) and how much bigger it is.
#[derive(Clone, Debug)]
pub struct Pair {
    pub class: String,
    pub what: String,
    /// How far ours stands, measured free of the glyphs' sizes: at
    /// LilyPond's reference point (the same fraction of each box), and a
    /// prefatory item from the edge of the one before it.
    pub dx: f32,
    /// The boxes' left edges, sizes and all.
    pub raw_dx: f32,
    pub raw_dy: f32,
    /// Top and bottom from the staff's centre (LilyPond's, ours).
    pub ly_y: [f32; 2],
    pub our_y: [f32; 2],
    pub dy: f32,
    pub dw: f32,
    pub dh: f32,
}

fn frac(t: f64) -> String {
    let f = Frac::new(((t - t.floor()) * 64.0).round() as i64, 64);
    format!("{}/{}", f.num, f.den)
}

/// Where a LilyPond object is, for people: its bar (counting from 1, as
/// whole notes from the start; exact in 4/4) and the time into it.
fn describe(o: &Obj) -> String {
    let t = if o.text.is_empty() { String::new() } else { format!(" \"{}\"", o.text) };
    format!("@{:.3}{}{t}", o.when, if o.grace { " (grace)" } else { "" })
}

pub struct Comparison {
    /// What LilyPond said was wrong with the export.
    pub complaints: Vec<String>,
    pub pairs: Vec<Pair>,
    /// LilyPond draws, we do not; we draw, LilyPond does not.
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    pub report: String,
}

impl Comparison {
    /// One line: how many objects paired, how far off on average, how many
    /// either side lacks.
    pub fn summary(&self, name: &str) -> String {
        let n = self.pairs.len().max(1) as f32;
        let dx = self.pairs.iter().map(|p| p.dx.abs()).sum::<f32>() / n;
        let dy = self.pairs.iter().map(|p| p.dy.abs()).sum::<f32>() / n;
        format!("{name}: {} paired (mean |dx| {dx:.2}, |dy| {dy:.2}); LilyPond's we lack {}, ours LilyPond lacks {}", self.pairs.len(), self.missing.len(), self.extra.len())
    }

    /// Per class: (pairs, mean |dx|, mean |dy|, mean |dw|, mean |dh|).
    pub fn by_class(&self) -> BTreeMap<String, (usize, f32, f32, f32, f32)> {
        let mut m: BTreeMap<String, Vec<&Pair>> = BTreeMap::new();
        for p in &self.pairs {
            m.entry(p.class.clone()).or_default().push(p);
        }
        m.into_iter()
            .map(|(c, ps)| {
                let n = ps.len() as f32;
                let mean = |f: fn(&Pair) -> f32| ps.iter().map(|p| f(p).abs()).sum::<f32>() / n;
                (c, (ps.len(), mean(|p| p.dx), mean(|p| p.dy), mean(|p| p.dw), mean(|p| p.dh)))
            })
            .collect()
    }

    /// Per class: mean |dx| and |dy| of the pairs, how many LilyPond draws
    /// that we do not, how many we draw that it does not.
    pub fn standing(&self) -> BTreeMap<String, Standing> {
        let mut out: BTreeMap<String, Standing> = BTreeMap::new();
        for (c, (_, dx, dy, _, _)) in self.by_class() {
            let s = out.entry(c).or_default();
            (s.dx, s.dy) = (dx, dy);
        }
        let class = |l: &String| l.split_whitespace().next().unwrap_or("").to_string();
        for l in &self.missing {
            out.entry(class(l)).or_default().missing += 1;
        }
        for l in &self.extra {
            out.entry(class(l)).or_default().extra += 1;
        }
        out
    }

    /// Holds the comparison to the standing recorded in the crate's
    /// `tests/data/lilypond/{name}.txt`: worse fails, better is reported
    /// (and recorded with `CORINZIA_RATCHET=update`). With no record yet
    /// the standing is recorded.
    pub fn ratchet(&self, name: &str) -> Result<Vec<String>, Vec<String>> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/lilypond");
        let path = dir.join(format!("{name}.txt"));
        let now = self.standing();
        let write = |now: &BTreeMap<String, Standing>| {
            let mut t = format!("# {name} against LilyPond, per class: mean |dx| |dy| (staff spaces, placement free of glyph sizes), LilyPond's we lack, ours it lacks.\n");
            for (c, s) in now {
                t += &format!("{c} {:.2} {:.2} {} {}\n", s.dx, s.dy, s.missing, s.extra);
            }
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, t).unwrap();
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            write(&now);
            return Ok(vec![format!("{name}: standing recorded")]);
        };
        let mut was: BTreeMap<String, Standing> = BTreeMap::new();
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if let [c, dx, dy, m, e] = f[..] {
                was.insert(c.into(), Standing { dx: dx.parse().unwrap(), dy: dy.parse().unwrap(), missing: m.parse().unwrap(), extra: e.parse().unwrap() });
            }
        }
        // Means may move by rounding and a little more; counts may not.
        const SLACK: f32 = 0.02;
        let (mut worse, mut better) = (Vec::new(), Vec::new());
        for c in now.keys().chain(was.keys()).collect::<std::collections::BTreeSet<_>>() {
            let (n, w) = (now.get(c).copied().unwrap_or_default(), was.get(c).copied().unwrap_or_default());
            for (what, a, b) in [("mean |dx|", n.dx, w.dx), ("mean |dy|", n.dy, w.dy)] {
                if a > b + SLACK {
                    worse.push(format!("{name}: {c} {what} {b:.2} -> {a:.2}"));
                } else if a < b - SLACK {
                    better.push(format!("{name}: {c} {what} {b:.2} -> {a:.2}"));
                }
            }
            for (what, a, b) in [("LilyPond's we lack", n.missing, w.missing), ("ours LilyPond lacks", n.extra, w.extra)] {
                if a > b {
                    worse.push(format!("{name}: {c} {what} {b} -> {a}"));
                } else if a < b {
                    better.push(format!("{name}: {c} {what} {b} -> {a}"));
                }
            }
        }
        if std::env::var("CORINZIA_RATCHET").is_ok_and(|v| v == "update") {
            write(&now);
            return Ok(better.into_iter().chain(worse).map(|l| format!("recorded: {l}")).collect());
        }
        if worse.is_empty() {
            Ok(better.into_iter().map(|l| format!("better (record with CORINZIA_RATCHET=update): {l}")).collect())
        } else {
            Err(worse)
        }
    }
}

/// Fails when the comparison stands worse than recorded; prints what is better.
///
/// The records are made with LilyPond's text fonts pinned
/// (`CORINZIA_LILYPOND_FONTCONFIG`, set by the flake): without them its
/// words measure differently, so the standing is only reported.
pub fn hold(name: &str, c: &Comparison) {
    let pinned = std::env::var_os("CORINZIA_LILYPOND_FONTCONFIG").is_some();
    match c.ratchet(name) {
        Ok(better) => better.iter().for_each(|l| println!("{l}")),
        Err(worse) if !pinned => println!("LilyPond's fonts not pinned (use the flake's shell); not held:\n{}", worse.join("\n")),
        Err(worse) => panic!("worse against LilyPond than recorded (reports in target/tmp/engraving):\n{}", worse.join("\n")),
    }
}

/// How one class stands against LilyPond.
#[derive(Clone, Copy, Debug, Default)]
pub struct Standing {
    pub dx: f32,
    pub dy: f32,
    pub missing: usize,
    pub extra: usize,
}

/// Classes drawn as glyphs or words, measured at LilyPond's reference point.
const GLYPHS: [&str; 23] = [
    "Clef", "KeySignature", "KeyCancellation", "TimeSignature", "NoteHead", "Rest", "MultiMeasureRest", "Accidental", "Dots", "Flag", "Script", "DynamicText", "RehearsalMark", "TextScript", "BarNumber", "InstrumentName", "LyricText", "Fingering", "BreathingSign", "SustainPedal", "TextMark", "SegnoMark", "CodaMark",
];

/// Classes set by break-alignment, each from the edge of the one before.
const PREFATORY: [&str; 5] = ["Clef", "KeySignature", "KeyCancellation", "TimeSignature", "BarLine"];

/// A side's prefatory items: (system, staff, x0, x1).
fn prefatory(side: &Side) -> Vec<(usize, usize, f32, f32)> {
    side.objs.iter().filter(|o| PREFATORY.contains(&o.class.as_str())).map(|o| (o.system, side.staff_of(o.system, (o.bx[1] + o.bx[3]) / 2.0), o.bx[0], o.bx[2])).collect()
}

/// For a prefatory item, the right edge of the prefatory item just before
/// it on its staff (within 4 spaces), or the staff's start.
fn prefatory_before(side: &Side, pre: &[(usize, usize, f32, f32)], o: &Obj, staff: usize) -> Option<f32> {
    if !PREFATORY.contains(&o.class.as_str()) {
        return None;
    }
    let before = pre.iter().filter(|p| p.0 == o.system && p.1 == staff && p.3 <= o.bx[0] + 0.05 && p.3 > o.bx[0] - 4.0 && p.2 < o.bx[0] - 0.01).map(|p| p.3).max_by(f32::total_cmp);
    // The first at a system's start: from where the staff starts.
    before.or_else(|| side.starts.get(o.system).copied().filter(|&x| x < f32::MAX && o.bx[0] - x < 5.0 && o.bx[0] >= x - 0.5))
}

/// Pairs LilyPond's objects with ours.
fn pair_up(ly: &Side, us: &Side) -> Comparison {
    let rel = |side: &Side, o: &Obj, staff: usize, col: f32| -> [f32; 4] {
        let c = side.staves.get(o.system).and_then(|s| s.get(staff)).copied().unwrap_or(0.0);
        [o.bx[0] - col, o.bx[1] - c, o.bx[2] - col, o.bx[3] - c]
    };
    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    for (i, l) in ly.objs.iter().enumerate() {
        let staff = ly.staff_of(l.system, (l.bx[1] + l.bx[3]) / 2.0);
        let (Some(lc), Some(oc)) = (ly.x_at(l.system, l.when), us.x_at(l.system, l.when)) else { continue };
        let lr = rel(ly, l, staff, lc);
        for (j, o) in us.objs.iter().enumerate() {
            if o.class != l.class || o.system != l.system {
                continue;
            }
            let or = rel(us, o, staff, oc);
            let mut cost = ((lr[0] + lr[2]) - (or[0] + or[2])).abs() / 2.0 + ((lr[1] + lr[3]) - (or[1] + or[3])).abs() / 2.0;
            let words = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
            let same = (l.id != 0 && l.id == o.id) || (!words(&l.text).is_empty() && words(&l.text) == words(&o.text));
            if same {
                cost -= 100.0;
            } else if l.id != 0 && o.id != 0 {
                cost += 4.0;
            }
            let text_ok = l.class == "InstrumentName" || l.text.is_empty() || o.text.is_empty() || l.text.contains(o.text.trim()) || o.text.contains(l.text.trim());
            if (same || cost < 8.0) && (same || text_ok) {
                cands.push((cost, i, j));
            }
        }
    }
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (ly_pre, us_pre) = (prefatory(ly), prefatory(us));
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
            what: format!("system {} staff {} {}", l.system + 1, staff + 1, describe(l)),
            dx: {
                let f = l.refpoint.map_or(0.0, |r| r[0]);
                // A prefatory item is set from the one before it
                // (break-alignment, edge to edge): measured from that
                // edge, a wider glyph before it is not counted again.
                let (lp, op) = (prefatory_before(ly, &ly_pre, l, staff), prefatory_before(us, &us_pre, o, staff));
                let (lref, oref) = match (lp, op) {
                    (Some(a), Some(b)) => (a, b),
                    _ => (lc, oc),
                };
                (o.bx[0] - oref + f * (o.bx[2] - o.bx[0])) - (l.bx[0] - lref + f * (l.bx[2] - l.bx[0]))
            },
            dy: {
                let f = l.refpoint.map_or(0.5, |r| r[1]);
                (or[1] + f * (or[3] - or[1])) - (lr[1] + f * (lr[3] - lr[1]))
            },
            raw_dx: or[0] - lr[0],
            raw_dy: (or[1] + or[3]) / 2.0 - (lr[1] + lr[3]) / 2.0,
            dw: (or[2] - or[0]) - (lr[2] - lr[0]),
            dh: (or[3] - or[1]) - (lr[3] - lr[1]),
            ly_y: [lr[1], lr[3]],
            our_y: [or[1], or[3]],
        });
    }
    let missing = ly.objs.iter().zip(&lu).filter(|(_, u)| !**u).map(|(l, _)| format!("{} system {} staff {} {}", l.class, l.system + 1, ly.staff_of(l.system, (l.bx[1] + l.bx[3]) / 2.0) + 1, describe(l))).collect();
    let extra = us
        .objs
        .iter()
        .zip(&ou)
        .filter(|(_, u)| !**u)
        .map(|(o, _)| format!("{} system {} staff {} at x {:.1}{}", o.class, o.system + 1, us.staff_of(o.system, (o.bx[1] + o.bx[3]) / 2.0) + 1, o.bx[0], if o.text.is_empty() { String::new() } else { format!(" \"{}\"", o.text) }))
        .collect();
    Comparison { complaints: vec![], pairs, missing, extra, report: String::new() }
}

/// Our options for comparing with LilyPond: its own music font
/// (Emmentaler), so that both sides draw the same glyphs and only the rules
/// differ. Scores are engraved in Bravura otherwise; the rules are the
/// same, measuring whatever font is chosen.
pub fn lilypond_options() -> Options {
    Options { music_font: MusicFont::Emmentaler, ..Options::default() }
}

/// Lays `s` out on `page` as we do and as LilyPond does, and compares the
/// two; with `name`, pictures of both first pages and the report go to
/// target/tmp/engraving/<name>-*. None without LilyPond.
pub fn compare(name: &str, s: &Score, page: &PageSpec) -> Option<Comparison> {
    let pages = layout_pages(s, &lilypond_options(), page);
    let o = lilypond::Options {
        report: true,
        page: Some(lilypond::Page { width: page.width, height: page.height, margin_x: page.margin_x, margin_y: page.margin_y, space_mm: space_mm(page) }),
        systems: Some(system_starts(&pages)),
        ..Default::default()
    };
    let ly = lilypond::score(s, &o);
    // (Under the target's tmp folder; a program sharing these helpers
    // has none: the system's.)
    let dir = option_env!("CARGO_TARGET_TMPDIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("engraving");
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(dir.join(format!("{name}.ly")), &ly).ok()?;
    let (text, complaints) = run(&ly, Some(&dir.join(format!("{name}-lilypond.png"))))?;
    if let Some(p) = pages.first() {
        let pm = corinzia_layout::raster::render(p, 16.0, 1.0);
        let _ = pm.save_png(dir.join(format!("{name}-ours.png")));
    }
    let lys = lilypond_side(&text);
    assert!(!lys.objs.is_empty(), "LilyPond engraved nothing for {name}:\n{}", complaints.join("\n"));
    let us = our_side(s, &pages, Font::get(MusicFont::Emmentaler));
    let mut c = pair_up(&lys, &us);
    c.complaints = complaints;
    c.report = report(name, &c, &lys, &us);
    let _ = std::fs::write(dir.join(format!("{name}-vs-lilypond.txt")), &c.report);
    Some(c)
}

fn report(name: &str, c: &Comparison, ly: &Side, us: &Side) -> String {
    let mut r = format!("{name} against LilyPond (staff spaces; ours minus LilyPond's)\n\n");
    for l in &c.complaints {
        r += &format!("LilyPond: {l}\n");
    }
    // Systems must start at the same moments for the rest to compare.
    let first = |side: &Side, sys: usize| side.columns.iter().filter(|c| c.0 == sys).map(|c| c.1).reduce(f64::min);
    let n = ly.staves.len().max(us.staves.len());
    let differ: Vec<String> = (0..n).filter(|&k| first(ly, k).map(|t| (t * 64.0).round()) != first(us, k).map(|t| (t * 64.0).round())).map(|k| format!("  system {}: ours from {:?}, LilyPond's from {:?}\n", k + 1, first(us, k), first(ly, k))).collect();
    r += &format!("Systems: ours {}, LilyPond's {}; starting elsewhere: {}\n", us.staves.len(), ly.staves.len(), differ.len());
    for d in differ.iter().take(10) {
        r += d;
    }
    r += "\n";
    r += "Columns (x from the system's first note; ours, LilyPond, difference):\n";
    for sys in 0..ly.staves.len() {
        let lcols: Vec<_> = ly.columns.iter().filter(|c| c.0 == sys).collect();
        let (Some(l0), Some(o0)) = (lcols.first().map(|c| c.2), us.columns.iter().find(|c| c.0 == sys).map(|c| c.2)) else { continue };
        for c in &lcols {
            if let Some(ox) = us.x_at(sys, c.1) {
                let (l, o) = (c.2 - l0, ox - o0);
                r += &format!("  system {} @{:<7.3} {o:7.2} {l:7.2} {:+6.2}\n", sys + 1, c.1, o - l);
            }
        }
    }
    r += "\nStaves (centre below the first; ours, LilyPond):\n";
    for sys in 0..ly.staves.len().min(us.staves.len()) {
        for k in 1..ly.staves[sys].len().min(us.staves[sys].len()) {
            r += &format!("  system {} staff {}: {:6.2} {:6.2}\n", sys + 1, k + 1, us.staves[sys][0] - us.staves[sys][k], ly.staves[sys][0] - ly.staves[sys][k]);
        }
    }
    // dx and dy are where the rules put things, free of the glyphs' sizes
    // (measured at LilyPond's reference point, prefatory items from the
    // one before); dw and dh are the font's, not counted; raw are the
    // boxes' edges, sizes and all.
    r += "\nBy class (pairs; mean |dx| |dy| placement, |dw| |dh| glyph size (not counted), raw |dx| |dy|):\n";
    let raw: BTreeMap<String, (f32, f32)> = {
        let mut m: BTreeMap<String, Vec<&Pair>> = BTreeMap::new();
        for p in &c.pairs {
            m.entry(p.class.clone()).or_default().push(p);
        }
        m.into_iter().map(|(k, ps)| { let n = ps.len() as f32; (k, (ps.iter().map(|p| p.raw_dx.abs()).sum::<f32>() / n, ps.iter().map(|p| p.raw_dy.abs()).sum::<f32>() / n)) }).collect()
    };
    for (cl, (n, dx, dy, dw, dh)) in c.by_class() {
        let (rx, ry) = raw.get(&cl).copied().unwrap_or_default();
        r += &format!("  {cl:<20} {n:>4}  {dx:5.2} {dy:5.2} {dw:5.2} {dh:5.2}  {rx:5.2} {ry:5.2}\n");
    }
    r += "\nPairs off by more than half a space:\n";
    let mut off: Vec<&Pair> = c.pairs.iter().filter(|p| p.dx.abs() > 0.5 || p.dy.abs() > 0.5).collect();
    off.sort_by(|a, b| (b.dx.abs() + b.dy.abs()).total_cmp(&(a.dx.abs() + a.dy.abs())));
    for p in off {
        r += &format!("  {:<18} {:<44} dx {:+6.2} dy {:+6.2} dw {:+5.2} dh {:+5.2}  y ours {:+.2}..{:+.2} LilyPond {:+.2}..{:+.2}\n", p.class, p.what, p.dx, p.dy, p.dw, p.dh, p.our_y[0], p.our_y[1], p.ly_y[0], p.ly_y[1]);
    }
    // Every pair of the classes named in CORINZIA_REPORT_CLASSES (comma-separated).
    if let Ok(classes) = std::env::var("CORINZIA_REPORT_CLASSES") {
        r += &format!("\nAll pairs of {classes}:\n");
        for p in c.pairs.iter().filter(|p| classes.split(',').any(|k| k.trim() == p.class)) {
            r += &format!("  {:<18} {:<44} dx {:+6.2} dy {:+6.2} dw {:+5.2} dh {:+5.2}  y ours {:+.2}..{:+.2} LilyPond {:+.2}..{:+.2}\n", p.class, p.what, p.dx, p.dy, p.dw, p.dh, p.our_y[0], p.our_y[1], p.ly_y[0], p.ly_y[1]);
        }
    }
    r += &format!("\nLilyPond draws, we do not ({}):\n", c.missing.len());
    for m in &c.missing {
        r += &format!("  {m}\n");
    }
    r += &format!("\nWe draw, LilyPond does not ({}):\n", c.extra.len());
    for e in &c.extra {
        r += &format!("  {e}\n");
    }
    r
}
