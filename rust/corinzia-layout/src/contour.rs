//! LilyPond's skylines: the outline of a set of boxes seen from above (or
//! below), as a sorted run of sloped "buildings", and the least distance
//! that keeps two outlines apart. Vertical spacing (staff to staff, system
//! to system) measures with these, as LilyPond's `Page_layout_problem` does.
//!
//! Ported from GNU LilyPond (`lily/skyline.cc`), Copyright (C) 2006–2026
//! Joe Neeman and the LilyPond authors, under the GNU General Public
//! License, version 3 or later (see `THIRD-PARTY-NOTICES.md`).
//!
//! Heights grow away from the music in the skyline's direction: for an
//! upper skyline, height is `-y` (Corinzia's y grows downwards); for a lower
//! one, `y`. So `up.distance(&down)` of a lower system's top and an upper
//! system's bottom, both relative to their reference lines, is how far apart
//! those lines must be for the two not to overlap.

use crate::skyline::Rect;

const INF: f64 = f64::INFINITY;

#[derive(Clone, Copy, Debug)]
struct Building {
    x0: f64,
    x1: f64,
    slope: f64,
    icpt: f64,
}

impl Building {
    fn new(x0: f64, h0: f64, h1: f64, x1: f64) -> Self {
        let mut b = Building { x0, x1, slope: 0.0, icpt: 0.0 };
        if h0 != h1 {
            b.slope = (h1 - h0) / (x1 - x0);
        }
        if x0.is_infinite() {
            b.icpt = h0;
        } else if b.slope.abs() > 1e6 {
            b.slope = 0.0;
            b.icpt = h0.max(h1);
        } else {
            b.icpt = h0 - b.slope * x0;
        }
        b
    }
    fn empty(x0: f64, x1: f64) -> Self {
        Building { x0, x1, slope: 0.0, icpt: -INF }
    }
    #[inline]
    fn height(&self, x: f64) -> f64 {
        if x.is_infinite() {
            self.icpt
        } else {
            self.slope * x + self.icpt
        }
    }
    fn intersection_x(&self, o: &Building) -> f64 {
        let d = o.slope - self.slope;
        if d.abs() < 1e-4 {
            return self.x0.max(o.x0);
        }
        (self.icpt - o.icpt) / d
    }
    fn above(&self, o: &Building, x: f64) -> bool {
        if self.icpt.is_infinite() || o.icpt.is_infinite() || x.is_infinite() {
            self.icpt > o.icpt
        } else {
            (self.slope - o.slope) * x + self.icpt > o.icpt
        }
    }
}

/// `internal_merge_skyline`: the upper envelope of two sorted, covering runs.
fn merge<'a>(mut sb: &'a [Building], mut sc: &'a [Building]) -> Vec<Building> {
    let mut out = Vec::with_capacity(sb.len().max(sc.len()));
    if sb.is_empty() || sc.is_empty() {
        return if sb.is_empty() { sc.to_vec() } else { sb.to_vec() };
    }
    let mut b = sb[0];
    let mut bi = 0usize; // index into sb of b
    let mut ci = 0usize;
    while ci < sc.len() {
        let mut c = sc[ci];
        if b.x1 < c.x1 {
            if b.x1 <= b.x0 {
            } else if c.above(&b, c.x0) {
                let mut m = b;
                m.x1 = c.x0;
                if m.x1 > m.x0 {
                    out.push(m);
                }
                if b.above(&c, b.x1) {
                    let mut n = c;
                    let ix = b.intersection_x(&c);
                    n.x1 = ix;
                    b.x0 = ix;
                    out.push(n);
                    out.push(b);
                    c.x0 = b.x1;
                }
            } else {
                if c.above(&b, b.x1) {
                    let ix = b.intersection_x(&c);
                    c.x0 = ix;
                    b.x1 = ix;
                } else {
                    c.x0 = b.x1;
                }
                out.push(b);
            }
            b = c;
            // Swap the roles of the two runs (std::swap of the iterators).
            std::mem::swap(&mut sb, &mut sc);
            std::mem::swap(&mut bi, &mut ci);
            ci += 1;
        } else {
            if c.above(&b, c.x0) {
                let mut m = b;
                m.x1 = c.x0;
                if m.x1 > m.x0 {
                    out.push(m);
                }
                if b.above(&c, c.x1) {
                    c.x1 = b.intersection_x(&c);
                }
            } else if c.above(&b, c.x1) {
                let mut m = b;
                let ix = b.intersection_x(&c);
                c.x0 = ix;
                m.x1 = ix;
                out.push(m);
            } else {
                ci += 1;
                continue;
            }
            out.push(c);
            b.x0 = c.x1;
            ci += 1;
        }
    }
    if b.x1 > b.x0 {
        out.push(b);
    }
    out
}

fn single(b: Building) -> Vec<Building> {
    let mut v = Vec::with_capacity(3);
    if b.x0 != -INF {
        v.push(Building::empty(-INF, b.x0));
    }
    v.push(b);
    if b.x1 != INF {
        v.push(Building::empty(b.x1, INF));
    }
    v
}

/// `non_overlapping_skyline`: takes from sorted `bs` a run of buildings
/// that don't overlap (gaps filled), and leaves the rest in `trimmed`.
fn non_overlapping(bs: &[Building], trimmed: &mut Vec<Building>) -> Vec<Building> {
    let mut out = Vec::with_capacity(bs.len() / 2 + 2);
    let mut last_end = -INF;
    let mut last = Building::empty(-INF, INF);
    for b in bs {
        let (x1, y1, x2, y2) = (b.x0, b.height(b.x0), b.x1, b.height(b.x1));
        if last.height(x1) >= y1 && last.x1 >= x2 && last.height(x2) >= y2 {
            continue;
        }
        if x1 < last_end {
            trimmed.push(*b);
            continue;
        }
        if x1 > last_end {
            out.push(Building::empty(last_end, x1));
        }
        out.push(*b);
        last = *b;
        last_end = b.x1;
    }
    if last_end < INF {
        out.push(Building::empty(last_end, INF));
    }
    out
}

/// `internal_build_skyline`.
fn build(mut bs: Vec<Building>) -> Vec<Building> {
    match bs.len() {
        0 => return vec![Building::empty(-INF, INF)],
        1 => return single(bs[0]),
        _ => {}
    }
    bs.sort_by(|a, b| a.x0.total_cmp(&b.x0).then_with(|| b.height(b.x0).total_cmp(&a.height(b.x0))));
    let mut partials = std::collections::VecDeque::new();
    while !bs.is_empty() {
        let mut trimmed = Vec::new();
        partials.push_back(non_overlapping(&bs, &mut trimmed));
        bs = trimmed;
    }
    loop {
        let one = partials.pop_front().expect("partials");
        let Some(two) = partials.pop_front() else { return one };
        partials.push_back(merge(&one, &two));
    }
}

/// One side of an outline: `up` (looking down on the music from above) or
/// below.
#[derive(Clone, Debug)]
pub struct Contour {
    up: bool,
    b: Vec<Building>,
}

impl Contour {
    pub fn empty(up: bool) -> Self {
        Contour { up, b: vec![Building::empty(-INF, INF)] }
    }
    /// The outline of `boxes` (x0, top, x1, bottom; y down), relative to the
    /// reference line at `y = origin`. Empty or non-finite boxes are left
    /// out, as LilyPond leaves out empty ones.
    pub fn from_boxes<'a>(boxes: impl IntoIterator<Item = &'a Rect>, origin: f32, up: bool) -> Self {
        let bs = boxes
            .into_iter()
            .filter(|r| r.iter().all(|v| v.is_finite()) && r[2] > r[0] && r[3] > r[1])
            .map(|r| {
                let h = if up { origin as f64 - r[1] as f64 } else { r[3] as f64 - origin as f64 };
                Building::new(r[0] as f64, h, h, r[2] as f64)
            })
            .collect();
        Contour { up, b: build(bs) }
    }
    /// The envelope of straight segments (x0, y0, x1, y1; y down)
    /// relative to the line `y = origin` (`Skyline (segments, axis, sky)`):
    /// vertical ones are left out.
    pub fn from_segments(segs: &[[f64; 4]], origin: f64, up: bool) -> Self {
        let bs = segs
            .iter()
            .filter(|s| s.iter().all(|v| v.is_finite()))
            .filter_map(|s| {
                let (l, r) = if s[0] <= s[2] { ((s[0], s[1]), (s[2], s[3])) } else { ((s[2], s[3]), (s[0], s[1])) };
                let h = |y: f64| if up { origin - y } else { y - origin };
                (l.0 < r.0).then(|| Building::new(l.0, h(l.1), h(r.1), r.0))
            })
            .collect();
        Contour { up, b: build(bs) }
    }
    /// Scaled by `k` about x 0 and height 0.
    pub fn scaled(&self, k: f64) -> Contour {
        let b = self
            .b
            .iter()
            .map(|b| Building { x0: b.x0 * k, x1: b.x1 * k, slope: b.slope, icpt: if b.icpt.is_finite() { b.icpt * k } else { b.icpt } })
            .collect();
        Contour { up: self.up, b }
    }
    /// The envelope of many outlines built at once from all their
    /// buildings (one `internal_build_skyline`, not a merge per outline).
    pub fn union(cs: &[&Contour]) -> Contour {
        let up = cs.first().is_none_or(|c| c.up);
        let bs: Vec<Building> = cs.iter().flat_map(|c| c.b.iter().filter(|b| b.icpt.is_finite() && b.x0 < b.x1).copied()).collect();
        Contour { up, b: build(bs) }
    }
    pub fn is_empty(&self) -> bool {
        self.b.len() == 1 && self.b[0].icpt == -INF
    }
    pub fn merge(&mut self, o: &Contour) {
        debug_assert_eq!(self.up, o.up);
        if o.is_empty() {
            return;
        }
        if self.is_empty() {
            self.b = o.b.clone();
            return;
        }
        self.b = merge(&o.b, &self.b);
    }
    /// Raises every height by `r` (away from the music).
    pub fn raise(&mut self, r: f64) {
        for b in &mut self.b {
            b.icpt += r;
        }
    }
    pub fn shift(&mut self, s: f64) {
        for b in &mut self.b {
            b.x0 += s;
            b.x1 += s;
            b.icpt -= s * b.slope;
        }
    }
    /// The outline widened by `p` each side, sloping down by `p` over the
    /// next `p` (LilyPond's `Skyline::padded`).
    pub fn padded(&self, p: f64) -> Contour {
        if p <= 0.0 {
            return self.clone();
        }
        let mut pad = Vec::with_capacity(4 * self.b.len());
        for b in &self.b {
            if b.x0 > -INF {
                let h = b.height(b.x0);
                if h > -INF {
                    pad.push(Building::new(b.x0 - 2.0 * p, h - p, h, b.x0 - p));
                    pad.push(Building::new(b.x0 - p, h, h, b.x0));
                }
            }
            if b.x1 < INF {
                let h = b.height(b.x1);
                if h > -INF {
                    pad.push(Building::new(b.x1, h, h, b.x1 + p));
                    pad.push(Building::new(b.x1 + p, h, h - p, b.x1 + 2.0 * p));
                }
            }
        }
        let pad = build(pad);
        Contour { up: self.up, b: merge(&pad, &self.b) }
    }
    /// How far apart the reference lines of this outline and `other` (one
    /// up, one down) must be so they don't overlap, with `horizon_padding`
    /// between them sideways. -inf where they never meet.
    pub fn distance(&self, other: &Contour, horizon_padding: f64) -> f64 {
        debug_assert_ne!(self.up, other.up);
        // Padding either outline sideways gives the same distance (the
        // padding's shape is symmetric): pad the one with fewer buildings.
        if horizon_padding > 0.0 && other.b.len() < self.b.len() {
            let padded = other.padded(horizon_padding);
            return padded.distance(self, 0.0);
        }
        let owned;
        let this: &Contour = if horizon_padding > 0.0 {
            owned = self.padded(horizon_padding);
            &owned
        } else {
            self
        };
        let (mut i, mut j) = (0, 0);
        let mut dist = -INF;
        let mut start = -INF;
        while i < this.b.len() && j < other.b.len() {
            let (bi, bj) = (&this.b[i], &other.b[j]);
            let end = bi.x1.min(bj.x1);
            let s = bi.height(start) + bj.height(start);
            let e = bi.height(end) + bj.height(end);
            dist = dist.max(s.max(e));
            if bi.x1 <= bj.x1 {
                i += 1;
            } else {
                j += 1;
            }
            start = end;
        }
        dist
    }
    /// The greatest height (-inf if empty).
    pub fn max_height(&self) -> f64 {
        self.b.iter().map(|b| b.height(b.x0).max(b.height(b.x1))).fold(-INF, f64::max)
    }
    /// The height at `x`.
    pub fn height(&self, x: f64) -> f64 {
        self.b.iter().find(|b| b.x1 >= x).map(|b| b.height(x)).unwrap_or(-INF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_boxes() {
        let up = Contour::from_boxes(&[[0.0, -3.0, 2.0, 0.0], [1.0, -5.0, 3.0, -1.0], [5.0, -1.0, 6.0, 0.0]], 0.0, true);
        assert_eq!(up.height(0.5), 3.0);
        assert_eq!(up.height(2.5), 5.0);
        assert_eq!(up.height(4.0), -INF);
        assert_eq!(up.height(5.5), 1.0);
        assert_eq!(up.max_height(), 5.0);
    }

    #[test]
    fn distance_where_they_overlap() {
        // Upper system's bottom 2 below its line over 0..4; lower system's
        // top 3 above its line over 3..6, and 1 above over 8..9.
        let down = Contour::from_boxes(&[[0.0, 0.0, 4.0, 2.0]], 0.0, false);
        let up = Contour::from_boxes(&[[3.0, -3.0, 6.0, 0.0], [8.0, -1.0, 9.0, 0.0]], 0.0, true);
        assert_eq!(up.distance(&down, 0.0), 5.0);
        // No horizontal overlap: never meet.
        let far = Contour::from_boxes(&[[10.0, -3.0, 11.0, 0.0]], 0.0, true);
        assert_eq!(far.distance(&down, 0.0), -INF);
        // Padded sideways by 1 they reach 4..5 at full height, sloping off.
        let near = Contour::from_boxes(&[[5.0, -3.0, 6.0, 0.0]], 0.0, true);
        assert_eq!(near.distance(&down, 0.0), -INF);
        assert!((near.distance(&down, 1.0) - 5.0).abs() < 1e-9);
        assert!((near.distance(&down, 0.5) - 4.5).abs() < 1e-9);
    }

    #[test]
    fn merge_matches_building_at_once() {
        let a = [[0.0, -1.0, 4.0, 0.0], [6.0, -2.0, 7.0, 0.0]];
        let b = [[2.0, -3.0, 5.0, 0.0]];
        let mut m = Contour::from_boxes(&a, 0.0, true);
        m.merge(&Contour::from_boxes(&b, 0.0, true));
        let all: Vec<Rect> = a.iter().chain(&b).copied().collect();
        let once = Contour::from_boxes(&all, 0.0, true);
        for x in [0.5, 1.9, 2.1, 4.5, 5.5, 6.5, 8.0] {
            assert_eq!(m.height(x), once.height(x), "at {x}");
        }
    }
}
