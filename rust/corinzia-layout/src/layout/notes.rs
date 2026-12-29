//! Notes, rests, grace notes, tablature and dots: heads, stems, flags, ledger
//! lines and accidentals.
//!
//! Ported from GNU LilyPond (`lily/accidental-placement.cc`,
//! `lily/rest-collision.cc`, `lily/dot-configuration.cc`,
//! `lily/dot-column.cc`), Copyright (C) 1997–2026 Han-Wen Nienhuys, Jan
//! Nieuwenhuizen and the LilyPond authors, under the GNU General Public
//! License, version 3 or later (see `THIRD-PARTY-NOTICES.md`).

use super::*;

/// The rows of a chord's dots, in staff positions (half spaces up from the
/// middle line), as LilyPond's Dot_configuration sets them: one dot per
/// head (at most `chord-dots-limit` 3 more than the chord's span leaves
/// room for), each in a space; when two would meet, the one in the way and
/// those beyond it shift up or down, whichever moves them least (moving
/// down costs a little, moving against `dir`, a voice's side, more).
pub(super) fn dot_rows(positions: &[i32], dir: i32) -> Vec<i32> {
    use std::collections::BTreeMap;
    let mut heads: Vec<i32> = positions.to_vec();
    heads.sort();
    if let (Some(&lo), Some(&hi)) = (heads.first(), heads.last()) {
        let room = ((hi - lo) as usize + 2 + 3) / 2;
        let mut total = heads.len();
        let mut first = 0;
        while total > room {
            if (total - room).is_multiple_of(2) {
                first += 1;
            }
            total -= 1;
        }
        heads = heads[first..first + total].to_vec();
    }
    let on_line = |p: i32| p % 2 == 0;
    // Position -> the head position it belongs to.
    type Cfg = BTreeMap<i32, i32>;
    let badness = |c: &Cfg| -> i32 {
        c.iter()
            .map(|(&p, &o)| {
                let mv = (p - o).signum();
                2 * (p - o) * (p - o) + if dir != 0 && mv != dir { 2 } else if mv != 1 { 1 } else { 0 }
            })
            .sum()
    };
    let shifted = |c: &Cfg, k: i32, d: i32| -> Cfg {
        let mut out = Cfg::new();
        let mut offset = 0;
        let entries: Vec<(i32, i32)> = if d > 0 { c.iter().map(|(&a, &b)| (a, b)).collect() } else { c.iter().rev().map(|(&a, &b)| (a, b)).collect() };
        for (p, o) in entries {
            if p == k {
                let q = if on_line(p) { p + d } else { p + 2 * d };
                offset = 2 * d;
                out.insert(q, o);
            } else {
                if !out.contains_key(&p) {
                    offset = 0;
                }
                out.insert(p + offset, o);
            }
        }
        out
    };
    let remove_collision = |c: &mut Cfg, p: i32| {
        if c.contains_key(&p) {
            let (up, down) = (shifted(c, p, 1), shifted(c, p, -1));
            *c = if badness(&up) < badness(&down) { up } else { down };
        }
    };
    let mut cfg = Cfg::new();
    for p in heads {
        remove_collision(&mut cfg, p);
        cfg.insert(p, p);
        if on_line(p) {
            remove_collision(&mut cfg, p);
        }
    }
    cfg.keys().copied().collect()
}

/// Grace notes are drawn at LilyPond's grace size (font-size -3).
pub(super) const GRACE_SCALE: f32 = 0.707;

/// Cue notes: smaller than normal, larger than graces.
pub(super) const CUE_SCALE: f32 = 0.75;

pub(super) fn place_accidentals(note: &mut Note) {
    const PADDING: f32 = 0.2;
    const RIGHT_PADDING: f32 = 0.15;
    const VERTICAL_FUDGE: f32 = 0.1;
    let font = Font::bravura();
    // Boxes (x0, x1, y0, y1), y down from the middle line, x from the note's x.
    let mut placed: Vec<(f32, f32, f32, f32)> = note
        .heads
        .iter()
        .map(|h| (h.shift - RIGHT_PADDING, h.shift + HEAD_W, -h.pos as f32 * 0.5 - 0.5, -h.pos as f32 * 0.5 + 0.5))
        .collect();
    // The groups: by note name, then split where one octave holds two.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (j, h) in note.heads.iter().enumerate().filter(|(_, h)| h.accidental.is_some()) {
        let name = h.dia.rem_euclid(7);
        match groups.iter_mut().find(|g| g.iter().all(|&k| note.heads[k].dia != h.dia) && note.heads[g[0]].dia.rem_euclid(7) == name) {
            Some(g) => g.push(j),
            None => groups.push(vec![j]),
        }
    }
    if groups.is_empty() {
        return;
    }
    let top = |g: &Vec<usize>, n: &Note| g.iter().map(|&k| n.heads[k].pos).max().unwrap_or(0);
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(top(a, note).cmp(&top(b, note))));
    // Within each size, from the outside in: highest, lowest, next highest…
    let mut order: Vec<Vec<usize>> = Vec::new();
    let mut i = 0;
    while i < groups.len() {
        let mut same: std::collections::VecDeque<Vec<usize>> = groups[i..].iter().take_while(|g| g.len() == groups[i].len()).cloned().collect();
        i += same.len();
        let mut from_top = true;
        while let Some(g) = if from_top { same.pop_back() } else { same.pop_front() } {
            order.push(g);
            from_top = !from_top;
        }
    }
    let mut last_offset = 0.0f32;
    for g in order {
        // The group's boxes with each glyph's right edge at 0.
        // Each glyph as its outline's bands.
        let boxes: Vec<(usize, f32, AccBox)> = g
            .iter()
            .flat_map(|&k| {
                let h = &note.heads[k];
                let gl = h.accidental.unwrap();
                let right = font.bbox(gl).ne.0;
                let y = -h.pos as f32 * 0.5;
                font.outline_bands(gl, 24).into_iter().map(move |(x0, x1, y0, y1)| (k, right, (x0 - right, x1 - right, y - y1, y - y0)))
            })
            .collect();
        let mut offset = f32::INFINITY;
        for &(_, _, (_, bx1, by0, by1)) in &boxes {
            for &(px0, _, py0, py1) in &placed {
                if by0 < py1 + VERTICAL_FUDGE && by1 > py0 - VERTICAL_FUDGE {
                    offset = offset.min(px0 - bx1);
                }
            }
        }
        let offset = if offset.is_finite() { offset - PADDING } else { last_offset };
        for &(k, right, (bx0, bx1, by0, by1)) in &boxes {
            note.heads[k].acc_x = offset - right;
            placed.push((bx0 + offset, bx1 + offset, by0, by1));
        }
        // (A glyph's bands all give it the same place.)
        last_offset = offset;
    }
}

/// A note head that may want ledger lines: its staff, its column
/// (measure and moment), its staff position, its horizontal extent and the
/// extent its ledger lines would have alone.
struct Ledger {
    part: usize,
    col: (usize, Frac),
    pos: i32,
    head: (f32, f32),
    ext: (f32, f32),
    id: u64,
}

/// LedgerLineSpanner `gap` (its default in `ledger-line-spanner.cc`).
const LEDGER_GAP: f32 = 0.1;
/// LedgerLineSpanner `length-fraction` (`define-grobs.scm`): a ledger line
/// reaches past its head by this fraction of the head's width on each side.
pub(super) const LEDGER_LENGTH_FRACTION: f32 = 0.25;

/// One column's heads on one side of a staff (LilyPond's `Ledger_request`).
#[derive(Default)]
struct LedgerRequest {
    max_ledger: Option<(f32, f32)>,
    max_head: Option<(f32, f32)>,
    max_pos: i32,
    heads: Vec<usize>,
}

fn unite(a: Option<(f32, f32)>, b: (f32, f32)) -> Option<(f32, f32)> {
    Some(a.map_or(b, |a| (a.0.min(b.0), a.1.max(b.1))))
}

impl<'a> Engraver<'a> {
    /// Ledger lines, ported from LilyPond's `Ledger_line_spanner::print`:
    /// heads outside the staff are gathered per column and side; between
    /// neighbouring columns the ledgers are cut at the midpoint of the
    /// heads (less half the `gap` each when both go past the first space
    /// beyond the staff); lines at one height in a column are merged.
    fn push_ledgers(&mut self, ls: Vec<Ledger>) {
        // Requests per staff and side, in column order.
        // Keyed by staff, side and column.
        type Key = (usize, i32, (usize, Frac));
        let mut reqs: Vec<(Key, LedgerRequest)> = Vec::new();
        let mut order: Vec<usize> = (0..ls.len()).collect();
        let dir = |p: i32| if p >= 0 { 1 } else { -1 };
        order.sort_by(|&i, &j| (ls[i].part, dir(ls[i].pos), ls[i].col).cmp(&(ls[j].part, dir(ls[j].pos), ls[j].col)));
        for i in order {
            let l = &ls[i];
            let key = (l.part, dir(l.pos), l.col);
            if reqs.last().is_none_or(|r| r.0 != key) {
                reqs.push((key, LedgerRequest::default()));
            }
            let r = &mut reqs.last_mut().unwrap().1;
            r.max_ledger = unite(r.max_ledger, l.ext);
            r.max_head = unite(r.max_head, l.head);
            r.max_pos = if key.1 * l.pos > key.1 * r.max_pos { l.pos } else { r.max_pos };
            r.heads.push(i);
        }
        let outside = |p: i32| p.abs() > 4;
        for k in 1..reqs.len() {
            let (lo, hi) = reqs.split_at_mut(k);
            let (ka, a) = (&lo[k - 1].0, &mut lo[k - 1].1);
            let (kb, b) = (&hi[0].0, &mut hi[0].1);
            // Neighbouring columns on one staff side, on one line.
            if (ka.0, ka.1) != (kb.0, kb.1) || !outside(a.max_pos) || !outside(b.max_pos) {
                continue;
            }
            let (ah, bh) = (a.max_head.unwrap(), b.max_head.unwrap());
            if bh.0 <= ah.0 {
                continue;
            }
            let center = (ah.1 + bh.0) / 2.0;
            let both = outside(a.max_pos - a.max_pos.signum()) && outside(b.max_pos - b.max_pos.signum());
            let half = if both { LEDGER_GAP / 2.0 } else { 0.0 };
            if let Some(m) = a.max_ledger.as_mut() {
                m.1 = m.1.min(center - half);
            }
            if let Some(m) = b.max_ledger.as_mut() {
                m.0 = m.0.max(center + half);
            }
        }
        let t = self.font.defaults.leger_line_thickness;
        for (key, r) in &reqs {
            // Each height's lines in this request, merged where they overlap.
            let mut lines: Vec<(i32, f32, f32, u64)> = Vec::new();
            for &i in &r.heads {
                let l = &ls[i];
                let mut ext = l.ext;
                if let Some(m) = r.max_ledger {
                    ext = (ext.0.max(m.0), ext.1.min(m.1));
                }
                if ext.0 > ext.1 {
                    continue;
                }
                let mut lp = 6 * key.1;
                while key.1 * lp <= key.1 * l.pos {
                    lines.push((lp, ext.0, ext.1, l.id));
                    lp += 2 * key.1;
                }
            }
            lines.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let mut merged: Vec<(i32, f32, f32, u64)> = Vec::with_capacity(lines.len());
            for l in lines {
                match merged.last_mut() {
                    Some(m) if m.0 == l.0 && l.1 <= m.2 => m.2 = m.2.max(l.2),
                    _ => merged.push(l),
                }
            }
            for (lp, x0, x1, id) in merged {
                let y = self.y(key.0, lp);
                self.push(Item::line(x0, y, x1, y, t, id));
            }
        }
    }

    /// Stems (with flags) for unbeamed notes, ledger lines, heads,
    /// accidentals, dots, rests.
    /// A bar repeat's sign or a slash, in place of a rest: one bar's sign
    /// in the middle of each bar; two or four bars' on the barline in the
    /// middle of each group, its count above the staff; a slash on the
    /// middle line for each beat.
    fn draw_bar_style(&mut self, n: &Note, top: f32) {
        let (kind, k) = n.bar_style;
        let mid = top + 2.0;
        let centred = |e: &Self, g: Glyph, x: f32| {
            let b = e.font.bbox(g);
            (x - (b.sw.0 + b.ne.0) / 2.0, mid + (b.ne.1 + b.sw.1) / 2.0)
        };
        match kind {
            8 => {
                let (x, y) = centred(self, Glyph::NoteheadSlash, n.x + HEAD_W / 2.0);
                self.push(Item::glyph(Glyph::NoteheadSlash, x, y, n.id));
            }
            1 => {
                let m = &self.ms[n.measure];
                let (x, y) = centred(self, Glyph::Repeat1Bar, (m.x0 + m.x1) / 2.0);
                self.push(Item::glyph(Glyph::Repeat1Bar, x, y, n.id));
            }
            group => {
                // On the barline halfway through each group of bars.
                let half = group as u16 / 2;
                if k % group as u16 != half {
                    return;
                }
                let g = if group == 4 { Glyph::Repeat4Bars } else { Glyph::Repeat2Bars };
                let bar = self.ms[n.measure].x0;
                let (x, y) = centred(self, g, bar);
                self.push(Item::glyph(g, x, y, n.id));
                let digit = Glyph::TimeSigDigit(group);
                let (dx, _) = centred(self, digit, bar);
                self.push(Item::glyph(digit, dx, top - 1.6, n.id));
            }
        }
    }

    pub(super) fn draw_notes(&mut self) {
        let d = self.font.defaults;
        let st = d.stem_thickness;
        let mut ledgers: Vec<Ledger> = Vec::new();
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            let top = self.top(n.part);
            let s = if n.art & art::CUE != 0 { CUE_SCALE } else { 1.0 };
            if n.rest && n.bar_style.0 != 0 {
                self.draw_bar_style(&n, top);
                continue;
            }
            if n.rest {
                let g = rest_glyph(n.value.base);
                let poly = self.notes.iter().any(|o| o.part == n.part && o.measure == n.measure && o.voice != n.voice && !o.whole_bar);
                // A whole rest hangs from the fourth line; the others sit
                // on the middle line (a breve's up to the fourth, a
                // longa's from the second to the fourth).
                let mut y = if n.value.base == 1 { top + 1.0 } else { top + 2.0 };
                if poly {
                    let up = n.voice % 2 == 1;
                    y += if up { -2.0 } else { 2.0 };
                    // LilyPond's RestCollision: clear of the other voices'
                    // notes at this moment by 0.75, moved in half spaces
                    // (whole spaces within the staff, so it stays on its line).
                    let b = self.font.bbox(g);
                    let (r_top, r_bottom) = (y - b.ne.1 * s, y - b.sw.1 * s);
                    let heads = self.notes.iter().filter(|o| o.part == n.part && o.voice != n.voice && !o.rest && o.start == n.start).flat_map(|o| o.heads.iter().map(move |h| (o.part, h.pos)));
                    let (mut n_top, mut n_bottom) = (f32::MAX, f32::MIN);
                    for (p, pos) in heads {
                        let hy = self.y(p, pos);
                        (n_top, n_bottom) = (n_top.min(hy - 0.5), n_bottom.max(hy + 0.5));
                    }
                    if n_top < f32::MAX {
                        let need = if up { (r_bottom - n_top + 0.75).max(0.0) } else { (n_bottom - r_top + 0.75).max(0.0) };
                        let mut steps = (need / 0.5).ceil() as i32;
                        let pos_after = -((y - top - 2.0) * 2.0) as i32 + if up { steps } else { -steps };
                        if (-5..=5).contains(&pos_after) {
                            steps = (steps as f32 / 2.0).ceil() as i32 * 2;
                        }
                        y += if up { -0.5 } else { 0.5 } * steps as f32;
                    } else if let Some(o) = self.notes.iter().find(|o| o.part == n.part && o.voice != n.voice && o.rest && o.start == n.start && (o.voice % 2 == 1) != up) {
                        // Only rests here (LilyPond's rest-against-rest case):
                        // where the upper voice's rest and the lower's overlap,
                        // the lower moves down by half the overlap, the upper
                        // up by the rest, in whole spaces.
                        let og = rest_glyph(o.value.base);
                        let ob = self.font.bbox(og);
                        let oy = (if o.value.base == 1 { top + 1.0 } else { top + 2.0 }) + if up { 2.0 } else { -2.0 };
                        let (up_bottom, down_top) = if up { (r_bottom, oy - ob.ne.1) } else { (oy - ob.sw.1, r_top) };
                        let mut diff = up_bottom - down_top;
                        if diff > 0.0 {
                            let down = (diff / 2.0).ceil();
                            diff -= down;
                            if !up {
                                y += down;
                            } else if diff > 0.0 {
                                y -= diff.ceil();
                            }
                        }
                    }
                }
                if n.whole_bar && self.ms[n.measure].multi > 1 {
                    // `Multi_measure_rest::symbol_stencil`: over `expand-limit`
                    // (10) bars an H-bar across 0.7 of the bar's room; up to it,
                    // church rests (`church_rest`), the count above.
                    let m = self.ms[n.measure].clone();
                    let (x0, x1) = (m.x0, m.x1);
                    let space = x1 - x0;
                    let mid = top + 2.0;
                    let slt = self.font.defaults.staff_line_thickness;
                    if m.multi > 10 {
                        // `big_rest`: thick-thickness 6.6, hair-thickness 2.0.
                        let padding = 0.15 * space;
                        let (a, b) = (x0 + padding, x1 - padding);
                        let y = slt * 6.6 / 2.0;
                        let yt = 2.0 * slt;
                        self.push(Item::Quad { p: [pt(a + yt, mid - y), pt(b - yt, mid - y), pt(b - yt, mid + y), pt(a + yt, mid + y)], id: n.id });
                        for xs in [a + yt / 2.0, b - yt / 2.0] {
                            self.push(Item::line(xs, mid - 1.0, xs, mid + 1.0, yt, n.id));
                        }
                    } else {
                        // The bar's length in wholes picks the rest per bar
                        // (`calc_measure_duration_log` over usable logs −3..0),
                        // then the symbols from the longest down.
                        let bar = m.len.num as f64 / m.len.den as f64 / m.multi as f64; // (len spans every bar it stands for)
                        let mdl = (-3..=0).filter(|&l: &i32| bar >= 2f64.powi(-l)).min().unwrap_or(0);
                        let mut left = m.multi as f64 * 2f64.powi(-mdl);
                        let mut dl = -3;
                        let mut syms: Vec<(Glyph, f32)> = Vec::new();
                        while left > 0.0 && dl <= 0 {
                            let d = 2f64.powi(-dl);
                            if left < d {
                                dl += 1;
                                continue;
                            }
                            left -= d;
                            // Whole rests hang from the fourth line; longer ones
                            // stand on the middle line (`Rest::staff_position_internal`).
                            let g = match dl { -3 => Glyph::RestMaxima, -2 => Glyph::RestLonga, -1 => Glyph::RestDoubleWhole, _ => Glyph::RestWhole };
                            syms.push((g, if dl == 0 { top + 1.0 } else { mid }));
                        }
                        let widths: Vec<f32> = syms.iter().map(|(g, _)| self.width(*g)).collect();
                        let total: f32 = widths.iter().sum();
                        let count = syms.len() as f32;
                        let mut inner = (space - total) / (2.0 * 1.5 + (count - 1.0));
                        if inner < 0.0 {
                            inner = 1.0;
                        }
                        inner = inner.min(8.0); // max-symbol-separation
                        let mut x = x0 + (space - total - inner * (count - 1.0)) / 2.0;
                        for ((g, y), w) in syms.into_iter().zip(widths) {
                            self.push(Item::glyph(g, x, y, n.id));
                            x += w + inner;
                        }
                    }
                    let (a, b) = (x0, x1);
                    let digits: Vec<Glyph> = m.multi.to_string().bytes().map(|c| Glyph::TimeSigDigit(c - b'0')).collect();
                    let w: f32 = digits.iter().map(|&g| self.width(g)).sum();
                    let mut dx = (a + b) / 2.0 - w / 2.0;
                    for g in digits {
                        // Digits stand on their middle: one above the top line.
                        self.push(Item::glyph(g, dx, top - 1.6, n.id));
                        dx += self.width(g);
                    }
                    continue;
                }
                let x = if n.whole_bar {
                    let m = &self.ms[n.measure];
                    (m.x0 + m.x1) / 2.0 - self.width(g) / 2.0
                } else {
                    n.x
                };
                self.push(Item::glyph_scaled(g, x, y, s, n.id));
                if n.value.base > 1 || !n.whole_bar {
                    self.dots(&n, x + self.width(g), &[1]);
                }
                continue;
            }
            let hg = n.head_glyph();
            for h in &n.heads {
                let x = n.x + h.shift * s;
                let y = self.y(n.part, h.pos);
                // Ledger lines a quarter of the head's width past it on
                // each side (`length-fraction`); drawn once all are
                // known: see `push_ledgers`.
                let hb = self.font.bbox(shaped_head(hg, h.shape));
                let (hl, hr) = (x + hb.sw.0 * s, x + hb.ne.0 * s);
                if h.pos.abs() > 4 {
                    let ext = LEDGER_LENGTH_FRACTION * (hr - hl);
                    ledgers.push(Ledger { part: n.part, col: (n.measure, n.start), pos: h.pos, head: (hl, hr), ext: (hl - ext, hr + ext), id: n.id });
                }
                self.push(Item::glyph_scaled(shaped_head(hg, h.shape), x, y, s, h.id));
                if let Some(a) = h.accidental {
                    self.push(Item::glyph_scaled(a, n.x + h.acc_x + self.width(a) * (1.0 - s), y, s, h.id));
                }
            }
            let right = n.x + self.width(hg) * s + n.heads.iter().map(|h| h.shift.max(0.0)).fold(0.0f32, f32::max);
            let positions: Vec<i32> = n.heads.iter().map(|h| h.pos).collect();
            self.dots(&n, right, &positions);
            if !n.has_stem() {
                continue;
            }
            let (lo, hi) = (n.heads[0].pos, n.heads[n.heads.len() - 1].pos);
            let (stem_x, from, mut to) = if n.value.base == -1 {
                // A longa: its stem at the square head's right edge, up or
                // down (as modern editions print it).
                let x = n.x + self.width(hg) * s - st / 2.0;
                if n.stem_up { (x, self.y(n.part, lo), self.y(n.part, hi) - 3.5 * s) } else { (x, self.y(n.part, hi), self.y(n.part, lo) + 3.5 * s) }
            } else if n.stem_up {
                let a = self.font.anchor(Glyph::NoteheadBlack, "stemUpSE").unwrap_or((HEAD_W, 0.168));
                (n.x + a.0 * s - st / 2.0, self.y(n.part, lo) - a.1 * s, self.y(n.part, hi) - 3.5 * s)
            } else {
                let a = self.font.anchor(Glyph::NoteheadBlack, "stemDownNW").unwrap_or((0.0, -0.168));
                (n.x + a.0 * s + st / 2.0, self.y(n.part, hi) - a.1 * s, self.y(n.part, lo) + 3.5 * s)
            };
            // `Stem::internal_calc_stem_end_position` (in half spaces from
            // the middle line): `details.lengths` by duration, shortened
            // gradually for stems pointing out of the staff (`stem-shorten`),
            // reaching the middle line at least.
            if n.value.base != -1 && !n.beamed {
                let durlog = (n.value.base.max(1) as f32).log2().round() as usize;
                let lengths = [3.5f32, 3.5, 3.5, 4.25, 5.0, 6.0, 7.0, 8.0, 9.0];
                let shortens = [1.0f32, 0.5, 0.25];
                let dir = if n.stem_up { 1.0f32 } else { -1.0 };
                let hp = if n.stem_up { hi as f32 } else { lo as f32 };
                let mut length = 2.0 * lengths[durlog.saturating_sub(2).min(lengths.len() - 1)];
                if dir * hp >= 0.0 {
                    let shorten_property = 2.0 * shortens[durlog.saturating_sub(2).min(shortens.len() - 1)];
                    let quarter = 2.0 * lengths[0];
                    let staff_rad = 2.0; // (line-count − 1) / 2
                    let step = (shorten_property / 6.0).clamp(0.25, 0.5);
                    let which = (quarter - 2.0 * staff_rad - 2.0).min(1.0) + hp.abs();
                    length -= (step * which).max(0.0).min(shorten_property);
                }
                length *= s; // length-fraction (cue and grace sizes)
                // Room for a tremolo (`stem.cc`, after the shortening):
                // its height at slope 0.35, in half spaces, and more for flags.
                if n.art & art::TREMOLO != 0 {
                    let (strokes, tr) = (n.strokes.max(1) as f32, 0.81f32);
                    let flag = durlog >= 3;
                    let width = if n.stem_up && flag { 1.0 } else { 1.5 };
                    let rect = n.stem_up && flag;
                    let one = if rect { let a = 0.35f32.atan(); width * a.sin() + 0.48 * a.cos() } else { 0.48 + 0.35 * width };
                    let vertical = (strokes - 1.0) * tr + one;
                    let mut minlen = 1.0 + 2.0 * vertical;
                    if flag {
                        minlen += 2.0 * (durlog as f32 - 1.5) * tr;
                        if n.stem_up {
                            minlen += tr;
                        }
                    }
                    length = length.max(minlen + 1.0);
                }
                let mut end = hp + dir * length;
                if s == 1.0 && dir * end < 0.0 {
                    end = 0.0; // no-stem-extend unset: to the middle line
                }
                to = self.y(n.part, 0) - end * 0.5;
            }
            self.notes[i].stem_x = stem_x;
            self.notes[i].stem_end = to;
            if n.beamed {
                continue; // drawn with the beam
            }
            self.push(Item::line(stem_x, from, stem_x, to, st, n.id));
            if n.beams() > 0 {
                let f = flag_glyph(n.value.base, n.stem_up);
                self.push(Item::glyph_scaled(f, stem_x - st / 2.0, to, s, n.id));
            }
        }
        self.push_ledgers(ledgers);
    }

    /// Grace notes: small heads left of their note (and its accidentals),
    /// stems up (down in voices 2 and 4), a flag each or one beam over a
    /// group, a slash through the first stem of an acciaccatura.
    pub(super) fn draw_graces(&mut self) {
        let d = self.font.defaults;
        let s = GRACE_SCALE;
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            if n.graces.is_empty() {
                continue;
            }
            let up = n.voice % 2 == 1;
            let offsets = self.grace_offsets(&n);
            let st = d.stem_thickness * s.max(0.8);
            let head_w = HEAD_W * s;
            // (stem x, attach y, natural tip y) per grace.
            let mut stems: Vec<(f32, f32, f32)> = Vec::new();
            for (g, &dx) in n.graces.iter().zip(&offsets) {
                let hx = n.x + dx;
                for h in &g.heads {
                    let y = self.y(n.part, h.pos);
                    let ext = LEDGER_LENGTH_FRACTION * head_w;
                    let mut lp = 6;
                    while lp <= h.pos {
                        let ly = self.y(n.part, lp);
                        self.push(Item::line(hx - ext, ly, hx + head_w + ext, ly, d.leger_line_thickness, h.id));
                        lp += 2;
                    }
                    let mut lp = -6;
                    while lp >= h.pos {
                        let ly = self.y(n.part, lp);
                        self.push(Item::line(hx - ext, ly, hx + head_w + ext, ly, d.leger_line_thickness, h.id));
                        lp -= 2;
                    }
                    self.push(Item::glyph_scaled(Glyph::NoteheadBlack, hx, y, s, h.id));
                    if let Some(a) = h.accidental {
                        self.push(Item::glyph_scaled(a, hx - self.width(a) * s - 0.1, y, s, h.id));
                    }
                }
                let (lo, hi) = (g.heads[0].pos, g.heads[g.heads.len() - 1].pos);
                let stem = 3.5 * s;
                let (sx, attach, tip) = if up {
                    (hx + head_w - st / 2.0, self.y(n.part, lo) - 0.12, self.y(n.part, hi) - stem)
                } else {
                    (hx + st / 2.0, self.y(n.part, hi) + 0.12, self.y(n.part, lo) + stem)
                };
                stems.push((sx, attach, tip));
            }
            let beamed = n.graces.len() > 1;
            let beams = |base: u8| match base {
                0..=8 => 1,
                16 => 2,
                32 => 3,
                _ => 4,
            };
            if beamed {
                // A straight beam from the first tip to the last, moved out
                // until every stem is long enough.
                let (x0, x1) = (stems[0].0, stems[stems.len() - 1].0);
                let (mut y0, mut y1) = (stems[0].2, stems[stems.len() - 1].2);
                let slope = ((y1 - y0) / (x1 - x0).max(0.1)).clamp(-0.25, 0.25);
                y1 = y0 + slope * (x1 - x0);
                let need = stems
                    .iter()
                    .map(|&(sx, _, tip)| {
                        let at = y0 + slope * (sx - x0);
                        if up { at - tip } else { tip - at }
                    })
                    .fold(0.0f32, f32::max);
                if up {
                    y0 -= need;
                    y1 -= need;
                } else {
                    y0 += need;
                    y1 += need;
                }
                let at = |sx: f32| y0 + (y1 - y0) * (sx - x0) / (x1 - x0).max(0.1);
                for (k, &(sx, attach, _)) in stems.iter().enumerate() {
                    self.push(Item::line(sx, attach, sx, at(sx), st, n.graces[k].id));
                }
                let bt = d.beam_thickness * s;
                let gap = (d.beam_spacing + d.beam_thickness) * s;
                let id = n.graces[0].id;
                for b in 0..beams(n.graces.iter().map(|g| g.base).min().unwrap_or(8)) {
                    let off = b as f32 * gap * if up { 1.0 } else { -1.0 };
                    let (a, c) = (at(x0 - st / 2.0) + off, at(x1 + st / 2.0) + off);
                    let th = if up { bt } else { -bt };
                    self.push(Item::Quad { p: [pt(x0 - st / 2.0, a), pt(x1 + st / 2.0, c), pt(x1 + st / 2.0, c + th), pt(x0 - st / 2.0, a + th)], id });
                }
                if n.graces[0].slash {
                    let (sx, _, _) = stems[0];
                    let y = at(sx) + if up { 1.1 } else { -1.1 };
                    self.push(Item::line(sx - 0.55, y + if up { 0.45 } else { -0.45 }, sx + 0.75, y - if up { 0.45 } else { -0.45 }, st * 1.1, id));
                }
            } else {
                let (sx, attach, tip) = stems[0];
                let g = &n.graces[0];
                self.push(Item::line(sx, attach, sx, tip, st, g.id));
                let f = flag_glyph(g.base as i64, up);
                self.push(Item::glyph_scaled(f, sx - st / 2.0, tip, s, g.id));
                if g.slash {
                    let y = tip + if up { 1.0 } else { -1.0 };
                    self.push(Item::line(sx - 0.5, y + if up { 0.45 } else { -0.45 }, sx + 0.8, y - if up { 0.5 } else { -0.5 }, st * 1.1, g.id));
                }
            }
        }
    }

    /// Tablature under the staves of fretted instruments: a line per string
    /// (1.5 spaces apart, the highest on top), "TAB" at the start, and each
    /// note's fret on its string, the line broken around the number.
    pub(super) fn draw_tabs(&mut self) {
        const LINE_GAP: f32 = 1.5;
        const FRET_SIZE: f32 = 1.7;
        for part in 0..self.score.parts.len() {
            let tuning = self.score.parts[part].tab.clone();
            if tuning.is_empty() {
                continue;
            }
            let strings = tuning.len();
            let top = self.top(part);
            // Below the staff's lowest note or stem.
            let deep = self
                .notes
                .iter()
                .filter(|n| n.part == part && !n.rest)
                .map(|n| {
                    let low = self.y(part, n.heads[0].pos) + 0.5;
                    if n.has_stem() && !n.stem_up { low.max(n.stem_end) } else { low }
                })
                .fold(top + 4.0, f32::max);
            let tab_top = (top + 4.0 + 3.0).max(deep + 2.0);
            let line_y = |k: usize| tab_top + (strings - 1 - k) as f32 * LINE_GAP; // k: string, lowest 0
            // Frets: each head on its chosen string, else as
            // `tab::assign` places it. A head no string can play is shown
            // as "?" on the nearest string, never left out.
            let capo = self.score.parts[part].capo;
            let mut gaps: Vec<Vec<(f32, f32)>> = vec![Vec::new(); strings];
            let mut frets: Vec<(String, f32, f32, u64)> = Vec::new();
            for n in self.notes.iter().filter(|n| n.part == part && !n.rest && n.first) {
                let event = self.score.parts[part].voices.iter().find(|v| v.index == n.voice).and_then(|v| v.events.iter().find(|e| e.id == n.id || e.pitches.first().is_some_and(|p| n.heads.iter().any(|h| h.id == p.id))));
                let heads: Vec<_> = n.heads.iter().filter(|h| !h.tied_in).collect();
                const SEMIS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
                let keys: Vec<i32> = heads.iter().map(|h| (h.dia.div_euclid(7) + 1) * 12 + SEMIS[h.dia.rem_euclid(7) as usize] + h.alter as i32).collect();
                let forced: Vec<u8> = heads
                    .iter()
                    .map(|h| event.and_then(|e| e.pitches.iter().position(|p| p.id == h.id).and_then(|j| e.strings.get(j).copied())).unwrap_or(0))
                    .collect();
                let placed = corinzia_score::tab::assign(&keys, &forced, &tuning, capo);
                // Top head first.
                for (j, h) in heads.iter().enumerate().rev() {
                    let (k, text) = match placed[j] {
                        Some(p) => (strings - p.string as usize, p.fret.to_string()),
                        None => {
                            // The nearest string by its range.
                            let k = (0..strings).min_by_key(|&k| (keys[j] - (tuning[k] as i32 + capo as i32 + 12)).abs()).unwrap_or(0);
                            (k, "?".to_string())
                        }
                    };
                    let x = n.x + HEAD_W / 2.0;
                    let half = 0.45 * text.len() as f32 * FRET_SIZE / 1.7 + 0.15;
                    gaps[k].push((x - half, x + half));
                    frets.push((text, x, line_y(k), h.id));
                }
            }
            let staves: Vec<(f32, f32)> = self.out.staves.iter().filter(|s| s.part == part).map(|s| (s.left, s.right)).collect();
            let lw = self.font.defaults.staff_line_thickness;
            for (left, right) in staves {
                for (k, g) in gaps.iter_mut().enumerate() {
                    g.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let y = line_y(k);
                    let mut x = left;
                    for &(a, b) in g.iter() {
                        if a > x {
                            self.push(Item::line(x, y, a.min(right), y, lw, 0));
                        }
                        x = x.max(b);
                    }
                    if x < right {
                        self.push(Item::line(x, y, right, y, lw, 0));
                    }
                }
                self.push(Item::line(left, tab_top, left, line_y(0), self.font.defaults.thin_barline_thickness, 0));
                let bars: Vec<f32> = self.ms.iter().map(|m| m.x1).filter(|&x| x > left + 1.0 && x <= right + 0.01).collect();
                for x in bars {
                    self.push(Item::line(x, tab_top, x, line_y(0), self.font.defaults.thin_barline_thickness, 0));
                }
                let clef = if strings <= 4 { Glyph::TabClef4 } else { Glyph::TabClef6 };
                self.push(Item::glyph(clef, left + 1.0, (tab_top + line_y(0)) / 2.0, 0));
            }
            for (fret, x, y, id) in frets {
                self.push(Item::Text { text: fret, at: pt(x, y + 0.55), size: FRET_SIZE, italic: false, bold: false, anchor: 1, id, angle: 0.0 });
            }
        }
    }

    pub(super) fn dots(&mut self, n: &Note, right: f32, positions: &[i32]) {
        if n.value.dots == 0 {
            return;
        }
        let rows = if n.rest {
            positions.first().map(|&p| vec![p]).unwrap_or_default()
        } else {
            // A voice in polyphony prefers its own side (Dots.direction).
            let poly = self.notes.iter().any(|o| o.part == n.part && o.measure == n.measure && o.voice != n.voice && !o.whole_bar);
            let dir = if !poly { 0 } else if n.voice.is_multiple_of(2) { -1 } else { 1 };
            dot_rows(positions, dir)
        };
        for dp in rows {
            for k in 0..n.value.dots {
                let x = right + 0.25 + k as f32 * 0.5;
                let y = if n.rest { self.top(n.part) + 1.5 } else { self.y(n.part, dp) };
                self.push(Item::glyph(Glyph::Dot, x, y, n.id));
            }
        }
    }
}

// ------------------------------------------------------- note collisions --
// LilyPond's NoteCollision (`lily/note-collision.cc`: `check_meshing_chords`,
// `automatic_shift`, `calc_positioning_done`; GPL-3.0-or-later): the note
// columns of several voices on a staff at one time, up-stem and down-stem,
// either share their heads (merged) or move apart, the amount by how their
// heads meet.

/// `note-collision-threshold`: heads this close (staff positions) collide.
const COLLISION_THRESHOLD: i32 = 1;

impl Engraver<'_> {
    /// Each note's `col_shift`: how far right of its column it goes, clear
    /// of the other voices' notes at the same time on its staff.
    pub(super) fn note_collisions(&mut self) {
        let mut groups: std::collections::BTreeMap<(usize, Frac), Vec<usize>> = Default::default();
        for (i, n) in self.notes.iter().enumerate() {
            if !n.rest && !n.whole_bar && !n.heads.is_empty() {
                groups.entry((n.part, n.start)).or_default().push(i);
            }
        }
        for (_, g) in groups {
            if g.len() < 2 {
                continue;
            }
            // The clash groups: up-stem and down-stem columns, by voice.
            let mut by_dir = [Vec::new(), Vec::new()]; // [up, down]
            for &i in &g {
                by_dir[if self.notes[i].stem_up { 0 } else { 1 }].push(i);
            }
            for d in &mut by_dir {
                d.sort_by_key(|&i| self.notes[i].voice);
                d.dedup_by_key(|i| self.notes[*i].voice);
            }
            let [up, down] = &by_dir;
            let inner = if !up.is_empty() && !down.is_empty() { self.meshing(up[0], down[0]) } else { 0.0 };
            // (Each column's head positions, widened by one either side.)
            let extent = |i: usize| {
                let n = &self.notes[i];
                let lo = n.heads.iter().map(|h| h.pos).min().unwrap_or(0);
                let hi = n.heads.iter().map(|h| h.pos).max().unwrap_or(0);
                (lo - 1, hi + 1)
            };
            let union = |list: &[usize]| list.iter().map(|&i| extent(i)).fold((i32::MAX, i32::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)));
            let mut amounts: Vec<(usize, f32)> = Vec::new();
            for (k, (list, sign)) in [(up, 1.0f32), (down, -1.0f32)].into_iter().enumerate() {
                let other = if k == 0 { down } else { up };
                let mut offset = inner;
                for (j, &i) in list.iter().enumerate() {
                    if j > 0 {
                        // Further voices of a direction: clear the one before
                        // (no `horizontal-shift` set by hand here).
                        let (e, prev) = (extent(i), extent(list[j - 1]));
                        let d = sign as i32;
                        let side = |e: (i32, i32), dir: i32| if dir > 0 { e.1 } else { e.0 };
                        if e.1 > prev.0 && e.0 < prev.1 {
                            offset += 1.0;
                        } else if d * side(e, -d) >= d * side(prev, d) {
                            offset += if self.notes[list[j - 1]].has_stem() { 1.0 } else { 0.5 };
                        } else if self.notes[i].has_stem() {
                            offset += 0.5;
                        }
                        if !other.is_empty() {
                            let ou = union(other);
                            if d * side(e, -d) < d * side(ou, -d * -1) {
                                offset = offset.max(0.5);
                            }
                            let o0 = extent(other[0]);
                            if e.1 > o0.0 && e.0 < o0.1 {
                                offset = offset.max(1.0);
                            }
                        }
                    }
                    amounts.push((i, sign * offset));
                }
            }
            // In heads' widths (the down-stem column's when there is one),
            // the leftmost at the column.
            let wid = down.first().or(up.first()).map_or(HEAD_W, |&i| self.width(self.notes[i].head_glyph()));
            let left_most = amounts.iter().map(|a| a.1 * wid).fold(0.0f32, f32::min);
            for (i, a) in amounts {
                self.notes[i].col_shift = a * wid - left_most;
            }
        }
    }

    /// `check_meshing_chords`: how far the up-stem column moves right of
    /// the down-stem one, in head widths (negative: the down-stem one moves
    /// right); 0 when their heads merge or do not meet.
    fn meshing(&self, up: usize, down: usize) -> f32 {
        let (nu, nd) = (&self.notes[up], &self.notes[down]);
        let positions = |n: &Note, filtered: bool| {
            // Filtered: without the heads set off to the stem's other side.
            let mut v: Vec<i32> = n.heads.iter().filter(|h| !filtered || h.shift.abs() < 1e-3).map(|h| h.pos).collect();
            v.sort();
            v
        };
        let (ups, dps) = (positions(nu, false), positions(nd, false));
        let t = COLLISION_THRESHOLD;
        if ups.is_empty() || dps.is_empty() || ups[0] > dps[dps.len() - 1] + t {
            return 0.0;
        }
        let last = |v: &Vec<i32>| v[v.len() - 1];
        let mut touch = ups[0] >= last(&dps) && (dps.len() < 2 || ups[0] > dps[dps.len() - 2] + t) && (ups.len() < 2 || ups[1] > last(&dps) + t);
        let (ups, dps) = (positions(nu, true), positions(nd, true));
        let mut merge = !ups.is_empty() && !dps.is_empty() && ups[0] >= dps[0] && last(&ups) >= last(&dps);
        // (Duration logs: whole 0, half 1, quarter 2…)
        let log = |n: &Note| match n.value.base {
            -1 => -2,
            0 => -1,
            b => (b as f32).log2().round() as i32,
        };
        let (up_ball, down_ball) = (log(nu), log(nd));
        // Whole notes (and longer) never merge; nor differently dotted or
        // headed notes; nor a half note with a quarter.
        if up_ball <= 0 || down_ball <= 0 || nu.value.dots != nd.value.dots || up_ball != down_ball || (up_ball.min(down_ball) == 1 && up_ball.max(down_ball) == 2) {
            merge = false;
        }
        let (mut close_half, mut distant_half, mut full) = (false, false, false);
        let (mut i, mut j) = (0, 0);
        while i < ups.len() && j < dps.len() {
            if ups[i] == dps[j] {
                full = true;
            } else if (ups[i] - dps[j]).abs() <= t {
                merge = false;
                if ups[i] > dps[j] {
                    close_half = true;
                } else {
                    distant_half = true;
                }
            } else if (ups[i] > dps[0] && ups[i] < last(&dps)) || (dps[j] > ups[0] && dps[j] < last(&ups)) {
                merge = false;
            }
            match ups[i].cmp(&dps[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    i += 1;
                    j += 1;
                }
            }
        }
        full = full || (close_half && distant_half) || (distant_half && (up_ball <= 0 || down_ball <= 0));
        // Up-stem usually goes right; touching chords align their stems;
        // dotted heads go right (`prefer-dotted-right`).
        let mut shift = 1.0f32;
        let mut stem_to_stem = false;
        let (up_dots, down_dots) = (nu.value.dots, nd.value.dots);
        if (full || close_half || distant_half) && up_dots < down_dots {
            shift = -1.0;
            if !touch {
                stem_to_stem = true;
            }
        } else if touch {
            let on_line = ups[0] % 2 == 0;
            if (full || !on_line) && up_dots > down_dots {
                touch = false;
            } else {
                shift = -1.0;
            }
        }
        if merge {
            return 0.0;
        }
        shift *= if stem_to_stem {
            0.65
        } else if touch {
            0.5
        } else if close_half {
            0.52
        } else if full {
            0.5
        } else if distant_half {
            0.4
        } else if up_dots > 0 || down_dots > 0 {
            0.1
        } else {
            0.17
        };
        // Scaled by the heads' extents on the sides that meet.
        let (wu, wd) = (self.width(nu.head_glyph()), self.width(nd.head_glyph()));
        if shift < 0.0 {
            shift * wu / wd
        } else {
            shift * wd / wd
        }
    }
}
