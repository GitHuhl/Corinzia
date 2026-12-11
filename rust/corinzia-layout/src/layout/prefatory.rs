//! Prefatory matter at a barline or a line's start (clef, key
//! cancellation, key, time), placed as LilyPond's break alignment places it
//! (`Break_alignment_interface::calc_positioning_done`), from the
//! `space-alist` tables of its define-grobs.scm; and the spring from it to
//! the first note (`Staff_spacing::get_spacing`).

use super::*;

/// A break-aligned item (LilyPond's `break-align-symbol`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Breakable {
    LeftEdge,
    Bar,
    Clef,
    Cancel,
    Key,
    Time,
}

use Breakable::*;

/// The `space-alist` entry from one item to the next: all are
/// `extra-space` (the gap from the item's right edge to the next's left).
/// A missing entry is 1.0, as in LilyPond.
fn break_space(from: Breakable, to: Breakable) -> f32 {
    match (from, to) {
        (LeftEdge, Clef | Key) => 0.8,
        (LeftEdge, Time) => 1.0,
        (LeftEdge, Bar | Cancel) => 0.0,
        (Clef, Bar) => 0.7,
        (Clef, Cancel | Key) => 0.82,
        (Clef, Time) => 1.52,
        (Cancel, Time) => 1.25,
        (Cancel, Bar) => 0.6,
        (Cancel, Key) => 0.5,
        (Key, Cancel) => 0.3,
        (Key, Time) => 1.15,
        (Key, Bar) => 1.1,
        (Time, Bar) => 1.0,
        (Bar, Time) => 0.75,
        (Bar, Clef | Key | Cancel) => 1.0,
        _ => 1.0,
    }
}

/// The `right-edge` entry: the room the last item at a line's end keeps.
fn right_edge(from: Breakable) -> f32 {
    match from {
        Clef | Cancel | Key | Time => 0.5,
        LeftEdge | Bar => 0.0,
    }
}

/// The `extra-spacing-width` right of an item (its default 0.1).
fn extra_spacing_right(item: Breakable) -> f32 {
    match item {
        Cancel | Key => 1.0,
        Time => 0.8,
        LeftEdge => 0.0,
        Bar | Clef => DEFAULT_EXTRA_SPACING,
    }
}

/// The `first-note` entry (`next-note` where there is one and the item is
/// mid-line): how the spring to the first note is measured.
#[derive(Clone, Copy, Debug)]
enum FirstNote {
    Fixed(f32),
    Extra(f32),
    SemiFixed(f32),
    MinimumFixed(f32),
    Shrink(f32),
    SemiShrink(f32),
}

fn first_note(item: Breakable, mid_line: bool) -> FirstNote {
    match (item, mid_line) {
        (LeftEdge, _) => FirstNote::Fixed(2.0),
        (Clef, false) => FirstNote::MinimumFixed(5.0),
        (Clef, true) => FirstNote::Extra(1.0),
        (Cancel | Key, _) => FirstNote::Shrink(2.5),
        (Time, _) => FirstNote::SemiShrink(2.0),
        (Bar, false) => FirstNote::SemiShrink(1.3),
        (Bar, true) => FirstNote::SemiFixed(NEXT_NOTE_SPACE),
    }
}

/// A staff's rightmost prefatory item: its kind and extent (from the bar's
/// `x0`).
#[derive(Clone, Copy, Debug)]
pub(super) struct LastItem {
    pub kind: Breakable,
    pub left: f32,
    pub right: f32,
}

/// Where a barline's (or a line start's) prefatory items go.
#[derive(Clone, Debug, Default)]
pub(super) struct Prefatory {
    /// The x of each group (all staves' items of a kind share it).
    pub clef: f32,
    pub cancel: f32,
    pub key: f32,
    pub time: f32,
    /// A start repeat opening the line: its x (after the signatures).
    pub repeat: Option<f32>,
    /// The x the bar's music is measured from (`Measure::x0`).
    pub x0: f32,
    /// The column's own x, its springs' origin: the line's left edge, or
    /// the barline's left edge.
    pub col: f32,
    /// Each staff's rightmost item (from `x0`); none on an audio staff at a
    /// line's start.
    pub last: Vec<Option<LastItem>>,
    /// Whether anything but the barline stands here.
    pub signatures: bool,
    /// The furthest right edge, and the room kept after it at a line's end.
    pub end: f32,
    pub right_space: f32,
}

/// A key signature's glyphs as `Key_signature_interface::print` sets them:
/// side by side, a natural kept off its neighbour's edge (0.3 where their
/// edges overlap, 0.15 where only their corners touch). (x from the start,
/// position, glyph), and the width.
fn key_row(e: &Engraver, items: &[(i32, Glyph)]) -> (Vec<(f32, i32, Glyph)>, f32) {
    let mut out = Vec::with_capacity(items.len());
    let mut x = 0.0f32;
    for (i, &(pos, g)) in items.iter().enumerate() {
        out.push((x, pos, g));
        x += e.width(g);
        // (LilyPond adds each at the left of the one after it: a natural
        // is kerned against its right neighbour.)
        if let Some(&(q, _)) = items.get(i + 1) {
            if g == Glyph::Natural {
                let (lo, hi) = ((2 * pos - 6).max(2 * q - 3), (2 * pos + 3).min(2 * q + 6));
                x += if lo < hi { 0.3 } else if lo == hi { 0.15 } else { 0.0 };
            }
        }
    }
    (out, x)
}

/// The naturals cancelling a key (`Key_engraver`: an old alteration the new
/// key lacks, or alters the other way), in the old key's order.
fn cancelled(prev: i32, now: i32, clef: &str) -> Vec<(i32, Glyph)> {
    let keep = if prev.signum() == now.signum() { now.unsigned_abs() as usize } else { 0 };
    key_positions(prev, clef).into_iter().skip(keep).map(|(p, _)| (p, Glyph::Natural)).collect()
}

/// A staff's key change at a barline: its naturals and its new key, each
/// laid out as a row.
pub(super) struct KeyRows {
    pub cancel: (Vec<(f32, i32, Glyph)>, f32),
    pub key: (Vec<(f32, i32, Glyph)>, f32),
}

impl<'a> Engraver<'a> {
    /// The key change on staff `pi` at a barline (none on a percussion or
    /// unpitched staff, or where nothing changes mid-line).
    pub(super) fn key_rows(&self, pi: usize, now: i32, prev: Option<i32>, clef: &str) -> Option<KeyRows> {
        if self.score.parts[pi].audio || clef == "percussion" || self.score.parts[pi].unpitched() {
            return None;
        }
        let cancel = prev.map(|p| cancelled(p, now, clef)).unwrap_or_default();
        Some(KeyRows { cancel: key_row(self, &cancel), key: key_row(self, &key_positions(now, clef)) })
    }

    /// The key change shown at the barline opening bar `mi` (or the key at
    /// a line's start), per staff.
    pub(super) fn bar_keys(&self, mi: usize) -> Vec<Option<KeyRows>> {
        let m = &self.ms[mi];
        (0..self.score.parts.len())
            .map(|pi| {
                let k = m.key?;
                let clef = self.clef_at(pi, m.start);
                let now = part_key(self.score, pi, k.fifths, m.start);
                let prev = (mi > 0).then(|| {
                    let at = self.ms[mi - 1].start;
                    part_key(self.score, pi, key_at(self.score, at), at)
                });
                self.key_rows(pi, now, prev, &clef)
            })
            .collect()
    }

    /// The next system's key change, as a courtesy after the last barline.
    pub(super) fn courtesy_keys(&self, mi: usize, c: &Measure) -> Vec<Option<KeyRows>> {
        let Some(last) = self.ms.get(mi) else { return vec![] };
        (0..self.score.parts.len())
            .map(|pi| {
                let k = c.key?;
                let clef = self.clef_at(pi, c.start);
                let now = part_key(self.score, pi, k.fifths, c.start);
                let prev = part_key(self.score, pi, key_at(self.score, last.start), last.start);
                (now != prev).then(|| self.key_rows(pi, now, Some(prev), &clef)).flatten()
            })
            .collect()
    }

    /// The prefatory items at the barline opening bar `mi` (`bar_x` its
    /// x, the closing barline of the bar before), or at the line's start.
    pub(super) fn prefatory(&self, mi: usize, bar_x: f32) -> Prefatory {
        self.prefatory_at(mi, bar_x, mi == 0)
    }

    /// The same, at a line's start or not: a bar opening a line restates
    /// the clef and the key (no cancellation), and has no barline before.
    pub(super) fn prefatory_at(&self, mi: usize, bar_x: f32, line_start: bool) -> Prefatory {
        let m = &self.ms[mi];
        let keys = if line_start && mi > 0 {
            (0..self.score.parts.len())
                .map(|pi| {
                    let clef = self.clef_at(pi, m.start);
                    let now = part_key(self.score, pi, key_at(self.score, m.start), m.start);
                    self.key_rows(pi, now, None, &clef)
                })
                .collect()
        } else {
            self.bar_keys(mi)
        };
        let n = self.score.parts.len();
        let clefs: Vec<Option<f32>> = (0..n).map(|pi| (line_start && !self.score.parts[pi].audio).then(|| self.width(clef_glyph(&self.clef_at(pi, m.start)).0))).collect();
        let cancels: Vec<Option<f32>> = keys.iter().map(|k| k.as_ref().map(|k| k.cancel.1).filter(|&w| w > 0.0)).collect();
        let keyw: Vec<Option<f32>> = keys.iter().map(|k| k.as_ref().map(|k| k.key.1).filter(|&w| w > 0.0)).collect();
        let time = m.show_time.then(|| self.time_width(m));
        let times: Vec<Option<f32>> = (0..n).map(|pi| time.filter(|_| !self.score.parts[pi].audio)).collect();
        let repeat = if line_start { self.opening_repeat_extent(mi) } else { None };
        // The start: the line's left edge, or the barline.
        let (start, start_ext) = if line_start { (LeftEdge, (0.0, 0.0)) } else {
            let (l, r) = self.bar_extent(mi - 1);
            (Bar, (-l, r))
        };
        let origin = if line_start { self.left } else { bar_x };
        let widest = |v: &[Option<f32>]| v.iter().flatten().copied().fold(None, |a: Option<f32>, w| Some(a.map_or(w, |a| a.max(w))));
        let mut groups: Vec<(Breakable, (f32, f32))> = Vec::new();
        for (kind, v) in [(Clef, &clefs), (Cancel, &cancels), (Key, &keyw), (Time, &times)] {
            if let Some(w) = widest(v) {
                groups.push((kind, (0.0, w)));
            }
        }
        if let Some(r) = repeat {
            groups.push((Bar, (-self.font.defaults.thick_barline_thickness / 2.0, r)));
        }
        let mut p = Prefatory { signatures: groups.iter().any(|g| g.0 != Bar), ..Default::default() };
        // Each group's x: the one before's right edge and its space.
        let (mut prev, mut prev_x, mut prev_ext) = (start, origin, start_ext);
        let mut xs = Vec::with_capacity(groups.len());
        for &(kind, ext) in &groups {
            let x = prev_x + prev_ext.1 + break_space(prev, kind) - ext.0;
            match kind {
                Clef => p.clef = x,
                Cancel => p.cancel = x,
                Key => p.key = x,
                Time => p.time = x,
                Bar => p.repeat = Some(x),
                LeftEdge => {}
            }
            xs.push(x);
            (prev, prev_x, prev_ext) = (kind, x, ext);
        }
        p.end = prev_x + prev_ext.1;
        p.col = origin + start_ext.0;
        p.right_space = right_edge(prev);
        p.x0 = match p.repeat {
            Some(x) => x,
            None if !line_start && !p.signatures => bar_x,
            None => p.end,
        };
        // Each staff's rightmost item.
        p.last = (0..n)
            .map(|pi| {
                let mut last = (!line_start).then_some(LastItem { kind: Bar, left: origin + start_ext.0, right: origin + start_ext.1 });
                let items = [(Clef, clefs[pi], p.clef), (Cancel, cancels[pi], p.cancel), (Key, keyw[pi], p.key), (Time, times[pi], p.time)];
                for (kind, w, x) in items {
                    if let Some(w) = w {
                        if last.is_none_or(|l| x + w > l.right) {
                            last = Some(LastItem { kind, left: x, right: x + w });
                        }
                    }
                }
                if let (Some(x), Some(r)) = (p.repeat, repeat) {
                    if !self.score.parts[pi].audio {
                        last = Some(LastItem { kind: Bar, left: x - self.font.defaults.thick_barline_thickness / 2.0, right: x + r });
                    }
                }
                last.map(|l| LastItem { kind: l.kind, left: l.left - p.x0, right: l.right - p.x0 })
            })
            .collect();
        p
    }

    /// Where a rehearsal mark opening the line starts: LilyPond aligns
    /// its left edge with the key signature's right edge (the clef's,
    /// without a key).
    pub(super) fn line_start_mark_x(&self) -> f32 {
        let Some(m) = self.ms.first() else { return self.left };
        let p = self.prefatory_at(0, self.left, true);
        let n = self.score.parts.len();
        let key = (0..n)
            .filter_map(|pi| {
                let clef = self.clef_at(pi, m.start);
                let now = part_key(self.score, pi, key_at(self.score, m.start), m.start);
                self.key_rows(pi, now, None, &clef).map(|k| k.key.1).filter(|&w| w > 0.0)
            })
            .fold(None, |a: Option<f32>, w| Some(a.map_or(w, |a| a.max(w))));
        match key {
            Some(w) => p.key + w,
            None => {
                let clef = (0..n).filter(|&pi| !self.score.parts[pi].audio).map(|pi| self.width(clef_glyph(&self.clef_at(pi, m.start)).0)).fold(0.0f32, f32::max);
                p.clef + clef
            }
        }
    }

    /// The courtesy signatures after bar `mi`'s barline (the system's
    /// last): where their groups
    /// go (cancellation, key, time) and how far they reach with the room
    /// kept after them, from the last barline's x.
    pub(super) fn courtesy_layout(&self, mi: usize, c: &Measure) -> (f32, f32, f32, f32) {
        if mi >= self.ms.len() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let keys = self.courtesy_keys(mi, c);
        let cancel = keys.iter().flatten().map(|k| k.cancel.1).fold(0.0f32, f32::max);
        let key = keys.iter().flatten().map(|k| k.key.1).fold(0.0f32, f32::max);
        let time = if c.show_time { self.time_width(c) } else { 0.0 };
        let (mut prev, mut edge) = (Bar, self.bar_extent(mi).1);
        let mut at = |kind: Breakable, w: f32| -> f32 {
            if w <= 0.0 {
                return edge;
            }
            let x = edge + break_space(prev, kind);
            (prev, edge) = (kind, x + w);
            x
        };
        let (cancel_x, key_x, time_x) = (at(Cancel, cancel), at(Key, key), at(Time, time));
        (cancel_x, key_x, time_x, edge + right_edge(prev))
    }

    /// The spring from the prefatory items to the bar's first column, as
    /// `Staff_spacing::get_spacing` measures it on each staff, merged as
    /// `merge_springs` merges them: (ideal, stretchability, compressibility,
    /// least distance).
    pub(super) fn prefatory_spring(&self, last: &[Option<LastItem>], mid_line: bool, boxes: &[ColBox], here: &[&Note], fills: bool) -> (f32, f32, f32, f32) {
        // The least distance (`Paper_column::minimum_distance`, no
        // padding): each staff's items, widened by their
        // `extra-spacing-width`, against the column's outline there.
        let fallback = LastItem { kind: Bar, left: -BAR_HALF_WIDTH, right: BAR_HALF_WIDTH };
        let item = |pi: usize| last.get(pi).copied().flatten();
        let min_dist = (0..self.score.parts.len())
            .filter_map(|pi| {
                let l = item(pi)?;
                let reach = boxes.iter().filter(|b| b.part == pi).map(|b| -b.x0).fold(None, |a: Option<f32>, v| Some(a.map_or(v, |a| a.max(v))))?;
                Some(l.right + extra_spacing_right(l.kind) + reach)
            })
            .fold(0.0f32, f32::max);
        let stems = self.stems(here);
        let staves = self.score.parts.iter().enumerate().filter(|(_, p)| !p.audio).map(|(pi, _)| pi).collect::<Vec<_>>();
        let n = staves.len().max(1) as f32;
        let (mut ideal_sum, mut stretch_sum, mut compress_sum) = (0.0f32, 0.0f32, 0.0f32);
        for pi in staves.iter().copied().chain((staves.is_empty()).then_some(0)) {
            let l = item(pi).unwrap_or(fallback);
            let mut fixed = l.right;
            let (mut ideal, stretchable) = match first_note(l.kind, mid_line) {
                FirstNote::Fixed(d) => {
                    fixed += d;
                    (fixed, true)
                }
                FirstNote::Extra(d) => (fixed + d, true),
                FirstNote::SemiFixed(d) => {
                    fixed += d / 2.0;
                    (fixed + d / 2.0, true)
                }
                FirstNote::MinimumFixed(d) => {
                    fixed = l.left + (l.right - l.left).max(d);
                    (fixed, true)
                }
                FirstNote::Shrink(d) => (fixed + d, false),
                FirstNote::SemiShrink(d) => {
                    fixed += d / 2.0;
                    (fixed + d / 2.0, false)
                }
            };
            let stretch = if stretchable { ideal - fixed } else { 0.0 };
            if fills {
                ideal += FULL_MEASURE_EXTRA_SPACE;
            }
            // `optical_correction`: a down-stem beside a barline.
            if l.kind == Bar {
                let optical = stems.iter().filter(|s| s.part == pi && !s.up).map(|s| (s.in_staff() / 7.0).min(1.0) * STAFF_STEM_SPACING_CORRECTION).fold(0.0f32, f32::max);
                fixed += optical;
                ideal += optical;
            }
            // "ensure that the fixed distance will leave a gap of at least
            // 0.3 ss"
            fixed += (0.3 + min_dist - fixed).max(0.0);
            let ideal = ideal.max(fixed);
            ideal_sum += ideal;
            stretch_sum += stretch.max(0.0);
            compress_sum += if ideal > fixed { 1.0 / (ideal - fixed) } else { f32::INFINITY };
        }
        let ideal = (ideal_sum / n).max(min_dist + MERGED_SPRING_GAP);
        let compress = if compress_sum.is_finite() && compress_sum > 0.0 { 1.0 / (compress_sum / n) } else { 0.0 };
        (ideal, stretch_sum / n, compress, min_dist)
    }
}
