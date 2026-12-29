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

/// `Axis_group_interface::default_outside_staff_padding_`.
pub(super) const OUTSIDE_STAFF_PADDING: f32 = 0.46;

/// `outside-staff-priority` of the grobs we place this way (`define-grobs.scm`).
pub(super) mod priority {
    pub const TRILL: f32 = 50.0; // TrillSpanner
    pub const FERMATA: f32 = 75.0; // Script fermata (`script.scm`)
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

impl<'a> Engraver<'a> {
    /// Queues a mark to be placed outside the staff.
    pub(super) fn outside(&mut self, o: Outside) {
        if !o.items.is_empty() {
            self.outside.push(o);
        }
    }

    /// Places the queued marks, staff by staff, and adds them to the staff's skyline.
    pub(super) fn place_outside(&mut self) {
        use crate::shape::{item_pair, SkyPair};
        let mut all = std::mem::take(&mut self.outside);
        let font = self.font;
        // Each mark's skylines (`vertical-skylines` from its stencil).
        let pairs: Vec<SkyPair> = all.iter().map(|o| SkyPair::merge_all(o.items.iter().map(|i| item_pair(i, font)).collect())).collect();
        let extent = |o: &Outside| o.items.iter().map(|i| i.bounds(font)).filter(|r| r.iter().all(|v| v.is_finite())).fold((f32::INFINITY, f32::NEG_INFINITY), |a, r| (a.0.min(r[0]), a.1.max(r[2])));
        let extents: Vec<(f32, f32)> = all.iter().map(extent).collect();
        let boxes: Vec<[f32; 4]> = all.iter().map(|o| o.items.iter().map(|i| i.bounds(font)).filter(|r| r.iter().all(|v| v.is_finite())).fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])])).collect();
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by(|&a, &b| (all[a].part, all[a].priority).partial_cmp(&(all[b].part, all[b].priority)).unwrap().then(extents[a].0.total_cmp(&extents[b].0)));
        let mut i = 0;
        while i < order.len() {
            let part = all[order[i]].part;
            // What is in the staff: padding 0, no horizontal padding
            // (`skyline_spacing`'s first entry).
            let mut inside = (*self.sky[part].pair()).clone();
            // The staff's own skyline is its stencil's, the outer lines'
            // thickness included (`staff-symbol.cc`).
            let half = self.font.defaults.staff_line_thickness / 2.0;
            for st in self.out.staves.iter().filter(|st| st.part == part) {
                inside.merge(&SkyPair::from_box([st.left, st.top - half, st.right, st.top + 4.0 + half]));
            }
            // Placed marks: skylines, padding, horizontal padding (both
            // sides alike: LilyPond keeps one list per direction, each
            // holding the staff and the marks on that side).
            let mut placed: [Vec<(SkyPair, f64, f64)>; 2] = [vec![(inside.clone(), 0.0, 0.0)], vec![(inside, 0.0, 0.0)]];
            let mut j = i;
            while j < order.len() && all[order[j]].part == part {
                // One priority.
                let mut k = j;
                while k < order.len() && all[order[k]].part == part && all[order[k]].priority == all[order[j]].priority {
                    k += 1;
                }
                // `left-to-right-polite`: a mark overlapping the one before
                // it (widened by its horizontal padding) waits a pass.
                let mut pending: Vec<usize> = order[j..k].to_vec();
                while !pending.is_empty() {
                    let mut last_end = [f32::NEG_INFINITY; 2];
                    let mut skipped = Vec::new();
                    for &e in &pending {
                        let o = &all[e];
                        let side = o.up as usize;
                        let (x0, x1) = extents[e];
                        if x0 - o.horizontal_padding <= last_end[side] {
                            skipped.push(e);
                            continue;
                        }
                        last_end[side] = x1 + o.horizontal_padding;
                        // `avoid_outside_staff_collisions`.
                        let me = &pairs[e];
                        let (pad, hp) = (o.padding as f64, o.horizontal_padding as f64);
                        // (Padded sideways once per padding, not per neighbour.)
                        let mut padded: Vec<(f64, crate::contour::Contour, crate::contour::Contour)> = Vec::new();
                        let f: Vec<(f32, f32)> = placed[side]
                            .iter()
                            .enumerate()
                            .filter_map(|(n, (other, op, oh))| {
                                let (p, h) = (pad.max(*op), hp.max(*oh));
                                let k = match padded.iter().position(|q| q.0 == h) {
                                    Some(k) => k,
                                    None => {
                                        padded.push((h, me.down.padded(h), me.up.padded(h)));
                                        padded.len() - 1
                                    }
                                };
                                // Over a line of chord names the mark clears
                                // that line as a whole: it is stacked as a box
                                // above the line's skyline, not nested in it.
                                if n == 0 && self.above_line {
                                    let b = boxes[e];
                                    let bx = SkyPair::from_box(b);
                                    let up = bx.down.padded(h).distance(&other.up, 0.0) + p;
                                    return up.is_finite().then_some((f32::NEG_INFINITY, up as f32));
                                }
                                let up = padded[k].1.distance(&other.up, 0.0) + p;
                                let down = padded[k].2.distance(&other.down, 0.0) + p;
                                // A Score mark on a line of its own above the staff's
                                // (chord names): it sits wholly above what is there.
                                let low = if n == 0 && self.above_line { if o.up { f32::NEG_INFINITY } else { -down as f32 } } else { -down as f32 };
                                let high = if n == 0 && self.above_line && !o.up { f32::INFINITY } else { up as f32 };
                                (up.is_finite() && down.is_finite()).then_some((low, high))
                            })
                            .collect();
                        let rise = nearest_free(f, o.up);
                        let o = &mut all[e];
                        o.items = std::mem::take(&mut o.items).into_iter().map(|it| it.translated(0.0, -rise)).collect();
                        let mut moved = pairs[e].clone();
                        moved.translate(0.0, -rise as f64);
                        placed[side].push((moved, pad, hp));
                    }
                    pending = skipped;
                }
                j = k;
            }
            for &e in &order[i..j] {
                for it in std::mem::take(&mut all[e].items) {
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
    fn nearest_free_point() {
        assert!((nearest_free(vec![(-1.0, 0.96)], true) - 0.96).abs() < 1e-6);
        assert!((nearest_free(vec![(-1.0, 0.96)], false) + 1.0).abs() < 1e-6);
        assert_eq!(nearest_free(vec![(0.5, 1.0)], true), 0.0);
    }
}
