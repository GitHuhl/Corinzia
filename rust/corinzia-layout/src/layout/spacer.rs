//! LilyPond's springs and its spring-and-rod solver: how a line of columns
//! is stretched or squeezed to its width, and the force that takes, which
//! the line breaker weighs.
//!
//! Ported from GNU LilyPond (`lily/spring.cc`, `lily/simple-spacer.cc`),
//! Copyright (C) 1999–2026 Han-Wen Nienhuys, Joe Neeman and the LilyPond
//! authors, under the GNU General Public License, version 3 or later (see
//! `THIRD-PARTY-NOTICES.md`).

/// The distance from one column's reference point to the next's under a
/// force: `ideal + force * inverse strength`, never under `min` (LilyPond's
/// `Spring`). A positive force stretches, a negative one compresses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spring {
    ideal: f64,
    min: f64,
    inv_stretch: f64,
    inv_compress: f64,
    /// The force below which the length is `min` and no longer changes.
    blocking: f64,
}

impl Default for Spring {
    fn default() -> Self {
        let mut s = Spring { ideal: 1.0, min: 1.0, inv_stretch: 1.0, inv_compress: 1.0, blocking: 0.0 };
        s.update_blocking();
        s
    }
}

impl Spring {
    /// `Spring (dist, min_dist)`: stretching by its length, compressing by
    /// what it has over its least.
    pub(crate) fn new(ideal: f64, min: f64) -> Self {
        let mut s = Spring::default();
        s.set_ideal(ideal);
        s.set_min(min);
        s.set_default_strength();
        s
    }

    pub(crate) fn ideal(&self) -> f64 {
        self.ideal
    }
    pub(crate) fn min(&self) -> f64 {
        self.min
    }
    pub(crate) fn inv_stretch(&self) -> f64 {
        self.inv_stretch
    }
    pub(crate) fn inv_compress(&self) -> f64 {
        self.inv_compress
    }

    fn update_blocking(&mut self) {
        self.blocking = if self.min > self.ideal {
            if self.inv_stretch > 0.0 { (self.min - self.ideal) / self.inv_stretch } else { 0.0 }
        } else if self.inv_compress > 0.0 {
            (self.min - self.ideal) / self.inv_compress
        } else {
            0.0
        };
    }

    pub(crate) fn set_ideal(&mut self, d: f64) {
        if d >= 0.0 && d.is_finite() {
            self.ideal = d;
            self.update_blocking();
        }
    }
    pub(crate) fn set_min(&mut self, d: f64) {
        if d >= 0.0 && d.is_finite() {
            self.min = d;
            self.update_blocking();
        }
    }
    pub(crate) fn ensure_min(&mut self, d: f64) {
        self.set_min(d.max(self.min));
    }
    pub(crate) fn set_inv_stretch(&mut self, f: f64) {
        if f.is_finite() && f >= 0.0 {
            self.inv_stretch = f;
        }
        self.update_blocking();
    }
    pub(crate) fn set_inv_compress(&mut self, f: f64) {
        if f.is_finite() && f >= 0.0 {
            self.inv_compress = f;
        }
        self.update_blocking();
    }
    fn set_blocking(&mut self, f: f64) {
        if !f.is_finite() {
            return;
        }
        self.blocking = f64::NEG_INFINITY;
        self.min = self.length(f);
        self.update_blocking();
    }
    pub(crate) fn set_default_strength(&mut self) {
        self.inv_stretch = self.ideal;
        self.set_default_compress_strength();
    }
    pub(crate) fn set_default_compress_strength(&mut self) {
        self.inv_compress = if self.ideal >= self.min { self.ideal - self.min } else { 0.0 };
        self.update_blocking();
    }

    /// `Spring::operator*=`: scaled, keeping its least distance.
    pub(crate) fn scale(&mut self, r: f64) {
        self.ideal = self.min.max(self.ideal * r);
        self.inv_compress = (self.ideal - self.min).max(0.0);
        self.inv_stretch *= r;
        self.update_blocking();
    }

    /// Its length under `force`.
    pub(crate) fn length(&self, f: f64) -> f64 {
        let force = f.max(self.blocking);
        let inv_k = if force < 0.0 { self.inv_compress } else { self.inv_stretch };
        let force = if force.is_infinite() { 0.0 } else { force };
        self.min.max(self.ideal + force * inv_k)
    }
}

/// `merge_springs`: the springs' average, a little (0.3) over the largest
/// least distance so that things are not cramped.
pub(crate) fn merge_springs(springs: &[Spring]) -> Spring {
    let n = springs.len().max(1) as f64;
    let (mut dist, mut min, mut stretch, mut compress) = (0.0, 0.0f64, 0.0, 0.0);
    for s in springs {
        dist += s.ideal;
        stretch += s.inv_stretch;
        compress += 1.0 / s.inv_compress;
        min = min.max(s.min);
    }
    let dist = (dist / n).max(min + 0.3);
    let mut out = Spring::new(dist, min);
    out.set_inv_stretch(stretch / n);
    out.set_inv_compress(1.0 / (compress / n));
    out
}

/// How a line came out: the force, and whether it fits at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Solution {
    pub force: f64,
    pub fits: bool,
}

/// A row of springs, one between each column and the next, held apart by
/// rods (LilyPond's `Simple_spacer`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Spacer {
    springs: Vec<Spring>,
}

impl Spacer {
    pub(crate) fn new() -> Self {
        Spacer::default()
    }

    pub(crate) fn add_spring(&mut self, s: Spring) {
        self.springs.push(s);
    }

    pub(crate) fn springs(&self) -> &[Spring] {
        &self.springs
    }

    fn range_len(&self, l: usize, r: usize, force: f64) -> f64 {
        self.springs[l..r].iter().map(|s| s.length(force)).sum()
    }

    fn range_ideal_len(&self, l: usize, r: usize) -> f64 {
        self.springs[l..r].iter().map(|s| s.ideal).sum()
    }

    fn range_stiffness(&self, l: usize, r: usize, stretch: bool) -> f64 {
        1.0 / self.springs[l..r].iter().map(|s| if stretch { s.inv_stretch } else { s.inv_compress }).sum::<f64>()
    }

    fn range_max_block_force(&self, l: usize, r: usize) -> f64 {
        self.springs[l..r].iter().fold(0.0f64, |m, s| m.max(s.blocking))
    }

    fn rod_force(&self, l: usize, r: usize, dist: f64) -> f64 {
        let ideal = self.range_ideal_len(l, r);
        let stiffness = self.range_stiffness(l, r, dist > ideal);
        if stiffness.is_infinite() {
            return stiffness;
        }
        self.range_solve(l, r, dist, false).force
    }

    /// Columns `l` and `r` at least `dist` apart.
    pub(crate) fn add_rod(&mut self, l: usize, r: usize, dist: f64) {
        if !dist.is_finite() || l >= r || r > self.springs.len() {
            return;
        }
        if self.range_len(l, r, f64::NEG_INFINITY) > dist {
            return;
        }
        let block = self.rod_force(l, r, dist);
        if block.is_infinite() {
            let spring_dist = self.range_ideal_len(l, r);
            if spring_dist < dist {
                let factor = if spring_dist != 0.0 { dist / spring_dist } else { dist / (r - l) as f64 };
                for s in &mut self.springs[l..r] {
                    if spring_dist > 0.0 {
                        let d = s.ideal * factor;
                        s.set_ideal(d);
                    } else {
                        s.set_ideal(factor);
                    }
                }
            }
            return;
        }
        for s in &mut self.springs[l..r] {
            let f = block.max(s.blocking);
            s.set_blocking(f);
        }
    }

    /// The length of the whole row under `force`.
    pub(crate) fn configuration_length(&self, force: f64) -> f64 {
        self.range_len(0, self.springs.len(), force)
    }

    /// The force that makes the row `line_len` long.
    pub(crate) fn solve(&self, line_len: f64, ragged: bool) -> Solution {
        self.range_solve(0, self.springs.len(), line_len, ragged)
    }

    fn range_solve(&self, l: usize, r: usize, line_len: f64, ragged: bool) -> Solution {
        let max_block = self.range_max_block_force(l, r);
        let max_block_len = self.range_len(l, r, max_block);
        let mut sol = if max_block_len < line_len {
            self.expand_line(l, r, line_len, max_block_len, max_block)
        } else if max_block_len > line_len {
            self.compress_line(l, r, line_len, max_block_len, max_block)
        } else {
            Solution { force: max_block, fits: true }
        };
        if ragged && sol.force < 0.0 {
            sol.fits = false;
        }
        sol
    }

    fn expand_line(&self, l: usize, r: usize, line_len: f64, max_block_len: f64, max_block: f64) -> Solution {
        let mut inv_hooke: f64 = self.springs[l..r].iter().map(|s| s.inv_stretch).sum();
        if inv_hooke == 0.0 {
            inv_hooke = 1e-6;
        }
        Solution { force: (line_len - max_block_len) / inv_hooke + max_block, fits: true }
    }

    fn compress_line(&self, l: usize, r: usize, line_len: f64, max_block_len: f64, max_block: f64) -> Solution {
        let neutral = self.range_len(l, r, 0.0);
        let compressed = neutral > line_len;
        let mut force = if compressed { 0.0 } else { max_block };
        let mut cur_len = if compressed { neutral } else { max_block_len };
        let mut sorted: Vec<&Spring> = self.springs[l..r].iter().collect();
        // Most blocking first (a stable sort, as `std::sort` with
        // `operator>` leaves equal ones in some order; the result does not
        // depend on it).
        sorted.sort_by(|a, b| b.blocking.total_cmp(&a.blocking));
        let flex = |s: &Spring| if compressed { s.inv_compress } else { s.inv_stretch };
        let mut inv_hooke = 0.0;
        let mut i = sorted.len();
        while i > 0 && sorted[i - 1].blocking < force {
            inv_hooke += flex(sorted[i - 1]);
            i -= 1;
        }
        while i < sorted.len() {
            let sp = sorted[i];
            if sp.blocking.is_infinite() {
                break;
            }
            let block_dist = (force - sp.blocking) * inv_hooke;
            if cur_len - block_dist < line_len {
                force += (line_len - cur_len) / inv_hooke;
                return Solution { force, fits: true };
            }
            cur_len -= block_dist;
            inv_hooke -= flex(sp);
            force = sp.blocking;
            i += 1;
        }
        Solution { force, fits: false }
    }

    /// `force_penalty`: the force, compression weighed convexly; ragged,
    /// the room left at the line's end.
    pub(crate) fn force_penalty(&self, line_len: f64, force: f64, ragged: bool) -> f64 {
        if ragged {
            return (line_len - self.configuration_length(0.0)).max(0.0);
        }
        force - if force < 0.0 { 2.0 * force.powi(4) } else { 0.0 }
    }

    /// Each column's position under `force` (ragged lines are not
    /// stretched).
    pub(crate) fn positions(&self, force: f64, ragged: bool) -> Vec<f64> {
        let f = if ragged && force > 0.0 { 0.0 } else { force };
        let mut out = Vec::with_capacity(self.springs.len() + 1);
        out.push(0.0);
        for s in &self.springs {
            let x = out.last().copied().unwrap_or(0.0) + s.length(f);
            out.push(x);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_by_length_and_stops_at_rods() {
        let mut s = Spacer::new();
        s.add_spring(Spring::new(2.0, 1.0));
        s.add_spring(Spring::new(4.0, 1.0));
        // Stretching by ideal lengths: 6 -> 9 at force 0.5.
        let sol = s.solve(9.0, false);
        assert!(sol.fits && (sol.force - 0.5).abs() < 1e-9);
        assert_eq!(s.positions(sol.force, false), vec![0.0, 3.0, 9.0]);
        // A rod over both: no shorter than 5.5.
        s.add_rod(0, 2, 5.5);
        let sol = s.solve(4.0, false);
        assert!(!sol.fits);
        assert!((s.configuration_length(sol.force) - 5.5).abs() < 1e-9);
    }
}
