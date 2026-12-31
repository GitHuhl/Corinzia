//! Systems and pages: line breaking, and stacking systems onto pages with
//! vertical spacing.
//!
//! Ported from GNU LilyPond (`ly/paper-defaults-init.ly`), Copyright (C)
//! 1997–2026 Han-Wen Nienhuys, Jan Nieuwenhuizen and the LilyPond authors,
//! under the GNU General Public License, version 3 or later (see
//! `THIRD-PARTY-NOTICES.md`).

use super::spacer::{Spacer, Spring};
use super::*;
use super::page_breaking;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use super::system_cache;
use crate::contour::Contour;

/// The spacing spec between staff `p` and the next (LilyPond's
/// `staff-staff-spacing`): basic distance, least distance, padding and
/// stretchability (None: its basic distance, LilyPond's default strength),
/// between the two staves' top lines.
///
/// Ungrouped staves take the VerticalAxisGroup's
/// `default-staff-staff-spacing` (basic 9, minimum 8, padding 1); staves in
/// a grand staff or a bracketed group take the StaffGrouper's
/// `staff-staff-spacing` (basic 9, minimum 7, padding 1, stretch 5), and
/// the staff below a group's last its `staffgroup-staff-spacing` (basic
/// 10.5, minimum 8, padding 1, stretch 9). The basic distances follow
/// `Options::staff_distance` (9 by default).
pub(super) fn staff_spec(score: &Score, opt: &Options, p: usize) -> (f32, f32, f32, Option<f32>) {
    let parts = &score.parts;
    let (Some(a), Some(b)) = (parts.get(p), parts.get(p + 1)) else { return (opt.staff_distance, 8.0, 1.0, None) };
    let basic = opt.staff_distance;
    let in_brace = a.brace;
    let same_group = a.group != 0 && a.group == b.group;
    // A grand staff ends at the staff after the one with the brace.
    let brace_ends = p > 0 && parts[p - 1].brace && !a.brace;
    if in_brace || same_group {
        (basic, 7.0, 1.0, Some(5.0))
    } else if a.group != 0 || brace_ends {
        (basic + 1.5, 8.0, 1.0, Some(9.0))
    } else {
        (basic, 8.0, 1.0, None)
    }
}

/// The staff-to-staff spring of a spec, as LilyPond's `append_system` makes
/// it before the skylines raise its least length.
pub(super) fn staff_spring(spec: (f32, f32, f32, Option<f32>)) -> Spring {
    let mut s = Spring::new(spec.0 as f64, spec.1 as f64);
    if let Some(st) = spec.3 {
        s.set_inv_stretch(st as f64);
    }
    s
}

/// What a system has besides its bars: the next system's change of key or
/// time (shown after its last barline), which of the score's staves it
/// shows (empty: all), and the distances its staves are to be apart (each
/// staff's top line from the one above; empty: their basic distances).
#[derive(Clone, Default)]
pub(super) struct Extra {
    pub courtesy: Option<Measure>,
    pub orig: Vec<usize>,
    pub gaps: Vec<f32>,
    /// Build the Panorama headers (`DisplayList::headers`).
    pub headers: bool,
    /// The score's only system: left at its natural width when that is
    /// shorter than the line (`Constrained_breaking::get_line_configuration`).
    pub ragged: bool,
}

/// An engraved system and the springs between its staves (LilyPond's
/// staff-staff springs, with least lengths from the staves' skylines), so
/// that the page can stretch or squeeze them with the systems.
#[derive(Clone)]
pub(super) struct Engraved {
    pub list: DisplayList,
    pub gaps: Vec<Spring>,
}

pub(super) fn engrave_spaced(score: &Score, opt: &Options, ms: Vec<Measure>, notes: Vec<Note>, first: bool, width: Option<f32>) -> DisplayList {
    engrave_with(score, opt, ms, notes, first, width, &Extra::default()).list
}

/// Lyrics' `nonstaff-unrelatedstaff-spacing` padding (engraver-init.ly).
const LYRICS_UNRELATED_PADDING: f32 = 1.5;

/// Engraves with the staves the given distances apart (their basic
/// distances by default), but where the music of neighbouring staves would
/// come closer than the spec's padding (lyrics, chord symbols, high or low
/// notes) or the staves closer than its minimum, moves them apart and
/// engraves again. As in LilyPond (`Align_interface`), each staff's
/// skylines are compared: the lower edge of what is above against the upper
/// edge of the staff below, wherever they overlap horizontally.
pub(super) fn engrave_with(score: &Score, opt: &Options, ms: Vec<Measure>, notes: Vec<Note>, first: bool, width: Option<f32>, extra: &Extra) -> Engraved {
    let new = |ms: Vec<Measure>, notes: Vec<Note>| {
        let mut e = Engraver::new(score, opt, ms, notes, first, width);
        e.courtesy = extra.courtesy.clone();
        e.orig = extra.orig.clone();
        e.headers = extra.headers;
        e.ragged = extra.ragged;
        e
    };
    let n = score.parts.len();
    let specs: Vec<_> = (0..n.saturating_sub(1)).map(|p| staff_spec(score, opt, p)).collect();
    let target = |p: usize| extra.gaps.get(p - 1).copied().unwrap_or(specs[p - 1].0);
    let mut tops: Vec<f32> = (0..n).map(|p| p as f32 * opt.staff_distance).collect();
    let mut e = new(ms.clone(), notes.clone());
    if !extra.gaps.is_empty() {
        for p in 1..n {
            tops[p] = tops[p - 1] + target(p);
        }
        e.tops = tops.clone();
    }
    let (mut list, mut sky) = e.engrave();
    let mut need = vec![0.0f32; n];
    // Spread apart, things placed against the staves (dynamics under a
    // staff, slurs over the next) can land differently: engrave again until
    // no staff needs more room than it has (a few rounds at most).
    for round in 0..4 {
        let mut want = vec![0.0f32; n];
        for p in 1..n.min(sky.len()) {
            let (upper, lower) = (&sky[p - 1], &sky[p]);
            // The staves' skylines from their objects' outlines, as
            // LilyPond's (`crate::shape`), relative to their top lines.
            let mut down = upper.pair().down.clone();
            down.raise(-(upper.staff_top as f64));
            let mut up = lower.pair().up.clone();
            up.raise(lower.staff_top as f64);
            let (_, min, padding, _) = specs[p - 1];
            need[p] = ((up.distance(&down, 0.0) as f32) + padding).max(min);
            // Lyrics above (a Lyrics line's `nonstaff-unrelatedstaff-spacing`,
            // padding 1.5) keep further from the staff below.
            if let Some(l) = &upper.lyrics {
                let mut ld = l.down.clone();
                ld.raise(-(upper.staff_top as f64));
                need[p] = need[p].max(up.distance(&ld, 0.0) as f32 + LYRICS_UNRELATED_PADDING);
            }
            want[p] = want[p - 1] + need[p].max(target(p)).max(tops[p] - tops[p - 1]);
        }
        if round == 3 || want.iter().zip(&tops).all(|(w, t)| (w - t).abs() < 0.01) {
            break;
        }
        tops = want;
        let mut e = new(ms.clone(), notes.clone());
        e.tops = tops.clone();
        (list, sky) = e.engrave();
    }
    let gaps = (1..n)
        .map(|p| {
            let mut s = staff_spring(specs[p - 1]);
            s.ensure_min(need[p] as f64);
            s
        })
        .collect();
    Engraved { list, gaps }
}

/// The staves a system shows when empty ones are left out: those with
/// something in it (notes, text, chord symbols, lines), a grand staff or a
/// cross-staff pair whole, and all of them if none has anything.
fn staves_shown(score: &Score, sm: &[Measure], sn: &[Note]) -> Vec<usize> {
    let (from, to) = (sm.first().map(|m| m.start).unwrap_or(Frac::ZERO), sm.last().map(|m| m.start + m.len).unwrap_or(Frac::ZERO));
    let inside = |t: Frac| t >= from && t < to;
    let n = score.parts.len();
    let mut busy: Vec<bool> = (0..n)
        .map(|p| {
            let part = &score.parts[p];
            sn.iter().any(|x| x.part == p && !x.rest)
                || part.texts.iter().any(|t| inside(t.at))
                || part.chords.iter().any(|c| inside(c.at))
                || part.lines.iter().any(|l| l.from < to && l.to > from)
        })
        .collect();
    // A grand staff, or staves sharing cross-staff notes, go together.
    for p in 0..n.saturating_sub(1) {
        let joined = score.parts[p].brace || !score.parts[p].cross.is_empty() || !score.parts[p + 1].cross.is_empty();
        if joined && (busy[p] || busy[p + 1]) {
            busy[p] = true;
            busy[p + 1] = true;
        }
    }
    if !busy.iter().any(|b| *b) {
        return (0..n).collect();
    }
    (0..n).filter(|&p| busy[p]).collect()
}

/// One system of bars [a, b) from prepared notes, optionally justified.
#[allow(clippy::too_many_arguments)]
pub(super) fn system(score: &Score, opt: &Options, ms: &[Measure], notes: &[Note], a: usize, b: usize, width: Option<f32>, gaps: &[f32]) -> Engraved {
    let mut sm: Vec<Measure> = ms[a..b].to_vec();
    for m in sm.iter_mut() {
        m.x0 = 0.0;
        m.x1 = 0.0;
    }
    if a > 0 {
        // Each system restates the key; the time only where it changes.
        let fifths = key_at(score, sm[0].start);
        sm[0].key = Some(sm[0].key.unwrap_or(Key { at: sm[0].start, fifths, minor: false }));
    }
    let sn: Vec<Note> = notes
        .iter()
        .filter(|n| n.measure >= a && n.measure < b)
        .cloned()
        .map(|mut n| {
            n.measure -= a;
            n
        })
        .collect();
    // The next system's change of key or time, shown at this one's end.
    let courtesy = ms.get(b).filter(|n| n.key.is_some() || n.show_time).cloned();
    // From the second system on, staves with nothing to play may go; an
    // ossia shows only in systems it has notes in.
    // A division's staff only in systems where its section is divided.
    let ossia = score.parts.iter().any(|p| p.ossia || p.division != 0);
    if (opt.hide_empty && a > 0) || ossia {
        let mut shown = if opt.hide_empty && a > 0 { staves_shown(score, &sm, &sn) } else { (0..score.parts.len()).collect() };
        shown.retain(|&p| !score.parts[p].ossia || sn.iter().any(|n| n.part == p && !n.rest));
        let (from, to) = (sm[0].start, ms.get(b).map_or(score.length, |m| m.start));
        shown.retain(|&p| score.parts[p].division == 0 || score.parts[p].divisi.iter().any(|&(x, y)| x < to && y > from));
        // (A division staff kept where the empty staves went.)
        for (p, part) in score.parts.iter().enumerate() {
            if part.division != 0 && !shown.contains(&p) && part.divisi.iter().any(|&(x, y)| x < to && y > from) {
                shown.push(p);
            }
        }
        shown.sort_unstable();
        if shown.len() < score.parts.len() && !shown.is_empty() {
            let mut sub = score.clone();
            sub.parts = shown.iter().map(|&p| score.parts[p].clone()).collect();
            let sn: Vec<Note> = sn
                .into_iter()
                .filter_map(|mut n| {
                    n.part = shown.iter().position(|&p| p == n.part)?;
                    Some(n)
                })
                .collect();
            return engrave_with(&sub, opt, sm, sn, false, width, &Extra { courtesy, orig: shown, gaps: gaps.to_vec(), headers: false, ragged: a == 0 && b == ms.len() });
        }
    }
    engrave_with(score, opt, sm, sn, a == 0, width, &Extra { courtesy, orig: vec![], gaps: gaps.to_vec(), headers: false, ragged: a == 0 && b == ms.len() })
}

/// Page geometry in staff spaces (A4 at an 18 pt staff: 132.3 × 187.1).
#[derive(Clone, Debug)]
pub struct PageSpec {
    pub width: f32,
    pub height: f32,
    pub margin_x: f32,
    pub margin_y: f32,
    /// The least space between systems' outermost marks (LilyPond's
    /// `system-system-spacing` padding; its other distances apply too).
    pub system_gap: f32,
    /// The number of the first page (a later movement goes on counting).
    pub first_page: usize,
    /// Bars on each system (0: the line breaker chooses).
    pub bars_per_system: usize,
    /// Page numbers (and a running header) on every page but the first.
    pub page_numbers: bool,
    /// Points per staff space when printed (0: as wide as A4).
    pub space_pt: f32,
    /// The running header (pages after the first) and the footer (every
    /// page): {title}, {movement}, {composer}, {part}, {page} and {pages}
    /// filled in.
    pub header: String,
    pub footer: String,
    /// The title block on a page of its own, the music from the next.
    pub title_page: bool,
    /// Pages other than the last filled to the bottom (false) or left
    /// short (LilyPond's `ragged-bottom`).
    pub ragged_bottom: bool,
}

impl Default for PageSpec {
    fn default() -> Self {
        PageSpec { width: 132.3, height: 187.1, margin_x: 8.0, margin_y: 8.0, system_gap: 1.0, first_page: 1, bars_per_system: 0, page_numbers: true, space_pt: 0.0, header: "{part}".into(), footer: String::new(), title_page: false, ragged_bottom: false }
    }
}

/// Systems of `per_system` bars each, ending at the forced breaks too
/// (bars per system set by hand).
fn fixed_systems(n: usize, forced: &[usize], per_system: usize) -> Vec<(usize, usize)> {
    let mut cuts: Vec<usize> = forced.iter().copied().filter(|&f| f > 0 && f < n).collect();
    cuts.push(0);
    cuts.push(n);
    cuts.sort();
    cuts.dedup();
    let mut out = Vec::new();
    for seg in cuts.windows(2) {
        let mut a = seg[0];
        while a < seg[1] {
            let b = (a + per_system).min(seg[1]);
            out.push((a, b));
            a = b;
        }
    }
    out
}

/// LilyPond's `indent-default` (paper-defaults-init.ly), in millimetres.
const INDENT_MM: f32 = 15.0;

/// Millimetres per staff space on the page.
fn mm_per_space(page: &PageSpec) -> f32 {
    if page.space_pt > 0.0 { page.space_pt * 25.4 / 72.0 } else { 1.5875 }
}

/// LilyPond's `indent` before a first system, in staff spaces at `page`'s
/// staff size. Panorama uses it too, so its names sit as on page 1.
pub fn first_system_indent(page: &PageSpec) -> f32 {
    INDENT_MM / mm_per_space(page)
}

/// The movement on pages: each page a display list in page coordinates.
/// `f` over `items` on every core, in order (in turn while the engraving
/// debugger traces, so that its lines stay in order). Systems are engraved
/// independently, and a page break tries many: this is most of an
/// engraving's time.
fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len());
    if n <= 1 || crate::trace::on() {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: Vec<std::sync::Mutex<Option<R>>> = items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|sc| {
        for _ in 0..n {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(it) = items.get(i) else { break };
                *out[i].lock().unwrap() = Some(f(it));
            });
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap().unwrap()).collect()
}

pub fn layout_pages(score: &Score, opt: &Options, page: &PageSpec) -> Vec<DisplayList> {
    // LilyPond's `indent` (15 mm) before the first system.
    let opt = &Options { indent: first_system_indent(page), space_pt: if opt.space_pt > 0.0 { opt.space_pt } else if page.space_pt > 0.0 { page.space_pt } else { mm_per_space(page) * 72.27 / 25.4 }, ..opt.clone() };
    let (ms, notes) = prepared(score, opt);
    if ms.is_empty() {
        return vec![];
    }
    // System coordinates start at the engraver's own margin, which lands on
    // the page margin: staves may run to x = line (+ that margin).
    let line = page.width - 2.0 * page.margin_x + opt.margin;
    // Natural bar widths from one unjustified line.
    crate::trace!("STAGE natural");
    let natural_line = {
        let mut e = Engraver::new(score, opt, ms.clone(), notes.clone(), true, None);
        e.beam_groups();
        e.space();
        e
    };
    // Each line's force: its columns' springs and rods (the first bar's
    // opening as at a line's start) solved for the room between the
    // system's start and its closing barline, less a courtesy signature
    // after it (LilyPond's `get_line_forces`, `force_penalty`).
    let bar_col: Vec<usize> = (0..=ms.len()).map(|b| natural_line.cols.iter().position(|c| c.bar == Some(b)).unwrap_or(0)).collect();
    let later_left = Engraver::new(score, opt, vec![], vec![], false, None).left;
    let force = |a: usize, b: usize| -> f64 {
        let (ia, ib) = (bar_col[a], bar_col[b]);
        let left = if a == 0 { natural_line.left } else { later_left };
        let tail = ms.get(b).filter(|c| c.key.is_some() || c.show_time).map_or(0.0, |c| natural_line.courtesy_layout(b - 1, c).3);
        // (To the left edge of the closing barline, as it ends a line;
        // its column in the natural line is where it starts mid-line.)
        let bar = natural_line.bar_extent_at(b - 1, true).0;
        let len = (line - tail - bar - left) as f64;
        let sp = natural_line.spacer(ia, ib, a > 0);
        let sol = sp.solve(len, false);
        let f = sp.force_penalty(len, sol.force, false);
        crate::trace!("LINE {a} {b} {:.6} {f:.6} {:.4} {len:.4} {}", sol.force, sp.configuration_length(0.0), sol.fits as u8);
        if !sol.fits {
            return if b == a + 1 { -200000.0 } else { f64::INFINITY };
        }
        f
    };
    // Breaks by hand: before the bars starting there.
    let bar_of = |t: Frac| ms.iter().position(|m| m.start == t);
    // (A frame breaks the system before its bar too.)
    let forced: Vec<usize> = score.breaks.iter().map(|b| b.0).chain(score.frames.iter().map(|f| f.at)).filter_map(bar_of).collect();
    let page_breaks: Vec<usize> = score.breaks.iter().filter(|b| b.1).filter_map(|b| bar_of(b.0)).collect();
    crate::trace!("STAGE breaking {line:.4} {:.4} {later_left:.4}", natural_line.left);

    // Lay out each system, then stack them on pages by their real extents.
    let mut pages: Vec<DisplayList> = Vec::new();
    let new_page = || DisplayList { width: page.width, height: page.height, space_pt: page.space_pt, text_font: opt.text_font.clone(), ..Default::default() };
    let mut cur = new_page();
    let mut y = page.margin_y;
    // The header, as LilyPond sets it: the title centred and bold, the
    // movement as a subtitle, the composer flush right below them.
    let (title, subtitle) = if score.work_title.is_empty() { (&score.title, None) } else { (&score.work_title, Some(&score.title).filter(|t| !t.is_empty())) };
    // (Title and credits in their styles.)
    let (ts, cs) = (opt.text.title, opt.text.credits);
    let text = |s: &str, x: f32, y: f32, size: f32, bold: bool, anchor: u8, id: u64| {
        let st = if bold { ts } else { cs };
        Item::Text { text: s.to_string(), at: pt(x, y), size: size * st.scale, italic: st.italic, bold: st.bold, anchor, id, angle: 0.0 }
    };
    let title_id = if score.work_title.is_empty() { ids::MOVEMENT_TITLE } else { ids::PROJECT_TITLE };
    // A title page: the credits a third of the way down a page of their own.
    let title_page = page.title_page && !title.is_empty() && page.first_page == 1;
    if title_page {
        y = page.height * 0.3;
    }
    let header_from = cur.items.len();
    if !title.is_empty() {
        cur.items.push(text(title, page.width / 2.0, y + 3.0 * ts.scale, 3.2, true, 1, title_id));
        y += 5.0 * ts.scale;
        // The work's subtitle (first movement only), then the movement's.
        if !score.subtitle.is_empty() && page.first_page == 1 {
            cur.items.push(text(&score.subtitle, page.width / 2.0, y + 2.0 * cs.scale, 2.4, false, 1, ids::SUBTITLE));
            y += 3.5 * cs.scale;
        }
        if let Some(sub) = subtitle {
            cur.items.push(text(sub, page.width / 2.0, y + 2.0 * cs.scale, 2.4, false, 1, ids::MOVEMENT_TITLE));
            y += 3.5 * cs.scale;
        }
        // Flush left: a part's instrument, the lyricist; flush right: the
        // composer, the arranger.
        let left: Vec<(&str, u64)> = [(score.instrument.as_str(), 0), (score.lyricist.as_str(), ids::LYRICIST)].into_iter().filter(|(t, _)| !t.is_empty()).collect();
        let right: Vec<(&str, u64)> = [(score.composer.as_str(), ids::COMPOSER), (score.arranger.as_str(), ids::ARRANGER)].into_iter().filter(|(t, _)| !t.is_empty()).collect();
        for row in 0..left.len().max(right.len()) {
            if let Some((t, id)) = left.get(row) {
                cur.items.push(text(t, page.margin_x, y + 1.6, 2.0, false, 0, *id));
            }
            if let Some((t, id)) = right.get(row) {
                cur.items.push(text(t, page.width - page.margin_x, y + 1.6, 2.0, false, 2, *id));
            }
            y += 2.5 * cs.scale;
        }
    }
    // The title block on the first page of music (a markup, in LilyPond's
    // terms): its ink's top and bottom.
    let header: Option<(f32, f32)> = (!title_page && cur.items.len() > header_from)
        .then(|| cur.items[header_from..].iter().map(|it| it.bounds(Font::bravura())).fold((f32::MAX, f32::MIN), |(a, b), r| (a.min(r[1]), b.max(r[3]))));
    if title_page {
        pages.push(std::mem::replace(&mut cur, new_page()));
    }
    // Engrave every system, then break pages and space the systems with
    // LilyPond's flexible vertical spacing (in staff spaces, between the
    // systems' nearest staves' middle lines):
    //   top-system-spacing    basic 6,  minimum 0, padding 1
    //   system-system-spacing basic 12, minimum 8, padding 1, stretch 60
    //   last-bottom-spacing   basic 1,  minimum 0, padding 1, stretch 30
    // and, below the title block, markup-system-spacing (padding 0.5,
    // stretch 30). `system_gap` is the padding between systems.
    let font = Font::bravura();
    #[derive(Clone)]
    struct Sys {
        list: DisplayList,
        top_ref: f32, // the top staff's middle line, system y
        bot_ref: f32, // the bottom staff's middle line
        // The springs between its staves (empty: its height is fixed).
        gaps: Vec<Spring>,
        // Its outline above its top reference line and below its bottom
        // one (LilyPond's system skylines).
        up: Contour,
        down: Contour,
        // A frame (a markup, in LilyPond's terms), not music.
        frame: bool,
        // The bars it holds, to engrave it again with its staves spread.
        bars: (usize, usize),
    }
    let outline = |boxes: &[[f32; 4]], top_ref: f32, bot_ref: f32| (Contour::from_boxes(boxes, top_ref, true), Contour::from_boxes(boxes, bot_ref, false));
    let measure = |list: &DisplayList| {
        let mut boxes: Vec<[f32; 4]> = list.items.iter().map(|it| it.bounds(font)).filter(|r| r.iter().all(|v| v.is_finite())).collect();
        boxes.extend(list.staves.iter().map(|st| [st.left, st.top, st.right, st.top + if st.single { 2.0 } else { 4.0 }]));
        let top_ref = list.staves.first().map(|st| st.top + 2.0).unwrap_or(0.0);
        let bot_ref = list.staves.last().map(|st| st.top + 2.0).unwrap_or(top_ref);
        (boxes, top_ref, bot_ref)
    };
    // Each system engraved once, when a breaking first needs it, unless
    // an engraving before this one made it from the same music.
    system_cache::begin();
    let prints = system_cache::Prints::new(score, opt, &ms, &notes, line + opt.margin);
    let engraved = |a: usize, b: usize, gaps: &[f32]| -> Arc<Engraved> {
        let key = prints.system(a, b, gaps);
        if let Some(e) = system_cache::get(key) {
            return e;
        }
        if gaps.is_empty() {
            crate::trace!("STAGE system {a} {b}");
        }
        let e = Arc::new(system(score, opt, &ms, &notes, a, b, Some(line + opt.margin), gaps));
        system_cache::put(key, e.clone());
        e
    };
    // Each system engraved once, when a breaking first needs it.
    let cache: RefCell<HashMap<(usize, usize), Rc<Sys>>> = RefCell::new(HashMap::new());
    let finish = |a: usize, b: usize, e: Arc<Engraved>| -> Rc<Sys> {
        let Engraved { list, mut gaps } = Arc::unwrap_or_clone(e);
        let (boxes, top_ref, bot_ref) = measure(&list);
        // (Staves that aren't one per spring, such as an ossia's
        // extra, keep the system's height as engraved.)
        if list.staves.len() != gaps.len() + 1 {
            gaps.clear();
        }
        let (up, down) = outline(&boxes, top_ref, bot_ref);
        let s = Rc::new(Sys { list, top_ref, bot_ref, gaps, up, down, frame: false, bars: (a, b) });
        cache.borrow_mut().insert((a, b), s.clone());
        s
    };
    let system_at = |a: usize, b: usize| -> Rc<Sys> {
        if let Some(s) = cache.borrow().get(&(a, b)) {
            return s.clone();
        }
        finish(a, b, engraved(a, b, &[]))
    };
    // The systems of a breaking not engraved yet, all at once.
    let prefetch = |systems: &[(usize, usize)]| {
        let mut missing: Vec<(usize, usize)> = Vec::new();
        for &(a, b) in systems {
            if cache.borrow().contains_key(&(a, b)) {
                continue;
            }
            match system_cache::get(prints.system(a, b, &[])) {
                Some(e) => {
                    finish(a, b, e);
                }
                None => missing.push((a, b)),
            }
        }
        missing.sort_unstable();
        missing.dedup();
        if missing.len() < 2 || crate::trace::on() {
            return;
        }
        let done = par_map(&missing, |&(a, b)| engraved(a, b, &[]));
        for (&(a, b), e) in missing.iter().zip(done) {
            finish(a, b, e);
        }
    };
    // Frames go in before the system starting at their bar (at the end:
    // after the last), stacked and spaced like systems. A frame before a
    // page break takes the break; a blank page is a page to itself.
    let avail_height = page.height - 2.0 * page.margin_y;
    let centre = page.width / 2.0 - (page.margin_x - opt.margin);
    let mm_per_space = mm_per_space(page);
    let frame_sys = |f: &Frame| -> (Sys, bool) {
        let mut list = DisplayList { width: line + opt.margin, ..Default::default() };
        let mut h = 0.0f32;
        let blank = matches!(f.kind, FrameKind::Blank);
        match &f.kind {
            FrameKind::Text { text, size } => {
                let size = size.max(0.8);
                for l in text.lines() {
                    h += size * 1.25;
                    list.items.push(Item::Text { text: l.to_string(), at: pt(centre, h - size * 0.3), size, italic: false, bold: false, anchor: 1, id: f.id, angle: 0.0 });
                }
                h += size * 0.3;
            }
            FrameKind::Picture { data, height_mm } => {
                if let Some((w, ph, rgba)) = crate::display::decode_picture(data) {
                    let mut ht = (height_mm / mm_per_space).max(1.0).min(avail_height - 2.0);
                    let mut wd = ht * w as f32 / ph.max(1) as f32;
                    if wd > line {
                        ht *= line / wd;
                        wd = line;
                    }
                    list.pictures.push(crate::display::Picture { rect: [centre - wd / 2.0, 0.0, centre + wd / 2.0, ht], width: w, height: ph, rgba, id: f.id });
                    h = ht;
                }
            }
            FrameKind::Blank => {
                h = avail_height - 2.0;
                // On screen: what the page is, to find and remove it.
                list.signposts.push(Item::Text { text: "(blank page)".into(), at: pt(centre, h / 3.0), size: 2.0, italic: true, bold: false, anchor: 1, id: f.id, angle: 0.0 });
            }
        }
        let boxes = vec![[centre - line / 2.0, 0.0, centre + line / 2.0, h.max(0.5)]];
        let (up, down) = outline(&boxes, 0.0, h.max(0.5));
        (Sys { list, top_ref: 0.0, bot_ref: h.max(0.5), gaps: vec![], up, down, frame: true, bars: (0, 0) }, blank)
    };
    let mut frames: Vec<&Frame> = score.frames.iter().collect();
    frames.sort_by_key(|f| f.at);
    let frame_built: Vec<(Rc<Sys>, bool)> = frames.iter().map(|f| {
        let (s, blank) = frame_sys(f);
        (Rc::new(s), blank)
    }).collect();
    // The systems and frames, in order, of a set of systems; each with
    // whether a page must start at it.
    let entries = |systems: &[(usize, usize)]| -> Vec<(usize, Rc<Sys>, bool)> {
        let mut out: Vec<(usize, Rc<Sys>, bool)> = Vec::new();
        let mut used = vec![false; frames.len()];
        for &(a, b) in systems {
            let start = ms[a].start;
            let mut brk = page_breaks.contains(&a);
            let mut after_blank = false;
            for (fi, f) in frames.iter().enumerate() {
                if used[fi] || f.at > start {
                    continue;
                }
                used[fi] = true;
                let (fs, blank) = &frame_built[fi];
                out.push((a, fs.clone(), brk || *blank || after_blank));
                brk = false;
                after_blank = *blank;
            }
            out.push((a, system_at(a, b), brk || after_blank));
        }
        // Frames at the end (after the last system).
        let mut after_blank = false;
        for (fi, _) in frames.iter().enumerate() {
            if used[fi] {
                continue;
            }
            let (fs, blank) = &frame_built[fi];
            out.push((usize::MAX, fs.clone(), *blank || after_blank));
            after_blank = *blank;
        }
        out
    };
    // What the page breaker sees of them (`Line_details`), in LilyPond's
    // y-up coordinates from the top staff's middle line; the title block
    // first, kept with the first system.
    let title_height = header.map(|(top, bottom)| (bottom - top) as f64);
    let page_lines = |ent: &[(usize, Rc<Sys>, bool)], forces: &[f64]| -> page_breaking::Config {
        let mut lines: Vec<page_breaking::Line> = Vec::new();
        if let Some(h) = title_height {
            let mut t = page_breaking::Line::markup((-h, 0.0), true);
            t.no_page_break = true;
            lines.push(t);
        }
        let mut k = 0;
        for (a, s, brk) in ent {
            if *brk && !lines.is_empty() {
                lines.last_mut().unwrap().page_break = true;
            }
            // (Ink from the outlines; at least the staves themselves.)
            let span = (s.bot_ref - s.top_ref) as f64;
            let shape = (-(span + s.down.max_height().max(0.0)), s.up.max_height().max(0.0));
            if *a == usize::MAX || s.list.staves.is_empty() {
                lines.push(page_breaking::Line::markup(shape, false));
            } else {
                lines.push(page_breaking::Line::system(shape, (-((s.bot_ref - s.top_ref) as f64), 0.0), forces.get(k).copied().unwrap_or(0.0), page.system_gap as f64));
                k += 1;
            }
        }
        page_breaking::Config::new(lines)
    };
    let paper = page_breaking::Paper { page_height: (page.height - 2.0 * page.margin_y) as f64, paper_height: page.height as f64, ragged: page.ragged_bottom, ragged_last: true };
    // Break lines and pages together (LilyPond's optimal page breaker):
    // the movement in chunks between forced page breaks, a line never
    // across a forced line break.
    let (systems, per_page) = if page.bars_per_system > 0 {
        let systems = fixed_systems(ms.len(), &forced, page.bars_per_system);
        let forces: Vec<f64> = systems.iter().map(|&(a, b)| force(a, b)).collect();
        prefetch(&systems);
        let cfg = page_lines(&entries(&systems), &forces);
        (systems, page_breaking::pages_of(&cfg, &paper))
    } else {
        let line_force = |a: usize, b: usize| if forced.iter().any(|&f| a < f && f < b) { f64::INFINITY } else { force(a, b) };
        let mut cuts: Vec<usize> = page_breaks.iter().copied().filter(|&f| f > 0 && f < ms.len()).collect();
        cuts.push(0);
        cuts.push(ms.len());
        cuts.sort();
        cuts.dedup();
        let chunks: Vec<page_breaking::Constrained> = cuts.windows(2).map(|w| page_breaking::Constrained::new(&line_force, w[0], w[1])).collect();
        let breaking = |div: &[usize]| -> Vec<(usize, usize, f64)> { chunks.iter().zip(div).flat_map(|(c, &k)| c.breaking(k)).collect() };
        let (div, per_page) = page_breaking::solve(&chunks, &paper, &mut |div: &[usize]| {
            let lines = breaking(div);
            let systems: Vec<(usize, usize)> = lines.iter().map(|l| (l.0, l.1)).collect();
            let forces: Vec<f64> = lines.iter().map(|l| l.2).collect();
            prefetch(&systems);
            page_lines(&entries(&systems), &forces)
        });
        (breaking(&div).iter().map(|l| (l.0, l.1)).collect(), per_page)
    };
    for &(a, b) in &systems {
        crate::trace!("CHOSEN {a} {b}");
    }
    let ent = entries(&systems);
    let built: Vec<(usize, Sys)> = ent.iter().map(|(a, s, _)| (*a, (**s).clone())).collect();
    // The page ranges over `built` (the title line is not one of them).
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut lo = 0usize;
    for (pi, &c) in per_page.iter().enumerate() {
        let c = if pi == 0 && title_height.is_some() { c.saturating_sub(1) } else { c };
        let hi = (lo + c).min(built.len());
        if hi > lo {
            ranges.push((lo, hi));
        }
        lo = hi;
    }
    if lo < built.len() {
        ranges.push((lo, built.len()));
    }
    if ranges.is_empty() && !built.is_empty() {
        ranges.push((0, built.len()));
    }

    // LilyPond's flexible vertical spacing (`Page_layout_problem`): a
    // spring from each system's (or frame's) reference line to the next's,
    // its least length raised to keep the skylines `padding` apart (the
    // System's `skyline-horizontal-padding` 1 between them sideways), and
    // the springs between each system's staves, all solved together.
    let spec_spring = |basic: f64, min: f64, stretch: Option<f64>| {
        let mut s = Spring::new(basic, min);
        if let Some(st) = stretch {
            s.set_inv_stretch(st);
        }
        s
    };
    let between = |u: &Sys, l: &Sys| {
        let (mut s, padding) = match (u.frame, l.frame) {
            // system-system-spacing
            (false, false) => (spec_spring(12.0, 8.0, Some(60.0)), page.system_gap),
            // markup-system-spacing
            (true, false) => (spec_spring(5.0, 0.0, Some(30.0)), 0.5),
            // score-markup-spacing
            (false, true) => (spec_spring(12.0, 0.0, Some(60.0)), 0.5),
            // markup-markup-spacing
            (true, true) => (spec_spring(1.0, 0.0, None), 0.5),
        };
        let horizon = if u.frame || l.frame { 0.0 } else { 1.0 };
        let d = l.up.distance(&u.down, horizon);
        if d.is_finite() {
            s.ensure_min(d + padding as f64);
        }
        s
    };
    // (Built once: the page breaker asks for the same pairs many times.)
    let between_springs: Vec<Spring> = (0..built.len()).map(|k| if k == 0 { Spring::default() } else { between(&built[k - 1].1, &built[k].1) }).collect();
    let top_spring = |sys: &Sys, first: bool| {
        let above = sys.up.max_height().max(0.0);
        if first && header.is_some() {
            // markup-system-spacing below the title block.
            let mut s = spec_spring(5.0, 0.0, Some(30.0));
            s.ensure_min(above + 0.5);
            s
        } else {
            // top-system-spacing: basic 6, minimum 0, padding 1.
            let mut s = spec_spring(6.0, 0.0, None);
            s.ensure_min(above + 1.0);
            s
        }
    };
    // last-bottom-spacing: basic 1, minimum 0, padding 1, stretch 30.
    let bottom_spring = |sys: &Sys| {
        let mut s = spec_spring(1.0, 0.0, Some(30.0));
        s.ensure_min(sys.down.max_height().max(0.0) + 1.0);
        s
    };
    let avail = page.height - 2.0 * page.margin_y;
    // The springs of systems lo..hi on one page (each system's: the one
    // above it, then those between its staves), and the heights that
    // don't stretch (frames, staves kept as engraved).
    let springs_of = |lo: usize, hi: usize, first: bool| -> (Vec<Spring>, f32) {
        let mut sp = Vec::new();
        let mut fixed = 0.0;
        // Above the title block: top-markup-spacing (basic 4, minimum 0,
        // padding 1), its top the block's reference line; the block's
        // height doesn't stretch.
        if let (true, Some((top, bottom))) = (first, header) {
            let mut s = spec_spring(4.0, 0.0, None);
            s.ensure_min(1.0);
            sp.push(s);
            fixed += bottom - top;
        }
        for k in lo..hi {
            let sys = &built[k].1;
            sp.push(if k == lo { top_spring(sys, first) } else { between_springs[k] });
            if sys.gaps.is_empty() {
                fixed += sys.bot_ref - sys.top_ref;
            }
            sp.extend(sys.gaps.iter().copied());
        }
        sp.push(bottom_spring(&built[hi - 1].1));
        (sp, fixed)
    };
    // (Pages come from the page breaker above.)
    // The force of the page before (the last page is spaced with it).
    let mut last_page_force = 0.0f64;
    let mut page_pos: Vec<Vec<f64>> = Vec::new();
    for (pi, &(lo, hi)) in ranges.iter().enumerate() {
        let (sp, fixed) = springs_of(lo, hi, lo == 0);
        let last = pi + 1 == ranges.len();
        // LilyPond's `solve_rod_spring_problem`: the last page
        // (ragged-last-bottom) takes the force of the page before, where
        // that fits; the others fill the page.
        let room = (avail - fixed) as f64;
        let mut spacer = Spacer::new();
        for s in &sp {
            spacer.add_spring(*s);
        }
        let sol = spacer.solve(room, false);
        let (mut f, fits) = (sol.force, sol.fits);
        if last && spacer.configuration_length(last_page_force) <= room {
            f = last_page_force;
        } else if !last && fits {
            last_page_force = f;
        }
        let mut pos = spacer.positions(f, false);
        // An overfull page: squeezed evenly, the first system staying put.
        let overflow = pos.last().copied().unwrap_or(0.0) - room;
        if !fits && overflow > 1e-6 && pos.len() > 2 {
            let inc = overflow / (pos.len() - 2) as f64;
            for (i, p) in pos.iter_mut().enumerate().skip(2) {
                *p -= (i - 1) as f64 * inc;
            }
        }
        // (The vertical debugger's trace, as LilyPond's `LYVPAGE`.)
        crate::trace!("VPAGE {room:.4} {f:.6} {}", sp.len());
        for (i, s) in sp.iter().enumerate() {
            crate::trace!("VSPRING {i} {:.4} {:.4} {:.4} {:.4} {:.4}", s.ideal(), s.min(), s.inv_stretch(), s.inv_compress(), pos[i + 1] - pos[i]);
        }
        page_pos.push(pos);
    }
    // Systems whose staves the page spreads otherwise than engraved:
    // engraved again so (LilyPond moves the staves), all at once.
    let mut respace: Vec<(usize, Vec<f32>)> = Vec::new();
    for (&(lo, hi), pos) in ranges.iter().zip(&page_pos) {
        let len = |i: usize| (pos[i + 1] - pos[i]) as f32;
        let mut next = usize::from(lo == 0 && header.is_some());
        for (k, (_, sys)) in built.iter().enumerate().take(hi).skip(lo) {
            next += 1;
            let n = sys.gaps.len();
            let want: Vec<f32> = (next..next + n).map(len).collect();
            next += n;
            let has: Vec<f32> = sys.list.staves.windows(2).map(|w| w[1].top - w[0].top).collect();
            if n > 0 && want.iter().zip(&has).any(|(w, h)| (w - h).abs() > 0.01) {
                respace.push((k, want));
            }
        }
    }
    let respaced: HashMap<usize, Sys> = respace
        .iter()
        .map(|(k, _)| *k)
        .zip(par_map(&respace, |(k, want)| {
            let (a, b) = built[*k].1.bars;
            crate::trace!("STAGE respace {a} {b}");
            engraved(a, b, want).list.clone()
        }))
        .map(|(k, list)| {
            let (boxes, top_ref, bot_ref) = measure(&list);
            let (up, down) = outline(&boxes, top_ref, bot_ref);
            (k, Sys { list, top_ref, bot_ref, gaps: vec![], up, down, frame: false, bars: built[k].1.bars })
        })
        .collect();
    for (pi, (&(lo, hi), pos)) in ranges.iter().zip(&page_pos).enumerate() {
        if pi > 0 {
            pages.push(std::mem::replace(&mut cur, new_page()));
        }
        let len = |i: usize| (pos[i + 1] - pos[i]) as f32;
        let mut next = 0;
        let mut y = page.margin_y;
        if let (0, Some((top, bottom))) = (lo, header) {
            // The title block where the page's springs put it.
            let dy = y + len(0) - top;
            for it in &mut cur.items[header_from..] {
                *it = it.clone().translated(0.0, dy);
            }
            y += len(0) + bottom - top;
            next = 1;
        }
        for (k, (_, built_sys)) in built.iter().enumerate().take(hi).skip(lo) {
            y += len(next);
            next += 1 + built_sys.gaps.len();
            let sys = respaced.get(&k).unwrap_or(built_sys);
            let dy = y - sys.top_ref;
            let dx = page.margin_x - opt.margin;
            let sys_index = cur.staves.last().map(|s| s.system + 1).unwrap_or(0);
            cur.items.extend(sys.list.items.iter().cloned().map(|i| i.translated(dx, dy)));
            cur.signposts.extend(sys.list.signposts.iter().cloned().map(|i| i.translated(dx, dy)));
            cur.pictures.extend(sys.list.pictures.iter().cloned().map(|p| p.translated(dx, dy)));
            cur.staves.extend(sys.list.staves.iter().cloned().map(|mut st| {
                st.top += dy;
                st.left += dx;
                st.right += dx;
                st.system = sys_index;
                st
            }));
            cur.columns.extend(sys.list.columns.iter().cloned().map(|mut c| {
                c.x += dx;
                c.system = sys_index;
                c
            }));
            cur.barlines.extend(sys.list.barlines.iter().cloned().map(|mut c| {
                c.x += dx;
                c.system = sys_index;
                c
            }));
            y = dy + sys.bot_ref;
        }
    }
    // (The last page stays ragged at the bottom, as in LilyPond.)
    pages.push(cur);
    // From page 2: the page number in the outer corner of the top margin,
    // and the running header centred (in a part, by default, its
    // instrument, as LilyPond's headers); on every page, the footer.
    let total = pages.len() + page.first_page - 1;
    let fill = |t: &str, n: usize| {
        t.replace("{title}", title)
            .replace("{movement}", &score.title)
            .replace("{composer}", &score.composer)
            .replace("{part}", &score.instrument)
            .replace("{page}", &n.to_string())
            .replace("{pages}", &total.to_string())
            .split(" · ")
            .filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
            .trim()
            .to_string()
    };
    for (k, p) in pages.iter_mut().enumerate() {
        let n = k + page.first_page;
        let footer = fill(&page.footer, n);
        if !(footer.is_empty() || title_page && k == 0) {
            p.items.push(Item::Text { text: footer, at: pt(page.width / 2.0, page.height - page.margin_y * 0.45), size: 1.6, italic: false, bold: false, anchor: 1, id: 0, angle: 0.0 });
        }
        if n < 2 {
            continue;
        }
        if page.page_numbers {
            let (x, anchor) = if n.is_multiple_of(2) { (page.margin_x, 0) } else { (page.width - page.margin_x, 2) };
            p.items.push(Item::Text { text: n.to_string(), at: pt(x, page.margin_y * 0.6), size: 2.0, italic: false, bold: false, anchor, id: 0, angle: 0.0 });
        }
        let running = fill(&page.header, n);
        if !running.is_empty() {
            p.items.push(Item::Text { text: running, at: pt(page.width / 2.0, page.margin_y * 0.6), size: 1.8, italic: true, bold: false, anchor: 1, id: 0, angle: 0.0 });
        }
    }
    // Text boxes placed by hand, on their pages (a page past the last: on
    // the last).
    let last = pages.len().saturating_sub(1);
    for a in &score.annotations {
        let Some(p) = pages.get_mut(a.page.min(last)) else { break };
        for (i, line) in annotation_lines(&a.text, a.width, a.size).into_iter().enumerate() {
            let y = a.y + a.size * (0.8 + ANNOTATION_LEADING * i as f32);
            p.items.push(Item::Text { text: line, at: pt(a.x, y), size: a.size, italic: false, bold: false, anchor: 0, id: a.id, angle: 0.0 });
        }
    }
    // The copyright at the foot of the first page.
    if let (Some(p), false, 1) = (pages.first_mut(), score.copyright.is_empty(), page.first_page) {
        p.items.push(Item::Text { text: score.copyright.clone(), at: pt(page.width / 2.0, page.height - page.margin_y * 0.45), size: 1.6, italic: false, bold: false, anchor: 1, id: ids::COPYRIGHT, angle: 0.0 });
    }
    pages
}

/// Lines of a text box one under another, this many times its size apart.
pub const ANNOTATION_LEADING: f32 = 1.25;

/// A text box's lines: its text wrapped at spaces to `width` (a word
/// longer than that on a line of its own); line breaks kept.
pub fn annotation_lines(text: &str, width: f32, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && crate::display::text_width(&next, size, false) > width {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = next;
            }
        }
        lines.push(line);
    }
    lines
}

/// A text box's height (staff spaces): its lines.
pub fn annotation_height(text: &str, width: f32, size: f32) -> f32 {
    let n = annotation_lines(text, width, size).len().max(1) as f32;
    size * (ANNOTATION_LEADING * (n - 1.0) + 1.1)
}
