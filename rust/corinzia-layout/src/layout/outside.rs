//! Marks outside the staff, stacked as LilyPond's
//! `Axis_group_interface::skyline_spacing` stacks them
//! (`axis-group-interface.cc`: `add_grobs_of_one_priority`,
//! `avoid_outside_staff_collisions`): by `outside-staff-priority`, then
//! from the left; each moved from where its side position put it, the
//! least way out from the staff, until it is `outside-staff-padding` clear
//! of what is in the staff and of the marks placed before it (widened by
//! `outside-staff-horizontal-padding`); within one priority
//! `left-to-right-polite`: a mark overlapping the one before it waits for
//! the next pass.
//!
//! Our skylines are boxes (one per drawn item), not LilyPond's outlines.

use super::*;
use crate::skyline::Rect;
use crate::display::Point;

/// `Axis_group_interface::default_outside_staff_padding_`.
pub(super) const OUTSIDE_STAFF_PADDING: f32 = 0.46;

/// `outside-staff-priority` of the grobs we place this way (`define-grobs.scm`).
pub(super) mod priority {
    pub const TRILL: f32 = 50.0; // TrillSpanner
    pub const BAR_NUMBER: f32 = 100.0; // BarNumber
    pub const DYNAMIC: f32 = 250.0; // DynamicLineSpanner
    pub const TEXT_SPANNER: f32 = 350.0; // TextSpanner
    pub const OTTAVA: f32 = 400.0; // OttavaBracket
    pub const TEXT: f32 = 450.0; // TextScript
    pub const VOLTA: f32 = 600.0; // VoltaBracketSpanner
    pub const PEDAL: f32 = 1000.0; // SustainPedalLineSpanner
    pub const METRONOME: f32 = 1300.0; // MetronomeMark
    pub const JUMP: f32 = 1350.0; // JumpScript
    pub const SEGNO_CODA: f32 = 1400.0; // SegnoMark, CodaMark
    pub const REHEARSAL: f32 = 1500.0; // RehearsalMark
}

/// One outside-staff grob: its drawing where its side position put it.
pub(super) struct Outside {
    pub part: usize,
    pub priority: f32,
    pub up: bool,
    pub padding: f32,
    pub horizontal_padding: f32,
    pub items: Vec<Item>,
}

impl Outside {
    pub fn new(part: usize, priority: f32, up: bool, horizontal_padding: f32) -> Self {
        Outside { part, priority, up, padding: OUTSIDE_STAFF_PADDING, horizontal_padding, items: Vec::new() }
    }
    pub fn with_padding(mut self, p: f32) -> Self {
        self.padding = p;
        self
    }
}

/// How far `a` must rise (y decreasing) to be `pad` above `b`, and how far
/// it must fall to be `pad` below it: LilyPond's
/// `Skyline::distance` with `horizon_padding`, on boxes.
fn forbidden(a: &[Rect], b: &[Rect], hp: f32, pad: f32) -> Option<(f32, f32)> {
    let mut up = f32::NEG_INFINITY;
    let mut down = f32::NEG_INFINITY;
    for p in a {
        for q in b {
            if p[0] < q[2] + hp && q[0] < p[2] + hp {
                up = up.max(p[3] - q[1]);
                down = down.max(q[3] - p[1]);
            }
        }
    }
    up.is_finite().then_some((-(down + pad), up + pad))
}

/// `Interval_set::nearest_point (0, dir)` of the complement of the
/// union of `forbidden` (in units of rising): 0 if free, else the end of
/// the forbidden run holding 0 on the side of `dir`.
fn nearest_free(mut f: Vec<(f32, f32)>, up: bool) -> f32 {
    f.retain(|i| i.0 < i.1);
    f.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut runs: Vec<(f32, f32)> = Vec::new();
    for i in f {
        match runs.last_mut() {
            Some(r) if i.0 <= r.1 => r.1 = r.1.max(i.1),
            _ => runs.push(i),
        }
    }
    match runs.iter().find(|r| r.0 < 0.0 && 0.0 < r.1) {
        Some(r) => if up { r.1 } else { r.0 },
        None => 0.0,
    }
}

/// An item's outline as boxes, as LilyPond's skylines follow a stencil's
/// shape rather than its box: a sloped line (a hairpin's), a beam and a
/// slur or tie as runs of short slices along them, text a box per glyph;
/// anything else its bounding box.
pub(super) fn outline(i: &Item, font: &crate::font::Font) -> Vec<Rect> {
    match i {
        Item::Line { from, to, width, .. } if (from.x - to.x).abs() > 1.0 && (from.y - to.y).abs() > 0.05 => {
            let n = (((to.x - from.x).abs() / 1.0).ceil() as usize).clamp(2, 64);
            let h = width / 2.0;
            (0..n)
                .map(|k| {
                    let (a, b) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                    let (x0, y0) = (from.x + (to.x - from.x) * a, from.y + (to.y - from.y) * a);
                    let (x1, y1) = (from.x + (to.x - from.x) * b, from.y + (to.y - from.y) * b);
                    [x0.min(x1), y0.min(y1) - h, x0.max(x1), y0.max(y1) + h]
                })
                .collect()
        }
        // A glyph: its outline in bands, as LilyPond's skyline of a glyph
        // stencil follows its shape.
        Item::Glyph { glyph, at, scale, .. } if glyph & crate::byz_font::BYZ == 0 => match crate::font::Glyph::of_code(*glyph) {
            Some(g) => {
                let bands = font.outline_bands(g, 6);
                if bands.is_empty() {
                    return vec![i.bounds(font)];
                }
                bands.iter().map(|b| [at.x + b.0 * scale, at.y - b.3 * scale, at.x + b.1 * scale, at.y - b.2 * scale]).collect()
            }
            None => vec![i.bounds(font)],
        },
        // A beam: slices about a space wide, each the quad's height there.
        Item::Quad { p, .. } => {
            let (x0, x1) = p.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, q| (a.0.min(q.x), a.1.max(q.x)));
            if x1 - x0 <= 1.0 {
                return vec![i.bounds(font)];
            }
            let n = ((x1 - x0).ceil() as usize).clamp(2, 64);
            // The quad's y range over x in [a, b]: its edges cut there, and its corners within.
            let span_at = |a: f32, b: f32| {
                let mut lo = f32::INFINITY;
                let mut hi = f32::NEG_INFINITY;
                for k in 0..4 {
                    let (u, v) = (p[k], p[(k + 1) % 4]);
                    for x in [a, b] {
                        if (u.x - x) * (v.x - x) <= 0.0 && (u.x - v.x).abs() > 1e-6 {
                            let y = u.y + (v.y - u.y) * (x - u.x) / (v.x - u.x);
                            lo = lo.min(y);
                            hi = hi.max(y);
                        }
                    }
                    if u.x >= a && u.x <= b {
                        lo = lo.min(u.y);
                        hi = hi.max(u.y);
                    }
                }
                (lo, hi)
            };
            (0..n)
                .filter_map(|k| {
                    let (a, b) = (x0 + (x1 - x0) * k as f32 / n as f32, x0 + (x1 - x0) * (k + 1) as f32 / n as f32);
                    let (lo, hi) = span_at(a, b);
                    lo.is_finite().then_some([a, lo, b, hi])
                })
                .collect()
        }
        // A slur or tie: both curves sampled, a slice between samples.
        Item::Crescent { from, c1, c2, to, d1, d2, .. } if (to.x - from.x).abs() > 1.0 => {
            let bez = |p0: Point, p1: Point, p2: Point, p3: Point, t: f32| {
                let u = 1.0 - t;
                pt(u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x, u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y)
            };
            let n = (((to.x - from.x).abs()).ceil() as usize).clamp(4, 64);
            let pts: Vec<(Point, Point)> = (0..=n).map(|k| {
                let t = k as f32 / n as f32;
                (bez(*from, *c1, *c2, *to, t), bez(*from, *d1, *d2, *to, t))
            }).collect();
            pts.windows(2)
                .map(|w| {
                    let q = [w[0].0, w[0].1, w[1].0, w[1].1];
                    q.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |r, p| [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)])
                })
                .collect()
        }
        // Text: a box per glyph, as LilyPond's skyline of a text stencil
        // follows its glyphs' outlines
        // (`grob::always-vertical-skylines-from-stencil`).
        Item::Text { text, at, size, italic, bold, anchor, angle, .. } if *angle == 0.0 => {
            let x0 = at.x - crate::display::text_width(text, *size, *bold) * (*anchor as f32) / 2.0;
            match crate::display::text_glyph_boxes(text, *size, *italic, *bold) {
                Some(g) if !g.is_empty() => g.iter().map(|b| [x0 + b[0], at.y - b[3], x0 + b[1], at.y - b[2]]).collect(),
                _ => vec![i.bounds(font)],
            }
        }
        _ => vec![i.bounds(font)],
    }
}

impl<'a> Engraver<'a> {
    /// Queues a mark to be placed outside the staff.
    pub(super) fn outside(&mut self, o: Outside) {
        if !o.items.is_empty() {
            self.outside.push(o);
        }
    }

    /// Places the queued marks, staff by staff, and adds them to the staff's skyline.
    pub(super) fn place_outside(&mut self) {
        let mut all = std::mem::take(&mut self.outside);
        let font = self.font;
        let bounds = |o: &Outside| -> Vec<Rect> { o.items.iter().flat_map(|i| outline(i, font)).filter(|r| r.iter().all(|v| v.is_finite())).collect() };
        let left = |o: &Outside| bounds(o).iter().map(|r| r[0]).fold(f32::INFINITY, f32::min);
        all.sort_by(|a, b| (a.part, a.priority).partial_cmp(&(b.part, b.priority)).unwrap().then(left(a).total_cmp(&left(b))));
        let mut i = 0;
        while i < all.len() {
            let part = all[i].part;
            // What is in the staff: padding 0, no horizontal padding.
            let inside: Vec<Rect> = self.sky[part].occupied().copied().collect();
            // Placed marks per side: boxes, padding, horizontal padding.
            let mut placed: [Vec<(Vec<Rect>, f32, f32)>; 2] = [vec![(inside.clone(), 0.0, 0.0)], vec![(inside, 0.0, 0.0)]];
            let mut j = i;
            while j < all.len() && all[j].part == part {
                // One priority.
                let mut k = j;
                while k < all.len() && all[k].part == part && all[k].priority == all[j].priority {
                    k += 1;
                }
                let mut pending: Vec<usize> = (j..k).collect();
                while !pending.is_empty() {
                    let mut last_end = [f32::NEG_INFINITY; 2];
                    let mut skipped = Vec::new();
                    for &e in &pending {
                        let o = &all[e];
                        let side = o.up as usize;
                        let b = bounds(o);
                        let (x0, x1) = b.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, r| (a.0.min(r[0]), a.1.max(r[2])));
                        if x0 - o.horizontal_padding <= last_end[side] {
                            skipped.push(e);
                            continue;
                        }
                        last_end[side] = x1 + o.horizontal_padding;
                        let f = placed[side].iter().filter_map(|(ob, op, oh)| forbidden(&b, ob, o.horizontal_padding.max(*oh), o.padding.max(*op))).collect();
                        let rise = nearest_free(f, o.up);
                        let o = &mut all[e];
                        o.items = std::mem::take(&mut o.items).into_iter().map(|it| it.translated(0.0, -rise)).collect();
                        let moved: Vec<Rect> = b.iter().map(|r| [r[0], r[1] - rise, r[2], r[3] - rise]).collect();
                        placed[side].push((moved, o.padding, o.horizontal_padding));
                    }
                    pending = skipped;
                }
                j = k;
            }
            for o in &mut all[i..j] {
                for it in std::mem::take(&mut o.items) {
                    self.place(part, it);
                }
            }
            i = j;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rises_clear_of_what_is_under_it() {
        let a = [[0.0, -1.0, 2.0, 0.0]];
        let b = [[1.0, -0.5, 3.0, 1.0]];
        let (lo, hi) = forbidden(&a, &b, 0.0, 0.46).unwrap();
        assert!((hi - 0.96).abs() < 1e-6 && lo < 0.0);
        assert!((nearest_free(vec![(lo, hi)], true) - 0.96).abs() < 1e-6);
        assert_eq!(nearest_free(vec![(0.5, 1.0)], true), 0.0);
        assert!(forbidden(&a, &[[2.5, 0.0, 3.0, 1.0]], 0.2, 0.46).is_none());
        assert!(forbidden(&a, &[[2.1, 0.0, 3.0, 1.0]], 0.2, 0.46).is_some());
    }
}
