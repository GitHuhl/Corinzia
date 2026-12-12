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

/// An item's outline as boxes: a sloped line (a hairpin's) as a run of
/// short boxes along it, as LilyPond's skylines follow it; anything else
/// its bounding box.
fn outline(i: &Item, font: &crate::font::Font) -> Vec<Rect> {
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
