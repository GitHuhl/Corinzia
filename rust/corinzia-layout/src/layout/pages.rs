//! Systems and pages: line breaking, and stacking systems onto pages with
//! vertical spacing.
//!
//! Ported from GNU LilyPond (`ly/paper-defaults-init.ly`), Copyright (C)
//! 1997–2026 Han-Wen Nienhuys, Jan Nieuwenhuizen and the LilyPond authors,
//! under the GNU General Public License, version 3 or later (see
//! `THIRD-PARTY-NOTICES.md`).

use super::*;

/// LilyPond's `staff-staff-spacing` padding: the least room between one
/// staff's music and the next staff's, where they overlap horizontally.
pub(super) const STAFF_PADDING: f32 = 1.0;

/// Engraves, then, where the music of neighbouring staves would come closer
/// than `STAFF_PADDING` (lyrics, chord symbols, high or low notes), moves
/// the staves apart and engraves again. As in LilyPond, the skylines are
/// compared column by column, and staves never come closer than
/// `staff_distance` (`basic-distance`).
/// What a system has besides its bars: the next system's change of key or
/// time (shown after its last barline), and which of the score's staves it
/// shows (empty: all).
#[derive(Clone, Default)]
pub(super) struct Extra {
    pub courtesy: Option<Measure>,
    pub orig: Vec<usize>,
}

pub(super) fn engrave_spaced(score: &Score, opt: &Options, ms: Vec<Measure>, notes: Vec<Note>, first: bool, width: Option<f32>) -> DisplayList {
    engrave_with(score, opt, ms, notes, first, width, &Extra::default())
}

fn engrave_with(score: &Score, opt: &Options, ms: Vec<Measure>, notes: Vec<Note>, first: bool, width: Option<f32>, extra: &Extra) -> DisplayList {
    let new = |ms: Vec<Measure>, notes: Vec<Note>| {
        let mut e = Engraver::new(score, opt, ms, notes, first, width);
        e.courtesy = extra.courtesy.clone();
        e.orig = extra.orig.clone();
        e
    };
    let (mut list, mut sky) = new(ms.clone(), notes.clone()).engrave();
    let mut tops: Vec<f32> = (0..sky.len()).map(|p| p as f32 * opt.staff_distance).collect();
    // Spread apart, things placed against the staves (dynamics under a
    // staff, slurs over the next) can land differently: engrave again until
    // no staff needs more room than it has (a few rounds at most).
    for _ in 0..3 {
        let mut want = vec![0.0f32; sky.len()];
        for p in 1..sky.len() {
            let need = sky[p - 1].clearance_above(&sky[p], STAFF_PADDING);
            want[p] = want[p - 1] + need.max(opt.staff_distance).max(tops[p] - tops[p - 1]);
        }
        if want.iter().zip(&tops).all(|(w, t)| (w - t).abs() < 0.01) {
            break;
        }
        tops = want;
        let mut e = new(ms.clone(), notes.clone());
        e.tops = tops.clone();
        (list, sky) = e.engrave();
    }
    list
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
pub(super) fn system(score: &Score, opt: &Options, ms: &[Measure], notes: &[Note], a: usize, b: usize, width: Option<f32>) -> DisplayList {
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
    let ossia = score.parts.iter().any(|p| p.ossia);
    if (opt.hide_empty && a > 0) || ossia {
        let mut shown = if opt.hide_empty && a > 0 { staves_shown(score, &sm, &sn) } else { (0..score.parts.len()).collect() };
        shown.retain(|&p| !score.parts[p].ossia || sn.iter().any(|n| n.part == p && !n.rest));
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
            return engrave_with(&sub, opt, sm, sn, false, width, &Extra { courtesy, orig: shown });
        }
    }
    engrave_with(score, opt, sm, sn, a == 0, width, &Extra { courtesy, orig: vec![] })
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
}

impl Default for PageSpec {
    fn default() -> Self {
        PageSpec { width: 132.3, height: 187.1, margin_x: 8.0, margin_y: 8.0, system_gap: 1.0, first_page: 1, bars_per_system: 0, page_numbers: true, space_pt: 0.0, header: "{part}".into(), footer: String::new(), title_page: false }
    }
}

/// LilyPond's `BAD_SPACING_PENALTY`: a breaking this bad is not one.
const BAD_SPACING: f64 = 1e6;

/// System breaks as LilyPond's optimal page breaker makes them on one
/// page: see `break_range`. `force(a, b)` is the force of a line of bars
/// `a..b` (LilyPond's `get_line_forces`: infinite where it cannot be).
///
/// A system always ends before a bar in `forced`; with `per_system` > 0
/// systems hold that many bars instead (still ending at forced breaks).
pub(super) fn break_systems(n: usize, force: impl Fn(usize, usize) -> f64, forced: &[usize], per_system: usize) -> Vec<(usize, usize)> {
    let mut cuts: Vec<usize> = forced.iter().copied().filter(|&f| f > 0 && f < n).collect();
    cuts.push(0);
    cuts.push(n);
    cuts.sort();
    cuts.dedup();
    let mut out = Vec::new();
    for seg in cuts.windows(2) {
        let (lo, hi) = (seg[0], seg[1]);
        if per_system > 0 {
            let mut a = lo;
            while a < hi {
                let b = (a + per_system).min(hi);
                out.push((a, b));
                a = b;
            }
        } else {
            out.extend(break_range(&force, lo, hi));
        }
    }
    out
}

/// The breaks of bars `lo..hi`, as LilyPond chooses them:
///
/// - For each number of lines, the breaking `Constrained_breaking` finds:
///   least demerits, each line adding its force squared and the square
///   of its change from the line before's (`combine_demerits`; the first
///   line's from none).
/// - Of those, the page breaker (`Optimal_page_breaking::solve`) keeps the
///   one whose lines' forces squared sum least (`finalize_spacing_result`
///   on one page that need not be filled: its page demerits are none),
///   trying fewer lines than the ideal number, then more, until a count
///   is hopeless.
///
/// (On real pages LilyPond also weighs how the systems fill them.)
pub(super) fn break_range(force: &impl Fn(usize, usize) -> f64, lo: usize, hi: usize) -> Vec<(usize, usize)> {
    let n = hi - lo;
    if n == 0 {
        return vec![];
    }
    // Every line that may be: lines[a][b - a - 1], from bar lo + a.
    let mut lines: Vec<Vec<f64>> = vec![vec![f64::INFINITY; n]; n];
    for a in 0..n {
        for b in a + 1..=n {
            let f = force(lo + a, lo + b);
            lines[a][b - a - 1] = f;
            if f.is_infinite() {
                break;
            }
        }
    }
    let line = |a: usize, b: usize| lines[a][b - a - 1];
    // best[k][b]: (demerits, the break before) of the best breaking of
    // bars ..b into k + 1 lines.
    let mut best: Vec<Vec<(f64, usize)>> = Vec::new();
    for k in 0..n {
        let mut row = vec![(f64::INFINITY, 0usize); n + 1];
        for (b, cell) in row.iter_mut().enumerate().skip(k + 1) {
            if k == 0 {
                let f = line(0, b);
                if f.is_finite() {
                    *cell = (2.0 * f * f, 0);
                }
                continue;
            }
            // (LilyPond tries the latest break first and stops at the
            // first line that cannot be.)
            for a in (k..b).rev() {
                let f = line(a, b);
                if f.is_infinite() {
                    break;
                }
                let (prev_dem, prev_a) = best[k - 1][a];
                if prev_dem.is_infinite() {
                    continue;
                }
                let prev_f = line(prev_a, a);
                let dem = prev_dem + f * f + (prev_f - f) * (prev_f - f);
                if dem < cell.0 {
                    *cell = (dem, a);
                }
            }
        }
        best.push(row);
    }
    let breaking = |k: usize| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut b = n;
        for kk in (0..=k).rev() {
            let a = best[kk][b].1;
            out.push((a, b));
            b = a;
        }
        out.reverse();
        out
    };
    // Its lines' forces squared, summed.
    let score = |k: usize| -> f64 {
        if best[k][n].0.is_infinite() {
            return f64::INFINITY;
        }
        breaking(k).iter().map(|&(a, b)| line(a, b).powi(2)).sum()
    };
    let Some(ideal) = (0..n).filter(|&k| best[k][n].0.is_finite()).min_by(|&x, &y| best[x][n].0.total_cmp(&best[y][n].0)) else {
        return vec![(lo, hi)];
    };
    let mut pick = (f64::INFINITY, ideal);
    for k in (0..=ideal).rev() {
        let sc = score(k);
        crate::trace!("BREAKS {} {sc:.6} {}", k + 1, if sc.is_finite() { breaking(k).iter().map(|&(a, b)| format!("{}:{:.6}", lo + b, line(a, b))).collect::<Vec<_>>().join(" ") } else { String::new() });
        if sc < pick.0 {
            pick = (sc, k);
        }
        if sc >= BAD_SPACING {
            break;
        }
    }
    for k in ideal + 1..n {
        let sc = score(k);
        crate::trace!("BREAKS {} {sc:.6} {}", k + 1, if sc.is_finite() { breaking(k).iter().map(|&(a, b)| format!("{}:{:.6}", lo + b, line(a, b))).collect::<Vec<_>>().join(" ") } else { String::new() });
        if sc < pick.0 {
            pick = (sc, k);
        }
        if sc >= BAD_SPACING {
            break;
        }
    }
    crate::trace!("PICK {} {:.6}", pick.1 + 1, pick.0);
    breaking(pick.1).into_iter().map(|(a, b)| (lo + a, lo + b)).collect()
}

/// LilyPond's `indent-default` (paper-defaults-init.ly), in millimetres.
const INDENT_MM: f32 = 15.0;

/// Millimetres per staff space on the page.
fn mm_per_space(page: &PageSpec) -> f32 {
    if page.space_pt > 0.0 { page.space_pt * 25.4 / 72.0 } else { 1.5875 }
}

/// The movement on pages: each page a display list in page coordinates.
pub fn layout_pages(score: &Score, opt: &Options, page: &PageSpec) -> Vec<DisplayList> {
    // LilyPond's `indent` (15 mm) before the first system.
    let opt = &Options { indent: INDENT_MM / mm_per_space(page), ..opt.clone() };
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
    let systems = break_systems(ms.len(), force, &forced, page.bars_per_system);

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
        y += 2.0;
    }
    if title_page {
        pages.push(std::mem::replace(&mut cur, new_page()));
        y = page.margin_y;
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
    struct Sys {
        list: DisplayList,
        boxes: Vec<[f32; 4]>,
        top_ref: f32, // the top staff's middle line, system y
        bot_ref: f32, // the bottom staff's middle line
        y0: f32,      // highest ink
        y1: f32,      // lowest ink
    }
    let built_systems: Vec<(usize, Sys)> = systems
        .iter()
        .map(|&(a, b)| {
            crate::trace!("STAGE system {a} {b}");
            let list = system(score, opt, &ms, &notes, a, b, Some(line + opt.margin));
            let mut boxes: Vec<[f32; 4]> = list.items.iter().map(|it| it.bounds(font)).filter(|r| r.iter().all(|v| v.is_finite())).collect();
            boxes.extend(list.staves.iter().map(|st| [st.left, st.top, st.right, st.top + if st.single { 2.0 } else { 4.0 }]));
            let y0 = boxes.iter().map(|r| r[1]).fold(0.0f32, f32::min);
            let y1 = boxes.iter().map(|r| r[3]).fold(list.height, f32::max);
            let top_ref = list.staves.first().map(|st| st.top + 2.0).unwrap_or(0.0);
            let bot_ref = list.staves.last().map(|st| st.top + 2.0).unwrap_or(top_ref);
            (a, Sys { list, boxes, top_ref, bot_ref, y0, y1 })
        })
        .collect();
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
        (Sys { list, boxes, top_ref: 0.0, bot_ref: h.max(0.5), y0: 0.0, y1: h.max(0.5) }, blank)
    };
    let mut frames: Vec<&Frame> = score.frames.iter().collect();
    frames.sort_by_key(|f| f.at);
    let mut built: Vec<(usize, Sys)> = Vec::new();
    let mut breaks_before: Vec<bool> = Vec::new();
    let mut used = vec![false; frames.len()];
    for (a, sys) in built_systems {
        let start = ms[a].start;
        let mut brk = page_breaks.contains(&a);
        let mut after_blank = false;
        for (fi, f) in frames.iter().enumerate() {
            if used[fi] || f.at > start {
                continue;
            }
            used[fi] = true;
            let (fs, blank) = frame_sys(f);
            built.push((a, fs));
            breaks_before.push(brk || blank || after_blank);
            brk = false;
            after_blank = blank;
        }
        built.push((a, sys));
        breaks_before.push(brk || after_blank);
    }
    // Frames at the end (after the last system).
    let mut after_blank = false;
    for (fi, f) in frames.iter().enumerate() {
        if used[fi] {
            continue;
        }
        let (fs, blank) = frame_sys(f);
        built.push((usize::MAX, fs));
        breaks_before.push(blank || after_blank);
        after_blank = blank;
    }
    // How far apart two systems' reference points must be for their ink to
    // keep `padding` apart where it overlaps horizontally.
    let skyline = |u: &Sys, l: &Sys, padding: f32| -> f32 {
        let mut need = f32::MIN;
        for p in &u.boxes {
            for q in &l.boxes {
                if p[0] < q[2] && q[0] < p[2] {
                    need = need.max((p[3] - u.bot_ref) - (q[1] - l.top_ref) + padding);
                }
            }
        }
        need
    };
    // A spring: (minimum, ideal, stretchability).
    let between = |u: &Sys, l: &Sys| {
        let min = skyline(u, l, page.system_gap).max(8.0);
        (min, min.max(12.0), 60.0)
    };
    let header_bottom = y; // below the title block, first page only
    let top_spring = |sys: &Sys, first: bool| {
        if first && header_bottom > page.margin_y {
            let min = header_bottom + 0.5 - page.margin_y + (sys.top_ref - sys.y0);
            (min, min, 30.0)
        } else {
            let min = (sys.top_ref - sys.y0 + 1.0).max(0.0);
            (min, min.max(6.0), 0.0)
        }
    };
    let bottom_spring = |sys: &Sys| {
        let min = (sys.y1 - sys.bot_ref + 1.0).max(0.0);
        (min, min.max(1.0), 30.0)
    };
    let avail = page.height - 2.0 * page.margin_y;
    // The springs and fixed heights of systems lo..hi on one page.
    let springs_of = |lo: usize, hi: usize, first: bool| -> (Vec<(f32, f32, f32)>, f32) {
        let mut sp = vec![top_spring(&built[lo].1, first)];
        for k in lo + 1..hi {
            sp.push(between(&built[k - 1].1, &built[k].1));
        }
        sp.push(bottom_spring(&built[hi - 1].1));
        let fixed = (lo..hi).map(|k| built[k].1.bot_ref - built[k].1.top_ref).sum::<f32>();
        (sp, fixed)
    };
    // The force that fills `room` (positive: stretched, negative: pressed
    // towards the minima; None: the minima don't fit).
    let force = |sp: &[(f32, f32, f32)], room: f32| -> Option<f32> {
        let min: f32 = sp.iter().map(|s| s.0).sum();
        if min > room + 1e-3 {
            return None;
        }
        let ideal: f32 = sp.iter().map(|s| s.1).sum();
        let stretch: f32 = sp.iter().map(|s| s.2).sum();
        Some(if ideal <= room { if stretch > 0.0 { (room - ideal) / stretch } else { 0.0 } } else { -(ideal - room) / (ideal - min).max(1e-3) })
    };
    let length = |s: (f32, f32, f32), f: f32| if f >= 0.0 { s.1 + f * s.2 } else { s.1 + f * (s.1 - s.0) };
    // Page breaks as LilyPond's optimal page breaker weighs them: each page
    // costs its force squared, stretched or squeezed (the last page only if
    // squeezed: it may stay short), and the cheapest set of pages wins.
    let starts_page = |k: usize| k > 0 && breaks_before[k];
    let n = built.len();
    let fits = |lo: usize, hi: usize| -> Option<f32> {
        if (lo + 1..hi).any(starts_page) {
            return None;
        }
        let (sp, fixed) = springs_of(lo, hi, lo == 0);
        force(&sp, avail - fixed)
    };
    // best[k] = (pages, cost) for systems 0..k, from[k] = where its last page starts.
    let mut best = vec![(usize::MAX, f32::INFINITY); n + 1];
    let mut from = vec![0usize; n + 1];
    best[0] = (0, 0.0);
    for hi in 1..=n {
        for lo in (0..hi).rev() {
            if best[lo].0 == usize::MAX {
                continue;
            }
            let f = match fits(lo, hi) {
                Some(f) => f,
                None if hi - lo == 1 => 0.0, // a system taller than the page
                None => break,
            };
            // The last page may stay short, but not be squeezed for free.
            let cost = if hi == n { f.min(0.0).powi(2) } else { f * f };
            let cand = (best[lo].0 + 1, best[lo].1 + cost);
            if cand.1 < best[hi].1 || cand.1 == best[hi].1 && cand.0 < best[hi].0 {
                best[hi] = cand;
                from[hi] = lo;
            }
            if starts_page(lo) {
                break;
            }
        }
    }
    let mut ranges = Vec::new();
    let mut hi = n;
    while hi > 0 {
        ranges.push((from[hi], hi));
        hi = from[hi];
    }
    ranges.reverse();
    for (pi, &(lo, hi)) in ranges.iter().enumerate() {
        if pi > 0 {
            pages.push(std::mem::replace(&mut cur, new_page()));
        }
        let (sp, fixed) = springs_of(lo, hi, lo == 0);
        let last = pi + 1 == ranges.len();
        // The last page stays ragged at the bottom (ragged-last-bottom),
        // pressed only if it must be.
        let f = force(&sp, avail - fixed).unwrap_or(-1.0);
        let f = if last { f.min(0.0) } else { f };
        let mut y = page.margin_y;
        for (k, idx) in (lo..hi).enumerate() {
            y += length(sp[k], f);
            let sys = &built[idx].1;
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
