//! Ties: their shape, placement and directions.
//!
//! Ported from GNU LilyPond (`lily/tie-formatting-problem.cc`,
//! `lily/tie-configuration.cc`, `lily/tie.cc`), Copyright (C) 1997–2026
//! Han-Wen Nienhuys, Jan Nieuwenhuizen and the LilyPond authors, under the
//! GNU General Public License, version 3 or later (see
//! `THIRD-PARTY-NOTICES.md`).

use super::*;

/// A tie's indent and height for its width: LilyPond's slur shape law
/// with the Tie's details (height limit 1, ratio 1/3).
pub(super) fn tie_shape(width: f32) -> (f32, f32) {
    const H_INF: f32 = 1.0;
    const RATIO: f32 = 0.333;
    let max_fraction = 1.0 / 3.1;
    let height = 2.0 / std::f32::consts::PI * (std::f32::consts::PI / 2.0 * width * RATIO / H_INF).atan() * H_INF;
    let q = 2.0 * H_INF / max_fraction;
    (2.0 * H_INF - q * q * max_fraction / (width + q), height)
}

/// `Tie_details`: `skyline-padding`, `note-head-gap`, `stem-gap`,
/// `intra-space-threshold` (`define-grobs.scm`).
const SKYLINE_PADDING: f32 = 0.05;
const X_GAP: f32 = 0.2;
const STEM_GAP: f32 = 0.35;

/// One side of a chord as a tie sees it: `Tie_formatting_problem::
/// set_chord_outline`. Boxes (x0, x1, y0, y1; y up from the middle line,
/// in spaces), read as a skyline along y facing the tie (`right`: the
/// chord on the tie's left, its right edge counts), padded by
/// `skyline-padding`, never short of the heads' far edge.
#[derive(Debug)]
pub(super) struct Outline {
    right: bool,
    boxes: Vec<[f32; 4]>,
    floor: f32,
    /// The stem's box, which the tie keeps `stem-gap` from where it is at
    /// the tie's height.
    stem: Option<[f32; 4]>,
    /// The tied head's x extent (none at a line break).
    head: Option<(f32, f32)>,
}

impl Outline {
    /// The side of a tie broken at a line break: no chord, only the break's
    /// column, held at the edge of what it has on the staff
    /// (`set_chord_outline`: `set_minimum_height` of the column's
    /// `staff_extent`).
    fn at_break(right: bool, edge: f32) -> Outline {
        Outline { right, boxes: Vec::new(), floor: edge, stem: None, head: None }
    }

    /// `Skyline::max_height`: how far the chord reaches towards the tie.
    fn extremal(&self) -> f32 {
        let edges = self.boxes.iter().map(|b| if self.right { b[1] } else { b[0] }).chain(self.stem.map(|b| if self.right { b[1] } else { b[0] }));
        if self.right { edges.fold(self.floor, f32::max) } else { edges.fold(self.floor, f32::min) }
    }

    /// `Skyline::height` of the padded outline at `y` (`Skyline::padded`:
    /// each building held `p` further each way, then sloping back over `p`).
    fn at(&self, y: f32) -> f32 {
        let p = SKYLINE_PADDING;
        let mut best = self.floor;
        for b in &self.boxes {
            let edge = if self.right { b[1] } else { b[0] };
            let out = if y < b[2] - p { b[2] - p - y } else if y > b[3] + p { y - b[3] - p } else { 0.0 };
            if out > p {
                continue;
            }
            let v = if self.right { edge - out } else { edge + out };
            best = if self.right { best.max(v) } else { best.min(v) };
        }
        best
    }
}

/// `get_attachment`, narrowed for a flat tie by the outline a quarter of
/// `intra-space-threshold` further out, less `note-head-gap` each end, and
/// kept `stem-gap` from a stem at its height (`generate_configuration`).
/// `y`: the tie's tips, `dir` its direction (+1 up), `h` its height.
pub(super) fn attachment(left: &Outline, right: &Outline, y: f32, dir: f32, flat: bool) -> (f32, f32) {
    let (mut a, mut b) = (left.at(y), right.at(y));
    if flat {
        let y2 = y + dir * 1.25 * 0.25;
        a = a.max(left.at(y2));
        b = b.min(right.at(y2));
    }
    a += X_GAP;
    b -= X_GAP;
    if let Some(s) = left.stem.filter(|s| s[2] <= y && y <= s[3]) {
        a = a.max(s[1] + STEM_GAP);
    }
    if let Some(s) = right.stem.filter(|s| s[2] <= y && y <= s[3]) {
        b = b.min(s[0] - STEM_GAP);
    }
    (a, b)
}

impl<'a> Engraver<'a> {
    /// Ties, shaped and placed as LilyPond places them
    /// (`lily/tie-formatting-problem.cc`, `lily/tie-configuration.cc`,
    /// `lily/tie.cc`, the Tie details in `scm/define-grobs.scm`; GNU
    /// LilyPond, GPL-3.0-or-later): LilyPond's slur shape with the tie's
    /// height limit (1) and ratio (1/3); ends 0.2 from the heads (0.35 past
    /// a stem in the way); each tie half a space out from its head (in the
    /// space beside a head on a line), a short tie centred in its space or
    /// kept off the line, a tall one with its peak clear of the lines; a
    /// chord's ties on one side moved apart where they would touch.
    pub(super) fn draw_ties(&mut self) {
        const NOTE_HEAD_GAP: f32 = 0.2;
        const INTRA_SPACE_THRESHOLD: f32 = 1.25;
        const TIP_STAFF_LINE_CLEARANCE: f32 = 0.45;
        const CENTER_STAFF_LINE_CLEARANCE: f32 = 0.6;
        const OUTER_TIE_VERTICAL_GAP: f32 = 0.25;
        const TIE_TIE_COLLISION_DISTANCE: f32 = 0.45;
        let d = self.font.defaults;
        let mut by_id: std::collections::HashMap<u64, Vec<usize>> = Default::default();
        for (k, it) in self.out.items.iter().enumerate() {
            by_id.entry(it.id()).or_default().push(k);
        }
        let system_end = self.ms.last().map(|m| m.x1).unwrap_or(self.left);
        let mut items = Vec::new();
        // `generate_configuration`: a tie from x0 to x1 for the head at
        // `pos` (half spaces up from the middle line), `extra` half spaces
        // further out, on side `dir` (+1 down); `chord`: the chord's head
        // positions. Gives the ends' page y and the height.
        // `get_configuration` at tie position `p` (half spaces up).
        // `dots`: the left note's dots (x, staff position): a tie at a dot's
        // position moves a quarter space out, untuned.
        // Each tie's chord outlines, by the tie's id: its ends follow them
        // at its height (`get_attachment`); without them (ties into or out
        // of a system) the ends given stand.
        // (Keyed by the tie's id and its start: the pieces of a held note share ids.)
        let outlines: std::cell::RefCell<std::collections::HashMap<(u64, u32), (Outline, Outline)>> = Default::default();
        let configure_at = |x0: f32, x1: f32, pos: i32, p: i32, chord: (i32, i32), top: f32, dir: f32, dots: &[(f32, i32)], id: u64| -> (f32, f32, f32, f32) {
            let up = -dir; // LilyPond's direction, y up
            let o = outlines.borrow();
            let o = o.get(&(id, x0.to_bits()));
            let ends = |yy: f32, h: f32| match o {
                Some((l, r)) => attachment(l, r, yy, up, h < INTRA_SPACE_THRESHOLD * 0.5),
                None => (x0, x1),
            };
            let y = p as f32 * 0.5;
            let done = |delta: f32| {
                // Narrowed when flat by its unnarrowed height (`conf->height`).
                let (a, b) = ends(y + delta, f32::INFINITY);
                let (a, b) = ends(y + delta, tie_shape((b - a).max(0.6)).1);
                let (_, h) = tie_shape((b - a).max(0.6));
                (top + 2.0 - (y + delta), h, a, b)
            };
            if dots.iter().any(|d| d.1 == p) {
                return done(up * 0.25);
            }
            let on_line = |q: i32| q % 2 == 0 && (-4..=4).contains(&q);
            let head_edge = pos as f32 * 0.5 + up * 0.5;
            let mut delta = 0.0;
            if (head_edge - y).abs() < 0.25 && !on_line(p) {
                delta = head_edge - y + up * OUTER_TIE_VERTICAL_GAP;
            }
            let (a, b) = ends(y + delta, f32::INFINITY);
            let (_, h) = tie_shape((b - a).max(0.6));
            let within_staff = (-3..=3).contains(&p);
            if (chord.0..=chord.1).contains(&p) || within_staff {
                if h < INTRA_SPACE_THRESHOLD * 0.5 {
                    if on_line(p) {
                        delta += up * TIP_STAFF_LINE_CLEARANCE * 0.5;
                    } else if within_staff {
                        // Its ends and its peak either side of the space's middle.
                        delta = -up * 0.375 * h;
                    }
                } else {
                    let top_y = y + delta + up * h;
                    let r = (top_y * 2.0).round() as i32;
                    if (top_y * 2.0 - r as f32).abs() < CENTER_STAFF_LINE_CLEARANCE && on_line(r) {
                        delta = (r as f32 + CENTER_STAFF_LINE_CLEARANCE * up) * 0.5 - top_y;
                    }
                }
            }
            done(delta)
        };
        let configure = |x0: f32, x1: f32, pos: i32, extra: i32, chord: (i32, i32), top: f32, dir: f32, dots: &[(f32, i32)], id: u64| -> (f32, f32, f32, f32) {
            configure_at(x0, x1, pos, pos - dir as i32 * (1 + extra), chord, top, dir, dots, id)
        };
        // A single tie: LilyPond's variations (the other direction, and up
        // to three half spaces either way) scored by `score_configuration`
        // and `score_aptitude` (too short, tips or peak on a line, far from
        // its head, the wrong way, the stem's way); the best one.
        let single = |x0: f32, x1: f32, pos: i32, base_dir: f32, stem: Option<f32>, chord: (i32, i32), top: f32, dots: &[(f32, i32)], id: u64| -> (f32, f32, f32, f32, f32) {
            const DOT_COLLISION_PENALTY: f32 = 0.25;
            const DOT_COLLISION_CLEARANCE: f32 = 0.25;
            const MIN_LENGTH: f32 = 1.0;
            const MIN_LENGTH_PENALTY_FACTOR: f32 = 26.0;
            const STAFF_LINE_COLLISION_PENALTY: f32 = 5.0;
            const WRONG_DIRECTION_OFFSET_PENALTY: f32 = 10.0;
            const VERTICAL_DISTANCE_PENALTY_FACTOR: f32 = 7.0;
            const SAME_DIR_AS_STEM_PENALTY: f32 = 8.0;
            const HORIZONTAL_DISTANCE_PENALTY_FACTOR: f32 = 10.0;
            let peak = |eps: f32, threshold: f32, x: f32| if x < 0.0 { 1.0 } else { (-eps * (x - threshold) / ((x + eps) * threshold)).max(0.0) };
            let convex = |standard: f32, factor: f32, x: f32| ((factor * x / standard).exp() - 1.0) / (factor.exp() - 1.0);
            let on_line = |q: i32| q % 2 == 0 && (-4..=4).contains(&q);
            let p0 = pos - base_dir as i32;
            let mut cands: Vec<(i32, f32)> = vec![(p0, base_dir), (p0, -base_dir)];
            for i in 1..4 {
                for d in [1.0f32, -1.0] {
                    cands.push((p0 - d as i32 * i, d));
                }
            }
            let mut best = (f32::INFINITY, 0.0, 0.0, base_dir, x0, x1);
            let key = (id, x0.to_bits());
            for (p, dir) in cands {
                let (y, h, x0, x1) = configure_at(x0, x1, pos, p, chord, top, dir, dots, id);
                let up = -dir;
                let tip_y = top + 2.0 - y; // y up from the middle line
                let mut sc = MIN_LENGTH_PENALTY_FACTOR * peak(0.33 * MIN_LENGTH, MIN_LENGTH, x1 - x0);
                let top_pos = 2.0 * (tip_y + up * h);
                if on_line(top_pos.round() as i32) {
                    sc += STAFF_LINE_COLLISION_PENALTY * peak(0.06, 0.6, (top_pos - top_pos.round()).abs());
                }
                let tip_pos = 2.0 * tip_y;
                let rt = tip_pos.round() as i32;
                if on_line(rt) && ((chord.0..=chord.1).contains(&rt) || (-3..=3).contains(&rt)) {
                    sc += STAFF_LINE_COLLISION_PENALTY * peak(0.045, 0.45, (tip_pos - tip_pos.round()).abs());
                }
                let head_y = pos as f32 * 0.5;
                if (tip_y - head_y).signum() != up {
                    sc += WRONG_DIRECTION_OFFSET_PENALTY;
                }
                sc += VERTICAL_DISTANCE_PENALTY_FACTOR * convex(1.0, 0.9, ((tip_y - head_y).abs() - 0.5).max(0.0));
                // A dot under the curve: penalised within a quarter space.
                let indent = tie_shape(x1 - x0).0.min((x1 - x0) / 3.1);
                for &(dx, dp) in dots {
                    if dx < x0 || dx > x1 {
                        continue;
                    }
                    let curve = crate::slur::Bezier([(x0, y), (x0 + indent, y + dir * h), (x1 - indent, y + dir * h), (x1, y)]);
                    let dist = ((top + 2.0 - dp as f32 * 0.5) - curve.y_at(dx)).abs();
                    sc += DOT_COLLISION_PENALTY * peak(0.1 * DOT_COLLISION_CLEARANCE, DOT_COLLISION_CLEARANCE, dist);
                }
                // Each end's distance from its head (`score_aptitude`).
                if let Some((l, r)) = outlines.borrow().get(&key) {
                    for (head, x) in [(l.head, x0), (r.head, x1)].into_iter().filter_map(|(h, x)| h.map(|h| (h, x))) {
                        let dist = (head.0 - x).max(x - head.1).max(0.0);
                        sc += HORIZONTAL_DISTANCE_PENALTY_FACTOR * convex(1.25, 1.0, dist);
                    }
                }
                match stem {
                    Some(st) if st == up => sc += SAME_DIR_AS_STEM_PENALTY,
                    None if pos != 0 && (pos as f32).signum() != up => sc += SAME_DIR_AS_STEM_PENALTY,
                    _ => {}
                }
                if sc < best.0 {
                    best = (sc, y, h, dir, x0, x1);
                }
            }
            (best.1, best.2, best.3, best.4, best.5)
        };
        let shape = |x0: f32, x1: f32, y: f32, h: f32, dir: f32, id: u64| {
            let x1 = x1.max(x0 + 0.6);
            let w = x1 - x0;
            let indent = tie_shape(w).0.min(w / 3.1);
            let c = |x: f32, hh: f32| pt(x, y + dir * hh);
            Item::Crescent {
                from: pt(x0, y),
                c1: c(x0 + indent, h + d.tie_midpoint_thickness / 2.0),
                c2: c(x1 - indent, h + d.tie_midpoint_thickness / 2.0),
                to: pt(x1, y),
                d1: c(x0 + indent, h - d.tie_midpoint_thickness / 2.0),
                d2: c(x1 - indent, h - d.tie_midpoint_thickness / 2.0),
                id,
            }
        };
        // A chord's ties (x0, x1, pos, dir, id): placed, those on one side
        // moved out a half space at a time while their middles are nearer
        // than LilyPond's tie-tie collision distance.
        let place = |ties: &[(f32, f32, i32, f32, u64)], chord: (i32, i32), top: f32, stem: Option<f32>, dots: &[(f32, i32)]| -> Vec<Item> {
            if let [(x0, x1, pos, dir, id)] = *ties {
                let (y, h, dir, x0, x1) = single(x0, x1, pos, dir, stem, chord, top, dots, id);
                return vec![shape(x0, x1, y, h, dir, id)];
            }
            let mut extra = vec![0i32; ties.len()];
            let at = |k: usize, extra: &[i32]| {
                let (x0, x1, pos, dir, id) = ties[k];
                let (y, h, x0, x1) = configure(x0, x1, pos, extra[k], chord, top, dir, dots, id);
                (y, h, y + dir * 0.75 * h, x0, x1)
            };
            for _ in 0..3 {
                let mut moved = false;
                for side in [1.0f32, -1.0] {
                    // Inner to outer on this side.
                    let mut idx: Vec<usize> = (0..ties.len()).filter(|&k| ties[k].3 == side).collect();
                    idx.sort_by_key(|&k| ties[k].2 * -(side as i32));
                    for w in idx.windows(2) {
                        let (a, b) = (at(w[0], &extra).2, at(w[1], &extra).2);
                        if (a - b).abs() < TIE_TIE_COLLISION_DISTANCE + d.tie_midpoint_thickness {
                            extra[w[1]] += 1;
                            moved = true;
                        }
                    }
                }
                if !moved {
                    break;
                }
            }
            (0..ties.len())
                .map(|k| {
                    let (_, _, _, dir, id) = ties[k];
                    let (y, h, _, x0, x1) = at(k, &extra);
                    shape(x0, x1, y, h, dir, id)
                })
                .collect()
        };
        for i in 0..self.notes.len() {
            let n = &self.notes[i];
            if n.rest {
                continue;
            }
            // LilyPond's tie directions (`Tie::get_default_dir`,
            // `set_ties_config_standard_directions`): a single tie away from
            // the stems (by its place on the staff without one); in a chord
            // the lowest down, the highest up, a second split, the rest by
            // their side of the middle line. (+1 down, −1 up.)
            let tied: Vec<i32> = n.heads.iter().filter(|h| h.tie_out || h.tied_in || n.let_ring).map(|h| h.pos).collect();
            let side = |h: &Head| -> f32 {
                if tied.len() <= 1 {
                    return if n.has_stem() {
                        if n.stem_up { 1.0 } else { -1.0 }
                    } else if h.pos < 0 {
                        1.0
                    } else {
                        -1.0
                    };
                }
                let i = tied.iter().position(|&p| p == h.pos).unwrap_or(0);
                if i == 0 {
                    return 1.0;
                }
                if i + 1 == tied.len() {
                    return -1.0;
                }
                // A second: its lower tie down, its upper up (the lower pair first).
                if tied[i] - tied[i - 1] <= 1 {
                    return -1.0;
                }
                if tied[i + 1] - tied[i] <= 1 {
                    return 1.0;
                }
                if h.pos > 0 { -1.0 } else { 1.0 }
            };
            // The next piece of the same voice (in this system).
            let next = self.notes[i + 1..].iter().find(|o| o.part == n.part && o.voice == n.voice && o.start >= n.start + n.dur);
            let top = self.top(n.part);
            let chord = (n.heads[0].pos, n.heads[n.heads.len() - 1].pos);
            let mut out: Vec<(f32, f32, i32, f32, u64)> = Vec::new();
            // Let ring: a short tie from each head into nothing.
            if n.let_ring {
                // `Tie_formatting_problem::from_semi_ties`: the open end is
                // held 1.5 past the chord's outline (heads, dots, stem, flag);
                // the start is the outline at the tie's height.
                for h in n.heads.iter().filter(|h| !h.tie_out) {
                    let dir = side(h);
                    let x0 = n.x + h.shift + HEAD_W + NOTE_HEAD_GAP;
                    let Some(l) = self.chord_outline(i, true, h.id, &by_id) else { continue };
                    let end = l.extremal() + 1.5;
                    outlines.borrow_mut().insert((h.id, x0.to_bits()), (l, Outline::at_break(false, end)));
                    out.push((x0, end - NOTE_HEAD_GAP, h.pos, dir, h.id));
                }
            }
            for h in n.heads.iter().filter(|h| h.tie_out) {
                let dir = side(h);
                let y = self.y(n.part, h.pos);
                // Past the left note's stem when the stem is on the tie's right
                // and reaches its height.
                let stem_in_way = n.has_stem() && n.stem_up && (n.stem_end.min(y)..=n.stem_end.max(y)).contains(&(y - dir * 0.1));
                let x0 = if stem_in_way { n.stem_x + 0.35 } else { n.x + h.shift + HEAD_W + NOTE_HEAD_GAP };
                match next {
                    Some(nx) if nx.start == n.start + n.dur => {
                        if let Some(h2) = nx.heads.iter().find(|x| x.dia == h.dia && x.alter == h.alter) {
                            let j = i + 1 + self.notes[i + 1..].iter().position(|o| std::ptr::eq(o, nx)).unwrap_or(0);
                            if let (Some(l), Some(r)) = (self.chord_outline(i, true, h.id, &by_id), self.chord_outline(j, false, h2.id, &by_id)) {
                                outlines.borrow_mut().insert((h.id, x0.to_bits()), (l, r));
                            }
                            out.push((x0, nx.x + h2.shift - NOTE_HEAD_GAP, h.pos, dir, h.id));
                        }
                    }
                    // Continues in the next system: to the end of this one,
                    // where the break's column on the staff begins.
                    None if n.start + n.dur >= self.range.1 => {
                        let end = self.break_column_edge(n.part, false).unwrap_or(system_end);
                        if let Some(l) = self.chord_outline(i, true, h.id, &by_id) {
                            outlines.borrow_mut().insert((h.id, x0.to_bits()), (l, Outline::at_break(false, end)));
                        }
                        out.push((x0, end - NOTE_HEAD_GAP, h.pos, dir, h.id));
                    }
                    _ => {}
                }
            }
            // The stems' direction (LilyPond's, +1 up), for a single tie.
            let stem = n.has_stem().then_some(if n.stem_up { 1.0 } else { -1.0 });
            // The note's dots, as drawn: (x, staff position).
            let dots: Vec<(f32, i32)> = self
                .out
                .items
                .iter()
                .filter_map(|it| match it {
                    Item::Glyph { glyph, at, id, .. } if *id == n.id && *glyph == Glyph::Dot.codepoint() => Some((at.x, ((top + 2.0 - at.y) * 2.0).round() as i32)),
                    _ => None,
                })
                .collect();
            items.extend(place(&out, chord, top, stem, &dots));
            // Arriving from the previous system: from just before the note.
            let first_here = !self.notes[..i].iter().any(|o| o.part == n.part && o.voice == n.voice);
            if first_here && n.start == self.range.0 {
                // From where the line's starting column on the staff ends.
                let start = self.break_column_edge(n.part, true);
                let arriving: Vec<(f32, f32, i32, f32, u64)> = n
                    .heads
                    .iter()
                    .filter(|h| h.tied_in)
                    .map(|h| {
                        let x0 = start.map_or(n.x + h.shift - 2.2, |s| s + NOTE_HEAD_GAP);
                        if let (Some(s), Some(r)) = (start, self.chord_outline(i, false, h.id, &by_id)) {
                            outlines.borrow_mut().insert((h.id, x0.to_bits()), (Outline::at_break(true, s), r));
                        }
                        (x0, n.x + h.shift - NOTE_HEAD_GAP, h.pos, side(h), h.id)
                    })
                    .collect();
                items.extend(place(&arriving, chord, top, n.has_stem().then_some(if n.stem_up { 1.0 } else { -1.0 }), &[]));
            }
        }
        self.out.items.extend(items);
    }

    /// `set_chord_outline` for note `k`'s heads, on the tie's left
    /// (`right`: the chord's right side faces the tie) or right, from what
    /// is drawn: each head's box (its glyph's width, a space tall at its
    /// staff position), the dots (left only), the stem from its root head to
    /// its end, widened by a twentieth of a space, its flag (left only), or
    /// without a stem the heads' height from their centre outwards; the
    /// accidentals (right only); and beyond the outermost heads, up and
    /// down, a box reaching the head's centre (LilyPond's
    /// `linear_combination (-dir / 2)` is of integers: 0). Never short of
    /// the heads' far edge (`set_minimum_height`).
    /// The edge of the break's column on staff `part`, from what is drawn
    /// there: at the line's start (`start`) the right edge of its clef,
    /// key and time; at its end the left edge of its barline (and what
    /// follows it).
    fn break_column_edge(&self, part: usize, start: bool) -> Option<f32> {
        let top = self.top(part);
        let notes = self.notes.iter().filter(|o| o.part == part).map(|o| o.x);
        let (first, last) = notes.fold((f32::INFINITY, f32::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
        let system_end = self.ms.last().map(|m| m.x1)?;
        let on_staff = |b: &[f32; 4]| b[1] < top + 4.0 && b[3] > top;
        let font = self.font;
        let found = self.out.items.iter().filter(|it| it.id() == 0).map(|it| it.bounds(font)).filter(on_staff);
        if start {
            found.filter(|b| b[0] >= self.left - 0.01 && b[2] < first).map(|b| b[2]).fold(None, |a: Option<f32>, x| Some(a.map_or(x, |a| a.max(x))))
        } else {
            found.filter(|b| b[0] > last && b[0] < system_end + 0.5).map(|b| b[0]).fold(None, |a: Option<f32>, x| Some(a.map_or(x, |a| a.min(x))))
        }
    }

    fn chord_outline(&self, k: usize, right: bool, tied: u64, by_id: &std::collections::HashMap<u64, Vec<usize>>) -> Option<Outline> {
        let n = &self.notes[k];
        let top = self.top(n.part);
        let up = |y: f32| top + 2.0 - y; // page y to staff y up
        let font = self.font;
        // (A note split into tied pieces draws each under the same ids:
        // only what is at this piece counts.) Its stem, dots and flag sit
        // from the head on to the right.
        let near = |i: usize| {
            let b = self.out.items[i].bounds(font);
            b[0] > n.x - 0.5 && b[0] < n.x + 3.0
        };
        let noteheads = [Glyph::NoteheadBlack, Glyph::NoteheadHalf, Glyph::NoteheadWhole, Glyph::NoteheadDoubleWhole, Glyph::NoteheadDoubleWholeSquare].map(|g| g.codepoint());
        let mut boxes: Vec<[f32; 4]> = Vec::new();
        let mut heads: Vec<[f32; 4]> = Vec::new();
        let mut head = None;
        for h in &n.heads {
            let ids = by_id.get(&h.id).map(|v| v.as_slice()).unwrap_or(&[]);
            let hx = n.x + h.shift;
            let is_head = |i: usize| matches!(&self.out.items[i], Item::Glyph { glyph, .. } if noteheads.contains(glyph));
            // The head: the one drawn at this piece.
            let Some(&hi) = ids.iter().filter(|&&i| is_head(i)).min_by(|&&a, &&b| (self.out.items[a].bounds(font)[0] - hx).abs().total_cmp(&(self.out.items[b].bounds(font)[0] - hx).abs())) else { continue };
            let hb = self.out.items[hi].bounds(font);
            if (hb[0] - hx).abs() > 1.0 {
                continue;
            }
            let y = h.pos as f32 * 0.5;
            heads.push([hb[0], hb[2], y - 0.5, y + 0.5]);
            if h.id == tied {
                head = Some((hb[0], hb[2]));
            }
            if !right {
                // Its accidental, just before it.
                for &i in ids.iter().filter(|&&i| matches!(self.out.items[i], Item::Glyph { .. }) && !is_head(i)) {
                    let b = self.out.items[i].bounds(font);
                    if b[2] <= hb[0] + 0.01 && b[0] > hb[0] - 4.0 {
                        boxes.push([b[0], b[2], up(b[3]), up(b[1])]);
                    }
                }
            }
        }
        boxes.extend(heads.iter().copied());
        let (lo, hi) = heads.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, b| (a.0.min(b[0]), a.1.max(b[1])));
        let mut stem = None;
        for &i in by_id.get(&n.id).map(|v| v.as_slice()).unwrap_or(&[]).iter().filter(|&&i| near(i)) {
            match &self.out.items[i] {
                Item::Line { from, to, width, .. } if n.has_stem() && (from.x - to.x).abs() < 1e-4 && (from.x - n.stem_x).abs() < 0.01 && stem.is_none() => {
                    let root = up(self.y(n.part, if n.stem_up { n.heads[0].pos } else { n.heads[n.heads.len() - 1].pos }));
                    let tip = up(n.stem_end);
                    let s = [from.x - width / 2.0 - 0.05, from.x + width / 2.0 + 0.05, root.min(tip), root.max(tip)];
                    boxes.push(s);
                    stem = Some(s);
                }
                Item::Glyph { .. } if right => {
                    // Dots and the flag.
                    let b = self.out.items[i].bounds(font);
                    boxes.push([b[0], b[2], up(b[3]), up(b[1])]);
                }
                _ => {}
            }
        }
        if !n.has_stem() {
            if let Some(f) = heads.first() {
                let c = (f[0] + f[1]) / 2.0;
                let (y0, y1) = heads.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |a, b| (a.0.min(b[2]), a.1.max(b[3])));
                boxes.push(if right { [f32::NEG_INFINITY, c, y0, y1] } else { [c, f32::INFINITY, y0, y1] });
            }
        }
        // Above and below the chord.
        let lowest = heads.iter().min_by(|a, b| a[2].total_cmp(&b[2]));
        let highest = heads.iter().max_by(|a, b| a[3].total_cmp(&b[3]));
        if let (Some(l), Some(h)) = (lowest, highest) {
            for (b, y0, y1) in [(l, f32::NEG_INFINITY, l[2]), (h, h[3], f32::INFINITY)] {
                let c = (b[0] + b[1]) / 2.0;
                boxes.push(if right { [b[0], c, y0, y1] } else { [c, b[1], y0, y1] });
            }
        }
        let head = head?;
        Some(Outline { right, boxes, floor: if right { lo } else { hi }, stem, head: Some(head) })
    }
}
