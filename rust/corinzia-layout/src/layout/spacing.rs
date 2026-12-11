//! Horizontal spacing: LilyPond's duration spacing with optical corrections,
//! rods that keep notes, accidentals and graces apart, and justification by
//! the springs' stretchability.
//!
//! Ported from GNU LilyPond (`lily/spacing-options.cc`, the spacing defaults
//! in `scm/define-grobs.scm`), Copyright (C) 1997–2026 Han-Wen Nienhuys, Jan
//! Nieuwenhuizen and the LilyPond authors, under the GNU General Public
//! License, version 3 or later (see `THIRD-PARTY-NOTICES.md`).

use super::*;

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
pub(super) const MERGED_SPRING_GAP: f32 = 0.3;
/// Before a barline an up-stem gains, and a down-stem loses, this much per
/// `STEM_LENGTH` inside the staff, unless it has a flag (NoteSpacing's
/// `stem_dir_correction` against the barline: `stem-spacing-correction`
/// 0.5, halved at a barline, per 7 half-spaces of overlap).
pub(super) const STEM_BEFORE_BAR: f32 = 0.25;
/// Notehead widths of LilyPond's font, used for spacing so that bars come
/// out as wide as LilyPond's (the heads are drawn in Bravura).
pub(super) const SPACING_HEAD_WIDTHS: [(Glyph, f32); 3] = [(Glyph::NoteheadBlack, 1.304), (Glyph::NoteheadHalf, 1.377), (Glyph::NoteheadWhole, 1.962)];
/// Each line's fixed cost in the breaker, against the square of its force:
/// LilyPond prefers fewer, slightly compressed lines to more stretched ones.
pub(super) const LINE_PENALTY: f32 = 0.2;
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

/// The stretchability left of `x`, from the (x, stretchability) points of
/// a line, interpolated between them.
pub(super) fn stretch_at(breaks: &[(f32, f32)], x: f32) -> f32 {
    let i = breaks.partition_point(|b| b.0 <= x);
    match (i.checked_sub(1).map(|j| breaks[j]), breaks.get(i)) {
        (None, _) => 0.0,
        (Some(a), None) => a.1,
        (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0),
        (Some(a), Some(_)) => a.1,
    }
}

pub(super) fn spacing_head_width(g: Glyph) -> Option<f32> {
    SPACING_HEAD_WIDTHS.iter().find(|h| h.0 == g).map(|h| h.1)
}

pub(super) fn overlap((l1, h1): (f32, f32), (l2, h2): (f32, f32)) -> f32 {
    (h1.min(h2) - l1.max(l2)).max(0.0)
}

impl<'a> Engraver<'a> {
    // ------------------------------------------------------------- spacing --
    /// The width the grace notes before `n` take, right to left: each
    /// grace's accidentals, head and gap.
    pub(super) fn grace_widths(&self, n: &Note) -> Vec<f32> {
        // A lone grace's flag sticks out to the right of its stem.
        let flag = if n.graces.len() == 1 && n.voice % 2 == 1 { 0.55 } else { 0.0 };
        n.graces
            .iter()
            .map(|g| {
                let acc = g.heads.iter().filter_map(|h| h.accidental).map(|a| self.width(a) * GRACE_SCALE + 0.1).fold(0.0f32, f32::max);
                acc + HEAD_W * GRACE_SCALE + GRACE_GAP + flag
            })
            .collect()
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
        let mut push = |part: usize, x0: f32, x1: f32, y0: f32, y1: f32, extra: (f32, f32)| out.push(ColBox { part, x0: x0 + extra.0, x1: x1 + extra.1, y0, y1 });
        const DEFAULT: (f32, f32) = (-DEFAULT_EXTRA_SPACING, DEFAULT_EXTRA_SPACING);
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
                let w = GRACE_TO_MAIN - GRACE_GAP + self.grace_widths(n).iter().sum::<f32>();
                let acc = n.heads.iter().filter(|h| h.accidental.is_some()).map(|h| -h.acc_x).fold(0.0f32, f32::max);
                push(part, n.col_shift - acc - w, n.col_shift - acc, -2.5, 2.5, DEFAULT);
            }
        }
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
            left += GRACE_TO_MAIN - GRACE_GAP + self.grace_widths(n).iter().sum::<f32>();
        }
        let mut right = if n.rest { self.width(rest_glyph(n.value.base)) } else { spacing_head_width(n.head_glyph()).unwrap_or(HEAD_W) };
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

    /// The spring from a barline to the first column after it, ported
    /// from LilyPond's `Staff_spacing::get_spacing` (lily/staff-spacing.cc)
    /// with the BarLine's `next-note` space (`semi-fixed-space` 0.9) and
    /// `merge_springs` (lily/spring.cc): (ideal distance from the
    /// barline's x to the column's heads, stretchability, compressibility).
    /// `right` is the barline's right extent, `boxes` the column's
    /// outline (`column_boxes`), and `fills` whether a lone note fills
    /// the bar (`full-measure-extra-space`).
    pub(super) fn bar_spring(&self, right: f32, boxes: &[ColBox], here: &[&Note], fills: bool) -> (f32, f32, f32) {
        // The least distance (`Paper_column::minimum_distance`, no
        // padding): the column's outline against the barline's right
        // edge, widened by its `extra-spacing-width` (0.1).
        let min_dist = right + BAR_EXTRA_SPACING + boxes.iter().map(|b| -b.x0).fold(0.0f32, f32::max);
        let stems = self.stems(here);
        let staves = self.score.parts.iter().enumerate().filter(|(_, p)| !p.audio).map(|(pi, _)| pi).collect::<Vec<_>>();
        let n = staves.len().max(1) as f32;
        let (mut ideal_sum, mut compress_sum) = (0.0f32, 0.0f32);
        for pi in staves.iter().copied().chain((staves.is_empty()).then_some(0)) {
            // `semi-fixed-space`: half of it fixed, half stretchable.
            let mut fixed = right + NEXT_NOTE_SPACE / 2.0;
            let mut ideal = fixed + NEXT_NOTE_SPACE / 2.0;
            if fills {
                ideal += FULL_MEASURE_EXTRA_SPACE;
            }
            // `optical_correction`: a down-stem beside the barline.
            let optical = stems.iter().filter(|s| s.part == pi && !s.up).map(|s| (s.in_staff() / 7.0).min(1.0) * STAFF_STEM_SPACING_CORRECTION).fold(0.0f32, f32::max);
            fixed += optical;
            ideal += optical;
            // "ensure that the fixed distance will leave a gap of at least
            // 0.3 ss"
            fixed += (0.3 + min_dist - fixed).max(0.0);
            let ideal = ideal.max(fixed);
            ideal_sum += ideal;
            compress_sum += if ideal > fixed { 1.0 / (ideal - fixed) } else { f32::INFINITY };
        }
        let ideal = (ideal_sum / n).max(min_dist + 0.3);
        let compress = if compress_sum.is_finite() && compress_sum > 0.0 { 1.0 / (compress_sum / n) } else { 0.0 };
        (ideal, NEXT_NOTE_SPACE / 2.0, compress)
    }

    /// How far the barline closing bar `mi` reaches left and right of its
    /// x (the bar's `x1`), from the same numbers that draw it: a start
    /// repeat opening the next bar on the line is part of it (".|:",
    /// ":|.|:"), as in LilyPond, whose spacing measures to and from the
    /// barline's drawn extent.
    pub(super) fn bar_extent(&self, mi: usize) -> (f32, f32) {
        let d = self.font.defaults;
        let m = &self.ms[mi];
        let end = m.start + m.len;
        let kind = self.score.barlines.iter().find(|b| b.at == end).map(|b| b.kind);
        let on_line = mi + 1 < self.ms.len();
        let dots = d.repeat_barline_dot_separation + self.width(Glyph::RepeatDot);
        let thin = d.thin_barline_thickness / 2.0;
        let left = match (kind, m.last) {
            (Some(BarKind::Final), _) | (None, true) => d.thick_barline_thickness + d.barline_separation + thin,
            (Some(BarKind::RepeatEnd | BarKind::RepeatBoth), _) => d.thick_barline_thickness + d.barline_separation + dots,
            (Some(BarKind::Double), _) => d.barline_separation + thin,
            (Some(BarKind::RepeatStart), _) if on_line => d.thick_barline_thickness,
            _ => thin,
        };
        let right = match kind {
            Some(BarKind::RepeatStart | BarKind::RepeatBoth) if on_line => d.barline_separation + dots,
            Some(BarKind::Final | BarKind::RepeatEnd) => 0.0,
            _ => thin,
        };
        (left, right)
    }

    /// How far a start repeat opening the line reaches right of the bar's
    /// first x (`x0`), where it is drawn.
    pub(super) fn opening_repeat_extent(&self) -> Option<f32> {
        let d = self.font.defaults;
        let m = self.ms.first()?;
        self.score
            .barlines
            .iter()
            .any(|b| b.at == m.start && matches!(b.kind, BarKind::RepeatStart | BarKind::RepeatBoth))
            .then(|| d.thick_barline_thickness / 2.0 + d.barline_separation + d.repeat_barline_dot_separation + self.width(Glyph::RepeatDot))
    }

    /// Width of the widest head (or rest) in a column.
    pub(super) fn column_head_width(&self, col: &[&Note]) -> f32 {
        col.iter()
            .map(|n| {
                if n.rest {
                    return self.width(rest_glyph(n.value.base));
                }
                let g = n.head_glyph();
                let w = spacing_head_width(g).unwrap_or_else(|| self.width(g));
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
        let sb = self.stems(b);
        self.stems(a)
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
            .reduce(f32::max)
            .unwrap_or(0.0)
    }

    pub(super) fn space(&mut self) {
        let mut x = self.left;
        // System start: clef, key, time.
        let clef_w = self.score.parts.iter().map(|p| self.width(clef_glyph(&p.clef).0)).fold(0.0f32, f32::max);
        x += 0.8 + clef_w + 0.8;
        let nms = self.ms.len();
        // Right edge of the last syllable per (part, verse), and whether it is hyphenated.
        // Per staff and verse: the right edge of the last syllable, whether a
        // hyphen follows it, and how much squeeze the line had accrued at its
        // column (what may be taken between it and the next syllable is
        // limited by the room they have to spare).
        let mut lyric_edge: std::collections::HashMap<(usize, u8), (f32, bool, f32)> = Default::default();
        // Right edge of the last chord symbol per part.
        let mut chord_edge: std::collections::HashMap<usize, (f32, f32)> = Default::default();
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
            // Key and time shown at this barline.
            if let Some(k) = m.key {
                // The widest staff's signature (transposing staves differ).
                let prev_at = if mi == 0 { Frac::ZERO } else { self.ms[mi - 1].start };
                let prev_global = if mi == 0 { 0 } else { key_at(self.score, prev_at) };
                let count = (0..self.score.parts.len().max(1))
                    .map(|pi| {
                        let (now, prev) = (part_key(self.score, pi, k.fifths, m.start), part_key(self.score, pi, prev_global, prev_at));
                        now.unsigned_abs().max(if mi > 0 { prev.unsigned_abs() } else { 0 })
                    })
                    .max()
                    .unwrap_or(0);
                if count > 0 || mi == 0 {
                    x += count as f32 * 1.1 + if count > 0 { 0.8 } else { 0.0 };
                }
            }
            if m.show_time {
                x += self.time_width(&m) + 1.0;
            }
            // From the barline's right edge: a signature after it, or else
            // the first note.
            let signatures = (m.key.is_some() || m.show_time) && mi > 0;
            let bar_right = if mi == 0 { self.opening_repeat_extent().unwrap_or(BAR_HALF_WIDTH) } else { self.bar_extent(mi - 1).1 };
            if signatures {
                x += (bar_right - BAR_HALF_WIDTH).max(0.0);
            }
            let bar_right = if signatures { BAR_HALF_WIDTH } else { bar_right };
            self.ms[mi].x0 = x;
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
                let mut text_rods: Vec<(f32, f32)> = Vec::new();
                let lyric_style = self.opt.text.lyrics;
                let lyric_width = |t: &str| text_width(t, LYRIC_SIZE * lyric_style.scale, lyric_style.bold);
                for n in &here {
                    for l in &n.lyrics {
                        let w = lyric_width(&l.text);
                        if let Some(&(edge, hyphen, at)) = lyric_edge.get(&(n.part, l.verse)) {
                            let least = edge + if hyphen { HYPHEN_GAP } else { WORD_GAP } + w / 2.0 - HEAD_W / 2.0;
                            lyric_min = lyric_min.max(least);
                            text_rods.push((least, at));
                        }
                    }
                }
                let mut boxes = self.column_boxes(&here);
                // A clef change before the column (its own column in
                // LilyPond): its width and padding before the staff's music.
                for c in self.clef_changes.iter().filter(|c| c.1 == t) {
                    let x = boxes.iter().filter(|b| b.part == c.0).map(|b| b.x0).fold(-DEFAULT_EXTRA_SPACING, f32::min);
                    boxes.push(ColBox { part: c.0, x0: x - self.clef_change_width() - 0.5, x1: x, y0: -2.5, y1: 2.5 });
                }
                if j == 0 {
                    // From the barline: LilyPond's StaffSpacing
                    // (`Staff_spacing::get_spacing`), one spring per staff
                    // from the barline's right edge, merged as
                    // `merge_springs` merges them.
                    let (spring, k, c) = self.bar_spring(bar_right, &boxes, &here, cols.len() == 1 && !here.is_empty() && here.iter().any(|n| n.dur + n.dur > m.len));
                    cx += spring;
                    if mi > 0 {
                        stretch += k;
                        squeeze += c;
                    }
                } else {
                    let (spring, k) = ideal(cols[j - 1], t - cols[j - 1], &prev_here).unwrap_or((0.0, 0.0));
                    stretch += k;
                    let spring = spring + self.stem_correction(&prev_here, &here);
                    // `merge_springs`: at least 0.3 more than the notes'
                    // least distance (`Note_spacing::get_spacing`: their
                    // outlines, no padding, PaperColumn's
                    // `skyline-vertical-padding`).
                    let spring = spring.max(Self::box_distance(&outlines[j - 1], &boxes, 0.0, SKYLINE_VERTICAL_PADDING) + MERGED_SPRING_GAP);
                    // The rods (`set_column_rods`): clear of every earlier
                    // column of the bar by PaperColumn's padding.
                    let rod = outlines.iter().zip(&xs).map(|(o, &xk)| xk + Self::box_distance(o, &boxes, COLUMN_PADDING, 0.0)).fold(f32::MIN, f32::max) - cx;
                    // Grace notes squeezed into the note before them would
                    // collide: there the rod holds under compression.
                    squeeze += if here.iter().any(|n| !n.graces.is_empty()) { k.min((spring - rod).max(0.0) / -MAX_COMPRESSION) } else { k };
                    cx += spring.max(rod);
                }
                // A chord symbol here must clear the previous one on its staff.
                for (pi, part) in self.score.parts.iter().enumerate() {
                    if let Some(c) = part.chords.iter().find(|c| c.at == t) {
                        if let Some(&(edge, at)) = chord_edge.get(&pi) {
                            lyric_min = lyric_min.max(edge + 1.0 + 0.3);
                            text_rods.push((edge + 1.0 + 0.3, at));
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
                for (least, at) in text_rods {
                    squeeze = squeeze.min(at + (cx - least) / -MAX_COMPRESSION);
                }
                for (pi, w) in pending_chords.drain(..) {
                    chord_edge.insert(pi, (cx - 0.3 + w, squeeze));
                }
                for n in &here {
                    for l in &n.lyrics {
                        let w = lyric_width(&l.text);
                        lyric_edge.insert((n.part, l.verse), (cx + HEAD_W / 2.0 + w / 2.0, l.hyphen, squeeze));
                    }
                }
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
            let bar_corr = self
                .stems(&prev_here)
                .iter()
                .filter(|s| !s.flag)
                .map(|s| STEM_BEFORE_BAR * s.in_staff() / STEM_LENGTH * if s.up { 1.0 } else { -1.0 })
                .reduce(f32::max)
                .unwrap_or(0.0);
            let bar_left = self.bar_extent(mi).0;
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
                    let bar: Vec<ColBox> = parts.into_iter().map(|part| ColBox { part, x0: -BAR_EXTRA_SPACING, x1: 0.0, y0: -2.0, y1: 2.0 }).collect();
                    xk + Self::box_distance(o, &bar, COLUMN_PADDING, 0.0)
                })
                .fold(f32::MIN, f32::max);
            let mut x1 = (cx + spring).max(bar_rod + bar_left);
            if m.multi > 1 {
                // A multi-bar rest: a little wider for longer ones.
                x1 = x1.max(x + 10.0 + 2.0 * (m.multi as f32).log2());
            }
            if self.notes.iter().filter(|n| n.measure == mi).all(|n| n.whole_bar) {
                x1 = x1.max(x + 8.0); // an empty bar keeps a sensible width
                let k = (ideal_space(m.len, m.shortest) - SPACING_INCREMENT as f32).max(0.1) * self.opt.spacing;
                stretch += k;
                squeeze += k;
            }
            breaks.push((x1, stretch));
            squeezes.push((x1, squeeze));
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
        // Justify: the springs share the extra room by their stretchability.
        // A courtesy signature after the last barline takes its room.
        let tail = self.courtesy_width();
        if let Some(w) = self.width {
            let target = w - self.opt.margin - tail;
            let (total, weights) = if target < x { (squeeze, &squeezes) } else { (stretch, &breaks) };
            if total > 0.0 && (target - x).abs() > 1e-3 {
                // Compressed lines stop short of the springs' minimum.
                let k = ((target - x) / total).max(MAX_COMPRESSION);
                let f = |v: f32| v + k * stretch_at(weights, v);
                for n in self.notes.iter_mut() {
                    n.x = f(n.x);
                }
                for m in self.ms.iter_mut() {
                    m.x0 = f(m.x0);
                    m.x1 = f(m.x1);
                }
                for c in self.out.columns.iter_mut() {
                    c.x = f(c.x);
                }
                x = target;
            }
        }
        self.out.width = x + tail + self.opt.margin;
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
}
