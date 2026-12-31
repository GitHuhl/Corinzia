//! Horizontal spacing: LilyPond's duration spacing with optical corrections,
//! rods that keep notes, accidentals and graces apart, and justification by
//! the springs' stretchability.
//!
//! Ported from GNU LilyPond (`lily/spacing-options.cc`, the spacing defaults
//! in `scm/define-grobs.scm`), Copyright (C) 1997–2026 Han-Wen Nienhuys, Jan
//! Nieuwenhuizen and the LilyPond authors, under the GNU General Public
//! License, version 3 or later (see `THIRD-PARTY-NOTICES.md`).

use super::*;
use super::prefatory::Prefatory;
use super::spacer::{Spacer, Spring};

// Horizontal spacing follows LilyPond's documented model and defaults
// (SpacingSpanner): the movement's common shortest note gets
// `shortest-duration-space` increments, and each doubling of duration adds
// one `spacing-increment`.
pub(super) const SHORTEST_DURATION_SPACE: f64 = 2.0;

pub(super) const SPACING_INCREMENT: f64 = 1.2;

/// Ideal space after a note of duration `d` when `shortest` is the
/// movement's common shortest duration.
/// (LilyPond's `Spacing_options::get_duration_space`: notes shorter than
/// the shortest are spaced linearly, not by the logarithm, so that they
/// do not crowd.)
pub(super) fn ideal_space(d: Frac, shortest: Frac) -> f32 {
    let r = (d.num as f64 / d.den as f64) / (shortest.num as f64 / shortest.den as f64);
    let k = if r < 1.0 { SHORTEST_DURATION_SPACE + r - 1.0 } else { SHORTEST_DURATION_SPACE + r.log2() };
    (SPACING_INCREMENT * k) as f32
}

/// The BarLine's `next-note` space in its `space-alist` (a
/// `semi-fixed-space`), from its right edge to the next note's heads.
pub(super) const NEXT_NOTE_SPACE: f32 = 0.9;
/// StaffSpacing's `stem-spacing-correction`.
pub(super) const STAFF_STEM_SPACING_CORRECTION: f32 = 0.4;
/// Paper columns' `full-measure-extra-space`.
pub(super) const FULL_MEASURE_EXTRA_SPACE: f32 = 1.0;
/// `extra-spacing-width` of what separates columns: a barline's (the
/// default, -0.1 . 0.1), an accidental's (-0.2 . 0), anything else's.
pub(super) const BAR_EXTRA_SPACING: f32 = 0.1;
pub(super) const ACCIDENTAL_EXTRA_SPACING: f32 = 0.2;
pub(super) const DEFAULT_EXTRA_SPACING: f32 = 0.1;
/// Half a plain barline (LilyPond's `hair-thickness` 1.9 staff lines).
pub(super) const BAR_HALF_WIDTH: f32 = 0.095;
/// PaperColumn's `padding` between neighbouring columns' outlines.
pub(super) const COLUMN_PADDING: f32 = 0.1;
/// PaperColumn's `skyline-vertical-padding`.
pub(super) const SKYLINE_VERTICAL_PADDING: f32 = 0.08;
/// `merge_springs` keeps a spring this much over its least distance.
/// A spring into a grace column is scaled by 0.8 (`Spacing_spanner`).
/// GraceSpacing's `shortest-duration-space` and `spacing-increment`.
pub(super) const GRACE_SHORTEST_DURATION_SPACE: f64 = 1.6;
pub(super) const GRACE_SPACING_INCREMENT: f64 = 0.8;
pub(super) const GRACE_SPRING_SCALE: f32 = 0.8;

pub(super) const MERGED_SPRING_GAP: f32 = 0.3;
/// Before a barline an up-stem gains, and a down-stem loses, this much per
/// `STEM_LENGTH` inside the staff, unless it has a flag (NoteSpacing's
/// `stem_dir_correction` against the barline: `stem-spacing-correction`
/// 0.5, halved at a barline, per 7 half-spaces of overlap).
pub(super) const STEM_BEFORE_BAR: f32 = 0.25;
/// How far a line may be compressed, as a force: each spring gives up at
/// most this share of its stretchability.
pub(super) const MAX_COMPRESSION: f32 = -0.9;
/// NoteSpacing's optical corrections: facing stems (up, then down) get room
/// in proportion to their vertical overlap, and lose it the other way round;
/// stems in the same direction gain (rising) or lose (falling) a fixed
/// amount for steps of a third or more.
pub(super) const STEM_SPACING_CORRECTION: f32 = 0.5;
pub(super) const SAME_DIRECTION_CORRECTION: f32 = 0.25;
pub(super) const STEM_LENGTH: f32 = 3.5;
/// How far from the head's centre a stem's overlap starts counting.
pub(super) const STEM_ATTACH: f32 = 0.193;

pub(super) fn overlap((l1, h1): (f32, f32), (l2, h2): (f32, f32)) -> f32 {
    (h1.min(h2) - l1.max(l2)).max(0.0)
}

/// Hairpin `minimum-length` (`define-grobs.scm`).
const HAIRPIN_MINIMUM_LENGTH: f64 = 2.0;

impl<'a> Engraver<'a> {
    // ------------------------------------------------------------- spacing --
    /// Where the grace notes before `n` go: each grace's head, from the
    /// main note's heads (`n.x`), as LilyPond spaces grace columns
    /// (GraceSpacing: `shortest-duration-space` 1.6, `spacing-increment`
    /// 0.8, the group's shortest grace as the common shortest; each spring
    /// measured from the left head's right edge, `Note_spacing::get_spacing`,
    /// and kept 0.3 over the columns' least distance, `merge_springs`).
    pub(super) fn grace_offsets(&self, n: &Note) -> Vec<f32> {
        let s = GRACE_SCALE;
        let head_w = self.width(Glyph::NoteheadBlack) * s;
        let up = n.voice % 2 == 1;
        // A lone grace's flag reaches right from its stem.
        let flag = match n.graces.as_slice() {
            [g] if up => (self.width(flag_glyph(g.base as i64, true)) * s - self.font.defaults.stem_thickness * s.max(0.8)).max(0.0),
            _ => 0.0,
        };
        let dur = |g: &GraceGeom| 1.0 / g.base.max(1) as f64;
        let shortest = n.graces.iter().map(dur).fold(f64::INFINITY, f64::min);
        // Each column's left edge from its heads, with its
        // `extra-spacing-width`: accidentals' (-0.2), or the heads' (-0.1).
        let acc_left = |g: &GraceGeom| g.heads.iter().filter_map(|h| h.accidental).map(|a| self.width(a) * s + 0.1 + ACCIDENTAL_EXTRA_SPACING).fold(DEFAULT_EXTRA_SPACING, f32::max);
        let main_left = n.heads.iter().map(|h| if h.accidental.is_some() { -h.acc_x + ACCIDENTAL_EXTRA_SPACING } else { -h.shift.min(0.0) + DEFAULT_EXTRA_SPACING }).fold(DEFAULT_EXTRA_SPACING, f32::max);
        let mut out = vec![0.0f32; n.graces.len()];
        let (mut next_x, mut next_left) = (0.0f32, main_left);
        for (i, g) in n.graces.iter().enumerate().rev() {
            let space = (GRACE_SHORTEST_DURATION_SPACE + (dur(g) / shortest).log2()) * GRACE_SPACING_INCREMENT;
            let ideal = (space - GRACE_SPACING_INCREMENT) as f32 + head_w;
            let right = head_w + if i + 1 == n.graces.len() { flag } else { 0.0 } + DEFAULT_EXTRA_SPACING;
            let least = right + next_left;
            out[i] = next_x - ideal.max(least + MERGED_SPRING_GAP);
            (next_x, next_left) = (out[i], acc_left(g));
        }
        out
    }

    /// How far the grace notes before `n` reach left of its heads.
    pub(super) fn grace_extent(&self, n: &Note) -> f32 {
        let s = GRACE_SCALE;
        match (self.grace_offsets(n).first(), n.graces.first()) {
            (Some(&x), Some(g)) => -x + g.heads.iter().filter_map(|h| h.accidental).map(|a| self.width(a) * s + 0.1).fold(0.0f32, f32::max),
            _ => 0.0,
        }
    }

    /// A column's outline for the rods between columns: LilyPond's
    /// separation items (`Separation_item::boxes`, lily/separation-item.cc),
    /// one box per thing drawn (heads, stems, flags, dots, rests; and the
    /// accidentals and arpeggios that LilyPond adds conditionally), each
    /// widened by its `extra-spacing-width` (the default -0.1 . 0.1; an
    /// accidental's -0.2 . 0; dots' 0 . 0.2). x from the column's heads,
    /// y in staff spaces up from each staff's middle line.
    pub(super) fn column_boxes(&self, col: &[&Note]) -> Vec<ColBox> {
        let d = self.font.defaults;
        let mut out = Vec::new();
        let mut push = |part: usize, x0: f32, x1: f32, y0: f32, y1: f32, extra: (f32, f32)| out.push(ColBox { part, x0: x0 + extra.0, x1: x1 + extra.1, y0, y1, grace: false });
        const DEFAULT: (f32, f32) = (-DEFAULT_EXTRA_SPACING, DEFAULT_EXTRA_SPACING);
        let mut graces = Vec::new();
        for n in col {
            let part = n.part;
            let poly = self.notes.iter().any(|o| o.part == n.part && o.measure == n.measure && o.voice != n.voice && !o.whole_bar);
            if n.rest {
                let g = rest_glyph(n.value.base);
                let b = self.font.bbox(g);
                // On the middle line (a whole rest from the fourth), a
                // voice's rests moved to its side.
                let base = if n.value.base == 1 { 1.0 } else { 0.0 } + if poly { if n.voice % 2 == 1 { 2.0 } else { -2.0 } } else { 0.0 };
                push(part, n.col_shift + b.sw.0, n.col_shift + b.ne.0, base + b.sw.1, base + b.ne.1, DEFAULT);
                if n.value.dots > 0 {
                    let x = n.col_shift + b.ne.0 + 0.25;
                    let dw = self.width(Glyph::Dot);
                    push(part, x, x + (n.value.dots as f32 - 1.0) * 0.5 + dw, base + 0.25, base + 0.75, (0.0, 0.2));
                }
                continue;
            }
            let hg = n.head_glyph();
            let hw = self.width(hg);
            let shift_r = n.heads.iter().map(|h| h.shift.max(0.0)).fold(0.0f32, f32::max);
            for h in &n.heads {
                let y = h.pos as f32 * 0.5;
                // A head off the staff reaches to it (NoteHead's
                // `extra-spacing-height` includes its ledger lines).
                let (y0, y1) = if h.pos > 5 { (2.0, y + 0.5) } else if h.pos < -5 { (y - 0.5, -2.0) } else { (y - 0.5, y + 0.5) };
                push(part, n.col_shift + h.shift, n.col_shift + h.shift + hw, y0, y1, DEFAULT);
                if let Some(a) = h.accidental {
                    let b = self.font.bbox(a);
                    push(part, n.col_shift + h.acc_x, n.col_shift + h.acc_x + self.width(a), y + b.sw.1, y + b.ne.1, (-ACCIDENTAL_EXTRA_SPACING, 0.0));
                }
            }
            if n.heads.is_empty() {
                continue;
            }
            let (lo, hi) = (n.heads[0].pos as f32 * 0.5, n.heads[n.heads.len() - 1].pos as f32 * 0.5);
            if n.value.dots > 0 {
                let x = n.col_shift + hw + shift_r + 0.25;
                let dw = self.width(Glyph::Dot);
                push(part, x, x + (n.value.dots as f32 - 1.0) * 0.5 + dw, lo - 0.25, hi + 0.75, (0.0, 0.2));
            }
            if n.has_stem() {
                let st = d.stem_thickness;
                let (sx, a, tip) = if n.stem_up { (n.col_shift + hw - st, lo, (hi + STEM_LENGTH).max(0.0)) } else { (n.col_shift, hi, (lo - STEM_LENGTH).min(0.0)) };
                push(part, sx, sx + st, a.min(tip), a.max(tip), DEFAULT);
                if !n.beamed && n.beams() > 0 {
                    let f = flag_glyph(n.value.base, n.stem_up);
                    let b = self.font.bbox(f);
                    push(part, sx + b.sw.0, sx + b.ne.0, tip + b.sw.1, tip + b.ne.1, DEFAULT);
                }
            }
            if n.art & art::ARPEGGIO != 0 && n.heads.len() > 1 {
                push(part, n.col_shift - 1.2, n.col_shift - 0.2, lo - 0.5, hi + 0.5, DEFAULT);
            }
            // Grace notes (LilyPond spaces them as columns of their own):
            // their width before the heads, over the whole staff.
            if !n.graces.is_empty() {
                let acc = n.heads.iter().filter(|h| h.accidental.is_some()).map(|h| -h.acc_x).fold(0.0f32, f32::max);
                graces.push(ColBox { part, x0: n.col_shift - self.grace_extent(n) - DEFAULT_EXTRA_SPACING, x1: n.col_shift - acc + DEFAULT_EXTRA_SPACING, y0: -2.5, y1: 2.5, grace: true });
            }
        }
        out.extend(graces);
        out
    }

    /// The least distance between two columns' heads (`Separation_item::
    /// set_distance` with `padding`): where their boxes share a height.
    /// `vpad` widens the boxes vertically (`skyline-vertical-padding`).
    pub(super) fn box_distance(a: &[ColBox], b: &[ColBox], padding: f32, vpad: f32) -> f32 {
        let mut d = f32::MIN;
        for p in a {
            for q in b.iter().filter(|q| q.part == p.part && q.y0 < p.y1 + vpad && p.y0 - vpad < q.y1) {
                d = d.max(p.x1 - q.x0);
            }
        }
        if d == f32::MIN { 0.0 } else { (d + padding).max(0.0) }
    }

    pub(super) fn note_extents(&self, n: &Note) -> (f32, f32) {
        let mut left = n.heads.iter().map(|h| if h.accidental.is_some() { -h.acc_x } else { -h.shift.min(0.0) }).fold(0.0f32, f32::max);
        if !n.graces.is_empty() {
            left = left.max(self.grace_extent(n));
        }
        let mut right = if n.rest { self.width(rest_glyph(n.value.base)) } else { self.width(n.head_glyph()) };
        right += n.heads.iter().map(|h| h.shift.max(0.0)).fold(0.0f32, f32::max) + n.col_shift;
        if n.value.dots > 0 {
            right += 0.4 + n.value.dots as f32 * 0.5;
        }
        if n.has_stem() && n.stem_up && !n.beamed && n.beams() > 0 {
            right += 0.9; // flag
        }
        if n.art & art::ARPEGGIO != 0 && n.heads.len() > 1 {
            return (left + 1.2, right);
        }
        (left, right)
    }

    /// How far the barline closing bar `mi` reaches left and right of its
    /// x (the bar's `x1`), from the same numbers that draw it: a start
    /// repeat opening the next bar on the line is part of it (".|:",
    /// ":|.|:"), as in LilyPond, whose spacing measures to and from the
    /// barline's drawn extent.
    pub(super) fn bar_extent(&self, mi: usize) -> (f32, f32) {
        self.bar_extent_at(mi, mi + 1 == self.ms.len())
    }

    /// The same, the barline ending a line or not: at a line's end it is
    /// drawn right of the bar's x no more (LilyPond aligns the end of a
    /// line's barline with the end of the staff).
    pub(super) fn bar_extent_at(&self, mi: usize, line_end: bool) -> (f32, f32) {
        let d = self.font.defaults;
        let m = &self.ms[mi];
        let end = m.start + m.len;
        let kind = self.score.barlines.iter().find(|b| b.at == end).map(|b| b.kind);
        let on_line = !line_end;
        let dots = d.repeat_barline_dot_separation + self.width(Glyph::RepeatDot);
        let thin = d.thin_barline_thickness / 2.0;
        let left = match (kind, m.last) {
            (Some(BarKind::Final), _) | (None, true) => d.thick_barline_thickness + d.barline_separation + 2.0 * thin,
            (Some(BarKind::RepeatEnd | BarKind::RepeatBoth), _) => d.thick_barline_thickness + d.barline_separation + 2.0 * thin + dots,
            (Some(BarKind::Double), _) if on_line => d.barline_separation + 3.0 * thin,
            (Some(BarKind::Double), _) => d.barline_separation + 4.0 * thin,
            (Some(BarKind::RepeatStart), _) if on_line => d.thick_barline_thickness,
            _ if on_line => thin,
            _ => 2.0 * thin,
        };
        let right = match kind {
            Some(BarKind::RepeatStart | BarKind::RepeatBoth) if on_line => d.barline_separation + 2.0 * thin + dots,
            Some(BarKind::Final | BarKind::RepeatEnd) => 0.0,
            _ if on_line => thin,
            _ => 0.0,
        };
        (left, right)
    }

    /// How far a start repeat opening the line reaches right of the bar's
    /// first x (`x0`), where it is drawn.
    pub(super) fn opening_repeat_extent(&self, mi: usize) -> Option<f32> {
        let d = self.font.defaults;
        let m = self.ms.get(mi)?;
        self.score
            .barlines
            .iter()
            .any(|b| b.at == m.start && matches!(b.kind, BarKind::RepeatStart | BarKind::RepeatBoth))
            .then(|| d.thick_barline_thickness / 2.0 + d.barline_separation + d.thin_barline_thickness + d.repeat_barline_dot_separation + self.width(Glyph::RepeatDot))
    }

    /// Width of the widest head (or rest) in a column.
    pub(super) fn column_head_width(&self, col: &[&Note]) -> f32 {
        col.iter()
            .map(|n| {
                if n.rest {
                    return self.width(rest_glyph(n.value.base));
                }
                let g = n.head_glyph();
                let w = self.width(g);
                w + n.heads.iter().map(|h| h.shift.max(0.0)).fold(0.0f32, f32::max) + n.col_shift
            })
            .fold(0.0f32, f32::max)
    }

    /// Per staff with a single stemmed note in the column.
    pub(super) fn stems(&self, col: &[&Note]) -> Vec<StemInfo> {
        let mut out = Vec::new();
        for pi in 0..self.score.parts.len() {
            let ns: Vec<&&Note> = col.iter().filter(|n| n.part == pi && !n.rest).collect();
            let [n] = ns.as_slice() else { continue };
            if !n.has_stem() || n.heads.is_empty() {
                continue;
            }
            let (lo, hi) = (n.heads[0].pos as f32 * 0.5, n.heads[n.heads.len() - 1].pos as f32 * 0.5);
            let flag = !n.beamed && n.beams() > 0;
            out.push(if n.stem_up {
                StemInfo { part: pi, up: true, attach: lo, tip: (hi + STEM_LENGTH).max(0.0), flag }
            } else {
                StemInfo { part: pi, up: false, attach: hi, tip: (lo - STEM_LENGTH).min(0.0), flag }
            });
        }
        out
    }

    /// LilyPond's optical stem correction between two neighbouring columns
    /// (the largest over the staves).
    pub(super) fn stem_correction(&self, a: &[&Note], b: &[&Note]) -> f32 {
        // One spacing wish per staff with music in both columns, their
        // springs averaged (`merge_springs`): staves with no correction
        // count too.
        let sb = self.stems(b);
        let mut staves: Vec<usize> = a.iter().filter(|n| b.iter().any(|m| m.part == n.part)).map(|n| n.part).collect();
        staves.sort();
        staves.dedup();
        let sum: f32 = self
            .stems(a)
            .into_iter()
            .filter_map(|x| {
                let y = sb.iter().find(|s| s.part == x.part)?;
                Some(match (x.up, y.up) {
                    (true, false) => STEM_SPACING_CORRECTION * overlap(x.span(), y.span()) / STEM_LENGTH,
                    (false, true) => -STEM_SPACING_CORRECTION * overlap(x.span(), y.span()) / STEM_LENGTH,
                    _ => {
                        let d = y.attach - x.attach;
                        if d.abs() >= 1.0 { SAME_DIRECTION_CORRECTION * d.signum() } else { 0.0 }
                    }
                })
            })
            .sum();
        sum / staves.len().max(1) as f32
    }

    pub(super) fn space(&mut self) {
        let mut x = self.left;
        let nms = self.ms.len();
        // Right edge of the last syllable per (part, verse), and whether it is hyphenated.
        // Per staff and verse: the right edge of the last syllable, whether a
        // hyphen follows it, and how much squeeze the line had accrued at its
        // column (what may be taken between it and the next syllable is
        // limited by the room they have to spare).
        let mut lyric_edge: std::collections::HashMap<(usize, u8), (f32, bool, f32, usize)> = Default::default();
        // Right edge of the last chord symbol per part (and its column's
        // squeeze and index).
        let mut chord_edge: std::collections::HashMap<usize, (f32, f32, usize)> = Default::default();
        // A span bar through a staff's words (LilyPond's `SpanBarStub`, in
        // the horizontal skylines): its right edge, the squeeze and column
        // there, for the bar's first syllables to clear by the column
        // padding.
        let mut span_bar: std::collections::HashMap<usize, (f32, f32, usize)> = Default::default();
        // LilyPond's columns: springs and rods (see `SpCol`).
        let mut sp: Vec<SpCol> = Vec::new();
        let mut pending_chords: Vec<(usize, f32)> = Vec::new();
        // How much of the line stretches when it is justified: (x, the
        // stretchability of the springs left of x), as in LilyPond, where a
        // note's spring stretches by its duration space and fixed distances
        // (signatures, padding) do not.
        let mut breaks: Vec<(f32, f32)> = Vec::new();
        // Compression's own weights: a gap held open by grace notes gives
        // no more than down to its rod.
        let mut squeezes: Vec<(f32, f32)> = Vec::new();
        let mut squeeze = 0.0f32;
        let mut stretch = 0.0f32;
        for mi in 0..nms {
            if mi > 0 {
                x += 0.0;
            }
            let m = self.ms[mi].clone();
            let bar_stretch = stretch;
            let bar_squeeze = squeeze;
            let mut lead = (0.0f32, 0.0f32);
            // The clef, key and time here, placed by LilyPond's break
            // alignment; the bar's music is measured from them.
            if mi > 0 {
                let r = self.bar_extent(mi - 1).1;
                for pi in (0..self.score.parts.len()).filter(|&pi| super::staff::lyrics_crossed(self.score, pi)) {
                    span_bar.insert(pi, (x + r, squeeze, sp.len()));
                }
            }
            let pre = self.prefatory(mi, x);
            // The same opening at a line's start (for the line breaker).
            let pre_start = (mi > 0).then(|| self.prefatory_at(mi, x, true));
            x = pre.x0;
            self.ms[mi].x0 = x;
            let bar_col = sp.len();
            sp.push(SpCol { x: pre.col, when: m.start, bar: Some(mi), spring: Spring::default(), rods: vec![], start: None });
            let mut col_ids: Vec<usize> = Vec::new();
            let end = m.start + m.len;
            let mut cols: Vec<Frac> = self.notes.iter().filter(|n| n.measure == mi).map(|n| n.start).collect();
            cols.sort();
            cols.dedup();
            if cols.is_empty() {
                cols.push(m.start);
            }
            let mut xs = Vec::with_capacity(cols.len());
            // Each column's outline so far in the bar (LilyPond's rods reach
            // past a neighbour to the columns before it).
            let mut outlines: Vec<Vec<ColBox>> = Vec::new();
            let mut prev_here: Vec<&Note> = Vec::new();
            let mut cx = x;
            // The spring from the column at `t0` over `gap`: LilyPond measures
            // it from the left note's head, so a duration's space loses one
            // increment and gains the head's width. (length, stretchability)
            let ideal = |t0: Frac, gap: Frac, col: &[&Note]| -> Option<(f32, f32)> {
                let dmin = self
                    .notes
                    .iter()
                    .filter(|n| n.measure == mi && n.start <= t0 && n.start + n.dur > t0 && !n.whole_bar)
                    .map(|n| n.dur)
                    .min()
                    .unwrap_or(gap);
                if gap <= Frac::ZERO || dmin <= Frac::ZERO {
                    return None;
                }
                let space = ideal_space(dmin, m.shortest) * self.opt.spacing * (gap.num as f32 / gap.den as f32) / (dmin.num as f32 / dmin.den as f32);
                let stretch = (space - SPACING_INCREMENT as f32).max(0.0);
                Some((stretch + self.column_head_width(col), stretch))
            };
            for (j, &t) in cols.iter().enumerate() {
                let here: Vec<&Note> = self.notes.iter().filter(|n| n.measure == mi && n.start == t && !n.whole_bar).collect();
                // Syllables here must clear the previous ones of their verse.
                let mut lyric_min = f32::MIN;
                // (Each text's least x for this column, and the squeeze at
                // the column of the text it must clear.)
                let mut text_rods: Vec<(f32, f32, usize)> = Vec::new();
                let lyric_style = self.opt.text.lyrics;
                let lyric_width = |t: &str| text_width(t, LYRIC_SIZE * lyric_style.scale, lyric_style.bold);
                for n in &here {
                    for l in &n.lyrics {
                        let w = lyric_width(&l.text);
                        if let Some(&(edge, hyphen, at, col)) = lyric_edge.get(&(n.part, l.verse)) {
                            // Its left edge from the column: centred, or flush left
                            // before a melisma (lyricMelismaAlignment LEFT).
                            let lead = if l.extend { 0.0 } else { w / 2.0 - HEAD_W / 2.0 };
                            let least = edge + if hyphen { HYPHEN_GAP } else { WORD_GAP } + lead;
                            lyric_min = lyric_min.max(least);
                            text_rods.push((least, at, col));
                        }
                        if let Some(&(edge, at, col)) = span_bar.get(&n.part) {
                            let lead = if l.extend { 0.0 } else { w / 2.0 - HEAD_W / 2.0 };
                            let least = edge + COLUMN_PADDING + lead;
                            lyric_min = lyric_min.max(least);
                            text_rods.push((least, at, col));
                        }
                    }
                }
                let mut boxes = self.column_boxes(&here);
                // A clef change before the column (its own column in
                // LilyPond): its width and padding before the staff's music.
                for c in self.clef_changes.iter().filter(|c| c.1 == t && !self.ms.iter().any(|m| m.start == t)) {
                    let x = boxes.iter().filter(|b| b.part == c.0).map(|b| b.x0).fold(-DEFAULT_EXTRA_SPACING, f32::min);
                    boxes.push(ColBox { part: c.0, x0: x - self.clef_change_width() - 0.5, x1: x, y0: -2.5, y1: 2.5, grace: false });
                }
                if j == 0 {
                    // From the barline: LilyPond's StaffSpacing
                    // (`Staff_spacing::get_spacing`), one spring per staff
                    // from the barline's right edge, merged as
                    // `merge_springs` merges them.
                    // `fills_measure`: a lone note over half its bar, before a
                    // barline; not after the line's start.
                    let fills = mi > 0 && cols.len() == 1 && !here.is_empty() && here.iter().any(|n| n.dur + n.dur > m.len);
                    let main: Vec<ColBox> = boxes.iter().filter(|b| !b.grace).copied().collect();
                    let mut words = main.clone();
                    // A span bar through a staff's words: the syllables are
                    // in the column's horizontal skylines, so the least
                    // distance from the barline (`Paper_column::minimum_distance`)
                    // reaches them too.
                    if mi > 0 {
                        for n in &here {
                            if !super::staff::lyrics_crossed(self.score, n.part) {
                                continue;
                            }
                            for l in &n.lyrics {
                                let lead = if l.extend { 0.0 } else { lyric_width(&l.text) / 2.0 - HEAD_W / 2.0 };
                                words.push(ColBox { part: n.part, x0: -lead, x1: -lead, y0: 0.0, y1: 0.0, grace: false });
                            }
                        }
                    }
                    // (ideal, stretchability, compressibility, least
                    // distance) from the column's prefatory items.
                    let opening = |pre: &Prefatory, mid_line: bool, fills: bool| -> (f32, f32, f32, f32) {
                        let (mut spring, mut k, mut c, mut min) = self.prefatory_spring(&pre.last, mid_line, if mid_line { &words } else { &main }, &here, fills);
                        // Grace notes first: the spring is to their column,
                        // the heads that far after them.
                        let graces = boxes.iter().filter(|b| b.grace).map(|b| b.x0 + DEFAULT_EXTRA_SPACING).fold(f32::INFINITY, f32::min);
                        if graces.is_finite() {
                            let own: Vec<ColBox> = boxes.iter().filter(|b| b.grace).map(|b| ColBox { x0: -DEFAULT_EXTRA_SPACING, x1: b.x1 - graces, ..*b }).collect();
                            // "Correct for grace notes. Ugh. The 0.8 is
                            // arbitrary" (`Spacing_spanner`; `Spring::operator*=`
                            // keeps the least distance).
                            let (g, gk, _, least) = self.prefatory_spring(&pre.last, mid_line, &own, &[], false);
                            let from = pre.x0 - pre.col;
                            let g = ((g + from) * GRACE_SPRING_SCALE - from).max(least);
                            if g - graces > spring {
                                (spring, k, c, min) = (g - graces, gk * GRACE_SPRING_SCALE, g - least, least - graces);
                            }
                        }
                        (spring, k, c, min)
                    };
                    let spring_of = |pre: &Prefatory, (ideal, k, c, min): (f32, f32, f32, f32)| {
                        let from = pre.x0 - pre.col;
                        let mut s = Spring::new((from + ideal) as f64, (from + min.max(0.0)).min(from + ideal) as f64);
                        s.set_inv_stretch(k.max(0.0) as f64);
                        s.set_inv_compress(c.max(0.0) as f64);
                        s
                    };
                    let (spring, k, c, min) = opening(&pre, mi > 0, fills);
                    sp[bar_col].spring = spring_of(&pre, (spring, k, c, min));
                    if let Some(ps) = &pre_start {
                        sp[bar_col].start = Some(spring_of(ps, opening(ps, false, false)));
                    }
                    cx += spring;
                    if mi > 0 {
                        stretch += k;
                        squeeze += c;
                        lead = (k, c);
                    }
                } else {
                    let (spring, k) = ideal(cols[j - 1], t - cols[j - 1], &prev_here).unwrap_or((0.0, 0.0));
                    let spring = spring + self.stem_correction(&prev_here, &here);
                    // `merge_springs`: at least 0.3 more than the notes'
                    // least distance (`Note_spacing::get_spacing`: their
                    // outlines, no padding, PaperColumn's
                    // `skyline-vertical-padding`).
                    let least = Self::box_distance(&outlines[j - 1], &boxes, 0.0, SKYLINE_VERTICAL_PADDING);
                    let note_spring = spring;
                    let mut spring = spring.max(least + MERGED_SPRING_GAP);
                    let mut k = k;
                    // Grace notes before the column: LilyPond gives them a
                    // column of their own. The note spring goes to it,
                    // measured to its heads, scaled by 0.8 ("Ugh. 0.8 is
                    // arbitrary", `Spacing_spanner::musical_column_spacing`;
                    // `Spring::operator*=` keeps the least distance), and
                    // the grace springs (`grace_offsets`) go on to the note;
                    // each stretches by half GraceSpacing's increment.
                    let span = here.iter().filter(|n| !n.graces.is_empty()).map(|n| -self.grace_offsets(n)[0] - n.col_shift).fold(f32::NAN, f32::max);
                    if span.is_finite() {
                        let count = here.iter().map(|n| n.graces.len()).max().unwrap_or(0);
                        let grace_boxes: Vec<ColBox> = boxes.iter().filter(|b| b.grace).map(|b| ColBox { x0: b.x0 + span, x1: b.x0 + span, ..*b }).collect();
                        let least_g = Self::box_distance(&outlines[j - 1], &grace_boxes, 0.0, SKYLINE_VERTICAL_PADDING);
                        // The note spring is a staff's own: only where a
                        // note of the graces' voice ends here. Else the
                        // column gets the bare duration spring, with no
                        // least distance (`musical_column_spacing` with no
                        // spacing wish reaching the grace column).
                        let wished = here.iter().filter(|n| !n.graces.is_empty()).any(|g| prev_here.iter().any(|p| (p.part, p.voice) == (g.part, g.voice) && p.start + p.dur == t));
                        let to_grace = if wished { note_spring.max(least_g + MERGED_SPRING_GAP) } else { k + SPACING_INCREMENT as f32 * self.opt.spacing };
                        spring = (to_grace * GRACE_SPRING_SCALE).max(if wished { least_g } else { 0.0 }) + span;
                        crate::trace!("GRACE {}/{} span {span:.4} least {least_g:.4} to {to_grace:.4} spring {spring:.4}", t.num, t.den);
                        k = k * GRACE_SPRING_SCALE + count as f32 * (GRACE_SPACING_INCREMENT / 2.0) as f32;
                    }
                    stretch += k;
                    // The rods (`set_column_rods`): clear of every earlier
                    // column of the bar by PaperColumn's padding.
                    let ci = sp.len();
                    for (o, &k) in outlines.iter().zip(&col_ids) {
                        let d = Self::box_distance(o, &boxes, COLUMN_PADDING, 0.0);
                        sp[k].rods.push((ci, d as f64));
                    }
                    let rod = outlines.iter().zip(&xs).map(|(o, &xk)| xk + Self::box_distance(o, &boxes, COLUMN_PADDING, 0.0)).fold(f32::MIN, f32::max) - cx;
                    // Grace notes squeezed into the note before them would
                    // collide: there the rod holds under compression.
                    let c = if here.iter().any(|n| !n.graces.is_empty()) { k.min((spring - rod).max(0.0) / -MAX_COMPRESSION) } else { k };
                    squeeze += c;
                    let mut s = Spring::new(spring as f64, least.max(0.0).min(spring) as f64);
                    s.set_inv_stretch(k as f64);
                    s.set_inv_compress(c as f64);
                    sp[ci - 1].spring = s;
                    cx += spring.max(rod);
                }
                // A chord symbol here must clear the previous one on its staff.
                for (pi, part) in self.score.parts.iter().enumerate() {
                    if let Some(c) = part.chords.iter().find(|c| c.at == t) {
                        if let Some(&(edge, at, col)) = chord_edge.get(&pi) {
                            lyric_min = lyric_min.max(edge + 1.0 + 0.3);
                            text_rods.push((edge + 1.0 + 0.3, at, col));
                        }
                        let w: f32 = chord_runs(&c.text).iter().map(|r| self.chord_run_width(r)).sum();
                        pending_chords.push((pi, w));
                    }
                }
                cx = cx.max(lyric_min);
                // A compressed line moves this column towards the text's
                // by at most -MAX_COMPRESSION of the squeeze between them:
                // keep that within the room to spare, so words never touch.
                // It may be less than the column before's (springs between
                // them, a barline's, already counted): this gap then opens
                // a little as the others close, the columns still in order.
                let ci = sp.len();
                for (least, at, col) in text_rods {
                    squeeze = squeeze.min(at + (cx - least) / -MAX_COMPRESSION);
                    let from = sp[col].x;
                    sp[col].rods.push((ci, (least - from) as f64));
                }
                for (pi, w) in pending_chords.drain(..) {
                    chord_edge.insert(pi, (cx - 0.3 + w, squeeze, ci));
                }
                for n in &here {
                    for l in &n.lyrics {
                        let w = lyric_width(&l.text);
                        lyric_edge.insert((n.part, l.verse), (if l.extend { cx + w } else { cx + HEAD_W / 2.0 + w / 2.0 }, l.hyphen, squeeze, ci));
                    }
                    if !n.lyrics.is_empty() {
                        span_bar.remove(&n.part);
                    }
                }
                sp.push(SpCol { x: cx, when: t, bar: None, spring: Spring::default(), rods: vec![], start: None });
                col_ids.push(ci);
                xs.push(cx);
                breaks.push((cx, stretch));
                squeezes.push((cx, squeeze));
                outlines.push(boxes);
                prev_here = here;
            }
            // To the closing barline's left edge (LilyPond's
            // `space-to-barline`): the last column's spring, corrected for
            // the side its stems are on; the barline's x is past its width.
            let tlast = *cols.last().unwrap();
            // (Each staff's spring, averaged by `merge_springs`.)
            let bar_staves = prev_here.iter().map(|n| n.part).collect::<std::collections::BTreeSet<_>>().len().max(1);
            let bar_corr = self
                .stems(&prev_here)
                .iter()
                .filter(|s| !s.flag)
                .map(|s| STEM_BEFORE_BAR * s.in_staff() / STEM_LENGTH * if s.up { 1.0 } else { -1.0 })
                .sum::<f32>()
                / bar_staves as f32;
            let bar_left = self.bar_extent(mi).0 + self.clef_before_bar(mi);
            let (spring, k) = ideal(tlast, end - tlast, &prev_here).map(|(s, k)| (s + bar_corr + bar_left, k)).unwrap_or((0.0, 0.0));
            stretch += k;
            squeeze += k;
            // The rod to the barline: its box (`extra-spacing-width` 0.1
            // each side) over the staff, clear of every column's by the
            // padding.
            let bar_rod = outlines
                .iter()
                .zip(&xs)
                .map(|(o, &xk)| {
                    let parts = o.iter().map(|b| b.part).collect::<std::collections::BTreeSet<_>>();
                    let bar: Vec<ColBox> = parts.into_iter().map(|part| ColBox { part, x0: -BAR_EXTRA_SPACING, x1: 0.0, y0: -2.0, y1: 2.0, grace: false }).collect();
                    xk + Self::box_distance(o, &bar, COLUMN_PADDING, 0.0)
                })
                .fold(f32::MIN, f32::max);
            let mut x1 = (cx + spring).max(bar_rod + bar_left);
            // The bar's last syllables clear a span bar through them.
            for (&(pi, _), &(edge, _, _, col)) in lyric_edge.iter() {
                if super::staff::lyrics_crossed(self.score, pi) && col >= bar_col {
                    let least = edge + COLUMN_PADDING;
                    x1 = x1.max(least + bar_left);
                    let from = sp[col].x;
                    let nb = sp.len();
                    sp[col].rods.push((nb, (least - from) as f64));
                }
            }
            // The spring to the next barline's column (its left edge) and
            // the rods holding it off each column of the bar.
            let next = sp.len();
            let bar_boxes = |o: &[ColBox]| -> Vec<ColBox> {
                let parts = o.iter().map(|b| b.part).collect::<std::collections::BTreeSet<_>>();
                parts.into_iter().map(|part| ColBox { part, x0: -BAR_EXTRA_SPACING, x1: 0.0, y0: -2.0, y1: 2.0, grace: false }).collect()
            };
            for (o, &k) in outlines.iter().zip(&col_ids) {
                let d = Self::box_distance(o, &bar_boxes(o), COLUMN_PADDING, 0.0);
                sp[k].rods.push((next, d as f64));
            }
            let least = outlines.last().map(|o| Self::box_distance(o, &bar_boxes(o), 0.0, 0.0)).unwrap_or(0.0).max(0.0);
            let mut to_bar = Spring::new((spring - bar_left).max(0.0) as f64, least.min((spring - bar_left).max(0.0)) as f64);
            to_bar.set_inv_stretch(k as f64);
            to_bar.set_inv_compress(k as f64);
            let wide = x1;
            if m.multi > 1 {
                // A multi-bar rest: a little wider for longer ones.
                x1 = x1.max(x + 10.0 + 2.0 * (m.multi as f32).log2());
            }
            if self.notes.iter().filter(|n| n.measure == mi).all(|n| n.whole_bar) {
                x1 = x1.max(x + 8.0); // an empty bar keeps a sensible width
                let k = (ideal_space(m.len, m.shortest) - SPACING_INCREMENT as f32).max(0.1) * self.opt.spacing;
                stretch += k;
                squeeze += k;
                let (ks, kc) = (to_bar.inv_stretch(), to_bar.inv_compress());
                to_bar.set_inv_stretch(ks + k as f64);
                to_bar.set_inv_compress(kc + k as f64);
            }
            if x1 > wide {
                let from = sp[bar_col].x;
                sp[bar_col].rods.push((next, (x1 - bar_left - from) as f64));
            }
            if let Some(&last) = col_ids.last() {
                sp[last].spring = to_bar;
            }
            breaks.push((x1, stretch));
            squeezes.push((x1, squeeze));
            self.ms[mi].lead = lead;
            self.ms[mi].stretch = stretch - bar_stretch;
            self.ms[mi].squeeze = squeeze - bar_squeeze;
            for n in self.notes.iter_mut().filter(|n| n.measure == mi) {
                let j = cols.iter().position(|&t| t == n.start).unwrap_or(0);
                n.x = xs[j] + n.col_shift;
            }
            for (j, &t) in cols.iter().enumerate() {
                self.out.columns.push(Column { quarter: (t.num as f64 / t.den as f64) * 4.0, x: xs[j], system: 0 });
            }
            self.ms[mi].x1 = x1;
            x = x1 + 0.0;
        }
        let end = self.ms.last().map(|m| m.start + m.len).unwrap_or(Frac::ZERO);
        self.out.columns.push(Column { quarter: end.num as f64 / end.den as f64 * 4.0, x, system: 0 });
        // The closing barline's column.
        if nms > 0 {
            sp.push(SpCol { x: x - self.bar_extent(nms - 1).0, when: end, bar: Some(nms), spring: Spring::default(), rods: vec![], start: None });
        }
        // Hairpins hold their bounds `minimum-length` 2.0 apart
        // (`Spanner::set_spacing_rods`): from the start note's column to the
        // end note's, or to the barline of a hairpin ending a bar.
        for h in self.spanners().into_iter().filter(|h| h.kind != SpanKind::Slur) {
            let musical = |t: Frac| sp.iter().position(|c| c.bar.is_none() && c.when == t);
            let Some(l) = musical(h.from) else { continue };
            let r = if self.is_bar_start(h.to) && h.to > h.from { sp.iter().position(|c| c.bar.is_some() && c.when == h.to) } else { musical(h.to) };
            if let Some(r) = r.filter(|&r| r > l) {
                sp[l].rods.push((r, HAIRPIN_MINIMUM_LENGTH));
            }
        }
        self.cols = sp;
        self.trace_columns();
        // Justify: LilyPond's spring-and-rod solver (`Simple_spacer`) finds
        // the force that brings the closing barline to the line's end, and
        // each column moves to where its springs put it; what sits between
        // columns moves with the column before it.
        let tail = self.courtesy_width();
        if let Some(w) = self.width {
            let target = w - self.opt.margin - tail;
            if let (Some(first), Some(last)) = (self.cols.first(), self.cols.last()) {
                let len = target - (x - last.x) - first.x;
                let spacer = self.spacer(0, self.cols.len() - 1, false);
                let sol = spacer.solve(len as f64, false);
                // A score's only line, which would stretch, keeps its
                // natural spacing (LilyPond's special case for one line
                // when `ragged-right` is not set).
                if self.ragged && sol.force >= 0.0 {
                    self.out.width = x + tail + self.opt.margin;
                    return;
                }
                crate::trace!("JUSTIFY {len:.4} {:.6} {}", sol.force, sol.fits as u8);
                let pos = spacer.positions(sol.force, false);
                let moved: Vec<(f32, f32)> = self.cols.iter().zip(&pos).map(|(c, &p)| (c.x, first.x + p as f32 - c.x)).collect();
                let f = |v: f32| {
                    let i = moved.partition_point(|&(cx, _)| cx <= v + 1e-3);
                    v + if i == 0 { 0.0 } else { moved[i - 1].1 }
                };
                for n in self.notes.iter_mut() {
                    n.x = f(n.x - n.col_shift) + n.col_shift;
                }
                for m in self.ms.iter_mut() {
                    m.x0 = f(m.x0);
                    m.x1 = f(m.x1);
                }
                for c in self.out.columns.iter_mut() {
                    c.x = f(c.x);
                }
                for (c, &(_, d)) in self.cols.iter_mut().zip(&moved) {
                    c.x += d;
                }
                x = target;
            }
        }
        self.out.width = x + tail + self.opt.margin;
    }

    /// A clef changed where the next bar starts stands before its barline,
    /// in the barline's column (`break-align-orders`: clef, then
    /// staff-bar; the Clef's `space-alist` staff-bar extra-space 0.7):
    /// how much it adds left of the barline.
    pub(super) fn clef_before_bar(&self, mi: usize) -> f32 {
        let end = self.ms[mi].start + self.ms[mi].len;
        if mi + 1 >= self.ms.len() || !self.clef_changes.iter().any(|c| c.1 == end) {
            return 0.0;
        }
        self.clef_change_width() + CLEF_BEFORE_BAR
    }

    pub(super) fn clef_change_width(&self) -> f32 {
        self.width(Glyph::GClef) * CLEF_CHANGE_SCALE
    }

    pub(super) fn time_width(&self, m: &Measure) -> f32 {
        if m.common {
            return self.width(if m.num == 2 { Glyph::TimeSigCut } else { Glyph::TimeSigCommon });
        }
        let digits = |v: i64| v.to_string().len() as f32;
        digits(m.num).max(digits(m.den)) * self.width(Glyph::TimeSigDigit(4))
    }

    /// The springs and rods of columns `a..=b` (`a` opening the line when
    /// `start`: its line-start spring), from column `a`'s reference point.
    pub(super) fn spacer(&self, a: usize, b: usize, start: bool) -> Spacer {
        let mut sp = Spacer::new();
        for i in a..b {
            let c = &self.cols[i];
            sp.add_spring(if i == a && start { c.start.unwrap_or(c.spring) } else { c.spring });
        }
        for i in a..b {
            // (A line's start has no rods from the barline it replaces.)
            if i == a && start && self.cols[i].start.is_some() {
                continue;
            }
            for &(j, d) in &self.cols[i].rods {
                if j <= b {
                    sp.add_rod(i - a, j - a, d);
                }
            }
        }
        sp
    }

    /// The columns in the trace: each one's moment, the bar it opens and
    /// its x; its spring, its line-start spring and its rods.
    fn trace_columns(&self) {
        if !crate::trace::on() {
            return;
        }
        for (i, c) in self.cols.iter().enumerate() {
            let bar = c.bar.map_or("-".to_string(), |b| b.to_string());
            crate::trace!("COL {i} {}/{} {bar} {:.4}", c.when.num, c.when.den, c.x);
            let s = c.spring;
            crate::trace!("SPRING {i} {:.4} {:.4} {:.4} {:.4}", s.ideal(), s.min(), s.inv_stretch(), s.inv_compress());
            if let Some(s) = c.start {
                crate::trace!("START {i} {:.4} {:.4} {:.4} {:.4}", s.ideal(), s.min(), s.inv_stretch(), s.inv_compress());
            }
            for &(j, d) in &c.rods {
                crate::trace!("ROD {i} {j} {d:.4}");
            }
        }
    }
}
